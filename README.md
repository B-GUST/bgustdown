# bgustdown 🚀

<p align="center">
  <b>El Motor Definitivo de Ingesta de Documentos y Preparación de Datasets NLP de Alto Rendimiento.</b><br>
  <i>Convierte PDF, DOCX, XLSX, ODT y CSV a Markdown limpio y datasets NLP listos para RAG.</i>
</p>

<p align="center">
  <a href="https://www.npmjs.com/package/bgustdown"><img src="https://img.shields.io/npm/v/bgustdown.svg?style=flat-square" alt="NPM Version"></a>
  <a href="https://crates.io/crates/bgustdown"><img src="https://img.shields.io/crates/v/bgustdown.svg?style=flat-square" alt="Crates Version"></a>
  <img src="https://img.shields.io/badge/version-0.2.2-orange.svg?style=flat-square" alt="Stable Version">
  <a href="https://doi.org/10.5281/zenodo.20090926"><img src="https://img.shields.io/badge/doi-10.5281/zenodo.20090926-blue.svg?style=flat-square" alt="DOI"></a>
</p>

---

## 💡 La Visión

`bgustdown` es una solución de ingeniería de datos de nivel industrial construida desde cero en **Rust**. Está diseñada para eliminar los cuellos de botella de rendimiento en pipelines de IA, RAG (Retrieval-Augmented Generation) y fine-tuning de LLMs, transformando archivos binarios corporativos complejos en Markdown estructurado y conjuntos de datos semánticos sin latencias innecesarias ni dependencias pesadas de runtime.

> **Ecosistema BGUST.** `bgustdown` y `bgustreadimg` (OCR) son servicios independientes y publicables por separado que forman parte del ecosistema **BGUST** / **bgustforge**. El OCR de documentos escaneados se delega a `bgustreadimg` (transcripción PP-OCRv5 desde v0.3.0), no a `bgustdown`.

---

## 🌟 Características Clave

*   **Motor de Ingesta Multi-Formato Ultra-Rápido (Rust):**
    *   **PDF:** Extracción estructurada y limpia de texto y capas vectoriales usando `lopdf`.
    *   **Office (DOCX / ODT / XLSX):** Conversión directa de esquemas XML (a través de `quick-xml` y `calamine`) a Markdown, preservando tablas, listas y jerarquías de cabeceras.
*   **Tablas con límites explícitos:**
    *   Las celdas de CSV y hojas XLSX se validan con cotas de filas/celdas antes de renderizarse como Markdown, con escape de `|` y saltos de línea para no romper la tabla.
*   **Preparación de Datasets NLP:**
    *   Limpieza semántica determinista (`DatasetCleaner`) y segmentación de oraciones optimizada para pipelines de entrenamiento RAG y NLP.
*   **Delegación de OCR (Ecosistema BGUST):**
    *   Los PDFs escaneados se detectan y marcan con `BGUST_OCR_REQUIRED`; la transcripción la ejecuta el servicio independiente **`bgustreadimg`** (PP-OCRv5, v0.3.0+).
*   **Soporte NAPI-RS Nativo:**
    *   Bindings compilados en Rust cargados directamente por Node.js mediante NAPI-RS; el trabajo de parseo se ejecuta en `spawn_blocking` con concurrencia limitada para no bloquear el event loop.
*   **Sandbox de conversión:**
    *   Cada documento se procesa en un worker `bgustdown-worker-<os>-<arch>` con límite de memoria (`RLIMIT_AS`, 512 MB por defecto, configurable con `BGUSTDOWN_WORKER_MEMORY_MB`), timeout y salida acotada. Si el worker no está disponible, la conversión falla cerrado en lugar de parsear en el proceso de Node. `BGUSTDOWN_ALLOW_IN_PROCESS=1` es solo para desarrollo.
    *   Los workers se distribuyen en los paquetes opcionales de plataforma (`bgustdown-linux-x64-gnu`, `bgustdown-linux-x64-musl`), igual que el binding `.node`.

---

## 🏗️ Arquitectura del Repositorio

El proyecto ha consolidado su arquitectura monorrama en `main`, centralizando el desarrollo del core y organizando las configuraciones y manifiestos de distribución en el directorio `docs/`:

```
                           [ bgustdown Core ]
                                   │
      ┌────────────────────────────┼────────────────────────────┬──────────────────────┐
      ▼ (Librería Rust)            ▼ (Bindings Node/NAPI)       ▼ (Skill para Agentes) ▼ (MCP Server)
  [ Canal Crates.io (v0.2.2) ]   [ Canal NPM / CLI (v0.2.2) ] [ Canal Skill de IA ]  [ bgustdown-mcp ]
  - docs/crates/                 - docs/npm/                  - SKILL.md            - mcp/
  - Importable como rlib         - Binario cdylib (.node)     - install_skill.sh    - stdio local
```

> El OCR lo ejecuta el servicio independiente **`bgustreadimg`** (también del ecosistema BGUST). `bgustdown` detecta PDFs escaneados y devuelve un marcador `BGUST_OCR_REQUIRED` para delegar la transcripción.

---

## 📦 Canales de Distribución

### 1. Canal Rust (Crates.io) 🦀
*   **Versión Activa:** `v0.2.2`
*   **Tipo de Biblioteca:** Estática (`rlib`).
*   **Uso:** Añade `bgustdown` a tu proyecto Rust:
    ```toml
    [dependencies]
    bgustdown = "0.2.2"
    ```
*   Ver detalles de publicación en: [docs/crates/README.md](./docs/crates/README.md).

### 2. Canal Node.js & CLI (NPM) 🟢
*   **Versión Activa:** `v0.2.2`
*   **Tipo de Biblioteca:** Dinámica (`cdylib` mediante NAPI-RS).
*   **Instalación:**
    ```bash
    npm install -g bgustdown
    ```
*   **Plataformas soportadas:**
    *   **Linux x64 (`glibc` y `musl`):** soporte oficial con binarios precompilados (`bgustdown-linux-x64-gnu`, `bgustdown-linux-x64-musl`).
    *   **macOS (Intel / Apple Silicon) y Windows x64:** *Coming soon* (soporte precompilado planificado; por ahora requieren compilación local desde el código fuente si se prueban de forma experimental).
*   Ver detalles de publicación en: [docs/npm/README.md](./docs/npm/README.md).

### 3. Canal MCP Server 🤖
*   Expone las herramientas `convert_file`, `prepare_nlp_data`, `export_dataset_jsonl`, `preprocess_image` y `ocr_image` (transcripción PP-OCRv5 vía `bgustreadimg`) sobre el Model Context Protocol en **stdio local**, confinadas a `BGUSTDOWN_ROOT`.
*   **Instalación:** `npm install -g bgustdown-mcp`
*   Ver detalles en: [mcp/README.md](./mcp/README.md).

### 4. Canal Skill para Agentes de IA 🧠
*   Guía de uso del motor para agentes autónomos (MCP o CLI), incluyendo la delegación de OCR a `bgustreadimg`.
*   Ver el manifiesto en: [SKILL.md](./SKILL.md) y el instalador en [docs/skill/install_skill.sh](./docs/skill/install_skill.sh).

---

## 🛠️ Instalación y Compilación de Desarrollo

Si deseas compilar la librería dinámica y probar el CLI en tu entorno de desarrollo local:

1.  **Clonar el repositorio:**
    ```bash
    git clone https://github.com/B-GUST/bgustdown.git
    cd bgustdown
    ```

2.  **Instalar dependencias de desarrollo e iniciar compilación:**
    ```bash
    npm install
    npm run build
    ```

3.  **Ejecutar el CLI:**
    ```bash
    node cli.js convert ruta/a/tu/archivo.pdf
    ```

---

## 🤖 Guía de Uso del CLI Global

Una vez enlazado o instalado globalmente:

| Comando | Acción |
| :--- | :--- |
| `bgustdown convert <file_path>` | Conversión universal a Markdown. |
| `bgustdown prepare <file_path>` | Segmentación y estructuración en JSON de datos NLP. |

---

## 📜 Licencia y Créditos

Este proyecto se distribuye bajo la **Business Source License 1.1 (BUSL-1.1)**. Consulta el archivo `CREDITS.md` para atribuciones a las librerías de terceros (Calamine, lopdf, quick-xml, NAPI-RS).

> Parte del ecosistema **BGUST** / **bgustforge** — marca personal del desarrollador Benito August (B-GUST).
