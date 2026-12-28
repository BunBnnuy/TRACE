# trace-report — informe revisable a partir de una respuesta de análisis de IA

Crate Rust autónomo que convierte una respuesta JSON de un modelo de IA,
siempre revalidada contra una vista previa de `trace-analysis`, en dos
artefactos deterministas y revisables:

- `AI_ANALYSIS.md`: informe en español para revisión humana.
- `ai-analysis.json`: documento versionado con esquema `trace-ai-analysis` v1.

El crate no depende de Tauri, JUMP, escritorio, CLI, red ni APIs de modelos.
En tiempo de ejecución solo usa `trace-analysis`, `serde`, `serde_json` y
`sha2` (`=0.11.3`). Las dependencias de desarrollo `trace-incident`,
`trace-evidence` y `png` se usan únicamente para generar paquetes sintéticos
reales en las pruebas.

- Prohíbe `unsafe` (`#![forbid(unsafe_code)]`) y documenta su API pública.
- Mantiene su propio `Cargo.lock` y su propio `.gitignore`.
- No llama a modelos, no accede a la red y no usa el escritorio.
- No modifica el paquete original ni escribe nada salvo que el llamador pida
  explícitamente publicar el informe.

## Flujo de uso

```rust
use trace_analysis::{AnalysisRequest, IncidentPackage};
use trace_report::{
    build_report, ProviderMetadata, ReportError,
};

fn generar(
    package_dir: &std::path::Path,
    response_json: &str,
) -> Result<(), ReportError> {
    // 1. Vista previa acotada preparada por trace-analysis.
    let package = IncidentPackage::open(package_dir)
        .map_err(ReportError::Analysis)?;
    let request = AnalysisRequest::new()
        .with_screenshot("captura-01")
        .with_log_entry("entry-10-aaaaaaaaaaaaaaaa");
    let preview = package
        .prepare_model_input(&request)
        .map_err(ReportError::Analysis)?;

    // 2. Metadatos acotados del proveedor.
    let provider = ProviderMetadata::new("openai").with_model("modelo-ejemplo");

    // 3. Revalidación obligatoria + generación determinista en memoria.
    let report = build_report(&preview, response_json, &provider)?;
    let _markdown = report.markdown(); // AI_ANALYSIS.md
    let _json = report.json();         // ai-analysis.json
    let _document = report.analysis();

    // 4. Publicación opcional en un directorio nuevo junto al paquete.
    //    Falla si el destino ya existe y rechaza enlaces/reparse points.
    // let published = report.write_beside_package(package_dir)?;
    // let _ = (published.directory, published.markdown_path, published.json_path);
    Ok(())
}
```

La función libre `write_report_beside_package(package_dir, &report)` equivale
a `report.write_beside_package(package_dir)`.

## API pública

### Entrada y generación

- `ProviderMetadata { provider_id, model }`
  - `ProviderMetadata::new(provider_id)` crea metadatos sin modelo.
  - `.with_model(model)` añade el modelo opcional.
  - `provider_id`: obligatorio, ASCII visible no vacío, máximo
    `MAX_PROVIDER_ID_CHARS` (64) caracteres; no admite espacios ni controles.
  - `model`: opcional; se recortan espacios exteriores, máximo
    `MAX_MODEL_ID_CHARS` (128) caracteres; rechaza cadenas vacías, controles y
    formatos invisibles (incluidos bidireccionales).
  - La validación definitiva ocurre siempre dentro de `build_report`.
- `build_report(&ModelInputPreview, response_json: &str, &ProviderMetadata)
  -> Result<AiReport, ReportError>`
  1. Llama primero a `preview.validate_response_json(response_json)`. Si la
     respuesta no es JSON estricto, incumple el esquema, excede límites o cita
     un ID inventado, devuelve `ReportError::Analysis(AnalysisError)` sin
     serializar el contexto ni generar artefactos.
  2. Valida los metadatos del proveedor.
  3. Serializa el contexto con `preview.context_json()` y calcula su SHA-256
     sobre los bytes exactos.
  4. Construye el documento `trace-ai-analysis` v1, lo serializa como JSON
     legible y renderiza el Markdown.
  5. Comprueba los límites duros de ambos artefactos.
- `AiReport` solo puede construirse mediante `build_report`. Expone:
  `analysis()`, `markdown()`, `json()`, `session_id()`, `context_sha256()`,
  `manifest_sha256()` y `write_beside_package(&Path)`.

### Errores

`ReportError` es estático y seguro: nunca incluye rutas locales, texto del
modelo, contenido no confiable, IDs inventados ni bytes de imágenes.

| Variante | `code()` | Motivo |
| --- | --- | --- |
| `Analysis(AnalysisError)` | código de `trace-analysis` (`unknown_evidence_id`, `invalid_response`, `invalid_response_json`, …) | La respuesta no superó la revalidación. |
| `InvalidProviderMetadata { field, reason }` | `invalid_provider_metadata` | `provider_id` o `model` vacío, demasiado largo o con caracteres inválidos. |
| `InvalidPreview { reason }` | `invalid_preview` | La vista previa no es coherente con una cita válida (por ejemplo, falta el contexto de una evidencia o la ruta de imagen no es relativa segura). |
| `ReportTooLarge { artifact, max }` | `report_too_large` | `context_json`, `markdown` o `json` supera su límite duro. |
| `Serialization` | `serialization_error` | Falló la serialización del documento. |
| `InvalidPackageDirectory` | `invalid_package_directory` | El paquete no es un directorio real con `manifest.json` regular. |
| `UnsafeDestination` | `unsafe_destination` | El destino es un enlace simbólico o punto de reanálisis. |
| `DestinationAlreadyExists` | `destination_already_exists` | Ya existe una entrada en el destino. |
| `Io { operation }` | `io_error` | Error de E/S en una etapa estática. |

## Artefactos

### `AI_ANALYSIS.md`

Informe Markdown en español con esta estructura fija:

1. Aviso inicial de contenido generado por IA y revisión humana obligatoria.
2. **Procedencia y alcance**: proveedor, modelo, sesión, contrato de evidencia,
   esquema de entrada, SHA-256 del manifiesto, número de archivos, SHA-256 del
   contexto exacto y su tamaño, conteos de timeline/imágenes/logs y presencia
   de logs/anotaciones.
3. **Resumen generado por IA**.
4. **Observaciones (generadas por IA)**.
5. **Relatos del tester (atribuidos por la IA)**: la IA atribuye estas
   afirmaciones al tester o a textos no confiables; no son hechos verificados.
6. **Hipótesis de la IA**.
7. **Limitaciones declaradas por la IA**.
8. **Limitaciones del informe**: cautelas fijas de la biblioteca (la
   validación de citas no verifica la veracidad, la correlación temporal no
   implica causalidad, el manifiesto no autentica el origen, etc.).
9. **Omisiones del contexto**: todos los códigos y conteos de
   `context.omissions`, con su detalle fijo.
10. **Incertidumbres del paquete**: incertidumbres estructuradas del contexto.

Cada hallazgo muestra su enunciado escapado y, a continuación, una lista de
evidencias citadas en el mismo orden que `evidence_ids`. Cada evidencia enlaza
el ID exacto con su entrada de índice y sus datos del contexto:

- **Evento** (`timeline_event`): paso (`step_id`), índice de evento, `event_id`
  si existe, tiempo (`HH:MM:SS.mmm` y `at_ms`), marca de bug, carga
  estructurada (marcador, captura, clic o control UIA) y textos no confiables
  asociados (etiquetas, leyendas, notas de bug, nombres UIA).
- **Imagen** (`image`): `screenshot_id`, ruta relativa segura en el paquete,
  MIME, dimensiones, SHA-256 del PNG y textos no confiables asociados (por
  ejemplo, la leyenda). Solo se incluyen metadatos: **nunca bytes de imagen**.
- **Log** (`log_entry`): identificador opaco, tiempo, timestamp UTC,
  desplazamiento horario, nivel canónico y original, fuente opaca, indicadores
  de anonimización/truncamiento, correlaciones temporales (explícitamente no
  causales) y textos no confiables asociados (mensaje y etiquetas de
  correlación).
- **Anotación** (`tester_annotation`): campo (`expected` u `observed`), texto
  neutralizado y marca de truncamiento; siempre se presenta como dato no
  confiable.

No se escriben rutas absolutas, rutas del sistema anfitrión, bytes PNG ni
contenido de imágenes en ninguno de los dos artefactos.

### `ai-analysis.json`

JSON legible con sangría de dos espacios, orden de campos fijo y salto de
línea final. Esquema `trace-ai-analysis` v1:

```json
{
  "schema": "trace-ai-analysis",
  "schema_version": "1",
  "review_notice": {
    "ai_generated": true,
    "requires_human_review": true,
    "message": "Contenido generado por IA. Requiere revisión humana; ..."
  },
  "provider": {
    "provider_id": "proveedor",
    "model": "modelo o null"
  },
  "context": {
    "input_schema": "trace-analysis-model-input",
    "input_schema_version": "1",
    "session_id": "TRACE-SINTETICA-02",
    "contract_version": "0.2",
    "source_session_sha256": "<64 hex>",
    "manifest_sha256": "<64 hex>",
    "manifest_file_count": 9,
    "context_sha256": "<64 hex>",
    "context_json_bytes": 1234,
    "timeline_event_count": 6,
    "timeline_events_included": 6,
    "bug_marked_events_total": 1,
    "available_screenshots": 2,
    "selected_images": 1,
    "available_log_entries": 2,
    "selected_log_entries": 1,
    "filtered_logs_present": true,
    "tester_annotations_present": true,
    "omissions": [
      { "code": "images_not_selected_for_model", "count": 1, "detail": "..." }
    ],
    "package_uncertainties": [
      {
        "code": "log_correlation_tie",
        "event_index": null,
        "screenshot_id": null,
        "entry_id": "entry-12-cccccccccccccccc",
        "status": null
      }
    ]
  },
  "summary": "Resumen neutralizado de la IA",
  "findings": {
    "observations": [
      {
        "statement": "Enunciado neutralizado de la IA",
        "evidence": [
          {
            "evidence_id": "event:step-000003",
            "kind": "timeline_event",
            "source_ref": "step-000003",
            "trust": "structured_observation",
            "context": {
              "type": "event",
              "step_id": "step-000003",
              "event_index": 2,
              "event_id": null,
              "at_ms": 1000,
              "bug_marked": true,
              "event": { "type": "click", "button": "left", "...": "..." },
              "untrusted_texts": [
                { "field": "tester.bug_marker.note", "text": "...", "truncated": false }
              ]
            }
          }
        ]
      }
    ],
    "tester_reports": [],
    "hypotheses": []
  },
  "limitations": ["Limitación declarada por la IA, neutralizada"],
  "scope_limitations": [
    "Este informe se basa exclusivamente en el contexto acotado ...",
    "..."
  ]
}
```

Los hallazgos se separan en `findings.observations`,
`findings.tester_reports` y `findings.hypotheses`, conservando el orden
relativo de la respuesta dentro de cada sección. Las variantes de
`context` son:

- `type: "event"`: `step_id`, `event_index`, `event_id`, `at_ms`,
  `bug_marked`, `event` (`marker`, `screenshot`, `click` o `uia_observation`
  con su estado/rectángulo UIA estructurado) y `untrusted_texts`.
- `type: "image"`: `screenshot_id`, `package_path`, `media_type`, `width`,
  `height`, `sha256` y `untrusted_texts`.
- `type: "log"`: `entry_id`, `at_ms`, `timestamp_utc`,
  `timestamp_offset_minutes`, `level`, `original_level`, `source_id`,
  `anonymized`, `message_truncated`, `correlated_evidence_truncated`,
  `correlated_evidence` y `untrusted_texts`.
- `type: "annotation"`: `field`, `text` y `truncated`.

Los campos opcionales se serializan como `null` para mantener estable el
esquema. `context.context_sha256` es el SHA-256 de los bytes UTF-8 exactos
devueltos por `ModelInputPreview::context_json()`; `context.manifest_sha256`
es el SHA-256 de los bytes exactos de `manifest.json` ya verificado por
`trace-analysis`.

## Tratamiento de texto no confiable

Todo texto del modelo (`summary`, `statement`, `limitations`), los metadatos
del proveedor y los textos no confiables del contexto (anotaciones, mensajes y
etiquetas de log, etiquetas de marcador, leyendas, notas de bug, nombres y
`automation_id` UIA) se tratan como datos:

- **Neutralización**: controles C0/C1, formatos invisibles y bidireccionales
  (`U+061C`, `U+200B..U+200F`, `U+202A..U+202E`, `U+2060..U+206F`, `U+FEFF`,
  `U+FFF9..U+FFFB`) y cualquier espacio Unicode se colapsan en un único
  espacio ASCII; cada texto queda en una sola línea y sin espacios exteriores.
  En JSON se guarda directamente esa forma neutralizada.
- **Markdown**: además, `<` y `>` se codifican como `&lt;` y `&gt;`, y toda la
  puntuación ASCII restante se escapa con `\`. Esto impide HTML crudo,
  entidades, imágenes, enlaces Markdown, URLs, autollenlaces GFM, bloques de
  código, encabezados, listas, tablas y énfasis inyectados. Un texto formado
  solo por controles se presenta con un marcador explícito de texto vacío.
- Los IDs, hashes, rutas relativas y códigos estructurados validados se
  muestran como código inline; si un valor contiene una comilla invertida se
  degrada a texto escapado.
- Los campos `trust` y las etiquetas de sección distinguen observaciones,
  relatos del tester e hipótesis; el aviso de IA y revisión humana aparece
  tanto en Markdown como en JSON.

## Publicación junto al paquete

`write_beside_package(package_dir, &report)` o
`report.write_beside_package(package_dir)`:

1. Resuelve `package_dir` como directorio real y exige `manifest.json` regular
   (sin enlaces simbólicos ni puntos de reanálisis).
2. Usa como padre el directorio canónico padre del paquete y comprueba que sea
   un directorio real.
3. Calcula el destino
   `<padre>/trace-report-<session_id>/` con `AI_ANALYSIS.md` y
   `ai-analysis.json`.
4. Si el destino ya existe:
   - enlace simbólico o punto de reanálisis (incluidas junctions de Windows):
     `ReportError::UnsafeDestination`;
   - cualquier otro archivo o directorio: `ReportError::DestinationAlreadyExists`.
5. Crea un directorio de staging oculto y único en el mismo padre, escribe
   ambos archivos con `create_new`, los sincroniza con `sync_all` y publica el
   directorio completo con un único `rename` atómico. Ante cualquier error
   elimina el staging: no deja informes parciales ni sobrescribe nada.
6. Devuelve `PublishedReport` con `directory_name`, `directory`,
   `markdown_path`, `json_path`, los SHA-256 y tamaños de ambos archivos. Estas
   rutas del anfitrión nunca se insertan en los artefactos.

El paquete original solo se inspecciona; no se modifica ni se recorre para
escribir dentro de él.

## Límites duros

| Constante | Valor | Aplica a |
| --- | --- | --- |
| `MAX_PROVIDER_ID_CHARS` | 64 | `provider_id` |
| `MAX_MODEL_ID_CHARS` | 128 | `model` |
| `MAX_REPORT_MARKDOWN_BYTES` | 2 MiB | `AI_ANALYSIS.md` |
| `MAX_REPORT_JSON_BYTES` | 2 MiB | `ai-analysis.json` |

Además se aplican los límites de `trace-analysis` al contexto
(`MAX_CONTEXT_JSON_BYTES` = 1 MiB) y a la respuesta
(`MAX_RESPONSE_BYTES` = 64 KiB, `MAX_RESPONSE_SUMMARY_CHARS` = 4000,
`MAX_RESPONSE_FINDINGS` = 32, `MAX_RESPONSE_STATEMENT_CHARS` = 1000,
`MAX_RESPONSE_CITATIONS` = 8, `MAX_RESPONSE_LIMITATIONS` = 16,
`MAX_RESPONSE_LIMITATION_CHARS` = 500).

## Determinismo

La salida depende únicamente de los bytes de la vista previa, la respuesta JSON
y los metadatos del proveedor. No se consultan reloj, entorno, red ni sistema
de archivos durante `build_report`. No hay timestamps de generación, valores
aleatorios ni orden de mapa inestable: las mismas entradas producen el mismo
`AI_ANALYSIS.md` y el mismo `ai-analysis.json` byte a byte, con independencia
de la ruta local donde se encuentre el paquete.

## Pruebas

Las pruebas de integración generan paquetes sintéticos reales con
`trace-incident` y cubren:

- informe válido con evidencias de evento, imagen, log y anotaciones, hashes,
  omisiones, publicación atómica y paquete original intacto;
- rechazo de citas inventadas y respuestas inválidas antes de generar nada;
- inyección de Markdown, HTML, enlaces, entidades y controles en textos del
  modelo y no confiables, incluido un paquete UIA v0.3;
- determinismo byte a byte entre builds y entre ubicaciones de paquete;
- límites de respuesta, proveedor, modelo y tamaño de artefactos;
- destino existente como directorio o archivo, ausencia de staging residual y
  rechazo de junctions de Windows o enlaces simbólicos Unix.

```text
cargo fmt --check
cargo clippy --locked --all-targets -- -D warnings
cargo test --locked
cargo doc --locked --no-deps
```

## Límites de diseño

- La revalidación de citas comprueba que el ID existe en el contexto y que el
  esquema se cumple; no convierte las afirmaciones de la IA en hechos ciertos.
- La integridad del manifiesto y del contexto no autentica el origen de la
  evidencia.
- Las comprobaciones de rutas, enlaces y reparse points son locales y no
  cubren mutaciones concurrentes maliciosas del sistema de archivos.
- La publicación atómica usa `rename` en el mismo directorio padre; no se
  garantiza durabilidad ante fallos de hardware más allá de `sync_all` de los
  archivos.
- El informe no ejecuta acciones, no llama a modelos, no usa la red y no toca
  el escritorio.
