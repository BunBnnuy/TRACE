# trace-runner — ejecución local restringida de análisis con Claude Code CLI

Biblioteca Rust independiente para preparar, aprobar y ejecutar análisis
locales sobre una vista previa de `trace-analysis` (base `adab967`).

Estado de los proveedores:

- **Claude Code CLI 2.1.347: habilitado.** Existe y se implementa un modo
  documentado sin herramientas (`--tools ""` combinado con `--restricted`,
  `--safe-mode`, `--strict-mcp-config`, `--disable-slash-commands`,
  `--no-chrome`, `--permission-prompts none`, etc.). El adaptador comprueba en
  tiempo de ejecución que el binario seleccionado anuncia las opciones antes de
  lanzar nada.
- **Codex CLI 0.180.0: bloqueado.** `codex features list` y
  `codex debug prompt-input` muestran que `--disable` de las funciones
  conocidas no deja cero herramientas (véase [Codex y OpenCode](#codex-y-opencode)).
  `CodexRunner::run` devuelve siempre `RunnerError::RestrictedModeUnavailable`
  antes de crear temporales o procesos.
- **OpenCode 2.6.7: contrato, respuestas, flujo local de prueba en loopback y
  supervisor experimental deshabilitado en producción.** Se implementa
  `OpenCodeHttpContract` para construir la configuración y los cuerpos JSON
  validados por el arnés aislado, con PNG inline acotado y sin herramientas, la
  interpretación estricta de respuestas (`parse_session_response`,
  `parse_prompt_response`, `interpret_messages_response`) que valida respuesta
  y citas con `ApprovedAnalysis`, `OpenCodeSessionFlow` sobre `reqwest`
  bloqueante con destinos exclusivamente `http://127.0.0.1:<puerto>`,
  autenticación local de prueba, sin TLS/proxy/redirecciones y con limpieza de
  sesión, y `OpenCodeServeSupervisor` experimental para el ciclo de vida de un
  proceso `serve` **solo en pruebas con un hijo nativo sintético**. El
  supervisor experimental genera la contraseña efímera con el CSPRNG del
  sistema, verifica en Windows la propiedad del listener TCP loopback por PID
  del hijo vivo y, antes de escribir cabeceras o evidencias, comprueba que la
  conexión TCP ya establecida pertenece a ese hijo mediante tupla local/remota
  y PID vivo; aun así permanece deshabilitado en producción. El proveedor sigue
  bloqueado: el backend no invoca este flujo ni se habilitan credenciales
  reales, procesos OpenCode, Docker o red externa.

- Solo biblioteca: no incluye binario, CLI, Tauri, hooks de escritorio ni
  registros. La ejecución real solo ocurre cuando el llamador invoca
  explícitamente `ClaudeRunner::run`.
- `#![forbid(unsafe_code)]` en `trace-runner`. El job object de Windows usa
  `win32job` (API segura, licencia MIT OR Apache-2.0); la única consulta FFI
  nueva (`GetExtendedTcpTable`) queda aislada en el crate local
  `crates/trace-win-net`.
- No escribe imágenes ni rutas del paquete en el entorno temporal; el único
  archivo que puede crear es el árbol temporal vacío de trabajo/`tmp`, que se
  elimina al soltarse incluso ante errores, cancelación o plazo agotado.

## Verificación local y documentación oficial

Solo se invocaron opciones de ayuda/versión y utilidades locales que no llaman
a ningún modelo. No se envió contenido, no se ejecutaron modelos reales y no se
leyeron credenciales.

- `C:\Users\Admin\.local\bin\claude.exe --version` →
  `2.1.347 (Claude Code)`.
- `claude.exe --help` confirma: `--tools` (`""` para ninguna herramienta),
  `--restricted`, `--safe-mode`, `--strict-mcp-config`,
  `--disable-slash-commands`, `--no-chrome`, `--no-session-persistence`,
  `--permission-prompts` (`none`), `--print`, `--input-format`
  (`stream-json`), `--output-format` (`json`/`stream-json`), `--verbose`,
  `--json-schema`, `--model` y `--effort` (`low`, `medium`, `high`, `xhigh`,
  `max`).
- Comprobación real reportada con Claude Code 2.1.347: `--input-format
  stream-json` exige `--output-format stream-json`, y este exige `--verbose`
  (`Error: --input-format=stream-json requires output-format=stream-json.`).
  Con `--output-format stream-json --verbose`, `stdout` es NDJSON con eventos
  `system/ui_invalidate`, `system/init` (`tools=["StructuredOutput"]`,
  `mcp_servers=[]`, `skills=[]`, `slash_commands=[]`), `assistant`, `user` y
  un único `result` final con `subtype=success`, `is_error=false` y
  `structured_output`; el flujo repite la respuesta en `assistant` y en
  `result` (`result` y `structured_output`).
- Documentación pública oficial de Claude Code (headless/Agent SDK, referencia
  CLI, salidas estructuradas y directorio `.claude`): confirma `--print` con
  `--input-format stream-json`, mensajes de usuario con bloques de texto e
  imagen `base64`, salida con `--output-format stream-json --verbose` y
  `--json-schema`, cuyo evento final `result` incluye `structured_output`; los
  esquemas que declaren versiones posteriores a draft-07 se rechazan, por eso
  el esquema del adaptador no declara `$schema`.
- `codex-cli 0.180.0`: `--version`, `features list`,
  `debug prompt-input --help` y una ejecución local de
  `debug prompt-input --disable shell_tool --disable view_image --disable apps --disable plugins --disable hooks --disable computer_use --disable browser_use --disable code_mode_host` en un directorio temporal vacío. No llamó a ningún modelo.
- `opencode v2.6.7`: `--version`, `--help`, `run --help`, documentación pública
  oficial de herramientas/permisos/agentes y validación aislada del contrato
  HTTP en contenedor `--network none` contra proveedor simulado (sin modelo ni
  credenciales). No se implementa adaptador ni transporte.

## Flujo de uso

```rust
use std::path::Path;
use trace_analysis::{AnalysisRequest, IncidentPackage};
use trace_runner::{
    ApprovedAnalysis, CancellationToken, ClaudeEffort, ClaudeExecutable, ClaudeRunner,
    RunLimits, RunnerError,
};

fn ejecutar() -> Result<(), RunnerError> {
    let package = IncidentPackage::open(Path::new("trace-incident-S"))?;
    // Selección explícita: vacía por defecto; solo se aprueba lo elegido.
    let request = AnalysisRequest::new().with_screenshot("shot-inicial");
    let preview = package
        .prepare_model_input(&request)
        .map_err(RunnerError::from)?;

    // Reverifica SHA-256, PNG completo, dimensiones, observaciones e índice.
    let approved = ApprovedAnalysis::approve(preview)?;

    // Ruta absoluta explícita a un ejecutable nativo; nunca se busca en PATH.
    let executable = ClaudeExecutable::select(Path::new(
        r"C:\Users\<usuario>\.local\bin\claude.exe",
    ))?;
    let runner = ClaudeRunner::new(executable)
        .with_model("sonnet")?
        .with_effort(ClaudeEffort::High);

    let mut limits = RunLimits::default();
    // Por defecto 180 s; máximo duro 600 s.
    limits.wall_timeout = std::time::Duration::from_secs(180);
    let cancel = CancellationToken::new();

    let outcome = runner.run(&approved, &limits, &cancel)?;
    // outcome.response ya está validada con ApprovedAnalysis/trace-analysis.
    let _ = outcome.metadata;
    Ok(())
}
```

La respuesta también se puede validar de forma independiente con
`approved.validate_response_json(json)` o `approved.validate_response(&respuesta)`.

## API pública

### `ApprovedAnalysis`

- `ApprovedAnalysis::approve(preview: ModelInputPreview) -> Result<Self, RunnerError>`
  - Toma posesión de la vista previa de `trace-analysis`.
  - Comprueba esquema/versión del contexto, serializa el JSON compacto y exige
    `1..=1 MiB`.
  - Rechaza más de 16 imágenes o más de 64 MiB agregados.
  - Para cada imagen seleccionada comprueba: MIME `image/png`, SHA-256 actual
    frente al declarado, cabecera PNG/IHDR, dimensiones dentro de `1..=32768`,
    decodificación PNG completa con límite de 128 MiB, identificador seguro y
    correspondencia exacta uno-a-uno con `observations.images` y
    `evidence_index`. Rechaza imágenes o entradas de índice no aprobadas.
  - No expone mutabilidad sobre la vista previa ni sobre los bytes.
- `context_json() -> &str`, `context_sha256() -> &str`.
- `selected_image_count() -> usize`,
  `selected_image_digests() -> impl Iterator<Item = &str>`,
  `selected_image_evidence_ids() -> impl Iterator<Item = &str>`.
- `validate_response_json(&str) -> Result<ModelResponse, RunnerError>` y
  `validate_response(&ModelResponse) -> Result<(), RunnerError>`: delegan en
  `trace-analysis`; validan esquema estricto, límites, tipos y citas exactas
  contra `evidence_index`. Los errores no incluyen texto de la respuesta ni IDs
  inventados.

### `ClaudeExecutable`, `ClaudeRunner` y opciones

- `ClaudeExecutable::select(path: &Path) -> Result<Self, RunnerError>`:
  - Exige ruta absoluta no vacía, archivo regular, sin enlaces simbólicos ni
    puntos de reanálisis.
  - Verifica cabecera nativa PE (`MZ` + firma `PE\0\0`), ELF o Mach-O; rechaza
    scripts, `.cmd`, `.bat`, `.ps1`, `.sh`, etc.
  - Calcula y expone SHA-256 y tamaño; no ejecuta nada.
  - `path()`, `bytes()`, `sha256()`. `Debug` no muestra la ruta.
- `ClaudeRunner::new(executable)`, `executable()`.
- `with_model(model: &str) -> Result<Self, RunnerError>`: opcional; valida 1 a
  128 caracteres ASCII seguros (`[A-Za-z0-9._:/@-\[\]]` empezando por letra o
  dígito). Alias como `sonnet`, `opus`, `haiku`, `fable` o nombres completos.
  Rechaza vacío, espacios, controles, Unicode, longitud excesiva o prefijo `-`
  con `invalid_model`.
- `with_effort(ClaudeEffort) -> Self`: opcional; `ClaudeEffort::{Low, Medium,
  High, XHigh, Max}` y `ClaudeEffort::parse(&str)`/`FromStr` validan
  únicamente `low`, `medium`, `high`, `xhigh`, `max`; otro valor devuelve
  `invalid_effort`.
- `model()`, `effort()`, `capability()` (
  `claude_isolation_capability()`).
- `ClaudeRunner::run(&approved, &limits, &cancel) -> Result<RunOutcome, RunnerError>`:
  1. Valida `RunLimits` y cancelación temprana.
  2. Crea el entorno temporal; el subdirectorio `work` está vacío y es el `cwd`
     del proceso principal.
  3. Ejecuta `claude --help` en un temporal aislado con plazo de 10 s y salida
     acotada (256 KiB `stdout`, 64 KiB `stderr`), y comprueba que aparecen como
     tokens todas las `CLAUDE_REQUIRED_HELP_OPTIONS`. Si falta una opción
     devuelve `RestrictedOptionsMissing { option }` sin lanzar el análisis. Si
     el proceso `--help` termina con código distinto de cero devuelve
     `HelpProcessFailed { exit_code }` (`help_process_failed`), distinto del
     fallo del proceso principal (`ProcessFailed` / `process_failed`), sin
     incluir su salida ni argumentos.
  4. Construye un único mensaje de usuario `stream-json` con el contexto
     aprobado y las imágenes PNG en base64 en línea; cada imagen va precedida
     por un bloque de texto con
     `IMAGEN ADJUNTA N: evidence_id=...; sha256=...` que declara que esa imagen
     corresponde exclusivamente a ese `evidence_id`. No escribe imágenes ni
     rutas del paquete en disco ni en argumentos.
  5. Reverifica el SHA-256 completo del ejecutable inmediatamente antes de
     lanzar el proceso principal (también antes de `--help`), dentro del
     conducto y justo antes de `spawn`.
  6. Lanza Claude con el perfil restringido y límites de tiempo/salida.
  7. Exige código de salida 0 y analiza `stdout` como NDJSON acotado línea a
     línea:
     - rechaza líneas vacías intermedias, JSON inválido, elementos no objeto o
       eventos sin `type` con `response_envelope_invalid` estático;
     - exige exactamente un evento `system/init` antes del resultado, con
       `tools` ausente de herramientas distintas de `StructuredOutput` (vacío o
       solo `StructuredOutput`) y `mcp_servers` vacío; si no, rechaza;
     - exige exactamente un evento `result`, que debe ser el último; cualquier
       evento o línea posterior se rechaza;
     - ignora sin conservar los demás eventos (`system/ui_invalidate`,
       `assistant`, `user`, etc.);
     - exige en `result` `subtype == "success"`, `is_error == false`,
       `structured_output` objeto y tamaño serializado `<=
       max_response_bytes` (máximo 64 KiB), y valida ese objeto con
       `ApprovedAnalysis::validate_response_json`.
  8. Devuelve `RunOutcome` (respuesta validada y metadatos) y elimina el
     temporal. Cualquier error, cancelación o plazo agotado también elimina el
     temporal.
- `ClaudeRunner::run_with_diagnostic(&approved, &limits, &cancel) -> Result<RunOutcome, ClaudeRunFailure>`:
  variante segura para diagnóstico que conserva el mismo flujo y errores que
  `run`. `ClaudeRunFailure` expone `error()`/`into_error()` con el
  `RunnerError` existente y `process_failure() -> Option<ProcessFailureDiagnostic>`
  solo cuando falla el proceso principal. El diagnóstico contiene únicamente
  `exit_code: Option<i32>` y `category: Option<ProcessFailureCategory>`;
  `category_code()` devuelve `authentication`, `permission`, `rate_limit`,
  `billing`, `invalid_request`, `model`, `server`, `structured_output`,
  `execution_limit`, `startup` o `unknown`. La categoría es un diagnóstico
  estático acotado, no una prueba de la causa raíz, y se deriva solo de señales
  estructuradas NDJSON de `stdout` con listas cerradas:
  - `type="error"` o `type="result"` con `is_error=true` y `error.type` de la
    lista histórica (`authentication_error`, `permission_error`,
    `rate_limit_error`) o de las categorías oficiales documentadas;
  - `assistant.error` de la lista oficial (`authentication_failed`,
    `oauth_org_not_allowed`, `account_on_hold`, `billing_error`, `rate_limit`,
    `overloaded`, `invalid_request`, `model_not_found`, `server_error`,
    `max_output_tokens`, `cloud_credential_error`; `unknown` no clasifica);
  - `result` con `is_error=true`: `subtype` de la lista oficial,
    `api_error_status` de la lista cerrada de códigos HTTP admitidos,
    `terminal_reason` de la lista oficial y `startup_failure_reason` de la
    lista oficial de motivos de arranque.
  - `system/api_retry` se ignora para la categoría final porque un reintento
    transitorio no demuestra la causa del fallo; si solo aparece ese evento, la
    categoría es `unknown`. Cualquier valor estructurado desconocido o
    malformado y cualquier conflicto entre categorías reconocidas produce
    `unknown`. No se inspecciona `stderr`, no se guarda ni expone la salida, no
    se infiere la causa por duración ni por código de salida, y el contrato
    `process_failed` de `ClaudeRunner::run`/`RunnerError` permanece intacto. El
    ejecutor del backend conserva este diagnóstico en memoria solo para el
    smoke opt-in.
- `CLAUDE_REQUIRED_HELP_OPTIONS`, `CLAUDE_INHERITED_ENV_VARS`,
  `CLAUDE_RESPONSE_JSON_SCHEMA`, `VERIFIED_CLAUDE_CLI_VERSION`,
  `ClaudeIsolationCapability`, `ProcessFailureDiagnostic`,
  `ProcessFailureCategory` y `claude_isolation_capability()` son públicos.

### Perfil restringido de Claude Code

Argumentos fijos (sin shell, sin `cmd.exe`/PowerShell):

```text
--print
--input-format stream-json
--output-format stream-json
--verbose
--json-schema <esquema JSON fijo del adaptador sin maxItems>
--tools ""                         # ninguna herramienta integrada
--restricted                      # sin ajustes de usuario/proyecto/locales, sin red/WebFetch
--safe-mode                       # desactiva CLAUDE.md, skills, plugins, hooks, MCP, comandos, agentes...
--strict-mcp-config               # ignora MCP de .mcp.json/~/.claude.json/plugins; sin --mcp-config
--disable-slash-commands          # desactiva skills y comandos
--no-chrome
--no-session-persistence          # no guarda transcripción de la sesión
--permission-prompts none         # nada que pida permiso se queda esperando
[--model <validado>]
[--effort <low|medium|high|xhigh|max>]
```

No se pasa `--bare` porque desactiva la autenticación OAuth/keychain existente
del usuario. `--safe-mode` y `--restricted` sí conservan la autenticación
normal del CLI.

El esquema de transporte `CLAUDE_RESPONSE_JSON_SCHEMA` no incluye `maxItems`,
porque la documentación oficial de salida estructurada no admite restricciones
de array más allá de `minItems` 0/1. Los límites locales de 32 hallazgos, 8
citas por hallazgo y 16 limitaciones siguen aplicándose de forma estricta en la
validación posterior con `trace-analysis`; el esquema de Codex y el contexto
aprobado no cambian.

### Autenticación y lista blanca de entorno

TRACE **nunca lee, copia, descifra ni registra credenciales**. El proceso hijo
se lanza con `env_clear()` y solo recibe las variables de ruta mínimas para que
el propio CLI encuentre la sesión/configuración que el usuario ya tiene en su
perfil, más sobrescrituras fijas de temporal/color/locale:

- Windows (`CLAUDE_INHERITED_ENV_VARS`): `USERPROFILE`, `APPDATA`,
  `LOCALAPPDATA`, `HOMEDRIVE`, `HOMEPATH`, `SystemRoot`, `WINDIR`,
  `SystemDrive`, `ComSpec`, `PATHEXT`, `ProgramData`, `ProgramFiles`,
  `ProgramFiles(x86)`, `NUMBER_OF_PROCESSORS`, `PROCESSOR_ARCHITECTURE`, `OS`,
  `USERNAME` (solo si existen y no están vacías).
- Otros sistemas: `HOME`, `USER`, `LOGNAME`, `XDG_CONFIG_HOME`,
  `XDG_DATA_HOME`, `XDG_CACHE_HOME`.
- Sobrescrituras siempre fijadas al temporal: `TEMP`, `TMP`, `TMPDIR`,
  `CLAUDE_CODE_TMPDIR`; y valores fijos `NO_COLOR=1`, `TERM=dumb`, `LANG=C`,
  `LC_ALL=C`, `CLAUDE_CODE_DISABLE_NONESSENTIAL_TRAFFIC=1`,
  `DISABLE_AUTOUPDATER=1`.

No se heredan `PATH`, `ANTHROPIC_API_KEY`, `ANTHROPIC_AUTH_TOKEN`,
`ANTHROPIC_BASE_URL`, `CLAUDE_CODE_OAUTH_TOKEN`, `CLAUDE_CONFIG_DIR`,
`OPENAI_API_KEY`, variables `AWS_*`/`GOOGLE_*`/`AZURE_*`, proxies,
`RUST_BACKTRACE`, `CODEX_HOME` ni ninguna otra variable de proveedor o
configuración de agente. La comprobación de `--help` usa además un
`HOME`/`USERPROFILE`/`APPDATA`/`LOCALAPPDATA` temporal aislado y solo conserva
`SystemRoot`/`WINDIR`/`SystemDrive` del sistema, más los mismos valores fijos.

### `CodexExecutable` y `CodexRunner`

- `CodexExecutable::select(path)` conserva la misma verificación nativa y
  SHA-256 que `ClaudeExecutable`; `path()`, `bytes()`, `sha256()`.
- `CodexRunner::new(executable)`, `executable()`, `capability()`,
  `codex_isolation_capability()`, `BLOCKED_REASON`, `RESPONSE_JSON_SCHEMA`.
- `CodexRunner::run(...)` devuelve **siempre**
  `Err(RunnerError::RestrictedModeUnavailable)` antes de crear temporales o
  lanzar procesos. El conducto y el perfil endurecido de Codex solo se
  ejercitan con procesos nativos simulados en pruebas; no hay ruta de
  producción que ejecute Codex.

### Límites, cancelación y errores

- `RunLimits`: `wall_timeout` por defecto **180 s**, mínimo 100 ms, máximo
  **600 s**; `max_stdout_bytes` por defecto **1 MiB**, máximo duro **2 MiB**
  (el flujo NDJSON repite la respuesta en `assistant` y `result`, de modo que
  una respuesta válida de 64 KiB cabe con holgura); `max_stderr_bytes` por
  defecto 128 KiB, máximo 256 KiB; `max_response_bytes` por defecto y máximo
  64 KiB. `validate()` rechaza valores fuera de rango.
- `CancellationToken`: `new()`, `cancel()`, `is_cancelled()`; seguro entre
  hilos. Se sondea cada 10 ms y al cancelar se termina el árbol completo.
- `RunMetadata`: código de salida, duración, bytes contados de `stdout`,
  `stderr` y respuesta, imágenes adjuntadas y número de citas. No contiene
  contenido.
- `RunOutcome`: `response` validada y `metadata`; su `Debug` solo muestra
  metadatos.
- `RunnerError` tiene códigos ASCII estables mediante `code()` y mensajes fijos
  en español. No contiene rutas locales, entorno, contenido de evidencia,
  respuestas, salida del proceso ni IDs citados. Códigos principales:
  `invalid_executable_path`, `executable_not_regular`, `executable_not_native`,
  `executable_inspection_failed`, `executable_changed`,
  `restricted_options_missing`, `restricted_mode_unavailable`, `invalid_model`,
  `invalid_effort`, `invalid_limits`, `request_encoding_failed`,
  `stdin_too_large`, `context_too_large`, `too_many_selected_images`,
  `selected_image_bytes_exceeded`, `selected_image_reverification_failed`,
  `approved_input_mismatch`, `temp_workspace_failed`, `temp_io_error`,
  `process_spawn_failed`, `process_wait_failed`, `process_timed_out`,
  `process_cancelled`, `process_output_limit_exceeded`, `help_process_failed`,
  `process_failed`, `response_too_large`, `response_missing`,
  `response_not_regular`, `response_read_failed`, `response_envelope_invalid`,
  `opencode_image_too_large`, `opencode_images_total_too_large`,
  `opencode_request_too_large`, `opencode_contract_invalid`,
  `opencode_response_invalid`, `opencode_flow_invalid`,
  `opencode_flow_transport_failed`, `opencode_flow_timeout`,
  `opencode_flow_cancelled`, `opencode_flow_cleanup_failed`,
  `opencode_supervisor_invalid` y los códigos estáticos de `AnalysisError`. Los
  errores de contrato, respuesta, flujo y supervisor OpenCode solo contienen
  códigos, límites o motivos estáticos; nunca contexto, imágenes, Base64,
  rutas, IDs de sesión/mensaje, texto de respuesta, credenciales, cabeceras,
  salida del proceso ni proveedores/modelos recibidos.
- Razones estáticas de `response_envelope_invalid`: `empty_stdout`,
  `invalid_line`, `event_not_object`, `missing_event_type`, `duplicate_init`,
  `init_tools_invalid`, `init_tool_not_allowed`,
  `init_mcp_servers_invalid`, `init_mcp_servers_not_empty`, `missing_init`,
  `missing_result`, `duplicate_result`, `event_after_result`, `not_success`,
  `result_is_error`, `missing_structured_output`,
  `structured_output_not_object`, `structured_output_encode`,
  `structured_output_utf8`. El texto del resultado, `result`, `stderr`, las
  líneas NDJSON o los eventos nunca se incluyen en el error.

## Conducto de proceso de producción

`src/process.rs` es código de producción reutilizable por todos los
adaptadores y por la comprobación de ayuda:

- Sin shell: `Command::new` directo al ejecutable verificado, argumentos como
  `OsString` separados, `env_clear()` + lista blanca explícita.
- Windows: `CREATE_NO_WINDOW` y job object de `win32job 2.1.0` con
  `limit_kill_on_job_close()`. El hijo se asigna al job y cerrar el handle del
  job termina el árbol completo (hijo y descendientes) al cancelar, vencer el
  plazo, exceder un límite, finalizar con éxito o soltar por error. Si no se
  puede crear/asignar el job se falla cerrado con `process_spawn_failed` y se
  termina el hijo.
- `stdin` se escribe en un hilo y se cierra al terminar; `stdout`/`stderr` se
  leen en hilos con contadores estrictos (`> max` dispara terminación). Solo se
  conserva `stdout` acotado cuando el adaptador lo pide (`capture_stdout`);
  `stderr` nunca se conserva y nada de salida aparece en errores o `Debug`.
  En un fallo del proceso principal, el diagnóstico seguro solo deriva del
  `stdout` ya acotado una categoría estática permitida si hay una señal NDJSON
  inequívoca; no guarda ni expone el contenido.
- Antes de `spawn` se ejecuta una comprobación de pre-lanzamiento (aquí la
  reverificación SHA-256); si falla no se lanza el proceso.
- Plazo de pared por defecto 180 s, máximo 600 s; sondeo de cancelación cada
  10 ms; límites de salida y respuesta; los hilos se unen tras terminar el
  árbol para evitar bloqueos por pipes heredados.
- `TempWorkspace` crea un directorio único bajo el temporal del sistema, con
  `work` vacío, `home` temporal para la ayuda y `tmp`; se elimina con
  `remove_dir_all` en `Drop`, también en rutas de error, cancelación y timeout.
- No se usa `unsafe`: `#![forbid(unsafe_code)]` se mantiene en todo el crate.

## Codex y OpenCode

### Codex CLI 0.180.0 — bloqueado

`codex features list` muestra activas, entre otras, `shell_tool`,
`view_image`, `apps`, `plugins`, `hooks`, `computer_use`, `browser_use`,
`code_mode_host`, `unified_exec`, `image_generation`, `in_app_browser`,
`browser_annotation_api`, `browser_use_external`, `browser_use_full_cdp_access`
y `shell_snapshot`. `codex debug prompt-input --help` confirma que existe
`--disable <FEATURE>`, pero al ejecutar localmente `debug prompt-input` con
`--disable shell_tool --disable view_image --disable apps --disable plugins
--disable hooks --disable computer_use --disable browser_use --disable
code_mode_host` el JSON resultante todavía expone herramientas:
`functions` con `exec` (orquestador de código JavaScript/code mode), `wait`,
`request_user_input_async`, `send_message_to_user_async`, `list_agent_models`;
`clock.sleep`; y `collaboration` con `followup_task`, `interrupt_agent`,
`list_agents`, `send_message`, `spawn_agent` y `wait_agent`. Además no hay
opción documentada que impida leer rutas absolutas del proyecto/secretos;
`--sandbox read-only` solo limita escrituras. Por ello no se puede demostrar
cero herramientas de archivos/comandos/red/escritorio y **Codex sigue
bloqueado**.

### OpenCode 2.6.7 — contrato y respuestas HTTP offline (sin adaptador)

`opencode run --help` no ofrece ninguna opción de herramientas/desactivación
global ni un modo de configuración estricto. La documentación pública oficial
de OpenCode V2 describe reglas de permisos (`deny`) por agente/acción y
plugins/MCP, pero no un modo CLI documentado que elimine todas las herramientas
integradas, MCP, plugins y acciones personalizadas ni que aísle la
configuración del usuario/proyecto. Como no puede restringirse de forma
demostrable a cero herramientas, **no se implementa adaptador ni se habilita el
proveedor**.

Sí existe un contrato offline (`src/opencode.rs`) que traslada la construcción
de la petición HTTP 2.6.7 validada en el arnés aislado:

- `OpenCodeModel::new(provider_id, model_id)` valida una referencia segura.
- `OpenCodeRequestOptions::new(model, provider_base_url, workspace_directory)`
  exige URL loopback `http://127.0.0.1:<puerto>/v1` (sin proveedor real todavía)
  y un directorio de trabajo absoluto sin controles.
- `OpenCodeHttpContract::build(&approved, &options)` devuelve
  `config_json()` para `OPENCODE_CONFIG_CONTENT`, `session_create_json()` para
  `POST /api/session` y `prompt_json()` para `POST /api/session/:id/prompt`.
- La configuración fija agente `trace-analysis` con `permissions` deny `*`,
  `policies` deny para `tool.use`, `mcp.use`, `plugin.use`, `skill.use` y
  `websearch.use`, `plugins: []`, `mcp.servers: {}` y
  `media.image.auto_resize: false`; el proveedor local se declara sin
  credenciales y con paquete `@opencode/ai/providers/openai-compatible`.
- El prompt lleva el contexto aprobado y etiquetas `IMAGEN ADJUNTA N` con
  `evidence_id`/SHA-256; cada PNG viaja íntegro como
  `data:image/png;base64,...` con `source.type = "inline"`, sin rutas ni
  archivos temporales y sin redimensionar. No se envía ninguna herramienta ni
  esquema de salida nativo.
- Límites duros antes de codificar: 20 MiB por imagen
  (`OPENCODE_HTTP_MAX_ATTACHMENT_BYTES`), 64 MiB agregados
  (`OPENCODE_HTTP_MAX_TOTAL_IMAGE_BYTES`), 45 MiB Base64 por imagen y 96 MiB de
  cuerpo JSON (`OPENCODE_HTTP_MAX_PROMPT_BYTES`). Se reverifican identidad,
  SHA-256, cabecera y dimensiones PNG, y se calcula el tamaño exacto del cuerpo
  con Base64 antes de asignarlo. Cualquier exceso devuelve un error estático
  (`opencode_image_too_large`, `opencode_images_total_too_large`,
  `opencode_request_too_large`, etc.) sin codificar las imágenes.
- `Debug` del contrato solo muestra contadores/longitudes, nunca contenido.
- Sin transporte, proceso, socket ni red: no existe ruta de ejecución real ni
  cambio en la disponibilidad del proveedor `opencode` en el backend.

Interpretación estricta de respuestas (`src/opencode_response.rs`, también
offline y sin transporte):

- `parse_session_response(body) -> Result<OpenCodeSession, RunnerError>` exige
  sobre estricto `{data:{id:"ses_..."}}` (hasta 64 KiB); el ID debe ser ASCII
  seguro con prefijo `ses_`, no vacío y de hasta 128 caracteres. Se admiten
  campos extra dentro de `data`, no en la raíz.
- `parse_prompt_response(body, session) -> Result<OpenCodeTurn, RunnerError>`
  exige `{data:{id, type:"user", sessionID}}` (hasta 128 MiB) con `sessionID`
  idéntico al de la sesión creada, `type == "user"` y `role == "user"` si está
  presente. `id` puede ser el mensaje `msg_...` o un recibo `inb_...` de la
  admisión (forma usada por el mock compatible del arnés). Los sondeos reales
  no imprimieron los valores concretos de esta respuesta; el vínculo
  `sessionID`/tipo/rol se trata como requisito de contrato y se cubre con
  fixtures sintéticos. Si el ID es `msg_...`, el mensaje `user` de la página
  debe tener exactamente ese ID; si es `inb_...`, se acepta el único mensaje
  `user` `msg_...` de la página fresca de tres elementos.
- `interpret_messages_response(body, turn, approved) ->
  Result<OpenCodeValidatedResponse, RunnerError>` interpreta la página
  observada `{data:[idle, assistant, user], cursor:{previous,next}}` (hasta
  128 MiB, `previous`/`next` cadenas de hasta 4096 bytes o `null`) en orden
  descendente estricto, con exactamente tres mensajes de IDs `msg_...` únicos:
  - `idle`: `time.created` entero, resultado de éxito exacto
    `succeeded`, `completed` o `success`, y `error` ausente o `null`;
    cualquier otro resultado o error no nulo se rechaza (`idle_failed`).
  - `assistant`: `time.created`/`completed` enteros con
    `completed >= created`, `agent == "trace-analysis"`, `model` con
    `providerID`/`id` y `variant` opcional válidos, `finish == "stop"`, sin
    `error` no nulo, y `1..=64` partes de contenido; cada parte debe ser
    exactamente `{type:"text", text}`. Cualquier parte de herramienta se
    rechaza como `assistant_tool_part` y otras partes no texto como
    `assistant_non_text_part`; el texto concatenado no puede superar 64 KiB
    (`OPENCODE_HTTP_MAX_ASSISTANT_TEXT_BYTES`, error `response_too_large`).
  - `user`: ID de mensaje `msg_...` vinculado al turno, `time.created`,
    `text` no vacío y `files` opcional como array de hasta 16 objetos.
  - Si un mensaje incluye `role`, debe coincidir con su tipo
    (`idle`/`assistant`/`user`); si incluye `sessionID`, debe coincidir con el
    de la sesión. Los mensajes reales observados no incluían `sessionID`; los
    campos desconocidos en cualquier mensaje se rechazan.
- El JSON de las tres respuestas se parsea con rechazo de claves duplicadas
  (también anidadas) y datos posteriores; el texto JSON del asistente se
  reparsea estrictamente para rechazar claves duplicadas
  (`assistant_duplicate_json_key`) antes de delegar en
  `ApprovedAnalysis::validate_response_json`. Así se validan el esquema
  `ModelResponse`, sus límites, sus citas exactas contra `evidence_index` y la
  coherencia con el contexto aprobado, propagando los códigos estáticos de
  `trace-analysis` (`invalid_response_json`, `invalid_response`,
  `unknown_evidence_id`).
- `OpenCodeValidatedResponse` expone `response()`, `session_id()`, `turn_id()`
  (ID del mensaje `user` de la página), `assistant_message_id()`,
  `provider_id()`, `model_id()`, `citations()` y `response_bytes()`. Su `Debug`
  solo muestra longitudes y contadores; los `Debug` de sesión y turno tampoco
  exponen IDs.
- Errores estáticos nuevos: `opencode_response_invalid` con motivos como
  `invalid_json`, `invalid_session_response`, `invalid_session_id`,
  `invalid_prompt_response`, `invalid_turn_id`, `prompt_role_mismatch`,
  `session_mismatch`, `invalid_messages_envelope`, `invalid_cursor`,
  `incomplete_messages`, `extra_messages`, `duplicate_message`,
  `duplicate_message_id`, `ambiguous_message_order`, `invalid_message`,
  `invalid_message_role`, `invalid_message_id`,
  `unexpected_message_field`, `wrong_message_role`, `invalid_idle_time`,
  `idle_failed`, `invalid_user_time`, `invalid_user_message`, `turn_mismatch`,
  `assistant_incomplete`, `assistant_failed`, `agent_mismatch`,
  `invalid_assistant_model`, `assistant_invalid_content`,
  `assistant_content_too_large`, `assistant_invalid_part`,
  `assistant_tool_part`, `assistant_non_text_part` y
  `assistant_duplicate_json_key`. Los cuerpos excesivos y el texto excesivo
  usan `response_too_large` con el máximo estático correspondiente. Ningún
  error o `Debug` incluye texto libre, IDs, Base64, rutas ni proveedor/modelo.
- Límites públicos: 64 KiB para sesión
  (`OPENCODE_HTTP_MAX_SESSION_RESPONSE_BYTES`), 128 MiB para prompt y mensajes
  (`OPENCODE_HTTP_MAX_PROMPT_RESPONSE_BYTES`,
  `OPENCODE_HTTP_MAX_MESSAGES_RESPONSE_BYTES`), 64 partes
  (`OPENCODE_HTTP_MAX_ASSISTANT_PARTS`) y 64 KiB de texto final
  (`OPENCODE_HTTP_MAX_ASSISTANT_TEXT_BYTES`). Los límites de 128 MiB cubren el
  eco del prompt y adjuntos Base64 en las respuestas observadas.
- Alcance de `opencode_response.rs`: solo interpretación de cuerpos ya
  recibidos; no incluye transporte, sockets, procesos ni borrado. El flujo que
  los conecta está en `src/opencode_flow.rs` y se describe a continuación.

Flujo local de sesión (`src/opencode_flow.rs`, transporte `reqwest` 0.13.5
bloqueante con `default-features = false` y feature `blocking`):

- `OpenCodeLocalEndpoint::new(url)` acepta únicamente
  `http://127.0.0.1:<puerto>` (puerto 1..65535, sin ruta, credenciales, query,
  fragmento ni esquema TLS). `OpenCodeLoopbackTransport` vuelve a validar cada
  URL (`/api/...` sin escapes ni segmentos `..`) antes de enviarla.
- `OpenCodeLocalAuth::new(password)` exige una contraseña local de prueba ASCII
  imprimible de 16..=256 caracteres y precalcula `Authorization: Basic` con
  usuario `opencode`. No lee entorno ni archivos; `Debug` y errores nunca
  muestran la contraseña ni la cabecera. El flujo la envía en las cinco
  peticiones, incluida la limpieza; el servidor de prueba rechaza con 401
  cualquier credencial ausente/incorrecta y el flujo devuelve
  `opencode_flow_invalid` (`unauthorized`).
- `OpenCodeSessionFlow::new(endpoint, auth, limits)` valida límites; no conecta.
  `run_loopback(&approved, &options, &cancel)` usa el transporte incluido y
  `run_with_transport(&mut transport, ...)` permite inyectar otro transporte
  local para pruebas. Construye `OpenCodeHttpContract` y ejecuta en orden:
  `POST /api/session` (200/201) → `parse_session_response`;
  `POST /api/session/:id/prompt` (200) → `parse_prompt_response`;
  `POST /api/experimental/session/:id/wait` (204, cuerpo vacío);
  `GET /api/session/:id/message` (200) → `interpret_messages_response`;
  `DELETE /api/session/:id` (200/204, cuerpo vacío).
- Política de red del transporte: `redirect(Policy::none())`, `no_proxy()`,
  `http1_only()`, `pool_max_idle_per_host(0)`, sin TLS ni compresión; los
  destinos son siempre `127.0.0.1` literales. Las redirecciones 3xx no se
  siguen y producen `opencode_flow_invalid` (`redirect_not_allowed`); el proxy
  del entorno se ignora (prueba con proxy local centinela sin conexiones). Las
  respuestas se leen con corte estricto (`max_response_bytes + 1`) para no
  exceder límites. Cualquier error de `reqwest` se traduce a código estático
  sin URL ni detalle de red.
- `OpenCodeFlowLimits`: `total_timeout` por defecto 120 s (100 ms..=600 s),
  `request_timeout` por defecto 60 s (100 ms..=total) y `cleanup_timeout`
  independiente por defecto 10 s (100 ms..=60 s). Cada petición recibe
  `min(request_timeout, restante_total)`; el vencimiento produce
  `opencode_flow_timeout`. Los cuerpos de sesión/prompt/mensajes usan los
  límites del intérprete (64 KiB / 128 MiB / 128 MiB) y las respuestas de
  control `wait`/`DELETE` están acotadas a 1024 bytes y deben ser vacías.
- Limpieza: siempre que exista una sesión creada y con ID válido, se intenta
  `DELETE /api/session/:id` tras éxito, error de validación, error de
  transporte, timeout o cancelación. La limpieza usa un `CancellationToken`
  nuevo y `cleanup_timeout` independiente para no quedar bloqueada por el plazo
  total ni por la cancelación del usuario. Si el flujo principal tuvo éxito pero
  la limpieza falla o vence, devuelve `opencode_flow_cleanup_failed`; si ya
  había un error primario, se conserva ese error. Si la respuesta de creación
  de sesión es inválida/no contiene un ID válido, no hay ID seguro que borrar
  (límite documentado). La cancelación se comprueba antes de cada petición y
  tras las respuestas; una petición bloqueante en curso termina por su propio
  plazo antes de observar la cancelación.
- `OpenCodeFlowOutcome` expone `validated()` (respuesta `ModelResponse` y citas
  ya verificadas) y `metadata()` con duración, peticiones (5 en éxito), bytes de
  prompt/respuestas, imágenes inline y citas. `Debug` de flujo, transporte,
  peticiones, respuestas y resultado solo muestra contadores/longitudes/estados;
  nunca contraseña, `Authorization`, URL con IDs, cuerpos, Base64, sesión,
  proveedor, modelo ni citas.
- Límites de alcance: es un flujo de prueba local contra un servidor simulado en
  loopback ya existente o inyectado; no arranca `opencode`, no crea procesos,
  no usa Docker/escritorio, no lee credenciales reales, no permite hosts
  remotos/TLS/proxies/redirecciones y no está conectado al backend ni a la UI.
  El proveedor `opencode` sigue deshabilitado en producción; esta etapa no
  resuelve autenticación persistente, configuración administrada/Console,
  aislamiento de proveedor real ni transporte de producción.

Supervisor experimental del proceso (`src/opencode_supervisor.rs`,
deshabilitado en producción):

- `OpenCodeServeSupervisor::run` devuelve siempre
  `RunnerError::RestrictedModeUnavailable` antes de usar la entrada, crear
  temporales, lanzar procesos o abrir sockets. `OpenCodeExecutable::select`
  reutiliza la verificación nativa/SHA-256 de ejecutables, pero el supervisor
  no se conecta al backend, a la UI ni al proveedor en producción. La capacidad
  `opencode_supervisor_capability()` expone `experimental: true`,
  `production_enabled: false`, motivo estático y argumentos verificados.
- Los argumentos fijos son únicamente los documentados en
  `logs/opencode-public.md`, `tests/opencode-compat/REAL-OPENCODE-ISOLATED.md` y
  `tests/opencode-compat/run-real-opencode-container.mjs`:
  `OPENCODE_SERVE_ARGS = ["serve", "--hostname", "127.0.0.1", "--port", "0"]`.
  No se inventan flags adicionales ni se afirma aislamiento real de red,
  configuración administrada, credenciales o sesiones de OpenCode 2.6.7.
- En las pruebas internas (`#[cfg(test)]`), el pipeline reutiliza
  `TempWorkspace` y el `ManagedProcess` con Job Object del conducto de procesos:
  - Contraseña efímera: 32 bytes del CSPRNG del sistema mediante
    `getrandom = "=0.3.4"` (`ProcessPrng` en Windows), codificados como 64
    hexadecimales, se generan **antes** de crear el `TempWorkspace` o lanzar el
    proceso. Cualquier error del CSPRNG devuelve
    `opencode_supervisor_invalid` (`rng_failed`) sin alternativa predecible ni
    spawn. La contraseña solo se pasa al entorno hijo (`OPENCODE_PASSWORD`) y
    nunca aparece en errores, `Debug`, metadatos, trazas ni salida.
  - Entorno hijo construido desde cero (`env_clear`): HOME/USERPROFILE,
    APPDATA/LOCALAPPDATA, XDG_*, TEMP/TMP/TMPDIR y `OPENCODE_CONFIG_DIR`
    temporales; `OPENCODE_DB=:memory:`; `OPENCODE_CONFIG_CONTENT` del contrato;
    `OPENCODE_DISABLE_PROJECT_CONFIG/CLAUDE_CODE/MODELS_FETCH/AUTOUPDATE=1`;
    `OPENCODE_PASSWORD` local; `PATH` a directorio vacío;
    `NO_COLOR/TERM/LANG/LC_ALL` fijos. Solo se copian del sistema
    `SystemRoot`/`WINDIR`/`SystemDrive` si existen; nunca se heredan proxies,
    API keys, `HOME` real ni variables `OPENCODE_*` ajenas.
  - Propiedad del listener en Windows: el crate local
    `crates/trace-win-net` encapsula `GetExtendedTcpTable` con
    `TCP_TABLE_OWNER_PID_LISTENER`/`AF_INET` y comprueba
    `OpenProcess`/`GetExitCodeProcess`/`WaitForSingleObject` del PID antes y
    después de consultar la tabla; `trace-runner` conserva
    `#![forbid(unsafe_code)]`. Se exige una única fila `LISTEN` exactamente en
    `127.0.0.1:<puerto>` cuyo PID propietario sea el hijo vivo. Se rechazan
    wildcard `0.0.0.0`, direcciones no loopback, puerto ausente o ajeno, filas
    ambiguas, PID ajeno, proceso no vivo, errores de API y tablas inválidas.
    Los motivos estáticos de `opencode_supervisor_invalid` son
    `listener_wildcard` (wildcard), `listener_ambiguous` (varias filas),
    `listener_owner` (puerto ausente, no loopback o PID ajeno) y
    `listener_identity` (proceso no vivo, error de API, tabla inválida o
    plataforma sin verificación). Se comprueba tras parsear la URL y antes de
    `/api/info`, y un transporte envolvente revalida el listener antes y después
    de cada envío del preflight y de cada petición del flujo.
  - Verificación previa a escritura de la conexión establecida (solo
    `#[cfg(test)]` en `src/opencode_connection.rs`): el conector TCP conecta a
    `127.0.0.1:<puerto>` y, antes de entregar el socket a `hyper` o escribir
    cabeceras/cuerpos, obtiene la tupla local/remota real y exige en Windows
    (`GetExtendedTcpTable` con `TCP_TABLE_OWNER_PID_ALL`) que la fila inversa
    del extremo servidor (`local = peer`, `remote = local`, ambos `127.0.0.1`)
    esté en `ESTABLISHED` y pertenezca al PID del hijo vivo, comprobado antes y
    después de la tabla. Los motivos estáticos son `connection_owner` (PID
    ajeno, tupla ausente/ambigua o estado incorrecto) y `connection_identity`
    (proceso no vivo, error de API/tabla, plataforma sin verificación o
    argumentos inválidos). El framing HTTP/1 usa `hyper` 1.13.1,
    `http-body-util` 0.1.5, `hyper-util` 0.1.22 y `tokio` 1.55.1 (versiones ya
    presentes en el lock de `reqwest`, declaradas como `dev-dependencies` para
    este módulo de pruebas), sin parser HTTP artesanal: conexión nueva por
    envío, sin proxy/TLS/redirecciones/pool, cuerpo de respuesta acotado con
    `Limited` a `max_response_bytes`, plazo total derivado de
    `request.timeout`, y cancelación comprobada antes de conectar y tras la
    verificación; el flujo conserva sus plazos y `DELETE` de limpieza. Si la
    verificación falla, el socket se cierra sin escribir ni un byte.
  - Tras `ManagedProcess::spawn` (con reverificación SHA-256 del ejecutable
    inmediatamente antes), se lee `stdout` acotado (64 KiB) hasta obtener una
    única URL estricta `http://127.0.0.1:<puerto>`; se rechazan URLs externas,
    `https`, puertos inválidos o ambiguos y salida excesiva. Se comprueba que el
    hijo sigue vivo, su PID y la propiedad del listener y, antes de enviar
    contexto/datos, se realiza un preflight autenticado `GET /api/info`: exige
    200, JSON estricto sin duplicados, `version == "2.6.7"` y `urls` no vacío
    con todas las URLs loopback idénticas al endpoint y puerto descubiertos. Un
    401 produce `opencode_supervisor_invalid` (`unauthorized`);
    versión/URLs/identidad inválidas se rechazan antes de crear sesión o
    prompt.
  - `OpenCodeSupervisorLimits`: `startup_timeout` por defecto 10 s
    (100 ms..=60 s), `shutdown_timeout` por defecto 3 s (100 ms..=30 s) y
    `flow_limits` del flujo local. El plazo de inicio cubre lanzamiento, URL y
    preflight `/api/info`; la cancelación se atiende durante espera de inicio y
    en el flujo. `stderr` se drena acotado (64 KiB) sin conservarse; los
    excesos usan `process_output_limit_exceeded`, los plazos
    `process_timed_out` y la cancelación `process_cancelled`.
  - Cierre y limpieza: el Job Object se cierra al terminar, matando al hijo y
    descendientes; se unen los hilos de lectura, se recoge el código de salida
    si existe y se elimina el `TempWorkspace` incluso ante error, timeout,
    cancelación, fallo de identidad o error del flujo. `OpenCodeSupervisorOutcome`
    expone `flow()` validado y `metadata()` con tiempos de inicio/flujo/cierre/
    total, bytes contados y código de salida; `Debug` nunca muestra respuesta,
    IDs, contraseña, URL, cuerpos ni salida.
  - Pruebas offline con proceso hijo nativo sintético
    (`tests/support/fake_opencode_serve.rs`) compilado con `rustc`: éxito
    completo con flujo real y verificación de propiedad, árbol con nieto
    latiendo (Job Object), alteración del ejecutable antes de `spawn`,
    `/api/info` con versión/URLs/JSON duplicado/auth incorrecta/puerto
    externo/URL inválida/cierre temprano/timeout de inicio y de `/api/info`,
    exceso de stdout/stderr, cancelación en arranque y en `wait`, error de
    validación de citas, construcción de entorno sin secretos, fallo inyectado
    del CSPRNG antes de workspace/spawn y contraseñas CSPRNG de 64 hexadecimales
    independientes. El crate `trace-win-net` prueba los parsers de listener y
    conexión (wildcard, no loopback, PID ajeno, tupla inversa, estado
    `ESTABLISHED`, filas ambiguas, puerto/conexión ausente y tablas inválidas),
    un listener real loopback/wildcard y una conexión loopback real ya
    establecida mediante la API de Windows. En `trace-runner` se añaden:
    mapeo estático de todos los errores de propiedad de listener y conexión,
    prueba unitaria del envoltorio que exige verificación previa y posterior a
    cada envío, regresiones sintéticas con un proceso nieto distinto como dueño
    del listener `127.0.0.1` y wildcard, intercambio de listener tras el
    preflight, y una prueba de conexión establecida de otro proceso con un
    proceso auxiliar sintético vivo: el conector devuelve `connection_owner`
    antes de escribir y el servidor local recibe cero bytes (ninguna cabecera,
    credencial ni evidencia). El intercambio de listener falla en cerrado
    (`listener_owner`/`listener_wildcard`) y la traza acotada del proceso ajeno
    permanece vacía, sin recibir credenciales, rutas `/api/` ni evidencias.
- Límites del supervisor: no ejecuta OpenCode real ni Docker/modelos/red
  externa. Las consultas a `GetExtendedTcpTable` son instantáneas: la
  comprobación del listener y su revalidación antes/después de cada envío, más
  la verificación de la conexión TCP establecida antes de la primera escritura,
  reducen la carrera de sustitución de puerto; si otro proceso aceptara la
  conexión en la ventana entre listener y `connect`, la tupla inversa/PID no
  coincidiría y el socket se cerraría sin escribir autenticación ni datos.
  Queda la ventana mínima entre la consulta de la conexión establecida y la
  primera escritura, sobre un socket ya unido a un par concreto: si el hijo
  muere, el socket se cierra y la escritura falla. Esto no es aislamiento de
  red del sistema operativo ni protege frente a duplicación/manipulación de
  handles por procesos con privilegios equivalentes; el PID se ancla al handle
  vivo del hijo y al Job Object, pero la tabla no es una garantía criptográfica
  de extremo a extremo. Tampoco se ha validado en Windows el aislamiento real
  de configuración administrada/Console, credenciales persistentes,
  firewall/red ni el comportamiento del binario oficial. Por todo ello el
  supervisor permanece deshabilitado en producción.

## Seguridad, privacidad y limitaciones

- **Contexto aprobado**: `ApprovedAnalysis` garantiza coherencia entre
  contexto, índice e imágenes de la vista previa recibida; presupone que la
  vista previa procede de `trace-analysis` y que el llamador autoriza su
  contenido. El runner no vuelve a redactar secretos ni datos personales del
  paquete; si el contexto aprobado los contiene, se incluirían en el contexto
  aprobado. El validador de citas comprueba estructura y existencia de IDs, no
  la veracidad semántica de las afirmaciones.
- **Sin rutas del paquete en disco/argumentos**: las imágenes se envían solo
  como base64 en línea en `stdin`; no se escriben copias de imágenes ni rutas
  del paquete en el espacio de trabajo ni en `argv`. El JSON de contexto
  aprobado de `trace-analysis` puede contener sus propios metadatos relativos
  (por ejemplo `package_path` seguro dentro del contexto); no se añaden rutas
  absolutas del paquete. No se adjuntan imágenes no seleccionadas ni se envía
  contenido fuera de la vista previa aprobada.
- **Autenticación**: la sesión la gestiona exclusivamente el CLI en el perfil
  del usuario; TRACE nunca lee archivos de credenciales, llaveros ni variables
  de API keys. Si el usuario usa un directorio de configuración no estándar
  (`CLAUDE_CONFIG_DIR`) o solo variables de proveedor, no se heredan por
  diseño; la sesión estándar del perfil (`~/.claude` /
  `%USERPROFILE%\.claude`) sí es accesible.
- **Restricciones de Claude**: `--safe-mode`, `--restricted`,
  `--strict-mcp-config`, `--tools ""` y las demás opciones eliminan
  herramientas/customizaciones de usuario y proyecto; la documentación oficial
  advierte que ajustes administrados (managed settings) y hooks de plugins
  administrados pueden seguir aplicándose como política de la organización.
  El esquema estructurado añade el mecanismo interno `StructuredOutput` para
  devolver la respuesta, sin acceso a archivos/comandos/red/escritorio. La
  biblioteca no configura cortafuegos ni namespaces del sistema operativo: el
  CLI necesita red para hablar con su proveedor, y el aislamiento de
  herramientas se basa en las opciones documentadas y en la comprobación de
  ayuda del binario seleccionado.
- **Confianza del ejecutable**: el llamador debe elegir explícitamente una ruta
  oficial confiable. Se verifica formato nativo y SHA-256, se comprueba la
  ayuda en tiempo de ejecución y se reverifica el SHA-256 justo antes de cada
  lanzamiento; no se valida firma de código ni editor. La ventana entre la
  última comprobación y `spawn` es mínima pero no atómica frente a un
  reemplazo malicioso concurrente del archivo.
- **Temporal y estado del CLI**: el entorno temporal usa los permisos del
  usuario; no se cifra. Claude puede gestionar sus propios archivos de estado
  o caché bajo el perfil heredado; `--no-session-persistence` evita la
  transcripción de sesión y `CLAUDE_CODE_TMPDIR`/`TEMP`/`TMP` apuntan al
  temporal de TRACE, pero TRACE no controla el estado interno que el CLI
  decida escribir en su perfil.
- **Registros**: la biblioteca no escribe registros. Para registrar, use solo
  `RunnerError::code()`, `RunMetadata` y, si aplica,
  `ProcessFailureDiagnostic` (`exit_code` y código estático de categoría);
  nunca registre `context_json`,
  imágenes, `response`, `stdout`/`stderr` ni mensajes de otras capas que
  puedan incluir contenido.

## Pruebas

Todas las pruebas son sintéticas: exportan paquetes con `trace-incident`,
consumen `trace-analysis` real y compilan procesos nativos simulados en
temporal con `rustc` (`tests/support/fake_codex.rs` y
`tests/support/fake_claude.rs`); el flujo OpenCode usa un servidor HTTP
simulado propio enlazado exclusivamente en `127.0.0.1` y un proxy centinela
local, sin salir a red externa. Nunca invocan Claude, Codex, OpenCode, modelos,
Docker, escritorio ni datos reales.

```powershell
cd crates/trace-runner
cargo fmt --all -- --check
rustfmt --edition 2021 --check tests/support/fake_codex.rs
rustfmt --edition 2021 --check tests/support/fake_claude.rs
rustfmt --edition 2021 --check tests/support/fake_opencode_serve.rs
cargo clippy --locked --all-targets -- -D warnings
cargo test --locked
$env:RUSTDOCFLAGS='-D warnings'; cargo doc --locked --no-deps
```

Cobertura:

- Claude éxito sintético con y sin imágenes, `stdin` `stream-json` de una línea,
  PNG en base64 en línea, mapeo explícito `evidence_id`, `work` vacío y
  limpieza del temporal;
- NDJSON acotado: eventos ignorados, `system/init` único con `tools` vacío o
  `StructuredOutput` y `mcp_servers` vacío, `result` único y último, rechazo de
  líneas inválidas, eventos no objeto, `init`/`result` duplicados o fuera de
  orden y herramientas/MCP prohibidos; respuesta válida grande (~64 KiB)
  repetida en `assistant`/`result` que cabe con el límite por defecto de 1 MiB;
- modelo y esfuerzo opcionales válidos/inválidos y argumentos restringidos
  (`--output-format stream-json --verbose`);
- flujo NDJSON de salida inválido, `is_error`, ausencia de
  `structured_output`, respuesta inválida, cita inventada, error de CLI,
  diagnóstico seguro del proceso principal (categorías conocidas, desconocidas
  y salida sensible/maliciosa sin filtrar), exceso de `stdout`/`stderr`,
  respuesta sobredimensionada, timeout y cancelación;
- árbol de procesos: nieto con latido que deja de avanzar tras timeout,
  cancelación y también tras éxito; limpieza temporal en todos los casos;
- opciones restringidas ausentes en `--help` (incluida `--verbose`) bloquean
  antes de lanzar el análisis; un fallo de proceso en `--help` se distingue de
  `process_failed` como `help_process_failed` sin exponer su salida y sin
  lanzar el proceso principal; SHA-256 alterado en el mismo tamaño se detecta
  antes de `--help` y del proceso principal;
- privacidad: entorno del hijo sin `PATH`/API keys/proveedores/proxies,
  valores fijos `CLAUDE_CODE_DISABLE_NONESSENTIAL_TRAFFIC=1` y
  `DISABLE_AUTOUPDATER=1`, salida y respuestas nunca aparecen en
  errores/`Debug`, `Debug` sin rutas;
- Codex: bloqueo siempre, motivo actualizado con evidencia `features list` /
  `debug prompt-input`, perfil simulado de pruebas;
- OpenCode: contrato offline con paridad de configuración, sesión, prompt,
  PNG inline, límites y errores negativos; interpretación estricta de
  respuestas de sesión, prompt y página `[idle, assistant, user]`, vínculos de
  sesión/turno/rol, rechazo de claves duplicadas, herramientas, respuestas
  incompletas/duplicadas/ambiguas/fallidas/excesivas y validación real de
  `ModelResponse`/citas contra `ApprovedAnalysis`, con fixtures sintéticos y
  errores sin datos libres; flujo local loopback con `reqwest`/servidor HTTP
  simulado: autenticación Basic de prueba correcta/incorrecta, rechazo de
  destinos no loopback, redirecciones no seguidas, proxy de entorno ignorado,
  secuencia sesión→prompt→espera→mensajes→validación, request shapes y límites
  de respuesta, timeout por petición y total, cancelación con limpieza,
  errores de validación/transporte con `DELETE` garantizado, timeout/fallo de
  limpieza y precedencia de error primario, sin proveedor real;
- OpenCode supervisor experimental deshabilitado en producción: API pública
  bloqueada sin efectos, argumentos documentados exactos, entorno temporal sin
  secretos, preflight de URL/`/api/info` autenticado antes de datos, hijo nativo
  sintético con flujo real, árbol Job Object, alteración de ejecutable,
  timeouts/cancelación/excesos y fallos de identidad con limpieza de proceso y
  workspace;
- validación de citas/campos mediante `trace-analysis` y límites públicos.

## Archivos del crate

| Ruta | Descripción |
| --- | --- |
| `src/lib.rs` | Documentación y reexportaciones públicas |
| `src/opencode.rs` | Contrato HTTP offline OpenCode 2.6.7 (sin transporte) |
| `src/opencode_response.rs` | Interpretación estricta offline de respuestas HTTP OpenCode |
| `src/opencode_flow.rs` | Flujo local loopback de sesión OpenCode con `reqwest` bloqueante y limpieza |
| `src/opencode_supervisor.rs` | Supervisor experimental bloqueado en producción; pipeline de proceso sintético en pruebas |
| `src/limits.rs` | Versiones verificadas, constantes y `RunLimits` |
| `src/error.rs` | `RunnerError` con códigos estáticos |
| `src/executable.rs` | Selección/verificación nativa y SHA-256 de Claude/Codex/OpenCode |
| `src/approval.rs` | `ApprovedAnalysis`, reverificación PNG y validación de respuestas |
| `src/claude.rs` | Adaptador restringido real de Claude Code CLI |
| `src/plan.rs` | Capacidad/motivo de bloqueo de Codex, esquema y perfil simulado |
| `src/process.rs` | `CancellationToken` y conducto de proceso de producción con job object |
| `src/runner.rs` | `CodexRunner` bloqueado, metadatos, salida y pruebas simuladas |
| `src/workspace.rs` | Entorno temporal mínimo de producción |
| `tests/common/mod.rs` | Exportación sintética real y compilación de procesos simulados |
| `tests/claude_contract.rs` | Pruebas públicas/end-to-end del adaptador Claude |
| `tests/opencode_contract.rs` | Paridad y negativos offline del contrato HTTP OpenCode |
| `tests/opencode_response.rs` | Pruebas positivas/negativas de respuestas HTTP OpenCode |
| `tests/opencode_flow.rs` | Pruebas del flujo local loopback con servidor HTTP simulado |
| `tests/opencode_supervisor_contract.rs` | Contrato público del supervisor experimental bloqueado |
| `tests/runner_contract.rs` | Pruebas de contrato de aprobación, Codex bloqueado y límites |
| `tests/support/fake_claude.rs` | Proceso nativo sintético para Claude |
| `tests/support/fake_codex.rs` | Proceso nativo sintético para el perfil Codex bloqueado |
| `tests/support/fake_opencode_serve.rs` | Proceso nativo sintético que simula `serve` en loopback para el supervisor |
| `.gitignore` | Ignora `/target/` |
