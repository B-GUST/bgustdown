import {
  chmodSync,
  copyFileSync,
  existsSync,
  readFileSync,
  readdirSync,
  writeFileSync,
} from 'node:fs';
import { basename, join } from 'node:path';

// Distribuye los workers compilados por la matriz de release a los paquetes
// opcionales de plataforma (`npm/<platformArchABI>/`). NAPI-RS solo copia los
// `.node`; sin este paso, `npm install` en macOS/Windows/musl descargaría el
// binding correcto pero no encontraría el worker del sandbox.
//
// Cada trabajo de la matriz sube su propio artefacto, así que los workers de
// Linux gnu y musl (mismo nombre de archivo) no se pisan: se buscan dentro de
// `artifacts/<platformArchABI>/`.

const npmDir = 'npm';
const archMap = {
  x64: 'x86_64',
  arm64: 'aarch64',
  arm: 'arm',
  ia32: 'x86',
  riscv64: 'riscv64',
  s390x: 's390x',
};

function workerCandidates(directory) {
  if (directory.startsWith('linux-')) {
    const arch = archMap[directory.split('-')[1]];
    return arch ? [`bgustdown-worker-linux-${arch}`] : [];
  }
  if (directory.startsWith('darwin-')) {
    if (directory === 'darwin-universal') {
      return [
        'bgustdown-worker-macos-x86_64',
        'bgustdown-worker-macos-aarch64',
      ];
    }
    return [
      directory.endsWith('arm64')
        ? 'bgustdown-worker-macos-aarch64'
        : 'bgustdown-worker-macos-x86_64',
    ];
  }
  if (directory.startsWith('win32-')) {
    const arch = archMap[directory.split('-')[1]];
    return arch ? [`bgustdown-worker-windows-${arch}.exe`] : [];
  }
  if (directory.startsWith('android-')) {
    return [
      directory.endsWith('arm-eabi')
        ? 'bgustdown-worker-android-arm'
        : 'bgustdown-worker-android-aarch64',
    ];
  }
  if (directory.startsWith('freebsd-')) {
    return ['bgustdown-worker-freebsd-x86_64'];
  }
  return [];
}

function artifactDirectories(directory) {
  const directories = [directory];
  if (directory === 'darwin-universal') {
    directories.push('darwin-x64', 'darwin-arm64');
  }
  return directories;
}

function findWorker(workerName, directory) {
  for (const artifactDirectory of artifactDirectories(directory)) {
    const candidate = join('artifacts', artifactDirectory, workerName);
    if (existsSync(candidate)) return candidate;
  }
  for (const candidate of [
    join('artifacts', workerName),
    join('.', workerName),
  ]) {
    if (existsSync(candidate)) return candidate;
  }
  return null;
}

const rootManifest = JSON.parse(readFileSync('package.json', 'utf8'));

function updateManifest(directory, copied) {
  const manifestPath = join(npmDir, directory, 'package.json');
  if (!existsSync(manifestPath)) return;
  const manifest = JSON.parse(readFileSync(manifestPath, 'utf8'));
  manifest.files = Array.from(new Set([...(manifest.files || []), ...copied]));
  if (rootManifest.repository && !manifest.repository) {
    manifest.repository = rootManifest.repository;
  }
  writeFileSync(manifestPath, `${JSON.stringify(manifest, null, 2)}\n`);
}

if (!existsSync(npmDir)) {
  console.error(`No existe ${npmDir}/. Ejecuta 'napi create-npm-dir -t .' primero.`);
  process.exit(1);
}

let copiedTotal = 0;
for (const entry of readdirSync(npmDir, { withFileTypes: true })) {
  if (!entry.isDirectory()) continue;
  const directory = entry.name;
  const copied = [];
  for (const workerName of workerCandidates(directory)) {
    const source = findWorker(workerName, directory);
    if (!source) {
      console.warn(`  AVISO: falta ${workerName} para npm/${directory}`);
      continue;
    }
    const destination = join(npmDir, directory, workerName);
    copyFileSync(source, destination);
    if (!workerName.endsWith('.exe')) {
      chmodSync(destination, 0o755);
    }
    copied.push(workerName);
    copiedTotal += 1;
  }
  updateManifest(directory, copied);
  if (copied.length > 0) {
    console.log(`  npm/${directory}: ${copied.join(', ')}`);
  }
}

// El gate de `npm pack` exige un worker en el paquete raíz y `smoke.mjs`
// necesita el binding `.node` del host para probar el paquete en el job de
// publicación. `bootstrap.js` prefiere siempre el worker del paquete de
// plataforma, así que los archivos de la raíz solo cubren builds locales,
// smoke tests y fallbacks.
if (!readdirSync('.').some((entry) => entry.startsWith('bgustdown-worker-'))) {
  const fallback =
    findWorker('bgustdown-worker-linux-x86_64', 'linux-x64-gnu') ||
    findWorker('bgustdown-worker-linux-x86_64', 'linux-x64-musl');
  if (fallback) {
    const rootWorker = basename(fallback);
    copyFileSync(fallback, rootWorker);
    if (!rootWorker.endsWith('.exe')) {
      chmodSync(rootWorker, 0o755);
    }
    console.log(`  raíz: ${rootWorker} (respaldo)`);
  }
}

const hostBinding = join(npmDir, 'linux-x64-gnu', 'bgustdown.linux-x64-gnu.node');
if (!existsSync('bgustdown.linux-x64-gnu.node') && existsSync(hostBinding)) {
  copyFileSync(hostBinding, 'bgustdown.linux-x64-gnu.node');
  console.log('  raíz: bgustdown.linux-x64-gnu.node (para smoke test)');
}

if (copiedTotal === 0) {
  console.error('No se copió ningún worker a los paquetes de plataforma.');
  process.exit(1);
}
