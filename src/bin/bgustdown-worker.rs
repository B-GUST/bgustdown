//! Proceso hijo de conversión. Se ejecuta con RLIMIT_AS y timeout desde
//! `src/sandbox.rs`. Nunca entra en el sandbox (evita recursión).
//!
//! Incluye el núcleo por ruta en lugar de enlazar la librería NAPI: así el
//! worker es un binario Rust normal y no depende de símbolos de Node.

// El worker solo usa la parte de conversión del motor; el resto de módulos
// (segmentación NLP, exportación de datasets) se incluye por simplicidad.
#![allow(dead_code)]

#[path = "../engine/mod.rs"]
mod engine;

use std::io::{self, Write};

fn main() {
    let document = match std::env::args().nth(1) {
        Some(path) => path,
        None => {
            eprintln!("uso: bgustdown-worker <documento>");
            std::process::exit(2);
        }
    };

    match engine::convert_document(&document) {
        Ok(markdown) => {
            if io::stdout().write_all(markdown.as_bytes()).is_err() {
                std::process::exit(3);
            }
        }
        Err(error) => {
            eprintln!("{error}");
            std::process::exit(1);
        }
    }
}
