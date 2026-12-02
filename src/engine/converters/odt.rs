use crate::engine::converters::{read_zip_entry_limited, validate_zip_archive};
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

pub fn convert_odt(file: File) -> Result<String, String> {
    let mut archive = ZipArchive::new(file).map_err(|e| e.to_string())?;
    validate_zip_archive(&mut archive)?;
    let content_xml = read_zip_entry_limited(&mut archive, "content.xml", MAX_XML_BYTES)?;

    let mut reader = Reader::from_str(&content_xml);
    reader.config_mut().trim_text(true);

    let mut markdown = String::new();
    let mut current_text = String::new();
    let mut heading_level: Option<usize> = None;

    loop {
        match reader.read_event() {
            Ok(Event::Start(event)) => match event.name().as_ref() {
                "text:h" => {
                    heading_level = Some(1);
                    for attr in event.attributes().flatten() {
                        if attr.key.as_ref() == "text:outline-level" {
                            heading_level = Some(
                                attr.value
                                    .as_ref()
                                    .parse::<usize>()
                                    .unwrap_or(1)
                                    .clamp(1, 6),
                            );
                        }
                    }
                    current_text.clear();
                }
                "text:p" => {
                    current_text.clear();
                    heading_level = None;
                }
                _ => {}
            },
            Ok(Event::Empty(event)) => match event.name().as_ref() {
                "text:tab" => current_text.push('\t'),
                "text:line-break" => current_text.push('\n'),
                "text:s" => {
                    let mut count = 1usize;
                    for attr in event.attributes().flatten() {
                        if attr.key.as_ref() == "text:c" {
                            count = attr
                                .value
                                .as_ref()
                                .parse::<usize>()
                                .unwrap_or(1)
                                .clamp(1, 1_000);
                        }
                    }
                    current_text.push_str(&" ".repeat(count));
                }
                _ => {}
            },
            Ok(Event::End(event)) => match event.name().as_ref() {
                "text:h" => {
                    if let Some(level) = heading_level {
                        markdown.push_str(&"#".repeat(level));
                        markdown.push(' ');
                    }
                    markdown.push_str(current_text.trim());
                    markdown.push_str("\n\n");
                    current_text.clear();
                }
                "text:p" if !current_text.trim().is_empty() => {
                    markdown.push_str(current_text.trim());
                    markdown.push_str("\n\n");
                    current_text.clear();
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
