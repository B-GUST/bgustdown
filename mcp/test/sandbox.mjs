import { spawn } from 'node:child_process';
import { mkdtempSync, writeFileSync, symlinkSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { basename, join } from 'node:path';
import { fileURLToPath } from 'node:url';

const entry = fileURLToPath(new URL('../src/index.js', import.meta.url));
const root = mkdtempSync(join(tmpdir(), 'bgustdown-mcp-root-'));
const outside = mkdtempSync(join(tmpdir(), 'bgustdown-mcp-out-'));

writeFileSync(join(root, 'ok.csv'), 'a,b\n1,2\n');
writeFileSync(join(outside, 'secret.csv'), 'x,y\n9,8\n');

let symlinkCreated = true;
try {
  symlinkSync(join(outside, 'secret.csv'), join(root, 'leak.csv'), 'file');
} catch {
  symlinkCreated = false;
}

const child = spawn(process.execPath, [entry], {
  env: { ...process.env, BGUSTDOWN_ROOT: root },
  stdio: ['pipe', 'pipe', 'pipe']
});

let buffer = '';
let nextId = 0;
const pending = new Map();

child.stdout.on('data', (chunk) => {
  buffer += chunk.toString();
  const lines = buffer.split('\n');
  buffer = lines.pop() ?? '';
  for (const line of lines) {
    if (!line.trim()) continue;
    const message = JSON.parse(line);
    const handler = pending.get(message.id);
    if (handler) {
      pending.delete(message.id);
      handler(message);
    }
  }
});

function request(method, params) {
  const id = ++nextId;
  return new Promise((resolve) => {
    pending.set(id, resolve);
    child.stdin.write(`${JSON.stringify({ jsonrpc: '2.0', id, method, params })}\n`);
  });
}

async function callTool(name, args) {
  const response = await request('tools/call', { name, arguments: args });
  return response.result ?? response.error ?? {};
}

const failures = [];
function check(label, condition, detail = '') {
  if (condition) {
    console.log(`  ✔ ${label}`);
  } else {
    failures.push(`${label} ${detail}`);
    console.error(`  ✘ ${label} ${detail}`);
  }
}

await new Promise((resolve) => setTimeout(resolve, 300));

const allowed = await callTool('convert_file', { path: 'ok.csv' });
check(
  'archivo dentro de la raíz se convierte',
  !allowed.isError && allowed.content?.[0]?.text?.includes('| a | b |'),
  JSON.stringify(allowed).slice(0, 200)
);

const escape = await callTool('convert_file', {
  path: join('..', basename(outside), 'secret.csv')
});
check(
  'ruta fuera de la raíz se rechaza',
  escape.isError === true && String(escape.content?.[0]?.text).includes('dentro de'),
  JSON.stringify(escape).slice(0, 200)
);

if (symlinkCreated) {
  const symlink = await callTool('convert_file', { path: 'leak.csv' });
  const message = String(symlink.content?.[0]?.text);
  check(
    'symlink se rechaza',
    symlink.isError === true &&
      (message.includes('symlink') || message.includes('dentro de')),
    JSON.stringify(symlink).slice(0, 200)
  );
}

const output = await callTool('preprocess_image', {
  input_path: 'ok.csv',
  output_path: join('..', basename(outside), 'out.png')
});
check(
  'output_path fuera de la raíz se rechaza',
  output.isError === true && String(output.content?.[0]?.text).includes('dentro de'),
  JSON.stringify(output).slice(0, 200)
);

const listing = await request('tools/list', {});
const names = (listing.result?.tools ?? []).map((tool) => tool.name);
check('export_dataset_jsonl está expuesto', names.includes('export_dataset_jsonl'));

const nlp = await callTool('prepare_nlp_data', {
  text: 'Primera oración válida para pruebas. Segunda oración completa del documento.'
});
check(
  'prepare_nlp_data segmenta texto',
  !nlp.isError && String(nlp.content?.[0]?.text).includes('Primera oración'),
  JSON.stringify(nlp).slice(0, 200)
);

const jsonl = await callTool('export_dataset_jsonl', {
  text: 'Primera oración válida para pruebas. Segunda oración completa del documento.',
  source: 'sandbox-test',
  domain: 'qa'
});
check(
  'export_dataset_jsonl ejecuta y conserva metadata',
  !jsonl.isError &&
    String(jsonl.content?.[0]?.text).includes('"source":"sandbox-test"') &&
    String(jsonl.content?.[0]?.text).includes('"domain":"qa"'),
  JSON.stringify(jsonl).slice(0, 200)
);

child.kill();

if (failures.length) {
  console.error(`\nMCP SANDBOX TEST FAILED (${failures.length})`);
  process.exit(1);
}
console.log('\nMCP SANDBOX TEST OK');
