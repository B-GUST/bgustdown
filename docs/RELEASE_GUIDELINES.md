# Guía de Versionado y Protocolo de Lanzamiento (SemVer & Multi-Distribución) 🚀

Este documento detalla el estándar y protocolo de publicación para **`bgustdown`** con el fin de asegurar la estabilidad, sincronización y compatibilidad del core del ecosistema tanto en **crates.io** como en **NPM**.

---

## 📐 1. Estrategia de Versionado (SemVer)

`bgustdown` sigue estrictamente el estándar de **Semantic Versioning (SemVer)**: `MAJOR.MINOR.PATCH`.

*   **PATCH (x.y.PATCH):** Corrección de errores que no cambian el comportamiento del API ni rompen compatibilidad (ej: corrección en conversor de PDFs).
*   **MINOR (x.MINOR.z):** Nuevas funcionalidades compatibles hacia atrás (ej: añadir soporte para nuevos tipos de documentos corporativos) o cambios estructurales como la unificación de dependencias.
*   **MAJOR (MAJOR.y.z):** Cambios incompatibles con versiones anteriores en la API pública de Rust o Node.js.

---

## 🏛️ 2. Estructura Híbrida de Distribución

El proyecto está diseñado bajo una arquitectura de **compilación dual** que se divide en dos canales oficiales:

### A. Canal Rust (Crates.io) 🦀
*   **Destino:** Consumidores de Rust que importan `bgustdown` como biblioteca nativa.
*   **Tipo de compilación:** `rlib` + `cdylib` (el `cdylib` lo usa NAPI-RS).
*   **Manifiesto de Publicación:** `Cargo.toml` en la raíz. Es la única fuente de verdad; ya no existen copias en `docs/crates/`.

### B. Canal Node.js (NPM) 🟢
*   **Destino:** Desarrolladores de Node.js y ejecución en CLI.
*   **Tipo de compilación:** Dinámica (`cdylib` + NAPI-RS bindings).
*   **Manifiesto de Publicación:** `package.json` en la raíz. Es la única fuente de verdad; ya no existen copias en `docs/npm/`.
*   **Dependencias de plataforma:** Las librerías de plataforma (`optionalDependencies`) deben coincidir exactamente en versión con el paquete core para evitar incompatibilidades binarias y fallos del ABI al cargar la extensión nativa `.node`. Actualmente el soporte precompilado cubre **Linux x64 (`linux-x64-gnu` y `linux-x64-musl`)**; **macOS y Windows** están marcados como *Coming soon*.

### C. Canal MCP Server 🤖
*   **Destino:** Agentes de IA que consumen herramientas vía Model Context Protocol.
*   **Paquete:** `bgustdown-mcp` (directorio `mcp/`), con manifiesto propio en `mcp/package.json`.
*   **Versionado:** El servidor lee su versión desde ese manifiesto; mantenerlo alineado con el release del core.

---

## 🛠️ 3. Protocolo de Lanzamiento Paso a Paso (Release Pipeline)

Sigue esta lista de verificación rigurosa para realizar un nuevo despliegue de versión (ejemplo para versión `0.2.2`):

### Paso 1: Sincronización de Versión en Manifiestos
Solo hay tres manifiestos que pueden llevar versión:
1.  **Cargo.toml:** `Cargo.toml` (raíz) -> `version = "0.2.2"`
2.  **package.json:** `package.json` (raíz) -> `"version": "0.2.2"`, incluidas las `optionalDependencies` de plataforma.
3.  **MCP Server:** `mcp/package.json` -> `"version": "0.3.1"` (el servidor anuncia este valor en `tools/list`).

Los lockfiles (`Cargo.lock`, `package-lock.json`, `mcp/package-lock.json`) se versionan y deben regenerarse en el mismo commit.

### Paso 2: Validación Local (Release Gate)
Antes de publicar, ejecuta el **gate de verificación** que compila, prueba y audita el contenido de los paquetes de distribución (npm y cargo):
```bash
# Compila (cargo check + napi build + worker), corre smoke tests, genera
# SHA256SUMS, escanea que no se filtren archivos internos y verifica la firma.
export BGUSTDOWN_SIGNING_KEY=/ruta/segura/bgustdown-release
export BGUSTDOWN_REQUIRE_SIGNATURE=1
npm run verify
```

`scripts/verify_release.sh` genera `SHA256SUMS` **antes** de `npm pack`. En CI (cuando existen los paquetes en `npm/*/*.node`) firma todos los binarios `.node` y workers de `linux-x64-gnu` y `linux-x64-musl`; en builds locales firma los artefactos de la raíz. `SHA256SUMS`, `SHA256SUMS.sig` y `allowed_signers` se publican como **assets del GitHub Release**, no dentro del tarball npm: los paquetes de plataforma se verifican además con la integridad y la procedencia de npm. Si `BGUSTDOWN_REQUIRE_SIGNATURE=1` y no hay `SHA256SUMS.sig`/`allowed_signers`, el gate falla.

### Paso 3: Verificación de Integridad
*   `git fsck --no-dangling` debe salir limpio.
*   Revisa `git log --show-signature` y el `diff` de los archivos de configuración antes de cada release (los commits pueden estar automatizados por agentes).
*   `SHA256SUMS` debe coincidir con todos los `.node` y workers publicados (`sha256sum -c SHA256SUMS`).
*   La firma SSH debe verificar con el principal y namespace de release:
    ```bash
    BGUSTDOWN_ALLOWED_SIGNERS=allowed_signers ./scripts/verify_signature.sh
    ```
*   La clave privada **nunca** se versiona. `allowed_signers` (clave pública) se genera a partir de la clave de firma y se publica como asset del release; `SHA256SUMS.sig` también es un artefacto de release.

### Paso 4: Publicación en Crates.io
El crate se publica **desde la raíz** (la raíz es la única fuente de verdad; `docs/crates/` es solo referencia documental). El `[package] exclude` impide que se empaqueten archivos internos (docs, mcp, JS, etc.):
```bash
cargo login <TOKEN>
cargo publish --allow-dirty
```

### Paso 5: Publicación en NPM
El release para **Linux x64 (`gnu` y `musl`)** lo ejecuta `.github/workflows/release.yml` al empujar un tag `v*` (macOS y Windows: *Coming soon*):

**Secretos requeridos en GitHub (Environment `release`):**
*   `BGUSTDOWN_SIGNING_KEY_B64`: clave privada SSH Ed25519 codificada en Base64 en una línea (`ssh-keygen -t ed25519 -N "" -C "bgustdown@bgustdown.lat" -f ~/.ssh/bgustdown-release && base64 -w 0 ~/.ssh/bgustdown-release`). Nunca se guarda en Git.
*   `NPM_TOKEN`: token de publicación de npm.

**Flujo del pipeline:**
1.  La matriz compila el binding y el worker para `linux-x64-gnu` en `ubuntu-latest` y para `linux-x64-musl` de forma nativa dentro de `rust:1-alpine` (con smoke test en ambos entornos), y sube `bgustdown.<platform>.node` + `bgustdown-worker-*` como artefactos.
2.  El trabajo de publicación descarga los artefactos, ejecuta `napi create-npm-dir`, `napi artifacts` y `scripts/prepare_npm_packages.mjs`. Este último copia el worker correcto a cada paquete opcional (`npm/<platform>/`), restaura `chmod 0755`, asegura `repository` y `files` en sus manifiestos, y deja una copia de `linux-x64-gnu` en la raíz para las pruebas de smoke/MCP.
3.  Se ejecutan `npm --prefix mcp test` y el gate `BGUSTDOWN_SKIP_BUILD=1 BGUSTDOWN_REQUIRE_SIGNATURE=1 scripts/verify_release.sh`, que verifica, firma los binarios de `linux-x64-gnu` y `linux-x64-musl` y exige `SHA256SUMS.sig`.
4.  `npm publish --provenance --access public` (con `NPM_CONFIG_PROVENANCE=true`) publica los paquetes de plataforma (vía `prepublishOnly` → `napi prepublish`) y el paquete core `bgustdown`; a continuación el workflow publica también `bgustdown-mcp` con `--provenance` si su versión aún no existe en npm.
5.  `softprops/action-gh-release` publica `SHA256SUMS`, `SHA256SUMS.sig` y `allowed_signers` como assets del GitHub Release.

Para un release local de una sola plataforma:
```bash
npm run build
export BGUSTDOWN_SIGNING_KEY=/ruta/segura/bgustdown-release
export BGUSTDOWN_REQUIRE_SIGNATURE=1
npm run verify
npm publish --provenance --access public
```

Verifica que el tarball publicado coincida con `dist.shasum`, la firma npm (`dist.signatures`) y la procedencia (`npm audit signatures` o la UI de npm).

> **OCR:** los PDFs escaneados requieren el servicio independiente **`bgustreadimg`**, publicado por separado en el ecosistema BGUST.
