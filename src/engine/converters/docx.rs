use crate::engine::converters::{
    read_zip_entry_limited, render_markdown_table, validate_zip_archive,
};
use crate::engine::limits::MAX_XML_BYTES;
use quick_xml::escape::unescape;
use quick_xml::events::Event;
use quick_xml::reader::Reader;
use std::fs::File;
use zip::ZipArchive;

fn push_text(target: &mut String, raw: &str) {
    match unescape(raw) {
        Ok(text) => target.push_str(&text),
        Err(_) => target.push_str(raw),
    }
}

pub fn convert_docx(file: File) -> Result<String, String> {
    let mut archive = ZipArchive::new(file).map_err(|e| e.to_string())?;
    validate_zip_archive(&mut archive)?;
    let document_xml = read_zip_entry_limited(&mut archive, "word/document.xml", MAX_XML_BYTES)?;

    let mut reader = Reader::from_str(&document_xml);
    reader.config_mut().trim_text(true);

    let mut markdown = String::new();
    let mut current_text = String::new();
    let mut is_heading = false;
    let mut heading_level: usize = 0;
    // DOCX permite tablas anidadas. Se aplanan (el texto se conserva) en vez
    // de resetear el estado de la tabla exterior y perder su contenido.
    let mut table_depth: usize = 0;
    let mut table_rows: Vec<Vec<String>> = Vec::new();
    let mut current_row: Vec<String> = Vec::new();

    loop {
        match reader.read_event() {
            Ok(Event::Start(event)) => match event.name().as_ref() {
                "w:tbl" => {
                    table_depth += 1;
                    if table_depth == 1 {
                        table_rows.clear();
                    }
                }
                "w:tr" => {
                    if table_depth == 1 {
                        current_row.clear();
                    }
                }
                "w:tc" => {
                    if table_depth == 1 {
                        current_text.clear();
                    }
                }
                "w:p" => {
                    if table_depth == 0 {
                        current_text.clear();
                        is_heading = false;
                        heading_level = 0;
                    }
                }
                "w:pStyle" => {
                    for attr in event.attributes().flatten() {
                        if attr.key.as_ref() != "w:val" {
                            continue;
                        }
                        let value = attr.value.as_ref();
                        if value.contains("Heading") || value.parse::<usize>().is_ok() {
                            is_heading = true;
                            heading_level =
                                value.chars().find_map(|c| c.to_digit(10)).unwrap_or(1) as usize;
                        } else if value == "a3" {
                            is_heading = true;
                            heading_level = 1;
                        }
                    }
                }
                _ => {}
            },
            Ok(Event::End(event)) => match event.name().as_ref() {
                "w:p" => {
                    if table_depth >= 1 {
                        if !current_text.trim().is_empty() {
                            current_text.push_str("<br>");
                        }
                    } else if !current_text.trim().is_empty() {
                        if is_heading {
                            markdown.push_str(&"#".repeat(heading_level.clamp(1, 6)));
                            markdown.push(' ');
                        }
                        markdown.push_str(current_text.trim());
                        markdown.push_str("\n\n");
                        current_text.clear();
                    }
                }
                "w:tc" => {
                    if table_depth == 1 {
                        let mut cell = current_text.trim().to_string();
                        while cell.ends_with("<br>") {
                            cell.truncate(cell.len() - "<br>".len());
                        }
                        current_row.push(cell);
                        current_text.clear();
                    }
                }
                "w:tr" => {
                    if table_depth == 1 {
                        table_rows.push(std::mem::take(&mut current_row));
                    }
                }
                "w:tbl" => {
                    if table_depth == 1 {
                        if !table_rows.is_empty() {
                            markdown.push_str(&render_markdown_table(&table_rows));
                            markdown.push('\n');
                        }
                        table_rows.clear();
                    }
                    table_depth = table_depth.saturating_sub(1);
                }
                _ => {}
            },
            Ok(Event::Text(event)) => push_text(&mut current_text, event.as_ref()),
            Ok(Event::Eof) => break,
            Err(e) => return Err(e.to_string()),
            _ => {}
        }
    }

    Ok(markdown.trim().to_string())
}
