'use strict';

// Punto de entrada estable del paquete. `index.js` lo regenera NAPI-RS en
// cada build, así que la lógica propia (ruta del worker de sandbox) vive aquí.
//
// El worker se publica en el paquete opcional de la plataforma
// (`bgustdown-<platform>-<arch>[-<libc>]`) junto al binding `.node`. Si el
// paquete opcional no está instalado (build local), se usa el worker que
// `copy_worker.mjs` deja en la raíz del proyecto.
const { existsSync } = require('node:fs');
const { dirname, join } = require('node:path');

const { platform, arch } = process;

function isMusl() {
  if (!process.report || typeof process.report.getReport !== 'function') {
    return true;
  }
  const { glibcVersionRuntime } = process.report.getReport().header;
  return !glibcVersionRuntime;
}

function platformPackages() {
  if (platform === 'linux') {
    const libc = isMusl() ? 'musl' : 'gnu';
    switch (arch) {
      case 'x64':
        return [`bgustdown-linux-x64-${libc}`];
      case 'arm64':
        return [`bgustdown-linux-arm64-${libc}`];
      case 'arm':
        return [
          `bgustdown-linux-arm-${libc === 'musl' ? 'musleabihf' : 'gnueabihf'}`,
        ];
      case 'riscv64':
        return [`bgustdown-linux-riscv64-${libc}`];
      case 's390x':
        return ['bgustdown-linux-s390x-gnu'];
      default:
        return [];
    }
  }
  if (platform === 'darwin') {
    return ['bgustdown-darwin-universal', `bgustdown-darwin-${arch}`];
  }
  if (platform === 'win32') {
    return [`bgustdown-win32-${arch === 'arm64' ? 'arm64' : arch}-msvc`];
  }
  if (platform === 'android') {
    return [`bgustdown-android-${arch === 'arm' ? 'arm-eabi' : arch}`];
  }
  if (platform === 'freebsd') {
    return ['bgustdown-freebsd-x64'];
  }
  return [];
}

const workerPlatform = { darwin: 'macos', win32: 'windows' }[platform] || platform;
const workerArch = { x64: 'x86_64', arm64: 'aarch64', ia32: 'x86' }[arch] || arch;
const workerName = `bgustdown-worker-${workerPlatform}-${workerArch}${
  platform === 'win32' ? '.exe' : ''
}`;

function resolveWorker() {
  if (process.env.BGUSTDOWN_WORKER_PATH) {
    return process.env.BGUSTDOWN_WORKER_PATH;
  }

  const candidates = [];
  for (const packageName of platformPackages()) {
    for (const manifest of [
      `${packageName}/package.json`,
      packageName,
    ]) {
      try {
        // `require.resolve` no ejecuta el binding: solo localiza el paquete
        // opcional instalado para esta plataforma.
        const resolved = require.resolve(manifest);
        candidates.push(join(dirname(resolved), workerName));
        break;
      } catch {
        // El paquete opcional puede no existir en un checkout local.
      }
    }
  }
  candidates.push(join(__dirname, workerName));

  return candidates.find((candidate) => existsSync(candidate));
}

const workerPath = resolveWorker();
if (workerPath) {
  process.env.BGUSTDOWN_WORKER_PATH = workerPath;
}

module.exports = require('./index.js');
