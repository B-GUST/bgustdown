# bgustdown-mcp

Servidor [Model Context Protocol](https://modelcontextprotocol.io) para el motor de conversión y preparación de datasets NLP de **bgustdown** (ecosistema BGUST).

Expone las herramientas del motor vía **stdio local**, manteniendo `bgustdown` y `bgustreadimg` como servicios independientes.

## Instalación

```bash
npm install -g bgustdown-mcp
# OCR opcional (servicio independiente):
npm install -g bgustreadimg
```

> **Plataformas:** soporte precompilado oficial en **Linux x64 (`glibc` y `musl`)**. **macOS y Windows:** *Coming soon*.

## Configuración y Sandbox (`BGUSTDOWN_ROOT`)

Todos los archivos que el servidor MCP lee o escribe (documentos, imágenes, salidas y modelos OCR) deben estar dentro del directorio definido por **`BGUSTDOWN_ROOT`** (por defecto, el directorio de trabajo actual). El servidor resuelve rutas con `realpath`, rechaza symlinks y escapes de ruta (`..`), aplica límites de tamaño (128 MiB por archivo, 16 MiB por texto) y exige que `preprocess_image` escriba un `.png` nuevo sin sobrescribir archivos existentes.

Añade el servidor a tu cliente MCP (Claude Code, opencode, Cursor, etc.):

```json
{
  "mcpServers": {
    "bgustdown": {
      "command": "npx",
      "args": ["bgustdown-mcp"],
      "env": {
        "BGUSTDOWN_ROOT": "/ruta/a/tus/documentos"
      }
    }
  }
}
```

## Herramientas

| Tool | Parámetros principales | Descripción |
| :--- | :--- | :--- |
| `convert_file` | `{ path }` | Convierte un documento dentro de `BGUSTDOWN_ROOT` (PDF, DOCX, XLSX/XLS/XLSB/ODS, ODT, CSV) a Markdown semántico. Si el PDF no tiene capa de texto útil devuelve `BGUST_OCR_REQUIRED` conservando cualquier texto extraído. |
| `prepare_nlp_data` | `{ text }` | Segmenta Markdown o texto plano en oraciones limpias para datasets NLP y RAG. |
| `export_dataset_jsonl` | `{ text, source, domain }` | Segmenta texto y genera JSONL con `text` y metadata (`source`, `domain`, `layout_order`) por oración. |
| `preprocess_image` | `{ input_path, output_path, windowSize?, k? }` | Binarización Sauvola de imágenes de documento (JPEG/PNG → `.png` dentro de `BGUSTDOWN_ROOT`, requiere `bgustreadimg`). |
| `ocr_image` | `{ image_path, det_model?, rec_model?, dict_path?, binarize? }` | Transcribe texto desde una imagen de documento usando el motor PP-OCRv5 de `bgustreadimg`. |

## Flujo OCR (`bgustdown` → `bgustreadimg`)

1. `convert_file` detecta un PDF sin capa de texto útil y devuelve `BGUST_OCR_REQUIRED` con instrucciones.
2. Instala `bgustreadimg` (`npm install -g bgustreadimg`) y descarga los modelos una vez (`npx bgustreadimg models install`).
3. Ejecuta `ocr_image` (o `preprocess_image` + `ocr_image`) sobre las imágenes de las páginas escaneadas dentro de `BGUSTDOWN_ROOT`.
4. Procesa el texto transcrito con `prepare_nlp_data` o `export_dataset_jsonl`.

## Desarrollo y pruebas

```bash
node mcp/src/index.js
npm --prefix mcp test
```
