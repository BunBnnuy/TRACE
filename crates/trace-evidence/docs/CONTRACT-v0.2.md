# Contrato de evidencia TRACE · interacciones v0.2

## 1. Alcance y compatibilidad

Este documento amplía `trace-evidence` con sesiones manuales de interacción
para Windows. Es una extensión **aditiva**:

- El contrato v0.1 (`docs/CONTRACT-v0.1.md`, `export_json`,
  `export_markdown`, `TraceSession` y sus fixtures) no cambia. La captura
  puntual sigue exportando `contract_version: "0.1"`.
- Las sesiones manuales usan `InteractionSession`, con
  `contract_version: "0.2"`, y se exportan con `export_interaction_json` y
  `export_interaction_markdown`.
- Los objetos v0.2 rechazan campos desconocidos. Una sesión v0.2 no se
  deserializa como v0.1 ni al contrario.

El alcance observado es deliberadamente estrecho: **solo clics izquierdo y
derecho** sobre la ventana objetivo o sus ventanas hijas, con coordenadas
relativas al rectángulo visible del objetivo y offsets monotónicos en
milisegundos. El esquema no contiene campos para teclado, texto,
portapapeles, recorrido del puntero, coordenadas absolutas de pantalla ni
capturas de otras ventanas.

## 2. Sesión

`InteractionSession` contiene:

| Campo | Tipo | Regla |
| --- | --- | --- |
| `contract_version` | string | Exactamente `"0.2"` |
| `session_id` | `Identifier` | Igual que v0.1; coincide con la carpeta del bundle |
| `title` | string | 1..=200 caracteres, una línea, filtrado |
| `captured_at` | `Timestamp` | UTC RFC 3339 canónico |
| `environment` | `WindowsEnvironment` | Igual que v0.1 |
| `application` | `TargetApplication` | Igual que v0.1 |
| `capture_policy` | `CapturePolicy` | Igual que v0.1; `redact_secrets` debe ser `true` |
| `interaction_policy` | `InteractionPolicy` | Política fija de alcance |
| `screenshots` | `Screenshot[]` | Hasta 500; mismo catálogo y rutas relativas que v0.1 |
| `events` | `InteractionTimelineEvent[]` | 1..=10 000; `at_ms` no decreciente |

### 2.1 `interaction_policy`

| Campo | Valor obligatorio |
| --- | --- |
| `buttons` | Exactamente `["left", "right"]` |
| `target_scope` | `"target_and_children"` |
| `relative_coordinates` | `true` |
| `collects_keyboard` | `false` |
| `collects_text` | `false` |
| `collects_clipboard` | `false` |
| `collects_pointer_path` | `false` |

La validación rechaza cualquier otro valor para dejar explícito el límite de
privacidad en la propia evidencia.

## 3. Eventos

Cada `InteractionTimelineEvent` tiene `at_ms` (entero sin signo, offset
monotónico desde el inicio lógico de la sesión) y `event.type`:

- `marker`: `MarkerEvent` de v0.1 (`start`, `checkpoint`, `end`, etc.).
- `screenshot`: `ScreenshotEvent` de v0.1; cada captura del catálogo puede
  referenciarse como máximo una vez en la línea temporal v0.2.
- `click`: clic observado.

### 3.1 `click`

```json
{
  "type": "click",
  "button": "left",
  "x": 120,
  "y": 80,
  "target_width": 516,
  "target_height": 338,
  "hit": "child",
  "before_screenshot_id": "captura-01",
  "after_capture": {
    "status": "linked",
    "screenshot_id": "captura-02",
    "captured_at_ms": 1720
  }
}
```

- `button`: `left` o `right`.
- `x`, `y`: coordenadas relativas en píxeles al borde izquierdo/superior del
  rectángulo visible del objetivo en el momento del clic. Deben cumplir
  `x < target_width` y `y < target_height`.
- `target_width`, `target_height`: dimensiones visibles del objetivo en el
  clic (1..=32 768).
- `hit`: `target` si el clic cayó en la ventana seleccionada o `child` si cayó
  en una ventana hija suya.
- `before_screenshot_id` (opcional): última captura confirmada anterior o
  simultánea en la línea temporal. Si existe, debe estar en el catálogo y tener
  su evento `screenshot` con `at_ms <= click.at_ms`.
- `after_capture`: objeto con `status` y, solo cuando `status` es `linked`,
  `screenshot_id` y `captured_at_ms`.

Estados de `after_capture.status`:

| Estado | Significado |
| --- | --- |
| `linked` | Captura tomada y vinculada; `captured_at_ms > click.at_ms`, coincide con el evento `screenshot` referenciado y sus dimensiones coinciden con las del clic |
| `ambiguous_overlap` | Otro clic llegó antes de capturar; el estado ya no es atribuible a un solo clic |
| `paused` | La sesión se pausó antes de completar la captura |
| `window_changed` | Cambió la geometría, el foco o la visibilidad del objetivo, o se movió/redimensionó durante la captura |
| `capture_failed` | La captura dirigida falló o devolvió una imagen inválida |
| `stopped` | La sesión se detuvo antes de completar la captura |
| `target_closed` | El objetivo o su aplicación se cerraron antes de la captura |
| `limit_reached` | Se alcanzó el límite de capturas o eventos |

Para cualquier estado distinto de `linked`, `screenshot_id` y `captured_at_ms`
deben estar ausentes. Así una captura dudosa nunca se presenta como
posterior a un clic concreto.

## 4. Exportación

- `export_interaction_json`: valida, serializa con `serde_json` pretty (2
  espacios) y añade un salto de línea final.
- `export_interaction_markdown`: valida y genera Markdown determinista con
  resumen, alcance, referencias PNG y línea temporal. Los textos libres se
  escapan y las imágenes se referencian con su ruta relativa validada.
- `InteractionSession::sanitized` aplica `filter_text` a título, entorno,
  aplicación, captions y etiquetas de marcador. Las exportaciones fallan de
  forma cerrada si queda un posible secreto sin redactar.

## 5. Límites

- El contrato describe evidencia; no captura ventanas, no instala hooks y no
  verifica que los PNG existan o coincidan con su SHA-256. Esas garantías son
  responsabilidad del capturador (`src-tauri`).
- La validez temporal de los offsets depende de que el capturador use un reloj
  monotónico. El contrato comprueba orden no decreciente y relaciones
  `before <= clic < after`, no la fuente del reloj.
- Las coordenadas son relativas a la ventana; no permiten reconstruir la
  posición del escritorio ni de otras ventanas.
- La redacción por patrones es heurística y no sustituye excluir secretos en
  origen.
- El contrato no representa teclado, texto, portapapeles, arrastres, rueda,
  doble clic, botones adicionales, movimientos del puntero, ventanas ajenas ni
  diálogos emergentes que no sean hijos del objetivo.
