pub mod csv_conv;
pub mod dataset_builder;
pub mod docx;
pub mod excel;
pub mod odt;
pub mod pdf_conv;
pub mod spreadsheet_guard;

use crate::engine::limits::{MAX_ZIP_ENTRIES, MAX_ZIP_UNCOMPRESSED_BYTES};
use std::io::{Read, Seek};
use zip::ZipArchive;

/// Valida el directorio central de un ZIP antes de recorrerlo.
///
/// `entry.size()` es el tamaño declarado y no se usa para reservar memoria; se
/// usa solo como cota agregada. La lectura de cada entrada sigue limitada con
/// `Read::take`, de modo que una cabecera mentirosa no evita el corte real.
pub(crate) fn validate_zip_archive<R: Read + Seek>(
    archive: &mut ZipArchive<R>,
) -> Result<(), String> {
    if archive.len() > MAX_ZIP_ENTRIES {
        return Err(format!(
            "el ZIP contiene {} entradas; el máximo es {MAX_ZIP_ENTRIES}",
            archive.len()
        ));
    }

    let mut declared_total = 0u64;
    for index in 0..archive.len() {
        let entry = archive
            .by_index(index)
            .map_err(|error| format!("entrada ZIP inválida: {error}"))?;
        declared_total = declared_total.saturating_add(entry.size());
    }

    if declared_total > MAX_ZIP_UNCOMPRESSED_BYTES {
        return Err(format!(
            "el ZIP declara {declared_total} bytes descomprimidos; el máximo es {MAX_ZIP_UNCOMPRESSED_BYTES}"
        ));
    }

    Ok(())
}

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

/// Renderiza una fila con un ancho fijo. Las celdas faltantes se rellenan.
pub(crate) fn render_markdown_row(row: &[String], width: usize) -> String {
    let mut markdown = String::with_capacity(width * 8);
    markdown.push('|');
    for column in 0..width {
        markdown.push(' ');
        markdown.push_str(&escape_cell(
            row.get(column).map(String::as_str).unwrap_or(""),
        ));
        markdown.push_str(" |");
    }
    markdown.push('\n');
    markdown
}

/// Separador de cabecera para una tabla Markdown.
pub(crate) fn markdown_separator(width: usize) -> String {
    let mut separator = String::with_capacity(width * 6);
    separator.push('|');
    for _ in 0..width {
        separator.push_str(" --- |");
    }
    separator.push('\n');
    separator
}

/// Renderiza filas como tabla Markdown. La primera fila se usa como cabecera.
pub(crate) fn render_markdown_table(rows: &[Vec<String>]) -> String {
    let width = rows.iter().map(Vec::len).max().unwrap_or(0);
    if width == 0 {
        return String::new();
    }

    let mut markdown = String::new();
    for (index, row) in rows.iter().enumerate() {
        markdown.push_str(&render_markdown_row(row, width));
        if index == 0 {
            markdown.push_str(&markdown_separator(width));
        }
    }
    markdown
}

#[cfg(test)]
mod tests {
    use super::{escape_cell, read_zip_entry_limited, render_markdown_table, validate_zip_archive};
    use std::io::Write;
    use zip::write::SimpleFileOptions;
    use zip::{ZipArchive, ZipWriter};

    fn temp_zip(name: &str) -> std::path::PathBuf {
        std::env::temp_dir().join(format!(
            "bgustdown-zip-{}-{}-{}.zip",
            std::process::id(),
            name,
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .expect("reloj")
                .as_nanos()
        ))
    }

    #[test]
    fn read_zip_entry_stops_at_limit() {
        let path = temp_zip("limit");
        let file = std::fs::File::create(&path).expect("crear zip");
        let mut writer = ZipWriter::new(file);
        writer
            .start_file("big.txt", SimpleFileOptions::default())
            .expect("entrada");
        writer.write_all(&vec![b'a'; 2048]).expect("escribir");
        writer.finish().expect("cerrar zip");

        let file = std::fs::File::open(&path).expect("abrir zip");
        let mut archive = ZipArchive::new(file).expect("leer zip");
        let error = read_zip_entry_limited(&mut archive, "big.txt", 1024)
            .expect_err("debe cortar la entrada");
        let _ = std::fs::remove_file(&path);
        assert!(error.contains("excede el límite"));
    }

    #[test]
    fn validate_zip_archive_rejects_entry_bomb() {
        let path = temp_zip("entries");
        let file = std::fs::File::create(&path).expect("crear zip");
        let mut writer = ZipWriter::new(file);
        for index in 0..=super::MAX_ZIP_ENTRIES {
            writer
                .start_file(format!("entry-{index}.txt"), SimpleFileOptions::default())
                .expect("entrada");
        }
        writer.finish().expect("cerrar zip");

        let file = std::fs::File::open(&path).expect("abrir zip");
        let mut archive = ZipArchive::new(file).expect("leer zip");
        let error = validate_zip_archive(&mut archive).expect_err("debe rechazar el ZIP");
        let _ = std::fs::remove_file(&path);
        assert!(error.contains("entradas"));
    }

    #[test]
    fn validate_zip_archive_accepts_normal_archive() {
        let path = temp_zip("normal");
        let file = std::fs::File::create(&path).expect("crear zip");
        let mut writer = ZipWriter::new(file);
        writer
            .start_file("word/document.xml", SimpleFileOptions::default())
            .expect("entrada");
        writer.write_all(b"<document/>").expect("escribir");
        writer.finish().expect("cerrar zip");

        let file = std::fs::File::open(&path).expect("abrir zip");
        let mut archive = ZipArchive::new(file).expect("leer zip");
        let result = validate_zip_archive(&mut archive);
        let _ = std::fs::remove_file(&path);
        result.expect("el ZIP normal debe aceptarse");
    }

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
