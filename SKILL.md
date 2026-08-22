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

Connect the `bgustdown-mcp` server (`npx bgustdown-mcp`) and call its tools:

- `convert_file({ path })` — convert a local document to clean Markdown.
- `prepare_nlp_data({ text, source?, domain? })` — segment text into structured sentences for NLP/RAG.
- `preprocess_image({ input_path, output_path, windowSize?, k? })` — Sauvola binarization via `bgustreadimg` (if installed).

If `convert_file` returns `[OCR_REQUIRED]`, the PDF has no text layer. Install `bgustreadimg` (`npm install -g bgustreadimg`), run `preprocess_image` on the scanned pages, then re-run `convert_file` on the result.

### 2. Via CLI (fallback)

```bash
npx bgustdown convert ./proposals/annual_report.pdf
npx bgustdown prepare ./legal-text.docx
```

## Rules

1. **OCR delegation:** Never attempt OCR inside `bgustdown`. If a converted PDF yields `[OCR_REQUIRED]`, delegate to `bgustreadimg` and re-convert.
2. **Tabular formatting:** Excel/CSV sheets are emitted as Markdown tables with preserved headers.
3. **Chunking & RAG:** Keep document headers (`#`, `##`, `###`) intact so vector databases chunk along natural semantic boundaries.