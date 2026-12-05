---
name: bgustdown
description: Engine for high-performance document conversion (PDF, DOCX, XLSX, ODT, CSV) to clean semantic Markdown and NLP dataset preparation. Part of the BGUST ecosystem.
---

# Agent Skill: bgustdown

`bgustdown` is an industrial-grade document ingestion and data engineering engine (Rust + NAPI) from the **BGUST ecosystem**. Use it to convert complex local documents into clean, LLM-ready Markdown and NLP training datasets.

OCR is **not** part of this engine: scanned documents are delegated to the independent **`bgustreadimg`** service.

## Tool integration

Two ways to invoke the engine:

### 1. Via MCP server (recommended for agents)

Connect the `bgustdown-mcp` server (`npx bgustdown-mcp`) with `BGUSTDOWN_ROOT` set to the allowed workspace directory, and call its tools:

- `convert_file({ path })` — convert a local document inside `BGUSTDOWN_ROOT` to clean Markdown.
- `prepare_nlp_data({ text })` — segment text into clean sentences for NLP/RAG.
- `export_dataset_jsonl({ text, source, domain })` — segment text and emit JSONL with `source`, `domain`, and `layout_order` metadata.
- `preprocess_image({ input_path, output_path, windowSize?, k? })` — Sauvola binarization to a new `.png` inside `BGUSTDOWN_ROOT` via `bgustreadimg` (if installed).
- `ocr_image({ image_path, det_model?, rec_model?, dict_path?, binarize? })` — PP-OCRv5 text transcription from document images via `bgustreadimg` (if installed).

If `convert_file` returns `BGUST_OCR_REQUIRED`, the PDF has no usable text layer. Install `bgustreadimg` (`npm install -g bgustreadimg`), download models (`npx bgustreadimg models install`), and run `ocr_image` on the scanned page images.

### 2. Via CLI (fallback)

```bash
npx bgustdown convert ./proposals/annual_report.pdf
npx bgustdown prepare ./legal-text.docx
```

## Rules

1. **Sandbox confinement:** Keep all MCP file paths inside `BGUSTDOWN_ROOT`; symlinks and path traversal are rejected by design.
2. **OCR delegation:** Never attempt OCR inside `bgustdown`. If a converted PDF yields `BGUST_OCR_REQUIRED`, preserve any returned text and delegate scanned pages to `bgustreadimg` (`ocr_image`).
3. **Tabular formatting:** Excel/ODS/CSV sheets are emitted as escaped, bounded Markdown tables with preserved headers.
4. **Chunking & RAG:** Keep document headers (`#`, `##`, `###`) intact so vector databases chunk along natural semantic boundaries.
