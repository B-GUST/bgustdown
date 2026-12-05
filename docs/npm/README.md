# bgustdown (Node.js/NPM)

**The definitive high-performance document engine for the AI era.**

`bgustdown` is a native Node.js library written in **Rust**, designed to convert complex documents into clean Markdown and NLP-ready datasets with extreme speed.

## Key Features

- **⚡ Blazing Fast:** Powered by a native Rust engine for real parallel processing.
- **📊 Bounded tabular handling:** XLSX/CSV cells are capped and escaped before rendering as Markdown, with ISO date formatting.
- **🧠 Semantic Intelligence:** Built-in semantic cleaning to remove noise like page numbers, headers, and footers.
- **🎯 NLP Optimized:** specialized sentence segmentation with context preservation, ideal for BERT/BETO fine-tuning.
- **📦 Zero-Dependency Runtime:** Just `npm install`. No Python required.

## Installation

```bash
npm install bgustdown
```

### Supported Platforms

| Platform | Status | Prebuilt Package |
| :--- | :--- | :--- |
| Linux x64 (`glibc`) | Supported | `bgustdown-linux-x64-gnu` |
| Linux x64 (`musl` / Alpine) | Supported | `bgustdown-linux-x64-musl` |
| macOS (`x64` / `arm64`) | Coming soon | — |
| Windows (`x64`) | Coming soon | — |

## Quick Start

### Library Usage (Markdown Conversion)

```javascript
const { Bgustdown } = require('bgustdown');

async function main() {
  const client = new Bgustdown();
  
  // Fast conversion to clean Markdown
  const markdown = await client.convert('./report.pdf');
  console.log(markdown);
}

main();
```

### CLI Usage (Universal Commands)

Once installed, you can use the `bgustdown` command directly:

```bash
# Convert a document to Markdown
npx bgustdown convert ./my-document.pdf

# Prepare a dataset for NLP (Clean segmentation & JSON output)
npx bgustdown prepare ./legal-text.docx
```

## MCP Server

Expose the engine tools (`convert_file`, `prepare_nlp_data`, `export_dataset_jsonl`, `preprocess_image`, `ocr_image`) to AI agents via the Model Context Protocol (confined to `BGUSTDOWN_ROOT`):

```bash
npm install -g bgustdown-mcp
```

See [mcp/README.md](../mcp/README.md).

## OCR Note

OCR of scanned documents is handled by the independent **`bgustreadimg`** service (BGUST ecosystem), not by `bgustdown`.

## Attribution

This project is conceptually inspired by Microsoft's **MarkItDown**. Re-engineered in Rust for extreme performance and AI specialization.

## License

Business Source License 1.1 (BUSL-1.1). Part of the BGUST ecosystem.
