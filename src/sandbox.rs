//! Ejecución confinada de los parsers nativos.
//!
//! Los límites de `limits.rs` acotan la entrada, pero un fallo de asignación en
//! Rust aborta el proceso y no se puede capturar con `catch_unwind`. Para que un
//! documento malicioso no pueda derribar el proceso del servidor MCP, la
//! conversión se delega a un proceso hijo con:
//!
//! - `RLIMIT_AS` (Unix): techo duro de memoria virtual del parser.
//! - Timeout de pared y `SIGKILL` si no termina a tiempo.
//! - Salida y error acotados, drenados en paralelo para evitar deadlocks.
//!
//! El proceso hijo es un binario Rust propio (`bgustdown-worker`) que llama a
//! `convert_document` directamente, sin volver a entrar en el sandbox.

use std::io::Read;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::mpsc;
use std::thread;
use std::time::{Duration, Instant};

const DEFAULT_TIMEOUT: Duration = Duration::from_secs(30);
const MAX_OUTPUT_BYTES: u64 = 64 * 1024 * 1024;
const MAX_STDERR_BYTES: u64 = 8 * 1024;
const DEFAULT_WORKER_MEMORY_MB: u64 = 512;
const MIN_WORKER_MEMORY_MB: u64 = 128;
const MAX_WORKER_MEMORY_MB: u64 = 4096;

fn worker_memory_limit_bytes() -> u64 {
    let megabytes = std::env::var("BGUSTDOWN_WORKER_MEMORY_MB")
        .ok()
        .and_then(|value| value.parse::<u64>().ok())
        .map(|value| value.clamp(MIN_WORKER_MEMORY_MB, MAX_WORKER_MEMORY_MB))
        .unwrap_or(DEFAULT_WORKER_MEMORY_MB);
    megabytes * 1024 * 1024
}

pub(crate) fn worker_filename() -> String {
    let mut name = format!(
        "bgustdown-worker-{}-{}",
        std::env::consts::OS,
        std::env::consts::ARCH
    );
    if cfg!(windows) {
        name.push_str(".exe");
    }
    name
}

fn is_regular_file(path: &Path) -> bool {
    match std::fs::symlink_metadata(path) {
        Ok(metadata) => metadata.file_type().is_file(),
        Err(_) => false,
    }
}

fn find_worker() -> Option<PathBuf> {
    if let Some(path) = std::env::var_os("BGUSTDOWN_WORKER_PATH") {
        let candidate = PathBuf::from(path);
        if is_regular_file(&candidate) {
            return Some(candidate);
        }
    }

    let filename = worker_filename();
    let mut candidates = Vec::new();

    if let Ok(current_exe) = std::env::current_exe() {
        if let Some(parent) = current_exe.parent() {
            candidates.push(parent.join(&filename));
        }
    }

    // No se busca en el directorio de trabajo: un proceso podría dejar un
    // binario con el nombre esperado y conseguir ejecución de código.
    candidates.into_iter().find(|path| is_regular_file(path))
}

fn timeout() -> Duration {
    std::env::var("BGUSTDOWN_WORKER_TIMEOUT_SECS")
        .ok()
        .and_then(|value| value.parse::<u64>().ok())
        .map(|seconds| Duration::from_secs(seconds.clamp(1, 300)))
        .unwrap_or(DEFAULT_TIMEOUT)
}

#[cfg(unix)]
struct JobHandle;

#[cfg(unix)]
impl JobHandle {
    /// Mata el grupo de procesos completo, no solo al hijo directo. Si el
    /// worker (o un binario comprometido) hubiera creado descendientes, un
    /// `kill` al PID directo los dejaría vivos con los pipes abiertos.
    fn terminate(&self, child_id: u32) {
        unsafe {
            libc::kill(-(child_id as i32), libc::SIGKILL);
        }
    }
}

#[cfg(unix)]
fn spawn_confined(
    worker: &Path,
    document: &str,
) -> std::io::Result<(std::process::Child, JobHandle)> {
    use std::os::unix::process::CommandExt;

    let mut command = Command::new(worker);
    command
        .arg(document)
        .env("BGUSTDOWN_SANDBOX_CHILD", "1")
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());

    let memory_limit = worker_memory_limit_bytes();
    unsafe {
        command.pre_exec(move || {
            let limit = libc::rlimit {
                rlim_cur: memory_limit,
                rlim_max: memory_limit,
            };
            if libc::setrlimit(libc::RLIMIT_AS, &limit) != 0 {
                return Err(std::io::Error::last_os_error());
            }
            // Grupo propio para poder matar a todos los descendientes.
            if libc::setpgid(0, 0) != 0 {
                return Err(std::io::Error::last_os_error());
            }
            Ok(())
        });
    }

    command.spawn().map(|child| (child, JobHandle))
}

#[cfg(windows)]
struct JobHandle(windows_sys::Win32::Foundation::HANDLE);

#[cfg(windows)]
impl JobHandle {
    fn create() -> std::io::Result<Self> {
        use std::ffi::c_void;
        use windows_sys::Win32::System::JobObjects::{
            JobObjectExtendedLimitInformation, SetInformationJobObject,
            JOBOBJECT_EXTENDED_LIMIT_INFORMATION, JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE,
            JOB_OBJECT_LIMIT_PROCESS_MEMORY,
        };

        let handle = unsafe {
            windows_sys::Win32::System::JobObjects::CreateJobObjectW(
                std::ptr::null(),
                std::ptr::null(),
            )
        };
        if handle.is_null() {
            return Err(std::io::Error::last_os_error());
        }

        let mut info: JOBOBJECT_EXTENDED_LIMIT_INFORMATION = unsafe { std::mem::zeroed() };
        info.BasicLimitInformation.LimitFlags =
            JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE | JOB_OBJECT_LIMIT_PROCESS_MEMORY;
        info.ProcessMemoryLimit = worker_memory_limit_bytes() as usize;

        let ok = unsafe {
            SetInformationJobObject(
                handle,
                JobObjectExtendedLimitInformation,
                &info as *const _ as *const c_void,
                std::mem::size_of::<JOBOBJECT_EXTENDED_LIMIT_INFORMATION>() as u32,
            )
        };
        if ok == 0 {
            let error = std::io::Error::last_os_error();
            unsafe {
                windows_sys::Win32::Foundation::CloseHandle(handle);
            }
            return Err(error);
        }

        Ok(Self(handle))
    }

    fn assign(&self, child: &std::process::Child) -> std::io::Result<()> {
        use std::os::windows::io::AsRawHandle;
        use windows_sys::Win32::System::JobObjects::AssignProcessToJobObject;

        let ok = unsafe {
            AssignProcessToJobObject(
                self.0,
                child.as_raw_handle() as windows_sys::Win32::Foundation::HANDLE,
            )
        };
        if ok == 0 {
            return Err(std::io::Error::last_os_error());
        }
        Ok(())
    }

    fn terminate(&self, _child_id: u32) {
        unsafe {
            windows_sys::Win32::System::JobObjects::TerminateJobObject(self.0, 1);
        }
    }
}

#[cfg(windows)]
impl Drop for JobHandle {
    fn drop(&mut self) {
        unsafe {
            windows_sys::Win32::Foundation::CloseHandle(self.0);
        }
    }
}

#[cfg(windows)]
fn spawn_confined(
    worker: &Path,
    document: &str,
) -> std::io::Result<(std::process::Child, JobHandle)> {
    let job = JobHandle::create()?;
    let mut child = Command::new(worker)
        .arg(document)
        .env("BGUSTDOWN_SANDBOX_CHILD", "1")
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()?;

    if let Err(error) = job.assign(&child) {
        let _ = child.kill();
        return Err(error);
    }

    Ok((child, job))
}

#[cfg(not(any(unix, windows)))]
struct JobHandle;

#[cfg(not(any(unix, windows)))]
impl JobHandle {
    fn terminate(&self, _child_id: u32) {}
}

#[cfg(not(any(unix, windows)))]
fn spawn_confined(
    worker: &Path,
    document: &str,
) -> std::io::Result<(std::process::Child, JobHandle)> {
    Command::new(worker)
        .arg(document)
        .env("BGUSTDOWN_SANDBOX_CHILD", "1")
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map(|child| (child, JobHandle))
}

fn drain<R: Read + Send + 'static>(
    reader: R,
    limit: u64,
) -> mpsc::Receiver<std::io::Result<Vec<u8>>> {
    let (sender, receiver) = mpsc::channel();
    thread::spawn(move || {
        let mut output = Vec::new();
        let result = reader
            .take(limit + 1)
            .read_to_end(&mut output)
            .map(|_| output);
        let _ = sender.send(result);
    });
    receiver
}

fn receive(
    receiver: mpsc::Receiver<std::io::Result<Vec<u8>>>,
    label: &str,
) -> Result<Vec<u8>, String> {
    receiver
        .recv_timeout(Duration::from_secs(5))
        .map_err(|_| format!("el worker no cerró {label}"))?
        .map_err(|error| format!("no se pudo leer {label} del worker: {error}"))
}

/// Convierte un documento en un proceso con memoria y tiempo acotados.
///
/// `limit` y `max_output` se pasan explícitamente para que las pruebas
/// adversariales puedan usar valores pequeños sin mutar variables de entorno
/// compartidas entre tests paralelos.
fn spawn_with_output(
    worker: &Path,
    document: &str,
    limit: Duration,
    max_output: u64,
) -> Result<String, String> {
    let (mut child, job) = spawn_confined(worker, document)
        .map_err(|error| format!("no se pudo iniciar el worker de conversión: {error}"))?;

    let stdout = child
        .stdout
        .take()
        .ok_or_else(|| "el worker no tiene stdout".to_string())?;
    let stderr = child
        .stderr
        .take()
        .ok_or_else(|| "el worker no tiene stderr".to_string())?;

    let output_receiver = drain(stdout, max_output);
    let error_receiver = drain(stderr, MAX_STDERR_BYTES);

    let deadline = Instant::now() + limit;
    let status = loop {
        match child.try_wait() {
            Ok(Some(status)) => break status,
            Ok(None) if Instant::now() < deadline => thread::sleep(Duration::from_millis(10)),
            Ok(None) => {
                job.terminate(child.id());
                let _ = child.kill();
                let _ = child.wait();
                return Err(format!("el worker superó el timeout de {:?}", limit));
            }
            Err(error) => {
                job.terminate(child.id());
                let _ = child.kill();
                let _ = child.wait();
                return Err(format!("no se pudo esperar al worker: {error}"));
            }
        }
    };

    let output = receive(output_receiver, "stdout")?;
    let error_output = receive(error_receiver, "stderr")?;

    if output.len() as u64 > max_output {
        return Err("el worker excede el límite de salida".to_string());
    }
    if error_output.len() as u64 > MAX_STDERR_BYTES {
        return Err("el worker excede el límite de stderr".to_string());
    }

    if !status.success() {
        let message = String::from_utf8_lossy(&error_output);
        return Err(format!(
            "el worker terminó con {status}: {}",
            message.trim().chars().take(500).collect::<String>()
        ));
    }

    String::from_utf8(output).map_err(|error| format!("salida del worker no válida: {error}"))
}

/// Implementación parametrizada del sandbox, separada de las variables de
/// entorno para poder probar los caminos de fallo de forma determinista.
fn convert_confined_with(
    worker: Option<PathBuf>,
    allow_in_process: bool,
    document: &str,
    limit: Duration,
    max_output: u64,
) -> Result<String, String> {
    match worker {
        Some(worker) => spawn_with_output(&worker, document, limit, max_output),
        None if allow_in_process => crate::engine::convert_document(document),
        None => Err(format!(
            "worker de conversión no encontrado ({}). Reinstala el paquete o define \
             BGUSTDOWN_WORKER_PATH; para desarrollo puedes usar BGUSTDOWN_ALLOW_IN_PROCESS=1.",
            worker_filename()
        )),
    }
}

/// Convierte un documento. Si no hay worker disponible, **falla cerrado**:
/// ejecutar el parser en el proceso principal reintroduciría el riesgo de OOM
/// nativo que el sandbox pretende eliminar. Para desarrollo explícito se puede
/// activar con `BGUSTDOWN_ALLOW_IN_PROCESS=1`.
pub fn convert_confined(document: &str) -> Result<String, String> {
    convert_confined_with(
        find_worker(),
        std::env::var_os("BGUSTDOWN_ALLOW_IN_PROCESS").is_some(),
        document,
        timeout(),
        MAX_OUTPUT_BYTES,
    )
}

#[cfg(test)]
mod tests {
    use super::{
        convert_confined_with, find_worker, is_regular_file, timeout, worker_filename,
        MAX_OUTPUT_BYTES,
    };
    use std::time::Duration;

    #[test]
    fn worker_name_matches_current_platform() {
        let name = worker_filename();
        assert!(name.starts_with("bgustdown-worker-"));
        assert!(name.contains(std::env::consts::OS));
    }

    #[test]
    fn worker_discovery_is_best_effort() {
        // Puede no existir en un checkout sin compilar; no debe panicar.
        let _ = find_worker();
    }

    #[test]
    fn rejects_directories_as_worker() {
        assert!(!is_regular_file(&std::env::temp_dir()));
    }

    #[test]
    fn timeout_is_bounded() {
        std::env::set_var("BGUSTDOWN_WORKER_TIMEOUT_SECS", "0");
        assert_eq!(timeout(), Duration::from_secs(1));
        std::env::set_var("BGUSTDOWN_WORKER_TIMEOUT_SECS", "9999");
        assert_eq!(timeout(), Duration::from_secs(300));
        std::env::remove_var("BGUSTDOWN_WORKER_TIMEOUT_SECS");
    }

    #[test]
    fn missing_worker_fails_closed() {
        let error = convert_confined_with(
            None,
            false,
            "no-existe.csv",
            Duration::from_secs(1),
            MAX_OUTPUT_BYTES,
        )
        .expect_err("sin worker no debe parsear en proceso");
        assert!(error.contains("worker de conversión no encontrado"));
    }

    #[cfg(unix)]
    fn write_script(name: &str, body: &str) -> std::path::PathBuf {
        use std::io::Write;
        use std::os::unix::fs::PermissionsExt;

        let directory = std::env::temp_dir().join(format!(
            "bgustdown-sandbox-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .expect("reloj")
                .as_nanos()
        ));
        std::fs::create_dir_all(&directory).expect("crear directorio temporal");
        let path = directory.join(name);
        let mut file = std::fs::File::create(&path).expect("crear script");
        file.write_all(body.as_bytes()).expect("escribir script");
        file.flush().expect("cerrar script");
        let mut permissions = std::fs::metadata(&path).expect("metadata").permissions();
        permissions.set_mode(0o700);
        std::fs::set_permissions(&path, permissions).expect("chmod");
        path
    }

    #[cfg(unix)]
    #[test]
    fn timeout_kills_runaway_worker() {
        let worker = write_script("slow-worker", "#!/bin/sh\nsleep 5\n");
        let error = convert_confined_with(
            Some(worker.clone()),
            false,
            "documento.csv",
            Duration::from_millis(200),
            MAX_OUTPUT_BYTES,
        )
        .expect_err("el worker lento debe ser terminado");
        let _ = std::fs::remove_file(&worker);
        assert!(error.contains("timeout"), "error inesperado: {error}");
    }

    #[cfg(unix)]
    #[test]
    fn output_limit_is_enforced() {
        let worker = write_script("noisy-worker", "#!/bin/sh\nhead -c 1048576 /dev/zero\n");
        let error = convert_confined_with(
            Some(worker.clone()),
            false,
            "documento.csv",
            Duration::from_secs(10),
            1024,
        )
        .expect_err("la salida excesiva debe rechazarse");
        let _ = std::fs::remove_file(&worker);
        assert!(
            error.contains("límite de salida"),
            "error inesperado: {error}"
        );
    }

    #[cfg(unix)]
    #[test]
    fn failing_worker_reports_stderr() {
        let worker = write_script(
            "failing-worker",
            "#!/bin/sh\necho 'fallo controlado' >&2\nexit 7\n",
        );
        let error = convert_confined_with(
            Some(worker.clone()),
            false,
            "documento.csv",
            Duration::from_secs(10),
            MAX_OUTPUT_BYTES,
        )
        .expect_err("el worker debe fallar");
        let _ = std::fs::remove_file(&worker);
        assert!(
            error.contains("fallo controlado"),
            "error inesperado: {error}"
        );
    }

    #[test]
    fn in_process_requires_explicit_opt_in() {
        use std::io::Write;

        let path =
            std::env::temp_dir().join(format!("bgustdown-sandbox-csv-{}.csv", std::process::id()));
        let mut file = std::fs::File::create(&path).expect("crear csv");
        writeln!(file, "a,b\n1,2").expect("escribir csv");
        drop(file);

        let output = convert_confined_with(
            None,
            true,
            path.to_str().expect("utf8"),
            Duration::from_secs(1),
            MAX_OUTPUT_BYTES,
        )
        .expect("el opt-in explícito permite proceso en línea");
        let _ = std::fs::remove_file(&path);
        assert!(output.contains("| a | b |"));
    }
}
