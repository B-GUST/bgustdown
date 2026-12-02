#!/usr/bin/env bash
# ==============================================================================
# Verifica la firma SSH de SHA256SUMS y comprueba que los artefactos
# coinciden con los hashes firmados.
# ==============================================================================
set -euo pipefail

ROOT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
cd "$ROOT_DIR"

NAMESPACE="${BGUSTDOWN_SIGNATURE_NAMESPACE:-bgustdown-release}"
PRINCIPAL="${BGUSTDOWN_SIGNER_ID:-bgustdown@bgustdown.lat}"
SIGNERS="${BGUSTDOWN_ALLOWED_SIGNERS:-allowed_signers}"
SIGNATURE="${BGUSTDOWN_SIGNATURE_FILE:-SHA256SUMS.sig}"
SUMS="${BGUSTDOWN_SUMS_FILE:-SHA256SUMS}"

for file in "$SUMS" "$SIGNATURE" "$SIGNERS"; do
  if [ ! -f "$file" ]; then
    echo "ERROR: falta $file" >&2
    exit 1
  fi
done

ssh-keygen -Y verify \
  -f "$SIGNERS" \
  -I "$PRINCIPAL" \
  -n "$NAMESPACE" \
  -s "$SIGNATURE" < "$SUMS"

sha256sum -c "$SUMS"
echo "Firma y hashes verificados correctamente."
