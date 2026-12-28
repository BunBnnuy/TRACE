# trace-analysis · vista previa acotada para modelos desde paquetes de incidente

Crate Rust autónomo que consume un **paquete de incidente ya exportado** por
`trace-incident` (contrato real de la exportación `1717180`) y prepara una
vista previa estructurada, acotada y verificable para alimentar a un modelo.

- No depende de Tauri, JUMP, escritorio, CLI, red ni APIs de modelos.
- No depende en tiempo de ejecución de `trace-evidence`, `trace-logs` ni
  `trace-incident`: replica la validación del contrato exportado con
  `serde`, `serde_json`, `sha2` y `png`. Las dependencias de desarrollo
  `trace-incident`/`trace-evidence` solo se usan en pruebas sintéticas para
  generar paquetes reales.
- Prohíbe `unsafe` (`#![forbid(unsafe_code)]`) y documenta su API pública.
- Solo lee el directorio canónico del paquete exportado; **nunca recorre ni
  abre la sesión original** (`session.json`, `logs.json` de origen, capturas
  no exportadas, etc.).
- No ejecuta acciones, no escribe archivos, no modifica el paquete, no invoca
  procesos ni modelos y no accede a la red.

## Flujo de uso

```rust
use std::path::Path;
use trace_analysis::{
    AnalysisRequest, AnalysisError, IncidentPackage,
};

fn preparar() -> Result<(), AnalysisError> {
    // 1. Abre y valida manifiesto, integridad, rutas, PNG y contratos.
    let package = IncidentPackage::open(Path::new("trace-incident-S"))?;

    // 2. El anfitrión puede mostrar las opciones desmarcadas por defecto:
    for shot in package.screenshot_candidates() {
        let _ = (&shot.screenshot_id, &shot.package_path, shot.width, shot.height);
    }
    for entry in package.log_entry_candidates() {
        let _ = (&entry.entry_id, entry.at_ms, &entry.level);
    }

    // 3. Selección explícita. Vacía (Default) = ninguna imagen ni log.
    let request = AnalysisRequest::new()
        .with_screenshot("captura-01")
        .with_log_entry("entry-10-aaaaaaaaaaaaaaaa");

    // 4. Contexto estructurado acotado + imágenes verificadas.
    let preview = package.prepare_model_input(&request)?;
    let context_json = preview.context_json()?; // <= MAX_CONTEXT_JSON_BYTES
    let images = &preview.selected_images;       // bytes PNG verificados

    // 5. Validación de la respuesta del modelo (rechaza IDs inventados).
    let response_json = r#"{
      "summary": "Resumen",
      "findings": [{
        "statement": "Hallazgo",
        "kind": "observation",
        "evidence_ids": ["image:captura-01"]
      }],
      "limitations": []
    }"#;
    let validated = preview.validate_response_json(response_json)?;
    let _ = (context_json, images, validated);
    Ok(())
}
```

También existe la función libre
`trace_analysis::prepare_model_input(&package, &request)`.

## API pública

### Paquete y candidatos

- `IncidentPackage::open(root: &Path) -> Result<IncidentPackage, AnalysisError>`
  - Exige una raíz de directorio local regular, sin enlaces simbólicos ni
    puntos de reanálisis.
  - Lee `manifest.json` con límite de 4 MiB y lo analiza con campos
    desconocidos rechazados.
  - Valida `manifest_version: "1"`, `package_schema:
    "trace-incident-package"`, `contract_version` `"0.2"`/`"0.3"`,
    `session_id`, `source_session_sha256` y la lista `files`.
  - Exige los archivos obligatorios `BUG_REPORT.md`, `REPRODUCTION.md`,
    `AGENT_INSTRUCTIONS.md` y `steps.json`; `filtered-logs.json` y
    `LOG_REFERENCES.md` deben existir ambos o ninguno; cualquier otro archivo
    debe ser un PNG referenciado por `selected_screenshots`.
  - Rechaza rutas absolutas, `..`, barras invertidas, unidades, UNC, ADS,
    segmentos ocultos, nombres reservados de Windows, caracteres de control y
    rutas fuera de la raíz canónica.
  - Inventaría el árbol real del paquete sin seguir enlaces y rechaza
    archivos o directorios no listados.
  - Comprueba tamaño exacto y SHA-256 de cada archivo del manifiesto; valida
    cabeceras PNG y dimensiones; analiza `steps.json` y `filtered-logs.json`
    con sus contratos reales y referencias internas.
- Accesores: `session_id()`, `contract_version()`,
  `source_session_sha256()`, `manifest_sha256()`,
  `screenshot_candidates()`, `log_entry_candidates()`,
  `has_filtered_logs()`.
- `ScreenshotCandidate`: `screenshot_id`, `package_path`, `width`, `height`,
  `sha256`, `bytes`.
- `LogEntryCandidate`: `entry_id`, `at_ms`, `timestamp_utc`, `level`,
  `source_id`, `correlated_evidence_count`. No expone mensajes ni etiquetas.
- `IncidentPackage::prepare_model_input(&AnalysisRequest)`.

### Petición explícita (desmarcada por defecto)

- `AnalysisRequest::new()` y `Default` crean una selección **vacía**.
- `selected_screenshots: Vec<String>` y `selected_log_entries: Vec<String>`.
- `with_screenshot`, `with_screenshots`, `with_log_entry`, `with_log_entries`.
- Las imágenes y los logs solo se incluyen por ID explícito en la petición.
- Los documentos Markdown (`BUG_REPORT.md`, `REPRODUCTION.md`,
  `LOG_REFERENCES.md`, `AGENT_INSTRUCTIONS.md`) se verifican por tamaño y
  SHA-256, pero su contenido **no se parsea ni se usa para seleccionar**
  imágenes, logs ni evidencia. Tampoco se usan leyendas, mensajes, etiquetas,
  nombres UIA ni otros campos libres como fuente de selección.
- Se rechazan duplicados, IDs con formato inválido, IDs inexistentes,
  selecciones por encima de los máximos y selección de logs en paquetes sin
  `filtered-logs.json`.
- Las imágenes seleccionadas se vuelven a leer con ruta segura y se verifica
  de nuevo tamaño, SHA-256 y decodificación PNG completa antes de devolver sus
  bytes.

### Vista previa y validación de respuestas

`prepare_model_input` devuelve `ModelInputPreview`:

- `context: ModelInputContext`: contexto serializable.
- `selected_images: Vec<SelectedImage>`: metadatos y bytes de las imágenes
  seleccionadas, con `evidence_id`, `screenshot_id`, `package_path`,
  `media_type`, `width`, `height`, `sha256` y `bytes`.
- `context_json() -> Result<String, AnalysisError>`: JSON compacto
  determinista; su tamaño no supera `MAX_CONTEXT_JSON_BYTES`.
- `validate_response_json(&str) -> Result<ModelResponse, AnalysisError>`:
  analiza JSON estricto y valida campos, límites y citas.
- `validate_response(&ModelResponse) -> Result<(), AnalysisError>`: valida una
  respuesta ya tipada.

`ModelResponse` exige exactamente los campos `summary`, `findings` y
`limitations` (sin propiedades adicionales):

```json
{
  "summary": "texto no vacío, <= 4000 caracteres",
  "findings": [
    {
      "statement": "texto no vacío, <= 1000 caracteres",
      "kind": "observation | tester_report | hypothesis",
      "evidence_ids": ["uno o más IDs exactos de evidence_index (1..=8)"]
    }
  ],
  "limitations": ["texto no vacío, <= 500 caracteres (0..=16)"]
}
```

- `findings` requiere entre 1 y 32 elementos; `limitations`, hasta 16.
- Cada cita debe existir exactamente en `evidence_index`; se rechazan IDs
  inventados, IDs sin prefijo, citas duplicadas dentro de un hallazgo y
  `observation` sustentada solo en anotaciones del tester.
- Los errores no repiten el ID inventado ni el texto de la respuesta.
- Los IDs de evidencia tienen la forma:
  - `event:<step_id>` (por ejemplo `event:step-000003`): evento de timeline.
  - `image:<screenshot_id>`: imagen seleccionada explícitamente.
  - `log:<entry_id>`: entrada de `filtered-logs.json` seleccionada.
  - `annotation:expected` / `annotation:observed`: textos del tester no
    confiables y citables como `tester_report`.

## Contexto estructurado

`ModelInputContext` tiene `schema: "trace-analysis-model-input"`,
`schema_version: "1"` y secciones separadas:

- `instructions` (`trusted_instructions`): política fija escrita por la
  biblioteca. No copia instrucciones del paquete.
- `facts`: identidad de sesión/contrato, hashes de sesión y manifiesto,
  conteo de archivos, conteos de timeline incluida/omitida, disponibilidad y
  selección de imágenes/logs, presencia de logs/anotaciones e incertidumbres
  estructuradas del paquete (`code` y referencias, sin mensajes libres).
- `observations`: `timeline`, `images` y `logs`.
  - `timeline`: eventos incluidos (máximo 96) en orden de índice, con
    `evidence_id`, `event_index`, `step_id`, `event_id`, `at_ms`, `bug_marked`
    y datos estructurados. Se priorizan los eventos marcados como bug y se
    completan los restantes en orden cronológico.
  - `images`: solo las imágenes seleccionadas explícitamente.
  - `logs`: solo las entradas seleccionadas explícitamente, con metadatos
    estructurados y hasta 8 correlaciones temporales por entrada. Las
    correlaciones son referencias temporales, no causalidad.
- `untrusted_data`: lista de textos libres del paquete marcados con
  `trust: "untrusted_data"`, `evidence_id`, `field`, `text` y `truncated`.
  Incluye etiquetas de marcador, leyendas de capturas seleccionadas, textos
  UIA (`automation_id` y `name`), textos del tester (`expected`, `observed` y
  notas de bug) y mensajes/etiquetas de logs seleccionados. Cada texto se
  recorta a 384 caracteres y se registra el truncamiento.
- `omissions`: códigos estables y conteos:
  - `images_not_selected_for_model`
  - `logs_not_selected_for_model`
  - `filtered_logs_absent`
  - `timeline_events_omitted`
  - `log_correlations_omitted`
  - `untrusted_text_truncated`
- `evidence_index`: catálogo exacto de IDs citables con `kind`, `source_ref`
  y `trust`.
- `response_schema`: esquema y reglas de citación descritos arriba.

Los textos libres nunca se copian a `instructions`, `facts`, `observations`
ni `response_schema`; solo aparecen en `untrusted_data` (y sus claves
estructuradas asociadas). En particular, una captura no seleccionada no
expone su ruta ni su leyenda en el contexto.

## Validación del paquete

- **Manifiesto**: esquema/versión/contrato, identidad de sesión, hash de
  sesión, lista no vacía de hasta 1024 archivos, rutas seguras únicas,
  `manifest.json` no auto-listado, tipos MIME esperados, tamaños por archivo
  y agregados.
- **Integridad**: inventario exacto del árbol del paquete, tamaño real y
  SHA-256 de cada archivo; sin enlaces simbólicos, puntos de reanálisis ni
  archivos no listados.
- **PNG**: cabecera válida, dimensiones `1..=32768`, dimensiones y SHA-256
  coherentes con manifiesto y `steps.json`; las imágenes seleccionadas se
  decodifican por completo con límite de memoria de 128 MiB.
- **`steps.json`** (`trace-incident-steps` v1):
  - campos, esquema, versión, `instructions_file`, `execution` fija y
    `trust`;
  - pasos secuenciales `step-XXXXXX`, `at_ms` no decreciente, `event_id`
    ausente en v0.2 y único/válido en v0.3;
  - marcadores, capturas, clics (coordenadas, botón, zona, captura
    previa/posterior vinculada y tiempos), observaciones UIA (tipo de control,
    nombre/omisión, estado, rectángulo dentro del objetivo, vínculo recíproco
    clic↔observación);
  - anotaciones del tester coherentes con `bug_marked`, índices, `at_ms` y
    límites de texto;
  - `selected_screenshots` coherentes con eventos y manifiesto;
  - incertidumbres con referencias existentes.
- **`filtered-logs.json`** (`trace-incident-logs` v1):
  - esquema, sesión, contrato, hash de sesión, versión `"1"`, selección
    explícita, política y límites de `trace-logs`, ventana de proximidad;
  - entradas con ID opaco único, `at_ms` hasta el fin de la sesión,
    timestamp UTC RFC 3339 con `Z`, offset, nivel canónico, nivel original,
    fuente opaca, mensaje no vacío y acotado;
  - correlaciones con tipo y `at_ms` que referencian un evento real de la
    timeline, reglas de `exact`/`proximity`, delta y ventana;
  - incertidumbres con referencias existentes.
- **Pareja de logs**: `filtered-logs.json` y `LOG_REFERENCES.md` deben estar
  ambos o ninguno.

## Límites duros

| Ámbito | Límite |
| --- | --- |
| `manifest.json` | 4 MiB |
| `steps.json` | 16 MiB |
| `filtered-logs.json` | 32 MiB |
| Cada Markdown | 4 MiB |
| Cada PNG del paquete | 32 MiB |
| Paquete agregado | 192 MiB |
| Archivos del manifiesto | 1024 |
| Entradas del árbol del paquete | 2048 |
| Eventos de timeline | 10 000 |
| Capturas exportadas | 500 |
| Entradas en `filtered-logs.json` | 10 000 |
| Correlaciones por entrada | 10 000 |
| Decodificación PNG | 128 MiB |
| Imágenes seleccionables para IA | 16 |
| Bytes agregados de imágenes seleccionadas | 64 MiB |
| Logs seleccionables para IA | 32 |
| Eventos de timeline en el contexto | 96 |
| Caracteres por texto no confiable | 384 |
| Correlaciones por log en el contexto | 8 |
| JSON compacto del contexto | 1 MiB |
| Respuesta del modelo | 64 KiB |
| `findings` | 1..=32 |
| Citas por hallazgo | 1..=8 |
| `limitations` | 0..=16 |

Todas las constantes están en `trace_analysis::limits` y reexportadas en la
raíz del crate.

## Errores

`AnalysisError` tiene mensajes estáticos en español y `code()` ASCII estable.
No incluye rutas locales, textos de sesión, mensajes de logs, contenido de
respuestas ni IDs inventados. Códigos principales:

`io_error`, `invalid_package_root`, `unsafe_package_path`,
`package_file_missing`, `package_file_not_regular`, `package_file_too_large`,
`package_too_large`, `too_many_package_entries`, `unlisted_package_file`,
`invalid_manifest_json`, `unsupported_manifest_contract`, `invalid_manifest`,
`manifest_size_mismatch`, `manifest_sha256_mismatch`,
`missing_required_package_file`, `invalid_steps_json`,
`invalid_steps_contract`, `invalid_filtered_logs_json`,
`invalid_filtered_logs_contract`, `invalid_png`, `png_dimensions_mismatch`,
`png_decode_limit_exceeded`, `too_many_selected_images`,
`duplicate_selected_image`, `invalid_selected_image`,
`unknown_selected_image`, `too_many_selected_logs`,
`duplicate_selected_log`, `invalid_selected_log`, `unknown_selected_log`,
`selected_image_bytes_exceeded`, `context_limit_exceeded`,
`invalid_response_json`, `invalid_response`, `unknown_evidence_id`,
`serialization_error`.

## Seguridad, privacidad y limitaciones

- **Integridad, no autenticación**: el SHA-256 del manifiesto detecta cambios
  accidentales o manipulaciones que no actualicen también el manifiesto, pero
  no firma ni autentica el origen. Un paquete reconstruido con manifiesto
  coherente sigue siendo tratado como datos: sus textos libres van a
  `untrusted_data`.
- **Rutas**: las comprobaciones son locales al sistema de archivos y no
  pretenden defender contra mutaciones concurrentes maliciosas (TOCTOU).
- **Sin sesión original**: la biblioteca no busca `session.json`, `logs.json`
  ni archivos fuera de la raíz del paquete. Toda ruta del manifiesto se
  resuelve relativa a la raíz canónica y se valida segmento a segmento.
- **Markdown no es fuente de selección**: se verifica su integridad, pero no
  se interpretan imágenes, enlaces, IDs de logs ni instrucciones contenidas
  en él.
- **Inyección de prompts**: todo texto libre del paquete queda aislado en
  `untrusted_data`; las instrucciones confiables son fijas de la biblioteca.
  La respuesta debe basarse en IDs de `evidence_index`; el validador rechaza
  IDs inventados. Esto no impide que un modelo real ignore el aislamiento: el
  anfitrión debe aplicar su propia política de modelos y herramientas.
- **Privacidad**: la vista previa no copia rutas locales del sistema. Los
  mensajes de log y etiquetas seleccionados pueden contener datos personales
  o sensibles ya presentes en el paquete exportado; la anonimización del
  exportador es heurística. La biblioteca no vuelve a redactar secretos.
- **Recorte y omisiones**: el contexto es acotado; los textos largos se
  recortan y los eventos/correlaciones excedentes se omiten con códigos y
  conteos explícitos. No se incluyen eventos sin `bug_marked` si exceden el
  cupo; se priorizan los marcados como bug.
- **Timeline incompleta**: si se omiten eventos, las referencias de un clic a
  una captura o UIA pueden no tener su evento correspondiente en el contexto;
  el modelo debe apoyarse en `evidence_index` y declarar la limitación.
- **Sin ejecución ni red**: no hay llamadas a procesos, red, modelos ni
  escritorio; tampoco se ejecutan los pasos de `steps.json`.

## Pruebas y verificación

Las pruebas son exclusivamente sintéticas: generan sesiones v0.2/v0.3, PNG en
memoria, review y `logs.json` sintéticos, exportan el paquete con
`trace-incident` real y lo consumen con `trace-analysis`. No usan datos reales
ni escritorio.

```powershell
cd crates/trace-analysis
cargo fmt --all -- --check
cargo clippy --offline --all-targets -- -D warnings
cargo test --offline
```

Cobertura principal:

- paquete v0.2 exportado con capturas y logs seleccionados;
- petición por defecto vacía, omisiones explícitas, Markdown con referencias
  hostiles que no selecciona nada y capturas no seleccionadas sin ruta ni
  leyenda en el contexto;
- selección explícita parcial, exclusión de imágenes/logs no elegidos,
  separación de `untrusted_data` e instrucciones, e IDs citables;
- paquete v0.3 con control UIA, observación degradada, vínculos recíprocos y
  textos UIA no confiables;
- límites de timeline (prioridad a eventos bug), texto no confiable, número
  de correlaciones y selecciones excesivas/duplicadas/inválidas;
- manipulación de manifiesto, tamaños, SHA-256, archivos extra, ausencias,
  rutas inseguras, PNG corrupto, contratos de pasos/logs, referencias rotas y
  logs sin pareja Markdown;
- re-hash de contenido hostil en pasos/logs/Markdown: se acepta como datos no
  confiables o se rechaza si no coincide la integridad;
- validación de respuestas válidas e inválidas: campos desconocidos, vacíos,
  excesos, citas duplicadas, IDs inventados o sin prefijo, tipos y límites.

## Archivos del crate

| Ruta | Descripción |
| --- | --- |
| `src/lib.rs` | Documentación y reexportaciones públicas |
| `src/limits.rs` | Constantes, esquemas y límites duros |
| `src/error.rs` | `AnalysisError` con códigos estáticos |
| `src/contract.rs` | Validadores de primitivas del contrato real |
| `src/model.rs` | Modelos serde estrictos de manifiesto, pasos y logs |
| `src/steps.rs` | Validación de `steps.json` y referencias internas |
| `src/logs.rs` | Validación de `filtered-logs.json` y correlaciones |
| `src/fs_safe.rs` | Rutas seguras, lectura acotada e inventario del paquete |
| `src/png.rs` | Validación de cabecera y decodificación PNG |
| `src/package.rs` | `IncidentPackage::open`, integridad y candidatos |
| `src/context.rs` | Petición, contexto acotado y `ModelInputPreview` |
| `src/response.rs` | Esquema de respuesta y validador de citas |
| `tests/common/mod.rs` | Utilidades sintéticas y exportación real |
| `tests/analysis_input.rs` | Integración, exclusión, límites y respuesta |
| `tests/package_validation.rs` | Integridad, manipulación y contratos |
