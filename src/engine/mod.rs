//! Núcleo de conversión independiente de los bindings NAPI.
//!
//! Este módulo lo comparten la librería NAPI y el binario `bgustdown-worker`.
//! Mantenerlo libre de símbolos de Node permite compilar y probar el worker
//! como un proceso Rust normal, sin enlazar `napi_*`.

pub mod converters;
pub mod limits;
pub mod text_utils;

use converters::csv_conv::convert_csv;
use converters::dataset_builder::DatasetCleaner;
use converters::docx::convert_docx;
use converters::excel::convert_excel;
use converters::odt::convert_odt;
use converters::pdf_conv::convert_pdf;
use converters::spreadsheet_guard::preflight_spreadsheet;
use std::fs::File;
use std::io::{Read, Seek, SeekFrom};
use std::path::Path;

/// Abre el documento una sola vez y valida el descriptor, no la ruta.
///
/// Comprobar `symlink_metadata` y abrir después dejaba una ventana TOCTOU: un
/// atacante podía sustituir el archivo entre ambas llamadas. `O_NOFOLLOW` en
/// Unix y `FILE_FLAG_OPEN_REPARSE_POINT` en Windows hacen que el open falle o
/// devuelva el enlace mismo, y todas las comprobaciones posteriores se hacen
/// sobre el `File` ya abierto. Los conversores reciben ese mismo descriptor.
fn open_document(path: &Path) -> std::result::Result<File, String> {
    let file = open_without_following_links(path).map_err(|error| {
        if is_symlink_error(&error) {
            format!(
                "{} es un symlink; solo se aceptan archivos regulares",
                path.display()
            )
        } else {
            format!("no se puede abrir {}: {error}", path.display())
        }
    })?;

    let metadata = file
        .metadata()
        .map_err(|error| format!("no se puede leer {}: {error}", path.display()))?;

    if metadata.file_type().is_symlink() {
        return Err(format!(
            "{} es un symlink; solo se aceptan archivos regulares",
            path.display()
        ));
    }

    if !metadata.is_file() {
        return Err(format!("{} no es un archivo regular", path.display()));
    }

    if metadata.len() > limits::MAX_DOCUMENT_BYTES {
        return Err(format!(
            "archivo demasiado grande: {} bytes (máximo {})",
            metadata.len(),
            limits::MAX_DOCUMENT_BYTES
        ));
    }

    Ok(file)
}

#[cfg(unix)]
fn open_without_following_links(path: &Path) -> std::io::Result<File> {
    use std::os::unix::fs::OpenOptionsExt;

    std::fs::OpenOptions::new()
        .read(true)
        .custom_flags(libc::O_NOFOLLOW | libc::O_CLOEXEC)
        .open(path)
}

#[cfg(windows)]
fn open_without_following_links(path: &Path) -> std::io::Result<File> {
    use std::os::windows::fs::OpenOptionsExt;
    use windows_sys::Win32::Storage::FileSystem::FILE_FLAG_OPEN_REPARSE_POINT;

    std::fs::OpenOptions::new()
        .read(true)
        .custom_flags(FILE_FLAG_OPEN_REPARSE_POINT)
        .open(path)
}

#[cfg(not(any(unix, windows)))]
fn open_without_following_links(path: &Path) -> std::io::Result<File> {
    File::open(path)
}

#[cfg(unix)]
fn is_symlink_error(error: &std::io::Error) -> bool {
    error.raw_os_error() == Some(libc::ELOOP)
}

#[cfg(not(unix))]
fn is_symlink_error(_error: &std::io::Error) -> bool {
    false
}

/// Valida que el contenido coincida con la extensión para no enviar un archivo
/// al parser equivocado. Lee del descriptor ya abierto y lo deja al inicio.
fn validate_signature(file: &mut File, extension: &str) -> std::result::Result<(), String> {
    file.seek(SeekFrom::Start(0))
        .map_err(|error| format!("no se puede reposicionar el archivo: {error}"))?;
    let mut buffer = [0u8; 1024];
    let read = file
        .read(&mut buffer)
        .map_err(|e| format!("no se puede leer el archivo: {e}"))?;
    let signature = &buffer[..read];

    let is_zip = signature.starts_with(b"PK\x03\x04") || signature.starts_with(b"PK\x05\x06");
    let is_cfb = signature.starts_with(&[0xD0, 0xCF, 0x11, 0xE0]);
    let is_pdf = signature.windows(5).any(|window| window == b"%PDF-");

    let valid = match extension {
        "pdf" => is_pdf,
        "docx" | "odt" | "xlsx" | "xlsm" | "ods" => is_zip,
        // `.xls` y `.xlsb` son libros binarios CFB/OLE2, no ZIP.
        "xls" | "xlsb" => is_cfb,
        _ => true,
    };

    if valid {
        Ok(())
    } else {
        Err(format!(
            "el contenido del archivo no coincide con la extensión .{extension}"
        ))
    }
}

/// Contrato único de conversión: validación de entrada, preflight, parseo y
/// limpieza. Esta función la usa también el proceso hijo del sandbox.
pub fn convert_document(path: &str) -> std::result::Result<String, String> {
    let path_obj = Path::new(path);
    let mut file = open_document(path_obj)?;

    let extension = path_obj
        .extension()
        .and_then(|value| value.to_str())
        .unwrap_or("")
        .to_lowercase();

    validate_signature(&mut file, &extension)?;
    preflight_spreadsheet(&mut file, &extension)?;
    file.seek(SeekFrom::Start(0))
        .map_err(|error| format!("no se puede reposicionar el archivo: {error}"))?;

    let raw_markdown = match extension.as_str() {
        "docx" => convert_docx(file),
        "odt" => convert_odt(file),
        "xlsx" | "xls" | "xlsm" | "xlsb" | "ods" => convert_excel(file, &extension),
        "csv" => convert_csv(file),
        "pdf" => convert_pdf(file),
        _ => return Err(format!("extensión de archivo no soportada: {extension}")),
    }?;

    Ok(DatasetCleaner::clean(&raw_markdown))
}

/// Comprueba el tope de texto de los pipelines de entrenamiento.
pub fn ensure_text_within_limit(text: &str) -> std::result::Result<(), String> {
    if text.len() > limits::MAX_TRAINING_TEXT_BYTES {
        return Err(format!(
            "texto demasiado grande: {} bytes (máximo {})",
            text.len(),
            limits::MAX_TRAINING_TEXT_BYTES
        ));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::{convert_document, ensure_text_within_limit};

    #[test]
    fn rejects_oversized_text() {
        let text = "a".repeat(crate::engine::limits::MAX_TRAINING_TEXT_BYTES + 1);
        assert!(ensure_text_within_limit(&text).is_err());
    }

    #[test]
    fn accepts_normal_text() {
        assert!(ensure_text_within_limit("texto normal").is_ok());
    }

    #[test]
    fn convert_document_rejects_unsupported_extension() {
        assert!(convert_document("no-existe.txt").is_err());
    }

    #[cfg(unix)]
    #[test]
    fn rejects_symlinks_at_open_time() {
        use std::os::unix::fs::symlink;

        let directory =
            std::env::temp_dir().join(format!("bgustdown-engine-symlink-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&directory);
        std::fs::create_dir_all(&directory).expect("crear directorio");
        let target = directory.join("real.csv");
        std::fs::write(&target, "a,b\n1,2\n").expect("escribir destino");
        let link = directory.join("link.csv");
        symlink(&target, &link).expect("crear symlink");

        let error =
            convert_document(link.to_str().expect("utf8")).expect_err("el symlink debe rechazarse");
        let _ = std::fs::remove_dir_all(&directory);
        assert!(error.contains("symlink"), "error inesperado: {error}");
    }
}
