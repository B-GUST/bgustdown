# Arquitectura del Motor `bgustdown`

Este documento describe detalladamente la visión técnica, el modelo conceptual y el flujo interno de datos de **bgustdown**.

---

## 🏛️ 1. Visión General del Sistema

`bgustdown` está diseñado como un motor de ingeniería de datos local-first y de alto rendimiento. Su objetivo principal es recibir documentos crudos heterogéneos y transformarlos en representaciones Markdown de alta fidelidad semántica o en datasets listos para el entrenamiento de modelos de procesamiento de lenguaje natural (NLP) e integraciones RAG (Retrieval-Augmented Generation).

### Flujo de Datos Conceptual

```mermaid
graph TD
    A[Documento Crudo: PDF, DOCX, XLSX, ODT, CSV] --> B[Validación de entrada: firma, tamaño y raíz MCP]
    B -->|Excel / ODS| C[calamine 0.39: MAX_CELLS + cap de hoja]
    B -->|Word / ODT| D[quick-xml 0.42: XML con Read::take]
    B -->|PDF| E[lopdf 0.47: descompresión acotada]
    B -->|CSV| F[csv: delimitador detectado y flexible]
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

### B. Delegación de OCR (Ecosistema BGUST)
Para páginas PDF escaneadas o imágenes incrustadas dentro de los documentos:
* `bgustdown` **no** ejecuta OCR. Detecta PDFs sin capa de texto útil (menos de 20 caracteres extraíbles o texto no decodificable) y devuelve el marcador `<!-- BGUST_OCR_REQUIRED -->` **junto con el texto que sí se pudo extraer**.
* El OCR lo ejecuta el servicio independiente **`bgustreadimg`** (preprocesamiento Sauvola + inferencia ONNX local), también del ecosistema BGUST / bgustforge.

### C. Limpieza Semántica (`DatasetCleaner`)
Al convertir a Markdown, los extractores crudos suelen arrastrar ruido estructurado (encabezados repetitivos, pies de página, saltos de página huérfanos). El procesador determinista:
* Colapsa saltos de línea múltiples y elimina líneas que son solo `Página N de M`.
* Nunca toca tablas Markdown ni bloques de código, para no corromper datos.
* Mantiene la jerarquía estructural (`#`, `##`, listas) para su indexación en bases de datos vectoriales.
