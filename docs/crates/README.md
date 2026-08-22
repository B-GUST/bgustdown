# bgustdown

**The definitive high-performance document engine for the AI era, built for Rust.**

`bgustdown` is an industrial-grade data engineering library designed for large-scale document extraction and processing. Built from the ground up in Rust, it leverages native concurrency and Apache Arrow to convert complex formats—including PDF, DOCX, and XLSX—into structured Markdown and NLP-ready datasets in milliseconds.

## Installation

Add this to your `Cargo.toml`:

```toml
[dependencies]
bgustdown = "0.2.1"
```

## What's New in v0.2.1

- **OCR decoupled:** Scanned PDFs are detected and marked with `BGUST_OCR_REQUIRED`; OCR is delegated to the independent `bgustreadimg` service (BGUST ecosystem).
- **Lean dependencies:** Removed unused OCR/tokenizer/image dependencies for a lighter, faster build.

## Quick Start

```rust
use bgustdown::Bgustdown;

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    let client = Bgustdown::new()?;
    let markdown = client.convert("report.pdf").await?;
    println!("{}", markdown);
    Ok(())
}
```

## License
Business Source License 1.1 (BUSL-1.1). Part of the BGUST ecosystem.
