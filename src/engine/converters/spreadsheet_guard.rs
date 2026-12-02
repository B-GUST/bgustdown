//! Comprobación previa de dimensiones de hojas de cálculo.
//!
//! calamine construye un rango denso antes de que podamos aplicar nuestro
//! propio límite de celdas. Aunque 0.39 ya acota ese rango a 100M celdas, eso
//! todavía permite cientos de MB por hoja. Aquí inspeccionamos el XML de
//! XLSX/ODS *antes* de llamar a calamine y rechazamos cualquier hoja cuya
//! extensión implícita supere `MAX_SHEET_CELLS`. El parser nunca ve la
//! entrada maliciosa.
//!
//! El escaneo usa `quick-xml` en lugar de buscar subcadenas: XML permite
//! comillas simples, espacios alrededor de `=` y prefijos de espacio de
//! nombres, y una búsqueda textual ingenua se puede evadir con esas variantes.

use crate::engine::converters::validate_zip_archive;
use crate::engine::limits::{MAX_SHEET_CELLS, MAX_XML_BYTES};
use quick_xml::events::{BytesStart, Event};
use quick_xml::reader::Reader;
use quick_xml::XmlVersion;
use std::collections::HashSet;
use std::fs::File;
use std::io::{Read, Seek, SeekFrom};
use zip::ZipArchive;

const MAX_ROWS: usize = 1_048_576;
const MAX_COLUMNS: usize = 16_384;

fn local_name(name: &str) -> &str {
    match name.rfind(':') {
        Some(index) => &name[index + 1..],
        None => name,
    }
}

fn attribute(event: &BytesStart<'_>, local: &str) -> Option<String> {
    for attribute in event.attributes().with_checks(false).flatten() {
        if local_name(attribute.key.as_ref()) != local {
            continue;
        }
        return attribute
            .normalized_value(XmlVersion::Implicit1_0)
            .ok()
            .map(|value| value.into_owned())
            .or_else(|| Some(attribute.value.to_string()));
    }
    None
}

fn parse_usize(value: Option<String>) -> Option<usize> {
    value.and_then(|value| value.parse::<usize>().ok())
}

/// Convierte `XFD1048576` en `(fila, columna)` 1-based.
fn parse_cell_ref(reference: &str) -> Option<(u32, u32)> {
    let normalized: String = reference
        .trim()
        .chars()
        .filter(|character| *character != '$')
        .collect();
    let split = normalized.find(|character: char| character.is_ascii_digit())?;
    let (columns, rows) = normalized.split_at(split);
    if columns.is_empty()
        || columns.len() > 3
        || !columns.bytes().all(|byte| byte.is_ascii_uppercase())
    {
        return None;
    }

    let row = rows.parse::<u32>().ok()?;
    let mut column = 0u32;
    for byte in columns.bytes() {
        column = column
            .checked_mul(26)?
            .checked_add((byte - b'A' + 1) as u32)?;
    }
    Some((row, column))
}

fn update_range(value: &str, max_row: &mut u32, max_column: &mut u32) {
    for part in value.split(':') {
        if let Some((row, column)) = parse_cell_ref(part) {
            *max_row = (*max_row).max(row);
            *max_column = (*max_column).max(column);
        }
    }
}

fn check_dimensions(row: u32, column: u32, sheet: &str) -> Result<(), String> {
    if row > MAX_ROWS as u32 || column > MAX_COLUMNS as u32 {
        return Err(format!(
            "{sheet}: celda fuera de los límites del formato (fila {row}, columna {column})"
        ));
    }

    let cells = (row as usize).saturating_mul(column as usize);
    if cells > MAX_SHEET_CELLS {
        return Err(format!(
            "{sheet}: {row}x{column} implica {cells} celdas y excede el límite de {MAX_SHEET_CELLS}"
        ));
    }
    Ok(())
}

fn read_limited<R: std::io::Read>(reader: &mut R) -> Result<String, String> {
    let mut raw = Vec::new();
    reader
        .take(MAX_XML_BYTES + 1)
        .read_to_end(&mut raw)
        .map_err(|error| format!("no se pudo leer la hoja: {error}"))?;

    if raw.len() as u64 > MAX_XML_BYTES {
        return Err("la hoja excede el límite de XML descomprimido".to_string());
    }
    Ok(String::from_utf8_lossy(&raw).into_owned())
}

fn scan_xlsx_sheet(xml: &str, sheet: &str) -> Result<(), String> {
    let mut reader = Reader::from_str(xml);
    reader.config_mut().trim_text(true);

    let mut max_row = 0u32;
    let mut max_column = 0u32;
    let mut row_count = 0u32;
    let mut current_row_cells = 0u32;

    loop {
        let event = reader
            .read_event()
            .map_err(|error| format!("XML de hoja inválido: {error}"))?;

        match event {
            Event::Start(ref element) | Event::Empty(ref element) => {
                let empty = matches!(&event, Event::Empty(_));
                match local_name(element.name().as_ref()) {
                    "dimension" => {
                        if let Some(value) = attribute(element, "ref") {
                            update_range(&value, &mut max_row, &mut max_column);
                        }
                    }
                    "row" => {
                        row_count = row_count.saturating_add(1);
                        max_row = max_row.max(row_count);
                        if let Some(value) = attribute(element, "r") {
                            if let Ok(row) = value.parse::<u32>() {
                                max_row = max_row.max(row);
                            }
                        }
                        current_row_cells = 0;
                        if empty {
                            max_column = max_column.max(current_row_cells);
                        }
                    }
                    "c" => {
                        current_row_cells = current_row_cells.saturating_add(1);
                        if let Some(value) = attribute(element, "r") {
                            if let Some((row, column)) = parse_cell_ref(&value) {
                                max_row = max_row.max(row);
                                max_column = max_column.max(column);
                            }
                        }
                        if empty {
                            max_column = max_column.max(current_row_cells);
                        }
                    }
                    _ => {}
                }
            }
            Event::End(ref element) => {
                if local_name(element.name().as_ref()) == "row" {
                    max_column = max_column.max(current_row_cells);
                    current_row_cells = 0;
                }
            }
            Event::Eof => break,
            _ => {}
        }
    }

    if max_row == 0 || max_column == 0 {
        return Ok(());
    }
    check_dimensions(max_row, max_column, sheet)
}

fn check_ods_table(
    table_number: usize,
    declared_columns: usize,
    max_columns: usize,
    total_rows: usize,
) -> Result<(), String> {
    let columns = declared_columns.max(max_columns).max(1);
    if columns > MAX_COLUMNS {
        return Err(format!(
            "tabla ODS #{table_number}: {columns} columnas exceden el límite de {MAX_COLUMNS}"
        ));
    }
    if total_rows > MAX_ROWS {
        return Err(format!(
            "tabla ODS #{table_number}: {total_rows} filas exceden el límite de {MAX_ROWS}"
        ));
    }

    let cells = total_rows.saturating_mul(columns);
    if cells > MAX_SHEET_CELLS {
        return Err(format!(
            "tabla ODS #{table_number}: {total_rows}x{columns} excede el límite de {MAX_SHEET_CELLS} celdas"
        ));
    }
    Ok(())
}

fn scan_ods(xml: &str) -> Result<(), String> {
    let mut reader = Reader::from_str(xml);
    reader.config_mut().trim_text(true);

    let mut table_number = 0usize;
    let mut in_table = false;
    let mut declared_columns = 0usize;
    let mut max_columns = 0usize;
    let mut total_rows = 0usize;
    let mut current_row_cells = 0usize;
    let mut current_row_repeat = 1usize;

    loop {
        let event = reader
            .read_event()
            .map_err(|error| format!("XML ODS inválido: {error}"))?;

        match event {
            Event::Start(ref element) | Event::Empty(ref element) => {
                let empty = matches!(&event, Event::Empty(_));
                match local_name(element.name().as_ref()) {
                    "table" => {
                        if !empty {
                            table_number += 1;
                            in_table = true;
                            declared_columns = 0;
                            max_columns = 0;
                            total_rows = 0;
                            current_row_cells = 0;
                            current_row_repeat = 1;
                        }
                    }
                    "table-column" if in_table => {
                        let repeat = parse_usize(attribute(element, "number-columns-repeated"))
                            .unwrap_or(1)
                            .min(MAX_SHEET_CELLS + 1);
                        declared_columns = declared_columns.saturating_add(repeat);
                        max_columns = max_columns.max(declared_columns);
                        if declared_columns > MAX_COLUMNS {
                            return Err(format!(
                                "tabla ODS #{table_number}: {declared_columns} columnas exceden el límite de {MAX_COLUMNS}"
                            ));
                        }
                    }
                    "table-row" if in_table => {
                        current_row_repeat =
                            parse_usize(attribute(element, "number-rows-repeated"))
                                .unwrap_or(1)
                                .min(MAX_SHEET_CELLS + 1);
                        current_row_cells = 0;
                        if empty {
                            total_rows = total_rows.saturating_add(current_row_repeat);
                            max_columns = max_columns.max(declared_columns);
                            check_ods_table(
                                table_number,
                                declared_columns,
                                max_columns,
                                total_rows,
                            )?;
                        }
                    }
                    "table-cell" | "covered-table-cell" if in_table => {
                        let repeat = parse_usize(attribute(element, "number-columns-repeated"))
                            .unwrap_or(1)
                            .min(MAX_SHEET_CELLS + 1);
                        current_row_cells = current_row_cells.saturating_add(repeat);
                        max_columns = max_columns.max(declared_columns.max(current_row_cells));
                        if current_row_cells > MAX_COLUMNS {
                            return Err(format!(
                                "tabla ODS #{table_number}: {current_row_cells} columnas exceden el límite de {MAX_COLUMNS}"
                            ));
                        }
                    }
                    _ => {}
                }
            }
            Event::End(ref element) => match local_name(element.name().as_ref()) {
                "table-row" if in_table => {
                    total_rows = total_rows.saturating_add(current_row_repeat);
                    max_columns = max_columns.max(declared_columns.max(current_row_cells));
                    check_ods_table(table_number, declared_columns, max_columns, total_rows)?;
                    current_row_cells = 0;
                    current_row_repeat = 1;
                }
                "table" if in_table => {
                    check_ods_table(table_number, declared_columns, max_columns, total_rows)?;
                    in_table = false;
                }
                _ => {}
            },
            Event::Eof => break,
            _ => {}
        }
    }

    Ok(())
}

/// Normaliza una ruta de entrada ZIP o Target de `.rels` a minúsculas con `/`.
fn normalize_ooxml_path(base_dir: &str, raw_target: &str) -> String {
    let cleaned = raw_target.trim().replace('\\', "/");
    let combined = if let Some(stripped) = cleaned.strip_prefix('/') {
        stripped.to_string()
    } else if base_dir.is_empty() {
        cleaned
    } else {
        format!("{base_dir}/{cleaned}")
    };

    let mut segments: Vec<&str> = Vec::new();
    for segment in combined.split('/') {
        match segment {
            "" | "." => {}
            ".." => {
                segments.pop();
            }
            part => segments.push(part),
        }
    }
    segments.join("/").to_ascii_lowercase()
}

/// Extrae los targets de hojas declarados en `xl/_rels/workbook.xml.rels`.
/// OOXML permite nombrar hojas fuera de `xl/worksheets/sheet*.xml`; resolver
/// las relaciones impide evadir el preflight renombrando las hojas.
fn parse_workbook_sheet_targets(rels_xml: &str) -> HashSet<String> {
    let mut targets = HashSet::new();
    let mut reader = Reader::from_str(rels_xml);
    reader.config_mut().trim_text(true);

    loop {
        match reader.read_event() {
            Ok(Event::Start(ref element)) | Ok(Event::Empty(ref element)) => {
                if local_name(element.name().as_ref()) != "Relationship" {
                    continue;
                }
                let rel_type = attribute(element, "Type")
                    .unwrap_or_default()
                    .to_ascii_lowercase();
                if !rel_type.ends_with("/worksheet") {
                    continue;
                }
                if let Some(target) = attribute(element, "Target") {
                    targets.insert(normalize_ooxml_path("xl", &target));
                }
            }
            Ok(Event::Eof) | Err(_) => break,
            _ => {}
        }
    }

    targets
}

/// Rechaza hojas cuya extensión implícita haría que calamine asignara una
/// matriz densa desproporcionada. XLS/XLSB son CFB binario y no se pueden
/// pre-escanear: para esos formatos el límite lo impone el proceso confinado.
pub fn preflight_spreadsheet(file: &mut File, extension: &str) -> Result<(), String> {
    match extension {
        "xlsx" | "xlsm" => {
            file.seek(SeekFrom::Start(0))
                .map_err(|error| error.to_string())?;
            let mut archive = ZipArchive::new(file).map_err(|error| error.to_string())?;
            validate_zip_archive(&mut archive)?;

            let mut rel_targets = HashSet::new();
            for index in 0..archive.len() {
                let mut entry = archive.by_index(index).map_err(|error| error.to_string())?;
                let name = entry
                    .name()
                    .map_err(|error| format!("nombre de entrada ZIP no válido: {error}"))?
                    .to_string();
                if normalize_ooxml_path("", &name) == "xl/_rels/workbook.xml.rels" {
                    let xml = read_limited(&mut entry)?;
                    rel_targets.extend(parse_workbook_sheet_targets(&xml));
                    break;
                }
            }

            for index in 0..archive.len() {
                let mut entry = archive.by_index(index).map_err(|error| error.to_string())?;
                let name = entry
                    .name()
                    .map_err(|error| format!("nombre de entrada ZIP no válido: {error}"))?
                    .to_string();
                let normalized = normalize_ooxml_path("", &name);
                let is_worksheet = (normalized.starts_with("xl/worksheets/")
                    && normalized.ends_with(".xml"))
                    || rel_targets.contains(&normalized);
                if !is_worksheet {
                    continue;
                }

                let xml = read_limited(&mut entry)?;
                scan_xlsx_sheet(&xml, &name)?;
            }
            Ok(())
        }
        "ods" => {
            file.seek(SeekFrom::Start(0))
                .map_err(|error| error.to_string())?;
            let mut archive = ZipArchive::new(file).map_err(|error| error.to_string())?;
            validate_zip_archive(&mut archive)?;
            let mut entry = archive
                .by_name("content.xml")
                .map_err(|error| format!("no se encontró content.xml: {error}"))?;
            let xml = read_limited(&mut entry)?;
            scan_ods(&xml)
        }
        _ => Ok(()),
    }
}

#[cfg(test)]
mod tests {
    use super::{parse_cell_ref, preflight_spreadsheet, scan_ods, scan_xlsx_sheet};
    use std::io::Write;
    use zip::write::SimpleFileOptions;
    use zip::ZipWriter;

    fn temp_path(extension: &str) -> std::path::PathBuf {
        std::env::temp_dir().join(format!(
            "bgustdown-preflight-{}-{}.{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .expect("reloj")
                .as_nanos(),
            extension
        ))
    }

    fn write_zip(path: &std::path::Path, entries: &[(&str, &str)]) {
        let file = std::fs::File::create(path).expect("crear zip");
        let mut writer = ZipWriter::new(file);
        let options = SimpleFileOptions::default();
        for (name, contents) in entries {
            writer.start_file(*name, options).expect("entrada zip");
            writer.write_all(contents.as_bytes()).expect("escribir zip");
        }
        writer.finish().expect("cerrar zip");
    }

    #[test]
    fn parses_cell_references() {
        assert_eq!(parse_cell_ref("A1"), Some((1, 1)));
        assert_eq!(parse_cell_ref("$XFD$1048576"), Some((1_048_576, 16_384)));
        assert_eq!(parse_cell_ref("r1"), None);
        assert_eq!(parse_cell_ref("AAAA1"), None);
    }

    #[test]
    fn rejects_sparse_xlsx_before_parsing() {
        let xml = r#"<worksheet><dimension ref="A1:XFD1048576"/><sheetData><row r="1048576"><c r="XFD1048576"><v>1</v></c></row></sheetData></worksheet>"#;
        let error = scan_xlsx_sheet(xml, "sheet1.xml").expect_err("debe rechazarse");
        assert!(error.contains("celdas"));
    }

    #[test]
    fn accepts_normal_xlsx() {
        let xml = r#"<worksheet><dimension ref="A1:D20"/><sheetData><c r="D20"/></sheetData></worksheet>"#;
        scan_xlsx_sheet(xml, "sheet1.xml").expect("hoja normal");
    }

    #[test]
    fn rejects_single_quoted_xlsx_dimension() {
        let xml = r#"<worksheet><dimension ref = 'A1:XFD1048576'/></worksheet>"#;
        let error = scan_xlsx_sheet(xml, "sheet1.xml").expect_err("debe rechazarse");
        assert!(error.contains("celdas"));
    }

    #[test]
    fn rejects_cell_refs_without_dimension() {
        let xml = r#"<worksheet><sheetData><row r="1048576"><c r="XFD1048576"/></row></sheetData></worksheet>"#;
        let error = scan_xlsx_sheet(xml, "sheet1.xml").expect_err("debe rechazarse");
        assert!(error.contains("celdas"));
    }

    #[test]
    fn rejects_sparse_ods() {
        let xml = r#"<table:table table:name="Sparse"><table:table-column table:number-columns-repeated="16384"/><table:table-row table:number-rows-repeated="1048576"/></table:table>"#;
        scan_ods(xml).expect_err("debe rechazarse");
    }

    #[test]
    fn rejects_single_quoted_ods_repeats() {
        let xml = r#"<table:table table:name='Sparse'><table:table-column table:number-columns-repeated = '16384'/><table:table-row table:number-rows-repeated = '1048576'><table:table-cell/></table:table-row></table:table>"#;
        scan_ods(xml).expect_err("debe rechazarse");
    }

    #[test]
    fn accepts_normal_ods() {
        let xml = r#"<table:table table:name="Normal"><table:table-column table:number-columns-repeated="4"/><table:table-row><table:table-cell/></table:table-row></table:table>"#;
        scan_ods(xml).expect("tabla normal");
    }

    #[test]
    fn preflight_rejects_single_quoted_xlsx_archive() {
        let path = temp_path("xlsx");
        write_zip(
            &path,
            &[(
                "xl/worksheets/sheet1.xml",
                r#"<worksheet><dimension ref='A1:XFD1048576'/></worksheet>"#,
            )],
        );
        let error =
            preflight_spreadsheet(&mut std::fs::File::open(&path).expect("abrir zip"), "xlsx")
                .expect_err("debe rechazarse");
        let _ = std::fs::remove_file(path);
        assert!(error.contains("celdas"));
    }

    #[test]
    fn preflight_rejects_single_quoted_ods_archive() {
        let path = temp_path("ods");
        write_zip(
            &path,
            &[(
                "content.xml",
                r#"<table:table table:name='Sparse'><table:table-column table:number-columns-repeated = '16384'/><table:table-row table:number-rows-repeated = '1048576'/></table:table>"#,
            )],
        );
        let error =
            preflight_spreadsheet(&mut std::fs::File::open(&path).expect("abrir zip"), "ods")
                .expect_err("debe rechazarse");
        let _ = std::fs::remove_file(path);
        assert!(error.contains("excede") || error.contains("columnas"));
    }

    #[test]
    fn preflight_rejects_custom_named_xlsx_worksheet_via_rels() {
        let path = temp_path("xlsx");
        write_zip(
            &path,
            &[
                (
                    "xl/_rels/workbook.xml.rels",
                    r#"<Relationships><Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/worksheet" Target="custom/hoja_oculta.xml"/></Relationships>"#,
                ),
                (
                    "xl/custom/hoja_oculta.xml",
                    r#"<worksheet><dimension ref="A1:XFD1048576"/></worksheet>"#,
                ),
            ],
        );
        let error =
            preflight_spreadsheet(&mut std::fs::File::open(&path).expect("abrir zip"), "xlsx")
                .expect_err("debe rechazarse aunque no se llame sheet*.xml");
        let _ = std::fs::remove_file(path);
        assert!(error.contains("celdas"));
    }
}
