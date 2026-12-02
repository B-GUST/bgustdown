# Arquitectura del Motor `bgustdown`

Este documento describe detalladamente la visión técnica, el modelo conceptual y el flujo interno de datos de **bgustdown**.

---

## 🏛️ 1. Visión General del Sistema

`bgustdown` está diseñado como un motor de ingeniería de datos local-first y de alto rendimiento. Su objetivo principal es recibir documentos crudos heterogéneos y transformarlos en representaciones Markdown de alta fidelidad semántica o en datasets listos para el entrenamiento de modelos de procesamiento de lenguaje natural (NLP) e integraciones RAG (Retrieval-Augmented Generation).

### Flujo de Datos Conceptual

```mermaid
graph TD
    A[Documento Crudo: PDF, DOCX, XLSX, ODT, CSV] --> B[Validación de entrada: firma, tamaño y raíz MCP]
    B --> S[Sandbox: bgustdown-worker con RLIMIT_AS/Job Objects, timeout y salida acotada]
    S -->|Excel / ODS| C[calamine 0.39: preflight XML + MAX_CELLS]
    S -->|Word / ODT| D[quick-xml 0.42: XML con Read::take y límite de entradas ZIP]
    S -->|PDF| E[lopdf 0.47: descompresión acotada]
    S -->|CSV| F[csv: delimitador detectado y flexible]
    C --> G[Tabla Markdown acotada y escapada]
    F --> G
    D --> H[Texto y Contenedor Semántico]
    E --> H
    G --> I[DatasetCleaner: limpieza conservadora]
    H --> I
    I --> J{¿PDF sin capa de texto útil?}
    J -->|Sí| K[Marcador BGUST_OCR_REQUIRED + texto disponible]
    J -->|No| L[Salida Final: Markdown Limpio]
    K --> L
    L --> M[spawn_blocking + segmentador NLP]
    M --> N[Dataset JSONL con source/domain/layout_order]
```

---

## 🏎️ 2. Componentes Clave

### A. Datos tabulares con cotas explícitas
Para hojas de cálculo y CSV, `bgustdown` convierte las celdas directamente a Markdown:
* Los límites de filas/celdas se aplican antes de renderizar y las celdas se escapan para no romper la tabla (`|`, saltos de línea).
* Las fechas de Excel se formatean como ISO; los errores de fórmula se omiten.
* Se eliminó Apache Arrow: no había consumidor zero-copy y arrastraba nueve crates sin beneficio.

### B. Delegación de OCR y fuentes CID (Ecosistema BGUST)
Para páginas PDF escaneadas o imágenes incrustadas dentro de los documentos:
* `bgustdown` **no** ejecuta OCR. Detecta PDFs sin capa de texto útil (menos de 20 caracteres extraíbles) y devuelve el marcador `<!-- BGUST_OCR_REQUIRED -->` **junto con el texto que sí se pudo extraer**.
* **Limitación conocida (PDFs con fuentes CID/Type0 sin mapa `ToUnicode`):** el extractor nativo todavía no decodifica mapas CMap complejos; cuando detecta una proporción alta de caracteres de reemplazo (`\u{FFFD}`), devuelve un error explícito en lugar de emitir texto corrupto silenciosamente (en esos casos conviene renderizar y delegar a OCR).
* El OCR lo ejecuta el servicio independiente **`bgustreadimg`** (preprocesamiento Sauvola + inferencia ONNX local), también del ecosistema BGUST / bgustforge.

### C. Limpieza Semántica (`DatasetCleaner`)
Al convertir a Markdown, los extractores crudos suelen arrastrar ruido estructurado (encabezados repetitivos, pies de página, saltos de página huérfanos). El procesador determinista:
* Colapsa saltos de línea múltiples y elimina líneas que son solo `Página N de M`.
* Nunca toca tablas Markdown ni bloques de código, para no corromper datos.
* Mantiene la jerarquía estructural (`#`, `##`, listas) para su indexación en bases de datos vectoriales.

### D. Sandbox de conversión y aislamiento de fallos nativos
Los límites de entrada acotan memoria, pero un fallo de asignación en Rust aborta el proceso y no se puede capturar con `catch_unwind`. Por eso el binding NAPI no parsea en el proceso de Node:
* `bootstrap.js` resuelve `bgustdown-worker-<os>-<arch>` desde el paquete opcional de la plataforma (`bgustdown-linux-x64-gnu`, `bgustdown-linux-x64-musl`; macOS y Windows: *Coming soon*) o desde la raíz en builds locales.
* El worker es un binario Rust independiente que comparte `src/engine/` con la librería, sin enlazar símbolos `napi_*`.
* En Linux/Unix se aplica `RLIMIT_AS` (512 MB por defecto, ajustable entre 128 y 4096 MB vía `BGUSTDOWN_WORKER_MEMORY_MB`) y se crea un grupo de procesos para matar descendientes en caso de timeout; el timeout y el tamaño de stdout/stderr están acotados.
* Si el worker no está disponible, la conversión **falla cerrado**. `BGUSTDOWN_ALLOW_IN_PROCESS=1` existe solo para desarrollo y nunca debe usarse en producción.
* Los ZIP de Office se validan antes de recorrerlos: máximo de entradas y suma declarada de bytes descomprimidos, además del `Read::take` por entrada.
* El documento se abre **una sola vez** con `O_NOFOLLOW` (Unix) o `FILE_FLAG_OPEN_REPARSE_POINT` (Windows) y todas las comprobaciones se hacen sobre ese descriptor. Así se elimina la ventana TOCTOU entre validar la ruta y abrirla después, y los conversores reciben el mismo `File` que se validó.
