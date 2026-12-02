# bgustdown

**The definitive high-performance document engine for the AI era, built for Rust.**

`bgustdown` is an industrial-grade data engineering library designed for large-scale document extraction and processing. Built from the ground up in Rust, it uses bounded parsing and `spawn_blocking` concurrency to convert complex formats—including PDF, DOCX, and XLSX—into structured Markdown and NLP-ready datasets.

## Installation

Add this to your `Cargo.toml`:

```toml
[dependencies]
bgustdown = "0.2.2"
```

## What's New in v0.2.2

- **Hardened sandbox worker:** Fail-closed child process execution with `RLIMIT_AS` (512 MB default, configurable via `BGUSTDOWN_WORKER_MEMORY_MB`), process-group timeout termination, and bounded output.
- **TOCTOU-free file open & preflight:** Single-open descriptor validation (`O_NOFOLLOW`), OOXML/ODS sparse-sheet preflight via `workbook.xml.rels`, and ZIP entry/byte caps.
- **Linux x64 prebuilt packages:** Official `linux-x64-gnu` and `linux-x64-musl` builds (macOS and Windows coming soon), zero Rust/npm advisories.

## Quick Start

```rust
use bgustdown::Bgustdown;

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    let client = Bgustdown::new()?;
    let markdown = client.convert("report.pdf".to_string()).await?;
    println!("{}", markdown);
    Ok(())
}
```

## License
Business Source License 1.1 (BUSL-1.1). Part of the BGUST ecosystem.
