#!/usr/bin/env node
const { Server } = require('@modelcontextprotocol/sdk/server/index.js');
const { StdioServerTransport } = require('@modelcontextprotocol/sdk/server/stdio.js');
const {
  CallToolRequestSchema,
  ListToolsRequestSchema,
  ErrorCode,
  McpError
} = require('@modelcontextprotocol/sdk/types.js');
const path = require('node:path');
const fs = require('node:fs');

function loadCore() {
  const localManifest = path.join(__dirname, '..', '..', 'package.json');
  const localBootstrap = path.join(__dirname, '..', '..', 'bootstrap.js');
  if (fs.existsSync(localManifest) && fs.existsSync(localBootstrap)) {
    try {
      const manifest = JSON.parse(fs.readFileSync(localManifest, 'utf8'));
      if (manifest.name === 'bgustdown') {
        return require(localBootstrap);
      }
    } catch {
      // Continuar con resolución estándar de paquetes si el manifiesto no es legible.
    }
  }
  return require('bgustdown');
}

const { convertFile, Bgustdown } = loadCore();

const OCR_REQUIRED_MARKER = 'BGUST_OCR_REQUIRED';
const SERVER_NAME = 'bgustdown';
// Versión tomada del manifiesto: evitar que el server anuncie una versión
// distinta del paquete publicado.
const SERVER_VERSION = require('../package.json').version;

// ---------------------------------------------------------------------------
// Límites y sandbox de rutas
// ---------------------------------------------------------------------------
// Todo archivo que el MCP lee o escribe debe estar dentro de esta raíz. El
// valor por defecto es el directorio de trabajo, pero los despliegues pueden
// fijarlo con BGUSTDOWN_ROOT. Se resuelve con realpath para que la raíz misma
// no pueda ser un symlink que permita escapar.
const ROOT = (() => {
  const candidate = path.resolve(process.env.BGUSTDOWN_ROOT || process.cwd());
  let resolved;
  try {
    resolved = fs.realpathSync(candidate);
  } catch {
    resolved = candidate;
  }
  if (!fs.existsSync(resolved) || !fs.statSync(resolved).isDirectory()) {
    throw new Error(`BGUSTDOWN_ROOT debe ser un directorio existente: ${resolved}`);
  }
  return resolved;
})();

const MAX_FILE_BYTES = 128 * 1024 * 1024;
const MAX_TEXT_BYTES = 16 * 1024 * 1024;

function assertInsideRoot(resolved, label) {
  const relative = path.relative(ROOT, resolved);
  if (relative === '..' || relative.startsWith(`..${path.sep}`) || path.isAbsolute(relative)) {
    throw new Error(`${label} debe estar dentro de ${ROOT}`);
  }
}

/**
 * Resuelve una ruta de entrada y comprueba: allowance de raíz, ausencia de
 * symlinks, que sea un archivo regular y que no exceda el tamaño máximo.
 * Devuelve siempre la ruta real (realpath) para usarla en la lectura.
 */
function resolveSafeInput(input, label) {
  if (typeof input !== 'string' || input.trim() === '') {
    throw new Error(`${label} es obligatorio`);
  }

  const requested = path.resolve(ROOT, input);
  assertInsideRoot(requested, label);

  let real;
  try {
    real = fs.realpathSync(requested);
  } catch {
    throw new Error(`${label} no existe: ${requested}`);
  }
  assertInsideRoot(real, label);

  if (real !== requested) {
    throw new Error(`${label} no puede ser un symlink`);
  }

  const stat = fs.statSync(real);
  if (!stat.isFile()) {
    throw new Error(`${label} debe ser un archivo regular`);
  }
  if (stat.size > MAX_FILE_BYTES) {
    throw new Error(`${label} excede el límite de ${MAX_FILE_BYTES} bytes`);
  }

  return real;
}

/**
 * Resuelve una ruta de salida. El archivo todavía no existe, así que se
 * valida el directorio padre (realpath) y se rechaza un destino que ya sea
 * symlink o directorio.
 */
function resolveSafeOutput(input, label) {
  if (typeof input !== 'string' || input.trim() === '') {
    throw new Error(`${label} es obligatorio`);
  }

  const requested = path.resolve(ROOT, input);
  assertInsideRoot(requested, label);

  let realParent;
  try {
    realParent = fs.realpathSync(path.dirname(requested));
  } catch {
    throw new Error(`el directorio de ${label} no existe o no es accesible`);
  }
  assertInsideRoot(realParent, label);

  const realTarget = path.join(realParent, path.basename(requested));
  if (fs.existsSync(realTarget)) {
    const stat = fs.lstatSync(realTarget);
    if (stat.isSymbolicLink()) {
      throw new Error(`${label} no puede ser un symlink`);
    }
    if (!stat.isFile()) {
      throw new Error(`${label} debe ser un archivo`);
    }
  }

  return realTarget;
}

function checkTextSize(text, label) {
  if (typeof text !== 'string' || text.trim() === '') {
    throw new Error(`${label} es obligatorio`);
  }
  const bytes = Buffer.byteLength(text, 'utf8');
  if (bytes > MAX_TEXT_BYTES) {
    throw new Error(`${label} excede el límite de ${MAX_TEXT_BYTES} bytes`);
  }
}

function requireBgustreadimg() {
  try {
    return require('bgustreadimg');
  } catch {
    throw new Error(
      'el paquete `bgustreadimg` no está instalado. Instálalo con: npm install -g bgustreadimg'
    );
  }
}

// ---------------------------------------------------------------------------
// Definición de tools
// ---------------------------------------------------------------------------
const server = new Server(
  { name: SERVER_NAME, version: SERVER_VERSION },
  { capabilities: { tools: {} } }
);

server.setRequestHandler(ListToolsRequestSchema, async () => ({
  tools: [
    {
      name: 'convert_file',
      description:
        'Convert a document inside BGUSTDOWN_ROOT (PDF, DOCX, XLSX, ODT, CSV) into clean semantic Markdown. ' +
        'If the PDF has no usable text layer, returns the marker together with the extracted text and OCR instructions. ' +
        'OCR is handled by the independent bgustreadimg service.',
      inputSchema: {
        type: 'object',
        properties: {
          path: { type: 'string', description: 'Path to the local document, relative to BGUSTDOWN_ROOT.' }
        },
        required: ['path']
      }
    },
    {
      name: 'prepare_nlp_data',
      description: 'Segment markdown or plain text into sentences for NLP datasets and RAG.',
      inputSchema: {
        type: 'object',
        properties: {
          text: { type: 'string', description: 'Raw text or markdown to segment.' }
        },
        required: ['text']
      }
    },
    {
      name: 'export_dataset_jsonl',
      description:
        'Segment text and emit JSONL with text plus source/domain metadata per sentence.',
      inputSchema: {
        type: 'object',
        properties: {
          text: { type: 'string', description: 'Raw text or markdown to segment.' },
          source: { type: 'string', description: 'Source label identifying the origin.' },
          domain: { type: 'string', description: 'Semantic domain (legal, financial, medical...).' }
        },
        required: ['text', 'source', 'domain']
      }
    },
    {
      name: 'preprocess_image',
      description:
        'Clean a document image (JPEG/PNG) with Sauvola binarization for OCR pipelines. ' +
        'Both paths must be inside BGUSTDOWN_ROOT. Requires bgustreadimg (npm install -g bgustreadimg).',
      inputSchema: {
        type: 'object',
        properties: {
          input_path: { type: 'string', description: 'Path to the source document image.' },
          output_path: { type: 'string', description: 'Path inside BGUSTDOWN_ROOT for the cleaned PNG.' },
          windowSize: { type: 'number', description: 'Sauvola window size (odd, >= 3). Default 25.' },
          k: { type: 'number', description: 'Sauvola contrast sensitivity (0.0-1.0). Default 0.2.' }
        },
        required: ['input_path', 'output_path']
      }
    },
    {
      name: 'ocr_image',
      description:
        'Transcribe text from a document image (scanned PDF page, photo, screenshot) using the ' +
        'PP-OCRv5 engine of bgustreadimg. Paths must be inside BGUSTDOWN_ROOT.',
      inputSchema: {
        type: 'object',
        properties: {
          image_path: { type: 'string', description: 'Path to the document image (PNG/JPEG).' },
          det_model: { type: 'string', description: 'Path to det.onnx (default: models/det.onnx).' },
          rec_model: { type: 'string', description: 'Path to rec.onnx (default: models/rec.onnx).' },
          dict_path: { type: 'string', description: 'Path to ppocrv5_dict.txt (default: models/ppocrv5_dict.txt).' },
          binarize: { type: 'boolean', description: 'Apply Sauvola pre-processing first. Default true.' }
        },
        required: ['image_path']
      }
    }
  ]
}));

const OCR_INSTRUCTIONS =
  '[OCR_REQUIRED] El PDF no tiene capa de texto extraíble utilizable.\n' +
  '1) Instala: npm install -g bgustreadimg\n' +
  '2) Descarga los modelos una vez: npx bgustreadimg models install\n' +
  '3) Usa la tool `ocr_image` sobre las imágenes de las páginas escaneadas.\n' +
  '4) Vuelve a convertir el documento con la transcripción.';

server.setRequestHandler(CallToolRequestSchema, async (request) => {
  const { name, arguments: args } = request.params;

  try {
    switch (name) {
      case 'convert_file': {
        const filePath = resolveSafeInput(args && args.path, 'path');
        const markdown = await convertFile(filePath);
        if (markdown.includes(OCR_REQUIRED_MARKER)) {
          // Se conserva el texto que sí se pudo extraer: descartarlo era una
          // pérdida de datos silenciosa.
          return textResult(`${markdown}\n\n${OCR_INSTRUCTIONS}`);
        }
        return textResult(markdown);
      }

      case 'prepare_nlp_data': {
        const text = (args && args.text) || '';
        checkTextSize(text, 'text');
        const client = new Bgustdown();
        const sentences = await client.prepareTrainingData(text);
        return textResult(JSON.stringify(sentences, null, 2));
      }

      case 'export_dataset_jsonl': {
        const text = (args && args.text) || '';
        checkTextSize(text, 'text');
        const source = (args && args.source) || '';
        const domain = (args && args.domain) || '';
        const client = new Bgustdown();
        const jsonl = await client.exportDatasetJsonl(text, source, domain);
        return textResult(jsonl.trim());
      }

      case 'preprocess_image': {
        if (!args || !args.input_path || !args.output_path) {
          throw new Error('se requieren "input_path" y "output_path"');
        }
        const inputPath = resolveSafeInput(args.input_path, 'input_path');
        const outputPath = resolveSafeOutput(args.output_path, 'output_path');
        const bgustreadimg = requireBgustreadimg();
        if (path.extname(outputPath).toLowerCase() !== '.png') {
          throw new Error('output_path debe terminar en .png');
        }

        const config = {};
        if (args.windowSize !== undefined) {
          config.windowSize = Number(args.windowSize);
          if (!Number.isInteger(config.windowSize) || config.windowSize < 3 || config.windowSize % 2 === 0) {
            throw new Error('windowSize debe ser un entero impar >= 3');
          }
        }
        if (args.k !== undefined) {
          config.k = Number(args.k);
          if (!Number.isFinite(config.k) || config.k < 0 || config.k > 1) {
            throw new Error('k debe estar entre 0.0 y 1.0');
          }
        }

        const clean = await bgustreadimg.preprocessImage(fs.readFileSync(inputPath), config);
        fs.writeFileSync(outputPath, clean, { flag: 'wx' });
        return textResult(`Imagen preprocesada guardada en: ${outputPath}`);
      }

      case 'ocr_image': {
        if (!args || !args.image_path) {
          throw new Error('se requiere "image_path"');
        }
        const imagePath = resolveSafeInput(args.image_path, 'image_path');
        const bgustreadimg = requireBgustreadimg();

        const config = {};
        if (args.det_model) config.detModel = resolveSafeInput(args.det_model, 'det_model');
        if (args.rec_model) config.recModel = resolveSafeInput(args.rec_model, 'rec_model');
        if (args.dict_path) config.dictPath = resolveSafeInput(args.dict_path, 'dict_path');
        if (args.binarize !== undefined) config.binarize = Boolean(args.binarize);

        const result = await bgustreadimg.ocrImage(fs.readFileSync(imagePath), config);
        return textResult(result.text || '(sin texto detectado)');
      }

      default:
        throw new McpError(ErrorCode.MethodNotFound, `Unknown tool: ${name}`);
    }
  } catch (err) {
    return {
      content: [{ type: 'text', text: `Error: ${err.message}` }],
      isError: true
    };
  }
});

function textResult(text) {
  return { content: [{ type: 'text', text }] };
}

async function main() {
  const transport = new StdioServerTransport();
  await server.connect(transport);
  console.error(`bgustdown MCP server ${SERVER_VERSION} running (stdio), root: ${ROOT}`);
}

main().catch((err) => {
  console.error(err);
  process.exit(1);
});
