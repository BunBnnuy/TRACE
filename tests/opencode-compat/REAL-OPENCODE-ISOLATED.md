# Guía opt-in: OpenCode 2.6.7 real en entorno desechable aislado

## Decisión para este host

En el host Windows actual **no se ejecutó OpenCode real**. Sin modificar firewall,
reglas de red, permisos ni configuración del sistema no puede garantizarse que
un servidor OpenCode arbitrario (o sus plugins/Console/actualizador) tenga red
exclusivamente loopback. Fijar variables como `OPENCODE_DISABLE_MODELS_FETCH=1`
o apuntar el proveedor a `127.0.0.1` reduce llamadas conocidas, pero no es una
barrera de red del sistema operativo. Por ello la compuerta
`check-real-opencode-isolation.mjs` falla cerrada antes de inspeccionar o
arrancar el binario real.

Esta guía prepara la ejecución en un **entorno Linux desechable con
solo loopback** (contenedor `--network none` o network namespace). La variante
Docker local está automatizada en `run-real-opencode-docker.mjs` y
`prepare-real-opencode-image.mjs`; el resto de esta guía sirve como protocolo
manual/alternativa en namespace Linux. No debe habilitarse el proveedor
`opencode` en producción.

## Condiciones obligatorias antes de arrancar

- [ ] Linux, usuario no root (`uid != 0`).
- [ ] Una única interfaz de red: `lo` (todas sus direcciones `internal: true`),
      sin interfaces externas.
- [ ] Sin ruta por defecto ni rutas por interfaces distintas de `lo`
      (`/proc/net/route` y `/proc/net/ipv6_route` legibles).
- [ ] `TRACE_OPENCODE_REAL_OPT_IN=1` y `TRACE_OPENCODE_ISOLATED_ENV=1` puestos
      explícitamente por el operador.
- [ ] Binario real oficial 2.6.7 en ruta absoluta, archivo regular no enlazado,
      ejecutable y con SHA-256 fijado en `TRACE_OPENCODE_REAL_SHA256`.
- [ ] Perfil desechable: `HOME`, XDG, `OPENCODE_CONFIG_DIR` y temporales dentro
      de un directorio nuevo; `OPENCODE_DB=:memory:`; sin montar el perfil real.
- [ ] Configuración fija inline (`OPENCODE_CONFIG_CONTENT`) con agente
      `permissions` deny `*` y `policies` deny para `tool.use`, `mcp.use`,
      `plugin.use`, `skill.use`, `websearch.use`; `plugins: []`,
      `mcp.servers: {}`, `media.image.auto_resize: false`.
- [ ] Proveedor exclusivamente simulado en loopback (sin API keys ni modelo);
      sin proxies, variables de credenciales ni configuración de usuario en el
      entorno hijo. `PATH` puede apuntar a un directorio vacío.
- [ ] Sin escritorio, sin `opencode upgrade`, sin `opencode plugin add`, sin
      `opencode mcp add`, sin servicio de fondo compartido (`serve` foreground).

## 1. Comprobar la compuerta (también en este host Windows)

Sin variables opt-in debe bloquear por `real_binary_opt_in_required`:

```powershell
node tests\opencode-compat\check-real-opencode-isolation.mjs
"exit=$LASTEXITCODE"   # 78; no arranca OpenCode
```

Con opt-in en Windows debe bloquear por `isolation_unverified_platform` y no
tocar el binario ni crear perfiles:

```powershell
$env:TRACE_OPENCODE_REAL_OPT_IN = '1'
$env:TRACE_OPENCODE_ISOLATED_ENV = '1'
node tests\opencode-compat\check-real-opencode-isolation.mjs
"exit=$LASTEXITCODE"   # 78; BLOQUEADO (isolation_unverified_platform)
Remove-Item Env:TRACE_OPENCODE_REAL_OPT_IN, Env:TRACE_OPENCODE_ISOLATED_ENV
```

La compuerta es **solo preflight**: no lanza OpenCode. Sus reglas están en
`real-isolation.mjs` y se ejercitan offline en
`run-opencode-compat-tests.mjs` (incluido un centinela que verifica que no se
ejecuta ningún binario).

## 2. Preparar un entorno desechable con solo loopback

No cambies el firewall ni la red del host. Usa uno de estos entornos ya
disponibles (sin instalar nada en el host):

### Opción A — contenedor sin red (recomendado si ya tienes Docker/Podman)

`--network none` deja únicamente `lo` dentro del contenedor. Usa una imagen
desechable que ya contenga Node 22 y, si vas a compilar el helper Rust, el
toolchain y las crates cacheadas; o copia dentro una build ya hecha del helper.
Monta el repositorio y el binario **solo en lectura**; el trabajo temporal va en
`/tmp` (tmpfs), nunca el perfil del usuario:

```sh
docker run --rm -it --network none --user 1000:1000 --read-only \
  --tmpfs /tmp:rw,nosuid,nodev,size=1g \
  -v /ruta/limpia/TRACE:/work:ro \
  -v /ruta/fijada/opencode-2.6.7:/run/opencode:ro \
  -w /work <imagen-desechable-con-node-y-rust> bash
```

Dentro del contenedor, copia el repositorio a `/tmp/work` si necesitas compilar
el helper (`TRACE_OPENCODE_POC_TARGET_DIR=/tmp/poc-target`). El binario real no
se modifica. No montes `~/.config`, `~/.local`, `~/.ssh`, credenciales ni el
socket del daemon dentro del contenedor.

### Opción B — network namespace de usuario (Linux/WSL2 ya disponible)

En una shell Linux con soporte de user namespaces:

```sh
unshare -Urn bash
ip link set lo up
id -u                  # debe ser distinto de 0 dentro del namespace
ip -brief link         # solo lo
ip route               # sin rutas por defecto
```

Esto afecta solo al proceso y su namespace; no cambia firewall ni configuración
del host. Si `unshare` no está permitido, usa la opción A.

## 3. Preflight dentro del entorno aislado

Copia/actualiza el binario oficial 2.6.7 y fija su SHA-256 (no lo imprimas en
registros públicos si no lo deseas):

```sh
export TRACE_OPENCODE_REAL_OPT_IN=1
export TRACE_OPENCODE_ISOLATED_ENV=1
export TRACE_OPENCODE_REAL_BIN=/run/opencode
export TRACE_OPENCODE_REAL_SHA256=<sha256-del-binario-oficial-2.6.7>
node tests/opencode-compat/check-real-opencode-isolation.mjs
```

Debe imprimir `PREFLIGHT_OK` y salir 0. Si sale 78, **no arranques OpenCode**:
revisa interfaces, rutas, UID, flags o hash. Ejecuta también las pruebas offline
del arnés simulado:

```sh
node tests/opencode-compat/run-opencode-compat-tests.mjs
```

## 4. Protocolo manual de validación real (no ejecutado en este host)

El arnés automático de esta etapa **no lanza** el binario real; esta sección es
la lista reproducible para hacerlo a mano dentro del entorno del paso 2-3.
Cualquier desviación debe tratarse como fallo cerrado y no habilitar `opencode`.

1. Genera el fixture sintético y compila el helper (si no está precompilado)
   con `cargo build --manifest-path tests/opencode-compat/contract-helper/Cargo.toml
   --locked --offline`. Levanta solo el proveedor simulado local de la POC y
   anota su URL loopback `/v1/chat/completions`.
2. Crea un directorio temporal vacío `TMP` para el perfil y usa entorno hijo
   construido desde cero:
   `HOME=$TMP/home`, `XDG_CONFIG_HOME=$TMP/config`, `XDG_DATA_HOME=$TMP/data`,
   `XDG_STATE_HOME=$TMP/state`, `XDG_CACHE_HOME=$TMP/cache`,
   `TMPDIR=$TMP/tmp`, `OPENCODE_CONFIG_DIR=$TMP/config/opencode`,
   `OPENCODE_DB=:memory:`, `OPENCODE_CONFIG_CONTENT=<JSON fijo>`,
   `OPENCODE_DISABLE_PROJECT_CONFIG=1`, `OPENCODE_DISABLE_CLAUDE_CODE=1`,
   `OPENCODE_DISABLE_MODELS_FETCH=1`, `OPENCODE_DISABLE_AUTOUPDATE=1`,
   `OPENCODE_PASSWORD=<aleatorio>`, `PATH=$TMP/empty-bin`, `NO_COLOR=1`,
   `TERM=dumb`, `LANG=C`, `LC_ALL=C`. No heredes proxies, API keys, `HOME` real
   ni variables `OPENCODE_*` ajenas. Crea `empty-bin` vacío.
   El JSON fijo debe contener al menos permisos/políticas/agente/media de la
   POC y un bloque `providers` para el proveedor simulado. El esquema exacto del
   proveedor personalizado **no se validó en este host**; ajústalo contra la
   fuente 2.6.7 y falla si OpenCode rechaza la configuración:
   ```jsonc
   {
     "permissions": [{ "action": "*", "resource": "*", "effect": "deny" }],
     "policies": [
       { "action": "tool.use", "resource": "*", "effect": "deny" },
       { "action": "mcp.use", "resource": "*", "effect": "deny" },
       { "action": "plugin.use", "resource": "*", "effect": "deny" },
       { "action": "skill.use", "resource": "*", "effect": "deny" },
       { "action": "websearch.use", "resource": "*", "effect": "deny" },
       { "action": "provider.use", "resource": "*", "effect": "deny" },
       { "action": "provider.use", "resource": "poc-local", "effect": "allow" }
     ],
     "agents": {
       "trace-analysis": {
         "mode": "primary",
         "system": "Analiza solo el contexto aprobado y devuelve JSON; sin herramientas.",
         "permissions": [{ "action": "*", "resource": "*", "effect": "deny" }]
       }
     },
     "providers": {
       "poc-local": {
         "package": "@opencode/ai/providers/openai-compatible",
         "settings": { "baseURL": "http://127.0.0.1:<puerto-proveedor>/v1" },
         "models": { "poc-model": { "name": "POC local" } }
       }
     },
     "media": {
       "image": {
         "auto_resize": false,
         "max_width": 32768,
         "max_height": 32768,
         "max_base64_bytes": 47185920
       }
     },
     "plugins": [],
     "mcp": { "servers": {} }
   }
   ```
   Usa `/etc/opencode` vacío en la imagen/contenedor (no montes configuración
   del sistema) y comprueba que no existan `AGENTS.md`, `.opencode/`, plugins,
   MCP ni `$TMP/config/opencode` con datos previos.
3. Arranca en primer plano, sin shell y con el entorno anterior:
   `/run/opencode serve --hostname 127.0.0.1 --port 0` (stdout solo para obtener
   la URL `http://127.0.0.1:<puerto>`; no registres el password ni la salida
   cruda). Mata el grupo de procesos al terminar y borra `TMP`.
4. Comprueba por HTTP con Basic auth (`opencode:<password>`):
   - `GET /api/info`: 200 con auth; 401 sin auth o password incorrecto.
   - `POST /api/session`: sesión con agente `trace-analysis`, modelo
     `poc-local/poc-model` y `location.directory` vacío.
   - `POST /api/session/:id/prompt`: texto con contexto aprobado y `files` con
     un `data:image/png;base64,...` sintético 4×3. Verifica en el proveedor
     simulado que recibió `tools` vacío/ausente, ninguna conexión fuera de
     `127.0.0.1`, la imagen con el SHA-256 original y sin resize.
   - Espera (`/api/experimental/session/:id/wait`), lee mensajes, ensambla el
     texto final y valida la respuesta y citas con el helper Rust real de TRACE.
   - Repite con PNG >20 MiB (rechazo de tamaño), hash alterado en el cliente,
     config sin `plugin.use` (debe fallar cerrado), y config/archivo de proyecto
     centinela (no debe ejecutarse). Mata el servidor y borra `TMP`; comprueba
     que no quedan hijos, sesiones ni archivos fuera del temporal.
5. Solo si todo lo anterior pasa **en el entorno aislado** puede proponerse una
   implementación de adaptador; este documento no habilita el proveedor.

## Límites de esta guía

- No sustituye la prueba real: el host actual queda bloqueado y no se ejecutó
  OpenCode 2.6.7 real, por lo que los contratos HTTP reales y la configuración
  del proveedor personalizado siguen sin verificar.
- No resuelve la autenticación real ni la falta de esquema de salida nativo; la
  respuesta se valida después con TRACE.
- El bloqueo depende de la garantía de red del entorno (contenedor sin red o
  namespace con solo `lo`); no uses esta guía en un host con interfaces
  externas ni cambies firewall/permisos del sistema para forzarlo.
