#!/usr/bin/env bash
# ==============================================================================
# Firma de artefactos de release con SSH Signatures (ssh-keygen -Y).
#
# Requiere una clave privada Ed25519/RSA ya existente:
#   export BGUSTDOWN_SIGNING_KEY=/ruta/segura/bgustdown-release
#
# Genera/actualiza:
#   SHA256SUMS       hashes de todos los .node y workers de la plataforma
#   SHA256SUMS.sig   firma detached sobre SHA256SUMS
#   allowed_signers  clave pública con el principal de release
#
# No se debe versionar la clave privada.
# ==============================================================================
set -euo pipefail

ROOT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
cd "$ROOT_DIR"

NAMESPACE="${BGUSTDOWN_SIGNATURE_NAMESPACE:-bgustdown-release}"
PRINCIPAL="${BGUSTDOWN_SIGNER_ID:-bgustdown@bgustdown.lat}"

if [ -z "${BGUSTDOWN_SIGNING_KEY:-}" ]; then
  echo "ERROR: define BGUSTDOWN_SIGNING_KEY con la ruta a la clave privada." >&2
  exit 1
fi
if [ ! -f "$BGUSTDOWN_SIGNING_KEY" ]; then
  echo "ERROR: no existe la clave: $BGUSTDOWN_SIGNING_KEY" >&2
  exit 1
fi
if ! command -v ssh-keygen >/dev/null 2>&1; then
  echo "ERROR: ssh-keygen no está disponible." >&2
  exit 1
fi

shopt -s nullglob
PLATFORM_NODES=(npm/*/*.node)
if [ "${#PLATFORM_NODES[@]}" -gt 0 ]; then
  ARTIFACTS=(npm/*/*.node npm/*/bgustdown-worker-*)
else
  ARTIFACTS=(*.node bgustdown-worker-*)
fi
if [ "${#ARTIFACTS[@]}" -eq 0 ]; then
  echo "ERROR: no hay artefactos .node ni workers para firmar." >&2
  exit 1
fi

sha256sum "${ARTIFACTS[@]}" > SHA256SUMS
ssh-keygen -Y sign -f "$BGUSTDOWN_SIGNING_KEY" -n "$NAMESPACE" SHA256SUMS >/dev/null

{
  printf '%s ' "$PRINCIPAL"
  ssh-keygen -y -f "$BGUSTDOWN_SIGNING_KEY"
} > allowed_signers

echo "Firmado: SHA256SUMS.sig"
echo "Principal: $PRINCIPAL"
echo "Namespace: $NAMESPACE"
echo "Artefactos: ${#ARTIFACTS[@]}"
echo
echo "Verificar con:"
echo "  BGUSTDOWN_ALLOWED_SIGNERS=allowed_signers ./scripts/verify_signature.sh"
