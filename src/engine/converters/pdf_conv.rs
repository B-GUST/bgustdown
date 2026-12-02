use crate::engine::limits::{MAX_EXTRACTED_CHARS, MAX_PAGE_CONTENT_BYTES, MAX_PDF_PAGES};
use lopdf::content::Content;
use lopdf::{Document, LoadOptions, Object};
use std::collections::HashMap;
use std::fs::File;

pub(crate) const OCR_MARKER: &str = "<!-- BGUST_OCR_REQUIRED -->";

const OCR_MESSAGE: &str = "[OCR requerido: este PDF no tiene capa de texto extraíble. El OCR lo ejecuta el servicio independiente `bgustreadimg` (instalación: `npm install -g bgustreadimg`). Procesa las imágenes del documento y vuelve a convertir.]";

/// Texto extraído por debajo de este umbral se considera inexistente. Se mide
/// en caracteres, no en número de bloques: un PDF válido puede tener un solo
/// párrafo.
const MIN_TEXT_CHARS: usize = 20;

#[derive(Debug, Clone)]
struct TextBlock {
    text: String,
    font_size: f32,
}

pub fn convert_pdf(file: File) -> Result<String, String> {
    let options = LoadOptions {
        max_decompressed_size: Some(MAX_PAGE_CONTENT_BYTES),
        ..Default::default()
    };
    let document = Document::load_from_with_options(file, options).map_err(|e| e.to_string())?;

    let pages = document.get_pages();
    if pages.len() > MAX_PDF_PAGES {
        return Err(format!(
            "PDF con {} páginas; el límite es {MAX_PDF_PAGES}",
            pages.len()
        ));
    }

    let mut blocks: Vec<TextBlock> = Vec::new();
    let mut font_sizes: HashMap<i32, i32> = HashMap::new();
    let mut failed_pages = 0usize;
    let mut extracted_chars = 0usize;
    let mut truncated = false;

    'pages: for page_id in pages.values().copied() {
        let content_data =
            match document.get_page_content_with_limit(page_id, MAX_PAGE_CONTENT_BYTES) {
                Ok(data) => data,
                Err(_) => {
                    failed_pages += 1;
                    continue;
                }
            };

        let Ok(content) = Content::decode(&content_data) else {
            failed_pages += 1;
            continue;
        };

        let mut current_font_size = 12.0f32;
        let mut current_text = String::new();

        for operation in &content.operations {
            match operation.operator.as_str() {
                "Tf" => {
                    if let Some(Object::Real(size)) = operation.operands.get(1) {
                        current_font_size = *size;
                    } else if let Some(Object::Integer(size)) = operation.operands.get(1) {
                        current_font_size = *size as f32;
                    }
                }
                "Tj" => {
                    if let Some(Object::String(bytes, _)) = operation.operands.first() {
                        current_text.push_str(&String::from_utf8_lossy(bytes));
                    }
                }
                "TJ" => {
                    if let Some(Object::Array(array)) = operation.operands.first() {
                        for object in array {
                            match object {
                                Object::String(bytes, _) => {
                                    current_text.push_str(&String::from_utf8_lossy(bytes));
                                }
                                Object::Real(number) if *number < -50.0 => current_text.push(' '),
                                Object::Integer(number) if *number < -50 => current_text.push(' '),
                                _ => {}
                            }
                        }
                    }
                }
                "ET" | "Td" | "TD" | "Tm" | "T*" if !current_text.trim().is_empty() => {
                    let text = current_text.trim().to_string();
                    extracted_chars += text.chars().count();
                    *font_sizes
                        .entry((current_font_size * 10.0) as i32)
                        .or_insert(0) += 1;
                    blocks.push(TextBlock {
                        text,
                        font_size: current_font_size,
                    });
                    current_text.clear();

                    if extracted_chars >= MAX_EXTRACTED_CHARS {
                        truncated = true;
                        break 'pages;
                    }
                }
                _ => {}
            }
        }

        if !current_text.trim().is_empty() && !truncated {
            let text = current_text.trim().to_string();
            extracted_chars += text.chars().count();
            *font_sizes
                .entry((current_font_size * 10.0) as i32)
                .or_insert(0) += 1;
            blocks.push(TextBlock {
                text,
                font_size: current_font_size,
            });
        }
    }

    if blocks.is_empty() {
        if failed_pages > 0 {
            return Err(format!(
                "no se pudo extraer contenido de {failed_pages} página(s) del PDF"
            ));
        }
        return Ok(format!("{OCR_MARKER}\n\n{OCR_MESSAGE}"));
    }

    let base_font_size = most_common_font_size(&font_sizes);
    let total_chars: usize = blocks.iter().map(|block| block.text.chars().count()).sum();

    if total_chars < MIN_TEXT_CHARS {
        let mut output = format!("{OCR_MARKER}\n\n{OCR_MESSAGE}");
        output.push_str("\n\n");
        output.push_str(&render_markdown(&blocks, base_font_size));
        return Ok(output);
    }

    let replacement_chars = blocks
        .iter()
        .flat_map(|block| block.text.chars())
        .filter(|character| *character == '\u{FFFD}')
        .count();

    if replacement_chars * 3 > total_chars {
        return Err(
            "el PDF usa fuentes CID sin mapa ToUnicode; el texto extraído no es fiable".to_string(),
        );
    }

    let mut markdown = render_markdown(&blocks, base_font_size);
    if truncated {
        markdown.push_str(&format!(
            "\n\n<!-- BGUST_WARNING: texto truncado en {MAX_EXTRACTED_CHARS} caracteres -->"
        ));
    }

    Ok(markdown)
}

fn most_common_font_size(font_sizes: &HashMap<i32, i32>) -> f32 {
    let mut base_font_size = 12.0f32;
    let mut max_count = 0;
    for (size, count) in font_sizes {
        if *count > max_count {
            max_count = *count;
            base_font_size = *size as f32 / 10.0;
        }
    }
    base_font_size
}

fn render_markdown(blocks: &[TextBlock], base_font_size: f32) -> String {
    let mut markdown = String::new();

    for block in blocks {
        let size_diff = block.font_size - base_font_size;
        let prefix = if size_diff >= 8.0 {
            "# "
        } else if size_diff >= 4.0 {
            "## "
        } else if size_diff >= 1.5 {
            "### "
        } else {
            ""
        };

        markdown.push_str(prefix);
        markdown.push_str(&block.text);
        markdown.push_str("\n\n");
    }

    markdown.trim().to_string()
}

#[cfg(test)]
mod tests {
    use super::{most_common_font_size, render_markdown, TextBlock};
    use std::collections::HashMap;

    #[test]
    fn picks_dominant_font_size() {
        let mut sizes = HashMap::new();
        sizes.insert(120, 10);
        sizes.insert(240, 2);
        assert!((most_common_font_size(&sizes) - 12.0).abs() < f32::EPSILON);
    }

    #[test]
    fn renders_headings_from_font_size() {
        let blocks = vec![
            TextBlock {
                text: "Título".to_string(),
                font_size: 24.0,
            },
            TextBlock {
                text: "Cuerpo".to_string(),
                font_size: 12.0,
            },
        ];
        let markdown = render_markdown(&blocks, 12.0);
        assert!(markdown.starts_with("# Título"));
        assert!(markdown.contains("\n\nCuerpo"));
    }
}
