pub mod csv_conv;
pub mod dataset_builder;
pub mod docx;
pub mod excel;
pub mod odt;
pub mod pdf_conv;

use std::io::{Read, Seek};
use zip::ZipArchive;

/// Lee una entrada de un ZIP aplicando un tope al tamaño descomprimido.
///
/// `Read::take` corta la descompresión en `max_bytes + 1`, así que una bomba
/// ZIP no llega a materializarse en memoria. No se usa el tamaño declarado en
/// la cabecera porque un atacante puede mentir sobre él.
pub(crate) fn read_zip_entry_limited<R: Read + Seek>(
    archive: &mut ZipArchive<R>,
    name: &str,
    max_bytes: u64,
) -> Result<String, String> {
    let file = archive
        .by_name(name)
        .map_err(|e| format!("no se encontró la entrada `{name}`: {e}"))?;

    let mut raw = Vec::new();
    file.take(max_bytes + 1)
        .read_to_end(&mut raw)
        .map_err(|e| format!("no se pudo leer `{name}`: {e}"))?;

    if raw.len() as u64 > max_bytes {
        return Err(format!(
            "`{name}` excede el límite de {max_bytes} bytes descomprimidos"
        ));
    }

    String::from_utf8(raw).map_err(|_| format!("`{name}` no contiene UTF-8 válido"))
}

/// Escapa una celda para que no rompa una tabla Markdown.
pub(crate) fn escape_cell(cell: &str) -> String {
    cell.replace('\\', "\\\\")
        .replace('|', "\\|")
        .replace('\r', "")
        .replace('\n', "<br>")
}

/// Renderiza filas como tabla Markdown. La primera fila se usa como cabecera.
pub(crate) fn render_markdown_table(rows: &[Vec<String>]) -> String {
    let width = rows.iter().map(Vec::len).max().unwrap_or(0);
    if width == 0 {
        return String::new();
    }

    let mut markdown = String::new();
    for (index, row) in rows.iter().enumerate() {
        markdown.push('|');
        for column in 0..width {
            markdown.push(' ');
            markdown.push_str(&escape_cell(
                row.get(column).map(String::as_str).unwrap_or(""),
            ));
            markdown.push_str(" |");
        }
        markdown.push('\n');

        if index == 0 {
            markdown.push('|');
            for _ in 0..width {
                markdown.push_str(" --- |");
            }
            markdown.push('\n');
        }
    }
    markdown
}

#[cfg(test)]
mod tests {
    use super::{escape_cell, render_markdown_table};

    #[test]
    fn escapes_pipes_and_newlines() {
        assert_eq!(escape_cell("a|b\nc"), "a\\|b<br>c");
    }

    #[test]
    fn renders_ragged_rows() {
        let rows = vec![
            vec!["h1".to_string(), "h2".to_string()],
            vec!["solo una".to_string()],
        ];
        let table = render_markdown_table(&rows);
        assert!(table.contains("| h1 | h2 |"));
        assert!(table.contains("| solo una |  |"));
    }

    #[test]
    fn renders_empty_table() {
        assert!(render_markdown_table(&[]).is_empty());
        assert!(render_markdown_table(&[vec![]]).is_empty());
    }
}
