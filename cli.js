#!/usr/bin/env node
const { Bgustdown } = require('./bootstrap.js');
const fs = require('fs');
const path = require('path');

const [, , command, ...args] = process.argv;
const client = new Bgustdown();

async function main() {
  if (command === 'convert' || command === 'prepare') {
    if (!args[0]) {
      console.error(`Usage: bgustdown ${command} <file_path>`);
      process.exit(1);
    }
    const filePath = path.resolve(args[0]);
    if (!fs.existsSync(filePath)) {
      console.error(`Error: File not found at ${filePath}`);
      process.exit(1);
    }
    const md = await client.convert(filePath);
    if (command === 'convert') {
      if (md.includes('BGUST_OCR_REQUIRED')) {
        console.error('\n[OCR requerido] El PDF no tiene capa de texto extraíble. El OCR lo ejecuta el servicio independiente `bgustreadimg`.\n  Instálalo con: npm install -g bgustreadimg\n  Procesa las imágenes del documento y vuelve a convertir.\n');
      }
      console.log(md);
    } else {
      const sentences = await client.prepareTrainingData(md);
      console.log(JSON.stringify(sentences, null, 2));
    }
  } else {
    console.log('Usage: bgustdown [convert|prepare] <file_path>');
  }
}

main().catch(err => {
  console.error(err);
  process.exit(1);
});
