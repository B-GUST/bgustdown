use crate::engine::converters::{markdown_separator, render_markdown_row};
use crate::engine::limits::{MAX_CSV_ROWS, MAX_SHEET_CELLS};
use csv::ReaderBuilder;
use std::fs::File;
use std::io::{Read, Seek, SeekFrom};

/// Detecta el delimitador más probable mirando la primera línea y contando
/// separadores fuera de comillas. Evita que TSV o CSV con `;` se lean como una
/// única columna.
fn detect_delimiter(file: &mut File) -> Result<u8, String> {
    file.seek(SeekFrom::Start(0)).map_err(|e| e.to_string())?;
    let mut buffer = [0u8; 8192];
    let read = file.read(&mut buffer).map_err(|e| e.to_string())?;
    let sample = String::from_utf8_lossy(&buffer[..read]);
    let first_line = sample.lines().next().unwrap_or("");

    let mut best = (b',', 0usize);
    for &candidate in b",;\t|" {
        let mut count = 0usize;
        let mut quoted = false;
        for byte in first_line.bytes() {
            match byte {
                b'"' => quoted = !quoted,
                value if value == candidate && !quoted => count += 1,
                _ => {}
            }
        }
        if count > best.1 {
            best = (candidate, count);
        }
    }

    file.seek(SeekFrom::Start(0)).map_err(|e| e.to_string())?;
    Ok(best.0)
}

/// Convierte CSV a Markdown fila a fila.
///
/// No se acumulan todas las filas: el pico de memoria queda acotado por una
/// fila y la cadena de salida, no por el archivo completo.
pub fn convert_csv(mut file: File) -> Result<String, String> {
    let delimiter = detect_delimiter(&mut file)?;

    let mut reader = ReaderBuilder::new()
        .has_headers(false)
        .flexible(true)
        .delimiter(delimiter)
        .from_reader(file);

    let mut markdown = String::new();
    let mut width = 0usize;
    let mut row_count = 0usize;
    let mut cells = 0usize;

    for result in reader.records() {
        let record = result.map_err(|e| e.to_string())?;

        if row_count >= MAX_CSV_ROWS {
            return Err(format!("CSV excede el límite de {MAX_CSV_ROWS} filas"));
        }

        cells = cells.saturating_add(record.len());
        if cells > MAX_SHEET_CELLS {
            return Err(format!("CSV excede el límite de {MAX_SHEET_CELLS} celdas"));
        }

        let row: Vec<String> = record.iter().map(str::to_string).collect();
        if row_count == 0 {
            width = row.len();
            if width == 0 {
                continue;
            }
            markdown.push_str(&render_markdown_row(&row, width));
            markdown.push_str(&markdown_separator(width));
        } else {
            markdown.push_str(&render_markdown_row(&row, width));
        }
        row_count += 1;
    }

    Ok(markdown.trim().to_string())
}

#[cfg(test)]
mod tests {
    use super::{convert_csv, detect_delimiter};
    use std::fs::File;
    use std::io::Write;

    fn temp_file(contents: &str) -> std::path::PathBuf {
        let path = std::env::temp_dir().join(format!(
            "bgustdown-csv-{}-{}.csv",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .expect("reloj")
                .as_nanos()
        ));
        let mut file = std::fs::File::create(&path).expect("crear temporal");
        file.write_all(contents.as_bytes()).expect("escribir");
        path
    }

    fn open(path: &std::path::Path) -> File {
        File::open(path).expect("abrir temporal")
    }

    #[test]
    fn detects_semicolon_delimiter() {
        let path = temp_file("a;b;c\n1;2;3\n");
        let mut file = open(&path);
        let delimiter = detect_delimiter(&mut file).expect("detectar");
        let _ = std::fs::remove_file(path);
        assert_eq!(delimiter, b';');
    }

    #[test]
    fn detects_tab_delimiter() {
        let path = temp_file("a\tb\n1\t2\n");
        let mut file = open(&path);
        let delimiter = detect_delimiter(&mut file).expect("detectar");
        let _ = std::fs::remove_file(path);
        assert_eq!(delimiter, b'\t');
    }

    #[test]
    fn defaults_to_comma() {
        let path = temp_file("solo_una_columna\nvalor\n");
        let mut file = open(&path);
        let delimiter = detect_delimiter(&mut file).expect("detectar");
        let _ = std::fs::remove_file(path);
        assert_eq!(delimiter, b',');
    }

    #[test]
    fn streams_ragged_rows() {
        let path = temp_file("a,b\n1\n2,3,4\n");
        let markdown = convert_csv(open(&path)).expect("convertir");
        let _ = std::fs::remove_file(path);
        assert!(markdown.contains("| a | b |"));
        assert!(markdown.contains("| 1 |  |"));
        assert!(markdown.contains("| 2 | 3 |"));
    }
}
