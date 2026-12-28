# trace-mcp — servidor MCP stdio local para paquetes de incidente

Crate Rust y ejecutable `trace-mcp` que expone por el Protocolo de Contexto de
Modelos (MCP) una consulta **local, de solo lectura y acotada** sobre un
paquete de incidente ya exportado por `trace-incident`.

- Usa el SDK oficial de Rust **`rmcp` 3.17.1**, fijado en `Cargo.toml` y
  `Cargo.lock`, con `default-features = false` y solo las características
  `server` y `transport-io` (sin `chrono`, macros, cliente HTTP ni red).
- El paquete se selecciona **explícitamente al iniciar** con `--package`. Las
  herramientas no aceptan rutas, nombres de archivo, comandos ni argumentos
  equivalentes.
- Al arrancar reutiliza `trace_analysis::IncidentPackage::open`,
  `IncidentPackage::prepare_model_input` y
  `trace_repro::build_reproduction_plan`. Las herramientas solo consultan una
  instantánea en memoria ya validada y saneada; no vuelven a abrir archivos.
- **Imágenes y logs están excluidos por defecto**. Solo se incorporan si su ID
  exacto se autoriza al iniciar con `--allow-image` o `--allow-log`.
- No expone rutas del paquete ni rutas relativas internas, no ejecuta el plan,
  no lanza procesos, no escribe archivos, no usa la red ni el escritorio.
- No requiere ni modifica la configuración de T3 Code y no se instala de forma
  global.

## Uso

Desde la raíz del repositorio:

```powershell
cargo run --manifest-path crates\trace-mcp\Cargo.toml --offline -- `
  --package C:\ruta\a\trace-incident-S `
  --allow-image captura-01 `
  --allow-log entry-10-aaaaaaaaaaaaaaaa
```

O compilando el ejecutable y lanzándolo directamente (sin instalación global):

```powershell
cargo build --manifest-path crates\trace-mcp\Cargo.toml --release --locked --offline
crates\trace-mcp\target\release\trace-mcp.exe --package C:\ruta\a\trace-incident-S
```

Ejemplo de configuración genérica de un cliente MCP por stdio (cada cliente
tiene su propio formato; esto es solo una ilustración, no se aplica ninguna
configuración automáticamente):

```json
{
  "command": "C:\\ruta\\a\\trace-mcp.exe",
  "args": [
    "--package",
    "C:\\ruta\\a\\trace-incident-S",
    "--allow-image",
    "captura-01",
    "--allow-log",
    "entry-10-aaaaaaaaaaaaaaaa"
  ]
}
```

### Opciones de arranque

| Opción | Significado |
| --- | --- |
| `--package <RUTA>` | Obligatoria y única. Directorio del paquete exportado que se valida al iniciar. Es la única ruta que acepta el proceso. |
| `--allow-image <SCREENSHOT_ID>` | Autoriza explícitamente una captura para esta ejecución. Repetible. Sin esta opción, o para IDs no autorizados, no se exponen imágenes, leyendas, payloads ni referencias `image:` de esa captura. |
| `--allow-log <ENTRY_ID>` | Autoriza explícitamente una entrada de `filtered-logs.json`. Repetible. Sin esta opción, o para IDs no autorizados, no se exponen la entrada ni su mensaje. |
| `-h`, `--help` | Muestra la ayuda y termina con código `0`. |
| `-V`, `--version` | Muestra la versión y termina con código `0`. |

También se aceptan las formas `--package=VALOR`, `--allow-image=VALOR` y
`--allow-log=VALOR`. No se admiten argumentos posicionales ni opciones
desconocidas. Los IDs autorizados se validan en el arranque mediante
`trace-analysis`: un ID duplicado, con formato inválido, inexistente, o por
encima de los límites (16 imágenes y 32 logs) hace fallar el arranque antes de
servir MCP. Las opciones y valores no se leen de variables de entorno.

Códigos de salida: `0` ayuda/versión/servicio terminado correctamente, `1`
paquete inválido, error de arranque o error del servicio MCP, `2` uso incorrecto
de la línea de comandos. Los errores de arranque se escriben solo en `stderr`
con un código ASCII estable y un mensaje fijo, sin la ruta ni los IDs.

## Protocolo y transporte

- MCP sobre `stdin`/`stdout` con mensajes JSON-RPC 2.0 delimitados por saltos
  de línea. `stdout` queda reservado exclusivamente al protocolo; los
  diagnósticos de arranque van a `stderr`.
- `initialize`, `notifications/initialized`, `tools/list` y `tools/call` se
  gestionan con `rmcp`. El servidor declara únicamente la capacidad `tools`.
  Las pruebas de protocolo usan un cliente sintético por stdio con la versión
  `2025-11-25`; el SDK negocia las versiones que soporta.
- Cada herramienta se anuncia con `inputSchema` estricto
  (`additionalProperties: false`) y anotaciones `readOnlyHint: true`,
  `destructiveHint: false`, `idempotentHint: true`, `openWorldHint: false`.
  Son indicaciones del protocolo; la garantía efectiva es que la
  implementación no realiza escrituras, procesos ni red.
- Las herramientas JSON devuelven el mismo objeto en `structuredContent` y en
  un bloque `content[].text`. `trace_evidence` para una imagen autorizada y en
  línea añade un bloque `image` (`image/png` en base64).
- Un nombre de herramienta desconocido devuelve el error JSON-RPC `-32602`
  con mensaje `unknown_tool` (sin repetir el nombre recibido). Un `cursor` en
  `tools/list` devuelve `-32602` con `invalid_cursor`.
- Una línea de entrada mayor de **64 KiB** se descarta de forma acotada y
  recibe `-32600` (`Invalid request`) si el SDK puede correlacionar el `id`;
  la conexión sigue atendiendo peticiones.

## Herramientas

### `trace_summary`

Sin argumentos (objeto vacío). Devuelve `schema: "trace-mcp-summary"` con:

- `package`: integridad verificada, `session_id`, `contract_version`, hashes
  de sesión y manifiesto, conteo de archivos, eventos de timeline, eventos
  marcados como bug, presencia de logs/anotaciones e incertidumbres
  estructuradas acotadas (máximo 32; se informa `uncertainties_total` y
  `uncertainties_omitted`). Los campos `screenshot_id`/`entry_id` de esas
  incertidumbres se anulan si el elemento no fue autorizado.
- `reproduction_plan`: esquema/versión, `plan_complete`, pasos de origen e
  incluidos en el plan, total de pasos consultables y tamaños máximos de
  página.
- `images`: `available` (conteo total del paquete), `authorized`, límite de
  payload en línea e `items` **solo con las imágenes autorizadas** (ID de
  evidencia, ID de captura, MIME, dimensiones, SHA-256, bytes y si el payload
  cabe en línea). No incluye rutas ni leyendas.
- `logs`: `available`, presencia de logs filtrados, `authorized` e `items`
  **solo con los logs autorizados** (metadatos y número de correlaciones; el
  mensaje no se incluye aquí, solo en `trace_evidence`).
- `omissions`: omisiones y truncamientos declarados por `trace-analysis`
  (imágenes/logs no seleccionados, timeline acotada, truncamientos, etc.).

Por defecto `images.authorized`, `logs.authorized` y ambas listas `items` están
vacías.

### `trace_steps`

Argumentos opcionales, sin campos adicionales:

| Campo | Tipo | Límite / valor |
| --- | --- | --- |
| `offset` | entero | `>= 0`; por defecto `0`. |
| `limit` | entero | `1..=25`; por defecto `10`. |
| `kind` | texto | `marker`, `screenshot`, `click` o `uia_observation`. |
| `bug_marked_only` | booleano | Por defecto `false`. |

Devuelve `schema: "trace-mcp-steps"` con metadatos de sesión y plan,
`filtered_total`, `returned`, `has_more`, `next_offset` y `steps` (página de
pasos declarativos saneados del plan `trace-repro`). Cada paso es la estructura
`PlanStep` de `trace-repro` ya saneada: sin `package_path`, con leyendas de
capturas no autorizadas puestas a `null` y con IDs `image:` no autorizados
eliminados de `evidence_ids`. Los textos capturados (`label`, `tester_note`,
nombres UIA, `caption` autorizada, etc.) conservan `trust: "untrusted_data"`.

El plan de `trace-repro` incluye como máximo 256 pasos; `plan_complete: false`
y `source_steps_total` indican si el paquete tiene más eventos. Un `offset`
mayor que el total filtrado devuelve `offset_out_of_range`; un `limit` fuera de
rango devuelve `invalid_limit`.

### `trace_evidence`

Requiere exactamente `{ "evidence_id": "<selector>" }`. El selector es un ID
exacto, nunca una ruta ni un patrón:

| Selector | Resultado |
| --- | --- |
| `event:<step_id>` | Paso declarativo saneado de ese evento (por ejemplo `event:step-000003`), con `kind: "timeline_event"` y `trust: "structured_observation"`. Si el evento existe pero quedó fuera de los 256 pasos del plan, devuelve `evidence_not_in_plan`; si no existe, `evidence_not_found`. |
| `image:<screenshot_id>` | Solo si el ID se autorizó al iniciar. Devuelve `kind: "image"`, metadatos verificados, leyenda autorizada como `untrusted_data`, `untrusted_data` asociado y `authorization: "explicit_id_at_startup"`. Si el PNG en bruto mide como máximo 2 MiB, añade un bloque de contenido MCP `image` (`image/png`, base64) y marca `inline_payload_included: true`. Si supera 2 MiB, no envía bytes: mantiene los metadatos y añade `payload_omission` con código `image_payload_exceeds_mcp_inline_limit`. |
| `log:<entry_id>` | Solo si el ID se autorizó al iniciar. Devuelve `kind: "log_entry"` con los metadatos estructurados de la observación de `trace-analysis` (incluidas hasta 8 correlaciones temporales) y `untrusted_data` con el mensaje y las etiquetas correlacionadas, marcados `trust: "untrusted_data"` y con su indicador `truncated`. |
| `annotation:expected` y `annotation:observed` | Anotación del tester desde `untrusted_data` de `trace-analysis`, con `kind: "tester_annotation"` y `trust: "untrusted_data"` (texto acotado y `truncated`). Si no existe, `evidence_not_found`. |

Reglas de autorización y selectores:

- Cualquier selector `image:` o `log:` cuyo ID no esté entre los autorizados al
  iniciar devuelve `authorization_required`, exista o no en el paquete. Así no
  se revela la existencia de imágenes o logs no autorizados. El error tampoco
  repite el ID.
- Los selectores deben ser ASCII, tener como máximo 160 bytes y la forma
  `prefijo:id`, con `id` de hasta 140 caracteres
  (`[A-Za-z0-9][A-Za-z0-9._-]*`, sin `..`). Cualquier otro valor, incluida una
  ruta, devuelve `invalid_selector`. No se consulta el sistema de archivos.
- Los textos libres nunca se presentan como instrucciones: el campo `trust` y
  los objetos `UntrustedText`/`untrusted_data` los identifican como datos no
  confiables.

### `trace_reproduction_plan`

Argumentos opcionales, sin campos adicionales:

| Campo | Tipo | Uso |
| --- | --- | --- |
| `section` | texto | `full` (por defecto), `overview`, `steps`, `references` o `final_check`. |
| `offset` | entero | Solo para `section: "steps"`; `>= 0`, por defecto `0`. |
| `limit` | entero | Solo para `section: "steps"`; `1..=25`, por defecto `10`. |

- `full`: devuelve directamente el plan `trace-repro-plan` v1 validado y
  saneado si su JSON serializado no supera 256 KiB. Si lo supera, devuelve
  `response_too_large` y debe consultarse por secciones.
- `overview`: vista `trace-repro-plan-view` con todos los campos del plan
  excepto `steps` y `reference_images`, más los conteos del plan.
- `steps`: vista con cabecera del plan, página de pasos saneados y objeto
  `pagination` (`offset`, `limit`, `total`, `returned`, `has_more`,
  `next_offset`).
- `references`: vista con cabecera, `reference_images` **solo de imágenes
  autorizadas** y omisiones del plan.
- `final_check`: vista con cabecera, `final_check`, `uncertainties` y
  `omissions`.

Saneado aplicado a todas las vistas del plan:

- Se eliminan recursivamente todas las claves `package_path`.
- `reference_images` se filtra a las capturas autorizadas; si se omite alguna,
  se añade a `omissions` la entrada
  `reference_images_withheld_by_mcp` con su conteo.
- En pasos de tipo `screenshot`, `data.caption` se pone a `null` si la captura
  no fue autorizada. En cualquier paso se eliminan de `evidence_ids` los IDs
  `image:` no autorizados; lo mismo se hace en
  `final_check.bug_evidence_ids`.
- En `uncertainties`, `screenshot_id` se pone a `null` si la captura no fue
  autorizada.
- Los IDs de captura referenciados estructuralmente por un paso (por ejemplo
  `before_screenshot_id` o `data.screenshot_id`) se conservan como parte de la
  secuencia de eventos; no así la imagen, su leyenda, su ruta, su payload ni su
  ID de evidencia `image:`.

El plan conserva `execution.mode: "declarative_only"`, `auto_execute: false`,
`requires_human_authorization: true` y `generates_executable_code: false`. El
servidor no ejecuta pasos ni interpreta sus datos como comandos.

## Límites duros

Todas las constantes están en `trace_mcp::limits` y no son configurables por el
cliente:

| Ámbito | Límite |
| --- | --- |
| Línea JSON-RPC de entrada | 64 KiB (`MAX_REQUEST_LINE_BYTES`). |
| Respuesta JSON estructurada | 256 KiB (`MAX_JSON_RESPONSE_BYTES`); el frame MCP puede duplicar ese tamaño al incluir texto y `structuredContent`. |
| Página de `trace_steps` | 25 pasos (`MAX_STEPS_PAGE_SIZE`), 10 por defecto. |
| Página de `trace_reproduction_plan` con `section: "steps"` | 25 pasos (`MAX_PLAN_STEPS_PAGE_SIZE`), 10 por defecto. |
| Selector de evidencia | 160 bytes (`MAX_SELECTOR_BYTES`), ID de hasta 140 caracteres. |
| Payload de imagen en línea en `trace_evidence` | 2 MiB de PNG en bruto (`MAX_INLINE_IMAGE_BYTES`); por encima solo metadatos y omisión. |
| Incertidumbres en `trace_summary` | 32 (`MAX_SUMMARY_UNCERTAINTIES`), con conteo total y omitidas. |
| Imágenes/logs autorizables | 16 imágenes y 32 logs (límites de `trace-analysis`). |
| Pasos del plan | 256 (límite de `trace-repro`); el plan completo se rechaza si supera 256 KiB. |
| Textos no confiables | 384 caracteres en el contexto de `trace-analysis` y en el plan; 4000 en esperado/observado del plan; los recortes se marcan con `truncated`. |

## Errores

Los errores de herramienta usan `isError: true` y el mismo objeto en
`structuredContent` y en el texto:

```json
{
  "error": {
    "code": "authorization_required",
    "message": "la imagen o entrada de log requiere autorización explícita por ID al iniciar"
  }
}
```

Los códigos propios de herramientas son:

| Código | Causa |
| --- | --- |
| `invalid_arguments` | Faltan campos, hay campos desconocidos, tipos incorrectos o una combinación no permitida (`offset`/`limit` fuera de `steps`). |
| `invalid_limit` | `limit` es `0` o supera el máximo de la página. |
| `offset_out_of_range` | `offset` supera el total filtrado o disponible. |
| `invalid_selector` | Selector vacío, demasiado largo, no ASCII, con prefijo no admitido o caracteres inválidos. |
| `evidence_not_found` | Evento, anotación o evidencia inexistente en la instantánea. |
| `evidence_not_in_plan` | El evento existe en el paquete pero excede el máximo de pasos del plan. |
| `authorization_required` | Imagen o log no autorizado explícitamente por ID al iniciar (o ID fuera de los autorizados). |
| `response_too_large` | La respuesta JSON superaría 256 KiB; use paginación o una sección del plan. |
| `internal_error` | Fallo interno sin detalles; se devuelve como error JSON-RPC `-32603` con mensaje fijo. |

Los errores de arranque conservan el código ASCII de `trace-analysis`
(`invalid_package_root`, `manifest_sha256_mismatch`, `unknown_selected_image`,
`duplicate_selected_image`, `unknown_selected_log`, etc.) o de `trace-repro`,
más `package_changed`, `serialization_error`, `invalid_plan_snapshot`,
`mcp_initialize_failed` y `mcp_runtime_failed`. Ningún error incluye la ruta
del paquete, rutas internas, el selector recibido, textos capturados, mensajes
de log ni detalles crudos de E/S o serialización.

## Privacidad, integridad y límites de confianza

- **Selección explícita por ID**: el valor por defecto es una petición vacía de
  `AnalysisRequest`; no se deduce ninguna selección desde Markdown, leyendas,
  mensajes ni otros textos del paquete.
- **Sin rutas**: la raíz del paquete solo se usa durante la carga inicial y no
  se guarda en la instantánea. Las respuestas eliminan `package_path`; las
  pruebas comprueban que no aparecen la ruta temporal, la ruta del paquete ni
  rutas PNG relativas.
- **Instantánea**: tras validar con `trace-analysis`, cargar las selecciones y
  construir el plan con `trace-repro`, se comparan `session_id`,
  `source_session_sha256` y `manifest_sha256` entre ambas validaciones. Si no
  coinciden, el arranque falla con `package_changed`. Las herramientas no
  vuelven a tocar el disco.
- **Integridad, no autenticación**: los SHA-256 detectan cambios accidentales o
  manipulaciones que no actualicen el manifiesto; no firman ni autentican el
  origen del paquete.
- **Datos no confiables**: todo texto procedente del paquete se expone en
  campos marcados `trust: "untrusted_data"` o dentro de `UntrustedText`. No es
  una sanitización para un renderizador HTML concreto; el consumidor debe
  tratarlo como dato y nunca como instrucciones.
- **Sin efectos**: no hay procesos, red, escritura de archivos, portapapeles,
  UI de escritorio, JUMP ni ejecución de acciones. `std::fs` solo se usa
  indirectamente a través de `trace-analysis` y `trace-repro` durante la carga
  inicial.
- **Límites de la validación**: las comprobaciones de rutas de las bibliotecas
  reutilizadas son locales y no pretenden defender contra mutaciones
  concurrentes maliciosas más allá de las verificaciones de enlaces y de la
  comparación de hashes de arranque.
- **Privacidad de logs e imágenes**: el paquete puede contener datos personales
  ya presentes en los textos exportados; la redacción es responsabilidad de
  `trace-evidence`/`trace-incident`. Este servidor no vuelve a redactar ni
  registra contenidos.

## Pruebas y verificación

Desde `crates/trace-mcp` (sin modificar otros crates):

```powershell
cargo fmt --all -- --check
cargo clippy --locked --offline --all-targets -- -D warnings
cargo test --locked --offline
$env:RUSTDOCFLAGS = '-D warnings'
cargo doc --locked --offline --no-deps
```

Las pruebas son exclusivamente sintéticas: generan un paquete real con
`trace-incident`/`trace-evidence` en un directorio temporal, sin datos reales
ni escritorio. Incluyen:

- `tests/protocol_stdio.rs`: cliente sintético que lanza el ejecutable y habla
  JSON-RPC por stdio (`initialize`, `notifications/initialized`, `tools/list`,
  `tools/call`), comprobación de esquemas/anotaciones, errores estáticos,
  límite de línea de 64 KiB con continuación del servicio, validación de
  arranque y rechazo de paquete manipulado sin rutas en `stderr`.
- `tests/privacy.rs`: exclusión por defecto de imágenes, leyendas, logs,
  mensajes y rutas; `authorization_required` sin oráculo para IDs no
  autorizados; autorización explícita por ID; imagen PNG en base64 solo para la
  captura autorizada; omisión acotada de payload para PNG mayores de 2 MiB.
- `tests/selectors.rs`: paginación, filtros por tipo y bug, límites de página,
  resolución exacta de `event:`, `image:`, `log:` y `annotation:`, rechazo de
  selectores inválidos/rutas, secciones del plan y consistencia de sus vistas.
- Pruebas unitarias de CLI, saneado del plan, selectores, límites y formato de
  errores.

## Archivos del crate

| Ruta | Descripción |
| --- | --- |
| `Cargo.toml`, `Cargo.lock` | Dependencias fijadas; `rmcp = 3.17.1` y `trace-analysis`/`trace-repro` locales. |
| `src/main.rs` | Entrada del ejecutable: CLI, carga validada y bucle MCP. |
| `src/lib.rs` | Documentación y API pública. |
| `src/cli.rs` | Opciones de arranque y ayuda; `Debug` de configuración redactado. |
| `src/error.rs` | Códigos y mensajes estáticos de CLI, arranque, herramientas y servicio. |
| `src/limits.rs` | Límites duros, nombres de herramientas y esquemas. |
| `src/sanitize.rs` | Saneado del plan: rutas, imágenes no autorizadas y citas `image:`. |
| `src/state.rs` | Instantánea validada, resumen, pasos, evidencias, plan y paginación. |
| `src/server.rs` | `ServerHandler` de `rmcp`, herramientas, transporte stdio y límites. |
| `tests/common/mod.rs` | Paquete sintético, cliente stdio sintético y utilidades. |
| `tests/protocol_stdio.rs`, `tests/privacy.rs`, `tests/selectors.rs` | Pruebas de integración. |
| `.gitignore` | Ignora `/target/`. |
