// NAPI-RS regenera index.js en cada build. Este paso elimina el fallback que
// ejecutaba `which ldd` (riesgo de ejecución de comandos) y lo sustituye por
// la API process.report, disponible desde Node 18.
import { readFileSync, writeFileSync } from 'node:fs';

const path = 'index.js';
let source = readFileSync(path, 'utf8');

const original = `function isMusl() {
  // For Node 10
  if (!process.report || typeof process.report.getReport !== 'function') {
    try {
      const lddPath = require('child_process').execSync('which ldd').toString().trim()
      return readFileSync(lddPath, 'utf8').includes('musl')
    } catch (e) {
      return true
    }
  } else {
    const { glibcVersionRuntime } = process.report.getReport().header
    return !glibcVersionRuntime
  }
}`;

const hardened = `function isMusl() {
  if (!process.report || typeof process.report.getReport !== 'function') {
    return true
  }
  const { glibcVersionRuntime } = process.report.getReport().header
  return !glibcVersionRuntime
}`;

if (source.includes(original)) {
  source = source.replace(original, hardened);
  writeFileSync(path, source);
  console.log('index.js endurecido: isMusl sin execSync');
} else if (source.includes(hardened)) {
  console.log('index.js ya está endurecido');
} else {
  console.error('No se reconoció el bloque isMusl generado por NAPI-RS.');
  process.exit(1);
}
