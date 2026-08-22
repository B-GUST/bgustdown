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
const SERVER_VERSION = '0.2.1';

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
            '[OCR_REQUIRED] El PDF no tiene capa de texto extraíble. El OCR lo ejecuta el servicio independiente `bgustreadimg`:\n' +
              '1) Instálalo con: npm install -g bgustreadimg\n' +
              '2) Procesa las imágenes del documento con la tool `preprocess_image` (o el CLI de bgustreadimg).\n' +
              '3) Vuelve a convertir el resultado.'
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