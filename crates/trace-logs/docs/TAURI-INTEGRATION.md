# Integración futura de `trace-logs` en Tauri

Documento de interfaz para TRACE-009. **Nada de esto está implementado en
`src-tauri/` todavía**: esta entrega solo crea la biblioteca independiente
`crates/trace-logs/`. La integración debe hacerse en una tarea posterior sin
convertir a `trace-logs` en dependencia de Tauri ni exponer rutas o líneas
crudas en respuestas, errores, logs o eventos.

## 1. Dependencia y estado propuestos

En `src-tauri/Cargo.toml`:

```toml
trace-logs = { path = "../crates/trace-logs" }
```

En `src-tauri/src/` se propone un módulo `logs_preview` con estado gestionado
por Tauri:

```rust
struct LogsPreviewState {
    // Rutas elegidas explícitamente por el usuario; nunca se devuelven al
    // frontend ni se escriben en logs.
    selected_sources: Mutex<Option<SelectedSources>>,
    // Vistas previas ya calculadas, indexadas por un identificador opaco.
    previews: Mutex<HashMap<String, CachedPreview>>,
}

struct SelectedSources {
    selection_id: String,
    paths: Vec<PathBuf>, // solo en memoria del backend
}

struct CachedPreview {
    session_id: String,
    selection_id: String,
    preview: trace_logs::LogPreview, // ya anonimizada y acotada
    created_at: std::time::Instant,
}
```

Recomendaciones:

- Mantener un máximo pequeño de selecciones y vistas previas en memoria;
  limpiarlas al cerrar o cambiar de sesión y al salir de la vista.
- No usar el plugin de sistema de archivos ni shell desde el frontend para leer
  logs: la lectura debe ocurrir en `trace-logs` dentro del backend.
- No registrar `LogPreviewRequest`, `EvidenceEvent.label`, `sources`, ni
  `LogPreview.entries[].message` en consola, telemetría o archivos de log.
- Las rutas solo viven en `SelectedSources`; el frontend recibe un
  `selection_id` opaco y el número de archivos.

## 2. Flujo recomendado

```text
Diálogo nativo (multiselección, filtros .log/.txt/.jsonl)
        │  rutas explícitas (solo backend)
        ▼
choose_log_sources  ──►  SelectedSources { selection_id, paths }  ──►  { selection_id, count }
        │
        │  usuario configura nivel mínimo, ventana de proximidad opcional y solicita vista previa
        ▼
preview_application_logs(selection_id, session_id, minimum_level, proximity_window_ms?, limits?)
        │  backend obtiene SessionWindow y eventos desde la sesión TRACE activa
        │  trace_logs::preview_logs(&request)
        ▼
LogPreview (sin rutas ni líneas crudas) ──► UI de revisión
        │
        │  usuario revisa entradas, omisiones, incertidumbres y decide exportar
        ▼
export_application_logs(preview_id)  [trabajo futuro]
        │  toma la vista previa ya calculada en el backend (no relee archivos)
        ▼
eventos Log para trace-evidence + validación/exportación existente
```

La exportación debe consumir la **instantánea ya revisada** almacenada en
`CachedPreview` y no volver a leer las rutas: así se evita que un archivo cambie
entre la previsualización y la exportación. Si se necesita una vista previa
nueva, se recalcula y se vuelve a revisar.

## 3. Comandos Tauri propuestos

Nombres orientativos; la tarea de integración puede ajustarlos a la convención
de `src-tauri/src/lib.rs`, pero debe conservar las propiedades de privacidad.

### 3.1 `choose_log_sources`

- Abre un diálogo nativo de archivos con selección múltiple y filtros
  `*.log`, `*.txt`, `*.jsonl`.
- Guarda las rutas devueltas por el diálogo en `selected_sources`.
- Devuelve únicamente:

```ts
interface LogSourceSelection {
  selection_id: string;
  count: number;
}
```

No devuelve rutas ni nombres de archivo. Cancelar devuelve `null` o un error de
cancelación según la convención existente.

### 3.2 `preview_application_logs`

Entrada desde el frontend:

```ts
interface PreviewApplicationLogsInput {
  selection_id: string;
  session_id: string;        // identificador ya validado de la sesión TRACE
  minimum_level?: LogLevel;  // por defecto "info"
  proximity_window_ms?: number; // opcional, 1..=2000; ausente = solo coincidencia exacta
  limits?: Partial<LogLimits>;
}
```

El backend:

1. Recupera las rutas de `selected_sources` usando `selection_id`. Si no
   existe, devuelve un error estático (`selection_not_found`).
2. Obtiene de la sesión activa `captured_at` y `duration_ms` (el gestor de
   interacción ya dispone de la duración monotónica; `trace-evidence` no la
   guarda en `InteractionSession`). Construye:

   ```rust
   let window = trace_logs::SessionWindow::from_start_and_duration(
       captured_at.as_str(),
       duration_ms,
   )
   .map_err(|_| "invalid_session_window")?;
   ```

3. Construye `Vec<trace_logs::EvidenceEvent>` con los eventos de la sesión
   activa. Para `InteractionSession` v0.2:

   ```rust
   use trace_evidence::interaction::{InteractionEventKind, InteractionTimelineEvent};
   use trace_logs::{EvidenceEvent, EvidenceEventKind};

   fn evidencia_de_sesion(eventos: &[InteractionTimelineEvent]) -> Vec<EvidenceEvent> {
       eventos
           .iter()
           .map(|evento| EvidenceEvent {
               at_ms: evento.at_ms,
               kind: match &evento.event {
                   InteractionEventKind::Marker(_) => EvidenceEventKind::Marker,
                   InteractionEventKind::Click(_) => EvidenceEventKind::Action,
                   InteractionEventKind::Screenshot(_) => EvidenceEventKind::Screenshot,
               },
               // Un resumen seguro o None; trace-logs anonimiza y acota igualmente.
               label: None,
           })
           .collect()
   }
   ```

   Para `TraceSession` v0.1 se usa `TimelineEvent.at_ms` y se mapea
   `EventKind::{Marker, Action, Screenshot, Uia, Log}` a
   `EvidenceEventKind::{Marker, Action, Screenshot, Uia, Log}`.

4. Construye `LogPreviewRequest::new(session_id, window, paths)`, aplica
   `LogFilters { minimum_level }` y los `LogLimits` recibidos (los ausentes usan
   los valores por defecto). Si `proximity_window_ms` está presente, valida la
   ventana con `trace_logs::ProximityWindow::new(ms)` y aplica
   `.with_proximity_window(window)`; si no, omite la llamada para conservar la
   coincidencia exacta por defecto. Un error de `ProximityWindowError` se
   devuelve como código estático (`must_be_positive` o
   `exceeds_hard_maximum` con `hard_max_ms = 2000`), nunca con texto crudo.
   Después llama a `preview_logs(&request)`.
5. Ejecuta la lectura en un hilo de bloqueo (`tauri::async_runtime::spawn_blocking`
   o el patrón usado por otros comandos de captura) para no bloquear la UI.
6. Guarda el `LogPreview` en `previews` con un `preview_id` opaco y devuelve:

```ts
interface PreviewApplicationLogsResult {
  preview_id: string;
  preview: LogPreview; // mismo contenido serializable que devuelve trace-logs
}
```

La UI debe mostrar `preview` completo para revisión. No debe recibir las rutas.

### 3.3 `discard_log_preview` (opcional)

Elimina una entrada de `previews` y su `selection_id` si ya no se necesita.
También debe limpiarse al cambiar de sesión o al iniciar una nueva.

### 3.4 `export_application_logs` (trabajo futuro)

No forma parte de TRACE-009. Cuando se implemente:

- Recibe `preview_id` (nunca un `LogPreview` completo desde el frontend).
- Recupera `CachedPreview`, comprueba que la sesión sigue siendo la misma y que
  el usuario confirmó la revisión.
- Convierte las entradas en eventos `log` de `trace-evidence` y las combina con
  la línea temporal existente respetando `at_ms` y el límite `MAX_EVENTS`
  (10 000) de `trace-evidence`.
- Valida de nuevo con `TraceSession::validate` o `InteractionSession::validate`
  antes de escribir nada; los errores de validación no deben incluir contenido.
- Si la sesión ya tiene eventos, debe fijar `LogLimits.max_entries` al cupo
  restante (`10_000 - eventos_existentes`) para que la vista previa y la
  exportación no difieran; si se alcanza el cupo, `max_entries_reached` queda
  visible en la revisión.

## 4. Tipos TypeScript de la vista previa

Los tipos reflejan exactamente el JSON de `serde` (v0.1):

```ts
type LogLevel = "debug" | "info" | "warning" | "error";
type SourceFormat = "text" | "jsonl";
type EvidenceEventKind = "marker" | "action" | "screenshot" | "uia" | "log" | "other";
type EvidenceMatchKind = "exact" | "proximity";

type OmissionReason =
  | "invalid_path" | "non_local_path" | "unsupported_extension"
  | "duplicate_source" | "source_limit_reached" | "total_byte_budget_exhausted"
  | "not_regular_file" | "symbolic_link" | "unreadable"
  | "before_session" | "after_session" | "below_minimum_level"
  | "line_too_long" | "invalid_utf8" | "unrecognized_format" | "invalid_json"
  | "missing_timestamp" | "missing_timezone" | "invalid_timestamp"
  | "missing_level" | "unsupported_level" | "missing_message"
  | "invalid_message" | "empty_message" | "entry_limit_reached";

interface LogLimits {
  max_bytes_per_file: number;
  max_total_bytes: number;
  max_line_bytes: number;
  max_entries: number;
  max_sources: number;
  max_message_chars: number;
}

interface LogFilters {
  minimum_level: LogLevel;
}

interface CorrelatedEvidenceEvent {
  at_ms: number;
  kind: EvidenceEventKind;
  label?: string;
  label_truncated?: boolean; // presente solo si es true
  delta_ms?: number;         // at_ms_entrada - at_ms_evento; solo con proximidad activa
  match_kind?: EvidenceMatchKind; // solo con proximidad activa
  tie?: boolean;             // presente solo si es true (empate de distancia mínima)
}

interface LogPreviewEntry {
  entry_id: string;
  at_ms: number;
  timestamp_utc: string;
  timestamp_offset_minutes: number;
  level: LogLevel;
  original_level: string;
  source_id: string;
  message: string;
  anonymized: boolean;
  message_truncated: boolean;
  correlated_evidence: CorrelatedEvidenceEvent[];
  correlated_evidence_truncated?: boolean; // presente solo si es true
}

type SourceStatus =
  | { state: "processed"; truncated: boolean; unexamined_bytes?: number }
  | { state: "skipped"; reason: OmissionReason };

interface SourceSummary {
  source_id: string;
  format?: SourceFormat;
  status: SourceStatus;
  bytes_read: number;
  bytes_processed: number;
  entries_included: number;
  lines_omitted: number;
}

interface OmissionDetail {
  source_id: string;
  line?: number;
  reason: OmissionReason;
}

interface OmissionReport {
  total: number;
  by_reason: Array<{ reason: OmissionReason; count: number }>;
  details: OmissionDetail[];
  details_truncated: boolean;
}

type UncertaintyKind =
  | { kind: "source_truncated"; unexamined_bytes: number; partial_trailing_line_discarded: boolean }
  | { kind: "total_byte_budget_exhausted" }
  | { kind: "max_entries_reached"; max_entries: number }
  | { kind: "omission_details_truncated"; max_details: number }
  | { kind: "submillisecond_timestamp" }
  | { kind: "level_collapsed"; original_level: string; normalized_level: LogLevel }
  | { kind: "unusual_timezone_offset"; offset_minutes: number }
  | { kind: "message_truncated"; max_chars: number };

type Uncertainty = UncertaintyKind & {
  source_id?: string;
  line?: number;
  entry_id?: string;
};

interface PreviewSummary {
  selected_sources: number;
  processed_sources: number;
  skipped_sources: number;
  truncated_sources: number;
  bytes_read: number;
  entries_included: number;
  lines_omitted: number;
  source_omissions: number;
  omitted_total: number;
  anonymized_entries: number;
  correlated_entries: number;
  uncertainty_count: number;
}

interface LogPreview {
  contract_version: "0.1";
  session_id: string;
  session: { started_at_utc: string; ended_at_utc: string; duration_ms: number };
  policy: {
    filters: LogFilters;
    limits: LogLimits;
    proximity_window_ms?: number; // presente solo si la proximidad está activa
  };
  entries: LogPreviewEntry[];
  sources: SourceSummary[];
  omissions: OmissionReport;
  uncertainties: Uncertainty[];
  summary: PreviewSummary;
}
```

Los campos `delta_ms`, `match_kind`, `tie`, `correlated_evidence_truncated` y
`policy.proximity_window_ms` son aditivos y solo aparecen cuando la proximidad
está activa o el campo es verdadero; sin la opción la forma JSON es idéntica al
contrato v0.1 anterior.

`PreviewError` llega como objeto con etiqueta `code` (`no_sources`,
`invalid_session_id`, `invalid_session_window`, `invalid_limits`,
`too_many_sources`, `too_many_evidence_events`). `ProximityWindowError` se
valida antes de llamar a `preview_logs` y usa `must_be_positive` o
`exceeds_hard_maximum` con `hard_max_ms`. Los errores de selección propios del
backend Tauri (por ejemplo `selection_not_found`) deben ser códigos estáticos
adicionales, nunca mensajes con rutas.

## 5. Revisión previa en la UI

La vista de revisión debe ser un paso explícito antes de habilitar la
exportación:

1. **Resumen de sesión y política**: `session.started_at_utc`,
   `session.ended_at_utc`, `duration_ms`, `minimum_level` y límites aplicados.
2. **Entradas**: agrupadas o filtrables por `source_id` y `level`; mostrar
   `timestamp_utc` (y offset original si difiere), `at_ms`, `source_id`,
   `entry_id`, mensaje ya anonimizado y marcas visuales de `anonymized`,
   `message_truncated` y evidencia correlacionada. Si la proximidad está activa,
   mostrar para cada candidato `match_kind`, `delta_ms` con signo y `tie`, y
   avisar de `correlated_evidence_truncated`; presentar los candidatos como
   "proximidad temporal (sin causalidad)" y no como causa del log. No ofrecer un
   botón para "ver original".
3. **Fuentes**: `processed`/`skipped`, `truncated`, bytes leídos y procesados,
   entradas incluidas y líneas omitidas.
4. **Omisiones**: `omissions.total`, tabla por motivo, primeros detalles y aviso
   visible si `details_truncated` es `true`; nunca mostrar contenido de las
   líneas omitidas.
5. **Incertidumbre**: mostrar cada `Uncertainty` con su explicación:
   truncamiento de fuente, presupuesto total, límite de entradas, pérdida de
   submillisegundos, colapso de nivel, offset inusual o mensaje recortado.
6. **Confirmación**: si hay omisiones o incertidumbres, la UI debe mostrarlas
   antes de exportar. La exportación no debe ser automática tras la vista
   previa. Si se cambia el nivel mínimo, la ventana de proximidad (incluida su
   activación o desactivación), los límites, la sesión o la selección, se
   invalida la vista previa y se recalcula. La ventana debe validarse en backend
   con `ProximityWindow::new` (1..=2 000 ms); la UI puede ofrecer un campo
   numérico acotado, pero no confiar en la validación del frontend.
7. **Cancelar/descartar**: libera `preview_id` y, si corresponde, la selección;
   no escribe archivos.

## 6. Conversión a evidencia para la exportación futura

La conversión debe hacerla el backend y debe usar las entradas ya anonimizadas
de `CachedPreview.preview`. Ejemplo orientativo para `TraceSession` v0.1:

```rust
use trace_evidence::{EventKind, LogEvent, TimelineEvent};
use trace_logs::{LogLevel, LogPreview};

fn nivel_para_evidencia(nivel: LogLevel) -> trace_evidence::LogLevel {
    match nivel {
        LogLevel::Debug => trace_evidence::LogLevel::Debug,
        LogLevel::Info => trace_evidence::LogLevel::Info,
        LogLevel::Warning => trace_evidence::LogLevel::Warning,
        LogLevel::Error => trace_evidence::LogLevel::Error,
    }
}

fn eventos_de_logs(
    preview: &LogPreview,
) -> Result<Vec<TimelineEvent>, trace_evidence::ContractError> {
    preview
        .entries
        .iter()
        .map(|entrada| {
            let source = trace_evidence::Identifier::new(entrada.source_id.clone())?;
            let log = LogEvent::filtered(
                nivel_para_evidencia(entrada.level),
                source,
                &entrada.message,
            )?;
            Ok(TimelineEvent {
                at_ms: entrada.at_ms,
                event: EventKind::Log(log),
            })
        })
        .collect()
}
```

Notas para la tarea de integración:

- `InteractionEventKind` v0.2 actualmente no incluye una variante `Log`; el
  contrato v0.2 tendría que ampliarse de forma aditiva o usar el modelo v0.1
  (`EventKind::Log`) según decida esa tarea. Este documento no modifica
  `trace-evidence`.
- El identificador `source_id` (`source-01`, ...) ya cumple las reglas de
  `Identifier`; no debe reemplazarse por un nombre de archivo o ruta.
- Ordenar los eventos combinados de forma estable por `at_ms` respetando el
  orden existente y el límite `MAX_EVENTS` de `trace-evidence`.
- Tras combinar, ejecutar `validate()` y la exportación existente. Si la
  validación falla, no escribir el bundle y devolver un error estático.
- No reconstruir `LogPreview` desde JSON enviado por el frontend para exportar:
  usar siempre la instantánea guardada por el backend.
- La correlación por proximidad (`delta_ms`, `match_kind`, `tie`) es metadata de
  revisión y no debe exportarse como relación causal ni modificar los eventos
  `Log` de `trace-evidence`; la exportación de logs sigue usando únicamente las
  entradas ya anonimizadas y validadas.

## 7. Privacidad, permisos y errores

- El diálogo nativo es la única fuente de rutas; no aceptar rutas arbitrarias
  enviadas por el frontend en la interfaz recomendada. Si por requisitos de UI
  se optara por enviar rutas directamente, deben tratarse como efímeras y nunca
  incluirse en respuestas, errores, logs ni telemetría.
- No añadir plugins de filesystem/shell/HTTP para esta función. La lectura la
  realiza el backend con `trace-logs`, que rechaza UNC, dispositivos, ADS,
  enlaces simbólicos, directorios y extensiones no admitidas.
- No registrar `LogPreviewRequest` con `Debug` completo si se añadieran campos
  nuevos; el `Debug` actual ya oculta rutas y etiquetas, pero la regla es no
  registrar la petición ni la vista previa.
- Los mensajes de error al frontend deben ser códigos y textos estáticos. Para
  depuración local, como máximo contar fuentes/entradas/omisiones, nunca mostrar
  rutas ni líneas.
- Las pruebas de integración deben usar archivos sintéticos en directorios
  temporales, como las de `crates/trace-logs/tests/`, y limpiar los artefactos.
- La vista previa no sustituye la revisión humana: la UI debe presentar
  claramente las omisiones e incertidumbres y no prometer anonimización
  exhaustiva.

## 8. Lista de comprobación para la tarea Tauri

- [ ] Añadir la dependencia local `trace-logs` y el módulo de estado.
- [ ] Implementar el diálogo nativo con filtros `.log`, `.txt`, `.jsonl` y
      selección múltiple; no permitir seleccionar carpetas.
- [ ] Devolver solo `selection_id` y cantidad; guardar rutas en backend.
- [ ] Construir `SessionWindow` desde `captured_at` + `duration_ms` de la sesión
      activa y mapear sus eventos a `EvidenceEvent`.
- [ ] Ejecutar `preview_logs` en un hilo bloqueante y cachear el resultado.
- [ ] Implementar la UI de revisión con entradas, fuentes, omisiones e
      incertidumbres; no mostrar originales ni rutas.
- [ ] Invalidar vistas previas al cambiar sesión, nivel, ventana de proximidad,
      límites o selección.
- [ ] Validar `proximity_window_ms` en backend con `ProximityWindow::new` y
      mostrar en revisión `delta_ms`, `match_kind`, `tie` y truncamiento sin
      atribuir causalidad.
- [ ] Antes de exportar (tarea futura), reservar cupo de `MAX_EVENTS`, convertir
      entradas ya anonimizadas, validar y escribir solo tras confirmación.
- [ ] Añadir pruebas unitarias y de integración con logs sintéticos, incluyendo
      selección inválida, truncamiento, omisiones, incertidumbre y ausencia de
      rutas en las respuestas.
