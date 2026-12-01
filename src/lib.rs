use napi::{Error, Result, Status};
use napi_derive::napi;
use std::path::Path;
use std::sync::OnceLock;

mod converters;
mod limits;
mod text_utils;

use converters::csv_conv::convert_csv;
use converters::dataset_builder::{DatasetCleaner, TrainingExample, TrainingMetadata};
use converters::docx::convert_docx;
use converters::excel::convert_excel;
use converters::odt::convert_odt;
use converters::pdf_conv::convert_pdf;

/// Conversiones simultáneas máximas. Cada una reserva memoria proporcional al
/// documento, así que el límite acota el pico agregado.
const MAX_CONCURRENT_CONVERSIONS: usize = 4;

fn conversion_semaphore() -> &'static napi::tokio::sync::Semaphore {
    static SEMAPHORE: OnceLock<napi::tokio::sync::Semaphore> = OnceLock::new();
    SEMAPHORE.get_or_init(|| napi::tokio::sync::Semaphore::new(MAX_CONCURRENT_CONVERSIONS))
}

/// Ejecuta trabajo bloqueante (I/O + parseo) fuera del hilo de JavaScript y
/// fuera de los workers de tokio, con un límite de concurrencia.
async fn run_blocking<T, F>(job: F) -> Result<T>
where
    F: FnOnce() -> T + Send + 'static,
    T: Send + 'static,
{
    let _permit = conversion_semaphore().acquire().await.map_err(|e| {
        Error::new(
            Status::GenericFailure,
            format!("semáforo no disponible: {e}"),
        )
    })?;

    napi::tokio::task::spawn_blocking(job).await.map_err(|e| {
        Error::new(
            Status::GenericFailure,
            format!("tarea bloqueante falló: {e}"),
        )
    })
}

fn ensure_file_within_limit(path: &Path) -> Result<()> {
    let metadata = std::fs::metadata(path).map_err(|e| {
        Error::new(
            Status::InvalidArg,
            format!("no se puede leer {}: {e}", path.display()),
        )
    })?;

    if !metadata.is_file() {
        return Err(Error::new(
            Status::InvalidArg,
            format!("{} no es un archivo regular", path.display()),
        ));
    }

    if metadata.len() > limits::MAX_DOCUMENT_BYTES {
        return Err(Error::new(
            Status::InvalidArg,
            format!(
                "archivo demasiado grande: {} bytes (máximo {})",
                metadata.len(),
                limits::MAX_DOCUMENT_BYTES
            ),
        ));
    }

    Ok(())
}

/// Valida que el contenido coincida con la extensión para no enviar un archivo
/// al parser equivocado.
fn validate_signature(path: &Path, extension: &str) -> Result<()> {
    use std::io::Read;

    let mut file = std::fs::File::open(path).map_err(|e| {
        Error::new(
            Status::InvalidArg,
            format!("no se puede abrir el archivo: {e}"),
        )
    })?;
    let mut buffer = [0u8; 1024];
    let read = file.read(&mut buffer).map_err(|e| {
        Error::new(
            Status::InvalidArg,
            format!("no se puede leer el archivo: {e}"),
        )
    })?;
    let signature = &buffer[..read];

    let is_zip = signature.starts_with(b"PK\x03\x04") || signature.starts_with(b"PK\x05\x06");
    let is_cfb = signature.starts_with(&[0xD0, 0xCF, 0x11, 0xE0]);
    let is_pdf = signature.windows(5).any(|window| window == b"%PDF-");

    let valid = match extension {
        "pdf" => is_pdf,
        "docx" | "odt" | "xlsx" | "xlsm" | "xlsb" | "ods" => is_zip,
        "xls" => is_cfb,
        _ => true,
    };

    if valid {
        Ok(())
    } else {
        Err(Error::new(
            Status::InvalidArg,
            format!("el contenido del archivo no coincide con la extensión .{extension}"),
        ))
    }
}

/// Contrato único de conversión: validación de entrada, parseo y limpieza.
fn convert_path(path: &str) -> Result<String> {
    let path_obj = Path::new(path);
    ensure_file_within_limit(path_obj)?;

    let extension = path_obj
        .extension()
        .and_then(|value| value.to_str())
        .unwrap_or("")
        .to_lowercase();

    validate_signature(path_obj, &extension)?;

    let raw_markdown = match extension.as_str() {
        "docx" => convert_docx(path),
        "odt" => convert_odt(path),
        "xlsx" | "xls" | "xlsm" | "xlsb" | "ods" => convert_excel(path),
        "csv" => convert_csv(path),
        "pdf" => convert_pdf(path),
        _ => {
            return Err(Error::new(
                Status::InvalidArg,
                format!("extensión de archivo no soportada: {extension}"),
            ))
        }
    }
    .map_err(|e| Error::new(Status::GenericFailure, e))?;

    Ok(DatasetCleaner::clean(&raw_markdown))
}

fn ensure_text_within_limit(text: &str) -> Result<()> {
    if text.len() > limits::MAX_TRAINING_TEXT_BYTES {
        return Err(Error::new(
            Status::InvalidArg,
            format!(
                "texto demasiado grande: {} bytes (máximo {})",
                text.len(),
                limits::MAX_TRAINING_TEXT_BYTES
            ),
        ));
    }
    Ok(())
}

#[napi]
pub async fn convert_file(path: String) -> Result<String> {
    run_blocking(move || convert_path(&path)).await?
}

#[napi]
pub struct Bgustdown {}

#[napi]
impl Bgustdown {
    #[napi(constructor)]
    pub fn new() -> Result<Self> {
        Ok(Self {})
    }

    #[napi]
    pub async fn convert(&self, path: String) -> Result<String> {
        convert_file(path).await
    }

    /// Segmenta texto en oraciones. El texto puede venir de cualquier fuente,
    /// por eso se limpia antes de segmentar.
    #[napi]
    pub async fn prepare_training_data(&self, text: String) -> Result<Vec<String>> {
        ensure_text_within_limit(&text)?;
        run_blocking(move || {
            let cleaned = DatasetCleaner::clean(&text);
            text_utils::segment_sentences(&cleaned)
        })
        .await
    }

    /// Devuelve un dataset JSONL con `text` y metadata (`source`, `domain`,
    /// `layout_order`) por oración.
    #[napi]
    pub async fn export_dataset_jsonl(
        &self,
        text: String,
        source: String,
        domain: String,
    ) -> Result<String> {
        ensure_text_within_limit(&text)?;

        run_blocking(move || -> Result<String> {
            let sentences = text_utils::segment_sentences(&DatasetCleaner::clean(&text));
            let examples: Vec<TrainingExample> = sentences
                .into_iter()
                .enumerate()
                .map(|(layout_order, text)| TrainingExample {
                    text,
                    metadata: TrainingMetadata {
                        source: source.clone(),
                        domain: domain.clone(),
                        layout_order,
                    },
                })
                .collect();

            converters::dataset_builder::export_to_jsonl(&examples)
                .map_err(|e| Error::new(Status::GenericFailure, e))
        })
        .await?
    }
}

#[cfg(test)]
mod tests {
    use super::ensure_text_within_limit;

    #[test]
    fn rejects_oversized_text() {
        let text = "a".repeat(crate::limits::MAX_TRAINING_TEXT_BYTES + 1);
        assert!(ensure_text_within_limit(&text).is_err());
    }

    #[test]
    fn accepts_normal_text() {
        assert!(ensure_text_within_limit("texto normal").is_ok());
    }
}
