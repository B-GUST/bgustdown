import { copyFileSync, existsSync } from 'node:fs';
import { join } from 'node:path';

// Uso:
//   node scripts/copy_worker.mjs [debug|release] [target-triple]
//
// `target-triple` permite compilaciones cruzadas. Sin target se usa el host y
// la ruta clásica `target/<profile>/`. Con target, Cargo escribe en
// `target/<target>/<profile>/`.
const profile = process.argv[2] === 'release' ? 'release' : 'debug';
const target = process.argv[3] || process.env.CARGO_BUILD_TARGET || '';

function platformFor(targetTriple) {
  if (targetTriple.includes('apple-darwin')) return 'macos';
  if (targetTriple.includes('windows')) return 'windows';
  if (targetTriple.includes('linux')) return 'linux';
  if (targetTriple.includes('freebsd')) return 'freebsd';
  if (targetTriple.includes('android')) return 'android';
  return process.platform;
}

function archFor(targetTriple) {
  if (targetTriple.startsWith('x86_64') || targetTriple.startsWith('amd64')) return 'x86_64';
  if (targetTriple.startsWith('aarch64') || targetTriple.startsWith('arm64')) return 'aarch64';
  if (targetTriple.startsWith('i686') || targetTriple.startsWith('i586')) return 'x86';
  if (targetTriple.startsWith('armv7') || targetTriple.startsWith('arm')) return 'arm';
  if (targetTriple.startsWith('riscv64')) return 'riscv64';
  if (targetTriple.startsWith('s390x')) return 's390x';
  return process.arch;
}

const hostPlatform =
  { darwin: 'macos', win32: 'windows' }[process.platform] || process.platform;
const hostArch =
  { x64: 'x86_64', arm64: 'aarch64', ia32: 'x86' }[process.arch] || process.arch;

const rustPlatform = target ? platformFor(target) : hostPlatform;
const rustArch = target ? archFor(target) : hostArch;
const suffix = rustPlatform === 'windows' ? '.exe' : '';
const binary = `bgustdown-worker${suffix}`;
const source = target
  ? join('target', target, profile, binary)
  : join('target', profile, binary);

if (!existsSync(source)) {
  console.error(
    `No se encontró ${source}. Ejecuta cargo build --${profile} --bin bgustdown-worker ` +
      `${target ? `--target ${target} ` : ''}primero.`,
  );
  process.exit(1);
}

const destination = `bgustdown-worker-${rustPlatform}-${rustArch}${suffix}`;
copyFileSync(source, destination);
console.log(`Worker copiado a ${destination}`);
