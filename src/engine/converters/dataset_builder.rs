use regex::Regex;
use serde::{Deserialize, Serialize};
use std::sync::OnceLock;

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
pub struct TrainingExample {
    pub text: String,
    pub metadata: TrainingMetadata,
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
pub struct TrainingMetadata {
    pub source: String,
    pub domain: String,
    pub layout_order: usize,
}

fn re_newlines() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| Regex::new(r"\n{3,}").expect("regex de saltos de línea válida"))
}

fn re_page_line() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| {
        Regex::new(r"(?i)^[ \t]*p[áa]gina[ \t]+\d+([ \t]+de[ \t]+\d+)?[ \t]*$")
            .expect("regex de numeración de página válida")
    })
}

fn re_spaces() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| Regex::new(r"[ \t]{2,}").expect("regex de espacios válida"))
}

pub struct DatasetCleaner;

impl DatasetCleaner {
    /// Limpieza conservadora de documentos convertidos.
    ///
    /// Reglas:
    /// - Colapsa saltos de línea múltiples.
    /// - Elimina líneas que son *solo* un número de página (`Página 1 de 10`).
    /// - Colapsa runs de espacios/tabs en prosa, preservando la indentación.
    ///
    /// Nunca se tocan tablas Markdown (líneas que empiezan con `|`) ni bloques
    /// de código cercados, para no corromper datos ni estructura.
    pub fn clean(text: &str) -> String {
        let mut cleaned = String::with_capacity(text.len());
        let mut in_fence = false;

        for line in text.lines() {
            let trimmed_start = line.trim_start();

            if trimmed_start.starts_with("```") || trimmed_start.starts_with("~~~") {
                in_fence = !in_fence;
                cleaned.push_str(line);
                cleaned.push('\n');
                continue;
            }

            if in_fence || trimmed_start.starts_with('|') {
                cleaned.push_str(line);
                cleaned.push('\n');
                continue;
            }

            if re_page_line().is_match(line) {
                continue;
            }

            let indent_len = line.len() - trimmed_start.len();
            let (indent, body) = line.split_at(indent_len);
            cleaned.push_str(indent);
            cleaned.push_str(&re_spaces().replace_all(body, " "));
            cleaned.push('\n');
        }

        re_newlines()
            .replace_all(&cleaned, "\n\n")
            .trim()
            .to_string()
    }
}

/// Serializa ejemplos como JSONL (un objeto JSON por línea).
///
/// Devuelve una cadena en lugar de escribir en disco: el core nunca debe
/// escribir archivos con rutas controladas por el llamador.
pub fn export_to_jsonl(examples: &[TrainingExample]) -> Result<String, String> {
    let mut output = String::new();
    for example in examples {
        let json = serde_json::to_string(example).map_err(|e| e.to_string())?;
        output.push_str(&json);
        output.push('\n');
    }
    Ok(output)
}

#[cfg(test)]
mod tests {
    use super::{export_to_jsonl, DatasetCleaner, TrainingExample, TrainingMetadata};

    #[test]
    fn removes_standalone_page_numbers_only() {
        let input = "Página 1 de 10\ncontenido real\n| Página 2 de 10 | dato |\n";
        let clean = DatasetCleaner::clean(input);
        assert!(!clean.starts_with("Página 1"));
        assert!(clean.contains("contenido real"));
        assert!(clean.contains("| Página 2 de 10 | dato |"));
    }

    #[test]
    fn preserves_code_fences_and_tables() {
        let input = "```\nlet  x  = 1;\n```\n| a  | b |\n";
        let clean = DatasetCleaner::clean(input);
        assert!(clean.contains("let  x  = 1;"));
        assert!(clean.contains("| a  | b |"));
    }

    #[test]
    fn preserves_indentation() {
        let clean = DatasetCleaner::clean("- nivel 1\n    - nivel 2\n");
        assert!(clean.contains("    - nivel 2"));
    }

    #[test]
    fn exports_jsonl_with_metadata() {
        let examples = vec![TrainingExample {
            text: "hola".to_string(),
            metadata: TrainingMetadata {
                source: "src".to_string(),
                domain: "dom".to_string(),
                layout_order: 0,
            },
        }];
        let jsonl = export_to_jsonl(&examples).expect("jsonl");
        assert_eq!(
            jsonl.trim(),
            r#"{"text":"hola","metadata":{"source":"src","domain":"dom","layout_order":0}}"#
        );
    }
}
