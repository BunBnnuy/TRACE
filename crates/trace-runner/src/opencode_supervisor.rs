//! Supervisor experimental del proceso local `opencode serve` en Windows.
//!
//! **Deshabilitado en producción.** La API pública [`OpenCodeServeSupervisor`]
//! devuelve siempre [`RunnerError::RestrictedModeUnavailable`] antes de crear
//! temporales, resolver procesos o abrir sockets. No hay evidencia de
//! aislamiento real de red/configuración/credenciales de OpenCode 2.6.7 en
//! Windows y no se ha ejecutado el binario real en esta etapa.
//!
//! Las pruebas internas (`#[cfg(test)]`) ejercitan el ciclo de vida completo
//! con un proceso hijo nativo sintético que simula `serve` exclusivamente en
//! `127.0.0.1`, reutilizando el Job Object y el entorno temporal del crate:
//! argumentos documentados `serve --hostname 127.0.0.1 --port 0`, entorno
//! construido desde cero, URL loopback leída de `stdout`, preflight `GET
//! /api/info` autenticado con versión 2.6.7 y URLs loopback del mismo puerto,
//! flujo de sesión real, cancelación, cierre del árbol y limpieza temporal.
//!
//! La contraseña efímera se obtiene del CSPRNG del sistema mediante
//! `getrandom` 0.3.4 (32 bytes -> 64 hexadecimales; `ProcessPrng` en Windows),
//! antes de crear el workspace o lanzar el proceso. Cualquier fallo devuelve
//! `OpenCodeSupervisorInvalid { reason: "rng_failed" }` sin alternativa
//! predecible; la contraseña y `Authorization` nunca aparecen en errores,
//! `Debug`, metadatos ni salida.
//!
//! Antes de enviar autenticación o datos en Windows se verifica la propiedad
//! del listener TCP IPv4 mediante `GetExtendedTcpTable` en el crate local
//! `trace-win-net`: debe existir una única fila `LISTEN` exactamente en
//! `127.0.0.1:<puerto>` cuyo PID sea el del hijo vivo. Se rechazan wildcard
//! (`0.0.0.0`), direcciones no loopback, puerto ausente, filas ambiguas, PID
//! ajeno, proceso no vivo, errores de API y tablas inválidas con motivos
//! estáticos `listener_owner`, `listener_wildcard`, `listener_ambiguous` o
//! `listener_identity`. La comprobación se repite antes y después de cada
//! envío HTTP del preflight y del flujo.
//!
//! Además, el transporte experimental de `opencode_connection.rs` conecta por
//! TCP a `127.0.0.1:<puerto>` y, una vez establecida la conexión y antes de
//! entregar el socket a `hyper` o escribir cabeceras/cuerpos, verifica en la
//! tabla TCP (`TCP_TABLE_OWNER_PID_ALL`) que la tupla inversa del extremo
//! servidor (`local = peer`, `remote = local`, ambos `127.0.0.1` con puertos
//! exactos) está en `ESTABLISHED`, pertenece al PID del hijo vivo y sigue
//! viva tras consultar. Un fallo devuelve `connection_owner` o
//! `connection_identity` y cierra el socket sin escribir autenticación ni
//! evidencias. `hyper` 1.13.1 y `tokio` (ya en el grafo de `reqwest`) hacen el
//! framing HTTP/1 sin parser artesanal, con una conexión nueva por petición,
//! sin proxy, TLS, redirecciones ni pool persistente; el módulo es solo
//! `#[cfg(test)]` y no habilita producción.
//!
//! La consulta de tabla es una fotografía. La verificación de la conexión
//! establecida reduce la carrera de sustitución de puerto entre la comprobación
//! del listener y el `connect`: si otro proceso aceptó la conexión, su tupla
//! inversa/PID no coincide y no se escribe ningún byte. Queda la ventana mínima
//! entre la consulta de la conexión establecida y la primera escritura, sobre
//! un socket ya unido a un par concreto (si el hijo muere, el socket se cierra
//! y la escritura falla). Sigue sin ser aislamiento de red del sistema
//! operativo ni protege frente a duplicación/manipulación de handles por
//! procesos con privilegios equivalentes; por eso el supervisor continúa
//! deshabilitado en producción.
//!
//! No se inventan flags adicionales de CLI ni se heredan credenciales,
//! perfiles, proxies o variables de entorno ajenas.

use std::fmt;
use std::time::Duration;

use crate::approval::ApprovedAnalysis;
use crate::error::RunnerError;
use crate::executable::OpenCodeExecutable;
use crate::opencode::OpenCodeRequestOptions;
use crate::opencode_flow::{OpenCodeFlowLimits, OpenCodeFlowOutcome};
use crate::process::CancellationToken;

/// Argumentos de `opencode serve` tomados de la documentación reunida:
/// `serve --hostname 127.0.0.1 --port 0`. No se añaden flags no verificados.
pub const OPENCODE_SERVE_ARGS: &[&str] = &["serve", "--hostname", "127.0.0.1", "--port", "0"];

/// Motivo estático por el que el supervisor no se habilita en producción.
pub const OPENCODE_SUPERVISOR_BLOCKED_REASON: &str = "Supervisor experimental deshabilitado en producción: no se ejecutó OpenCode real ni se verificó aislamiento de red, autenticación persistente, configuración administrada/Console ni cierre de árbol en Windows; solo se ejercita con un proceso sintético offline.";

/// Plazo de inicio por defecto para el supervisor experimental (10 s).
pub const OPENCODE_SUPERVISOR_DEFAULT_STARTUP_TIMEOUT: Duration = Duration::from_secs(10);
/// Plazo de cierre por defecto para el supervisor experimental (3 s).
pub const OPENCODE_SUPERVISOR_DEFAULT_SHUTDOWN_TIMEOUT: Duration = Duration::from_secs(3);
/// Plazo mínimo admitido para inicio o cierre.
pub const OPENCODE_SUPERVISOR_MIN_TIMEOUT: Duration = Duration::from_millis(100);
/// Plazo máximo admitido para el arranque.
pub const OPENCODE_SUPERVISOR_MAX_STARTUP_TIMEOUT: Duration = Duration::from_secs(60);
/// Plazo máximo admitido para el cierre.
pub const OPENCODE_SUPERVISOR_MAX_SHUTDOWN_TIMEOUT: Duration = Duration::from_secs(30);
/// Máximo de bytes de `stdout` contados durante el ciclo de vida supervisado.
pub const OPENCODE_SUPERVISOR_MAX_STDOUT_BYTES: usize = 64 * 1024;
/// Máximo de bytes de `stderr` contados durante el ciclo de vida supervisado.
pub const OPENCODE_SUPERVISOR_MAX_STDERR_BYTES: usize = 64 * 1024;
/// Máximo de bytes de la respuesta previa `/api/info` de verificación.
pub const OPENCODE_SUPERVISOR_MAX_INFO_RESPONSE_BYTES: usize = 64 * 1024;

/// Capacidad estática del supervisor de proceso OpenCode.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct OpenCodeSupervisorCapability {
    /// El supervisor está en etapa experimental.
    pub experimental: bool,
    /// El supervisor permanece deshabilitado en producción.
    pub production_enabled: bool,
    /// Argumentos de `serve` contrastados con la documentación reunida.
    pub verified_serve_args: &'static [&'static str],
    /// Motivo estático de bloqueo en producción.
    pub blocking_reason: &'static str,
}

/// Devuelve la evaluación pública del supervisor experimental.
pub const fn opencode_supervisor_capability() -> OpenCodeSupervisorCapability {
    OpenCodeSupervisorCapability {
        experimental: true,
        production_enabled: false,
        verified_serve_args: OPENCODE_SERVE_ARGS,
        blocking_reason: OPENCODE_SUPERVISOR_BLOCKED_REASON,
    }
}

/// Límites temporales del supervisor experimental.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OpenCodeSupervisorLimits {
    /// Plazo máximo desde el lanzamiento hasta completar el preflight de
    /// identidad del servidor (`100 ms..=60 s`).
    pub startup_timeout: Duration,
    /// Plazo máximo para cerrar el árbol de procesos (`100 ms..=30 s`).
    pub shutdown_timeout: Duration,
    /// Límites del flujo HTTP de sesión que se ejecuta tras el preflight.
    pub flow_limits: OpenCodeFlowLimits,
}

impl Default for OpenCodeSupervisorLimits {
    fn default() -> Self {
        Self {
            startup_timeout: OPENCODE_SUPERVISOR_DEFAULT_STARTUP_TIMEOUT,
            shutdown_timeout: OPENCODE_SUPERVISOR_DEFAULT_SHUTDOWN_TIMEOUT,
            flow_limits: OpenCodeFlowLimits::default(),
        }
    }
}

impl OpenCodeSupervisorLimits {
    /// Valida los plazos de inicio/cierre y los límites del flujo.
    pub fn validate(&self) -> Result<(), RunnerError> {
        if self.startup_timeout < OPENCODE_SUPERVISOR_MIN_TIMEOUT
            || self.startup_timeout > OPENCODE_SUPERVISOR_MAX_STARTUP_TIMEOUT
        {
            return Err(RunnerError::InvalidLimits {
                limit: "startup_timeout",
            });
        }
        if self.shutdown_timeout < OPENCODE_SUPERVISOR_MIN_TIMEOUT
            || self.shutdown_timeout > OPENCODE_SUPERVISOR_MAX_SHUTDOWN_TIMEOUT
        {
            return Err(RunnerError::InvalidLimits {
                limit: "shutdown_timeout",
            });
        }
        self.flow_limits.validate()?;
        Ok(())
    }
}

/// Metadatos seguros del ciclo de vida del proceso hijo supervisado.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OpenCodeSupervisorMetadata {
    /// Milisegundos desde el lanzamiento hasta superar el preflight de
    /// identidad (URL loopback + `/api/info` autenticado).
    pub startup_ms: u64,
    /// Milisegundos del flujo de sesión HTTP validado.
    pub flow_ms: u64,
    /// Milisegundos dedicados al cierre del proceso y sus hilos de lectura.
    pub shutdown_ms: u64,
    /// Milisegundos totales desde el inicio hasta la limpieza final.
    pub total_ms: u64,
    /// Bytes totales contados en `stdout` (nunca se exponen).
    pub stdout_bytes: usize,
    /// Bytes totales contados en `stderr` (nunca se exponen).
    pub stderr_bytes: usize,
    /// Código de salida del hijo al cerrarlo, si existe.
    pub child_exit_code: Option<i32>,
}

/// Resultado del supervisor experimental: flujo validado y metadatos.
///
/// `Debug` solo muestra metadatos, nunca respuesta, IDs, contraseña, URL,
/// cuerpos ni salida del proceso.
pub struct OpenCodeSupervisorOutcome {
    flow: OpenCodeFlowOutcome,
    metadata: OpenCodeSupervisorMetadata,
}

impl fmt::Debug for OpenCodeSupervisorOutcome {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("OpenCodeSupervisorOutcome")
            .field("metadata", &self.metadata)
            .finish()
    }
}

impl OpenCodeSupervisorOutcome {
    /// Flujo OpenCode validado contra `ApprovedAnalysis`.
    pub fn flow(&self) -> &OpenCodeFlowOutcome {
        &self.flow
    }

    /// Consume el resultado y devuelve el flujo validado.
    pub fn into_flow(self) -> OpenCodeFlowOutcome {
        self.flow
    }

    /// Metadatos acotados del ciclo de vida.
    pub fn metadata(&self) -> &OpenCodeSupervisorMetadata {
        &self.metadata
    }
}

/// Supervisor experimental del proceso OpenCode local.
///
/// En producción [`OpenCodeServeSupervisor::run`] devuelve siempre
/// [`RunnerError::RestrictedModeUnavailable`] antes de crear temporales,
/// lanzar procesos o realizar conexiones. Solo existe un camino interno de
/// pruebas con proceso nativo sintético.
pub struct OpenCodeServeSupervisor {
    executable: OpenCodeExecutable,
}

impl fmt::Debug for OpenCodeServeSupervisor {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("OpenCodeServeSupervisor")
            .field("executable", &self.executable)
            .field("production_enabled", &false)
            .field("experimental", &true)
            .finish()
    }
}

impl OpenCodeServeSupervisor {
    /// Crea el supervisor con un ejecutable nativo previamente seleccionado.
    ///
    /// La construcción no ejecuta el binario ni crea archivos. El supervisor
    /// sigue deshabilitado en producción.
    pub fn new(executable: OpenCodeExecutable) -> Self {
        Self { executable }
    }

    /// Ejecutable nativo verificado asociado.
    pub fn executable(&self) -> &OpenCodeExecutable {
        &self.executable
    }

    /// Capacidad experimental y motivo de bloqueo en producción.
    pub fn capability(&self) -> OpenCodeSupervisorCapability {
        opencode_supervisor_capability()
    }

    /// Intenta supervisar un servidor OpenCode local.
    ///
    /// Esta ruta de producción está deshabilitada: devuelve siempre
    /// [`RunnerError::RestrictedModeUnavailable`] sin usar la entrada, crear
    /// temporales, lanzar procesos ni abrir conexiones.
    pub fn run(
        &self,
        approved: &ApprovedAnalysis,
        options: &OpenCodeRequestOptions,
        limits: &OpenCodeSupervisorLimits,
        cancel: &CancellationToken,
    ) -> Result<OpenCodeSupervisorOutcome, RunnerError> {
        let _ = (approved, options, limits, cancel);
        Err(RunnerError::RestrictedModeUnavailable)
    }
}

#[cfg(test)]
mod pipeline {
    use std::ffi::OsString;
    use std::fs;
    use std::io::Read;
    use std::net::SocketAddrV4;
    use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
    use std::sync::mpsc::{self, Receiver};
    use std::sync::Arc;
    use std::thread::{self, JoinHandle};
    use std::time::{Duration, Instant};

    use trace_win_net::{
        verify_ipv4_loopback_connection_peer_owner, verify_ipv4_loopback_listener_owner,
        ConnectionOwnershipError, ListenerOwnershipError,
    };

    use super::{
        OpenCodeExecutable, OpenCodeSupervisorLimits, OpenCodeSupervisorMetadata,
        OpenCodeSupervisorOutcome, OPENCODE_SERVE_ARGS,
        OPENCODE_SUPERVISOR_MAX_INFO_RESPONSE_BYTES, OPENCODE_SUPERVISOR_MAX_STDERR_BYTES,
        OPENCODE_SUPERVISOR_MAX_STDOUT_BYTES,
    };
    use crate::approval::ApprovedAnalysis;
    use crate::error::RunnerError;
    use crate::opencode::{OpenCodeHttpContract, OpenCodeRequestOptions};
    use crate::opencode_connection::PreWriteVerifiedTransport;
    use crate::opencode_flow::{
        OpenCodeHttpRequest, OpenCodeHttpResponse, OpenCodeHttpTransport, OpenCodeLocalAuth,
        OpenCodeLocalEndpoint, OpenCodeSessionFlow,
    };
    use crate::opencode_response::parse_strict_json;
    use crate::process::{CancellationToken, ManagedExit, ManagedProcess};
    use crate::workspace::TempWorkspace;

    const POLL_INTERVAL: Duration = Duration::from_millis(5);
    const PASSWORD_BYTES: usize = 32;

    pub(crate) fn execute_simulated_with_executable(
        executable: &OpenCodeExecutable,
        approved: &ApprovedAnalysis,
        options: &OpenCodeRequestOptions,
        limits: &OpenCodeSupervisorLimits,
        cancel: &CancellationToken,
    ) -> Result<OpenCodeSupervisorOutcome, RunnerError> {
        execute_simulated_with_executable_and_rng(
            executable,
            approved,
            options,
            limits,
            cancel,
            getrandom::fill,
        )
    }

    pub(super) fn execute_simulated_with_executable_and_rng<F, E>(
        executable: &OpenCodeExecutable,
        approved: &ApprovedAnalysis,
        options: &OpenCodeRequestOptions,
        limits: &OpenCodeSupervisorLimits,
        cancel: &CancellationToken,
        fill: F,
    ) -> Result<OpenCodeSupervisorOutcome, RunnerError>
    where
        F: FnOnce(&mut [u8]) -> Result<(), E>,
    {
        limits.validate()?;
        if cancel.is_cancelled() {
            return Err(RunnerError::ProcessCancelled);
        }
        let contract = OpenCodeHttpContract::build(approved, options)?;
        let run_started = Instant::now();
        // CSPRNG del sistema antes de crear el workspace o lanzar el proceso:
        // si falla, se rechaza en cerrado sin material predecible ni spawn.
        let password = generate_password_with(fill)?;

        let workspace = TempWorkspace::create()?;
        for relative in [
            "config",
            "data",
            "state",
            "cache",
            "config/opencode",
            "empty-bin",
            "appdata",
            "localappdata",
        ] {
            fs::create_dir_all(workspace.root().join(relative)).map_err(|_| {
                RunnerError::TempIo {
                    operation: "opencode_profile",
                }
            })?;
        }
        let auth = OpenCodeLocalAuth::new(&password)?;
        let env = build_opencode_env(
            |key| std::env::var_os(key),
            &workspace,
            &password,
            contract.config_json(),
        );
        let args: Vec<OsString> = OPENCODE_SERVE_ARGS.iter().map(OsString::from).collect();

        let spawn_started = Instant::now();
        let mut child = ServerChild::spawn(executable, &args, workspace.work(), &env)?;
        let startup_deadline = spawn_started
            .checked_add(limits.startup_timeout)
            .ok_or(RunnerError::ProcessTimedOut)?;
        let port = child.wait_for_url(startup_deadline, cancel)?;
        if cancel.is_cancelled() {
            return Err(RunnerError::ProcessCancelled);
        }
        let server_pid = child.pid()?;
        child.ensure_running()?;
        verify_listener_owner(port, server_pid)?;
        let base_url = format!("http://127.0.0.1:{port}");
        let endpoint =
            OpenCodeLocalEndpoint::new(&base_url).map_err(|_| supervisor_invalid("server_url"))?;
        child.verify_identity(&endpoint, &auth, startup_deadline, cancel)?;
        if cancel.is_cancelled() {
            return Err(RunnerError::ProcessCancelled);
        }
        let startup_ms = duration_ms(spawn_started.elapsed());

        let flow = OpenCodeSessionFlow::new(endpoint, auth, limits.flow_limits.clone())?;
        let mut flow_transport = VerifiedLoopbackTransport::new(
            PreWriteVerifiedTransport::new(port, server_pid, verify_peer_connection)?,
            port,
            server_pid,
            verify_listener_owner,
        );
        let flow_started = Instant::now();
        let flow_result = flow.run_with_transport(&mut flow_transport, approved, options, cancel);
        let flow_ms = duration_ms(flow_started.elapsed());

        let shutdown_started = Instant::now();
        let shutdown_result = child.shutdown(limits.shutdown_timeout);
        let shutdown_ms = duration_ms(shutdown_started.elapsed());

        let flow_outcome = flow_result?;
        let report = shutdown_result?;
        if report.stdout_bytes > OPENCODE_SUPERVISOR_MAX_STDOUT_BYTES {
            return Err(RunnerError::ProcessOutputLimitExceeded {
                stream: "stdout",
                max: OPENCODE_SUPERVISOR_MAX_STDOUT_BYTES,
            });
        }
        if report.stderr_bytes > OPENCODE_SUPERVISOR_MAX_STDERR_BYTES {
            return Err(RunnerError::ProcessOutputLimitExceeded {
                stream: "stderr",
                max: OPENCODE_SUPERVISOR_MAX_STDERR_BYTES,
            });
        }
        if cancel.is_cancelled() {
            return Err(RunnerError::ProcessCancelled);
        }
        drop(workspace);
        let metadata = OpenCodeSupervisorMetadata {
            startup_ms,
            flow_ms,
            shutdown_ms,
            total_ms: duration_ms(run_started.elapsed()),
            stdout_bytes: report.stdout_bytes,
            stderr_bytes: report.stderr_bytes,
            child_exit_code: report.exit_code,
        };
        Ok(OpenCodeSupervisorOutcome {
            flow: flow_outcome,
            metadata,
        })
    }

    pub(super) fn generate_password() -> Result<String, RunnerError> {
        generate_password_with(getrandom::fill)
    }

    pub(super) fn generate_password_with<F, E>(fill: F) -> Result<String, RunnerError>
    where
        F: FnOnce(&mut [u8]) -> Result<(), E>,
    {
        let mut bytes = [0u8; PASSWORD_BYTES];
        fill(&mut bytes).map_err(|_| supervisor_invalid("rng_failed"))?;
        const HEX: &[u8; 16] = b"0123456789abcdef";
        let mut password = String::with_capacity(PASSWORD_BYTES * 2);
        for byte in bytes {
            password.push(HEX[(byte >> 4) as usize] as char);
            password.push(HEX[(byte & 0x0f) as usize] as char);
        }
        Ok(password)
    }

    fn verify_listener_owner(port: u16, pid: u32) -> Result<(), RunnerError> {
        verify_ipv4_loopback_listener_owner(port, pid).map_err(listener_ownership_error)
    }

    pub(super) fn listener_ownership_error(error: ListenerOwnershipError) -> RunnerError {
        match error {
            ListenerOwnershipError::WildcardListener => supervisor_invalid("listener_wildcard"),
            ListenerOwnershipError::AmbiguousListeners => supervisor_invalid("listener_ambiguous"),
            ListenerOwnershipError::ForeignProcess
            | ListenerOwnershipError::NonLoopbackListener
            | ListenerOwnershipError::PortNotFound => supervisor_invalid("listener_owner"),
            ListenerOwnershipError::ProcessNotAlive
            | ListenerOwnershipError::ApiFailure(_)
            | ListenerOwnershipError::InvalidTable
            | ListenerOwnershipError::UnsupportedPlatform
            | ListenerOwnershipError::InvalidArguments => supervisor_invalid("listener_identity"),
        }
    }

    pub(super) fn verify_peer_connection(
        client_local: SocketAddrV4,
        client_peer: SocketAddrV4,
        pid: u32,
    ) -> Result<(), RunnerError> {
        verify_ipv4_loopback_connection_peer_owner(client_local, client_peer, pid)
            .map_err(connection_ownership_error)
    }

    pub(super) fn connection_ownership_error(error: ConnectionOwnershipError) -> RunnerError {
        match error {
            ConnectionOwnershipError::ForeignProcess
            | ConnectionOwnershipError::ConnectionNotFound
            | ConnectionOwnershipError::AmbiguousConnections
            | ConnectionOwnershipError::InvalidState => supervisor_invalid("connection_owner"),
            ConnectionOwnershipError::ProcessNotAlive
            | ConnectionOwnershipError::ApiFailure(_)
            | ConnectionOwnershipError::InvalidTable
            | ConnectionOwnershipError::UnsupportedPlatform
            | ConnectionOwnershipError::InvalidArguments => {
                supervisor_invalid("connection_identity")
            }
        }
    }

    /// Transporte loopback que revalida la propiedad del listener por PID del
    /// hijo vivo antes y después de cada envío. La comprobación previa impide
    /// abrir la conexión si el puerto ya no pertenece al hijo; la posterior
    /// detecta una sustitución durante la petición y falla en cerrado.
    struct VerifiedLoopbackTransport<T, F> {
        inner: T,
        port: u16,
        pid: u32,
        verify: F,
    }

    impl<T, F> VerifiedLoopbackTransport<T, F>
    where
        T: OpenCodeHttpTransport,
        F: Fn(u16, u32) -> Result<(), RunnerError>,
    {
        fn new(inner: T, port: u16, pid: u32, verify: F) -> Self {
            Self {
                inner,
                port,
                pid,
                verify,
            }
        }
    }

    impl<T, F> OpenCodeHttpTransport for VerifiedLoopbackTransport<T, F>
    where
        T: OpenCodeHttpTransport,
        F: Fn(u16, u32) -> Result<(), RunnerError>,
    {
        fn send(
            &mut self,
            request: OpenCodeHttpRequest,
            cancel: &CancellationToken,
        ) -> Result<OpenCodeHttpResponse, RunnerError> {
            (self.verify)(self.port, self.pid)?;
            let result = self.inner.send(request, cancel);
            let after = (self.verify)(self.port, self.pid);
            match (result, after) {
                (_, Err(error)) => Err(error),
                (Ok(response), Ok(())) => Ok(response),
                (Err(error), Ok(())) => Err(error),
            }
        }
    }

    pub(super) fn build_opencode_env<F>(
        lookup: F,
        workspace: &TempWorkspace,
        password: &str,
        config_json: &str,
    ) -> Vec<(OsString, OsString)>
    where
        F: Fn(&str) -> Option<OsString>,
    {
        let root = workspace.root();
        let mut env = Vec::new();
        for key in ["SystemRoot", "WINDIR", "SystemDrive"] {
            if let Some(value) = lookup(key) {
                if !value.is_empty() {
                    env.push((OsString::from(key), value));
                }
            }
        }
        let paths = [
            ("HOME", workspace.home().to_path_buf()),
            ("USERPROFILE", workspace.home().to_path_buf()),
            ("APPDATA", root.join("appdata")),
            ("LOCALAPPDATA", root.join("localappdata")),
            ("XDG_CONFIG_HOME", root.join("config")),
            ("XDG_DATA_HOME", root.join("data")),
            ("XDG_STATE_HOME", root.join("state")),
            ("XDG_CACHE_HOME", root.join("cache")),
            ("TEMP", workspace.tmp().to_path_buf()),
            ("TMP", workspace.tmp().to_path_buf()),
            ("TMPDIR", workspace.tmp().to_path_buf()),
            ("OPENCODE_CONFIG_DIR", root.join("config").join("opencode")),
            ("PATH", root.join("empty-bin")),
        ];
        for (key, value) in paths {
            env.push((OsString::from(key), value.into_os_string()));
        }
        let values = [
            ("OPENCODE_DB", ":memory:"),
            ("OPENCODE_CONFIG_CONTENT", config_json),
            ("OPENCODE_DISABLE_PROJECT_CONFIG", "1"),
            ("OPENCODE_DISABLE_CLAUDE_CODE", "1"),
            ("OPENCODE_DISABLE_MODELS_FETCH", "1"),
            ("OPENCODE_DISABLE_AUTOUPDATE", "1"),
            ("OPENCODE_PASSWORD", password),
            ("NO_COLOR", "1"),
            ("TERM", "dumb"),
            ("LANG", "C"),
            ("LC_ALL", "C"),
        ];
        for (key, value) in values {
            env.push((OsString::from(key), OsString::from(value)));
        }
        env
    }

    struct ShutdownReport {
        exit_code: Option<i32>,
        stdout_bytes: usize,
        stderr_bytes: usize,
    }

    struct ServerChild {
        process: ManagedProcess,
        stdout_rx: Receiver<Vec<u8>>,
        stdout_thread: Option<JoinHandle<()>>,
        stderr_thread: Option<JoinHandle<()>>,
        stdout_total: Arc<AtomicUsize>,
        stderr_total: Arc<AtomicUsize>,
        stdout_exceeded: Arc<AtomicBool>,
        stderr_exceeded: Arc<AtomicBool>,
    }

    impl ServerChild {
        fn spawn(
            executable: &OpenCodeExecutable,
            args: &[OsString],
            cwd: &std::path::Path,
            env: &[(OsString, OsString)],
        ) -> Result<Self, RunnerError> {
            let mut process = ManagedProcess::spawn(executable.path(), args, cwd, env, || {
                executable.reverify_sha256()
            })?;
            let stdout = process
                .take_stdout()
                .ok_or(RunnerError::ProcessSpawnFailed)?;
            let stderr = process
                .take_stderr()
                .ok_or(RunnerError::ProcessSpawnFailed)?;
            let (stdout_rx, stdout_thread, stdout_total, stdout_exceeded) =
                spawn_stdout_reader(stdout);
            let (stderr_thread, stderr_total, stderr_exceeded) = spawn_stderr_reader(stderr);
            Ok(Self {
                process,
                stdout_rx,
                stdout_thread: Some(stdout_thread),
                stderr_thread: Some(stderr_thread),
                stdout_total,
                stderr_total,
                stdout_exceeded,
                stderr_exceeded,
            })
        }

        fn check_output_limits(&self) -> Result<(), RunnerError> {
            if self.stdout_exceeded.load(Ordering::Acquire) {
                return Err(RunnerError::ProcessOutputLimitExceeded {
                    stream: "stdout",
                    max: OPENCODE_SUPERVISOR_MAX_STDOUT_BYTES,
                });
            }
            if self.stderr_exceeded.load(Ordering::Acquire) {
                return Err(RunnerError::ProcessOutputLimitExceeded {
                    stream: "stderr",
                    max: OPENCODE_SUPERVISOR_MAX_STDERR_BYTES,
                });
            }
            Ok(())
        }

        fn ensure_running(&mut self) -> Result<(), RunnerError> {
            match self.process.try_wait()? {
                ManagedExit::Running => Ok(()),
                ManagedExit::Exited => Err(supervisor_invalid("server_exited")),
            }
        }

        fn pid(&self) -> Result<u32, RunnerError> {
            self.process
                .pid()
                .map_err(|_| supervisor_invalid("listener_identity"))
        }

        fn wait_for_url(
            &mut self,
            deadline: Instant,
            cancel: &CancellationToken,
        ) -> Result<u16, RunnerError> {
            loop {
                if cancel.is_cancelled() {
                    return Err(RunnerError::ProcessCancelled);
                }
                self.check_output_limits()?;
                self.ensure_running()?;
                if Instant::now() >= deadline {
                    return Err(RunnerError::ProcessTimedOut);
                }
                if let Ok(line) = self.stdout_rx.try_recv() {
                    if let Some(port) = parse_ready_line(&line)? {
                        return Ok(port);
                    }
                }
                thread::sleep(POLL_INTERVAL);
            }
        }

        fn verify_identity(
            &mut self,
            endpoint: &OpenCodeLocalEndpoint,
            auth: &OpenCodeLocalAuth,
            deadline: Instant,
            cancel: &CancellationToken,
        ) -> Result<(), RunnerError> {
            if cancel.is_cancelled() {
                return Err(RunnerError::ProcessCancelled);
            }
            self.check_output_limits()?;
            self.ensure_running()?;
            let pid = self.pid()?;
            verify_listener_owner(endpoint.port(), pid)?;
            let remaining = active_remaining(deadline)?;
            let url = endpoint
                .url_for("/api/info")
                .map_err(|_| supervisor_invalid("server_identity"))?;
            let request = OpenCodeHttpRequest::new(
                "GET",
                url,
                auth.authorization_header().to_owned(),
                None,
                remaining,
                OPENCODE_SUPERVISOR_MAX_INFO_RESPONSE_BYTES,
            );
            let mut transport = VerifiedLoopbackTransport::new(
                PreWriteVerifiedTransport::new(endpoint.port(), pid, verify_peer_connection)?,
                endpoint.port(),
                pid,
                verify_listener_owner,
            );
            let response = match transport.send(request, cancel) {
                Ok(response) => response,
                Err(RunnerError::OpenCodeFlowCancelled) => {
                    return Err(RunnerError::ProcessCancelled);
                }
                Err(RunnerError::OpenCodeFlowTimedOut) => {
                    return Err(RunnerError::ProcessTimedOut);
                }
                Err(RunnerError::ResponseTooLarge { max }) => {
                    return Err(RunnerError::ResponseTooLarge { max });
                }
                Err(error @ RunnerError::OpenCodeSupervisorInvalid { .. }) => {
                    return Err(error);
                }
                Err(_) => return Err(supervisor_invalid("server_identity")),
            };
            self.check_output_limits()?;
            self.ensure_running()?;
            if cancel.is_cancelled() {
                return Err(RunnerError::ProcessCancelled);
            }
            if Instant::now() >= deadline {
                return Err(RunnerError::ProcessTimedOut);
            }
            match response.status() {
                200 => {}
                401 => return Err(supervisor_invalid("unauthorized")),
                _ => return Err(supervisor_invalid("server_identity")),
            }
            validate_info_body(response.body(), endpoint)?;
            Ok(())
        }

        fn shutdown(mut self, timeout: Duration) -> Result<ShutdownReport, RunnerError> {
            let exit_code = self
                .process
                .terminate_and_wait(timeout)
                .map_err(|_| supervisor_invalid("shutdown_failed"))?;
            if let Some(handle) = self.stdout_thread.take() {
                handle
                    .join()
                    .map_err(|_| supervisor_invalid("shutdown_failed"))?;
            }
            if let Some(handle) = self.stderr_thread.take() {
                handle
                    .join()
                    .map_err(|_| supervisor_invalid("shutdown_failed"))?;
            }
            Ok(ShutdownReport {
                exit_code,
                stdout_bytes: self.stdout_total.load(Ordering::Acquire),
                stderr_bytes: self.stderr_total.load(Ordering::Acquire),
            })
        }
    }

    impl Drop for ServerChild {
        fn drop(&mut self) {
            let _ = self.process.terminate_and_wait(Duration::from_millis(500));
            if let Some(handle) = self.stdout_thread.take() {
                let _ = handle.join();
            }
            if let Some(handle) = self.stderr_thread.take() {
                let _ = handle.join();
            }
        }
    }

    fn spawn_stdout_reader(
        mut reader: impl Read + Send + 'static,
    ) -> (
        Receiver<Vec<u8>>,
        JoinHandle<()>,
        Arc<AtomicUsize>,
        Arc<AtomicBool>,
    ) {
        let (sender, receiver) = mpsc::channel();
        let total = Arc::new(AtomicUsize::new(0));
        let exceeded = Arc::new(AtomicBool::new(false));
        let thread_total = Arc::clone(&total);
        let thread_exceeded = Arc::clone(&exceeded);
        let handle = thread::spawn(move || {
            let mut chunk = [0u8; 4096];
            let mut line = Vec::new();
            let mut total_seen = 0usize;
            loop {
                match reader.read(&mut chunk) {
                    Ok(0) => break,
                    Ok(read) => {
                        total_seen = total_seen.saturating_add(read);
                        thread_total.store(total_seen, Ordering::Release);
                        if total_seen > OPENCODE_SUPERVISOR_MAX_STDOUT_BYTES {
                            thread_exceeded.store(true, Ordering::Release);
                            break;
                        }
                        for &byte in &chunk[..read] {
                            if byte == b'\n' {
                                let mut clean = std::mem::take(&mut line);
                                if clean.last() == Some(&b'\r') {
                                    clean.pop();
                                }
                                if sender.send(clean).is_err() {
                                    return;
                                }
                            } else if byte != b'\r' {
                                line.push(byte);
                            }
                        }
                    }
                    Err(error) if error.kind() == std::io::ErrorKind::Interrupted => continue,
                    Err(_) => break,
                }
            }
            if !line.is_empty() {
                let _ = sender.send(line);
            }
        });
        (receiver, handle, total, exceeded)
    }

    fn spawn_stderr_reader(
        mut reader: impl Read + Send + 'static,
    ) -> (JoinHandle<()>, Arc<AtomicUsize>, Arc<AtomicBool>) {
        let total = Arc::new(AtomicUsize::new(0));
        let exceeded = Arc::new(AtomicBool::new(false));
        let thread_total = Arc::clone(&total);
        let thread_exceeded = Arc::clone(&exceeded);
        let handle = thread::spawn(move || {
            let mut chunk = [0u8; 4096];
            let mut total_seen = 0usize;
            loop {
                match reader.read(&mut chunk) {
                    Ok(0) => break,
                    Ok(read) => {
                        total_seen = total_seen.saturating_add(read);
                        thread_total.store(total_seen, Ordering::Release);
                        if total_seen > OPENCODE_SUPERVISOR_MAX_STDERR_BYTES {
                            thread_exceeded.store(true, Ordering::Release);
                            break;
                        }
                    }
                    Err(error) if error.kind() == std::io::ErrorKind::Interrupted => continue,
                    Err(_) => break,
                }
            }
        });
        (handle, total, exceeded)
    }

    pub(super) fn parse_ready_line(line: &[u8]) -> Result<Option<u16>, RunnerError> {
        let text = std::str::from_utf8(line).map_err(|_| supervisor_invalid("server_url"))?;
        let mut found: Option<u16> = None;
        let mut search_from = 0usize;
        loop {
            let rest = &text[search_from..];
            let next_http = rest.find("http://");
            let next_https = rest.find("https://");
            let candidate = match (next_http, next_https) {
                (None, None) => break,
                (Some(http), None) => (http, "http://"),
                (None, Some(https)) => (https, "https://"),
                (Some(http), Some(https)) => {
                    if http <= https {
                        (http, "http://")
                    } else {
                        (https, "https://")
                    }
                }
            };
            let start = search_from + candidate.0;
            if candidate.1 != "http://" {
                return Err(supervisor_invalid("server_url"));
            }
            let after_scheme = &text[start + "http://".len()..];
            let Some(after_host) = after_scheme.strip_prefix("127.0.0.1:") else {
                return Err(supervisor_invalid("server_url"));
            };
            let digits_len = after_host
                .bytes()
                .take_while(|byte| byte.is_ascii_digit())
                .count();
            if digits_len == 0 || digits_len > 5 {
                return Err(supervisor_invalid("server_url"));
            }
            let digits = &after_host[..digits_len];
            if digits.starts_with('0') {
                return Err(supervisor_invalid("server_url"));
            }
            let port: u16 = digits
                .parse()
                .map_err(|_| supervisor_invalid("server_url"))?;
            if port == 0 {
                return Err(supervisor_invalid("server_url"));
            }
            if let Some(next) = after_host.as_bytes().get(digits_len) {
                if next.is_ascii_alphanumeric() || matches!(*next, b'.' | b':' | b'_' | b'-') {
                    return Err(supervisor_invalid("server_url"));
                }
            }
            match found {
                Some(previous) if previous != port => {
                    return Err(supervisor_invalid("server_url"));
                }
                Some(_) => return Err(supervisor_invalid("server_url")),
                None => found = Some(port),
            }
            search_from = start + "http://".len() + "127.0.0.1:".len() + digits_len;
        }
        Ok(found)
    }

    fn validate_info_body(
        body: &[u8],
        expected: &OpenCodeLocalEndpoint,
    ) -> Result<(), RunnerError> {
        let value = parse_strict_json(body, OPENCODE_SUPERVISOR_MAX_INFO_RESPONSE_BYTES)
            .map_err(|_| supervisor_invalid("server_identity"))?;
        let root = value
            .as_object()
            .ok_or_else(|| supervisor_invalid("server_identity"))?;
        let data = match root.get("data") {
            Some(serde_json::Value::Object(data)) => data,
            Some(_) => return Err(supervisor_invalid("server_identity")),
            None => root,
        };
        if data.get("version").and_then(serde_json::Value::as_str)
            != Some(crate::VERIFIED_OPENCODE_HTTP_VERSION)
        {
            return Err(supervisor_invalid("server_identity"));
        }
        let urls = data
            .get("urls")
            .and_then(serde_json::Value::as_array)
            .ok_or_else(|| supervisor_invalid("server_identity"))?;
        if urls.is_empty() {
            return Err(supervisor_invalid("server_identity"));
        }
        for url in urls {
            let url = url
                .as_str()
                .ok_or_else(|| supervisor_invalid("server_identity"))?;
            let endpoint = OpenCodeLocalEndpoint::new(url)
                .map_err(|_| supervisor_invalid("server_identity"))?;
            if endpoint.port() != expected.port() || endpoint.base_url() != expected.base_url() {
                return Err(supervisor_invalid("server_identity"));
            }
        }
        Ok(())
    }

    fn active_remaining(deadline: Instant) -> Result<Duration, RunnerError> {
        let now = Instant::now();
        if now >= deadline {
            return Err(RunnerError::ProcessTimedOut);
        }
        Ok(deadline.saturating_duration_since(now))
    }

    fn supervisor_invalid(reason: &'static str) -> RunnerError {
        RunnerError::OpenCodeSupervisorInvalid { reason }
    }

    fn duration_ms(duration: Duration) -> u64 {
        u64::try_from(duration.as_millis()).unwrap_or(u64::MAX)
    }

    mod ownership_transport_tests {
        use super::*;
        use std::sync::atomic::{AtomicUsize, Ordering};
        use std::sync::Arc;

        struct RecordingTransport {
            sends: usize,
        }

        impl OpenCodeHttpTransport for RecordingTransport {
            fn send(
                &mut self,
                _request: OpenCodeHttpRequest,
                _cancel: &CancellationToken,
            ) -> Result<OpenCodeHttpResponse, RunnerError> {
                self.sends += 1;
                Ok(OpenCodeHttpResponse::new(204, Vec::new()))
            }
        }

        fn request(port: u16) -> OpenCodeHttpRequest {
            OpenCodeHttpRequest::new(
                "GET",
                format!("http://127.0.0.1:{port}/api/info"),
                "Basic sintético".to_owned(),
                None,
                Duration::from_millis(100),
                1024,
            )
        }

        #[test]
        fn transport_verifies_before_and_after_each_send_and_blocks_failures() {
            let checks = Arc::new(AtomicUsize::new(0));
            let checks_for_closure = Arc::clone(&checks);
            let mut transport = VerifiedLoopbackTransport::new(
                RecordingTransport { sends: 0 },
                4321,
                99,
                move |port, pid| {
                    assert_eq!(port, 4321);
                    assert_eq!(pid, 99);
                    checks_for_closure.fetch_add(1, Ordering::SeqCst);
                    Ok(())
                },
            );
            transport
                .send(request(4321), &CancellationToken::new())
                .expect("envío con propiedad válida");
            assert_eq!(checks.load(Ordering::SeqCst), 2);
            assert_eq!(transport.inner.sends, 1);

            let mut transport = VerifiedLoopbackTransport::new(
                RecordingTransport { sends: 0 },
                4321,
                99,
                |_, _| Err(supervisor_invalid("listener_owner")),
            );
            let error = transport
                .send(request(4321), &CancellationToken::new())
                .expect_err("la comprobación previa debe bloquear el envío");
            assert_eq!(
                error,
                RunnerError::OpenCodeSupervisorInvalid {
                    reason: "listener_owner"
                }
            );
            assert_eq!(transport.inner.sends, 0);

            let checks = Arc::new(AtomicUsize::new(0));
            let checks_for_closure = Arc::clone(&checks);
            let mut transport = VerifiedLoopbackTransport::new(
                RecordingTransport { sends: 0 },
                4321,
                99,
                move |_, _| {
                    if checks_for_closure.fetch_add(1, Ordering::SeqCst) == 0 {
                        Ok(())
                    } else {
                        Err(supervisor_invalid("listener_ambiguous"))
                    }
                },
            );
            let error = transport
                .send(request(4321), &CancellationToken::new())
                .expect_err("la comprobación posterior debe detectar el cambio");
            assert_eq!(
                error,
                RunnerError::OpenCodeSupervisorInvalid {
                    reason: "listener_ambiguous"
                }
            );
            assert_eq!(checks.load(Ordering::SeqCst), 2);
            assert_eq!(transport.inner.sends, 1);
        }
    }
}

#[cfg(test)]
mod tests {
    use std::collections::HashMap;
    use std::ffi::OsString;
    use std::fs;
    use std::io::Read;
    use std::net::TcpListener;
    use std::path::{Path, PathBuf};
    use std::process::Command;
    use std::sync::mpsc;
    use std::thread;
    use std::time::{Duration, Instant};

    use trace_analysis::{AnalysisRequest, IncidentPackage};

    use super::pipeline::{
        build_opencode_env, connection_ownership_error, execute_simulated_with_executable,
        execute_simulated_with_executable_and_rng, generate_password, generate_password_with,
        listener_ownership_error, parse_ready_line, verify_peer_connection,
    };
    use super::*;
    use crate::opencode::OpenCodeModel;
    use crate::opencode_connection::PreWriteVerifiedTransport;
    use crate::opencode_flow::{OpenCodeHttpRequest, OpenCodeHttpTransport};
    use crate::runner::common;
    use crate::workspace::TempWorkspace;

    struct SyntheticHelper(std::process::Child);

    impl Drop for SyntheticHelper {
        fn drop(&mut self) {
            let _ = self.0.kill();
            let _ = self.0.wait();
        }
    }

    const PASSWORD_FOR_ENV_TEST: &str = "local-test-password-0123456789";

    fn simulated_opencode(mode: &str) -> (common::TempDir, OpenCodeExecutable) {
        let dir = common::TempDir::new(&format!("opencode-sim-{mode}"));
        let source = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("tests")
            .join("support")
            .join("fake_opencode_serve.rs");
        let file_name = if cfg!(windows) {
            format!("trace-runner-opencode-sim-{mode}.exe")
        } else {
            format!("trace-runner-opencode-sim-{mode}")
        };
        let target = dir.path().join(file_name);
        let rustc = std::env::var_os("RUSTC").unwrap_or_else(|| OsString::from("rustc"));
        let output = Command::new(rustc)
            .arg("--edition=2021")
            .arg("--crate-name")
            .arg("trace_runner_fake_opencode_serve")
            .arg("-C")
            .arg("debuginfo=0")
            .arg("-o")
            .arg(&target)
            .arg(&source)
            .output()
            .expect("invocar rustc para compilar serve sintético");
        assert!(
            output.status.success(),
            "no se pudo compilar serve sintético: {}",
            String::from_utf8_lossy(&output.stderr)
        );
        let executable = OpenCodeExecutable::select(&target).expect("ejecutable sintético");
        (dir, executable)
    }

    fn sidecar_path(exe: &Path, suffix: &str) -> PathBuf {
        let mut path = exe.as_os_str().to_os_string();
        path.push(suffix);
        PathBuf::from(path)
    }

    fn wait_for_path(path: &Path, timeout: Duration) -> bool {
        let deadline = Instant::now() + timeout;
        while Instant::now() < deadline {
            if path.exists() {
                return true;
            }
            thread::sleep(Duration::from_millis(5));
        }
        path.exists()
    }

    fn parse_foreign_ready(text: &str) -> (u16, u32) {
        let mut port = None;
        let mut pid = None;
        for field in text.split_whitespace() {
            if let Some(value) = field.strip_prefix("port=") {
                port = value.parse::<u16>().ok();
            }
            if let Some(value) = field.strip_prefix("pid=") {
                pid = value.parse::<u32>().ok();
            }
        }
        (port.expect("puerto ajeno"), pid.expect("pid ajeno"))
    }

    fn assert_workspace_gone(exe: &Path) {
        let cwd_path = sidecar_path(exe, ".cwd");
        let cwd = fs::read_to_string(&cwd_path).expect("cwd del proceso sintético");
        let cwd = PathBuf::from(cwd);
        assert!(!cwd.exists(), "cwd temporal aún existe: {}", cwd.display());
        let root = cwd.parent().expect("raíz temporal");
        assert!(
            !root.exists(),
            "raíz temporal aún existe: {}",
            root.display()
        );
    }

    fn request_lines(exe: &Path) -> Vec<String> {
        let path = sidecar_path(exe, ".requests");
        let text = fs::read_to_string(path).unwrap_or_default();
        text.lines().map(str::to_owned).collect()
    }

    fn synthetic_approved() -> (common::TempDir, ApprovedAnalysis, OpenCodeRequestOptions) {
        let temp = common::TempDir::new("opencode-supervisor-approved");
        let package_dir = common::base_v02_with_logs_export(
            &temp,
            &["shot-inicial"],
            &["entry-10-aaaaaaaaaaaaaaaa"],
            "El botón debía guardar",
            "El botón no guardó",
        );
        let package = IncidentPackage::open(&package_dir).expect("abrir paquete sintético");
        let request = AnalysisRequest::new()
            .with_screenshot("shot-inicial")
            .with_log_entry("entry-10-aaaaaaaaaaaaaaaa");
        let preview = package
            .prepare_model_input(&request)
            .expect("vista previa sintética");
        let approved = ApprovedAnalysis::approve(preview).expect("aprobar vista previa");
        let model = OpenCodeModel::new("poc-local", "poc-model").expect("modelo");
        let workspace = temp.path().join("provider-workspace");
        let options = OpenCodeRequestOptions::new(
            model,
            "http://127.0.0.1:41234/v1",
            &workspace.to_string_lossy(),
        )
        .expect("opciones OpenCode");
        (temp, approved, options)
    }

    fn limits() -> OpenCodeSupervisorLimits {
        OpenCodeSupervisorLimits {
            startup_timeout: Duration::from_secs(2),
            shutdown_timeout: Duration::from_millis(800),
            flow_limits: OpenCodeFlowLimits::default(),
        }
    }

    #[test]
    fn public_supervisor_is_disabled_and_matches_documented_serve_args() {
        assert_eq!(
            OPENCODE_SERVE_ARGS,
            &["serve", "--hostname", "127.0.0.1", "--port", "0"]
        );
        assert_eq!(OPENCODE_SERVE_ARGS.len(), 5);
        assert!(!OPENCODE_SUPERVISOR_BLOCKED_REASON.is_empty());
        assert!(OPENCODE_SUPERVISOR_BLOCKED_REASON.contains("deshabilitado"));
        let capability = opencode_supervisor_capability();
        assert!(capability.experimental);
        assert!(!capability.production_enabled);
        assert_eq!(capability.verified_serve_args, OPENCODE_SERVE_ARGS);
        assert_eq!(
            capability.blocking_reason,
            OPENCODE_SUPERVISOR_BLOCKED_REASON
        );
        assert!(OpenCodeSupervisorLimits::default().validate().is_ok());
        for (limits, expected) in [
            (
                OpenCodeSupervisorLimits {
                    startup_timeout: Duration::from_millis(99),
                    ..OpenCodeSupervisorLimits::default()
                },
                RunnerError::InvalidLimits {
                    limit: "startup_timeout",
                },
            ),
            (
                OpenCodeSupervisorLimits {
                    startup_timeout: Duration::from_secs(61),
                    ..OpenCodeSupervisorLimits::default()
                },
                RunnerError::InvalidLimits {
                    limit: "startup_timeout",
                },
            ),
            (
                OpenCodeSupervisorLimits {
                    shutdown_timeout: Duration::from_millis(99),
                    ..OpenCodeSupervisorLimits::default()
                },
                RunnerError::InvalidLimits {
                    limit: "shutdown_timeout",
                },
            ),
            (
                OpenCodeSupervisorLimits {
                    shutdown_timeout: Duration::from_secs(31),
                    ..OpenCodeSupervisorLimits::default()
                },
                RunnerError::InvalidLimits {
                    limit: "shutdown_timeout",
                },
            ),
        ] {
            assert_eq!(limits.validate().expect_err("límites inválidos"), expected);
        }
        let invalid_flow = OpenCodeSupervisorLimits {
            flow_limits: crate::opencode_flow::OpenCodeFlowLimits {
                total_timeout: Duration::from_millis(50),
                ..crate::opencode_flow::OpenCodeFlowLimits::default()
            },
            ..OpenCodeSupervisorLimits::default()
        };
        assert_eq!(
            invalid_flow.validate().expect_err("flujo inválido"),
            RunnerError::OpenCodeFlowInvalid {
                reason: "total_timeout"
            }
        );

        let (_exe_dir, executable) = simulated_opencode("success");
        let exe_path = executable.path().to_path_buf();
        let debug_exe = format!("{executable:?}");
        assert!(!debug_exe.contains(&exe_path.to_string_lossy().to_string()));
        assert!(!debug_exe.contains("trace-runner-opencode-sim"));
        let supervisor = OpenCodeServeSupervisor::new(executable);
        let (_temp, approved, options) = synthetic_approved();
        let error = supervisor
            .run(&approved, &options, &limits(), &CancellationToken::new())
            .expect_err("supervisor bloqueado en producción");
        assert_eq!(error, RunnerError::RestrictedModeUnavailable);
        assert_eq!(error.code(), "restricted_mode_unavailable");
        assert!(!sidecar_path(&exe_path, ".started").exists());
        let debug = format!("{supervisor:?}");
        assert!(debug.contains("production_enabled: false"));
        assert!(debug.contains("experimental: true"));
        assert!(!debug.contains(&exe_path.to_string_lossy().to_string()));

        let script_dir = common::TempDir::new("opencode-script");
        let script = script_dir.path().join("opencode.cmd");
        fs::write(&script, b"@echo off\r\n").expect("script sintético");
        assert_eq!(
            OpenCodeExecutable::select(&script).expect_err("script rechazado"),
            RunnerError::ExecutableNotNative
        );
        assert_eq!(
            OpenCodeExecutable::select(Path::new("relative/opencode.exe"))
                .expect_err("ruta relativa rechazada"),
            RunnerError::InvalidExecutablePath
        );
    }

    #[test]
    fn synthetic_serve_success_runs_real_flow_and_cleans_workspace() {
        let (_exe_dir, executable) = simulated_opencode("success");
        let exe_path = executable.path().to_path_buf();
        let (_temp, approved, options) = synthetic_approved();
        let outcome = execute_simulated_with_executable(
            &executable,
            &approved,
            &options,
            &limits(),
            &CancellationToken::new(),
        )
        .expect("supervisor con serve sintético");
        let online = outcome.flow().validated();
        assert_eq!(online.session_id(), "ses_supervisor_synthetic01");
        assert_eq!(online.turn_id(), "msg_supervisor_user01");
        assert_eq!(online.citations(), 1);
        assert_eq!(
            online.response().findings[0].evidence_ids,
            ["image:shot-inicial"]
        );
        assert_eq!(online.response().summary, "Respuesta sintética supervisada");
        let metadata = outcome.metadata();
        assert!(
            metadata.startup_ms >= 20,
            "startup_ms={}",
            metadata.startup_ms
        );
        assert!(metadata.total_ms >= metadata.startup_ms);
        assert!(metadata.stdout_bytes > 0);
        assert_eq!(metadata.stderr_bytes, 0);
        let _ = metadata.flow_ms;
        let _ = metadata.shutdown_ms;
        let _ = metadata.child_exit_code;

        let started = fs::read_to_string(sidecar_path(&exe_path, ".started"))
            .expect("marca de inicio del proceso sintético");
        assert_eq!(started, "args_ok env_ok");
        let requests = request_lines(&exe_path);
        let expected_paths = [
            "GET /api/info",
            "POST /api/session",
            "POST /api/session/ses_supervisor_synthetic01/prompt",
            "POST /api/experimental/session/ses_supervisor_synthetic01/wait",
            "GET /api/session/ses_supervisor_synthetic01/message",
            "DELETE /api/session/ses_supervisor_synthetic01",
        ];
        assert_eq!(requests.len(), expected_paths.len());
        for (line, expected) in requests.iter().zip(expected_paths) {
            assert!(line.starts_with(expected), "petición inesperada: {line}");
            assert!(
                line.ends_with("auth=ok present=yes"),
                "autenticación incorrecta: {line}"
            );
        }
        assert_workspace_gone(&exe_path);

        let debug = format!("{outcome:?}");
        for forbidden in [
            "http://",
            "Basic ",
            "OPENCODE_PASSWORD",
            "ses_supervisor",
            "msg_supervisor",
            "Respuesta sintética",
            "image:shot-inicial",
            "trace-runner-opencode-sim",
        ] {
            assert!(
                !debug.contains(forbidden),
                "Debug filtró {forbidden}: {debug}"
            );
        }
    }

    #[test]
    fn job_object_terminates_synthetic_grandchild_tree_and_cleans_workspace() {
        let (_exe_dir, executable) = simulated_opencode("tree-success");
        let exe_path = executable.path().to_path_buf();
        let (_temp, approved, options) = synthetic_approved();
        let outcome = execute_simulated_with_executable(
            &executable,
            &approved,
            &options,
            &limits(),
            &CancellationToken::new(),
        )
        .expect("supervisor con árbol sintético");
        assert_eq!(outcome.flow().validated().citations(), 1);
        let heartbeat = sidecar_path(&exe_path, ".grandchild-heartbeat");
        assert!(
            heartbeat.exists(),
            "el nieto sintético debe haber arrancado"
        );
        let size = fs::metadata(&heartbeat).expect("latido").len();
        thread::sleep(Duration::from_millis(120));
        assert_eq!(
            fs::metadata(&heartbeat).expect("latido").len(),
            size,
            "el Job Object debe terminar también al nieto"
        );
        assert_workspace_gone(&exe_path);
    }

    #[test]
    fn altered_executable_is_reverified_before_spawn() {
        let (_exe_dir, executable) = simulated_opencode("success");
        let exe_path = executable.path().to_path_buf();
        let (_temp, approved, options) = synthetic_approved();
        let mut bytes = fs::read(&exe_path).expect("leer ejecutable sintético");
        bytes.extend_from_slice(b"altered");
        fs::write(&exe_path, bytes).expect("alterar ejecutable sintético");
        let error = execute_simulated_with_executable(
            &executable,
            &approved,
            &options,
            &limits(),
            &CancellationToken::new(),
        )
        .expect_err("ejecutable alterado");
        assert_eq!(error, RunnerError::ExecutableChanged);
        assert!(!sidecar_path(&exe_path, ".started").exists());
    }

    #[test]
    fn identity_and_startup_failures_have_no_data_calls_and_clean_workspace() {
        let (_temp, approved, options) = synthetic_approved();
        let fast_startup = OpenCodeSupervisorLimits {
            startup_timeout: Duration::from_secs(3),
            ..limits()
        };
        let cases: &[(&str, &str)] = &[
            ("bad-url", "server_url"),
            ("external-url", "server_url"),
            ("https-url", "server_url"),
            ("exit-early", "server_exited"),
            ("wrong-version", "server_identity"),
            ("wrong-urls", "server_identity"),
            ("duplicate-json", "server_identity"),
            ("wrong-password", "unauthorized"),
        ];
        for (mode, reason) in cases {
            let (_exe_dir, executable) = simulated_opencode(mode);
            let exe_path = executable.path().to_path_buf();
            let error = execute_simulated_with_executable(
                &executable,
                &approved,
                &options,
                &fast_startup,
                &CancellationToken::new(),
            )
            .expect_err("el servidor sintético inválido debe rechazarse");
            assert_eq!(
                error,
                RunnerError::OpenCodeSupervisorInvalid { reason },
                "modo {mode}"
            );
            assert_eq!(error.code(), "opencode_supervisor_invalid");
            let rendered = format!("{error} {error:?}");
            for forbidden in [
                "http://",
                "Basic ",
                "ses_supervisor",
                "trace-runner-opencode-sim",
                "OPENCODE_PASSWORD",
                "Respuesta sintética",
            ] {
                assert!(
                    !rendered.contains(forbidden),
                    "error filtró {forbidden}: {rendered}"
                );
            }
            let requests = request_lines(&exe_path);
            match *mode {
                "bad-url" | "external-url" | "https-url" | "exit-early" => {
                    assert!(requests.is_empty(), "modo {mode}: {requests:?}");
                }
                "wrong-password" => {
                    assert_eq!(requests.len(), 1);
                    assert!(requests[0].starts_with("GET /api/info"));
                    assert!(requests[0].ends_with("auth=bad present=yes"));
                }
                _ => {
                    assert_eq!(requests.len(), 1, "modo {mode}: {requests:?}");
                    assert!(requests[0].starts_with("GET /api/info"));
                    assert!(requests[0].ends_with("auth=ok present=yes"));
                }
            }
            assert!(
                requests.iter().all(|line| !line.contains("/api/session")),
                "modo {mode} envió datos antes del preflight: {requests:?}"
            );
            assert_workspace_gone(&exe_path);
        }

        let (_exe_dir, executable) = simulated_opencode("oversize-info");
        let exe_path = executable.path().to_path_buf();
        let error = execute_simulated_with_executable(
            &executable,
            &approved,
            &options,
            &fast_startup,
            &CancellationToken::new(),
        )
        .expect_err("respuesta /api/info excesiva");
        assert_eq!(
            error,
            RunnerError::ResponseTooLarge {
                max: OPENCODE_SUPERVISOR_MAX_INFO_RESPONSE_BYTES
            }
        );
        let requests = request_lines(&exe_path);
        assert_eq!(requests.len(), 1);
        assert!(requests[0].starts_with("GET /api/info"));
        assert_workspace_gone(&exe_path);
    }

    #[test]
    fn startup_timeout_cancel_and_output_limits_kill_child_and_cleanup() {
        let (_temp, approved, options) = synthetic_approved();

        let (_exe_dir, executable) = simulated_opencode("no-url");
        let exe_path = executable.path().to_path_buf();
        let timeout_limits = OpenCodeSupervisorLimits {
            startup_timeout: Duration::from_millis(1500),
            shutdown_timeout: Duration::from_millis(500),
            ..limits()
        };
        let started = Instant::now();
        let error = execute_simulated_with_executable(
            &executable,
            &approved,
            &options,
            &timeout_limits,
            &CancellationToken::new(),
        )
        .expect_err("sin URL debe vencer el plazo de inicio");
        assert_eq!(error, RunnerError::ProcessTimedOut);
        assert!(started.elapsed() < Duration::from_secs(4));
        assert_eq!(
            fs::read_to_string(sidecar_path(&exe_path, ".started")).unwrap(),
            "args_ok env_ok"
        );
        let heartbeat = sidecar_path(&exe_path, ".heartbeat");
        let heartbeat_size = fs::metadata(&heartbeat).map(|meta| meta.len()).unwrap_or(0);
        thread::sleep(Duration::from_millis(120));
        assert_eq!(
            fs::metadata(&heartbeat).map(|meta| meta.len()).unwrap_or(0),
            heartbeat_size,
            "el proceso sintético debe haber sido terminado"
        );
        assert_workspace_gone(&exe_path);

        let (_exe_dir, executable) = simulated_opencode("no-url");
        let exe_path = executable.path().to_path_buf();
        let cancel = CancellationToken::new();
        let cancel_thread = cancel.clone();
        let slow = OpenCodeSupervisorLimits {
            startup_timeout: Duration::from_secs(5),
            ..limits()
        };
        let error = thread::scope(|scope| {
            let handle = scope.spawn(|| {
                execute_simulated_with_executable(&executable, &approved, &options, &slow, &cancel)
            });
            assert!(
                wait_for_path(&sidecar_path(&exe_path, ".cwd"), Duration::from_secs(2)),
                "el proceso sintético debe iniciar antes de cancelar"
            );
            cancel_thread.cancel();
            handle.join().expect("hilo supervisor")
        })
        .expect_err("cancelación durante el arranque");
        assert_eq!(error, RunnerError::ProcessCancelled);
        assert_workspace_gone(&exe_path);

        let (_exe_dir, executable) = simulated_opencode("success");
        let exe_path = executable.path().to_path_buf();
        let pre_cancel = CancellationToken::new();
        pre_cancel.cancel();
        let error = execute_simulated_with_executable(
            &executable,
            &approved,
            &options,
            &limits(),
            &pre_cancel,
        )
        .expect_err("cancelación previa");
        assert_eq!(error, RunnerError::ProcessCancelled);
        assert!(!sidecar_path(&exe_path, ".started").exists());

        for (mode, stream) in [("flood-stdout", "stdout"), ("flood-stderr", "stderr")] {
            let (_exe_dir, executable) = simulated_opencode(mode);
            let exe_path = executable.path().to_path_buf();
            let error = execute_simulated_with_executable(
                &executable,
                &approved,
                &options,
                &limits(),
                &CancellationToken::new(),
            )
            .expect_err("exceso de salida");
            let expected_max = if stream == "stdout" {
                OPENCODE_SUPERVISOR_MAX_STDOUT_BYTES
            } else {
                OPENCODE_SUPERVISOR_MAX_STDERR_BYTES
            };
            assert_eq!(
                error,
                RunnerError::ProcessOutputLimitExceeded {
                    stream,
                    max: expected_max
                }
            );
            assert_workspace_gone(&exe_path);
        }

        let (_exe_dir, executable) = simulated_opencode("info-hang");
        let exe_path = executable.path().to_path_buf();
        let info_timeout = OpenCodeSupervisorLimits {
            startup_timeout: Duration::from_secs(2),
            shutdown_timeout: Duration::from_millis(500),
            ..limits()
        };
        let error = execute_simulated_with_executable(
            &executable,
            &approved,
            &options,
            &info_timeout,
            &CancellationToken::new(),
        )
        .expect_err("preflight /api/info colgado");
        assert_eq!(error, RunnerError::ProcessTimedOut);
        let requests = request_lines(&exe_path);
        assert_eq!(requests.len(), 1);
        assert!(requests[0].starts_with("GET /api/info"));
        assert_workspace_gone(&exe_path);
    }

    #[test]
    fn flow_validation_error_and_flow_cancellation_cleanup_child_and_workspace() {
        let (_temp, approved, options) = synthetic_approved();

        let (_exe_dir, executable) = simulated_opencode("unknown-citation");
        let exe_path = executable.path().to_path_buf();
        let error = execute_simulated_with_executable(
            &executable,
            &approved,
            &options,
            &limits(),
            &CancellationToken::new(),
        )
        .expect_err("cita inventada");
        assert_eq!(error.code(), "unknown_evidence_id");
        let requests = request_lines(&exe_path);
        assert!(requests
            .iter()
            .any(|line| line.starts_with("DELETE /api/session/")));
        assert_workspace_gone(&exe_path);

        let (_exe_dir, executable) = simulated_opencode("wait-delay");
        let exe_path = executable.path().to_path_buf();
        let cancel = CancellationToken::new();
        let cancel_thread = cancel.clone();
        let flow_limits = OpenCodeSupervisorLimits {
            startup_timeout: Duration::from_secs(2),
            shutdown_timeout: Duration::from_millis(800),
            ..limits()
        };
        let error = thread::scope(|scope| {
            let handle = scope.spawn(|| {
                execute_simulated_with_executable(
                    &executable,
                    &approved,
                    &options,
                    &flow_limits,
                    &cancel,
                )
            });
            let requests_path = sidecar_path(&exe_path, ".requests");
            let deadline = Instant::now() + Duration::from_secs(3);
            let mut saw_wait = false;
            while Instant::now() < deadline {
                if let Ok(text) = fs::read_to_string(&requests_path) {
                    if text
                        .lines()
                        .any(|line| line.ends_with("/wait auth=ok present=yes"))
                    {
                        saw_wait = true;
                        break;
                    }
                }
                thread::sleep(Duration::from_millis(5));
            }
            assert!(
                saw_wait,
                "debe observarse la petición wait antes de cancelar"
            );
            cancel_thread.cancel();
            handle.join().expect("hilo supervisor")
        })
        .expect_err("cancelación durante el flujo");
        assert_eq!(error.code(), "opencode_flow_cancelled");
        let requests = request_lines(&exe_path);
        assert!(requests
            .iter()
            .any(|line| line.starts_with("DELETE /api/session/")));
        assert_workspace_gone(&exe_path);
    }

    #[test]
    fn env_builder_excludes_secrets_and_url_parser_is_strict() {
        let workspace = TempWorkspace::create().expect("workspace temporal");
        let root = workspace.root().to_path_buf();
        let mut lookup: HashMap<&str, String> = HashMap::new();
        for key in ["SystemRoot", "WINDIR", "SystemDrive"] {
            lookup.insert(key, format!("C:\\sistema\\{key}"));
        }
        for (key, value) in [
            ("PATH", "C:\\perfil\\PATH_SECRETO"),
            ("HOME", "C:\\perfil\\HOME_SECRETO"),
            ("USERPROFILE", "C:\\perfil\\USERPROFILE_SECRETO"),
            ("OPENCODE_PASSWORD", "PASSWORD_PADRE_SECRETO"),
            ("OPENCODE_CONFIG", "CONFIG_SECRETA"),
            ("OPENAI_API_KEY", "OPENAI_API_KEY_SECRETA"),
            ("ANTHROPIC_API_KEY", "ANTHROPIC_API_KEY_SECRETA"),
            ("HTTP_PROXY", "http://PROXY_SECRETO"),
            ("HTTPS_PROXY", "http://PROXY_SECRETO"),
            ("NO_COLOR", "0"),
        ] {
            lookup.insert(key, value.to_owned());
        }
        let env = build_opencode_env(
            |key| lookup.get(key).map(|value| OsString::from(value.as_str())),
            &workspace,
            PASSWORD_FOR_ENV_TEST,
            "{\"modo\":\"prueba\"}",
        );
        let map: HashMap<String, String> = env
            .iter()
            .map(|(key, value)| {
                (
                    key.to_string_lossy().into_owned(),
                    value.to_string_lossy().into_owned(),
                )
            })
            .collect();
        assert_eq!(PathBuf::from(&map["HOME"]), workspace.home().to_path_buf());
        assert_eq!(
            PathBuf::from(&map["USERPROFILE"]),
            workspace.home().to_path_buf()
        );
        assert_eq!(PathBuf::from(&map["APPDATA"]), root.join("appdata"));
        assert_eq!(
            PathBuf::from(&map["LOCALAPPDATA"]),
            root.join("localappdata")
        );
        assert_eq!(PathBuf::from(&map["XDG_CONFIG_HOME"]), root.join("config"));
        assert_eq!(PathBuf::from(&map["XDG_DATA_HOME"]), root.join("data"));
        assert_eq!(PathBuf::from(&map["XDG_STATE_HOME"]), root.join("state"));
        assert_eq!(PathBuf::from(&map["XDG_CACHE_HOME"]), root.join("cache"));
        for key in ["TEMP", "TMP", "TMPDIR"] {
            assert_eq!(PathBuf::from(&map[key]), workspace.tmp().to_path_buf());
        }
        assert_eq!(
            PathBuf::from(&map["OPENCODE_CONFIG_DIR"]),
            root.join("config").join("opencode")
        );
        assert_eq!(PathBuf::from(&map["PATH"]), root.join("empty-bin"));
        assert_eq!(map["OPENCODE_DB"], ":memory:");
        assert_eq!(map["OPENCODE_CONFIG_CONTENT"], "{\"modo\":\"prueba\"}");
        assert_eq!(map["OPENCODE_DISABLE_PROJECT_CONFIG"], "1");
        assert_eq!(map["OPENCODE_DISABLE_CLAUDE_CODE"], "1");
        assert_eq!(map["OPENCODE_DISABLE_MODELS_FETCH"], "1");
        assert_eq!(map["OPENCODE_DISABLE_AUTOUPDATE"], "1");
        assert_eq!(map["OPENCODE_PASSWORD"], PASSWORD_FOR_ENV_TEST);
        assert_eq!(map["NO_COLOR"], "1");
        assert_eq!(map["TERM"], "dumb");
        assert_eq!(map["LANG"], "C");
        assert_eq!(map["LC_ALL"], "C");
        assert_eq!(map["SystemRoot"], "C:\\sistema\\SystemRoot");
        assert_eq!(map["WINDIR"], "C:\\sistema\\WINDIR");
        assert_eq!(map["SystemDrive"], "C:\\sistema\\SystemDrive");
        for forbidden_key in [
            "OPENCODE_CONFIG",
            "OPENAI_API_KEY",
            "ANTHROPIC_API_KEY",
            "HTTP_PROXY",
            "HTTPS_PROXY",
        ] {
            assert!(
                !map.contains_key(forbidden_key),
                "se heredó {forbidden_key}"
            );
        }
        for value in map.values() {
            assert!(!value.contains("SECRETO"), "valor filtrado: {value}");
            assert!(!value.contains("SECRETA"), "valor filtrado: {value}");
            assert!(!value.contains("PASSWORD_PADRE"), "valor filtrado: {value}");
        }
        let keys: Vec<&str> = map.keys().map(String::as_str).collect();
        let mut sorted = keys.clone();
        sorted.sort_unstable();
        sorted.dedup();
        assert_eq!(keys.len(), sorted.len());
        assert_eq!(keys.len(), 27);
        drop(workspace);
        assert!(!root.exists());

        assert_eq!(
            parse_ready_line(b"listening on http://127.0.0.1:43121").expect("línea válida"),
            Some(43121)
        );
        assert_eq!(
            parse_ready_line(b"http://127.0.0.1:1").expect("puerto mínimo"),
            Some(1)
        );
        assert_eq!(parse_ready_line(b"sin url").expect("línea sin url"), None);
        for invalid in [
            &b"http://localhost:1234"[..],
            &b"http://127.0.0.2:1234"[..],
            &b"http://example.com:1234"[..],
            &b"https://127.0.0.1:1234"[..],
            &b"http://127.0.0.1:0"[..],
            &b"http://127.0.0.1:0123"[..],
            &b"http://127.0.0.1:70000"[..],
            &b"http://127.0.0.1:123abc"[..],
            &b"http://127.0.0.1:123 http://127.0.0.1:456"[..],
            &b"http://127.0.0.1:123 http://127.0.0.1:123"[..],
            &b"http://127.0.0.1:123 http://example.com"[..],
            &[0xff, 0xfe][..],
        ] {
            assert_eq!(
                parse_ready_line(invalid).expect_err("URL inválida"),
                RunnerError::OpenCodeSupervisorInvalid {
                    reason: "server_url"
                }
            );
        }
    }

    #[test]
    fn csprng_password_is_64_hex_independent_and_deterministic_when_injected() {
        let first = generate_password().expect("primer password CSPRNG");
        let second = generate_password().expect("segundo password CSPRNG");
        for password in [&first, &second] {
            assert_eq!(password.len(), 64);
            assert!(password
                .bytes()
                .all(|byte| byte.is_ascii_digit() || (b'a'..=b'f').contains(&byte)));
            crate::opencode_flow::OpenCodeLocalAuth::new(password)
                .expect("password CSPRNG válido para auth local");
        }
        assert_ne!(first, second);
        let derived = generate_password_with(|bytes| {
            assert_eq!(bytes.len(), 32);
            for (index, byte) in bytes.iter_mut().enumerate() {
                *byte = index as u8;
            }
            Ok::<(), ()>(())
        })
        .expect("password con relleno sintético");
        assert_eq!(
            derived,
            "000102030405060708090a0b0c0d0e0f101112131415161718191a1b1c1d1e1f"
        );
    }

    #[test]
    fn rng_failure_is_closed_before_workspace_or_process_spawn() {
        let (_exe_dir, executable) = simulated_opencode("success");
        let exe_path = executable.path().to_path_buf();
        let (_temp, approved, options) = synthetic_approved();
        let error = execute_simulated_with_executable_and_rng(
            &executable,
            &approved,
            &options,
            &limits(),
            &CancellationToken::new(),
            |bytes| {
                assert_eq!(bytes.len(), 32);
                Err::<(), ()>(())
            },
        )
        .expect_err("el fallo del CSPRNG debe rechazarse");
        assert_eq!(
            error,
            RunnerError::OpenCodeSupervisorInvalid {
                reason: "rng_failed"
            }
        );
        assert_eq!(error.code(), "opencode_supervisor_invalid");
        for suffix in [".started", ".cwd", ".requests"] {
            assert!(
                !sidecar_path(&exe_path, suffix).exists(),
                "no debe iniciar ni crear {suffix}"
            );
        }
        let rendered = format!("{error} {error:?}");
        for forbidden in ["Basic ", "OPENCODE_PASSWORD", "trace-runner-opencode-sim"] {
            assert!(
                !rendered.contains(forbidden),
                "error RNG filtró {forbidden}: {rendered}"
            );
        }
    }

    #[test]
    fn listener_ownership_errors_map_to_static_reasons_without_details() {
        use trace_win_net::ListenerOwnershipError;
        let cases = [
            (
                ListenerOwnershipError::WildcardListener,
                "listener_wildcard",
            ),
            (
                ListenerOwnershipError::AmbiguousListeners,
                "listener_ambiguous",
            ),
            (ListenerOwnershipError::ForeignProcess, "listener_owner"),
            (
                ListenerOwnershipError::NonLoopbackListener,
                "listener_owner",
            ),
            (ListenerOwnershipError::PortNotFound, "listener_owner"),
            (ListenerOwnershipError::ProcessNotAlive, "listener_identity"),
            (ListenerOwnershipError::ApiFailure(5), "listener_identity"),
            (ListenerOwnershipError::InvalidTable, "listener_identity"),
            (
                ListenerOwnershipError::UnsupportedPlatform,
                "listener_identity",
            ),
            (
                ListenerOwnershipError::InvalidArguments,
                "listener_identity",
            ),
        ];
        for (problem, reason) in cases {
            let mapped = listener_ownership_error(problem);
            assert_eq!(
                mapped,
                RunnerError::OpenCodeSupervisorInvalid { reason },
                "problema {problem:?}"
            );
            let rendered = format!("{mapped} {mapped:?}");
            for forbidden in ["ApiFailure", "5", "http://", "Basic "] {
                assert!(
                    !rendered.contains(forbidden),
                    "error mapeado filtró {forbidden}: {rendered}"
                );
            }
        }
    }

    #[test]
    fn connection_ownership_errors_map_to_static_reasons_without_details() {
        use trace_win_net::ConnectionOwnershipError;
        let cases = [
            (ConnectionOwnershipError::ForeignProcess, "connection_owner"),
            (
                ConnectionOwnershipError::ConnectionNotFound,
                "connection_owner",
            ),
            (
                ConnectionOwnershipError::AmbiguousConnections,
                "connection_owner",
            ),
            (ConnectionOwnershipError::InvalidState, "connection_owner"),
            (
                ConnectionOwnershipError::ProcessNotAlive,
                "connection_identity",
            ),
            (
                ConnectionOwnershipError::ApiFailure(5),
                "connection_identity",
            ),
            (
                ConnectionOwnershipError::InvalidTable,
                "connection_identity",
            ),
            (
                ConnectionOwnershipError::UnsupportedPlatform,
                "connection_identity",
            ),
            (
                ConnectionOwnershipError::InvalidArguments,
                "connection_identity",
            ),
        ];
        for (problem, reason) in cases {
            let mapped = connection_ownership_error(problem);
            assert_eq!(
                mapped,
                RunnerError::OpenCodeSupervisorInvalid { reason },
                "problema {problem:?}"
            );
            let rendered = format!("{mapped} {mapped:?}");
            for forbidden in ["ApiFailure", "5", "http://", "Basic "] {
                assert!(
                    !rendered.contains(forbidden),
                    "error mapeado filtró {forbidden}: {rendered}"
                );
            }
        }
    }

    #[test]
    fn foreign_connection_owner_is_rejected_before_any_header_or_evidence_is_written() {
        let (_helper_dir, helper_exe) = simulated_opencode("connection-helper");
        let helper_path = helper_exe.path().to_path_buf();
        let heartbeat = sidecar_path(&helper_path, ".helper-heartbeat");
        let mut command = Command::new(&helper_path);
        command
            .arg("--grandchild-heartbeat")
            .arg(&heartbeat)
            .env_clear()
            .stdin(std::process::Stdio::null())
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null());
        for key in ["SystemRoot", "WINDIR", "SystemDrive"] {
            if let Some(value) = std::env::var_os(key) {
                command.env(key, value);
            }
        }
        let helper = SyntheticHelper(command.spawn().expect("helper sintético vivo"));
        assert!(
            wait_for_path(&heartbeat, Duration::from_secs(2)),
            "el proceso sintético auxiliar debe estar vivo"
        );
        let expected_pid = helper.0.id();
        assert_ne!(expected_pid, std::process::id());

        let listener = TcpListener::bind(("127.0.0.1", 0)).expect("listener loopback propio");
        let port = listener.local_addr().expect("puerto local").port();
        let (done_tx, done_rx) = mpsc::channel();
        let server = thread::spawn(move || {
            let (mut stream, _) = listener.accept().expect("aceptar conexión del transporte");
            let _ = stream.set_read_timeout(Some(Duration::from_millis(300)));
            let mut received = Vec::new();
            let mut chunk = [0u8; 1024];
            loop {
                match stream.read(&mut chunk) {
                    Ok(0) => break,
                    Ok(read) => received.extend_from_slice(&chunk[..read]),
                    Err(_) => break,
                }
            }
            let _ = done_tx.send(());
            received
        });
        let mut transport =
            PreWriteVerifiedTransport::new(port, expected_pid, verify_peer_connection)
                .expect("transporte con verificación previa a escritura");
        let request = OpenCodeHttpRequest::new(
            "POST",
            format!("http://127.0.0.1:{port}/api/session"),
            "Basic synthetic-credential-not-for-foreign-process".to_owned(),
            Some(br#"{"evidence":"shot-inicial","entry":"entry-10-aaaaaaaaaaaaaaaa"}"#.to_vec()),
            Duration::from_secs(2),
            4096,
        );
        let error = transport
            .send(request, &CancellationToken::new())
            .expect_err("una conexión establecida de otro proceso debe rechazarse");
        assert_eq!(
            error,
            RunnerError::OpenCodeSupervisorInvalid {
                reason: "connection_owner"
            }
        );
        done_rx
            .recv_timeout(Duration::from_secs(3))
            .expect("el servidor local debe aceptar la conexión TCP");
        let received = server.join().expect("hilo servidor local");
        assert!(
            received.is_empty(),
            "se escribieron {} bytes antes de verificar la conexión",
            received.len()
        );
        let _ = helper;
    }

    #[test]
    fn foreign_wildcard_and_swapped_listeners_receive_no_credentials_or_evidence() {
        let (_temp, approved, options) = synthetic_approved();
        let cases = [
            ("foreign-listener", "listener_owner", false),
            ("foreign-wildcard", "listener_wildcard", false),
            ("listener-swap", "listener_owner", true),
        ];
        for (mode, reason, preflight_to_child) in cases {
            let (_exe_dir, executable) = simulated_opencode(mode);
            let exe_path = executable.path().to_path_buf();
            let error = execute_simulated_with_executable(
                &executable,
                &approved,
                &options,
                &limits(),
                &CancellationToken::new(),
            )
            .expect_err("el listener ajeno debe rechazarse");
            assert_eq!(
                error,
                RunnerError::OpenCodeSupervisorInvalid { reason },
                "modo {mode}"
            );
            let ready = fs::read_to_string(sidecar_path(&exe_path, ".foreign-ready"))
                .unwrap_or_else(|_| panic!("modo {mode}: falta .foreign-ready"));
            let (foreign_port, foreign_pid) = parse_foreign_ready(&ready);
            assert_ne!(foreign_port, 0, "modo {mode}");
            let child_pid: u32 = fs::read_to_string(sidecar_path(&exe_path, ".child-pid"))
                .expect("pid hijo sintético")
                .trim()
                .parse()
                .expect("pid numérico");
            assert_ne!(
                foreign_pid, child_pid,
                "modo {mode}: el listener debe pertenecer a otro proceso"
            );
            let trace = fs::read_to_string(sidecar_path(&exe_path, ".foreign-trace"))
                .unwrap_or_else(|_| panic!("modo {mode}: falta traza del listener ajeno"));
            assert!(
                trace.is_empty(),
                "modo {mode}: el listener ajeno recibió datos: {trace}"
            );
            let requests = request_lines(&exe_path);
            if preflight_to_child {
                assert_eq!(requests.len(), 1, "modo {mode}: {requests:?}");
                assert!(requests[0].starts_with("GET /api/info"));
                assert!(requests[0].ends_with("auth=ok present=yes"));
            } else {
                assert!(requests.is_empty(), "modo {mode}: {requests:?}");
            }
            assert!(
                requests.iter().all(|line| !line.contains("/api/session")),
                "modo {mode}: se enviaron datos de sesión: {requests:?}"
            );
            let rendered = format!("{error} {error:?}");
            for forbidden in [
                "http://",
                "Basic ",
                "OPENCODE_PASSWORD",
                "ses_supervisor",
                "shot-inicial",
                "entry-10-",
                "Respuesta sintética",
                "trace-runner-opencode-sim",
            ] {
                assert!(
                    !rendered.contains(forbidden),
                    "modo {mode}: error filtró {forbidden}: {rendered}"
                );
            }
            assert_workspace_gone(&exe_path);
        }
    }
}
