#!/usr/bin/env bash
# ==============================================================================
# bgustdown Release Verification Gate
# Builds the native binary, runs smoke tests, and ensures no internal files
# leak into the npm / cargo distribution packages. Run BEFORE git push and
# before `npm publish` / `cargo publish`.
#
# Variables:
#   BGUSTDOWN_SKIP_BUILD=1          reutiliza artefactos ya compilados
#   BGUSTDOWN_SIGNING_KEY=<ruta>    firma SHA256SUMS con SSH Signatures
#   BGUSTDOWN_REQUIRE_SIGNATURE=1   falla si no hay firma verificada
# ==============================================================================

set -euo pipefail

ROOT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
cd "$ROOT_DIR"

VERSION="$(node -p "require('./package.json').version")"
echo "==> bgustdown release verification v${VERSION}"
echo

FAIL=0

echo "==> [1/6] cargo check"
if ! cargo check --quiet; then FAIL=1; echo "    FAILED"; else echo "    OK"; fi

echo "==> [2/6] build (napi + worker)"
if [ "${BGUSTDOWN_SKIP_BUILD:-0}" = "1" ]; then
  echo "    SKIPPED (BGUSTDOWN_SKIP_BUILD=1)"
elif ! npm run build; then
  FAIL=1; echo "    FAILED"
else
  echo "    OK"
fi

echo "==> [3/6] node smoke test"
if ! node scripts/smoke.mjs; then FAIL=1; echo "    FAILED"; else echo "    OK"; fi

echo "==> [4/6] Artefactos, hashes y firma"
shopt -s nullglob
PLATFORM_NODES=(npm/*/*.node)
if [ "${#PLATFORM_NODES[@]}" -gt 0 ]; then
  ARTIFACTS=(npm/*/*.node npm/*/bgustdown-worker-*)
else
  ARTIFACTS=(*.node bgustdown-worker-*)
fi
if [ "${#ARTIFACTS[@]}" -eq 0 ]; then
  echo "    FAILED: no se generó ningún binario .node ni worker"
  FAIL=1
else
  sha256sum "${ARTIFACTS[@]}" > SHA256SUMS
  if ! sha256sum -c SHA256SUMS; then
    FAIL=1
    echo "    FAILED (sha256sum)"
  else
    echo "    OK (${#ARTIFACTS[@]} artefactos)"
  fi

  if [ -n "${BGUSTDOWN_SIGNING_KEY:-}" ]; then
    if ! bash scripts/sign_release.sh; then
      FAIL=1
      echo "    FAILED (firma)"
    else
      echo "    OK (SHA256SUMS.sig)"
    fi
  fi

  if [ -f SHA256SUMS.sig ] && [ -f allowed_signers ]; then
    if ! bash scripts/verify_signature.sh; then
      FAIL=1
      echo "    FAILED (verificación de firma)"
    fi
  elif [ "${BGUSTDOWN_REQUIRE_SIGNATURE:-0}" = "1" ]; then
    FAIL=1
    echo "    FAILED: BGUSTDOWN_REQUIRE_SIGNATURE=1 y no hay SHA256SUMS.sig/allowed_signers"
  else
    echo "    AVISO: SHA256SUMS sin firma. Para release: exporta BGUSTDOWN_SIGNING_KEY"
    echo "    y publica con 'npm publish --provenance'."
  fi
fi

echo "==> [5/6] npm pack (forbidden internal files scan)"
TMP_DIR="$(mktemp -d)"
if ! npm pack --pack-destination "$TMP_DIR" >/dev/null 2>&1; then
  FAIL=1; echo "    FAILED (npm pack)"
else
  TARBALL="$(ls "$TMP_DIR"/*.tgz)"
  node -e '
    const { execSync } = require("child_process");
    const files = execSync(`tar -tzf "${process.argv[1]}"`).toString()
      .split("\n").filter(Boolean).map(f => f.replace(/^package\//, ""));
    const forbidden = files.filter(f =>
      /\/?(\.git|\.GCC|\.gemini|\.antigravitycli|node_modules|target|models)\//.test(f) ||
      /(^|\/)(\.gitignore|AGENTS\.md|CLAUDE\.md|CONTRIBUTING\.md|SKILL\.md|mcp|src|docs|\.node)$/.test(f) ||
      /\.(tgz|tar\.gz)$/.test(f)
    );
    if (forbidden.length) { console.error("FORBIDDEN IN NPM PACK:"); forbidden.forEach(f => console.error("  - " + f)); process.exit(1); }
    const required = ["bootstrap.js", "index.js", "index.d.ts", "cli.js", "README.md", "LICENSE"];
    const missing = required.filter(r => !files.includes(r));
    if (missing.length) { console.error("MISSING CORE FILES:", missing.join(", ")); process.exit(1); }
    if (!files.some(f => /^bgustdown-worker-/.test(f))) {
      console.error("MISSING SANDBOX WORKER IN NPM PACK"); process.exit(1);
    }
    console.log("    npm pack clean (" + files.length + " files)");
  ' "$TARBALL" || { FAIL=1; echo "    FAILED"; }
fi

echo "==> [6/6] cargo package list (forbidden internal files scan)"
if ! cargo package --allow-dirty --no-verify --list > "$TMP_DIR/cargo-list.txt" 2>/dev/null; then
  FAIL=1; echo "    FAILED (cargo package)"
else
  node -e '
    const fs = require("fs");
    const files = fs.readFileSync(process.argv[1], "utf8").split("\n").filter(Boolean);
    const forbidden = files.filter(f => !f.includes(".cargo_vcs_info.json") && /\.node$|\.js$|(^|\/)package\.json$|docs\/|SKILL\.md|mcp\/|\.tgz/.test(f));
    if (forbidden.length) { console.error("FORBIDDEN IN CARGO PACKAGE:"); forbidden.forEach(f => console.error("  - " + f)); process.exit(1); }
    console.log("    cargo package clean (" + files.length + " files)");
  ' "$TMP_DIR/cargo-list.txt" || { FAIL=1; echo "    FAILED"; }
fi
rm -rf "$TMP_DIR"

echo
if [ "$FAIL" -ne 0 ]; then
  echo "==> RELEASE VERIFICATION FAILED — do NOT publish."
  exit 1
fi
echo "==> RELEASE VERIFICATION OK — ready to git push, npm publish, cargo publish."
