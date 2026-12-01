use crate::converters::render_markdown_table;
use crate::limits::{MAX_CSV_ROWS, MAX_SHEET_CELLS};
use csv::ReaderBuilder;
use std::fs::File;
use std::io::Read;

/// Detecta el delimitador más probable mirando la primera línea y contando
/// separadores fuera de comillas. Evita que TSV o CSV con `;` se lean como una
/// única columna.
fn detect_delimiter(path: &str) -> Result<u8, String> {
    let mut file = File::open(path).map_err(|e| e.to_string())?;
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

    Ok(best.0)
}

pub fn convert_csv(path: &str) -> Result<String, String> {
    let delimiter = detect_delimiter(path)?;

    let mut reader = ReaderBuilder::new()
        .has_headers(false)
        .flexible(true)
        .delimiter(delimiter)
        .from_path(path)
        .map_err(|e| e.to_string())?;

    let mut rows: Vec<Vec<String>> = Vec::new();
    let mut cells = 0usize;

    for result in reader.records() {
        let record = result.map_err(|e| e.to_string())?;

        if rows.len() >= MAX_CSV_ROWS {
            return Err(format!("CSV excede el límite de {MAX_CSV_ROWS} filas"));
        }

        cells = cells.saturating_add(record.len());
        if cells > MAX_SHEET_CELLS {
            return Err(format!("CSV excede el límite de {MAX_SHEET_CELLS} celdas"));
        }

        rows.push(record.iter().map(str::to_string).collect());
    }

    if rows.is_empty() {
        return Ok(String::new());
    }

    Ok(render_markdown_table(&rows).trim().to_string())
}

#[cfg(test)]
mod tests {
    use super::detect_delimiter;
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

    #[test]
    fn detects_semicolon_delimiter() {
        let path = temp_file("a;b;c\n1;2;3\n");
        let delimiter = detect_delimiter(path.to_str().expect("utf8")).expect("detectar");
        let _ = std::fs::remove_file(path);
        assert_eq!(delimiter, b';');
    }

    #[test]
    fn detects_tab_delimiter() {
        let path = temp_file("a\tb\n1\t2\n");
        let delimiter = detect_delimiter(path.to_str().expect("utf8")).expect("detectar");
        let _ = std::fs::remove_file(path);
        assert_eq!(delimiter, b'\t');
    }

    #[test]
    fn defaults_to_comma() {
        let path = temp_file("solo_una_columna\nvalor\n");
        let delimiter = detect_delimiter(path.to_str().expect("utf8")).expect("detectar");
        let _ = std::fs::remove_file(path);
        assert_eq!(delimiter, b',');
    }
}
