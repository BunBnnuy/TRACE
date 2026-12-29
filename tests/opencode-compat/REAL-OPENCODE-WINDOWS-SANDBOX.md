# Guía opt-in: OpenCode 2.6.7 real Windows en Windows Sandbox aislado

## Decisión para este host

En el host Windows actual **no se ejecutó OpenCode real, ni Windows Sandbox,
ni una VM, ni Docker, ni modelos, ni se iniciaron servicios**. La inspección
local fue de solo lectura:

- Windows 10 Pro 26H2, build `26300.10251` (`EditionID=Professional`).
- Característica `Containers-DisposableClientVM` (Windows Sandbox): estado
  `InstallState=2` (deshabilitada); `C:\Windows\System32\WindowsSandbox.exe` y
  `WindowsSandboxServer.exe` **ausentes**.
- Hyper-V/VirtualMachinePlatform/WSL habilitados (`vmms`, `vmcompute` y
  `WslService` ya estaban en ejecución; no se arrancaron). `Get-VM` no es
  accesible sin permisos de administrador y no se pudo verificar un inventario
  de VM; no se encontró ninguna imagen desechable (`*.vhdx`, `*.qcow2`,
  `*.vmdk`, `*.iso`, `*.ova`, `*.ovf`) en los directorios estándar
  inspeccionados. La única distribución WSL registrada es `docker-desktop`.
- QEMU 11.1.0 está instalado en `C:\Users\Admin\qemu`, pero no se encontró una
  imagen de VM existente; VirtualBox/`vmrun` no están instalados. Docker
  Desktop está instalado y no se inició.

Habilitar Windows Sandbox requiere elevación, cambio global y reinicio; no se
hizo. Tampoco se arrancó ninguna VM ni contenedor. Por tanto el laboratorio
queda **deshabilitado por defecto** y preparado para repetirse en un host con
Windows Sandbox ya disponible.

## Arnés reproducible (solo `tests/opencode-compat/`)

- `real-windows-sandbox-plan.mjs`: plan puro y compuertas. Construye el XML
  `.wsb`, valida que `<Networking>Disable</Networking>` y el resto de
  aislamientos estén presentes, exige exactamente tres `MappedFolder` con
  `<ReadOnly>true</ReadOnly>` y lista blanca de archivos staged.
- `check-real-opencode-windows-sandbox.mjs`: compuerta solo preflight; no
  arranca Sandbox ni lee el binario. Sale con código `78` si falta opt-in,
  plataforma Windows, Sandbox disponible o si el entorno no está autorizado.
- `prepare-real-opencode-windows-sandbox.mjs`: opt-in
  (`TRACE_OPENCODE_WINDOWS_SANDBOX_PREP_OPT_IN=1`). Verifica el ejecutable
  Windows de OpenCode 2.6.7 por SHA-256, compila el helper Rust offline
  (`--locked --offline`), crea un staging temporal mínimo, copia solo una
  lista blanca y genera el `.wsb`; no arranca Sandbox.
- `run-real-opencode-windows-sandbox.mjs`: opt-in
  (`TRACE_OPENCODE_WINDOWS_SANDBOX_OPT_IN=1`). Valida de nuevo el `.wsb` antes
  de ejecutar `C:\Windows\System32\WindowsSandbox.exe <config.wsb>`. Sin
  opt-in sale `78` antes de leer la configuración o lanzar nada.
- `windows-sandbox-guest.cmd` + `run-real-opencode-windows-sandbox-guest.mjs`:
  arnés que se ejecuta dentro de la VM desechable con Node copiado al staging.
- `mock-provider.mjs`, `poc-client.mjs`, `png-utils.mjs`, `constants.mjs`: se
  copian al staging read-only para el proveedor simulado loopback y las
  compuertas de entorno; el helper Rust `contract-helper` valida la respuesta
  con los crates reales de TRACE.

### Staging mínimo y aislado

El staging contiene únicamente:

```text
<stage>\lab\        -> C:\TRACE\lab       (ReadOnly=true)
  run-real-opencode-windows-sandbox-guest.mjs
  mock-provider.mjs
  poc-client.mjs
  png-utils.mjs
  constants.mjs
  guest.cmd
  stage-manifest.json
<stage>\tools\      -> C:\TRACE\tools     (ReadOnly=true)
  node.exe
  trace-opencode-contract-helper.exe
<stage>\opencode\   -> C:\TRACE\opencode  (ReadOnly=true)
  opencode.exe
```

No se mapea ningún perfil real (`%USERPROFILE%`, `AppData`, `.ssh`, `.aws`,
`.azure`, `.config`, credenciales, cookies, `ntuser.dat`, etc.), no se monta el
repositorio completo, no hay carpeta de salida escribible en el host y no se
copian secretos. El proceso invitado escribe solo en un temporal efímero
dentro del disco desechable de Sandbox; el resultado se imprime como JSON
seguro en la consola. El XML fija:

```xml
<VGpu>Disable</VGpu>
<Networking>Disable</Networking>
<ClipboardRedirection>Disable</ClipboardRedirection>
<AudioInput>Disable</AudioInput>
<VideoInput>Disable</VideoInput>
<PrinterRedirection>Disable</PrinterRedirection>
<ProtectedClient>Enable</ProtectedClient>
```

Las tres carpetas se marcan `<ReadOnly>true</ReadOnly>` y el comando de logon
solo ejecuta `C:\Windows\System32\cmd.exe /k C:\TRACE\lab\guest.cmd`.

## Uso cuando Windows Sandbox esté disponible

Requisitos manuales, fuera de esta automatización:

- Windows Sandbox habilitado (requiere elevación y reinicio; **no** hacerlo
  desde este arnés) y `WindowsSandbox.exe` presente.
- Binario oficial **Windows** de OpenCode 2.6.7 en ruta absoluta `.exe`,
  fijado por SHA-256. El arnés solo admite un único ejecutable; si el paquete
  Windows necesita DLLs/archivos laterales, el staging falla cerrado hasta
  ampliar explícitamente la lista blanca.
- `node.exe` local para copiar al staging (por defecto el Node que ejecuta el
  script; se puede fijar con `TRACE_OPENCODE_WINDOWS_NODE`).
- Caché offline de Cargo para compilar el helper Rust. No se descarga nada.
- Sin credenciales, proveedor real ni perfil personal.

Comprobación por defecto (debe bloquear también en un host sin Sandbox):

```powershell
node tests\opencode-compat\check-real-opencode-windows-sandbox.mjs
# exit=78, BLOQUEADO (real_windows_sandbox_opt_in_required)
```

Preparación explícita en un host con Sandbox disponible:

```powershell
$env:TRACE_OPENCODE_WINDOWS_SANDBOX_PREP_OPT_IN = '1'
$env:TRACE_OPENCODE_WINDOWS_BIN = 'C:\ruta\limpia\opencode.exe'
$env:TRACE_OPENCODE_WINDOWS_BIN_SHA256 = '<sha256-oficial-2.6.7-windows>'
try {
  node tests\opencode-compat\prepare-real-opencode-windows-sandbox.mjs
} finally {
  Remove-Item Env:TRACE_OPENCODE_WINDOWS_SANDBOX_PREP_OPT_IN, Env:TRACE_OPENCODE_WINDOWS_BIN, Env:TRACE_OPENCODE_WINDOWS_BIN_SHA256
}
```

El script imprime `configPath` y `stageDir` sin ejecutar Sandbox. Revisa el
`.wsb` generado y lanza después:

```powershell
$env:TRACE_OPENCODE_WINDOWS_SANDBOX_OPT_IN = '1'
$env:TRACE_OPENCODE_WINDOWS_SANDBOX_CONFIG = '<stageDir>\trace-opencode-windows-sandbox.wsb'
try {
  node tests\opencode-compat\run-real-opencode-windows-sandbox.mjs
} finally {
  Remove-Item Env:TRACE_OPENCODE_WINDOWS_SANDBOX_OPT_IN, Env:TRACE_OPENCODE_WINDOWS_SANDBOX_CONFIG
}
```

La ventana de Sandbox se abre con el comando de logon y muestra el resultado
JSON; el sandbox es desechable. No se copia ningún resultado al host.

## Qué comprueba el invitado cuando se ejecute

1. `TRACE_OPENCODE_WINDOWS_SANDBOX_GUEST=1`, plataforma Windows y únicamente
   interfaces `internal` (sin interfaz no loopback).
2. Integridad SHA-256 de todos los archivos del `stage-manifest.json` read-only
   y del binario OpenCode fijado.
3. Entorno hijo construido desde cero dentro de temporal efímero del sandbox:
   `HOME`/`USERPROFILE`/`APPDATA`/`LOCALAPPDATA`/XDG/TEMP temporales,
   `OPENCODE_DB=:memory:`, `OPENCODE_CONFIG_CONTENT` fija con permisos/políticas
   deny, `OPENCODE_DISABLE_PROJECT_CONFIG=1`, `OPENCODE_DISABLE_CLAUDE_CODE=1`,
   `OPENCODE_DISABLE_MODELS_FETCH=1`, `OPENCODE_DISABLE_AUTOUPDATE=1`, `PATH`
   vacío, password aleatorio de sesión y `SystemRoot`/`WINDIR`/`SystemDrive`
   mínimos; sin proxies, API keys, `HOME` real ni variables `OPENCODE_*`
   heredadas.
4. Proveedor simulado exclusivo en `127.0.0.1` y OpenCode real `serve
   --hostname 127.0.0.1 --port 0`; `/api/info` 200 con auth, 401 sin auth y con
   password incorrecto, versión 2.6.7 y URLs loopback; sesión, prompt con PNG
   inline sintético, `wait`, mensajes, `DELETE`, y validación posterior con el
   helper Rust real de TRACE.
5. Auditoría del proveedor: `tools` vacío/ausente, `tool_choice` ausente, PNG
   exacto por SHA-256/tamaño/MIME, contexto aprobado presente, centinela de
   proyecto ausente; PNG >20 MiB rechazado sin llegar al proveedor; plugin
   centinela de proyecto no ejecutado.

## Cómo probar el protocolo real contra el transporte Rust experimental

Estado actual: `PreWriteVerifiedTransport` y el pipeline del supervisor

```text
OpenCodeServeSupervisor
```

son `#[cfg(test)]` privados de `trace-runner`; `OpenCodeServeSupervisor::run`
sigue bloqueado con `RestrictedModeUnavailable` y `OpenCodeSessionFlow::run_loopback`
usa el transporte `reqwest` público, que no incorpora la verificación de
conexión establecida previa a escritura. Por tanto el invitado de este arnés
valida el protocolo real con el cliente HTTP Node loopback y el helper Rust
real de TRACE, **no** demuestra todavía el binario real a través del transporte
experimental Rust. No debe afirmarse que esa integración está validada.

Ruta concreta futura, sin habilitar producción ni debilitar controles:

1. Añadir en `trace-runner` una entrada de prueba opt-in explícita (por ejemplo
   un binario de integración bajo `#[cfg(test)]` o un `tests/` separado) que
   use el mismo `OpenCodeLocalEndpoint`/`OpenCodeLocalAuth` y llame a
   `OpenCodeSessionFlow::run_with_transport` con un transporte que envuelva el
   conector TCP con `verify_ipv4_loopback_listener_owner` y
   `verify_ipv4_loopback_connection_peer_owner` (o el `PreWriteVerifiedTransport`
   privado si se compila dentro del crate). Debe conservar límites, timeout,
   cancelación, comprobación previa a cualquier cabecera/evidencia y el bloqueo
   de producción.
2. Compilar ese binario offline (`--locked --offline`) en el host y añadirlo a
   la lista blanca de `C:\TRACE\tools` en `prepare-real-opencode-windows-sandbox.mjs`
   junto con el helper actual; nada más se copia.
3. En el invitado, sustituir/complementar el flujo HTTP Node por ese binario
   para ejecutar el protocolo real OpenCode Windows contra el proveedor
   simulado loopback dentro del mismo Sandbox `Networking=Disable`, validando
   las mismas aserciones y la respuesta con TRACE.
4. Mantener la compuerta por defecto (`78`) y las pruebas offline; solo después
   de una ejecución real permitida, documentar resultados y actualizar el
   estado del proveedor. Hasta entonces el proveedor y el supervisor siguen
   experimentales/deshabilitados.

## Límites explícitos

- **No se ejecutó OpenCode real Windows** en este host: Windows Sandbox está
  deshabilitado y no hubo elevación, cambio global, VM, Docker, red, modelo ni
  perfil. La guía y el staging son reproducibles, pero la corrida real queda
  pendiente.
- La garantía de red es la configuración `<Networking>Disable</Networking>` de
  Windows Sandbox; el invitado añade comprobación de interfaces loopback y las
  URLs/HTTP bloquean destinos no loopback, pero no es un firewall verificable
  desde el host ni sustituye el aislamiento del hipervisor.
- OpenCode Windows puede tener empaquetado/configuración de proveedor distinta
  a Linux; el arnés falla cerrado si el ejecutable no es único, si el hash no
  coincide, si la versión no es `opencode v2.6.7` o si la configuración
  `providers` personalizada es rechazada. No se validó el esquema real Windows.
- No se valida aislamiento de configuración administrada `%ProgramData%\opencode`,
  Console, credenciales persistentes, actualizadores ni todas las combinaciones
  de plugins/MCP; el entorno en memoria y las políticas deny son defensas
  necesarias pero no una prueba de todas las rutas.
- El helper Rust y `node.exe` se compilan/copian del host de misma arquitectura;
  no hay descargas ni instalación de herramientas dentro del sandbox.
- Sin resultado persistido en host: la salida es la consola JSON del Sandbox;
  sin perfil, credenciales reales, proveedor real ni modelo.
- `OpenCodeServeSupervisor::run` continúa devolviendo
  `RestrictedModeUnavailable`; ningún cambio de este arnés habilita producción.
