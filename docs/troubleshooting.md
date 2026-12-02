# Guía de Resolución de Problemas (Troubleshooting)

Este documento recopila las soluciones a los errores comunes, advertencias y fallos conocidos durante el desarrollo, compilación o ejecución del motor `bgustdown`.

---

## 🛠️ 1. Errores de Compilación en Cargo (Rust)

### A. Error: "current package believes it's in a workspace when it's not"
Este problema ocurre cuando intentas compilar un subproyecto individual de `bgustdown` dentro de un monorepo que define un `Cargo.toml` de workspace en el directorio padre, pero el subproyecto no está listado explícitamente en el arreglo de `workspace.members`.

* **Solución:**
  Asegúrate de incluir la directiva `[workspace]` vacía en el archivo `Cargo.toml` del subproyecto (ej: en `bgustdown-crates/Cargo.toml`). Esto le indica a Cargo que trate la carpeta como un workspace independiente, aislando su contexto de compilación del padre:
  ```toml
  [workspace]
  ```

### B. Error en dependencias de compilación al enlazar bindings NAPI
Si obtienes errores relacionados con `napi-build` o en la ejecución del script `build.rs`:

* **Solución:**
  * Asegúrate de que las dependencias necesarias de C estén instaladas en tu sistema operativo (`build-essential` en Ubuntu/Debian).
  * Si solo deseas compilar `bgustdown` como una librería de Rust estándar sin dependencias de Node.js, verifica que has configurado el crate-type correcto en el `Cargo.toml`:
    ```toml
    [lib]
    crate-type = ["rlib"]
    ```

---

## 🟢 2. Problemas con los Bindings de Node.js (NPM)

### A. Error: "Cannot find module './bgustdown.<platform>.node'"
Este error ocurre cuando Node.js no puede encontrar el binario nativo compilado para tu plataforma y arquitectura de CPU específica.

* **Solución:**
  * Re-compila el binario localmente corriendo `npm run build` en el directorio del proyecto para regenerar el archivo `.node` correspondiente a tu arquitectura actual.
  * Si estás distribuyendo la aplicación, asegúrate de que el paquete NPM incluya los módulos precompilados opcionales para la plataforma de destino o compila en el entorno de despliegue final.

### B. Error: "worker de conversión no encontrado"
El binding carga correctamente, pero el sandbox no encuentra `bgustdown-worker-<os>-<arch>`. Por diseño la conversión falla cerrado para no parsear documentos no confiables en el proceso de Node.

* **Solución:**
  * Reinstala el paquete para que npm instale el paquete opcional de tu plataforma (`bgustdown-linux-x64-gnu` o `bgustdown-linux-x64-musl`), que contiene el worker.
  * En un checkout local, ejecuta `npm run build:debug` o `npm run build` para compilar y copiar el worker a la raíz.
  * Si usas un worker propio, define `BGUSTDOWN_WORKER_PATH` con la ruta absoluta al binario.
  * El release oficial precompila **Linux x64 (`glibc` y `musl`)**; **macOS y Windows** están marcados como *Coming soon*. En otras plataformas, compila con `npm run build` y apunta `BGUSTDOWN_WORKER_PATH` al worker generado.
  * Si un documento legítimo muy grande excede el límite por defecto de memoria del worker (512 MB), puedes ajustarlo de forma acotada con `BGUSTDOWN_WORKER_MEMORY_MB` (entre 128 y 4096 MB).
  * `BGUSTDOWN_ALLOW_IN_PROCESS=1` permite parsear en el proceso principal, pero **solo** debe usarse en desarrollo: reintroduce el riesgo de abortos nativos por OOM.

---

## 🤖 3. OCR de Documentos Escaneados

### A. El PDF devuelve `BGUST_OCR_REQUIRED`
Cuando un PDF no tiene capa de texto extraíble (documento escaneado), `bgustdown` devuelve el marcador `<!-- BGUST_OCR_REQUIRED -->`. Esto no es un error: **el OCR no es responsabilidad de `bgustdown`**.

* **Solución:**
  * Instala el servicio independiente del ecosistema: `npm install -g bgustreadimg`.
  * Procesa las imágenes del documento con `bgustreadimg` (preprocesamiento Sauvola + OCR).
  * Vuelve a convertir el resultado con `bgustdown`.

### B. `preprocess_image` del MCP reporta que `bgustreadimg` no está instalado
El MCP (`bgustdown-mcp`) carga `bgustreadimg` de forma opcional bajo demanda.

* **Solución:** instala el paquete con `npm install -g bgustreadimg` y reinicia el servidor MCP.
