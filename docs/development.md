# Guía de Desarrollo Local y Pruebas

Esta guía está destinada a desarrolladores que deseen compilar, depurar, ejecutar pruebas unitarias y medir el rendimiento del motor `bgustdown`.

---

## 🛠️ 1. Entorno de Desarrollo Local

### Requisitos Técnicos
Asegúrate de contar con las siguientes herramientas en tu sistema operativo:
* **Compilador C / GCC:** Necesario para compilar dependencias nativas de bajo nivel.
* **Rust & Cargo (v1.75+):** Cadena de herramientas nativa para el motor en Rust.
* **Node.js (v18+) y npm:** Para la construcción de bindings.

---

## 🧪 2. Ejecución de la Suite de Pruebas

El proyecto cuenta con una suite completa de pruebas para garantizar que los parsers y algoritmos de segmentación semántica funcionen de forma estable.

### Pruebas en Rust (Crate Principal y Worker)
Para ejecutar todas las pruebas unitarias del motor y del sandbox worker:
```bash
# Ejecutar todas las pruebas (lib + bgustdown-worker)
cargo test --all-targets

# Ejecutar pruebas filtradas por módulo
cargo test spreadsheet_guard
```

### Pruebas de Integración en Node.js y MCP
Después de compilar los bindings y el worker (`npm run build:debug` o `npm run build`), ejecuta smoke tests y pruebas de sandbox del MCP:
```bash
npm test
```

---

## 🏎️ 3. Lints, Seguridad y Estilo de Código

Es obligatorio validar formato, lints y auditoría de dependencias antes de proponer cambios:

```bash
# 1. Comprobar formateo de código
cargo fmt --all -- --check

# 2. Corregir automáticamente formateo inadecuado
cargo fmt --all

# 3. Validar con el linter de Rust (cero advertencias)
cargo clippy --all-targets -- -D warnings

# 4. Auditar dependencias Rust y npm
cargo audit
npm audit
npm --prefix mcp audit --omit=dev
```

---

## 🔒 4. Gate de Verificación de Release

Antes de publicar o etiquetar una versión, ejecuta el gate local que valida compilación, smoke tests, checksums, empaquetado limpio (`npm pack` / `cargo package`) y firma SSH:

```bash
export BGUSTDOWN_SIGNING_KEY=~/.ssh/bgustdown-release
export BGUSTDOWN_REQUIRE_SIGNATURE=1
npm run verify
```
