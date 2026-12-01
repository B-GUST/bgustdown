import { createRequire } from 'module';
import { writeFileSync, mkdtempSync } from 'fs';
import { tmpdir } from 'os';
import { join } from 'path';

const require = createRequire(import.meta.url);
const { convertFile, Bgustdown } = require('../index.js');

const failures = [];
const ok = (msg) => console.log(`  ✔ ${msg}`);
const fail = (msg) => {
  failures.push(msg);
  console.error(`  ✘ ${msg}`);
};

const dir = mkdtempSync(join(tmpdir(), 'bgustdown-smoke-'));
const csv = join(dir, 'test.csv');
writeFileSync(csv, 'name,amount\nItem A,120.5\nItem B,800\n');

const client = new Bgustdown();

const md = await convertFile(csv);
if (md.includes('| name | amount |') && md.includes('Item A')) ok('convert_file (CSV → markdown table)');
else fail('convert_file CSV output unexpected');

const sentences = await client.prepareTrainingData(md);
if (Array.isArray(sentences) && sentences.length > 0) ok(`prepare_training_data (${sentences.length} sentence(s))`);
else fail('prepare_training_data returned no sentences');

const jsonl = await client.exportDatasetJsonl(md, 'smoke', 'demo');
if (jsonl.includes('"source":"smoke"') && jsonl.includes('"domain":"demo"')) ok('export_dataset_jsonl (metadata preservada)');
else fail('export_dataset_jsonl perdió metadata');

const irregular = join(dir, 'irregular.csv');
writeFileSync(irregular, 'a,b\n1,2\n3\n');
try {
  const irregularMd = await convertFile(irregular);
  if (irregularMd.includes('| 3 |  |')) ok('CSV irregular no aborta');
  else fail('CSV irregular renderizado incorrectamente');
} catch (error) {
  fail(`CSV irregular abortó: ${error.message}`);
}

const scannedPdf = join(dir, 'scanned.pdf');
const minimalPdf = () => {
  const objects = [
    '<< /Type /Catalog /Pages 2 0 R >>',
    '<< /Type /Pages /Kids [3 0 R] /Count 1 >>',
    '<< /Type /Page /Parent 2 0 R /MediaBox [0 0 612 792] /Contents 4 0 R >>',
    '<< /Length 0 >>\nstream\nendstream',
  ];
  let out = '%PDF-1.4\n';
  const offsets = [0];
  objects.forEach((obj, i) => {
    offsets.push(Buffer.byteLength(out, 'utf8'));
    out += `${i + 1} 0 obj\n${obj}\nendobj\n`;
  });
  const xref = Buffer.byteLength(out, 'utf8');
  out += `xref\n0 ${objects.length + 1}\n`;
  out += '0000000000 65535 f \n';
  for (let i = 1; i <= objects.length; i++) {
    out += `${String(offsets[i]).padStart(10, '0')} 00000 n \n`;
  }
  out += `trailer\n<< /Size ${objects.length + 1} /Root 1 0 R >>\nstartxref\n${xref}\n%%EOF\n`;
  return out;
};
writeFileSync(scannedPdf, minimalPdf());
const ocr = await convertFile(scannedPdf);
if (ocr.includes('BGUST_OCR_REQUIRED')) ok('scanned PDF → BGUST_OCR_REQUIRED marker');
else fail('scanned PDF marker missing');

if (failures.length) {
  console.error(`\nSMOKE TEST FAILED (${failures.length}):\n` + failures.map((f) => `  - ${f}`).join('\n'));
  process.exit(1);
}
console.log('\nSMOKE TEST OK');