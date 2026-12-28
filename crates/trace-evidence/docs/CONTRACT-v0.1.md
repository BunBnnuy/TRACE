# Contrato de evidencia TRACE · versión 0.1

## 1. Alcance

Este documento norma el modelo de datos y las exportaciones del crate
`trace-evidence` para una sesión de QA en Windows dentro de **TRACE Test
Reproduction & AI Capture Engine**.

El crate:

- Representa una sesión con contexto Windows, política de captura, catálogo
  de capturas PNG, línea temporal de eventos y resultado esperado/observado.
- Valida el modelo completo mediante `TraceSession::validate`.
- Exporta JSON legible y Markdown deterministas mediante `export_json` y
  `export_markdown`.
- No depende de JUMP, no usa `unsafe`, no accede al sistema de archivos y no
  captura por sí mismo ventanas, UIA, logs ni imágenes.

Un **bundle de evidencia** se compone de `session.json`, `session.md` y los PNG
referenciados. Todas las rutas de imágenes son relativas a la raíz del bundle.

```text
<bundle>/
  session.json
  session.md
  screenshots/
    01-nota-inicial.png
    02-tras-anadir.png
```

El crate no crea los PNG ni comprueba que existan, que sus dimensiones reales
coincidan con las declaradas o que su SHA-256 sea correcto. Esas comprobaciones
corresponden al capturador o al consumidor del bundle.

## 2. Principios normativos

1. **Fallo cerrado:** toda exportación valida primero; si algo no cumple, no
   devuelve una salida parcial.
2. **Sin secretos:** no se capturan entradas crudas, valores de controles,
   credenciales ni secretos. La redacción por patrones es una segunda barrera,
   no una autorización para capturar datos sensibles.
3. **Rutas relativas seguras:** una captura solo puede referenciarse con
   `RelativePngPath`; no se admiten rutas absolutas, unidades, UNC, ADS,
   traversal ni nombres reservados de Windows.
4. **Tiempo relativo:** `at_ms` es un offset entero no negativo en
   milisegundos desde el inicio de la sesión, no un reloj de pared. Los eventos
   van ordenados de forma no decreciente.
5. **Trazabilidad acotada:** los textos y colecciones tienen límites
   explícitos para que la evidencia sea apta como contexto de IA.
6. **Determinismo:** mismas entradas validadas producen los mismos bytes de
   JSON y Markdown, con salto de línea final.

## 3. Esquema JSON de sesión

Todos los objetos rechazan campos desconocidos. Los campos opcionales con
valor `None` se omiten en JSON (no se emiten como `null`).

| Campo | Tipo | Obligatorio | Regla |
| --- | --- | --- | --- |
| `contract_version` | string | sí | Exactamente `"0.1"` |
| `session_id` | string | sí | `Identifier` |
| `title` | string | sí | 1..=200 caracteres, una línea, filtrado |
| `captured_at` | string | sí | UTC RFC 3339 canónico (`...Z`, año de 4 dígitos, segundos `00..=59`, fracción opcional de 1..9 dígitos) |
| `environment` | objeto | sí | Contexto Windows |
| `application` | objeto | sí | Aplicación observada |
| `capture_policy` | objeto | sí | Política de captura |
| `outcome` | objeto | no | Esperado, observado y veredicto |
| `screenshots` | array | sí | Hasta 500 capturas; puede estar vacío |
| `events` | array | sí | 1..=10 000 eventos; `at_ms` no decreciente |

### 3.1 `Identifier`

- 1..=64 caracteres ASCII.
- Empieza por letra o dígito.
- Resto: letras, dígitos, `.`, `_` o `-`.
- No puede contener un patrón detectado como secreto.

Se usa en `session_id`, `screenshots[].id`,
`events[].event.screenshot_id`, `uia.focused_node_id`, `uia.nodes[].id`,
`uia.nodes[].parent_id` y `log.source`.

### 3.2 `environment`

| Campo | Tipo | Obligatorio | Regla |
| --- | --- | --- | --- |
| `os_version` | string | sí | 1..=240 caracteres, una línea, filtrado |
| `os_build` | string | no | 1..=240 caracteres, una línea, filtrado |
| `locale` | string | no | 1..=240 caracteres, una línea, filtrado |
| `display_scale_percent` | entero | no | 25..=500 |

No se incluyen nombre de usuario, nombre de host, dominio, SID ni rutas de
perfil.

### 3.3 `application`

| Campo | Tipo | Obligatorio | Regla |
| --- | --- | --- | --- |
| `name` | string | sí | 1..=240 caracteres, una línea, filtrado |
| `version` | string | no | 1..=240 caracteres, una línea, filtrado |
| `executable` | string | no | Nombre de archivo, nunca ruta |

`executable` solo admite ASCII `[A-Za-z0-9._-]`, no puede empezar ni terminar
en `.` ni contener `..`. Se rechazan `\`, `/`, `:` y espacios, por lo que no
puede filtrar una ruta local.

### 3.4 `capture_policy`

| Campo | Tipo | Obligatorio | Regla |
| --- | --- | --- | --- |
| `minimum_log_level` | string | sí | `debug`, `info`, `warning` o `error` |
| `max_uia_nodes` | entero | sí | 1..=500 |
| `redact_secrets` | booleano | sí | Debe ser `true` |

Un evento `log` con nivel inferior a `minimum_log_level` invalida la sesión
(`LogBelowPolicy`). `max_uia_nodes` limita cada instantánea UIA.

### 3.5 `outcome` (esperado/observado)

| Campo | Tipo | Obligatorio | Regla |
| --- | --- | --- | --- |
| `verdict` | string | sí | `pass`, `fail`, `blocked` o `inconclusive` |
| `expected` | string | sí | 1..=4000 caracteres multilínea, filtrado |
| `observed` | string | sí | 1..=4000 caracteres multilínea, filtrado |
| `notes` | string | no | 1..=4000 caracteres multilínea, filtrado |

En textos multilínea se permiten `\n`, `\r` y `\t`; el resto de caracteres de
control se rechaza. La evaluación es una síntesis de sesión, no un evento
temporal independiente.

### 3.6 `screenshots[]`

| Campo | Tipo | Obligatorio | Regla |
| --- | --- | --- | --- |
| `id` | string | sí | `Identifier` único en el catálogo |
| `path` | string | sí | `RelativePngPath` |
| `caption` | string | no | 1..=400 caracteres, una línea, filtrado |
| `width` | entero | no | 1..=32 768; requiere `height` |
| `height` | entero | no | 1..=32 768; requiere `width` |
| `sha256` | string | no | 64 dígitos hexadecimales en minúscula |

Puede haber capturas sin evento que las referencie; se listan igualmente en el
Markdown. Un mismo `screenshot_id` puede referenciarse en varios eventos de
captura. Un evento `screenshot` que referencia un `id` inexistente invalida la
sesión.

## 4. Línea temporal

Cada elemento de `events` tiene la forma:

```json
{
  "at_ms": 600,
  "event": { "type": "screenshot", "screenshot_id": "shot-001" }
}
```

- `at_ms`: entero sin signo, offset en milisegundos desde el inicio lógico de
  la sesión. Debe ser no decreciente; dos eventos pueden compartir `at_ms`.
- `event.type`: `marker`, `action`, `screenshot`, `uia` o `log`.

### 4.1 `marker`

```json
{ "type": "marker", "kind": "step", "label": "Paso 1: pulsar el botón" }
```

- `kind`: `start`, `step`, `checkpoint`, `anomaly` o `end`.
- `label`: 1..=400 caracteres, una línea, filtrado.

### 4.2 `action`

```json
{ "type": "action", "kind": "click", "summary": "Pulsar el botón Guardar" }
```

- `kind`: `launch`, `focus`, `click`, `double_click`, `right_click`,
  `type_text`, `press_key`, `select`, `invoke`, `wait` o `custom`.
- `summary`: 1..=400 caracteres, una línea, filtrado.
- No existe campo para el texto escrito, la tecla pulsada, el portapapeles ni
  coordenadas crudas. Para `type_text` o `press_key`, el resumen debe describir
  la acción sin revelar el valor.

### 4.3 `screenshot`

```json
{ "type": "screenshot", "screenshot_id": "shot-001" }
```

Referencia un `id` existente de `screenshots`. El PNG se referencia por ruta
relativa, nunca se incrusta en el JSON.

### 4.4 `uia`

```json
{
  "type": "uia",
  "window_title": "Contoso Notas — Nota de prueba",
  "focused_node_id": "n3",
  "nodes": []
}
```

- `window_title`: opcional, 1..=400 caracteres, una línea, filtrado.
- `focused_node_id`: opcional; si existe, debe existir en `nodes`.
- `nodes`: 1..=`min(capture_policy.max_uia_nodes, 500)` nodos.
- Los `id` de nodo son únicos dentro de la instantánea.
- Cada `parent_id` debe existir en `nodes`; la relación padre-hijo debe ser
  acíclica (también se rechaza que un nodo sea su propio padre).

Campos de `uia.nodes[]`:

| Campo | Tipo | Obligatorio | Regla |
| --- | --- | --- | --- |
| `id` | string | sí | `Identifier` local único |
| `parent_id` | string | no | `Identifier` existente en la instantánea |
| `control_type` | string | sí | 1..=240 caracteres, una línea, filtrado |
| `name` | string | no | 1..=240 caracteres, una línea, filtrado |
| `automation_id` | string | no | 1..=240 caracteres, una línea, filtrado |
| `class_name` | string | no | 1..=240 caracteres, una línea, filtrado |
| `bounds` | objeto | no | `left`/`top` enteros con signo; `width`/`height` en 1..=100 000 |
| `state` | objeto | sí | Estado booleano filtrado |
| `patterns` | array | no | Hasta 16 patrones; cada uno 1..=240 caracteres, una línea, filtrado |

`state` contiene `enabled` (obligatorio) y, con valor por defecto `false`,
`focused`, `selected`, `offscreen` y `read_only`. `expanded` y `checked` son
opcionales.

**Lista blanca UIA:** solo se admiten los atributos anteriores. El contrato no
tiene campos para `Value`, valores de contraseña, `HelpText`, `ItemStatus`,
propiedades dinámicas, IDs de runtime, claves de acceso ni volcados completos
de propiedades. El capturador debe excluirlos antes de construir el modelo; no
basta con confiar en que no aparezcan en la lista.

### 4.5 `log`

```json
{
  "type": "log",
  "level": "warning",
  "source": "contoso.sync",
  "message": "Sincronización diferida; se reintentará."
}
```

- `level`: `debug`, `info`, `warning` o `error`, siempre `>=`
  `capture_policy.minimum_log_level`.
- `source`: `Identifier` (origen lógico, sin rutas ni usuario).
- `message`: 1..=2000 caracteres multilínea, filtrado y redactado.

Para construir un log desde texto crudo debe usarse `LogEvent::filtered`, que
aplica `filter_text`: redacta primero y luego recorta a 2000 caracteres con
`…` si hace falta. Un mensaje vacío o con patrón sensible sin redactar falla.

## 5. Referencias PNG relativas

`RelativePngPath` es la única representación de una ruta a PNG. Reglas:

- No vacía, solo ASCII, máximo 240 caracteres y 16 segmentos separados por `/`.
- Sin `/` inicial, sin `//`, sin `\` y sin `:` (rechaza rutas absolutas,
  unidades `C:`, UNC, dispositivos y flujos alternativos ADS).
- Cada segmento:
  - 1..=80 caracteres;
  - empieza por letra o dígito ASCII;
  - resto: `[A-Za-z0-9._-]`;
  - no empieza ni termina por `.`;
  - no es `.` ni `..`;
  - su parte anterior al primer `.` no es un nombre reservado de Windows
    (`CON`, `PRN`, `AUX`, `NUL`, `COM1`..`COM9`, `LPT1`..`LPT9`, sin distinguir
    mayúsculas).
- El último segmento termina exactamente en `.png` minúscula.
- El valor completo no puede contener un patrón detectado como secreto.

Ejemplos válidos: `screenshots/01-nota-inicial.png`,
`evidencia/win11/paso-03.png`.

Ejemplos rechazados: `C:\capturas\a.png`, `/tmp/a.png`, `../a.png`,
`capturas/../../a.png`, `screenshots//a.png`, `screenshots/a.PNG`,
`//servidor/share/a.png`, `CON.png`, `screenshots/a.png:stream`,
`%2e%2e/a.png`, `screenshots/a b.png`.

La ruta se interpreta respecto de la raíz del bundle. En Markdown se enlaza
sin reescribirla; por ello `session.md` debe publicarse en esa misma raíz.

## 6. Filtrado de secretos y texto

### 6.1 API

- `redact_sensitive(&str) -> String`: sustituye patrones sensibles por
  `[REDACTADO]`.
- `has_sensitive_content(&str) -> bool`: indica si `redact_sensitive`
  modificaría el texto.
- `filter_text(&str, max_chars) -> String`: redacta, trunca por caracteres
  Unicode y, si recorta, termina con `…`.
- `TraceSession::sanitized(&self) -> TraceSession`: clona la sesión y aplica
  `filter_text` a todos los campos de texto libre, sin tocar IDs, rutas,
  timestamps ni estructura. El resultado debe validarse antes de exportar.
- `LogEvent::filtered`: constructor de logs con `filter_text` y validación.

La validación de todo texto libre rechaza el valor si
`has_sensitive_content` es verdadero. Los exportadores llaman a `validate`, de
modo que un secreto detectado nunca se emite: la exportación falla cerrada con
`InvalidText { reason: "posible secreto sin redactar" }`.

### 6.2 Patrones cubiertos

La redacción es idempotente sobre sus salidas y cubre, como salvaguarda:

- Bloques PEM con marca de clave privada: el texto completo pasa a
  `[REDACTADO]`.
- Nombres de usuario en perfiles Windows (`\Users\<usuario>` o
  `/Users/<usuario>`): se conserva la estructura de ruta y se redacta el
  segmento de usuario.
- Credenciales embebidas en URL con esquema (`esquema://usuario:clave@host`).
- Tokens con forma de JWT (tres o más segmentos separados por puntos, inicio
  característico y longitud mínima).
- Prefijos conocidos de tokens de proveedores habituales con longitud mínima.
- Asignaciones y campos con claves sensibles (contraseña, clave, secreto,
  token, autorización, cookie, sesión, credencial, cadena de conexión, PIN,
  OTP, CVV, firma) en texto, JSON, query strings y cabeceras. Los esquemas de
  autenticación habituales (`Bearer`, `Basic`, `Token`, `Negotiate`) se
  redactan completos.
- Valores que ya son `[REDACTADO]` se conservan sin cambios.

### 6.3 Límites de la redacción

La detección es heurística y **no exhaustiva**. No reconoce por sí sola
secretos arbitrarios de alta entropía, texto cifrado, codificaciones
personalizadas, secretos troceados entre campos, información sensible que no
siga los patrones anteriores ni contenido de imágenes. Tampoco vuelve seguro
un dato que nunca debió capturarse.

Por tanto, la regla de captura prevalece: excluir en origen contraseñas,
tokens, cookies, cabeceras de autorización, valores de campos, portapapeles,
datos personales innecesarios y cualquier entrada cruda del usuario. Los
patrones de ejemplo no deben usarse con secretos reales.

Los errores de validación no incluyen el valor del texto ni la ruta original;
solo nombre de campo, regla estática, índices y longitudes.

## 7. Límites cuantitativos

| Constante | Valor | Uso |
| --- | ---: | --- |
| `MAX_IDENTIFIER_CHARS` | 64 | Identificadores |
| `MAX_TITLE_CHARS` | 200 | Título de sesión |
| `MAX_FIELD_CHARS` | 240 | Entorno, aplicación y campos UIA |
| `MAX_LABEL_CHARS` | 400 | Marcadores, acciones, captions y títulos UIA |
| `MAX_LOG_MESSAGE_CHARS` | 2000 | Mensaje de log |
| `MAX_LONG_TEXT_CHARS` | 4000 | Esperado, observado, notas |
| `MAX_EVENTS` | 10 000 | Eventos por sesión |
| `MAX_SCREENSHOTS` | 500 | Capturas por sesión |
| `MAX_UIA_NODES` | 500 | Nodos por instantánea (en conjunto con la política) |
| `MAX_PATTERNS_PER_NODE` | 16 | Patrones UIA por nodo |
| `MAX_IMAGE_DIMENSION` | 32 768 | Ancho/alto declarado de PNG |
| `MAX_UIA_EXTENT` | 100 000 | Ancho/alto de bounds UIA |
| `MAX_RELATIVE_PNG_PATH_CHARS` | 240 | Ruta PNG completa |
| `MAX_PNG_PATH_SEGMENTS` | 16 | Segmentos de ruta PNG |
| `MAX_PNG_SEGMENT_CHARS` | 80 | Segmento de ruta PNG |

Los límites se cuentan en caracteres Unicode (`chars`), no en bytes, salvo las
restricciones ASCII expresas.

## 8. Exportación JSON

`export_json` / `TraceSession::to_json`:

1. Ejecuta `validate`.
2. Serializa con `serde_json::to_string_pretty` (indentación de 2 espacios).
3. Añade un salto de línea final.

La salida es UTF-8, con el orden de campos estable del modelo, etiquetas de
enum en `snake_case` y `event.type` como discriminante. Ante un error de
validación no se devuelve cadena alguna.

## 9. Exportación Markdown

`export_markdown` / `TraceSession::to_markdown`:

1. Ejecuta `validate`.
2. Renderiza de forma determinista con salto de línea final.

Estructura:

- Cabecera `# TRACE · Sesión QA \`<session_id>\`` y sección `## Resumen`.
- `## Resultado esperado y observado` con bloques de código, o una línea
  indicando que no se registró evaluación.
- `## Referencias PNG` con ID, ruta relativa, dimensiones, SHA-256 y caption.
- `## Línea temporal` con un apartado por evento precedido por el offset
  `HH:MM:SS.mmm`.
- Marcadores, acciones y logs se muestran con etiquetas fijas y contenido
  escapado o cercado.
- Las capturas se insertan como `![texto alternativo](ruta-relativa.png)` sin
  modificar la ruta validada.
- Las instantáneas UIA se muestran como árbol indentado según `parent_id`; el
  foco se marca con `**foco**`.

Defensas de renderizado:

- Los textos en línea escapan puntuación Markdown/HTML relevante (`\\`,
  backticks, `*`, `_`, `<`, `>`, `[`, `]`, `#`, `-`, `.`, `!`, etc.) y no
  contienen saltos de línea porque la validación los prohíbe en campos de una
  línea.
- Los bloques multilínea (esperado, observado, notas y logs) se cercan con una
  valla de backticks de longitud `max(3, racha_máxima + 1)`, por lo que su
  contenido no puede cerrar el bloque.
- IDs, rutas, hashes, timestamps y tokens de enum usados dentro de code spans
  tienen alfabetos restringidos que excluyen backticks.
- Las rutas de imagen solo contienen `[A-Za-z0-9._/-]`, sin espacios,
  paréntesis ni esquemas.

Estas medidas protegen la estructura CommonMark/GFM básica; no equivalen a un
sanitizador HTML de un renderizador concreto ni a una firma criptográfica.

## 10. Ejemplo sintético

- `examples/synthetic_session.rs` construye una sesión ficticia de Contoso
  Notas, con dos capturas referenciadas, dos instantáneas UIA, logs filtrados,
  marcadores y un resultado `fail`.
- `examples/synthetic/session.json` y `examples/synthetic/session.md` son las
  salidas sintéticas de referencia.
- Los PNG referenciados no se incluyen; las rutas son ficticias.
- El ejemplo no usa secretos reales; el único dato de credencial es el
  marcador `[REDACTADO]`.

## 11. Límites y evolución

- Contrato cerrado a la versión `0.1`: no hay migración automática desde
  versiones futuras y los campos desconocidos se rechazan.
- No se valida disponibilidad, integridad ni autenticidad de los PNG.
- No se verifica la fuente de `captured_at`, `at_ms` ni la precisión del reloj;
  el capturador debe usar una base monotónica y offsets coherentes.
- No hay captura activa de Windows, UIA ni logs dentro de este crate.
- La redacción por patrones no es una garantía criptográfica ni un DLP.
- Un cambio incompatible de esquema, límites o semántica requiere una nueva
  versión del contrato.
