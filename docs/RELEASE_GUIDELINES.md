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
*   **Dependencias de plataforma:** Las librerías de plataforma (`optionalDependencies`) deben coincidir exactamente en versión con el paquete core para evitar incompatibilidades binarias y fallos del ABI al cargar la extensión nativa `.node`. La matriz incluye darwin-arm64, linux-arm64 y variantes musl.

### C. Canal MCP Server 🤖
*   **Destino:** Agentes de IA que consumen herramientas vía Model Context Protocol.
*   **Paquete:** `bgustdown-mcp` (directorio `mcp/`), con manifiesto propio en `mcp/package.json`.
*   **Versionado:** El servidor lee su versión desde ese manifiesto; mantenerlo alineado con el release del core.

---

## 🛠️ 3. Protocolo de Lanzamiento Paso a Paso (Release Pipeline)

Sigue esta lista de verificación rigurosa para realizar un nuevo despliegue de versión (ejemplo para versión `0.2.1`):

### Paso 1: Sincronización de Versión en Manifiestos
Solo hay tres manifiestos que pueden llevar versión:
1.  **Cargo.toml:** `Cargo.toml` (raíz) -> `version = "0.2.1"`
2.  **package.json:** `package.json` (raíz) -> `"version": "0.2.1"`, incluidas las `optionalDependencies` de plataforma.
3.  **MCP Server:** `mcp/package.json` -> `"version": "0.3.0"` (el servidor anuncia este valor en `tools/list`).

Los lockfiles (`Cargo.lock`, `package-lock.json`, `mcp/package-lock.json`) se versionan y deben regenerarse en el mismo commit.

### Paso 2: Validación Local (Release Gate)
Antes de publicar, ejecuta el **gate de verificación** que compila, prueba y audita el contenido de los paquetes de distribución (npm y cargo):
```bash
# Compila (cargo check + napi build), corre smoke tests, escanea que no
# se filtren archivos internos en npm pack / cargo package y regenera SHA256SUMS.
npm run verify
```

### Paso 3: Verificación de Integridad
*   `git fsck --no-dangling` debe salir limpio.
*   Revisa `git log --show-signature` y el `diff` de los archivos de configuración antes de cada release (los commits pueden estar automatizados por agentes).
*   El manifiesto `SHA256SUMS` generado por `npm run verify` debe coincidir con el binario `.node` que se publica (verifícalo con `sha256sum -c SHA256SUMS`).

### Paso 4: Publicación en Crates.io
El crate se publica **desde la raíz** (la raíz es la única fuente de verdad; `docs/crates/` es solo referencia documental). El `[package] exclude` impide que se empaqueten archivos internos (docs, mcp, JS, etc.):
```bash
cargo login <TOKEN>
cargo publish --allow-dirty
```

### Paso 5: Publicación en NPM
1.  Genera los artefactos de compilación nativos para cada plataforma soportada.
2.  Publica los paquetes de arquitectura y finalmente el paquete core:
```bash
# Generar los artefactos finales
napi build --platform --release

# Publicar el paquete core (dispara la verificación de napi-rs)
npm publish

# Publicar el servidor MCP (mismo número de versión)
cd mcp && npm publish
```
3.  Verifica que el tarball publicado coincida con `dist.shasum` y la firma npm (`dist.signatures`).

> **OCR:** los PDFs escaneados requieren el servicio independiente **`bgustreadimg`**, publicado por separado en el ecosistema BGUST.
