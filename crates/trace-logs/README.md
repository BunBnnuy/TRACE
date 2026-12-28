# trace-logs · TRACE-009

Biblioteca Rust independiente para construir una **vista previa revisable** de
logs de aplicación antes de incorporarlos a la evidencia de una sesión de
TRACE. No depende de Tauri, de JUMP ni de `trace-evidence`; no escribe archivos
ni exporta evidencia.

- Solo lee archivos locales **seleccionados explícitamente** con extensión
  `.log`, `.txt` o `.jsonl`.
- Cada archivo y la petición completa están acotados por bytes, líneas,
  fuentes y entradas. Los límites duros no se pueden desactivar.
- Exige marcas RFC 3339 con zona explícita (`Z` o `±HH:MM`); rechaza `-00:00`.
- Filtra por ventana de sesión inclusiva y nivel mínimo.
- Anonimiza de forma defensiva **antes** de crear entradas o etiquetas de
  correlación; las omisiones y la incertidumbre se reportan sin contenido crudo.
- Nunca expone rutas, nombres de archivo, líneas crudas ni campos JSON
  desconocidos. Las fuentes se identifican como `source-01`, `source-02`, etc.
- Calcula `at_ms` desde el inicio de la sesión y correlaciona por igualdad de
  `at_ms` con eventos de `trace-evidence` resumidos por el llamador. La
  correlación exacta es el comportamiento por defecto y no cambia.
- Opcionalmente admite correlación por **proximidad temporal acotada** para
  revisión, con delta firmado, prioridad exacta, empates y múltiples candidatos
  explícitos; no atribuye causalidad.
- La salida `LogPreview` es `serde` (`Serialize` + `Deserialize`) y determinista.

## Contenido

| Ruta | Descripción |
| --- | --- |
| `src/model.rs` | Petición, límites, vista previa, omisiones e incertidumbre |
| `src/timestamp.rs` | RFC 3339 estricto con zona, `SessionWindow` y `at_ms` |
| `src/parser.rs` | Lectura de líneas `.log`/`.txt` y objetos `.jsonl` |
| `src/sanitize.rs` | Anonimización defensiva de mensajes |
| `src/preview.rs` | Selección, lectura acotada, filtrado y correlación |
| `src/error.rs` | Errores estáticos y serializables, sin rutas ni contenido |
| `examples/synthetic_preview.rs` | Ejemplo sintético que imprime una vista previa |
| `docs/CONTRACT-v0.1.md` | Contrato normativo de la vista previa v0.1 |
| `docs/TAURI-INTEGRATION.md` | Interfaz propuesta para integrar en Tauri más adelante |
| `tests/` | 47 pruebas automatizadas con datos exclusivamente sintéticos |

## Uso mínimo

```rust
use trace_logs::{
    preview_logs, EvidenceEvent, EvidenceEventKind, LogFilters, LogLevel, LogLimits,
    LogPreviewRequest, SessionWindow,
};

fn ejemplo(rutas: Vec<std::path::PathBuf>) -> Result<trace_logs::LogPreview, trace_logs::PreviewError> {
    let ventana = SessionWindow::from_start_and_duration(
        "2026-12-28T10:00:00Z",
        5_000,
    )
    .expect("ventana sintética válida");

    let peticion = LogPreviewRequest::new("sesion-ejemplo", ventana, rutas)
        .with_filters(LogFilters {
            minimum_level: LogLevel::Info,
        })
        .with_limits(LogLimits::default())
        .with_evidence_events(vec![EvidenceEvent {
            at_ms: 1_250,
            kind: EvidenceEventKind::Action,
            label: Some("Acción sintética usuario=persona_ficticia".to_owned()),
        }]);

    preview_logs(&peticion)
}
```

`LogPreviewRequest` no implementa `Serialize` y su `Debug` oculta las rutas y
las etiquetas crudas. `LogPreview::entries[].message` y
`correlated_evidence[].label` ya vienen anonimizados y acotados.

## Formatos de entrada

- `.log` y `.txt`: una entrada por línea con marca RFC 3339 al inicio y nivel a
  continuación. Se admiten corchetes, separadores `|`, `-`, `:` y
  `level=NIVEL`. Las líneas de continuación sin marca y nivel se omiten como
  `unrecognized_format`; no se adjuntan a la entrada anterior.
- `.jsonl`: un objeto JSON por línea. Claves de marca en orden de prioridad:
  `timestamp`, `time`, `ts`, `@timestamp`, `datetime`. Nivel: `level`,
  `severity`, `lvl`. Mensaje: `message`, `msg`, `text`. Los campos
  desconocidos se ignoran y nunca se copian a la salida.

Ejemplos de línea de texto:

```text
2026-12-28T10:00:00Z INFO Inicio de prueba
[2026-12-28T10:00:01.250Z] [WARN] Aviso con detalle
2026-12-28T12:00:02+02:00 | level=ERROR | Fallo controlado
```

Niveles reconocidos (sin distinguir mayúsculas):

| Alias de entrada | Nivel canónico | ¿Colapsa? |
| --- | --- | --- |
| `TRACE` | `debug` | Sí |
| `DEBUG` | `debug` | No |
| `INFO`, `INFORMATION` | `info` | No |
| `NOTICE` | `info` | Sí |
| `WARN`, `WARNING` | `warning` | No |
| `ERROR`, `ERR` | `error` | No |
| `FATAL`, `CRITICAL`, `CRIT`, `ALERT`, `EMERGENCY`, `SEVERE` | `error` | Sí |

Los alias que colapsan generan una incertidumbre `level_collapsed`. El nivel
`original_level` de cada entrada siempre pertenece a esta tabla.

## Marcas de tiempo y sesión

- Forma admitida: `YYYY-MM-DDTHH:MM:SS[.fracción](Z|±HH:MM)`, con `T`/`t`,
  `Z`/`z`, fracción de 1 a 9 dígitos y desplazamiento explícito.
- Se rechazan fechas inexistentes, horas fuera de rango, fracciones de más de
  9 dígitos, segundos bisiestos, marcas sin zona y `-00:00` (desplazamiento
  desconocido según RFC 3339).
- `timestamp_utc` se normaliza a UTC; si hay fracción se conservan al menos
  tres dígitos (milisegundos) y se recortan ceros por debajo de milisegundos.
- `SessionWindow` es inclusivo en ambos extremos. `at_ms` es
  `floor((timestamp - inicio) / 1 ms)`. Las marcas con fracción submilisegundo
  distinta de cero generan la incertidumbre `submillisecond_timestamp`.
- Los desplazamientos válidos mayores que `±14:00` se aceptan y generan
  `unusual_timezone_offset`.

## Límites

| Límite | Defecto | Máximo duro |
| --- | ---: | ---: |
| `max_bytes_per_file` | 2 MiB | 16 MiB |
| `max_total_bytes` | 8 MiB | 64 MiB |
| `max_line_bytes` | 16 KiB | 256 KiB |
| `max_entries` | 2 000 | 10 000 |
| `max_sources` | 16 | 64 |
| `max_message_chars` | 2 000 | 2 000 |

También son fijos: 64 fuentes seleccionadas como máximo absoluto, 10 000
eventos de evidencia en la petición, 200 caracteres por etiqueta de evidencia
y 512 detalles individuales de omisión (los conteos agregados siguen siendo
exactos). Para la correlación opcional por proximidad, la ventana debe estar en
`1..=2 000` ms (`DEFAULT_PROXIMITY_WINDOW_MS = 250`,
`HARD_MAX_PROXIMITY_WINDOW_MS = 2 000`) y se conservan como máximo
`MAX_PROXIMITY_CANDIDATES_PER_ENTRY = 8` candidatos por entrada.

- La lectura física usa `File::take(cap)`, con `cap` limitado por el presupuesto
  restante; nunca se leen más de `max_total_bytes` entre todas las fuentes.
- Si una fuente se corta por bytes, se procesan solo líneas completas; el tramo
  final sin salto de línea se descarta y se reporta `source_truncated` con
  `unexamined_bytes` y `partial_trailing_line_discarded`.
- `max_entries` se aplica en orden de lectura (fuente y línea); después las
  entradas incluidas se ordenan por tiempo. Las entradas válidas restantes se
  omiten como `entry_limit_reached` y se reporta `max_entries_reached`.
- Las rutas UNC, dispositivos, verbatim, enlaces simbólicos, directorios,
  nombres reservados de Windows y flujos alternativos (`:`) se rechazan sin
  abrirlos. Las rutas duplicadas exactas se procesan una vez.

## Anonimización defensiva

El orden es: normalizar controles/espacios → detectar bloque de clave privada →
URL → correos → rutas → direcciones IP/MAC → tokens conocidos → credenciales
`Bearer`/`Basic`/`Token`/`Negotiate` → asignaciones con claves sensibles o
identificativas → recorte por caracteres.

Marcadores: `[REDACTADO]`, `[URL]`, `[RUTA]`, `[EMAIL]`, `[IP]` y `[DATO]`.
La normalización previa evita que caracteres de control o formato bidireccional
separen un patrón sensible. Solo un valor que sea exactamente un marcador se
considera ya anonimizado; un prefijo como `[REDACTADO]` seguido de texto se
vuelve a redactar. La función `sanitize_message` es idempotente sobre sus
salidas.

La redacción es una defensa por patrones y claves conocidas (incluye claves
comunes en inglés y español, con variantes `camelCase`/mayúsculas): no es un
clasificador semántico ni garantiza detectar cualquier secreto o dato personal.
No sustituye excluir datos sensibles en el origen.

## Correlación con `trace-evidence`

El llamador resume los eventos de `trace-evidence` en `EvidenceEvent`:

- `at_ms`: offset relativo al inicio de sesión.
- `kind`: `marker`, `action`, `screenshot`, `uia`, `log` u `other`.
- `label`: texto opcional; se anonimiza y acota a 200 caracteres. Si se recorta,
  `CorrelatedEvidenceEvent.label_truncated` es `true`.

Por defecto, cada entrada incluida se correlaciona con los eventos cuyo `at_ms`
coincide exactamente; se conserva el orden de entrada de los eventos y la
serialización JSON no cambia respecto al contrato v0.1.

### Proximidad temporal opcional (para revisión)

La opción se activa explícitamente en la petición y está pensada para revisión,
no para atribuir causalidad. Sin activarla, `proximity_window` es `None` y la
salida conserva exactamente el contrato anterior.

```rust
use trace_logs::{ProximityWindow, LogPreviewRequest};

let peticion = LogPreviewRequest::new("sesion-ejemplo", ventana, rutas)
    .with_evidence_events(eventos)
    .with_proximity_window(ProximityWindow::new(250)?);
// También: .with_proximity_window_ms(250)? (valida 1..=2_000 ms).
// Para volver al modo exacto: .without_proximity().
```

Con la opción activa:

- **Coincidencia exacta prioritaria:** si hay eventos con `at_ms` idéntico al de
  la entrada, solo se emiten esos (`match_kind = "exact"`, `delta_ms = 0`,
  sin tope de proximidad y conservando el orden de entrada). Los eventos
  cercanos no se mezclan con una coincidencia exacta.
- **Proximidad acotada:** si no hay coincidencia exacta, se emiten hasta 8
  candidatos dentro de la ventana inclusiva `|delta_ms| <= ventana`, ordenados
  por `(abs(delta_ms), delta_ms, orden de entrada)`. Si hay más, se conservan
  los más cercanos y `correlated_evidence_truncated = true`.
- **Delta firmado log-evento:**
  `delta_ms = at_ms_entrada - at_ms_evento`. Es positivo si el evento ocurrió
  antes que la entrada (por ejemplo, clic en `1000` y excepción en `1180`:
  `+180`), negativo si ocurrió después y `0` en coincidencia exacta.
- **Empates explícitos:** si varios candidatos de proximidad comparten la
  mínima distancia absoluta, todos se emiten y llevan `tie = true`. Varios
  candidatos a distintas distancias también se emiten explícitamente en orden.
- **Privacidad y determinismo:** las etiquetas se siguen anonimizando y acotando
  antes de correlacionar; no se emiten textos crudos, rutas ni etiquetas de
  eventos fuera de ventana. La política efectiva incluye
  `proximity_window_ms` solo cuando la opción está activa.
- **Semántica temporal:** la proximidad indica únicamente cercanía en tiempo;
  no afirma que un evento haya causado una entrada de log ni viceversa.

Para construir la ventana de sesión desde una sesión de `trace-evidence`, usa
`captured_at` como inicio y la duración conocida por el gestor de sesión:

```rust
let ventana = trace_logs::SessionWindow::from_start_and_duration(
    session.captured_at.as_str(),
    duracion_ms,
)?;
```

La correspondencia de tipos entre ambos crates se detalla en
[`docs/TAURI-INTEGRATION.md`](docs/TAURI-INTEGRATION.md).

## Ejemplo y pruebas

```powershell
$env:CARGO_TARGET_DIR = Join-Path $env:TEMP 'trace-logs-target'
cargo fmt --manifest-path crates\trace-logs\Cargo.toml --check
cargo clippy --manifest-path crates\trace-logs\Cargo.toml --all-targets --offline -- -D warnings
cargo test --manifest-path crates\trace-logs\Cargo.toml --offline
cargo run --manifest-path crates\trace-logs\Cargo.toml --offline --example synthetic_preview
```

Las pruebas crean exclusivamente archivos temporales sintéticos y los eliminan
al terminar. El directorio `target/` local del crate está ignorado en
`crates/trace-logs/.gitignore`.

## Límites conocidos

- La redacción por patrones puede omitir secretos no reconocidos o datos
  personales fuera de las claves y formatos cubiertos.
- No se leen archivos comprimidos, cifrados, rotados, directorios ni flujos de
  registro en vivo; tampoco se hacen peticiones de red.
- La comprobación de ruta local es sintáctica: una unidad de red mapeada o un
  archivo sincronizado con la nube puede seguir siendo remoto para el sistema
  operativo aunque la ruta parezca local.
- Entre `symlink_metadata` y `File::open` existe una ventana TOCTOU; además, el
  tamaño observado al abrir puede cambiar durante la lectura. El corte por
  bytes siempre se respeta; la exactitud de `unexamined_bytes` depende de esa
  instantánea.
- Los logs de texto multilínea no se ensamblan: las líneas de continuación se
  omiten y se reportan. Los niveles numéricos de `.jsonl` no se interpretan.
- La detección de zonas horarias exige offsets numéricos o `Z`; no se admiten
  abreviaturas como `CET` ni nombres IANA.
- La vista previa no exporta evidencia ni escribe archivos; la integración
  Tauri y la exportación posterior son trabajo futuro documentado.
- La correlación por proximidad es una ayuda de revisión acotada (ventana
  máxima de 2 s y 8 candidatos por entrada); no atribuye causalidad, no crea
  coincidencias fuera de ventana y no sustituye la revisión humana.
- `LogPreview` implementa `Deserialize` para roundtrip y caché, pero no valida
  que un JSON manipulado externamente contenga textos ya anonimizados; la UI no
  debe aceptar como aprobada una vista previa que no provenga del backend.
