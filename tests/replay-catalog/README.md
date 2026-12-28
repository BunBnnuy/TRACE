# QA de captura retroactiva y catálogo persistido

Material offline para preparar y verificar en Windows una corrida real de
**Captura retroactiva** sobre la app sintética existente
(`tests/jump-repro/synthetic-app.cs`) seguida del alta y comprobación de esa
sesión en el **catálogo** SQLite. No abre GUI, no usa red, no lee datos reales
y no modifica código de producción.

## Aislamiento de datos

TRACE resuelve la base como
`app.path().app_data_dir().join("trace-catalog.sqlite3")`
(`src-tauri/src/lib.rs`, `DATABASE_FILE_NAME` en `src-tauri/src/catalog/logic.rs`).
Por defecto eso cae en `%APPDATA%\com.trace.qa` (identificador
`com.trace.qa` de `src-tauri/tauri.conf.json`).

Para una corrida de prueba, `prepare-windows-run.ps1` genera un
`tauri.qa.conf.json` local a `<RunRoot>` y compila una copia de TRACE con
`tauri build --no-bundle --config <override>`:

- `identifier`: `com.trace.qa.replay-catalog-qa`.
- `app.appDirectoriesOverride`: `<RunRoot>\app-data` (Tauri 2.13 lo usa para
  `app_data_dir`, `app_local_data_dir`, datos del WebView y caché).
- `CARGO_TARGET_DIR`: `<RunRoot>\cargo-target`; el binario se copia a
  `<RunRoot>\bin\trace-qa.exe`, sin reemplazar `src-tauri\target\release\trace.exe`.
- Bundles, resultado de la app sintética y base SQLite quedan dentro de
  `<RunRoot>`. No se toca `%APPDATA%\com.trace.qa` ni
  `%LOCALAPPDATA%\com.trace.qa`; el script rechaza rutas dentro del repo o de
  esos perfiles.

El build puede regenerar `dist/` (ignorado por git); no modifica fuentes
versionadas.

## Archivos

| Archivo | Uso |
| --- | --- |
| `qa/` | Herramienta Rust offline (`verify`, `emit-fixture`, `selftest`) con `Cargo.lock`. |
| `run-offline-tests.ps1` | Compila `qa/` con `--offline --locked` y ejecuta casos sintéticos. |
| `verify-artifacts.ps1` | Envoltorio para verificar un bundle y una base reales. |
| `prepare-windows-run.ps1` | Prepara TRACE aislado y la app sintética existente sin lanzarlos. |

## 1. Pruebas offline (sin GUI ni red)

Desde la raíz del repositorio:

```powershell
powershell.exe -NoProfile -ExecutionPolicy Bypass -File tests\replay-catalog\run-offline-tests.ps1
```

El `selftest` usa los crates reales `trace-replay-buffer`, `trace-catalog`,
`trace-incident` y `trace-evidence` para emitir fixtures v0.2/v0.3 y comprueba
18 casos: dos positivos (v0.3 con UIA y v0.2), dos inconclusos (falta bundle o
base) y negativos de captura, `session.json`, marcadores, integridad, esquema y
persistencia del catálogo. Todo ocurre en `%TEMP%` y se elimina al terminar.

## 2. Preparar la corrida Windows (sin abrir ventanas)

Elegir un `<RunRoot>` nuevo, por ejemplo:

```powershell
powershell.exe -NoProfile -ExecutionPolicy Bypass -File tests\replay-catalog\prepare-windows-run.ps1 `
  -RunRoot C:\trace-replay-catalog-qa\run-01
```

Compila TRACE aislado y, con `tests\jump-repro\run-offline.ps1`, la app
`TraceJumpReproSynthetic.exe`. No ejecuta ninguna de las dos. Deja
`run-info.json` con rutas y datos esperados.

## 3. Corrida manual o asistida (GUI, solo cuando corresponda)

1. Abrir la app sintética en modo buggy con resultado:
   `C:\trace-replay-catalog-qa\run-01\bin\TraceJumpReproSynthetic.exe --mode buggy --result C:\trace-replay-catalog-qa\run-01\results\buggy.json`.
2. Abrir solo `C:\trace-replay-catalog-qa\run-01\bin\trace-qa.exe`. En **Nueva
   sesión**, seleccionar `TRACE-JUMP-REPRO-SOLICITUD`.
3. En **Captura retroactiva**: etiqueta `Bug sintetico replay`, contexto
   posterior `1000` ms, marcar **UI Automation (opcional, opt-in)** y pulsar
   **Activar captura retroactiva**. Esperar estado **Grabando en memoria** y
   UIA activo.
4. En la app sintética, hacer los 4 clics izquierdos canónicos con al menos
   1,2 s entre ellos: `Adjuntar comprobante`, `Revisar dirección`,
   `Aceptar condiciones`, `Registrar comprobación`. El cuarto escribe
   `results\buggy.json`. Esperar ~1 s.
5. Volver a TRACE y pulsar **Marcar bug** (los clics ya ocurrieron: la captura
   es retroactiva). Esperar >1,2 s; pulsar **Detener captura** y luego
   **Guardar paquete**, eligiendo `C:\trace-replay-catalog-qa\run-01\trace-captures`.
   Debe aparecer **Paquete retroactivo guardado** y una carpeta `TRACE-...` con
   `session.json`, `session.md` y `screenshots/`. No guardar `review.json` dentro
   del bundle.
6. Ir a **Proyectos**. Crear el proyecto con: nombre
   `QA sintetico replay catalogo`, descripción `Prueba local sin datos reales`,
   entorno `Windows QA sintetico`, versión `1.0.0-sintetica`. Seleccionarlo,
   pulsar **Registrar sesión v0.2/v0.3** y elegir la carpeta `TRACE-...` recién
   guardada. Pulsar **Comprobar proyecto** (o **Comprobar** en la referencia) y
   confirmar estado verificado.
7. Cerrar TRACE y reabrirlo con `bin\trace-qa.exe`: el proyecto y la referencia
   deben seguir presentes y verificados (persistencia). Cerrar TRACE.

## 4. Verificación objetiva

```powershell
$run = 'C:\trace-replay-catalog-qa\run-01'
powershell.exe -NoProfile -ExecutionPolicy Bypass -File tests\jump-repro\verify-result.ps1 `
  -ResultPath "$run\results\buggy.json" -Mode buggy

$bundle = Get-ChildItem "$run\trace-captures" -Directory -Filter 'TRACE-*' |
  Sort-Object LastWriteTime | Select-Object -Last 1

powershell.exe -NoProfile -ExecutionPolicy Bypass -File tests\replay-catalog\verify-artifacts.ps1 `
  -BundlePath $bundle.FullName `
  -DatabasePath "$run\app-data\trace-catalog.sqlite3" `
  -RequireContract 0.3 -RequireSyntheticFlow
```

Ambos deben terminar con código `0`. `verify-artifacts.ps1` devuelve `0`
(éxito), `1` (fallo de contrato, integridad o catálogo) o `2` (inconcluso/uso).
Comprueba con los validadores reales: `session.json` v0.2/v0.3 y exportación
canónica JSON/Markdown; línea temporal retroactiva `start(0)`/`anomaly`/`end`;
catálogo y eventos de capturas; PNG completos, inventario exacto, dimensiones y
SHA-256; y en SQLite (solo lectura) `integrity_check`, `user_version=2`,
migraciones 1/2, columnas sin BLOB, proyecto, referencia
`validated_session_package`, hashes, recuentos, `state=verified`,
`checked_at`, `private_root` canónico y ausencia de PNG/textos de evidencia.
Con `-RequireSyntheticFlow` exige además 4 clics izquierdos enlazados y los 4
controles UIA capturados en orden (`TraceJump.AttachReceipt`,
`TraceJump.ReviewAddress`, `TraceJump.AcceptTerms`, `TraceJump.RecordCheck`).

## Límites

Las pruebas cubren contratos e integridad local; no autentican el origen de los
paquetes. La corrida GUI real no se ejecuta en la preparación offline. Si la
captura sale con UIA degradada, un clic perdido o una captura no enlazada, el
verificador debe fallar o marcarse inconcluso y la corrida se repite en un
`RunRoot` nuevo.
