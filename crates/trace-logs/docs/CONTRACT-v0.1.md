# Contrato trace-logs · v0.1 (TRACE-009)

Fecha: 2026-12-28. Estado: implementado en `crates/trace-logs/`.

Este contrato define la vista previa de logs de aplicación que TRACE puede
mostrar y revisar antes de exportar evidencia. La biblioteca no exporta
archivos, no escribe evidencia, no usa `unsafe` y no depende de Tauri, JUMP ni
`trace-evidence`.

## 1. Alcance y garantías

1. **Entrada explícita:** la petición contiene una lista ordenada de rutas
   locales seleccionadas por el usuario. No se aceptan directorios, comodines,
   búsquedas recursivas, variables de entorno, `~` sin expandir, rutas UNC,
   dispositivos, prefijos verbatim, flujos alternativos (`:`), nombres de
   dispositivo reservados de Windows ni enlaces simbólicos. La extensión debe
   ser `.log`, `.txt` o `.jsonl` (comparación ASCII sin distinguir mayúsculas).
2. **Lectura acotada:** cada archivo se lee con `Read::take(cap)`, donde `cap`
   es el mínimo entre `max_bytes_per_file` y el presupuesto total restante. La
   suma de bytes leídos nunca supera `max_total_bytes`. Cada línea lógica está
   acotada por `max_line_bytes`; las entradas, fuentes, mensajes y eventos de
   evidencia también tienen cotas.
3. **Tiempo explícito:** las marcas de los logs deben ser RFC 3339 con zona
   explícita; las fechas sin zona o con `-00:00` se omiten. La sesión tiene una
   ventana inclusiva `[started_at, ended_at]` en UTC.
4. **Filtrado:** solo se incluyen entradas dentro de la ventana y con nivel
   igual o superior a `minimum_level`. Las excluidas se reportan como omisiones
   (sin contenido).
5. **Privacidad por diseño:** la anonimización de mensajes y etiquetas ocurre
   antes de construir cualquier estructura de salida. La vista previa no
   contiene rutas, nombres de archivo, líneas crudas, campos JSON desconocidos
   ni valores de evidencia sin anonimizar. Las fuentes se identifican como
   `source-01`, `source-02`, etc., asignados por posición de selección.
6. **Trazabilidad:** cada entrada incluida lleva `entry_id`, `at_ms`,
   `timestamp_utc`, nivel canónico, fuente opaca, mensaje anonimizado y eventos
   de evidencia correlacionados por igualdad exacta de `at_ms`. De forma
   opcional y explícita puede activarse una ventana acotada de proximidad
   temporal para revisión (sección 8.1), sin cambiar el contrato por defecto ni
   atribuir causalidad. Las omisiones y la incertidumbre se reportan de forma
   estructurada.
7. **Determinismo:** la misma petición sobre el mismo estado de archivos produce
   la misma `LogPreview` y la misma serialización JSON.

## 2. API pública

- `preview_logs(&LogPreviewRequest) -> Result<LogPreview, PreviewError>`.
- `LogPreviewRequest::new(session_id, SessionWindow, Vec<PathBuf>)` con
  `with_filters`, `with_limits`, `with_evidence_events`,
  `with_proximity_window`, `with_proximity_window_ms` y `without_proximity`.
- `ProximityWindow::new(window_ms) -> Result<ProximityWindow, ProximityWindowError>`,
  `ProximityWindow::window_ms` y `ProximityWindow::default` para la opción
  acotada de proximidad (`1..=2 000` ms; `default` = 250 ms).
- `SessionWindow::new(started_at, ended_at)` y
  `SessionWindow::from_start_and_duration(started_at, duration_ms)`.
- `ExplicitTimestamp::parse` para marcas RFC 3339 individuales.
- `sanitize_message(&str, max_chars) -> SanitizedMessage` para reutilizar la
  anonimización en pruebas o interfaces.
- `LogPreview`, `LogPreviewEntry`, `EvidenceEvent`, `LogLimits`, `LogFilters`,
  `ProximityWindow`, `EvidenceMatchKind`, `Uncertainty`, `OmissionReport` y
  `PreviewError` implementan `serde` (`Serialize`/`Deserialize`), salvo
  `LogPreviewRequest`, que no implementa `Serialize` y cuyo `Debug` no muestra
  rutas ni etiquetas.

`LogPreviewRequest` tiene los campos `session_id: String`,
`session: SessionWindow`, `sources: Vec<PathBuf>`,
`evidence_events: Vec<EvidenceEvent>`, `filters: LogFilters`,
`limits: LogLimits` y `proximity_window: Option<ProximityWindow>`. Por defecto
`proximity_window` es `None` (solo coincidencia exacta).

## 3. Validación de la petición

`preview_logs` valida en este orden y devuelve `Err(PreviewError)` sin incluir
rutas ni textos:

1. `sources` no vacío (`no_sources`).
2. `sources.len() <= 64` (`too_many_sources` con `selected` y `hard_max`).
3. `evidence_events.len() <= 10 000` (`too_many_evidence_events`).
4. `limits.validate()` (`invalid_limits` con `field` y `rule`).
5. `session.validate()`: fin no anterior al inicio (`invalid_session_window`).
6. `session_id`: 1..=64 bytes ASCII, comienza por alfanumérico y solo contiene
   `[A-Za-z0-9._-]`; además `sanitize_message(id, 64)` no debe modificar la
   cadena (`invalid_session_id`). Esto descarta identificadores con forma de
   token o ruta.

### 3.1 Límites

| Campo | Defecto | Máximo duro |
| --- | ---: | ---: |
| `max_bytes_per_file` | 2 097 152 | 16 777 216 |
| `max_total_bytes` | 8 388 608 | 67 108 864 |
| `max_line_bytes` | 16 384 | 262 144 |
| `max_entries` | 2 000 | 10 000 |
| `max_sources` | 16 | 64 |
| `max_message_chars` | 2 000 | 2 000 |

Todos deben ser mayores que cero y no superar su máximo duro. `LogLimits`
acepta deserialización parcial con valores por defecto. `max_evidence_events`
no es configurable: el máximo absoluto es 10 000.

### 3.2 Ventana de proximidad opcional

La opción de proximidad no añade variantes a `PreviewError`: se valida antes de
construir la petición con `ProximityWindow::new(window_ms)` (o con
`with_proximity_window_ms`), que devuelve `ProximityWindowError`:

- `must_be_positive` si `window_ms == 0`;
- `exceeds_hard_maximum { hard_max_ms: 2 000 }` si supera el máximo duro.

`ProximityWindow` también valida al deserializar su entero en milisegundos.
Constantes públicas: `DEFAULT_PROXIMITY_WINDOW_MS = 250`,
`HARD_MAX_PROXIMITY_WINDOW_MS = 2 000` y
`MAX_PROXIMITY_CANDIDATES_PER_ENTRY = 8`. La opción está desactivada por
defecto; `ProximityWindow::default()` es una ventana válida de 250 ms que solo
se aplica si el llamador la asigna a la petición.

## 4. Selección, lectura y truncamiento

Para cada fuente en orden de selección:

1. Si el índice es mayor o igual que `max_sources`, se omite con
   `source_limit_reached` sin inspeccionar la ruta.
2. Ruta vacía → `invalid_path`.
3. Ruta no local o nombre peligroso → `non_local_path`: UNC (`\\servidor\...`
   o `//...`), prefijos `\\?\`, `\\.\`, unidad relativa (`C:foo`), `:` en el
   nombre de archivo (ADS), o cualquier componente con nombre reservado de
   Windows (`CON`, `PRN`, `AUX`, `NUL`, `CLOCK$`, `COM1..COM9`, `LPT1..LPT9`,
   con o sin extensión y con espacios/puntos finales).
4. Extensión no admitida → `unsupported_extension`. `.log` y `.txt` usan el
   parser de texto; `.jsonl` usa JSON Lines.
5. Ruta idéntica ya vista en la selección (igualdad exacta de `PathBuf`) →
   `duplicate_source`. No se resuelven rutas canónicas ni alias.
6. Presupuesto total agotado → `total_byte_budget_exhausted`; la fuente no se
   abre y se emite la incertidumbre global homónima.
7. `symlink_metadata` falla → `unreadable`; enlace simbólico → `symbolic_link`;
   no es archivo regular → `not_regular_file`. Después de abrir se vuelve a
   comprobar que el descriptor sea de archivo regular.
8. `cap = min(max_bytes_per_file, presupuesto_restante)`. Se leen como máximo
   `cap` bytes con `take(cap).read_to_end`. El presupuesto se reduce por los
   bytes físicamente leídos, incluso si la lectura falla (`unreadable`).
9. `truncated = metadata.len() > cap`. Si está truncado, se procesa solo el
   prefijo completo hasta el último `\n` incluido dentro de los bytes leídos.
   Si hay bytes tras ese último salto de línea, o no hay ningún salto, el tramo
   final se descarta y `partial_trailing_line_discarded = true`.
   `unexamined_bytes = metadata.len() - bytes_leídos` (según la instantánea de
   metadatos al abrir). Se emite la incertidumbre `source_truncated`.
10. `SourceStatus::Processed { truncated, unexamined_bytes }`.
    `bytes_processed` es la longitud del prefijo completo procesado.
    Si la fuente no se procesa, `SourceStatus::Skipped { reason }`,
    `bytes_read = bytes_processed = 0`, `entries_included = lines_omitted = 0`
    y se registra una omisión con `line: null`.

Los bytes de una fuente truncada que ya se leyeron pero pertenecen al tramo
final descartado cuentan en `bytes_read`, no en `bytes_processed` ni en
`unexamined_bytes`; se identifican mediante
`partial_trailing_line_discarded = true`.

### 4.1 Líneas

Los bytes completos se dividen con `split_inclusive('\n')`. Para cada línea
física, numerada desde 1:

1. Se quita el `\n` final y, si existe, el `\r` inmediatamente anterior.
2. En la primera línea se quita un BOM UTF-8 (`EF BB BF`).
3. Si `longitud > max_line_bytes` → `line_too_long` (no se decodifica).
4. UTF-8 inválido → `invalid_utf8`.
5. Línea vacía o solo con espacios Unicode → se ignora, no es omisión.
6. Se parsea según el formato; errores → motivo de la tabla de parseo.
7. `timestamp < inicio` → `before_session`; `timestamp > fin` → `after_session`.
8. `nivel < minimum_level` → `below_minimum_level`.
9. Mensaje vacío o solo espacios → `empty_message`.
10. Si ya hay `max_entries` candidatas → `entry_limit_reached` y se marca
    `max_entries_reached`. El límite se aplica en orden de lectura.
11. Se anonimiza el mensaje; si queda vacío → `empty_message`.
12. Se crea la candidata con el mensaje ya anonimizado.

Una línea descartada por truncamiento no recibe número de línea ni se cuenta
como omisión; queda cubierta por `source_truncated`.

## 5. Marcas de tiempo y sesión

### 5.1 RFC 3339 admitido

Forma: `YYYY-MM-DDTHH:MM:SS[.frac](Z|±HH:MM)`.

- `T`/`t` y `Z`/`z` admitidos; fracción de 1 a 9 dígitos; segundos `00..=59`.
- Año de cuatro dígitos `0000..=9999`, calendario gregoriano proléptico con
  años bisiestos.
- Desplazamiento `±HH:MM` con `HH <= 23` y `MM <= 59`.
- `-00:00` se rechaza (`unknown_offset`) porque RFC 3339 lo usa para
  desplazamiento desconocido. `+00:00` es válido.
- No se admiten fechas u horas imposibles, fracciones de más de 9 dígitos,
  segundos bisiestos, sufijos de zona con nombre ni espacios.
- `TimestampError`: `empty`, `too_short`, `too_long`, `invalid_format`,
  `missing_timezone`, `unknown_offset`, `invalid_date`, `invalid_time`,
  `invalid_offset`, `out_of_range`.

`ExplicitTimestamp::to_utc_rfc3339` normaliza a UTC. Si la fracción es distinta
de cero se conservan al menos tres dígitos (milisegundos) y se eliminan ceros
finales por debajo de milisegundos: `.500` → `.500Z`, `.123456789` →
`.123456789Z`, `.123000000` → `.123Z`, `.000` → sin fracción.

### 5.2 Ventana de sesión

`SessionWindow { started_at, ended_at }` contiene dos `ExplicitTimestamp`
validados; `ended_at >= started_at` por instante real. `new` conserva las
cadenas originales; `from_start_and_duration` suma milisegundos al inicio y
normaliza el fin a UTC. La ventana es inclusiva en ambos extremos.

`duration_ms = floor((fin - inicio) / 1 ms)`.
Para una entrada dentro de la ventana:

```text
at_ms = floor((timestamp - started_at) / 1 ms)
```

`timestamp_utc` conserva la fracción completa normalizada a UTC y
`timestamp_offset_minutes` conserva el desplazamiento original. Si la fracción
tiene resolución inferior al milisegundo y no es múltiplo exacto de este, se
emite `submillisecond_timestamp`; `at_ms` y la correlación usan el truncamiento
a milisegundos. Un desplazamiento válido con valor absoluto mayor que `14:00`
se acepta y emite `unusual_timezone_offset`.

## 6. Formatos de log

### 6.1 Texto (`.log`, `.txt`)

Cada línea no vacía debe empezar por la marca de tiempo, opcionalmente entre
corchetes, seguida de separadores y del nivel. Ejemplos válidos:

```text
2026-12-28T10:00:00Z INFO mensaje
2026-12-28T12:00:01.250+02:00 [WARN] mensaje
[2026-12-28T05:00:02-05:00] [ERROR] mensaje
2026-12-28T10:00:03Z | level=ERROR | mensaje
2026-12-28T10:00:04Z - warning: mensaje
2026-12-28T10:00:05Z (INFO) mensaje
```

Tras la marca se omiten espacios y separadores `| ; , - :`. El nivel puede ir
entre `[]`, `()`, `<>` o `{}`, terminar en `:` o llevar prefijo `level=`,
`severity=` o `lvl=` (sin distinguir mayúsculas). El mensaje es el resto tras
quitar espacios y separadores iniciales. Si falta el nivel → `missing_level`;
si falta el mensaje → `empty_message`; un nivel desconocido →
`unsupported_level`; una línea sin marca al inicio que comienza por un nivel
reconocido → `missing_timestamp`; cualquier otra línea sin la forma esperada
(incluidas continuaciones multilínea) → `unrecognized_format`.

Los tokens de marca que comienzan por cuatro dígitos y `-` se tratan como
marcas; si fallan el parser RFC 3339 se omiten como `missing_timezone` (si
falta la zona o es `-00:00`) o `invalid_timestamp` (cualquier otro error). Si
la marca aparece entre corchetes sin `]` → `invalid_timestamp`.

### 6.2 JSON Lines (`.jsonl`)

Cada línea no vacía debe ser un objeto JSON. Claves y prioridad:

| Campo | Claves en orden de prioridad | Tipo exigido |
| --- | --- | --- |
| Marca | `timestamp`, `time`, `ts`, `@timestamp`, `datetime` | cadena RFC 3339 con zona |
| Nivel | `level`, `severity`, `lvl` | cadena de alias de nivel |
| Mensaje | `message`, `msg`, `text` | cadena no vacía |

Se elige la primera clave presente aunque su valor tenga tipo inválido; no se
recurre a alias posteriores. Campos desconocidos se ignoran y nunca se
serializan. Motivos: JSON inválido o no objeto → `invalid_json`; campo ausente →
`missing_*`; marca no cadena o RFC inválida → `missing_timezone` /
`invalid_timestamp`; nivel no cadena o desconocido → `unsupported_level`;
mensaje no cadena → `invalid_message`; mensaje vacío → `empty_message`.

### 6.3 Niveles

| Alias reconocidos | `original_level` canónico | `level` | `level_collapsed` |
| --- | --- | --- | --- |
| `TRACE` | `TRACE` | `debug` | sí |
| `DEBUG` | `DEBUG` | `debug` | no |
| `INFO` | `INFO` | `info` | no |
| `INFORMATION` | `INFORMATION` | `info` | no |
| `NOTICE` | `NOTICE` | `info` | sí |
| `WARN` | `WARN` | `warning` | no |
| `WARNING` | `WARNING` | `warning` | no |
| `ERROR` | `ERROR` | `error` | no |
| `ERR` | `ERR` | `error` | no |
| `FATAL` | `FATAL` | `error` | sí |
| `CRITICAL` | `CRITICAL` | `error` | sí |
| `CRIT` | `CRIT` | `error` | sí |
| `ALERT` | `ALERT` | `error` | sí |
| `EMERGENCY` | `EMERGENCY` | `error` | sí |
| `SEVERE` | `SEVERE` | `error` | sí |

Orden: `debug < info < warning < error`. `level_collapsed = true` produce una
incertidumbre `level_collapsed { original_level, normalized_level }`.
`original_level` solo puede ser uno de los valores canónicos de la tabla.

## 7. Anonimización defensiva

### 7.1 Orden de operaciones

1. Normalizar el texto: colapsar espacios Unicode y controles de espacio en un
   espacio ASCII, eliminar caracteres de control y de formato bidireccional
   (`U+00AD`, `U+061C`, `U+200B..U+200F`, `U+202A..U+202E`,
   `U+2060..U+206F`, `U+FEFF`). Esto ocurre **antes** de detectar patrones para
   impedir que un carácter invisible separe una clave o un token y lo
   reconstruya después.
2. Si el texto normalizado contiene `PRIVATE KEY-----` sin distinguir
   mayúsculas, todo el mensaje pasa a `[REDACTADO]`.
3. Sustituir en este orden: URL completas → `[URL]`; correos → `[EMAIL]`;
   rutas → `[RUTA]`; IPv4/IPv6/MAC → `[IP]`; tokens conocidos → `[REDACTADO]`;
   credenciales `Bearer`, `Basic`, `Token`, `Negotiate` → `[REDACTADO]`;
   asignaciones con claves sensibles o identificativas → marcador según clase.
4. Recortar a `max_chars` caracteres Unicode. Si se recorta, se conservan
   `max_chars - 1` caracteres y se añade `.`.

La anonimización siempre precede al recorte: un patrón que solo se reconocería
con la longitud completa se redacta antes de poder quedar truncado. Si
`max_chars = 0`, `sanitize_message` devuelve texto vacío. Un mensaje que tras
normalizar y anonimizar queda vacío se omite como `empty_message`.

### 7.2 Patrones y marcadores

- **URL:** esquema ASCII `[A-Za-z][A-Za-z0-9+.-]*://` y resto hasta espacio,
  comilla, backtick o ángulo; se recorta puntuación final `.,;:!?)]}`. Sustituye
  la URL completa.
- **Correo:** parte local ASCII `[A-Za-z0-9._%+-]` no vacía, sin punto inicial,
  final ni doble, y dominio con al menos un punto, etiquetas alfanuméricas o
  `-` sin guion inicial/final y TLD alfabético de 2 o más caracteres.
- **Rutas:** unidades Windows `C:\`/`C:/`, UNC `\\...`, rutas enraizadas
  `\Users\...`, perfil abreviado `~/...`/`~\...`, rutas absolutas POSIX
  `/...` (sin confundir `10/20`), tokens relativos con `\` (`dominio\usuario`)
  y perfiles relativos `./`, `../`, `Users/`, `home/`. Los segmentos con
  espacios se unen solo si continúan la misma ruta y no comienzan otra ruta.
- **Red:** IPv4 sin ceros iniciales, IPv4:puerto, IPv6 con `::` o siete dos
  puntos, IPv6 con zona `%...` y MAC de seis grupos hexadecimales de dos
  dígitos.
- **Tokens conocidos:** JWT (`eyJ...` con al menos dos puntos y 30 bytes),
  `ghp_`/`gho_`/`ghu_`/`ghs_`/`ghr_` (≥20), `github_pat_` (≥25), `sk-` (≥16),
  `sk_live_`/`sk_test_`/`rk_live_` (≥20), `xoxb-`/`xoxp-`/`xoxa-`/`xoxr-`/
  `xoxs-` (≥16), `glpat-` (≥20), `npm_` (≥20), `AIza` (≥30),
  `AKIA`/`ASIA` (20).
- **Autenticación:** palabras `bearer`, `negotiate`, `basic` o `token` como
  palabra completa seguida de espacio y credencial; se sustituye el esquema y
  la credencial completos. `bearer` y `negotiate` exigen ≥6 caracteres;
  `basic` y `token` ≥8, ASCII, con dígito/símbolo o mezcla de mayúsculas,
  minúsculas y ≥12 caracteres, para reducir falsos positivos en prosa.
- **Asignaciones:** `clave=valor`, `clave: valor`, `clave := valor` y variantes
  entrecomilladas, con separadores opcionales y comillas alrededor de la clave.
  La clave se normaliza (guiones, puntos, `camelCase`, acrónimos y acentos
  españoles). Clases:
  - secretos/cabeceras: contraseña, `passwd`, `pwd`, `passcode`, `passphrase`,
    `pin`, `secret`, `token`, `api_key`/`apikey`, claves de acceso, privadas,
    de cliente, de sesión, `credential`, `connection_string`, `signature`,
    `auth`, `otp`, `cvv`, `authorization`, `proxy_authorization`, `cookie`,
    `set_cookie`; variantes españolas `contrasena`, `contrasenia`, `clave`,
    `secreto`, `credencial`, `sesion_id`, `clave_sesion`, `cadena_conexion`,
    `firma` → `[REDACTADO]`;
  - rutas: `path`, `file`, `filename`, `file_name`, `filepath`, `file_path`,
    `directory`, `dir`, `folder`, `ruta`, `archivo`, `nombre_archivo`,
    `carpeta`, `directorio` → `[RUTA]`;
  - correo: `email`, `e_mail`, `mail`, `email_address`, `correo`,
    `correo_electronico` → `[EMAIL]`;
  - IP: `ip`, `ip_address`, `remote_ip`, `client_ip`, `source_ip`,
    `remote_addr`, `client_addr`, `source_addr`, `peer_addr`, `direccion_ip`,
    `ip_cliente`, `ip_remota` → `[IP]`;
  - identidad: `user`, `username`, `user_name`, `login`, `account`, `owner`,
    `author`, `customer`, `full_name`, `first_name`, `last_name`,
    `display_name`, `host`, `hostname`, `computer`, `machine`, `device`,
    `profile`, identificadores de usuario/cuenta/cliente/empleado y variantes
    españolas (`usuario`, `nombre_usuario`, `cuenta`, `propietario`, `autor`,
    `cliente`, `equipo`, `maquina`, `dispositivo`, `perfil`, etc.) → `[DATO]`.

Los tokens reconocidos se buscan también con prefijos o sufijos con `_`
(`db_password`, `x_api_key`, `refresh_token`) o formas `camelCase`
(`apiKey`, `userName`). Las cabeceras consumen el resto de la línea normalizada
tras los dos puntos; el resto de claves consumen su valor hasta espacio o
separador fuerte (coma, punto y coma, `&`, comillas, ángulos, backtick, `|`,
`#`). Los cierres `]`, `}`, `)` no cortan un valor para impedir que un marcador
entre corchetes deje una cola sin redactar.

### 7.3 Idempotencia y límites de la redacción

Un valor se considera ya anonimizado solo si, tras recortar espacios, es
exactamente uno de los seis marcadores. Un prefijo como
`[REDACTADO]SINTETICO` no es un marcador válido y se vuelve a redactar. Las
salidas de `sanitize_message` son idempotentes: volver a aplicarla no cambia el
texto ni marca `anonymized`. Las etiquetas de evidencia se anonimizan igual y
se acotan a 200 caracteres; `CorrelatedEvidenceEvent.label_truncated` indica si
se recortaron.

La redacción es una salvaguarda por patrones, no una garantía semántica. Puede
fallar ante secretos sin formato conocido, texto libre con datos personales sin
clave asociada, codificaciones (base64, percent-encoding, compresión), idiomas
o nombres de clave no cubiertos, o valores partidos por espacios. No sustituye
la exclusión en origen ni la revisión humana.

## 8. Correlación por `at_ms`

`EvidenceEvent { at_ms, kind, label? }` resume un evento de `trace-evidence`:
`kind` es `marker | action | screenshot | uia | log | other` (por defecto
`other` si se omite en JSON) y `at_ms` es el offset entero no negativo.
`EvidenceEvent` implementa `Serialize`/`Deserialize` para DTO, pero su `Debug`
oculta la etiqueta y `label` es entrada cruda del llamador.

La biblioteca agrupa los eventos por `at_ms` conservando el orden de entrada.
Cada etiqueta se pasa por `sanitize_message(label, 200)` antes de guardarla; si
el resultado es vacío, `label` queda `null` y `label_truncated` es `false`; si
se recorta, `label_truncated = true`. Para cada entrada incluida se buscan los
eventos cuyo `at_ms` coincide exactamente con el suyo y se copian a
`correlated_evidence` (mismo orden de entrada). Si no hay coincidencia, el
vector queda vacío. Los eventos sin ninguna entrada asociada no se emiten.

`EvidenceEventKind::Uia` se serializa como `"uia"`. Las etiquetas son
opcionales y nunca se usan como texto crudo en la salida.

### 8.1 Extensión opcional: proximidad temporal acotada

Con `request.proximity_window = None` (valor por defecto) se aplica únicamente
la sección anterior y la serialización JSON de `LogPreview` es exactamente la
del contrato previo: no aparecen `proximity_window_ms`,
`correlated_evidence_truncated`, `delta_ms`, `match_kind` ni `tie`.

Si se activa una `ProximityWindow` válida:

1. **Prioridad exacta:** si existe al menos un evento con `at_ms` idéntico al
   de la entrada, se emiten solo esos eventos como hasta ahora, con
   `match_kind = "exact"`, `delta_ms = 0` y `tie = false`. No se añaden
   candidatos cercanos ni se aplica el tope de candidatos de proximidad.
2. **Ventana inclusiva:** si no hay coincidencia exacta, se consideran eventos
   con `|delta_ms| <= window_ms`, donde
   `delta_ms = at_ms_entrada - at_ms_evento` es un entero firmado: positivo si
   el evento ocurrió antes que la entrada, negativo si ocurrió después y `0`
   solo en coincidencia exacta.
3. **Múltiples candidatos y empates:** se conservan hasta
   `MAX_PROXIMITY_CANDIDATES_PER_ENTRY = 8` eventos dentro de la ventana,
   ordenados de forma determinista por `(abs(delta_ms), delta_ms, orden de
   entrada)`. Cada uno lleva `match_kind = "proximity"` y su `delta_ms`. Si
   varios candidatos comparten la mínima `abs(delta_ms)`, todos los
   conservados en ese empate llevan `tie = true`. Si había más eventos dentro
   de la ventana que el tope, `LogPreviewEntry.correlated_evidence_truncated`
   es `true`; los descartados no se emiten.
4. **Política efectiva:** `policy.proximity_window_ms` se emite solo cuando la
   opción está activa, con el valor validado.
5. **Privacidad, cotas y semántica:** las etiquetas se anonimizan y acotan
   antes de correlacionar; los eventos fuera de ventana no se emiten ni
   influyen en la salida. Cada consulta usa un `BTreeMap` ordenado por `at_ms`
   y recorre como máximo los candidatos conservados más una comprobación de
   existencia de más candidatos, por lo que el coste por entrada está acotado
   por `log(eventos) + MAX_PROXIMITY_CANDIDATES_PER_ENTRY` y la salida por
   `entradas × 8` candidatos de proximidad. La proximidad es una ayuda de
   revisión: no afirma ni implica causalidad entre el evento y la entrada.

## 9. Esquema de `LogPreview`

Todos los objetos de salida usan `serde` con `deny_unknown_fields`, salvo
`Uncertainty`, que aplana `UncertaintyKind`. Ejemplo real generado por
`examples/synthetic_preview.rs`:

```json
{
  "contract_version": "0.1",
  "session_id": "sesion-sintetica-ejemplo",
  "session": {
    "started_at_utc": "2026-12-28T10:00:00Z",
    "ended_at_utc": "2026-12-28T10:00:05Z",
    "duration_ms": 5000
  },
  "policy": {
    "filters": { "minimum_level": "info" },
    "limits": {
      "max_bytes_per_file": 2097152,
      "max_total_bytes": 8388608,
      "max_line_bytes": 16384,
      "max_entries": 2000,
      "max_sources": 16,
      "max_message_chars": 2000
    }
  },
  "entries": [
    {
      "entry_id": "log-000001",
      "at_ms": 0,
      "timestamp_utc": "2026-12-28T10:00:00Z",
      "timestamp_offset_minutes": 0,
      "level": "info",
      "original_level": "INFO",
      "source_id": "source-01",
      "message": "Inicio de sesion sintetica",
      "anonymized": false,
      "message_truncated": false,
      "correlated_evidence": []
    },
    {
      "entry_id": "log-000002",
      "at_ms": 1250,
      "timestamp_utc": "2026-12-28T10:00:01.250Z",
      "timestamp_offset_minutes": 120,
      "level": "warning",
      "original_level": "WARN",
      "source_id": "source-01",
      "message": "Aviso con password=[REDACTADO]",
      "anonymized": true,
      "message_truncated": false,
      "correlated_evidence": [
        {
          "at_ms": 1250,
          "kind": "action",
          "label": "Accion sintetica usuario=[DATO]"
        }
      ]
    }
  ],
  "sources": [
    {
      "source_id": "source-01",
      "format": "text",
      "status": { "state": "processed", "truncated": false },
      "bytes_read": 180,
      "bytes_processed": 180,
      "entries_included": 2,
      "lines_omitted": 1
    }
  ],
  "omissions": {
    "total": 1,
    "by_reason": [{ "reason": "below_minimum_level", "count": 1 }],
    "details": [
      { "source_id": "source-01", "line": 3, "reason": "below_minimum_level" }
    ],
    "details_truncated": false
  },
  "uncertainties": [],
  "summary": {
    "selected_sources": 1,
    "processed_sources": 1,
    "skipped_sources": 0,
    "truncated_sources": 0,
    "bytes_read": 180,
    "entries_included": 2,
    "lines_omitted": 1,
    "source_omissions": 0,
    "omitted_total": 1,
    "anonymized_entries": 1,
    "correlated_entries": 1,
    "uncertainty_count": 0
  }
}
```

En `CorrelatedEvidenceEvent`, `label` se omite si es `null` y
`label_truncated` se omite si es `false`. Cuando la correlación por proximidad
está activa, cada evento correlacionado incluye además `delta_ms` y
`match_kind` (`"exact"` o `"proximity"`), y `tie: true` solo si pertenece al
empate de mínima distancia; `LogPreviewEntry.correlated_evidence_truncated`
solo se emite si es `true` y `policy.proximity_window_ms` solo si la opción
está activa. Todos esos campos son aditivos, opcionales y tienen valores por
defecto al deserializar; el ejemplo anterior corresponde al modo exacto por
defecto y permanece sin cambios.

### 9.1 Orden y campos

- **Entradas:** ordenadas por `(at_ms, timestamp_nanos, índice de fuente,
  línea física)`. `entry_id = log-000001`, etc., asignado tras ordenar.
- **Fuentes:** en el orden de selección; `source_id = source-01`, etc. El
  resumen incluye también las fuentes omitidas. `SourceStatus` usa
  `{ "state": "processed", "truncated": bool, "unexamined_bytes"?: u64 }` o
  `{ "state": "skipped", "reason": OmissionReason }`. `format` se omite si no
  se reconoció la extensión.
- **Omisiones:** `total` cuenta registros de omisión de línea y de fuente.
  `lines_omitted` por fuente y en `summary` cuenta solo omisiones de línea;
  `source_omissions = total - lines_omitted`. `by_reason` está ordenado por
  declaración del enum. `details` conserva los primeros 512 registros en orden
  de procesamiento (fuentes y líneas); si hay más, `details_truncated = true` y
  los conteos siguen siendo exactos.
- **Incertidumbres:** `Uncertainty` tiene `kind` (etiqueta interna de
  `UncertaintyKind`), campos propios del tipo y `source_id`, `line`,
  `entry_id` opcionales. Orden: truncamientos de fuente en orden de selección;
  incertidumbres por entrada en orden de vista previa —primero
  `submillisecond_timestamp`, luego `level_collapsed`, `unusual_timezone_offset`
  y `message_truncated`—; finalmente las globales
  `total_byte_budget_exhausted`, `max_entries_reached` y
  `omission_details_truncated`.

### 9.2 Motivos de omisión (`OmissionReason`)

`invalid_path`, `non_local_path`, `unsupported_extension`, `duplicate_source`,
`source_limit_reached`, `total_byte_budget_exhausted`, `not_regular_file`,
`symbolic_link`, `unreadable`, `before_session`, `after_session`,
`below_minimum_level`, `line_too_long`, `invalid_utf8`, `unrecognized_format`,
`invalid_json`, `missing_timestamp`, `missing_timezone`, `invalid_timestamp`,
`missing_level`, `unsupported_level`, `missing_message`, `invalid_message`,
`empty_message`, `entry_limit_reached`.

`OmissionDetail` tiene `source_id: String`, `line?: u64` (ausente en omisiones
de fuente) y `reason`. Nunca incluye texto de la línea ni ruta.

### 9.3 Incertidumbre (`UncertaintyKind`)

| `kind` | Campos | Significado |
| --- | --- | --- |
| `source_truncated` | `unexamined_bytes`, `partial_trailing_line_discarded` | Se leyó solo un prefijo de la fuente |
| `total_byte_budget_exhausted` | — | Quedaron fuentes sin abrir por `max_total_bytes` |
| `max_entries_reached` | `max_entries` | Se omitieron entradas válidas por `max_entries` |
| `omission_details_truncated` | `max_details` | Hay más de 512 detalles; los conteos son exactos |
| `submillisecond_timestamp` | — | La fracción se truncó a milisegundos para `at_ms` |
| `level_collapsed` | `original_level`, `normalized_level` | Un alias perdió granularidad al normalizar |
| `unusual_timezone_offset` | `offset_minutes` | Desplazamiento explícito con valor absoluto > 14:00 |
| `message_truncated` | `max_chars` | El mensaje anonimizado se recortó |

Las cuatro últimas llevan `entry_id`, `source_id` y `line` de la entrada
afectada. `source_truncated` lleva `source_id` y no `line`/`entry_id`. Las
globales no llevan referencias.

### 9.4 Resumen (`PreviewSummary`)

`selected_sources`, `processed_sources`, `skipped_sources`,
`truncated_sources`, `bytes_read`, `entries_included`, `lines_omitted`,
`source_omissions`, `omitted_total`, `anonymized_entries`,
`correlated_entries`, `uncertainty_count`. `bytes_read` es la suma de bytes
físicamente leídos; `anonymized_entries` cuenta entradas con
`anonymized = true`; `correlated_entries`, entradas con al menos un evento
correlacionado.

## 10. Errores

`PreviewError` se serializa internamente con etiqueta `code`:

| `code` | Campos | Condición |
| --- | --- | --- |
| `no_sources` | — | Lista de fuentes vacía |
| `invalid_session_id` | — | `session_id` no cumple el formato seguro |
| `invalid_session_window` | `reason` | `SessionWindowError`: `invalid_start`, `invalid_end`, `end_before_start`, `duration_overflow` |
| `invalid_limits` | `field`, `rule` | `field` es un `LimitField`; `rule` es `"must_be_positive"` o `{ "exceeds_hard_maximum": { "hard_max": N } }` |
| `too_many_sources` | `selected`, `hard_max` | Más de 64 fuentes seleccionadas |
| `too_many_evidence_events` | `supplied`, `hard_max` | Más de 10 000 eventos de evidencia |

`LimitField`: `max_bytes_per_file`, `max_total_bytes`, `max_line_bytes`,
`max_entries`, `max_sources`, `max_message_chars`. Ningún error incluye rutas,
identificadores de sesión, etiquetas ni contenido de líneas.

`ProximityWindowError` es un error separado de la construcción de la ventana
opcional y se serializa como `"must_be_positive"` o
`{"exceeds_hard_maximum":{"hard_max_ms":2000}}`; tampoco contiene rutas,
etiquetas ni contenido.

## 11. Límites y trabajo futuro

- El contrato no exporta evidencia ni genera archivos; la vista previa es el
  único artefacto. La exportación posterior debe consumir una `LogPreview`
  aprobada y validar de nuevo con `trace-evidence` (ver
  [`TAURI-INTEGRATION.md`](TAURI-INTEGRATION.md)).
- No hay vigilancia de archivos, rotación, compresión, lectura incremental ni
  red. La lista de fuentes es explícita y se procesa una vez por petición.
- Los metadatos y el contenido pueden cambiar entre la comprobación de enlace,
  la apertura y la lectura; las cotas de bytes se respetan siempre, pero
  `unexamined_bytes` refleja el tamaño observado al abrir.
- La anonimización y el filtrado son heurísticos por patrones; los límites de
  detección se describen en la sección 7.3.
- `LogPreview` implementa `Deserialize` para roundtrip y caché, pero no vuelve
  a validar que un JSON manipulado externamente contenga textos ya anonimizados;
  el consumidor debe tratarlo como dato no confiable si no lo produjo la
  biblioteca.
- La correlación por proximidad está limitada a una ventana máxima de 2 000 ms y
  8 candidatos por entrada; no busca patrones, no infiere causalidad y no
  amplía la ventana de sesión ni la evidencia de entrada.
