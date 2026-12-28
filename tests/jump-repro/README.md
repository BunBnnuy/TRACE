# Caso reproducible TRACE + `trace-mcp` + JUMP

Material aislado en `tests/jump-repro/` para una futura prueba conjunta en
Windows. Incluye una app WinForms sintética, un defecto determinista provocado
solo por clics, un modo corregido, verificación objetiva sin IA, consulta al
servidor real `trace-mcp` y una plantilla de ejecución JUMP basada únicamente
en capacidades documentadas.

La preparación de este directorio **no** lanzó la app, no abrió ventanas, no
instaló ganchos, no controló el escritorio, no ejecutó JUMP, no ejecutó modelos
y no modificó configuración MCP. Lo verificado y lo pendiente se registra en
[`logs/jump-repro.md`](../../logs/jump-repro.md).

## Archivos

| Archivo | Uso |
| --- | --- |
| `synthetic-state.cs` | Estado puro, contrato de nombres/IDs, parser de argumentos, JSON y escritura atómica. Sin WinForms. |
| `synthetic-app.cs` | App WinForms sintética; solo presentación y eventos de clic. |
| `state-tests.cs` | Pruebas offline del estado puro y emisor de artefactos JSON. |
| `verify-result.ps1` | Verificador independiente del resultado JSON de la app. |
| `run-offline.ps1` | Compila la app y ejecuta las pruebas de estado sin lanzar GUI. |
| `verify-trace-mcp.ps1` | Genera un paquete sintético con `trace-incident` y verifica `trace-mcp` real por stdio. |
| `query-trace-mcp.ps1` | Cliente stdio mínimo para consultar un paquete con el `trace-mcp` real. |
| `jump-ejecucion.js` | Plantilla para una llamada `execute` de JUMP; no se ejecutó en la preparación offline inicial. |
| `fixture-gen/` | Generador Rust offline del paquete sintético usado por `verify-trace-mcp.ps1`. |

## 1. Escenario sintético

Ventana: título fijo `TRACE-JUMP-REPRO-SOLICITUD`, ejecutable
`TraceJumpReproSynthetic.exe`. El título no cambia entre modos ni entre
ejecuciones.

Modos:

- `--mode buggy` (por defecto): modo con el defecto intencional.
- `--mode fixed`: modo corregido.
- `--result <ruta>`: archivo JSON que la app escribe únicamente al pulsar
  **Registrar comprobación**. Si se omite, la app solo muestra el estado en
  pantalla.

### Controles interactivos estables

Todos los controles interactivos tienen `Control.Name` (AutomationId) y
`AccessibleName` (nombre UIA) fijos. Los textos de estado son etiquetas de
lectura que sí cambian.

| Nombre visible / accesible | AutomationId | Tipo UIA | Estado inicial |
| --- | --- | --- | --- |
| `Revisar dirección` | `TraceJump.ReviewAddress` | `CheckBox` | Sin marcar |
| `Aceptar condiciones` | `TraceJump.AcceptTerms` | `CheckBox` | Sin marcar |
| `Adjuntar comprobante` | `TraceJump.AttachReceipt` | `CheckBox` | Sin marcar |
| `Confirmar envío` | `TraceJump.Confirm` | `Button` | Deshabilitado |
| `Registrar comprobación` | `TraceJump.RecordCheck` | `Button` | Habilitado |
| `Cerrar ventana` | `TraceJump.Close` | `Button` | Habilitado |

Etiquetas de estado con AutomationId fijo y texto variable:
`TraceJump.Mode`, `TraceJump.RequirementsMet`, `TraceJump.ConfirmState`,
`TraceJump.LastAction`, `TraceJump.CheckStatus`.

### Defecto determinista y modo corregido

La acción `Confirmar envío` debe estar habilitada exactamente cuando los tres
requisitos están marcados.

- En `buggy`, el manejador de `Aceptar condiciones` no recalcula el botón de
  confirmación. Los manejadores de las otras dos casillas sí lo recalculan.
- En `fixed`, los tres manejadores recalculan el botón.

Por eso el orden importa y el defecto es determinista:

1. Clic en `Adjuntar comprobante`.
2. Clic en `Revisar dirección`.
3. Clic en `Aceptar condiciones`.
4. Clic en `Registrar comprobación`.

Tras el paso 3 los tres requisitos están marcados:

- `buggy`: `Confirmar envío` sigue **deshabilitado**.
- `fixed`: `Confirmar envío` queda **habilitado**.

En `buggy`, si `Aceptar condiciones` no es el último requisito marcado, otro
manejador sí refresca el botón. La secuencia anterior, terminando en
`Aceptar condiciones`, es la reproducción canónica. Todo el caso usa solo clics
izquierdos; no hay teclado, texto, portapapeles, red, logs ni datos reales.

### Resultado JSON objetivo

La app genera este documento determinista (sin timestamps) al pulsar
`Registrar comprobación`:

```json
{
  "schema": "trace-jump-repro-result",
  "schema_version": 1,
  "mode": "buggy",
  "window_title": "TRACE-JUMP-REPRO-SOLICITUD",
  "clicked_controls": [
    "TraceJump.AttachReceipt",
    "TraceJump.ReviewAddress",
    "TraceJump.AcceptTerms",
    "TraceJump.RecordCheck"
  ],
  "requirements": {
    "address_reviewed": true,
    "terms_accepted": true,
    "receipt_attached": true
  },
  "requirements_met": true,
  "confirm_enabled": false,
  "confirmed": false,
  "confirm_count": 0
}
```

En `fixed`, el mismo JSON cambia `mode` a `"fixed"` y `confirm_enabled` a
`true`. `verify-result.ps1` exige todas las propiedades exactas, la secuencia
exacta de cuatro IDs y el valor esperado de `confirm_enabled` según el modo.

## 2. Automatización offline sin ventanas

Desde la raíz del repositorio:

```powershell
powershell.exe -NoProfile -ExecutionPolicy Bypass -File tests\jump-repro\run-offline.ps1
```

El script:

1. Analiza la sintaxis de los `.ps1` de este directorio.
2. Compila la app WinForms con `csc.exe` de .NET Framework 4.x en un directorio
   temporal y **no la ejecuta**.
3. Compila y ejecuta las pruebas de estado puro, sin cargar WinForms.
4. Genera artefactos `buggy`/`fixed` y prueba el verificador con casos
   positivos, negativos y de artefacto ausente.

Para dejar una copia compilada de la app destinada a una prueba manual/JUMP
posterior, sin ejecutarla:

```powershell
powershell.exe -NoProfile -ExecutionPolicy Bypass -File tests\jump-repro\run-offline.ps1 `
  -AppOutputDirectory C:\trace-jump-repro\run-01\bin
```

Verificación adicional del servidor real `trace-mcp` (solo procesos de consola,
sin GUI ni escritorio, con target de Cargo temporal):

```powershell
powershell.exe -NoProfile -ExecutionPolicy Bypass -File tests\jump-repro\verify-trace-mcp.ps1
```

Este segundo script compila `fixture-gen` con `--offline --locked`, exporta un
paquete real con `trace-incident`, arranca `trace-mcp.exe` por stdio con las
cinco imágenes autorizadas y comprueba las respuestas de `trace_summary`,
`trace_steps`, `trace_reproduction_plan` y `trace_evidence`.

## 3. Preparación de la corrida conjunta futura

Requisitos:

- Windows 10/11 x64 con sesión interactiva para la parte TRACE/JUMP.
- `trace.exe` empaquetado de TRACE (por ejemplo
  `src-tauri\target\release\trace.exe`; si no existe, compilar la app con los
  comandos habituales del repositorio).
- `trace-mcp.exe` compilado, por ejemplo:
  `cargo build --manifest-path crates\trace-mcp\Cargo.toml --offline`.
- Un cliente/agente con JUMP disponible y una política de lanzamiento confiable
  que permita las operaciones necesarias. El perfil por defecto `observe` de
  JUMP no permite `launch`, `focus` ni `uia.click`; un `permission_denied` por
  política es una limitación de entorno (inconcluso), no un fallo del caso.
  La configuración de JUMP y MCP no se toca en esta preparación.

Preparar directorios y compilar la app:

```powershell
$run = 'C:\trace-jump-repro\run-01'
New-Item -ItemType Directory -Force `
  "$run\bin", "$run\results", "$run\trace-captures", "$run\incident" | Out-Null

powershell.exe -NoProfile -ExecutionPolicy Bypass -File tests\jump-repro\run-offline.ps1 `
  -AppOutputDirectory "$run\bin"
```

### 3.1 Captura manual en TRACE (modo `buggy`)

Lanzar la app sintética en modo defectuoso con el archivo de resultado:

```powershell
Start-Process "$run\bin\TraceJumpReproSynthetic.exe" -ArgumentList @(
  '--mode', 'buggy', '--result', "$run\results\buggy.json"
)
```

En TRACE:

1. Abrir la vista **Nueva sesión**. En **Ventanas abiertas**, localizar la fila
   de `TRACE-JUMP-REPRO-SOLICITUD` / `TraceJumpReproSynthetic.exe` y
   seleccionarla. La ventana no debe estar minimizada.
2. En **Sesión manual**, pulsar **Elegir carpeta** y elegir
   `$run\trace-captures`. Marcar la casilla
   **UI Automation (opcional, opt-in)**. Es imprescindible para obtener el
   contrato v0.3 con AutomationId, tipo, nombre y estado del control.
3. Pulsar **Iniciar sesión manual**. Confirmar estado **Grabando**, objetivo
   correcto y que la sesión registra UIA.
4. Activar la ventana sintética y hacer estos cuatro clics izquierdos, con al
   menos ~0,8 s entre clics (TRACE programa la captura posterior a 300 ms; si
   se encadenan demasiado rápido puede quedar `ambiguous_overlap`):
   1. `Adjuntar comprobante`
   2. `Revisar dirección`
   3. `Aceptar condiciones` — observar que `Confirmar envío` sigue deshabilitado
   4. `Registrar comprobación` — la etiqueta de estado debe indicar que la
      comprobación quedó registrada y debe existir `$run\results\buggy.json`
5. Sin hacer más clics en la ventana sintética, volver a TRACE y pulsar
   **Detener**. La interfaz debe mostrar **4 clics** y UIA con las 4
   observaciones capturadas (0 degradadas). En una captura limpia hay 5 PNG
   vinculados: inicial + uno posterior a cada clic.
6. Pulsar **Exportar evidencia**. Debe aparecer **Evidencia exportada** y una
   carpeta `TRACE-...` nueva dentro de `$run\trace-captures` con `session.json`,
   `session.md` y `screenshots/`. Pulsar **Revisar evidencia exportada**.
7. En **Revisión de sesión**, rellenar:
   - **Resultado esperado**: `Tras Adjuntar comprobante, Revisar direccion y Aceptar condiciones, Confirmar envio debe quedar habilitado.`
   - **Resultado observado**: `Tras la secuencia, las tres casillas estan marcadas pero Confirmar envio sigue deshabilitado en modo buggy.`
8. En la **Línea temporal**, seleccionar el clic cuyo evento UIA asociado
   muestra `CheckBox · «Aceptar condiciones»` (con AutomationId
   `TraceJump.AcceptTerms`). Es el tercer clic: en la línea temporal limpia de
   15 eventos es el evento #9, `step-000009` en el paquete. En **Marca de bug**,
   pulsar **Marcar como bug** y, si se desea, escribir una nota como
   `Confirmar envio sigue deshabilitado tras Aceptar condiciones.`.
9. Pulsar **Guardar revisión** y esperar **Revisión guardada**. Sin guardar,
   la exportación de incidente queda bloqueada.

Antes de continuar, comprobar objetivamente el resultado de la app:

```powershell
powershell.exe -NoProfile -ExecutionPolicy Bypass -File tests\jump-repro\verify-result.ps1 `
  -ResultPath "$run\results\buggy.json" -Mode buggy
# Salida esperada: [EXITO] ... codigo 0
```

Después de detener la sesión, cerrar la instancia sintética usada para grabar
(por ejemplo, con su botón `Cerrar ventana`) para que no quede una ventana con
el mismo título antes de la ejecución JUMP.

### 3.2 Exportación del incidente desde TRACE

En la misma vista de revisión, con la revisión ya guardada:

1. En **Exportar incidente** → **Capturas PNG · selección explícita**, pulsar
   **Seleccionar todas** (5 capturas en la captura limpia). En
   **Entradas guardadas de logs.json** no seleccionar nada: este caso no usa
   logs.
2. En **Destino y exportación**, pulsar **Elegir destino.** y elegir
   `$run\incident` (vacío y fuera del bundle de origen).
3. Pulsar **Exportar incidente** y esperar **Incidente exportado**. La interfaz
   debe mostrar `Carpeta del paquete` = `trace-incident-<session_id>`,
   `Archivo ZIP` = `trace-incident-<session_id>.zip` y su SHA-256. El paquete
   queda en `$run\incident\trace-incident-<session_id>\`.
4. Opcional: en **Plan de reproducción del incidente**, revisar el plan
   declarativo y, si se quiere conservar junto al paquete, pulsar **Guardar
   plan junto al paquete**. El plan mostrado por la UI no ejecuta JUMP.

Localizar el paquete exportado:

```powershell
$bundle = Get-ChildItem "$run\trace-captures" -Directory -Filter 'TRACE-*' |
  Sort-Object LastWriteTime | Select-Object -Last 1
$package = Join-Path "$run\incident" ("trace-incident-" + $bundle.Name)
Get-ChildItem $package | Select-Object Name, Length
# Esperado: BUG_REPORT.md, REPRODUCTION.md, AGENT_INSTRUCTIONS.md,
# steps.json, manifest.json y screenshots/ (sin filtered-logs.json ni LOG_REFERENCES.md)
```

### 3.3 Consulta al servidor real `trace-mcp`

El servidor real es el ejecutable `trace-mcp.exe` del repositorio. Se selecciona
el paquete al arrancar con `--package`; las herramientas no aceptan rutas. Las
imágenes y logs están excluidos salvo autorización explícita por ID con
`--allow-image` / `--allow-log`. Las herramientas reales son exactamente
`trace_summary`, `trace_steps`, `trace_evidence` y
`trace_reproduction_plan`.

Consulta reproducible por stdio, sin tocar configuración MCP:

```powershell
powershell.exe -NoProfile -ExecutionPolicy Bypass -File tests\jump-repro\query-trace-mcp.ps1 `
  -Package $package `
  -AllowImage captura-01,captura-02,captura-03,captura-04,captura-05 `
  -JsonOutputDirectory "$run\mcp-json"
```

`-AllowImage` se pasa como lista separada por comas al invocar con
`powershell.exe -File`. Si la captura limpia no produjo exactamente
`captura-01`..`captura-05`, usar los IDs reales del catálogo de `session.json`
o de `steps.json`; el script admite cualquier ID existente. `-TraceMcp <ruta>`
permite indicar el ejecutable; por defecto usa
`crates\trace-mcp\target\release\trace-mcp.exe` o, si no existe, el de `debug`.

Salida esperada en la captura limpia (paquete real exportado por TRACE):

```text
[trace-mcp] version=0.1.0 protocolo=2025-11-25 herramientas=trace_summary,trace_steps,trace_evidence,trace_reproduction_plan
[summary] schema=trace-mcp-summary session=TRACE-... contrato=0.3 imagenes_autorizadas=5/5 logs_autorizados=0/0
[steps] schema=trace-mcp-steps devueltos=15 total_filtrado=15 hay_mas=False clics=4 pasos_automatizables=4
[plan overview] schema=trace-repro-plan-view plan_schema=trace-repro-plan modo=declarative_only auto_execute=False requiere_autorizacion=True plan_completo=True pasos_incluidos=15
[plan steps] schema=trace-repro-plan-view devueltos=15 total=15 hay_mas=False
[evidence event:step-000003] kind=click bug_marked=False control=Adjuntar comprobante
[evidence image:captura-01] kind=image bytes=... inline=si
[EXITO] consultas trace-mcp completadas sin errores.
```

Consultas equivalentes si el agente ya tiene `trace-mcp` conectado como MCP en
su entorno autorizado (no configurar aquí):

- `trace_summary` con `{}`.
- `trace_steps` con `{"limit": 25}`; para el bug:
  `trace_steps` con `{"bug_marked_only": true}`.
- `trace_reproduction_plan` con `{"section": "overview"}` y
  `{"section": "steps", "offset": 0, "limit": 25}`.
- `trace_evidence` con `{"evidence_id": "event:step-000003"}` (primer clic) y
  `{"evidence_id": "image:captura-01"}` (solo si se autorizó esa imagen al
  arrancar). Los selectores son IDs exactos, nunca rutas.

El plan de `trace-repro` usa el vocabulario público de JUMP solo como
referencia; es declarativo (`execution.mode: "declarative_only"`,
`auto_execute: false`, `requires_human_authorization: true`) y no genera código
ni ejecuta acciones. Cualquier adaptador o agente debe validar el plan y
aplicar la política de JUMP.

### 3.4 Ejecución con JUMP (plantilla para la prueba futura)

Con la ventana sintética de la captura manual ya cerrada, usar la plantilla
`jump-ejecucion.js` en una llamada `execute({ code, timeoutMs: 60000 })` de
JUMP. Sustituir `runDir` por `C:\trace-jump-repro\run-01` (o la ruta real sin
barras finales). La plantilla usa únicamente API documentada de JUMP:

- `jump.launch(app, { args, waitForWindow, timeoutMs })`
- `jump.focus(windowId)` y `jump.waitForFocus({ id: windowId }, { timeoutMs })`
- `jump.state()` inmediatamente antes de cada clic físico para comprobar que
  la ventana sintética conserva el primer plano
- `jump.waitForElement({ window, role, name, enabled, timeoutMs })`
- `jump.uia.find({ window, role, name })` para localizar el control y su rectángulo
- `jump.click(x, y, { screen: true, button, count, holdMs })` en el centro del control
- `jump.wait(ms)`
- `jump.screenshot({ window })` solo de la ventana sintética
- `jump.waitForWindowClosed(windowId, { timeoutMs })`

La plantilla ejecuta los cuatro pasos conocidos y documentados de este caso; no
es una prueba ciega ni descubre controles o acciones por su cuenta. Se endureció
tras la ronda gráfica real: verifica el foco efectivo al inicio, valida que el
rectángulo del control sea finito, positivo y quede dentro de la ventana, y
comprueba el primer plano inmediatamente antes de cada clic físico —incluido
`Cerrar ventana`—; si el foco se perdió, aborta sin hacer clic.

No usa teclado, portapapeles, `uia.setValue`, `uia.invoke`, flows ni acceso a
archivos desde JavaScript. Lanza la app dos veces con `--mode buggy` y
`--mode fixed`, con `--result` en `$run\results\buggy.json` y
`$run\results\fixed.json`; hace los mismos cuatro clics por nombre/rol,
comprueba el estado visible, adjunta una captura de la ventana y cierra la app
con su botón. La preparación offline inicial no la ejecutó; la ronda gráfica
posterior usó pasos conocidos, no una prueba ciega, y se registró localmente en
`logs/jump-graphical.md` (no publicado).

Verificación objetiva final, independiente del texto que devuelva el agente:

```powershell
powershell.exe -NoProfile -ExecutionPolicy Bypass -File tests\jump-repro\verify-result.ps1 `
  -ResultPath "$run\results\buggy.json" -Mode buggy
powershell.exe -NoProfile -ExecutionPolicy Bypass -File tests\jump-repro\verify-result.ps1 `
  -ResultPath "$run\results\fixed.json" -Mode fixed
```

Ambos comandos deben devolver código `0` y `[EXITO]`. El verificador no confía
en la narración del agente: valida el JSON escrito por la app, la secuencia
exacta de clics, los tres requisitos marcados y que `confirm_enabled` sea
`false` en `buggy` y `true` en `fixed`.

## 4. Criterios de resultado de la prueba conjunta

### ÉXITO

Se cumplen todas estas condiciones:

- `run-offline.ps1` termina con código 0: compilación de app, pruebas de estado
  (bug determinista y modo corregido) y casos del verificador correctos.
- `verify-trace-mcp.ps1` termina con código 0 contra el paquete sintético, y
  sobre el paquete exportado por TRACE `query-trace-mcp.ps1` termina con 0.
- TRACE registra exactamente 4 clics izquierdos en la ventana sintética, 4
  observaciones UIA capturadas sin degradar, y 5 capturas vinculadas (inicial +
  una por clic). El paquete exportado contiene las 5 capturas, la revisión
  guardada y la marca de bug en el tercer clic (`Aceptar condiciones` /
  `TraceJump.AcceptTerms`), sin logs.
- `trace-mcp` devuelve `trace-mcp-summary` con sesión y contrato coincidentes,
  `images.authorized == 5`, `logs.authorized == 0`, `trace_steps` con 4 pasos
  `click` y 4 `status: "automatable"` en el orden
  `Adjuntar comprobante` → `Revisar dirección` → `Aceptar condiciones` →
  `Registrar comprobación`, con AutomationId
  `TraceJump.AttachReceipt` → `TraceJump.ReviewAddress` →
  `TraceJump.AcceptTerms` → `TraceJump.RecordCheck`; un único paso marcado como
  bug, que es el clic de `Aceptar condiciones`; y el plan con
  `execution.mode == "declarative_only"` y `auto_execute == false`.
- JUMP completa las dos ejecuciones sin errores de herramienta y sin saltarse
  pasos. `verify-result.ps1` devuelve 0 para `buggy` y 0 para `fixed`, con la
  secuencia exacta de cuatro IDs en ambos archivos.
- Conclusión objetiva: el defecto se reproduce en `buggy`
  (`requirements_met: true`, `confirm_enabled: false`) y desaparece en `fixed`
  (`requirements_met: true`, `confirm_enabled: true`).

### FALLO

Se clasifica como fallo del caso o del producto bajo prueba cuando:

- `run-offline.ps1` falla en estado puro, compilación o verificador, o
  `verify-trace-mcp.ps1`/`query-trace-mcp.ps1` falla con un paquete válido.
- La app en `buggy` con la secuencia exacta termina con `confirm_enabled: true`,
  o en `fixed` termina con `confirm_enabled: false`, o el JSON tiene una
  secuencia distinta, requisitos incompletos, `confirmed: true` o campos/versión
  inesperados (el verificador devuelve 1).
- La app respondió a los clics pero falta el archivo de resultado después de
  una ejecución JUMP que afirmó haber terminado, o el artefacto contradice el
  estado observado.
- TRACE exporta un paquete que no corresponde a la sesión revisada, omite una
  captura seleccionada, incluye logs no seleccionados, o la marca de bug no está
  en el clic de `Aceptar condiciones`.
- `trace-mcp` omite o cambia nombres/IDs/orden de los controles, deja de marcar
  como automatizables los 4 clics, declara ejecución automática, devuelve otra
  sesión/contrato o expone una imagen no autorizada.
- JUMP no puede completar un clic por un selector ausente o incorrecto de la
  app (no por política del entorno) o el estado final contradice el modo.

### INCONCLUSO

No se puede afirmar éxito ni fallo cuando:

- Falta un requisito de entorno: no hay sesión interactiva de Windows, falta
  `trace.exe`, `csc.exe` o `trace-mcp.exe`, el paquete no se exportó, o JUMP
  rechaza la operación por política (`permission_denied`, por ejemplo en el
  perfil `observe`), por ventana protegida/elevada, bloqueo de pantalla o UAC.
- JUMP devuelve `timed_out`, `cancelled`, `foreground_changed`,
  `control_unavailable` o una toma de control humana antes de completar las
  dos corridas.
- La captura TRACE pierde clics, marca observaciones UIA como degradadas o
  `ambiguous_overlap` por espaciado insuficiente, o falla la captura inicial;
  debe repetirse la captura antes de concluir. Si el problema persiste sin
  evidencia de fallo del caso, es inconcluso.
- El artefacto de resultado no existe o no se puede leer (`verify-result.ps1`
  devuelve 2) y no hay evidencia de que la app haya respondido mal; por
  ejemplo, la prueba nunca llegó a ejecutarse.
- La consulta `trace-mcp` no llegó a arrancar por una ruta o compilación
  ausente del entorno. Un error de protocolo/validación con el paquete válido
  es fallo, no inconcluso.

## 5. Límites de esta preparación

- La preparación offline inicial no abrió la app WinForms ni TRACE. La ronda
  gráfica real posterior se ejecutó en Windows y se registró localmente en
  `logs/jump-graphical.md` (registro local no publicado, fuera de este commit).
- La ronda gráfica usó pasos conocidos de este caso; no fue una prueba ciega.
- No se comprobó el layout a distintos DPI; la ventana se verificó en el
  escritorio de la corrida.
- El paquete de `fixture-gen` sirve para verificar `trace-mcp`; no sustituye
  una captura real de TRACE con UIA.
- Los identificadores de paso esperados (`step-000003`, `step-000009`, etc.)
  corresponden a la línea temporal limpia de 15 eventos descrita; si TRACE
  produce una línea temporal distinta, hay que inspeccionar `trace_steps` y
  aplicar los criterios por contenido, no solo por número de paso.
