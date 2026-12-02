use crate::engine::converters::escape_cell;
use crate::engine::limits::MAX_SHEET_CELLS;
use calamine::{Data, Ods, Reader, Sheets, Xls, Xlsb, Xlsx};
use std::fs::File;

/// Convierte una celda a texto. Las fechas se formatean como ISO en lugar de
/// exponer el número de serie de Excel, y los errores de fórmula se omiten.
fn cell_to_string(cell: &Data) -> String {
    match cell {
        Data::DateTime(datetime) => datetime
            .as_datetime()
            .map(|datetime| datetime.format("%Y-%m-%d %H:%M:%S").to_string())
            .unwrap_or_else(|| cell.to_string()),
        Data::Error(_) => String::new(),
        other => other.to_string(),
    }
}

/// Abre el libro con el lector exacto para la extensión ya validada. Evita
/// `open_workbook_auto_from_rs`, que exige `Clone` y no puede recibir un
/// `File` abierto una sola vez con `O_NOFOLLOW`.
fn open_workbook(file: File, extension: &str) -> Result<Sheets<File>, String> {
    match extension {
        "xls" => Xls::new(file).map(Sheets::Xls).map_err(|e| e.to_string()),
        "xlsx" | "xlsm" => Xlsx::new(file).map(Sheets::Xlsx).map_err(|e| e.to_string()),
        "xlsb" => Xlsb::new(file).map(Sheets::Xlsb).map_err(|e| e.to_string()),
        "ods" => Ods::new(file).map(Sheets::Ods).map_err(|e| e.to_string()),
        _ => Err(format!(
            "extensión de hoja de cálculo no soportada: {extension}"
        )),
    }
}

pub fn convert_excel(file: File, extension: &str) -> Result<String, String> {
    let mut workbook = open_workbook(file, extension)?;
    let sheet_names = workbook.sheet_names().to_vec();

    let mut markdown = String::new();
    let mut warnings: Vec<String> = Vec::new();
    let mut rendered_sheets = 0usize;

    for sheet_name in sheet_names {
        match workbook.worksheet_range(&sheet_name) {
            Ok(range) => {
                let width = range.width();
                let height = range.height();
                if width == 0 || height == 0 {
                    continue;
                }

                if width.saturating_mul(height) > MAX_SHEET_CELLS {
                    warnings.push(format!(
                        "hoja `{sheet_name}` omitida: {width}x{height} excede el límite de {MAX_SHEET_CELLS} celdas"
                    ));
                    continue;
                }

                markdown.push_str(&format!("## Sheet: {}\n\n", sheet_name));

                for (index, row) in range.rows().enumerate() {
                    markdown.push('|');
                    for column in 0..width {
                        markdown.push(' ');
                        let value = row.get(column).map(cell_to_string).unwrap_or_default();
                        markdown.push_str(&escape_cell(&value));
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
                markdown.push('\n');
                rendered_sheets += 1;
            }
            Err(error) => warnings.push(format!("hoja `{sheet_name}` omitida: {error}")),
        }
    }

    if rendered_sheets == 0 {
        if warnings.is_empty() {
            return Ok(String::new());
        }
        return Err(warnings.join("; "));
    }

    if !warnings.is_empty() {
        markdown.push_str(&format!("<!-- BGUST_WARNING: {} -->", warnings.join("; ")));
    }

    Ok(markdown.trim().to_string())
}
