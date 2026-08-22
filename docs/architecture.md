# Arquitectura del Motor `bgustdown`

Este documento describe detalladamente la visión técnica, el modelo conceptual y el flujo interno de datos de **bgustdown**.

---

## 🏛️ 1. Visión General del Sistema

`bgustdown` está diseñado como un motor de ingeniería de datos local-first y de alto rendimiento. Su objetivo principal es recibir documentos crudos heterogéneos y transformarlos en representaciones Markdown de alta fidelidad semántica o en datasets listos para el entrenamiento de modelos de procesamiento de lenguaje natural (NLP) e integraciones RAG (Retrieval-Augmented Generation).

### Flujo de Datos Conceptual

```mermaid
graph TD
    A[Documento Crudo: PDF, DOCX, XLSX, ODT, CSV] --> B[Segmentador de Formatos]
    B -->|Excel / ODS| C[Calamine Parser]
    B -->|Word / ODT| D[Quick-XML Parser]
    B -->|PDF| E[pdf-extract & lopdf]
    B -->|CSV| F[Arrow CSV Reader]
    C --> G[Estructura en Memoria Apache Arrow]
    F --> G
    D --> H[Texto y Contenedor Semántico]
    E --> H
    G --> I[Limpieza Semántica & Regex Engine]
    H --> I
    I --> J{¿PDF escaneado?}
    J -->|Sí| K[Marcador BGUST_OCR_REQUIRED → bgustreadimg]
    J -->|No| L[Salida Final: Markdown Limpio]
    L --> M[Segmentador NLP / Sentence Tokenizer]
    M --> N[Dataset JSONL / NSP Pairs]
```

---

## 🏎️ 2. Componentes Clave

### A. Extracción en Memoria y Alto Rendimiento (Apache Arrow)
Para hojas de cálculo y datos tabulares estructurados (como archivos Excel y CSV), `bgustdown` evita el parseo secuencial ineficiente de strings. En su lugar:
* Mapea directamente los datos utilizando vectores de **Apache Arrow** (`arrow-array`, `arrow-schema`).
* Mantiene los datos en memoria con una disposición orientada a columnas de baja sobrecarga de serialización, facilitando la exportación inmediata hacia dataframes de Python o bases de datos de análisis a alta velocidad.

### B. Delegación de OCR (Ecosistema BGUST)
Para páginas PDF escaneadas o imágenes incrustadas dentro de los documentos:
* `bgustdown` **no** ejecuta OCR. Detecta PDFs sin capa de texto (densidad de bloques baja) y devuelve el marcador `<!-- BGUST_OCR_REQUIRED -->`.
* El OCR lo ejecuta el servicio independiente **`bgustreadimg`** (preprocesamiento Sauvola + inferencia ONNX local), también del ecosistema BGUST / bgustforge.

### C. Limpieza Semántica (`DatasetCleaner`)
Al convertir a Markdown, los extractores crudos suelen arrastrar ruido estructurado (encabezados repetitivos, pies de página, saltos de página huérfanos). El motor incluye un procesador determinista basado en autómatas de expresiones regulares optimizadas que:
* Detecta y remueve metadatos irrelevantes.
* Repara palabras cortadas por guiones al final de línea (`hyphenation repair`).
* Mantiene la jerarquía estructural (`#`, `##`, listas, tablas formateadas) para que sea óptima al indexarse en bases de datos vectoriales.
