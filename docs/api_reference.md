# Referencia de la API Pública

Este documento detalla la interfaz de programación pública expuesta por el motor `bgustdown` tanto en su especificación nativa de **Rust** como en su mapeo de bindings para **Node.js / TypeScript**.

---

## 🦀 1. API Nativa de Rust

La API de Rust devuelve tipos nativos estándar y aprovecha el sistema de tipos asíncronos (`async/await`) de Tokio.

### `Bgustdown` (Estructura Principal)

La estructura central encapsula el motor de conversión de documentos y la preparación de datasets. El OCR de documentos escaneados se delega al servicio independiente `bgustreadimg` (ecosistema BGUST).

#### `Bgustdown::new() -> Result<Self, Error>`
Instancia un nuevo cliente de conversión. No requiere modelos locales: el OCR de PDFs escaneados se delega al servicio independiente `bgustreadimg`.

* **Retorno:**
  * `Ok(Bgustdown)`: Instancia inicializada.
  * `Err(Error)`: Error de configuración o falta de recursos locales.

```rust
use bgustdown::Bgustdown;

let engine = Bgustdown::new()?;
```

#### `Bgustdown::convert(&self, path: String) -> Result<String, Error>`
Método asíncrono para convertir cualquier documento estructurado a Markdown limpio.
* **Argumentos:**
  * `path`: Ruta absoluta o relativa al documento (soporta `.pdf`, `.docx`, `.odt`, `.xlsx`, `.xls`, `.csv`).
* **Retorno:**
  * `Ok(String)`: Documento convertido en Markdown semántico optimizado.

```rust
let markdown = engine.convert("mi_reporte.pdf".to_string()).await?;
```

#### `Bgustdown::prepare_training_data(&self, text: String) -> Result<Vec<String>, Error>`
Segmenta texto limpio en oraciones optimizadas para pipelines NLP/RAG. El trabajo se ejecuta en `tokio::task::spawn_blocking` con un semáforo de 4 conversiones simultáneas, por lo que no bloquea el hilo de JavaScript.
* **Argumentos:**
  * `text`: Texto fuente en Markdown o texto plano (máximo 16 MiB).
* **Retorno:**
  * `Ok(Vec<String>)`: Vector de oraciones curadas y segmentadas.

#### `Bgustdown::export_dataset_jsonl(&self, text: String, source: String, domain: String) -> Result<String, Error>`
Igual que `prepare_training_data`, pero emite un objeto JSONL por oración con `text` y `metadata` (`source`, `domain`, `layout_order`).

```rust
let jsonl = engine.export_dataset_jsonl(text, "local-pdf".into(), "billing".into()).await?;
```

---

## 🟢 2. API de Node.js / TypeScript

Los bindings de JavaScript se exponen a través de clases nativas. El parseo se ejecuta en `spawn_blocking`, fuera del hilo de JavaScript y de los workers de tokio, con concurrencia limitada.

### Definición de Tipos (`index.d.ts`)

```typescript
export class Bgustdown {
  constructor();
  convert(path: string): Promise<string>;
  prepareTrainingData(text: string): Promise<string[]>;
  exportDatasetJsonl(text: string, source: string, domain: string): Promise<string>;
}

export function convertFile(path: string): Promise<string>;
```

### Ejemplos de Integración en JavaScript/TypeScript

#### Conversión Asíncrona Directa:
```javascript
const { convertFile } = require('bgustdown');

async function run() {
  try {
    const md = await convertFile('./datos.xlsx');
    console.log(md);
  } catch (err) {
    console.error("Fallo al convertir archivo:", err);
  }
}
run();
```

#### Uso de la Clase Orientada a Objetos:
```typescript
import { Bgustdown } from 'bgustdown';

const client = new Bgustdown();

async function main() {
  // Convertir documento con limpieza semántica activada por defecto
  const markdown = await client.convert('factura.pdf');
  console.log("Markdown obtenido:", markdown);

  // Preparar dataset para procesamiento NLP posterior
  const sentences = await client.prepareTrainingData(markdown);
  console.log(`Se extrajeron ${sentences.length} oraciones para entrenamiento.`);

  const jsonl = await client.exportDatasetJsonl(markdown, 'local-pdf', 'billing');
  console.log(jsonl.split('\n')[0]);
}
main();
```
