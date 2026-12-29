# trace-replay-buffer · núcleo de captura retroactiva

Crate Rust autónomo y **en memoria** para capturar de forma opt-in una ventana
temporal acotada de evidencia QA en Windows y exportar, solo por petición
explícita, una instantánea coherente con los contratos reales de
`trace-evidence` **v0.2** y **v0.3**.

- **Inactivo por defecto**: `ReplayBuffer::new()` no retiene ni acepta datos
  hasta llamar a `enable`.
- **Un objetivo por grabación**: el búfer se vincula a un `CaptureTarget`
  (`target_id`, aplicación y entorno Windows saneados). Cambiar de objetivo
  descarta todo lo anterior.
- **Circular y temporal**: anillo deslizante en memoria con duración
  configurable, **120 s por defecto**.
- **Límites estrictos**: presupuesto de bytes PNG, tamaño por captura, número
  de capturas y número de eventos. La unión del anillo activo y la captura
  pendiente se contabiliza una sola vez.
- **Eviction coherente**: nunca se emiten referencias colgantes a capturas o
  UIA; las referencias afectadas se limpian o degradan de forma explícita.
- **Exportación voluntaria**: `mark` solo prepara una captura pendiente;
  `export_snapshot` construye y valida la instantánea cuando el anfitrión lo
  pide. No hay exportación automática.
- **Sin efectos externos**: no instala hooks, no consulta el escritorio, no lee
  ni escribe archivos y no depende de Tauri ni de JUMP. `unsafe` está prohibido.
- **Contratos reales**: la instantánea contiene un `InteractionSession` v0.2 o
  un `UiaInteractionSession` v0.3 auténticos de `trace-evidence`, validados con
  sus exportadores.

La especificación normativa del estado, límites, coherencia y formato de
instantánea está en [`docs/CONTRACT-v0.1.md`](docs/CONTRACT-v0.1.md).

## Uso mínimo

```rust
use trace_evidence::{Identifier, TargetApplication, Timestamp, WindowsEnvironment};
use trace_replay_buffer::{
    CaptureTarget, EnableOptions, MarkRequest, ReplayBuffer, ReplayConfig, ScreenshotInput,
};

fn ejemplo(png: Vec<u8>) -> Result<(), trace_replay_buffer::ReplayError> {
    let target = CaptureTarget::new(
        Identifier::new("ventana-001")?,
        TargetApplication {
            name: "Aplicación sintética".to_owned(),
            version: None,
            executable: None,
        },
        WindowsEnvironment {
            os_version: "Windows 11 Pro 23H2".to_owned(),
            os_build: None,
            locale: None,
            display_scale_percent: Some(100),
        },
    );

    let mut buffer = ReplayBuffer::with_config(ReplayConfig::default())?;
    buffer.enable(EnableOptions::new(
        target,
        Timestamp::new("2026-12-28T10:00:00Z")?,
    ))?;

    let _captura = buffer.capture_screenshot(ScreenshotInput::new(png).with_caption("Paso 1"))?;
    // feed sintético: record_click, record_uia_observation, link_after_capture...

    let _marca = buffer.mark(
        MarkRequest::new("Guardar no responde").with_post_context_ms(500),
    )?;
    // El anillo sigue grabando durante el contexto posterior opcional.

    let snapshot = buffer.export_snapshot()?;
    snapshot.validate()?;
    let json_evidencia = snapshot.evidence_json()?;   // contrato real 0.2 o 0.3
    let md_evidencia = snapshot.evidence_markdown()?; // Markdown determinista
    let json_completo = snapshot.to_json()?;           // sobre + evidencia + PNG base64
    let _ = (json_evidencia, md_evidencia, json_completo);
    Ok(())
}
```

Las pruebas usan `SimulatedClock` para controlar el tiempo determinísticamente.
En producción se usa `SystemClock` por defecto o se inyecta otra implementación
de `ReplayClock`.

## API pública

### Construcción y configuración

| Miembro | Descripción |
| --- | --- |
| `ReplayBuffer::new()` | Búfer inactivo con configuración por defecto y `SystemClock`. |
| `ReplayBuffer::with_clock(clock)` | Búfer inactivo con reloj inyectado. |
| `ReplayBuffer::with_config(config)` | Valida la configuración; el búfer sigue inactivo. |
| `ReplayBuffer::with_config_and_clock(config, clock)` | Configuración validada y reloj inyectado. |
| `set_config(config)` | Solo permitido en estado `Disabled`. |
| `config()`, `state()`, `is_enabled()`, `is_recording()`, `target()` | Consulta del estado vigente. |
| `pending_marker()` | Progreso de la captura marcada pendiente, si existe. |
| `stats()` | Eventos, capturas y bytes del anillo, del pendiente y de su unión única. |

### Ciclo de vida y aislamiento

| Miembro | Efecto |
| --- | --- |
| `enable(EnableOptions { target, captured_at })` | Opt-in explícito. Sanea el objetivo, abre la época y empieza a grabar en un anillo vacío. |
| `pause()` | Sella la captura pendiente si estaba abierta, vacía el anillo activo y pasa a `Paused`. Es idempotente. |
| `resume(captured_at)` | Solo desde `Paused`. Abre una época nueva y vacía con origen temporal nuevo; no recupera entradas de antes de la pausa. Una captura pendiente sellada antes de la pausa sigue siendo independiente. |
| `change_target(target, captured_at)` | Descarta anillo, pendiente y referencias del objetivo anterior; conserva `Active`/`Paused`. |
| `discard()` | Descarta anillo y pendiente sin salir del estado ni cambiar de objetivo. Mantiene el origen temporal del segmento. |
| `discard_pending()` | Descarta solo la captura pendiente; el anillo activo y sus tokens quedan intactos. |
| `disable()` | Descarta todo, quita el objetivo y vuelve a `Disabled`. La configuración se conserva. |

Cada transición que invalida el anillo o cambia de generación incrementa la
época interna: los `ScreenshotToken` y `ClickToken` de una época anterior se
rechazan con `InvalidReference`. Nunca se reutilizan tokens ni se mezclan
entradas de pausas, objetivos o sesiones distintas.

### Entradas de captura

| Miembro | Descripción |
| --- | --- |
| `capture_screenshot(ScreenshotInput { png, caption })` | Valida el PNG completo en memoria, redacta el caption y devuelve `ScreenshotToken`. |
| `record_click(ClickInput { button, x, y, target_width, target_height, hit, before_screenshot })` | Registra un clic relativo al objetivo y devuelve `ClickToken`. La captura previa es un token vivo opcional. |
| `record_uia_observation(ClickToken, UiaObservationInput { status, control })` | Añade como máximo una observación UIA al clic; sanea nombres y AutomationId y valida tipo, estado y geometría relativa. |
| `link_after_capture(ClickToken, ScreenshotToken)` | Resuelve la captura posterior como `linked`; exige captura estrictamente posterior y dimensiones iguales al objetivo del clic. |
| `resolve_after_capture_unlinked(ClickToken, AfterCaptureStatus)` | Resuelve la captura posterior con un estado distinto de `linked` (`ambiguous_overlap`, `paused`, `window_changed`, `capture_failed`, `stopped`, `target_closed`, `limit_reached`). |

Los clics solo admiten botón izquierdo/derecho, coordenadas relativas al
objetivo dentro de `1..=32 768` píxeles y zona `target`/`child`, igual que
`trace-evidence` v0.2/v0.3. No existen entradas para teclado, texto,
portapapeles, recorrido del puntero ni coordenadas absolutas de pantalla.

### Marcador y exportación

| Miembro | Descripción |
| --- | --- |
| `mark(MarkRequest { label, post_context_ms, session_id })` | Crea un marcador de anomalía, congela la porción previa y abre opcionalmente contexto posterior. Devuelve `MarkerReceipt`. |
| `export_snapshot()` | Cierra el contexto si sigue abierto, construye y valida la instantánea, y solo entonces consume la captura pendiente. El anillo activo no se modifica. |

- Solo puede existir **un marcador pendiente** a la vez
  (`MarkerAlreadyPending`). Tras exportarlo o descartarlo se puede marcar de
  nuevo.
- `mark` no exporta nada. El contexto posterior se admite hasta el plazo
  inclusive; si se exporta o pausa antes, la instantánea incluye solo lo
  transcurrido y lo declara en `marker.post_context_captured_ms`.
- Al sellarse la captura pendiente, esta queda congelada: las resoluciones
  posteriores de clics o UIA afectan solo al anillo vivo.
- `session_id` es opcional; si se indica, no puede repetirse en la misma
  instancia. Si falta, se genera `replay-000001`, `replay-000002`, etc.
- `export_snapshot` consume el pendiente solo si la construcción y validación
  tienen éxito; ante error queda disponible para reintentar o descartar.
- `export_snapshot` puede llamarse en `Active` o `Paused`; no en `Disabled`
  (sin pendiente devuelve `NoPendingMarker`).

## Duración, límites y eviction

`ReplayConfig` tiene estos valores y rangos:

| Campo | Defecto | Rango | Qué limita |
| --- | --- | --- | --- |
| `duration_ms` | `120_000` (120 s) | `1..=600_000` | Antigüedad máxima de entradas en el anillo activo. Una entrada con antigüedad exactamente igual a `duration_ms` aún se conserva. |
| `max_bytes` | 64 MiB | `1..=256 MiB` | Suma estricta de bytes PNG retenidos en la unión única anillo ∪ pendiente. |
| `max_screenshot_bytes` | 8 MiB | `1..=32 MiB` y `<= max_bytes` | Tamaño de cada PNG individual. |
| `max_screenshots` | `60` | `1..=500` | Capturas únicas retenidas en anillo ∪ pendiente. |
| `max_events` | `2_000` | `3..=9_998` | Eventos internos únicos en anillo ∪ pendiente. |
| `max_post_context_ms` | `10_000` | `0..=60_000` | Contexto posterior máximo aceptado por `mark`. |

Los bytes contabilizados son **exclusivamente los bytes PNG** de las capturas.
Los metadatos en memoria están acotados por los límites de elementos y por los
límites de texto del contrato de evidencia; no se usa `unsafe` ni se reserva
memoria fuera de los presupuestos de captura. La validación de cada PNG decodifica
la imagen completa en un búfer temporal de como máximo 64 MiB para rechazar
PNG corruptos o bombas de descompresión, y descarta ese búfer temporal.

### Reglas de capacidad

1. Cada marcador, captura y clic cuenta como un evento. Un clic con observación
   UIA cuenta como dos (clic + observación). `max_events` cuenta eventos
   internos; la instantánea añade dos marcadores de frontera (`Start` y `End`),
   por lo que el total de evidencia nunca supera `max_events + 2 <= 10 000`.
2. La unión anillo ∪ pendiente cuenta cada elemento interno una sola vez aunque
   el pendiente comparta referencias con el anillo.
3. Para admitir una entrada nueva se evictan primero, de más antigua a más
   reciente, las entradas vivas que no estén fijadas por una captura pendiente
   ni protegidas por la operación (por ejemplo, la captura previa de un clic).
4. Si tras ese plan no cabe, la operación falla con `CapacityExceeded`
   (`events`, `screenshots` o `bytes`) **sin aplicar eviction parcial**.
5. Mientras una captura pendiente está abierta o sellada, sus elementos quedan
   fijados y siguen consumiendo presupuesto. Para liberar ese presupuesto hay
   que exportarla o descartarla (`discard_pending`). Esto hace que los límites
   sean estrictos también durante el contexto posterior.
6. La eviction temporal y de capacidad elimina entradas completas. Un clic y su
   observación UIA son una sola unidad interna: al evictar el clic desaparecen
   ambos, sin observaciones huérfanas.

### Coherencia de referencias al construir la instantánea

- `before_screenshot_id` solo se emite si la captura referenciada sigue en la
  instantánea y es anterior o simultánea al clic; si no, se omite.
- Si la captura posterior vinculada ya no está, o no cumple tiempo/dimensiones,
  el clic se degrada a `after_capture.status = "stopped"` sin `screenshot_id`
  ni `captured_at_ms`.
- Un clic cuya captura posterior sigue pendiente al sellar también se degrada
  a `stopped`; un estado no vinculado resuelto explícitamente se conserva.
- La instantánea usa **v0.3** si algún clic incluido tiene observación UIA
  (capturada o degradada); en caso contrario usa **v0.2** sin campos UIA.
- En v0.3 cada clic tiene exactamente una observación recíproca. Si a un clic
  incluido le falta la observación (por ejemplo, porque se selló el pendiente
  antes de recibirla), se sintetiza una observación degradada `stopped` sin
  control en el mismo instante del clic.
- Cada captura del catálogo aparece una vez en la línea temporal, con ruta
  relativa generada `screenshots/shot-NNNNNN.png` e identificador
  `shot-NNNNNN`. Los PNG se entregan también en `screenshots[].png` (base64 en
  JSON).

## Instantánea y contrato JSON

`ReplaySnapshot` es un sobre autónomo y serializable:

```json
{
  "snapshot_version": "1",
  "snapshot_id": "snapshot-000001",
  "session_id": "replay-000001",
  "target_id": "ventana-001",
  "captured_at": "2026-12-28T10:00:00Z",
  "range": {
    "started_at_ms": 0,
    "marked_at_ms": 1200,
    "ended_at_ms": 1700
  },
  "marker": {
    "kind": "anomaly",
    "label": "Guardar no responde",
    "marked_at_ms": 1200,
    "post_context_requested_ms": 500,
    "post_context_captured_ms": 500
  },
  "evidence": {
    "contract_version": "0.3",
    "session": { "...": "UiaInteractionSession real y completo" }
  },
  "screenshots": [
    {
      "screenshot_id": "shot-000001",
      "path": "screenshots/shot-000001.png",
      "width": 200,
      "height": 120,
      "caption": "Paso 1",
      "sha256": "…64 hexadecimales…",
      "png": "iVBORw0KGgo…"
    }
  ]
}
```

- `evidence.session` es exactamente un `InteractionSession` v0.2 o un
  `UiaInteractionSession` v0.3 de `trace-evidence`.
- `evidence_json()` y `evidence_markdown()` delegan en los exportadores reales
  de `trace-evidence` tras `validate()`.
- `to_json()` valida y serializa el sobre completo con salto de línea final;
  `from_json()` deserializa, rechaza campos desconocidos y valida toda la
  coherencia (sesión, catálogo, PNG, SHA-256, dimensiones, rango, marcadores).
- Si se usa `serde_json::from_value::<ReplaySnapshot>` directamente, hay que
  llamar después a `snapshot.validate()` antes de confiar en el valor.
- La línea temporal siempre empieza con un marcador `start` en `0` y termina
  con un marcador `end` en `range.ended_at_ms`; el marcador de bug es un
  `anomaly` en `range.marked_at_ms`.
- Los PNG viajan como base64 estándar en JSON y como `Vec<u8>` en Rust. El
  tamaño total está acotado por `MAX_TOTAL_BYTES` (256 MiB) y el de cada uno por
  `MAX_SCREENSHOT_BYTES` (32 MiB) también al validar instantáneas externas.

## Privacidad

- Los textos libres de etiquetas, captions, título de sesión y metadatos del
  objetivo se normalizan a una línea, se redactan con `filter_text` de
  `trace-evidence` y se acotan antes de retenerse.
- Los nombres UIA sensibles (patrones de secreto, correo, palabras de
  credenciales o secuencias de 8+ dígitos) se omiten con motivo
  `sensitive_text`; los campos editables (`Edit`, `Document`, `ComboBox`,
  `Spinner`) nunca conservan nombre (`editable_field`); los campos de
  contraseña conservan `password_field`; los AutomationId sensibles se eliminan.
- Los errores (`ReplayError`) tienen códigos y mensajes estáticos sin volcar
  etiquetas, captions, nombres, bytes ni contenido recibido. `code()` ofrece un
  código estable para Tauri.
- **Límite importante**: la redacción es heurística por patrones y no sustituye
  excluir secretos en origen. El crate no inspecciona píxeles de los PNG, no
  redacta texto dibujado en una imagen y no captura teclado, portapapeles ni
  campos de formulario. Cualquier redacción visual previa debe hacerse antes de
  entregar los bytes PNG (por ejemplo, con `trace-privacy`).

## Integración con Tauri

El crate no depende de Tauri; el anfitrión expone comandos que llaman a esta
API. Un patrón típico es guardar `ReplayBuffer` dentro de un `Mutex` en el
estado gestionado por Tauri y devolver `ReplaySnapshot`, que implementa
`Serialize`/`Deserialize`:

```rust,ignore
use std::sync::Mutex;
use trace_replay_buffer::{ReplayBuffer, ReplaySnapshot};

#[tauri::command]
fn replay_export(state: tauri::State<'_, Mutex<ReplayBuffer>>) -> Result<ReplaySnapshot, String> {
    let mut buffer = state.lock().map_err(|_| "replay_lock".to_owned())?;
    buffer.export_snapshot().map_err(|error| error.code().to_owned())
}
```

- `ReplaySnapshot` serializa `screenshots[].png` como base64, listo para IPC.
- Si la UI solo necesita la evidencia y los PNG por separado, puede usar
  `snapshot.evidence_json()`, `snapshot.evidence_markdown()` y el vector
  `snapshot.screenshots` (bytes en Rust).
- El anfitrión decide cuándo habilitar, pausar, marcar y exportar; el núcleo
  nunca inicia captura, nunca exporta solo y nunca escribe archivos.
- Los errores se pueden mapear por `ReplayError::code()` sin exponer datos.

### Recuperación opt-in al cerrarse el objetivo (anfitrión)

El núcleo no implementa recuperación automática: solo ofrece `mark` y
`export_snapshot`. El anfitrión TRACE permite activar explícitamente, antes de
capturar y solo para esa sesión (desactivada por defecto), la recuperación del
historial sin marcar cuando se confirma la pérdida de la ventana o del proceso
objetivo mientras la sesión está `Active`.

- Con la opción desactivada (y en configuraciones/peticiones antiguas sin el
  campo), el historial no marcado se descarta al cerrarse el objetivo.
- Solo se intenta si no hay marca ni instantánea pendiente previa y hay
  evidencia viva retenida. Se reutiliza el flujo normal
  `mark(MarkRequest::new("Cierre detectado"))` (contexto posterior `0`) +
  `export_snapshot()` antes de `pause()`, de modo que la instantánea en RAM
  cumple los mismos límites, privacidad y validación v0.2/v0.3. No se escriben
  archivos automáticamente ni se inventan clics: solo contiene los eventos
  realmente retenidos.
- La instantánea recuperada queda pendiente en RAM hasta que el usuario elija
  guardarla (escritura voluntaria) o descartarla explícitamente. Un fallo de
  guardado conserva instantánea y condición de recuperada; descartar limpia el
  aviso correspondiente.
- Nunca se recupera al pausar, al cerrar durante pausa, en una parada manual ni
  al cerrar TRACE; tampoco se sobrescribe un pendiente previo ni se reengancha
  una instancia nueva. Tras la pérdida no se realizan capturas nuevas y el
  atajo se libera.
- La UI muestra la opción bloqueada durante la captura, explica en español que
  el historial no marcado se pierde por defecto y etiqueta el pendiente
  recuperado como `Cierre detectado`. Ver el contrato del anfitrión en
  [`docs/CONTRACT-v0.1.md`](docs/CONTRACT-v0.1.md#10-recuperación-opt-in-al-cierre-del-objetivo-anfitrión).

## Pruebas y verificación

Desde `crates/trace-replay-buffer/` (con `CARGO_TARGET_DIR` temporal para no
crear artefactos versionables):

```powershell
cargo fmt --all -- --check
cargo clippy --offline --all-targets -- -D warnings
cargo test --offline
```

Las pruebas de integración son sintéticas, deterministas y sin archivos reales:
usan `SimulatedClock`, PNG generados en memoria, objetivos ficticios y cubren
inactividad por defecto, ciclo de vida, límites temporales/de bytes/elementos,
eviction y referencias, contratos v0.2/v0.3 reales, marcador y contexto
posterior, aislamiento entre generaciones/objetivos, privacidad, validación de
instantáneas y una secuencia pseudoaleatoria acotada de invariantes.

## Límites conocidos y no objetivos

- No instala hooks de ratón/teclado, no usa UI Automation ni APIs de escritorio
  y no genera PNG: solo consume entradas sintéticas o preparadas por el
  anfitrión.
- No lee ni escribe archivos, no crea bundles y no incluye los logs de
  aplicación; la persistencia y la selección de logs pertenecen a otros crates
  de TRACE.
- No verifica que el reloj inyectado sea realmente monotónico más allá de
  rechazar retrocesos entre lecturas; `SystemClock` usa `Instant`.
- No autentica, firma ni cifra la instantánea.
- La instantánea v0.3 solo puede incluir la observación UIA asociada a cada
  clic, como exige el contrato; no hay instantáneas UIA independientes.
- No se declara compatibilidad con JUMP.
