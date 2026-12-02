/// Límites de entrada aplicados a documentos no confiables.
///
/// Todos los parsers de este crate procesan archivos que pueden venir de
/// terceros (email, ingestas RAG, MCP). Estas cotas acotan memoria y tiempo
/// antes de que una entrada maliciosa pueda agotar el proceso.
///
/// Tamaño máximo del archivo en disco.
pub const MAX_DOCUMENT_BYTES: u64 = 128 * 1024 * 1024;

/// Tamaño máximo de una entrada XML ya descomprimida (DOCX/ODT).
///
/// Se aplica con `Read::take`, no confiando en el tamaño declarado en la
/// cabecera del ZIP (lo controla el atacante).
pub const MAX_XML_BYTES: u64 = 64 * 1024 * 1024;

/// Celdas máximas por hoja de cálculo.
pub const MAX_SHEET_CELLS: usize = 2_000_000;

/// Entradas máximas de un ZIP de Office (DOCX/ODT/XLSX).
///
/// Un archivo con cientos de miles de entradas puede consumir CPU en el
/// directorio central aunque cada entrada sea pequeña.
pub const MAX_ZIP_ENTRIES: usize = 2_048;

/// Suma máxima declarada de bytes descomprimidos de un ZIP de Office.
///
/// Es una primera barrera; la lectura real aplica `Read::take` porque el
/// tamaño declarado en la cabecera puede mentir.
pub const MAX_ZIP_UNCOMPRESSED_BYTES: u64 = 256 * 1024 * 1024;

/// Filas máximas de un CSV.
pub const MAX_CSV_ROWS: usize = 500_000;

/// Páginas máximas de un PDF.
pub const MAX_PDF_PAGES: usize = 5_000;

/// Bytes descomprimidos máximos por flujo de contenido PDF.
pub const MAX_PAGE_CONTENT_BYTES: usize = 32 * 1024 * 1024;

/// Caracteres máximos extraídos de un PDF.
pub const MAX_EXTRACTED_CHARS: usize = 32 * 1024 * 1024;

/// Bytes máximos aceptados por `prepare_training_data` / `export_dataset_jsonl`.
pub const MAX_TRAINING_TEXT_BYTES: usize = 16 * 1024 * 1024;

/// Oraciones máximas devueltas por el segmentador.
pub const MAX_SENTENCES: usize = 500_000;
