# Contrato del búfer retroactivo TRACE · v0.1

## 1. Alcance

Este contrato define el núcleo Rust en memoria `trace-replay-buffer` para
captura retroactiva opt-in en Windows. No sustituye los contratos de
`trace-evidence` v0.2 y v0.3: los **reutiliza** para construir la evidencia
exportada.

Quedan fuera de alcance los hooks, la captura real de ventanas, UI Automation,
el escritorio, el sistema de archivos, la red, la persistencia, los logs de
aplicación, Tauri y JUMP.

## 2. Estados y épocas

```text
Disabled --enable--> Active --pause--> Paused --resume--> Active
    ^                  |                 |
    +------disable-----+-----------------+
```

- `ReplayBuffer::new` y `with_*` crean el búfer en `Disabled`. Ninguna entrada
  se acepta ni se retiene en ese estado.
- `enable` es el único opt-in y exige un objetivo y un instante UTC de origen.
- `pause` es idempotente en `Paused`; en `Active` sella el marcador pendiente,
  vacía el anillo activo y pasa a `Paused`.
- `resume` solo es válido desde `Paused`. Abre una época nueva y un anillo
  vacío con `captured_at` y origen de reloj nuevos.
- `change_target` exige un objetivo válido, descarta anillo, pendiente y
  tokens anteriores, e invalida la época. Si estaba activo, sigue activo con el
  nuevo objetivo; si estaba en pausa, sigue en pausa.
- `discard` descarta anillo y pendiente sin cambiar estado ni objetivo, e
  invalida la época. El origen temporal del segmento se conserva.
- `discard_pending` solo elimina el pendiente; no altera el anillo vivo ni la
  época.
- `disable` descarta todo, elimina el objetivo y vuelve a `Disabled`; conserva
  la configuración.

Cada `enable`, `pause`, `resume`, `change_target`, `discard` y `disable`
incrementa la época. Los tokens llevan época y secuencia; un token de otra
época o cuyo elemento ya no está en el anillo activo se rechaza con
`InvalidReference`.

## 3. Tiempo

- Todas las marcas internas usan el reloj monotónico inyectado
  (`ReplayClock::now_ms`). Los offsets de evidencia son
  `at_ms = at_clock_ms - origin_clock_ms` del segmento correspondiente.
- Las operaciones que consultan el reloj rechazan un retroceso con
  `ClockRegressed` sin mutar la retención. Excepciones de seguridad: `pause`
  usa como cota inferior el último valor monotónico conocido; `discard`,
  `discard_pending` y `disable` no dependen del reloj.
- La ventana de retención es deslizante. Una entrada del anillo activo se
  evicta cuando `now - at_clock_ms > duration_ms`; el límite exacto
  `now - at_clock_ms == duration_ms` se conserva.
- `duration_ms` vale `120_000` por defecto y admite `1..=600_000`.

## 4. Objetivo, entradas y privacidad

- Un búfer habilitado pertenece a un único `CaptureTarget`
  (`target_id: Identifier`, `TargetApplication`, `WindowsEnvironment`).
- `enable` y `change_target` sanean los textos del objetivo: sustituyen
  controles por espacio, aplican `filter_text` de `trace-evidence`, recortan y
  rechazan campos obligatorios vacíos, escalas fuera de `25..=500` y
  ejecutables con forma de ruta.
- Las entradas admitidas son:
  - capturas PNG en memoria con caption opcional;
  - clics izquierdo/derecho con coordenadas relativas dentro de
    `1..=32_768` píxeles de objetivo, zona `target`/`child` y captura previa
    opcional;
  - una observación UIA opcional por clic, con estado y control solo si el
    estado es `captured`.
- No existen campos para teclado, texto, portapapeles, recorrido del puntero
  ni coordenadas absolutas.
- Todo texto libre (etiqueta, caption, título derivado, metadatos del objetivo)
  se normaliza a una línea, se redacta con `filter_text` y se acota a los
  máximos de `trace-evidence` antes de retenerse.
- Los controles UIA se sanean antes de retenerse:
  - AutomationId con patrón sensible o vacío se elimina;
  - nombre con patrón sensible, correo, palabra de credencial o secuencia de
    8+ dígitos se omite como `sensitive_text`;
  - nombre de campo editable (`Edit`, `Document`, `ComboBox`, `Spinner`) se
    omite como `editable_field`;
  - `password_field` se conserva como omisión aunque hubiera nombre.
- Los errores públicos usan campos y motivos estáticos; no incluyen contenido
  de entradas, etiquetas, nombres ni bytes.

## 5. Límites y eviction

| Límite | Defecto | Rango | Cuenta |
| --- | --- | --- | --- |
| `duration_ms` | 120 000 ms | 1..=600 000 | Antigüedad en el anillo activo |
| `max_bytes` | 64 MiB | 1..=256 MiB | Bytes PNG únicos en anillo ∪ pendiente |
| `max_screenshot_bytes` | 8 MiB | 1..=32 MiB y `<= max_bytes` | Bytes de cada PNG |
| `max_screenshots` | 60 | 1..=500 | Capturas únicas en anillo ∪ pendiente |
| `max_events` | 2 000 | 3..=9 998 | Eventos internos únicos en anillo ∪ pendiente |
| `max_post_context_ms` | 10 000 ms | 0..=60 000 | Contexto posterior máximo por marcador |

- Un marcador, una captura o un clic cuentan un evento interno. Un clic con
  observación UIA cuenta dos. Cada instantánea añade dos marcadores de frontera
  (`start` y `end`), de modo que el total de evidencia es `<= max_events + 2 <=
  10 000`.
- La unión anillo ∪ pendiente cuenta cada secuencia interna una sola vez.
- Para admitir una entrada se planifica la eviction de entradas vivas, de la
  más antigua a la más reciente, excluyendo las fijadas por el pendiente y las
  protegidas por la operación. Si el plan no basta, se devuelve
  `CapacityExceeded` sin eviction parcial.
- Un PNG se valida completamente en memoria (firma, estructura, decodificación
  con límite de 64 MiB de salida y dimensiones `1..=32_768`). Si supera
  `max_screenshot_bytes`, falla con `ScreenshotTooLarge`; si no es PNG, con
  `InvalidPng`. Ninguno de estos rechazos altera la retención.
- El pendiente fija sus elementos mientras está abierto o sellado y sigue
  consumiendo presupuesto. Exportarlo o descartarlo libera lo que ya no esté en
  el anillo.

## 6. Marcador y contexto posterior

- `mark` requiere estado `Active` y que no exista otro pendiente. Crea un
  marcador `anomaly` con etiqueta saneada, incrementa la secuencia de
  instantánea y congela una copia de todas las entradas vivas retenidas más el
  marcador.
- Si `post_context_ms == 0`, el pendiente nace sellado en el instante del
  marcador.
- Si `post_context_ms > 0`, el pendiente queda abierto hasta
  `deadline = marked_at + post_context_ms`, inclusive. Las entradas registradas
  mientras está abierto se añaden al pendiente además de al anillo activo. Al
  primer tick con `now > deadline`, el pendiente se sella en `deadline`.
- `export_snapshot` o `pause` antes del plazo sellan en el instante actual; la
  instantánea informa `post_context_requested_ms` y
  `post_context_captured_ms` (siempre `captured <= requested`).
- Tras sellar, el pendiente es inmutable: `link_after_capture`,
  `resolve_after_capture_unlinked` y `record_uia_observation` posteriores solo
  actualizan el anillo vivo.
- `export_snapshot` construye y valida la instantánea con una copia del
  pendiente; solo si todo es correcto lo consume. Ante error el pendiente
  permanece. Ante éxito el anillo activo queda intacto.

## 7. Coherencia de la instantánea

- La instantánea usa el contrato v0.2 si ningún clic incluido tiene observación
  UIA; usa v0.3 si al menos un clic la tiene.
- En v0.2 los clics incluidos siguen exactamente el esquema `InteractionSession`
  de `trace-evidence`.
- En v0.3 cada clic tiene una observación UIA recíproca con `event_id` únicos.
  Si falta la observación de un clic incluido, se sintetiza una observación
  degradada `stopped`, sin control, en el mismo `at_ms` del clic.
- Resolución de referencias a capturas dentro de la instantánea:
  - `before_screenshot_id` se conserva solo si la captura está en el catálogo y
    su evento es anterior o simultáneo; si no, se omite.
  - `after_capture = linked` se conserva solo si la captura está en el
    catálogo, es estrictamente posterior y sus dimensiones coinciden con el
    clic; si no, se convierte en `stopped` sin `screenshot_id` ni
    `captured_at_ms`.
  - Un `after_capture` pendiente se convierte en `stopped`. Un estado no
    vinculado explícito se conserva.
- La observación UIA se almacena junto a su clic; evictar el clic elimina ambos
  y no deja observaciones huérfanas.
- El catálogo y `snapshot.screenshots` tienen el mismo orden, longitud,
  identificadores, rutas, dimensiones, captions y SHA-256. Las rutas son
  `screenshots/shot-NNNNNN.png`; los identificadores son `shot-NNNNNN`.
- La línea temporal está ordenada por `at_clock_ms` y por secuencia de evento.
  Empieza con un marcador `start` en `0`, incluye el marcador de bug `anomaly`
  en `marked_at_ms` y termina con un marcador `end` en `ended_at_ms`.
- `range.started_at_ms` es siempre `0`; `marked_at_ms <= ended_at_ms`;
  `marker.marked_at_ms == range.marked_at_ms`.

## 8. Sobre de instantánea v1

`ReplaySnapshot` contiene:

| Campo | Regla |
| --- | --- |
| `snapshot_version` | Exactamente `"1"`. |
| `snapshot_id` | `snapshot-NNNNNN`, determinista por instancia. |
| `session_id` | Igual al `session_id` de la evidencia; `replay-NNNNNN` o el solicitado. |
| `target_id` | Objetivo vinculado. |
| `captured_at` | Igual al `captured_at` de la evidencia. |
| `range` | `started_at_ms`, `marked_at_ms`, `ended_at_ms`. |
| `marker` | `kind` (`anomaly`), `label`, `marked_at_ms`, `post_context_requested_ms`, `post_context_captured_ms`. |
| `evidence` | `{ "contract_version": "0.2" \| "0.3", "session": <sesión real> }`. |
| `screenshots` | PNG en memoria; `png` se serializa en base64 estándar. |

`ReplaySnapshot::validate` comprueba el contrato real de la sesión, la
correspondencia con el sobre, los marcadores de frontera, el marcador de bug,
el rango, la unicidad de IDs y rutas, la decodificación y dimensiones reales de
cada PNG, su SHA-256 y los límites absolutos de 500 capturas, 32 MiB por PNG y
256 MiB en total.

`ReplaySnapshot::from_json` rechaza campos desconocidos y valida; si se
deserializa directamente con Serde, el llamador debe invocar `validate`.

`ReplaySnapshot::to_json` valida y serializa con sangría de dos espacios y salto
de línea final. `evidence_json` y `evidence_markdown` delegan en los
exportadores reales de `trace-evidence` tras validar.

## 9. Errores

`ReplayError::code()` devuelve códigos estáticos:

`invalid_config`, `already_enabled`, `not_enabled`, `paused`,
`marker_already_pending`, `no_pending_marker`, `invalid_state`,
`clock_regressed`, `time_overflow`, `counter_overflow`, `invalid_target`,
`invalid_marker`, `invalid_post_context`, `invalid_png`, `screenshot_too_large`,
`invalid_click`, `invalid_reference`, `duplicate_observation`,
`after_already_resolved`, `after_not_later`, `after_dimensions_mismatch`,
`invalid_after_status`, `invalid_uia`, `capacity_exceeded`,
`evidence_contract`, `invalid_snapshot`, `serialization`.

## 10. Recuperación opt-in al cierre del objetivo (anfitrión)

El núcleo `trace-replay-buffer` no recupera historial por sí solo ni escribe
archivos: expone `mark` + `export_snapshot` y corresponde al anfitrión decidir
si conserva una instantánea en memoria. El anfitrión TRACE añade una opción
explícita por sesión, **desactivada por defecto** (descarte por defecto):

- La opción debe activarse antes de iniciar la captura, aplica solo a esa
  sesión, queda bloqueada durante la captura y vuelve a `false` al volver a
  inactivo. En solicitudes antiguas sin el campo, el valor por defecto es
  `false` (se conserva el descarte).
- Solo se intenta recuperar ante una pérdida confirmada de la ventana o del
  proceso objetivo (`WindowClosed`/`AppClosed`) mientras la sesión sigue
  `Active`. No se recupera al pausar, al cerrar durante una pausa, en una parada
  manual ni al cerrar TRACE. No hay reenganche a una instancia nueva.
- La recuperación exige que no exista una marca/instantánea pendiente previa ni
  una instantánea no guardada previa, y que el anillo vivo contenga evidencia
  retenida. Si no hay evidencia, no se crea instantánea y se informa; si falla
  `mark` o `export_snapshot`, se descarta cualquier pendiente parcial y se
  informa. Nunca se sobrescribe un pendiente existente.
- La instantánea recuperada se obtiene con el flujo existente
  `mark(MarkRequest::new("Cierre detectado"))` (contexto posterior `0`) +
  `export_snapshot()`, por lo que aplica las mismas validaciones, límites,
  redacción/privacidad y contratos v0.2/v0.3 que una instantánea marcada
  normal. La etiqueta es exactamente `Cierre detectado`; no se afirma un
  «crash» ni se añaden clics o capturas inexistentes. Al pedir contexto `0`,
  `marked_at_ms == ended_at_ms` y el contexto posterior capturado es `0`.
- El worker congela esa instantánea en RAM antes de `pause()`, que vacía el
  anillo vivo. No se realizan capturas nuevas tras detectar la pérdida y no se
  escribe ningún paquete automáticamente. El atajo se libera como en cualquier
  parada.
- La instantánea recuperada queda como pendiente explícito en la UI con estado
  `recoveredOnClose = true`; el usuario debe elegir «Guardar paquete» (selector
  de carpeta y escritura voluntaria) o «Descartar captura». Guardar o descartar
  elimina el aviso de recuperación; un fallo de guardado conserva tanto la
  instantánea como su marca de recuperación para reintentar. El estado expone
  además `recoverUnmarkedOnClose` para reflejar la opción de la sesión.
- La UI en español explica antes de activar que, por defecto, el historial no
  marcado se descarta y se pierde, y describe el alcance y las exclusiones de la
  opción. Los estados antiguos sin los nuevos campos se normalizan a `false`.
