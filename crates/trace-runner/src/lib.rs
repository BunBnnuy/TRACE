//! # trace-runner - ejecución local restringida de análisis con Claude Code
//! CLI (y evaluación bloqueada de Codex CLI y OpenCode) sobre entradas
//! aprobadas de `trace-analysis`
//!
//! Biblioteca Rust independiente que consume una vista previa preparada por
//! `trace-analysis` (base `adab967`) y define el camino seguro para ejecutar
//! un análisis local con CLIs de agentes:
//!
//! 1. [`ApprovedAnalysis::approve`] toma posesión de una
//!    [`trace_analysis::ModelInputPreview`], serializa el contexto aprobado y
//!    **reverifica** cada fotografía seleccionada (SHA-256, cabecera PNG,
//!    dimensiones y coherencia exacta con `observations.images` y
//!    `evidence_index`).
//! 2. [`ClaudeExecutable::select`] y [`CodexExecutable::select`] exigen una
//!    ruta absoluta explícita a un ejecutable nativo PE/ELF/Mach-O, sin
//!    scripts, `PATH`, enlaces ni shell.
//! 3. [`ClaudeRunner::run`] es el **adaptador real habilitado**: usa un
//!    directorio temporal vacío, hereda solo variables de perfil de usuario
//!    (sin credenciales leídas por TRACE), comprueba con plazo y salida
//!    acotados que `--help` anuncia las opciones restringidas
//!    (`--tools ""`, `--restricted`, `--safe-mode`, `--strict-mcp-config`,
//!    `--disable-slash-commands`, `--no-chrome`, `--no-session-persistence`,
//!    `--permission-prompts none`, `--print`, `--input-format stream-json`,
//!    `--output-format stream-json`, `--verbose`, `--json-schema`, `--model`
//!    y `--effort`), envía el contexto aprobado y las imágenes reverificadas
//!    en línea por `stdin` como `stream-json`, reverifica el SHA-256 del
//!    ejecutable justo antes de lanzarlo, analiza `stdout` como NDJSON
//!    acotado (exige un único `system/init` sin herramientas distintas de
//!    `StructuredOutput` y `mcp_servers` vacío, ignora otros eventos y exige
//!    un único `result` final) y valida la respuesta y sus citas con
//!    `trace-analysis`.
//! 4. [`CodexRunner::run`] sigue **bloqueado**: `codex-cli 0.180.0` no
//!    documenta un modo sin herramientas y la salida local de
//!    `codex features list` / `codex debug prompt-input` muestra herramientas
//!    restantes aun desactivando las funciones indicadas. Devuelve siempre
//!    [`RunnerError::RestrictedModeUnavailable`] antes de crear temporales o
//!    lanzar procesos.
//! 5. **OpenCode 2.6.7: contrato, respuestas estrictas y flujo local de prueba
//!    en loopback, sin adaptador ni proveedor habilitado.** [`OpenCodeHttpContract`]
//!    construye los cuerpos JSON validados por el arnés (configuración sin
//!    herramientas, sesión y prompt con PNG inline acotado) a partir de
//!    [`ApprovedAnalysis`]. [`parse_session_response`],
//!    [`parse_prompt_response`] e [`interpret_messages_response`] interpretan
//!    las respuestas observadas (sesión, admisión de turno y página de
//!    mensajes `[idle, assistant, user]`), exigen un único asistente correcto
//!    sin herramientas, estados completos y JSON sin claves duplicadas, y
//!    validan la respuesta `ModelResponse` y sus citas contra
//!    [`ApprovedAnalysis`]. [`OpenCodeSessionFlow`] conecta constructor e
//!    intérprete mediante `reqwest` bloqueante con destinos estrictamente
//!    `http://127.0.0.1:<puerto>`, autenticación local de prueba explícita,
//!    sin TLS, proxy ni redirecciones, plazos/límites y limpieza de sesión
//!    incluso en error, timeout o cancelación. El backend sigue sin invocar
//!    este flujo ni habilitar `opencode` en producción. [`OpenCodeServeSupervisor`]
//!    es un supervisor experimental del proceso `opencode serve`
//!    **deshabilitado en producción**: su ruta pública devuelve siempre
//!    [`RunnerError::RestrictedModeUnavailable`] antes de crear temporales o
//!    procesos. Las pruebas internas con un proceso hijo nativo sintético
//!    simulan `serve` en loopback reutilizando el Job Object y el entorno
//!    temporal, con argumentos documentados
//!    `serve --hostname 127.0.0.1 --port 0`, contraseña efímera de 64
//!    hexadecimales generada con el CSPRNG del sistema (`getrandom` 0.3.4,
//!    sin fallback predecible), preflight autenticado `/api/info` (versión
//!    2.6.7 y URLs loopback del mismo puerto) antes de enviar datos, plazos de
//!    inicio/cierre, cancelación y limpieza del árbol. La contraseña se genera
//!    antes de crear el workspace o lanzar el proceso; un fallo del CSPRNG
//!    devuelve `rng_failed`. En Windows, antes de enviar autenticación o datos
//!    y antes/después de cada petición HTTP, se verifica con
//!    `GetExtendedTcpTable` (crate local `trace-win-net`, aislado de
//!    `#![forbid(unsafe_code)]`) que el puerto es un único listener TCP IPv4
//!    `127.0.0.1` del PID del hijo vivo, rechazando wildcard, direcciones no
//!    loopback, ambigüedad, puerto ausente, PID ajeno, proceso no vivo, error
//!    de API o tabla inválida. Además, el transporte experimental propio
//!    (`opencode_connection.rs`) verifica la conexión TCP ya establecida antes
//!    de escribir cabeceras o cuerpos: exige que la tupla inversa del extremo
//!    servidor en `127.0.0.1` esté `ESTABLISHED` y pertenezca al PID del hijo
//!    vivo, usando `hyper` 1.13.1/`tokio` para HTTP/1 sin parser artesanal
//!    (una conexión nueva por petición, límites, timeout y cancelación). Un
//!    fallo produce `connection_owner` o `connection_identity` y no escribe
//!    bytes. Reduce la carrera de sustitución de puerto, pero la tabla es una
//!    instantánea y no constituye aislamiento de red del sistema operativo; el
//!    supervisor sigue bloqueado en producción.
//! 6. El conducto de proceso es código de producción reutilizable entre
//!    adaptadores: sin shell, con `CREATE_NO_WINDOW` y job object de Windows
//!    (`win32job`, API segura) que termina el árbol de procesos al cancelar,
//!    agotar el plazo, exceder límites o finalizar; con límites acotados de
//!    tiempo y salida, y temporales limpiados también ante errores.
//!
//! ## Garantías de privacidad
//!
//! - Al proceso de Claude solo se envían por `stdin` el contexto aprobado y
//!   las imágenes seleccionadas y reverificadas en línea; no se escriben
//!   imágenes ni rutas del paquete en disco. [`ClaudeRunner`] no lee, copia ni
//!   registra credenciales: solo pasa la lista blanca de variables de perfil
//!   al proceso hijo para que el CLI use su propia sesión existente.
//! - `stdout`/`stderr` se cuentan con cotas; nunca aparecen en errores,
//!   metadatos ni registros. La respuesta estructurada se extrae acotada del
//!   flujo NDJSON final y se valida antes de devolverla; el límite de
//!   `stdout` es 1 MiB por defecto y 2 MiB máximo para acomodar la respuesta
//!   repetida en `assistant`/`result` sin perder cotas duras.
//! - [`RunnerError`] usa códigos y mensajes estáticos; no incluye contenido de
//!   evidencia, respuestas, IDs inventados, rutas locales, IDs de sesión o
//!   mensaje, proveedores/modelos ni salida del proceso. Las respuestas
//!   OpenCode inválidas usan `opencode_response_invalid` con motivos estáticos;
//!   el flujo local usa `opencode_flow_invalid`, `opencode_flow_timeout`,
//!   `opencode_flow_cancelled`, `opencode_flow_transport_failed` y
//!   `opencode_flow_cleanup_failed`; el supervisor experimental usa
//!   `opencode_supervisor_invalid` con motivos estáticos; los excesos usan
//!   `response_too_large` y la validación delegada en `trace-analysis`
//!   conserva sus códigos estáticos.
//!   La contraseña local de prueba (generada con CSPRNG del sistema en el
//!   supervisor, sin fallback) y la cabecera `Authorization` nunca aparecen en
//!   errores, metadatos o `Debug`.
//! - [`RunOutcome`] implementa `Debug` mostrando solo [`RunMetadata`].
//! - No se escribe ningún registro en disco.
//!
//! Véase `README.md` para la API completa, la lista blanca de entorno, la
//! verificación local de opciones y las limitaciones detalladas.

#![forbid(unsafe_code)]
#![warn(missing_docs)]

mod approval;
mod claude;
mod error;
mod executable;
mod opencode;
#[cfg(test)]
mod opencode_connection;
mod opencode_flow;
mod opencode_response;
mod opencode_supervisor;
mod plan;
mod process;
mod runner;
mod workspace;

pub mod limits;

pub use approval::ApprovedAnalysis;
pub use claude::{
    claude_isolation_capability, validate_claude_model, ClaudeEffort, ClaudeIsolationCapability,
    ClaudeRunFailure, ClaudeRunner, ProcessFailureCategory, ProcessFailureDiagnostic,
    CLAUDE_INHERITED_ENV_VARS, CLAUDE_REQUIRED_HELP_OPTIONS, CLAUDE_RESPONSE_JSON_SCHEMA,
};
pub use error::RunnerError;
pub use executable::{ClaudeExecutable, CodexExecutable, OpenCodeExecutable};
pub use limits::*;
pub use opencode::{
    OpenCodeHttpContract, OpenCodeModel, OpenCodeRequestOptions, OPENCODE_AGENT_ID,
    OPENCODE_AGENT_SYSTEM_PROMPT, OPENCODE_ANALYSIS_PROMPT, OPENCODE_HTTP_MAX_ATTACHMENT_BYTES,
    OPENCODE_HTTP_MAX_PROMPT_BYTES, OPENCODE_HTTP_MAX_TOTAL_IMAGE_BYTES,
    OPENCODE_MEDIA_MAX_BASE64_BYTES, OPENCODE_MEDIA_MAX_DIMENSION, VERIFIED_OPENCODE_HTTP_VERSION,
};
pub use opencode_flow::{
    OpenCodeFlowLimits, OpenCodeFlowMetadata, OpenCodeFlowOutcome, OpenCodeHttpRequest,
    OpenCodeHttpResponse, OpenCodeHttpTransport, OpenCodeLocalAuth, OpenCodeLocalEndpoint,
    OpenCodeLoopbackTransport, OpenCodeSessionFlow, OPENCODE_FLOW_DEFAULT_CLEANUP_TIMEOUT,
    OPENCODE_FLOW_DEFAULT_REQUEST_TIMEOUT, OPENCODE_FLOW_DEFAULT_TOTAL_TIMEOUT,
    OPENCODE_FLOW_MAX_CLEANUP_TIMEOUT, OPENCODE_FLOW_MAX_CONTROL_RESPONSE_BYTES,
    OPENCODE_FLOW_MAX_TIMEOUT, OPENCODE_FLOW_MIN_TIMEOUT,
};
pub use opencode_response::{
    interpret_messages_response, parse_prompt_response, parse_session_response, OpenCodeSession,
    OpenCodeTurn, OpenCodeValidatedResponse, OPENCODE_HTTP_MAX_ASSISTANT_PARTS,
    OPENCODE_HTTP_MAX_ASSISTANT_TEXT_BYTES, OPENCODE_HTTP_MAX_MESSAGES_RESPONSE_BYTES,
    OPENCODE_HTTP_MAX_PROMPT_RESPONSE_BYTES, OPENCODE_HTTP_MAX_SESSION_RESPONSE_BYTES,
};
pub use opencode_supervisor::{
    opencode_supervisor_capability, OpenCodeServeSupervisor, OpenCodeSupervisorCapability,
    OpenCodeSupervisorLimits, OpenCodeSupervisorMetadata, OpenCodeSupervisorOutcome,
    OPENCODE_SERVE_ARGS, OPENCODE_SUPERVISOR_BLOCKED_REASON,
    OPENCODE_SUPERVISOR_DEFAULT_SHUTDOWN_TIMEOUT, OPENCODE_SUPERVISOR_DEFAULT_STARTUP_TIMEOUT,
    OPENCODE_SUPERVISOR_MAX_INFO_RESPONSE_BYTES, OPENCODE_SUPERVISOR_MAX_SHUTDOWN_TIMEOUT,
    OPENCODE_SUPERVISOR_MAX_STARTUP_TIMEOUT, OPENCODE_SUPERVISOR_MAX_STDERR_BYTES,
    OPENCODE_SUPERVISOR_MAX_STDOUT_BYTES, OPENCODE_SUPERVISOR_MIN_TIMEOUT,
};
pub use plan::{
    codex_isolation_capability, IsolationCapability, BLOCKED_REASON, RESPONSE_JSON_SCHEMA,
};
pub use process::CancellationToken;
pub use runner::{CodexRunner, RunMetadata, RunOutcome};
