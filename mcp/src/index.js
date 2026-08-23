#!/usr/bin/env node
const { Server } = require('@modelcontextprotocol/sdk/server/index.js');
const { StdioServerTransport } = require('@modelcontextprotocol/sdk/server/stdio.js');
const { CallToolRequestSchema, ListToolsRequestSchema, ErrorCode, McpError } = require('@modelcontextprotocol/sdk/types.js');
const path = require('path');
const fs = require('fs');

let bgustdown;
try {
  bgustdown = require('bgustdown');
} catch {
  bgustdown = require('../../index.js');
}
const { convertFile, Bgustdown } = bgustdown;

const OCR_REQUIRED_MARKER = 'BGUST_OCR_REQUIRED';
const SERVER_NAME = 'bgustdown';
const SERVER_VERSION = '0.3.0';

const server = new Server(
  { name: SERVER_NAME, version: SERVER_VERSION },
  { capabilities: { tools: {} } }
);

server.setRequestHandler(ListToolsRequestSchema, async () => ({
  tools: [
    {
      name: 'convert_file',
      description:
        'Convert a local document (PDF, DOCX, XLSX, ODT, CSV) into clean semantic Markdown. ' +
        'If the PDF is scanned (no text layer), returns an OCR_REQUIRED signal; OCR is handled by the ' +
        'independent bgustreadimg service.',
      inputSchema: {
        type: 'object',
        properties: {
          path: { type: 'string', description: 'Absolute or relative path to the local document.' }
        },
        required: ['path']
      }
    },
    {
      name: 'prepare_nlp_data',
      description: 'Segment markdown or plain text into structured sentences for NLP datasets and RAG.',
      inputSchema: {
        type: 'object',
        properties: {
          text: { type: 'string', description: 'Raw text or markdown to segment.' },
          source: { type: 'string', description: 'Source label identifying the origin (used for tagging).' },
          domain: { type: 'string', description: 'Semantic domain (legal, financial, medical...).' }
        },
        required: ['text']
      }
    },
    {
      name: 'preprocess_image',
      description:
        'Clean a document image (JPEG/PNG) with Sauvola binarization for OCR pipelines. ' +
        'Requires the independent bgustreadimg package (npm install -g bgustreadimg).',
      inputSchema: {
        type: 'object',
        properties: {
          input_path: { type: 'string', description: 'Path to the source document image.' },
          output_path: { type: 'string', description: 'Path where the cleaned PNG will be saved.' },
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
        'PP-OCRv5 engine of the independent bgustreadimg package. Requires the OCR models ' +
        '(run `npx bgustreadimg models install` or scripts/download_models.sh from the bgustreadimg release).',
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

server.setRequestHandler(CallToolRequestSchema, async (request) => {
  const { name, arguments: args } = request.params;

  try {
    switch (name) {
      case 'convert_file': {
        if (!args || !args.path) {
          return textResult('Error: missing required argument "path".');
        }
        const filePath = path.resolve(args.path);
        if (!fs.existsSync(filePath)) {
          return textResult(`Error: file not found at ${filePath}`);
        }
        const markdown = await convertFile(filePath);
        if (markdown.includes(OCR_REQUIRED_MARKER)) {
          return textResult(
            '[OCR_REQUIRED] El PDF no tiene capa de texto extraíble. Para transcribir el contenido:\n' +
              '1) Asegúrate de tener instalado: npm install -g bgustreadimg\n' +
              '2) Descarga los modelos OCR una vez (desde el release v0.3.0 de GitHub):\n' +
              '   bash scripts/download_models.sh  (o el script equivalente del paquete bgustreadimg)\n' +
              '3) Usa la tool `ocr_image` sobre las imágenes de las páginas escaneadas.\n' +
              '4) Vuelve a convertir el documento con la transcripción.'
          );
        }
        return textResult(markdown);
      }

      case 'prepare_nlp_data': {
        if (!args || !args.text) {
          return textResult('Error: missing required argument "text".');
        }
        const client = new Bgustdown();
        const sentences = client.prepareTrainingData(
          args.text,
          args.source || '',
          args.domain || ''
        );
        return textResult(JSON.stringify(sentences, null, 2));
      }

      case 'preprocess_image': {
        if (!args || !args.input_path || !args.output_path) {
          return textResult('Error: missing required arguments "input_path" / "output_path".');
        }
        let bgustreadimg;
        try {
          bgustreadimg = require('bgustreadimg');
        } catch {
          return textResult(
            'Error: el paquete `bgustreadimg` no está instalado. Instálalo con: npm install -g bgustreadimg'
          );
        }
        const inputPath = path.resolve(args.input_path);
        const outputPath = path.resolve(args.output_path);
        if (!fs.existsSync(inputPath)) {
          return textResult(`Error: input image not found at ${inputPath}`);
        }
        const config = {};
        if (args.windowSize !== undefined) config.windowSize = args.windowSize;
        if (args.k !== undefined) config.k = args.k;
        const clean = await bgustreadimg.preprocessImage(fs.readFileSync(inputPath), config);
        fs.writeFileSync(outputPath, clean);
        return textResult(`Imagen preprocesada (binarización Sauvola) guardada en: ${outputPath}`);
      }

      case 'ocr_image': {
        if (!args || !args.image_path) {
          return textResult('Error: missing required argument "image_path".');
        }
        let bgustreadimg;
        try {
          bgustreadimg = require('bgustreadimg');
        } catch {
          return textResult(
            'Error: el paquete `bgustreadimg` no está instalado. Instálalo con: npm install -g bgustreadimg'
          );
        }
        const imagePath = path.resolve(args.image_path);
        if (!fs.existsSync(imagePath)) {
          return textResult(`Error: image not found at ${imagePath}`);
        }
        const config = {};
        if (args.det_model) config.detModel = args.det_model;
        if (args.rec_model) config.recModel = args.rec_model;
        if (args.dict_path) config.dictPath = args.dict_path;
        if (args.binarize !== undefined) config.binarize = args.binarize;
        const result = bgustreadimg.ocrImage(fs.readFileSync(imagePath), config);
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
  console.error('bgustdown MCP server running (stdio)');
}

main().catch((err) => {
  console.error(err);
  process.exit(1);
});