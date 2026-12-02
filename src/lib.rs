use napi::{Error, Result, Status};
use napi_derive::napi;
use std::sync::OnceLock;

mod engine;
mod sandbox;

use engine::converters::dataset_builder::{
    export_to_jsonl, DatasetCleaner, TrainingExample, TrainingMetadata,
};
use engine::{ensure_text_within_limit as ensure_text_size, text_utils};

/// Se reexporta para consumidores Rust y para las pruebas del contrato.
pub use engine::convert_document;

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

fn ensure_text_within_limit(text: &str) -> Result<()> {
    ensure_text_size(text).map_err(|error| Error::new(Status::InvalidArg, error))
}

/// Punto de entrada usado por los bindings: delega en un proceso con
/// `RLIMIT_AS` y timeout cuando el worker de la plataforma está disponible.
fn convert_confined(path: &str) -> std::result::Result<String, String> {
    sandbox::convert_confined(path)
}

#[napi]
pub async fn convert_file(path: String) -> Result<String> {
    run_blocking(move || convert_confined(&path))
        .await?
        .map_err(|e| Error::new(Status::GenericFailure, e))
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

            export_to_jsonl(&examples).map_err(|e| Error::new(Status::GenericFailure, e))
        })
        .await?
    }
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
}
