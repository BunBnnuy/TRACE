# POC offline TRACE–OpenCode HTTP v2.6.7 (simulada)

Prueba de concepto reproducible y aislada de la vía HTTP propuesta en
`logs/opencode-public.md`. **No ejecuta el binario OpenCode, no conecta
producción, no habilita el proveedor `opencode`, no usa modelos, credenciales,
perfiles reales, escritorio ni red externa.** Todo el tráfico es loopback
(`127.0.0.1`) entre procesos/módulos de la propia prueba.

## Qué es real y qué es simulado

| Pieza | Naturaleza | Qué demuestra / qué no |
| --- | --- | --- |
| Paquete sintético, `IncidentPackage`, `prepare_model_input` | **Real** (`trace-evidence`, `trace-incident`, `trace-analysis`) | Genera una entrada aprobada con PNG sintético, contexto y citas reales. |
| `ApprovedAnalysis::approve` y `validate_response_json` | **Real** (`trace-runner`, `trace-analysis`) | Rechaza alteraciones de bytes/SHA-256/ID de imagen y valida estrictamente `ModelResponse` y citas. |
| Servidor OpenCode escuchando en loopback | **Simulado** (`mock-opencode.mjs`) | Imita rutas, límites y compuertas del informe: `/api/info`, `/api/session`, `/prompt`, `/wait`, `/message`, `DELETE`, auth Basic, DB en memoria, `data:` URL inline, límite de 20 MiB, agente con permisos deny y políticas. No es OpenCode ni prueba su comportamiento real. |
| Proveedor `/v1/chat/completions` | **Simulado** (`mock-provider.mjs`) | Devuelve respuestas deterministas y registra herramientas/imágenes recibidas. No hay modelo ni credenciales. |
| Endpoint `/__poc/state` | **Simulado, solo prueba** | Instrumentación para inspeccionar el mock; no existe en OpenCode real. |
| `assertIsolatedEnvSpec` | **Especificación simulada** | Comprueba que el entorno descrito por la POC sería aislado; no arranca OpenCode ni valida su cargador real de configuración. |

Un resultado verde significa que el flujo propuesto es coherente con los
contratos reales de TRACE y que el arnés detecta los negativos simulados. **No
significa que OpenCode 2.6.7 real ofrezca ya la garantía de cero herramientas,
imágenes exactas, sesión efímera ni autenticación aislada.**

## Requisitos y comandos

Requiere Node.js `>=22.12` (solo módulos incorporados), `cargo`/`rustc` y las
crates ya cacheadas por el repositorio. No ejecuta `npm install` ni `cargo
install`; el build Rust usa `--locked --offline` y `CARGO_NET_OFFLINE=true`.

Desde la raíz del repositorio (PowerShell):

```powershell
node tests\opencode-compat\run-opencode-compat-tests.mjs
```

El script compila el helper Rust en
`tests/opencode-compat/contract-helper/target` (ignorado por git; se puede
redirigir con `TRACE_OPENCODE_POC_TARGET_DIR`), ejecuta las pruebas, elimina su
directorio temporal y termina con código distinto de cero si algo falla.

Verificación de espacios/errores de diff de esta ruta:

```powershell
git diff --check -- tests/opencode-compat
git diff --cached --check -- tests/opencode-compat
```

### Compuerta para el binario real (solo preflight)

El host Windows actual **no puede garantizar red exclusivamente loopback sin
cambiar firewall/red/sistema**, así que el binario real OpenCode 2.6.7 **no se
arrancó**. La compuerta opt-in comprueba plataforma Linux, usuario no root,
interfaz única `lo`, ausencia de rutas por defecto/no-loopback, flags explícitos
y pin SHA-256 del binario; por defecto bloquea con salida 78 y no lee ni ejecuta
el binario:

```powershell
node tests\opencode-compat\check-real-opencode-isolation.mjs
```

La guía reproducible para un contenedor/namespace Linux desechable con solo
loopback está en [`REAL-OPENCODE-ISOLATED.md`](REAL-OPENCODE-ISOLATED.md).

### Arnés Docker real (opt-in, validado en este host)

La ruta Docker ejecuta el binario Linux real 2.6.7 dentro de un contenedor
desechable con `--network none`, usuario `1000:1000`, `--read-only`,
`--cap-drop ALL`, `--security-opt no-new-privileges`, sin puertos publicados,
sin socket Docker, sin perfiles y montando solo un staging mínimo de la prueba
y un directorio de salida temporal. Sin `TRACE_OPENCODE_REAL_DOCKER_OPT_IN=1`
el arnés se bloquea (salida 78) antes de llamar a Docker.

Preparación separada (red pública solo para la imagen Node oficial fijada por
digest y el paquete npm público `@opencode/cli-linux-x64@2.6.7`, con
verificación SHA-512/SHA-1 del tarball y SHA-256 del binario; no envía datos
del proyecto):

```powershell
$env:TRACE_OPENCODE_DOCKER_PREP_OPT_IN = '1'
try { node tests\opencode-compat\prepare-real-opencode-image.mjs } finally {
  Remove-Item Env:TRACE_OPENCODE_DOCKER_PREP_OPT_IN
}
```

Ejecución real aislada:

```powershell
$env:TRACE_OPENCODE_REAL_DOCKER_OPT_IN = '1'
try { node tests\opencode-compat\run-real-opencode-docker.mjs } finally {
  Remove-Item Env:TRACE_OPENCODE_REAL_DOCKER_OPT_IN
}
```

El arnés levanta el proveedor simulado local dentro del contenedor, arranca
`opencode serve` en loopback, comprueba auth 401/200, sesión y agente
`trace-analysis`, prompt con PNG sintético inline, ausencia de herramientas en
el request al proveedor, digest exacto, rechazo HTTP de un adjunto >20 MiB,
ignorado de un plugin/instrucción centinela de proyecto, ensambla la respuesta
y la valida con el helper Rust real de TRACE. Al terminar retira solo su
contenedor propio y su temporal. Requiere Docker local ya iniciado; no inicia
ni detiene el motor ni toca contenedores ajenos.

## Casos cubiertos

1. **Fixture real y aprobación:** construye un paquete sintético, selecciona
   `image:shot-inicial` y un log, comprueba límites reales de TRACE
   (32 MiB/imagen, 64 MiB agregados, 64 KiB respuesta), y verifica que
   `ApprovedAnalysis::approve` acepta la vista previa y rechaza bytes, SHA-256
   o `evidence_id` alterados.
2. **HTTP feliz simulado:** envía un PNG sintético inline como `data:image/png`,
   usa un agente con `permissions` deny `*` y políticas deny, comprueba que el
   proveedor simulado recibe `tools: []`, la imagen con el SHA-256 aprobado y el
   contexto sin cambios; ensambla la respuesta troceada y la valida con
   `ApprovedAnalysis::validate_response_json`.
3. **Tamaños y hash:** rechaza en el cliente un PNG con hash alterado y un
   payload de `20 MiB + 1` (el límite HTTP simulado es 20 MiB; TRACE permite 32
   MiB); el servidor simulado rechaza el payload sobredimensionado con
   `attachment_too_large` y un PNG inválido con `invalid_png`, sin llamar al
   proveedor.
4. **Respuesta y citas estrictas (contratos reales):** pasa por HTTP respuestas
   con Markdown, campo extra, campo obligatorio ausente, cita inventada, cita
   duplicada, `findings` vacío, observación basada solo en anotación y exceso de
   tamaño; el helper Rust real devuelve los códigos estáticos esperados
   (`invalid_response_json`, `unknown_evidence_id`, `invalid_response`).
5. **Negativos de permisos/configuración:** una configuración simulada sin
   `plugin.use` se marca no verificada y no llama al proveedor; una inyección
   deliberada de herramienta en el request al proveedor es detectada por la
   comprobación posterior del arnés (`provider_tools_not_empty`); se rechazan
   variantes del entorno aislado (DB persistente, falta de
   `OPENCODE_DISABLE_PROJECT_CONFIG`, ruta fuera del temporal, config inválida),
   URLs no loopback (sin intentar conexión) y autenticación Basic incorrecta.
6. **Compuerta de aislamiento real:** evaluación pura de flags, plataforma,
   UID, interfaces, rutas `/proc/net/{route,ipv6_route}`, pin SHA-256 del
   binario y ejecución bloqueada del script con un binario centinela que nunca
   se ejecuta.
7. **Arnés Docker real:** opt-in bloqueado por defecto, script de preparación
   bloqueado por defecto y plan de ejecución Docker verificado sin puertos,
   socket, privilegios ni montaje del repositorio completo.
8. **Limpieza:** el workspace sigue vacío, no quedan sesiones en el mock y el
   directorio temporal se elimina.

## Límites explícitos

- **No es OpenCode real.** No se ejecutó `opencode`, `serve`, `run` ni el SDK;
  no se comprobó el contrato exacto de respuestas/eventos del servidor real ni
  el filtrado efectivo de herramientas. El mock sigue el informe y el código
  público auditado, pero una prueba verde no sustituye la prueba de integración
  real con un binario fijado y verificado. La compuerta y la guía opt-in para
  un entorno Linux desechable con solo loopback están en
  `real-isolation.mjs`, `check-real-opencode-isolation.mjs` y
  `REAL-OPENCODE-ISOLATED.md`; en este host Windows el binario real queda
  bloqueado antes de arrancar.
- **Autenticación sin resolver.** Las credenciales guardadas de OpenCode viven
  en su SQLite; una base `:memory:` no las contiene. La POC no lee ni simula
  credenciales reales y no valida una solución de autenticación.
- **Límite de imagen.** La POC fija el tope HTTP en 20 MiB y desactiva
  `auto_resize` en la configuración simulada. No demuestra que OpenCode real
  conserve bytes/MIME ni que acepte los 32 MiB por PNG de TRACE; el arnés solo
  prueba el rechazo explícito del tamaño incompatible.
- **Sin esquema impuesto por el servidor.** La respuesta se valida después con
  TRACE; no hay `--json-schema`/salida estructurada nativa en esta ruta. Las
  respuestas negativas son generadas por el proveedor simulado.
- **Aislamiento de configuración no verificado contra el binario.** Las
  variables y compuertas de entorno son una especificación de la POC; quedan
  fuera la precedencia real de configuración administrada/Console, la carga
  efectiva de plugins/MCP y el comportamiento de red del servidor real.
- **Sin integración de producción.** No se modifican `trace-runner`,
  `src-tauri` ni el frontend y el proveedor OpenCode no se habilita.

## Archivos

- `run-opencode-compat-tests.mjs`: arnés y aserciones.
- `mock-opencode.mjs`, `mock-provider.mjs`: servidores loopback simulados.
- `poc-client.mjs`, `png-utils.mjs`, `constants.mjs`: cliente HTTP, validaciones
  de la POC y puertas de entorno/loopback.
- `real-isolation.mjs`, `check-real-opencode-isolation.mjs`,
  `REAL-OPENCODE-ISOLATED.md`: compuerta opt-in por defecto bloqueada y guía
  para un entorno Linux desechable aislado.
- `real-docker-plan.mjs`, `prepare-real-opencode-image.mjs`,
  `run-real-opencode-docker.mjs`, `run-real-opencode-container.mjs`: arnés
  Docker opt-in con dependencias públicas verificadas, ejecución aislada y
  validación posterior con TRACE.
- `contract-helper/`: binario Rust offline que usa los crates reales de TRACE;
  `Cargo.lock` fija las dependencias locales/cacheadas.
