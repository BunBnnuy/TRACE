//! Flujo local de sesión OpenCode 2.6.7 sobre loopback con transporte HTTP
//! estable (`reqwest` bloqueante, sin TLS, proxy ni redirecciones).
//!
//! Este módulo conecta [`OpenCodeHttpContract`], la interpretación estricta de
//! respuestas y [`ApprovedAnalysis`] en la secuencia observada:
//! `POST /api/session` → `POST /api/session/:id/prompt` →
//! `POST /api/experimental/session/:id/wait` →
//! `GET /api/session/:id/message` → validación y `DELETE /api/session/:id` de
//! limpieza, incluso ante error, timeout o cancelación.
//!
//! **No es un adaptador de proveedor ni habilita `opencode` en producción.**
//! Solo acepta un endpoint literal `http://127.0.0.1:<puerto>` y una
//! autenticación local de prueba explícita; no lee credenciales del entorno ni
//! de archivos, no ejecuta procesos, no usa Docker/escritorio y no sigue
//! redirecciones ni usa proxies. El transporte es inyectable para pruebas
//! locales; el transporte incluido usa `reqwest` con destinos revalidados.

use std::fmt;
use std::io::Read;
use std::time::{Duration, Instant};

use crate::approval::ApprovedAnalysis;
use crate::claude::encode_base64;
use crate::error::RunnerError;
use crate::opencode::{OpenCodeHttpContract, OpenCodeRequestOptions};
use crate::opencode_response::{
    interpret_messages_response, parse_prompt_response, parse_session_response, OpenCodeSession,
    OpenCodeValidatedResponse, OPENCODE_HTTP_MAX_MESSAGES_RESPONSE_BYTES,
    OPENCODE_HTTP_MAX_PROMPT_RESPONSE_BYTES, OPENCODE_HTTP_MAX_SESSION_RESPONSE_BYTES,
};
use crate::process::CancellationToken;

/// Plazo total por defecto del flujo local (120 s).
pub const OPENCODE_FLOW_DEFAULT_TOTAL_TIMEOUT: Duration = Duration::from_secs(120);
/// Plazo por petición por defecto (60 s).
pub const OPENCODE_FLOW_DEFAULT_REQUEST_TIMEOUT: Duration = Duration::from_secs(60);
/// Plazo de limpieza por defecto (10 s).
pub const OPENCODE_FLOW_DEFAULT_CLEANUP_TIMEOUT: Duration = Duration::from_secs(10);
/// Plazo mínimo admitido para cualquier temporizador del flujo.
pub const OPENCODE_FLOW_MIN_TIMEOUT: Duration = Duration::from_millis(100);
/// Plazo máximo admitido para el flujo total o una petición.
pub const OPENCODE_FLOW_MAX_TIMEOUT: Duration = Duration::from_secs(600);
/// Plazo máximo admitido para la petición de limpieza.
pub const OPENCODE_FLOW_MAX_CLEANUP_TIMEOUT: Duration = Duration::from_secs(60);
/// Máximo de bytes aceptado en respuestas de control (`wait`/`DELETE`), que
/// deben ser vacías.
pub const OPENCODE_FLOW_MAX_CONTROL_RESPONSE_BYTES: usize = 1024;

const AUTH_MIN_CHARS: usize = 16;
const AUTH_MAX_CHARS: usize = 256;
const AUTH_USER: &str = "opencode";
const CONTENT_TYPE_JSON: &str = "application/json; charset=utf-8";

/// Endpoint local de prueba OpenCode estrictamente limitado a
/// `http://127.0.0.1:<puerto>` (sin ruta, credenciales, query ni fragmento).
#[derive(Clone, PartialEq, Eq)]
pub struct OpenCodeLocalEndpoint {
    base_url: String,
    port: u16,
}

impl fmt::Debug for OpenCodeLocalEndpoint {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("OpenCodeLocalEndpoint")
            .field("host", &"127.0.0.1")
            .field("port", &self.port)
            .finish()
    }
}

impl OpenCodeLocalEndpoint {
    /// Valida un endpoint local de prueba `http://127.0.0.1:<puerto>`.
    pub fn new(base_url: &str) -> Result<Self, RunnerError> {
        let (port, path) =
            split_loopback_url(base_url).ok_or_else(|| flow_invalid("server_url"))?;
        if !path.is_empty() {
            return Err(flow_invalid("server_url"));
        }
        Ok(Self {
            base_url: base_url.to_owned(),
            port,
        })
    }

    /// URL base validada.
    pub fn base_url(&self) -> &str {
        &self.base_url
    }

    /// Puerto loopback validado.
    pub fn port(&self) -> u16 {
        self.port
    }

    pub(crate) fn url_for(&self, path: &str) -> Result<String, RunnerError> {
        if !valid_api_path(path) {
            return Err(flow_invalid("destination"));
        }
        let url = format!("{}{}", self.base_url, path);
        if split_loopback_url(&url).map(|(port, _)| port) != Some(self.port) {
            return Err(flow_invalid("destination"));
        }
        Ok(url)
    }
}

/// Autenticación local de prueba (Basic `opencode:<password>`) explícita.
///
/// No lee variables de entorno ni archivos de credenciales. `Debug` nunca
/// muestra la contraseña ni la cabecera `Authorization`.
#[derive(Clone, PartialEq, Eq)]
pub struct OpenCodeLocalAuth {
    authorization: String,
    password_chars: usize,
}

impl fmt::Debug for OpenCodeLocalAuth {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("OpenCodeLocalAuth")
            .field("password_chars", &self.password_chars)
            .field("scheme", &"basic")
            .finish()
    }
}

impl OpenCodeLocalAuth {
    /// Valida una contraseña local de prueba ASCII imprimible de 16 a 256
    /// caracteres y precalcula su cabecera Basic.
    pub fn new(password: &str) -> Result<Self, RunnerError> {
        if password.len() < AUTH_MIN_CHARS
            || password.len() > AUTH_MAX_CHARS
            || !password.bytes().all(|byte| (0x21..=0x7e).contains(&byte))
        {
            return Err(flow_invalid("auth"));
        }
        let raw = format!("{AUTH_USER}:{password}");
        let authorization = format!("Basic {}", encode_base64(raw.as_bytes()));
        Ok(Self {
            authorization,
            password_chars: password.len(),
        })
    }

    pub(crate) fn authorization_header(&self) -> &str {
        &self.authorization
    }
}

/// Límites temporales del flujo local.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OpenCodeFlowLimits {
    /// Plazo total desde el inicio hasta terminar la limpieza (sin contar la
    /// propia limpieza, que tiene su plazo independiente).
    pub total_timeout: Duration,
    /// Plazo máximo de cada petición HTTP individual.
    pub request_timeout: Duration,
    /// Plazo independiente de la petición `DELETE` de limpieza, que se intenta
    /// incluso tras cancelación, error o agotamiento del plazo total.
    pub cleanup_timeout: Duration,
}

impl Default for OpenCodeFlowLimits {
    fn default() -> Self {
        Self {
            total_timeout: OPENCODE_FLOW_DEFAULT_TOTAL_TIMEOUT,
            request_timeout: OPENCODE_FLOW_DEFAULT_REQUEST_TIMEOUT,
            cleanup_timeout: OPENCODE_FLOW_DEFAULT_CLEANUP_TIMEOUT,
        }
    }
}

impl OpenCodeFlowLimits {
    /// Valida rangos: `100 ms..=600 s` totales, petición `100 ms..=total` y
    /// limpieza `100 ms..=60 s`.
    pub fn validate(&self) -> Result<(), RunnerError> {
        if self.total_timeout < OPENCODE_FLOW_MIN_TIMEOUT
            || self.total_timeout > OPENCODE_FLOW_MAX_TIMEOUT
        {
            return Err(flow_invalid("total_timeout"));
        }
        if self.request_timeout < OPENCODE_FLOW_MIN_TIMEOUT
            || self.request_timeout > self.total_timeout
        {
            return Err(flow_invalid("request_timeout"));
        }
        if self.cleanup_timeout < OPENCODE_FLOW_MIN_TIMEOUT
            || self.cleanup_timeout > OPENCODE_FLOW_MAX_CLEANUP_TIMEOUT
        {
            return Err(flow_invalid("cleanup_timeout"));
        }
        Ok(())
    }
}

/// Petición HTTP local ya validada y con autenticación de prueba asociada.
///
/// `Debug` oculta URL concreta, cuerpo y cabeceras sensibles.
pub struct OpenCodeHttpRequest {
    method: &'static str,
    url: String,
    authorization: String,
    content_type: Option<&'static str>,
    body: Vec<u8>,
    timeout: Duration,
    max_response_bytes: usize,
}

impl fmt::Debug for OpenCodeHttpRequest {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("OpenCodeHttpRequest")
            .field("method", &self.method)
            .field("url_chars", &self.url.len())
            .field("body_bytes", &self.body.len())
            .field("has_authorization", &true)
            .field("timeout_ms", &duration_ms(self.timeout))
            .field("max_response_bytes", &self.max_response_bytes)
            .finish()
    }
}

impl OpenCodeHttpRequest {
    pub(crate) fn new(
        method: &'static str,
        url: String,
        authorization: String,
        body: Option<Vec<u8>>,
        timeout: Duration,
        max_response_bytes: usize,
    ) -> Self {
        let (body, content_type) = match body {
            Some(body) => (body, Some(CONTENT_TYPE_JSON)),
            None => (Vec::new(), None),
        };
        Self {
            method,
            url,
            authorization,
            content_type,
            body,
            timeout,
            max_response_bytes,
        }
    }

    /// Método HTTP (`GET`, `POST` o `DELETE`).
    pub fn method(&self) -> &str {
        self.method
    }

    /// URL absoluta validada, siempre sobre `127.0.0.1`.
    pub fn url(&self) -> &str {
        &self.url
    }

    /// Cuerpo exacto de la petición.
    pub fn body(&self) -> &[u8] {
        &self.body
    }

    #[cfg(test)]
    pub(crate) fn into_body(self) -> Vec<u8> {
        self.body
    }

    /// Cabeceras de la petición (incluida `authorization` de prueba).
    pub fn headers(&self) -> impl Iterator<Item = (&'static str, &str)> + '_ {
        std::iter::once(("authorization", self.authorization.as_str()))
            .chain(std::iter::once(("accept", "application/json")))
            .chain(
                self.content_type
                    .into_iter()
                    .map(|value| ("content-type", value)),
            )
    }

    /// Plazo efectivo de esta petición.
    pub fn timeout(&self) -> Duration {
        self.timeout
    }

    /// Máximo de bytes de respuesta que el transporte debe leer.
    pub fn max_response_bytes(&self) -> usize {
        self.max_response_bytes
    }
}

/// Respuesta HTTP local acotada. `Debug` nunca muestra el cuerpo.
pub struct OpenCodeHttpResponse {
    status: u16,
    body: Vec<u8>,
}

impl fmt::Debug for OpenCodeHttpResponse {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("OpenCodeHttpResponse")
            .field("status", &self.status)
            .field("body_bytes", &self.body.len())
            .finish()
    }
}

impl OpenCodeHttpResponse {
    /// Construye una respuesta para un transporte inyectado.
    pub fn new(status: u16, body: Vec<u8>) -> Self {
        Self { status, body }
    }

    /// Código de estado HTTP.
    pub fn status(&self) -> u16 {
        self.status
    }

    /// Cuerpo de respuesta acotado.
    pub fn body(&self) -> &[u8] {
        &self.body
    }
}

/// Transporte HTTP inyectable para el flujo local OpenCode.
///
/// Cualquier implementación debe limitar el cuerpo leído a
/// [`OpenCodeHttpRequest::max_response_bytes`], respetar
/// [`OpenCodeHttpRequest::timeout`] y no seguir redirecciones ni usar proxies.
/// El flujo vuelve a validar tamaño, estado, destino y autenticación.
pub trait OpenCodeHttpTransport {
    /// Envía una petición local ya validada y devuelve la respuesta acotada.
    fn send(
        &mut self,
        request: OpenCodeHttpRequest,
        cancel: &CancellationToken,
    ) -> Result<OpenCodeHttpResponse, RunnerError>;
}

/// Transporte HTTP loopback de producción basado en `reqwest` bloqueante:
/// solo `http://127.0.0.1:<puerto>/api/...`, sin TLS, proxy, redirecciones,
/// pool persistente ni reintentos propios.
pub struct OpenCodeLoopbackTransport {
    client: reqwest::blocking::Client,
}

impl fmt::Debug for OpenCodeLoopbackTransport {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("OpenCodeLoopbackTransport")
            .field("loopback_only", &true)
            .field("redirects", &"disabled")
            .field("proxy", &"disabled")
            .field("tls", &false)
            .finish()
    }
}

impl OpenCodeLoopbackTransport {
    /// Crea el cliente HTTP bloqueante restringido a loopback sin proxies ni
    /// redirecciones y solo HTTP/1.1.
    pub fn new() -> Result<Self, RunnerError> {
        let client = reqwest::blocking::Client::builder()
            .redirect(reqwest::redirect::Policy::none())
            .no_proxy()
            .http1_only()
            .pool_max_idle_per_host(0)
            .referer(false)
            .timeout(OPENCODE_FLOW_MAX_TIMEOUT)
            .build()
            .map_err(|_| RunnerError::OpenCodeFlowTransportFailed)?;
        Ok(Self { client })
    }
}

impl OpenCodeHttpTransport for OpenCodeLoopbackTransport {
    fn send(
        &mut self,
        request: OpenCodeHttpRequest,
        cancel: &CancellationToken,
    ) -> Result<OpenCodeHttpResponse, RunnerError> {
        if cancel.is_cancelled() {
            return Err(RunnerError::OpenCodeFlowCancelled);
        }
        if !valid_loopback_request_url(&request.url) {
            return Err(flow_invalid("destination"));
        }
        let mut builder = match request.method {
            "GET" => self.client.get(&request.url),
            "POST" => self.client.post(&request.url),
            "DELETE" => self.client.delete(&request.url),
            _ => return Err(flow_invalid("method")),
        };
        builder = builder.timeout(request.timeout);
        for (name, value) in request.headers() {
            builder = builder.header(name, value);
        }
        if request.content_type.is_some() {
            builder = builder.body(request.body);
        }
        let response = builder.send().map_err(map_reqwest_error)?;
        let status = response.status().as_u16();
        let max = request.max_response_bytes;
        let limit = u64::try_from(max).unwrap_or(u64::MAX).saturating_add(1);
        let mut body = Vec::new();
        response
            .take(limit)
            .read_to_end(&mut body)
            .map_err(map_read_error)?;
        if body.len() > max {
            return Err(RunnerError::ResponseTooLarge { max });
        }
        Ok(OpenCodeHttpResponse::new(status, body))
    }
}

fn map_reqwest_error(error: reqwest::Error) -> RunnerError {
    if error.is_redirect() {
        RunnerError::OpenCodeFlowInvalid {
            reason: "redirect_not_allowed",
        }
    } else if error.is_timeout() {
        RunnerError::OpenCodeFlowTimedOut
    } else {
        RunnerError::OpenCodeFlowTransportFailed
    }
}

fn map_read_error(error: std::io::Error) -> RunnerError {
    if let Some(reqwest_error) = error
        .get_ref()
        .and_then(|inner| inner.downcast_ref::<reqwest::Error>())
    {
        if reqwest_error.is_redirect() {
            RunnerError::OpenCodeFlowInvalid {
                reason: "redirect_not_allowed",
            }
        } else if reqwest_error.is_timeout() {
            RunnerError::OpenCodeFlowTimedOut
        } else {
            RunnerError::OpenCodeFlowTransportFailed
        }
    } else if error.kind() == std::io::ErrorKind::TimedOut {
        RunnerError::OpenCodeFlowTimedOut
    } else {
        RunnerError::OpenCodeFlowTransportFailed
    }
}

/// Metadatos seguros de una ejecución completa del flujo local.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OpenCodeFlowMetadata {
    /// Duración total en milisegundos.
    pub elapsed_ms: u64,
    /// Número de peticiones HTTP enviadas (5 en éxito: 4 de sesión + limpieza).
    pub requests: usize,
    /// Bytes exactos del cuerpo JSON del prompt enviado.
    pub prompt_request_bytes: usize,
    /// Imágenes PNG inline incluidas en el prompt.
    pub inline_images: usize,
    /// Bytes de la respuesta validada de creación de sesión.
    pub session_response_bytes: usize,
    /// Bytes de la respuesta validada de admisión de prompt.
    pub prompt_response_bytes: usize,
    /// Bytes de la página validada de mensajes.
    pub messages_response_bytes: usize,
    /// Bytes UTF-8 del texto final validado del asistente.
    pub assistant_response_bytes: usize,
    /// Número total de citas validadas.
    pub citations: usize,
}

/// Resultado validado del flujo local OpenCode.
///
/// `Debug` solo muestra metadatos, nunca respuesta, IDs ni contenido.
pub struct OpenCodeFlowOutcome {
    validated: OpenCodeValidatedResponse,
    metadata: OpenCodeFlowMetadata,
}

impl fmt::Debug for OpenCodeFlowOutcome {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("OpenCodeFlowOutcome")
            .field("metadata", &self.metadata)
            .finish()
    }
}

impl OpenCodeFlowOutcome {
    /// Respuesta estricta validada y con citas comprobadas.
    pub fn validated(&self) -> &OpenCodeValidatedResponse {
        &self.validated
    }

    /// Consume el resultado y devuelve la respuesta validada.
    pub fn into_validated(self) -> OpenCodeValidatedResponse {
        self.validated
    }

    /// Metadatos acotados sin contenido.
    pub fn metadata(&self) -> &OpenCodeFlowMetadata {
        &self.metadata
    }
}

/// Flujo local de sesión OpenCode con autenticación de prueba y límites.
///
/// Solo construye y valida configuración; la ejecución real ocurre en
/// [`OpenCodeSessionFlow::run_loopback`] o
/// [`OpenCodeSessionFlow::run_with_transport`]. No ejecuta OpenCode, no habla
/// con un proveedor y no habilita `opencode` en producción.
pub struct OpenCodeSessionFlow {
    endpoint: OpenCodeLocalEndpoint,
    auth: OpenCodeLocalAuth,
    limits: OpenCodeFlowLimits,
}

impl fmt::Debug for OpenCodeSessionFlow {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("OpenCodeSessionFlow")
            .field("endpoint", &self.endpoint)
            .field("auth_chars", &self.auth.password_chars)
            .field("limits", &self.limits)
            .finish()
    }
}

impl OpenCodeSessionFlow {
    /// Crea el flujo validando endpoint local, autenticación de prueba y
    /// límites; no realiza ninguna conexión.
    pub fn new(
        endpoint: OpenCodeLocalEndpoint,
        auth: OpenCodeLocalAuth,
        limits: OpenCodeFlowLimits,
    ) -> Result<Self, RunnerError> {
        limits.validate()?;
        Ok(Self {
            endpoint,
            auth,
            limits,
        })
    }

    /// Endpoint local configurado (solo host/puerto en `Debug`).
    pub fn endpoint(&self) -> &OpenCodeLocalEndpoint {
        &self.endpoint
    }

    /// Límites temporales validados.
    pub fn limits(&self) -> &OpenCodeFlowLimits {
        &self.limits
    }

    /// Ejecuta el flujo con el transporte loopback `reqwest` incluido.
    pub fn run_loopback(
        &self,
        approved: &ApprovedAnalysis,
        options: &OpenCodeRequestOptions,
        cancel: &CancellationToken,
    ) -> Result<OpenCodeFlowOutcome, RunnerError> {
        let mut transport = OpenCodeLoopbackTransport::new()?;
        self.run_with_transport(&mut transport, approved, options, cancel)
    }

    /// Ejecuta el flujo con un transporte inyectado (pruebas o transporte
    /// local alternativo). La sesión se intenta borrar siempre que se haya
    /// creado y parseado un ID válido, incluso ante error, timeout o
    /// cancelación.
    pub fn run_with_transport<T: OpenCodeHttpTransport + ?Sized>(
        &self,
        transport: &mut T,
        approved: &ApprovedAnalysis,
        options: &OpenCodeRequestOptions,
        cancel: &CancellationToken,
    ) -> Result<OpenCodeFlowOutcome, RunnerError> {
        self.limits.validate()?;
        if cancel.is_cancelled() {
            return Err(RunnerError::OpenCodeFlowCancelled);
        }
        let started = Instant::now();
        let deadline = started
            .checked_add(self.limits.total_timeout)
            .ok_or_else(|| flow_invalid("total_timeout"))?;
        let contract = OpenCodeHttpContract::build(approved, options)?;
        if cancel.is_cancelled() {
            return Err(RunnerError::OpenCodeFlowCancelled);
        }
        let mut request_count = 0usize;

        let session_response = self.send_request(
            transport,
            "POST",
            "/api/session",
            Some(contract.session_create_json().as_bytes().to_vec()),
            OPENCODE_HTTP_MAX_SESSION_RESPONSE_BYTES,
            deadline,
            cancel,
            &mut request_count,
        )?;
        check_status(&session_response, &[200, 201])?;
        let session_body =
            checked_body(&session_response, OPENCODE_HTTP_MAX_SESSION_RESPONSE_BYTES)?;
        let session = parse_session_response(session_body)?;
        self.ensure_active(deadline, cancel)?;

        let mut metadata = OpenCodeFlowMetadata {
            elapsed_ms: 0,
            requests: 0,
            prompt_request_bytes: contract.prompt_body_bytes(),
            inline_images: contract.inline_image_count(),
            session_response_bytes: session_body.len(),
            prompt_response_bytes: 0,
            messages_response_bytes: 0,
            assistant_response_bytes: 0,
            citations: 0,
        };

        let turn_result = self.run_turn(
            transport,
            &contract,
            &session,
            approved,
            deadline,
            cancel,
            &mut request_count,
            &mut metadata,
        );
        let cleanup_result = self.cleanup(transport, &session, &mut request_count);

        match turn_result {
            Err(error) => Err(error),
            Ok(validated) => {
                cleanup_result?;
                if cancel.is_cancelled() {
                    return Err(RunnerError::OpenCodeFlowCancelled);
                }
                metadata.requests = request_count;
                metadata.elapsed_ms = duration_ms(started.elapsed());
                metadata.assistant_response_bytes = validated.response_bytes();
                metadata.citations = validated.citations();
                Ok(OpenCodeFlowOutcome {
                    validated,
                    metadata,
                })
            }
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn run_turn<T: OpenCodeHttpTransport + ?Sized>(
        &self,
        transport: &mut T,
        contract: &OpenCodeHttpContract,
        session: &OpenCodeSession,
        approved: &ApprovedAnalysis,
        deadline: Instant,
        cancel: &CancellationToken,
        request_count: &mut usize,
        metadata: &mut OpenCodeFlowMetadata,
    ) -> Result<OpenCodeValidatedResponse, RunnerError> {
        let session_id = session.id();
        let prompt_path = format!("/api/session/{session_id}/prompt");
        let prompt_response = self.send_request(
            transport,
            "POST",
            &prompt_path,
            Some(contract.prompt_json().as_bytes().to_vec()),
            OPENCODE_HTTP_MAX_PROMPT_RESPONSE_BYTES,
            deadline,
            cancel,
            request_count,
        )?;
        check_status(&prompt_response, &[200])?;
        let prompt_body = checked_body(&prompt_response, OPENCODE_HTTP_MAX_PROMPT_RESPONSE_BYTES)?;
        let turn = parse_prompt_response(prompt_body, session)?;
        metadata.prompt_response_bytes = prompt_body.len();
        self.ensure_active(deadline, cancel)?;

        let wait_path = format!("/api/experimental/session/{session_id}/wait");
        let wait_response = self.send_request(
            transport,
            "POST",
            &wait_path,
            None,
            OPENCODE_FLOW_MAX_CONTROL_RESPONSE_BYTES,
            deadline,
            cancel,
            request_count,
        )?;
        check_status(&wait_response, &[204])?;
        let wait_body = checked_body(&wait_response, OPENCODE_FLOW_MAX_CONTROL_RESPONSE_BYTES)?;
        if !wait_body.is_empty() {
            return Err(flow_invalid("unexpected_response_body"));
        }
        self.ensure_active(deadline, cancel)?;

        let messages_path = format!("/api/session/{session_id}/message");
        let messages_response = self.send_request(
            transport,
            "GET",
            &messages_path,
            None,
            OPENCODE_HTTP_MAX_MESSAGES_RESPONSE_BYTES,
            deadline,
            cancel,
            request_count,
        )?;
        check_status(&messages_response, &[200])?;
        let messages_body = checked_body(
            &messages_response,
            OPENCODE_HTTP_MAX_MESSAGES_RESPONSE_BYTES,
        )?;
        let validated = interpret_messages_response(messages_body, &turn, approved)?;
        metadata.messages_response_bytes = messages_body.len();
        self.ensure_active(deadline, cancel)?;
        Ok(validated)
    }

    #[allow(clippy::too_many_arguments)]
    fn send_request<T: OpenCodeHttpTransport + ?Sized>(
        &self,
        transport: &mut T,
        method: &'static str,
        path: &str,
        body: Option<Vec<u8>>,
        max_response_bytes: usize,
        deadline: Instant,
        cancel: &CancellationToken,
        request_count: &mut usize,
    ) -> Result<OpenCodeHttpResponse, RunnerError> {
        let timeout = active_timeout(deadline, self.limits.request_timeout, cancel)?;
        let url = self.endpoint.url_for(path)?;
        let request = OpenCodeHttpRequest::new(
            method,
            url,
            self.auth.authorization_header().to_owned(),
            body,
            timeout,
            max_response_bytes,
        );
        *request_count = request_count.saturating_add(1);
        match transport.send(request, cancel) {
            Ok(response) => Ok(response),
            Err(error) => {
                if cancel.is_cancelled() {
                    Err(RunnerError::OpenCodeFlowCancelled)
                } else {
                    Err(error)
                }
            }
        }
    }

    fn ensure_active(
        &self,
        deadline: Instant,
        cancel: &CancellationToken,
    ) -> Result<(), RunnerError> {
        active_timeout(deadline, self.limits.request_timeout, cancel).map(|_| ())
    }

    fn cleanup<T: OpenCodeHttpTransport + ?Sized>(
        &self,
        transport: &mut T,
        session: &OpenCodeSession,
        request_count: &mut usize,
    ) -> Result<(), RunnerError> {
        let cleanup_cancel = CancellationToken::new();
        let cleanup_deadline = Instant::now()
            .checked_add(self.limits.cleanup_timeout)
            .ok_or(RunnerError::OpenCodeFlowCleanupFailed)?;
        *request_count = request_count.saturating_add(1);
        let path = format!("/api/session/{}", session.id());
        let url = self
            .endpoint
            .url_for(&path)
            .map_err(|_| RunnerError::OpenCodeFlowCleanupFailed)?;
        let request = OpenCodeHttpRequest::new(
            "DELETE",
            url,
            self.auth.authorization_header().to_owned(),
            None,
            self.limits.cleanup_timeout,
            OPENCODE_FLOW_MAX_CONTROL_RESPONSE_BYTES,
        );
        let response = transport
            .send(request, &cleanup_cancel)
            .map_err(|_| RunnerError::OpenCodeFlowCleanupFailed)?;
        if Instant::now() >= cleanup_deadline {
            return Err(RunnerError::OpenCodeFlowCleanupFailed);
        }
        if response.status() != 200 && response.status() != 204 {
            return Err(RunnerError::OpenCodeFlowCleanupFailed);
        }
        if !response.body().is_empty() {
            return Err(RunnerError::OpenCodeFlowCleanupFailed);
        }
        Ok(())
    }
}

fn active_timeout(
    deadline: Instant,
    request_timeout: Duration,
    cancel: &CancellationToken,
) -> Result<Duration, RunnerError> {
    if cancel.is_cancelled() {
        return Err(RunnerError::OpenCodeFlowCancelled);
    }
    let now = Instant::now();
    if now >= deadline {
        return Err(RunnerError::OpenCodeFlowTimedOut);
    }
    Ok(request_timeout.min(deadline.saturating_duration_since(now)))
}

fn checked_body(response: &OpenCodeHttpResponse, max: usize) -> Result<&[u8], RunnerError> {
    if response.body.len() > max {
        return Err(RunnerError::ResponseTooLarge { max });
    }
    Ok(&response.body)
}

fn check_status(response: &OpenCodeHttpResponse, allowed: &[u16]) -> Result<(), RunnerError> {
    if allowed.contains(&response.status) {
        return Ok(());
    }
    match response.status {
        401 => Err(flow_invalid("unauthorized")),
        300..=399 => Err(flow_invalid("redirect_not_allowed")),
        _ => Err(flow_invalid("unexpected_status")),
    }
}

fn split_loopback_url(value: &str) -> Option<(u16, &str)> {
    let rest = value.strip_prefix("http://127.0.0.1:")?;
    let (port_text, path) = match rest.find('/') {
        Some(index) => rest.split_at(index),
        None => (rest, ""),
    };
    if port_text.is_empty()
        || port_text.len() > 5
        || port_text.starts_with('0')
        || !port_text.bytes().all(|byte| byte.is_ascii_digit())
    {
        return None;
    }
    let port: u16 = port_text.parse().ok()?;
    if port == 0 {
        return None;
    }
    Some((port, path))
}

fn valid_api_path(path: &str) -> bool {
    path.starts_with("/api/")
        && !path.contains("//")
        && !path.contains("..")
        && path
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'/' | b'_' | b'-'))
}

fn valid_loopback_request_url(url: &str) -> bool {
    split_loopback_url(url)
        .map(|(_, path)| valid_api_path(path))
        .unwrap_or(false)
}

fn flow_invalid(reason: &'static str) -> RunnerError {
    RunnerError::OpenCodeFlowInvalid { reason }
}

fn duration_ms(duration: Duration) -> u64 {
    u64::try_from(duration.as_millis()).unwrap_or(u64::MAX)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn endpoint_and_destination_validation_are_strictly_loopback() {
        assert_eq!(
            OpenCodeLocalEndpoint::new("http://127.0.0.1:41234")
                .expect("endpoint válido")
                .port(),
            41234
        );
        for invalid in [
            "",
            "http://localhost:41234",
            "http://127.0.0.1",
            "http://127.0.0.1:0",
            "http://127.0.0.1:041234",
            "http://127.0.0.1:70000",
            "https://127.0.0.1:41234",
            "http://127.0.0.2:41234",
            "http://127.0.0.1:41234/",
            "http://127.0.0.1:41234/v1",
            "http://user@127.0.0.1:41234",
            "http://127.0.0.1:41234?x=1",
            "http://127.0.0.1:41234#frag",
        ] {
            assert_eq!(
                OpenCodeLocalEndpoint::new(invalid).expect_err("endpoint inválido"),
                RunnerError::OpenCodeFlowInvalid {
                    reason: "server_url"
                }
            );
        }
        let endpoint = OpenCodeLocalEndpoint::new("http://127.0.0.1:41234").expect("endpoint");
        assert!(endpoint.url_for("/api/session").is_ok());
        for invalid in [
            "/api/session?x=1",
            "/api/session#frag",
            "/api/session/../administrar",
            "/api//session",
            "/api/session/%2e",
            "/otra/ruta",
            "/api/con espacio",
        ] {
            assert_eq!(
                endpoint.url_for(invalid).expect_err("ruta inválida"),
                RunnerError::OpenCodeFlowInvalid {
                    reason: "destination"
                }
            );
        }
        assert!(valid_loopback_request_url(
            "http://127.0.0.1:41234/api/experimental/session/ses_a/wait"
        ));
        for invalid in [
            "http://localhost:41234/api/session",
            "http://127.0.0.1:41234/salud",
            "https://127.0.0.1:41234/api/session",
            "http://127.0.0.1:41234/api/session?x=1",
        ] {
            assert!(!valid_loopback_request_url(invalid), "{invalid}");
        }
        let debug = format!("{endpoint:?}");
        assert!(debug.contains("41234"));
        assert!(!debug.contains("http://"));
    }

    #[test]
    fn local_auth_validates_password_and_never_exposes_it() {
        let auth = OpenCodeLocalAuth::new("synthetic-test-password-0123456789")
            .expect("contraseña local válida");
        let debug = format!("{auth:?}");
        assert!(debug.contains("password_chars"));
        assert!(!debug.contains("synthetic-test-password"));
        assert!(!debug.contains("Basic"));
        assert_eq!(
            auth.authorization_header(),
            format!(
                "Basic {}",
                encode_base64(b"opencode:synthetic-test-password-0123456789")
            )
        );
        for invalid in [
            "",
            "short",
            "with space in password 1234",
            "con\ntrol-1234567890123",
            "ññññññññññññññññ",
            &"a".repeat(AUTH_MAX_CHARS + 1),
        ] {
            assert_eq!(
                OpenCodeLocalAuth::new(invalid).expect_err("contraseña inválida"),
                RunnerError::OpenCodeFlowInvalid { reason: "auth" }
            );
        }
    }

    #[test]
    fn flow_limits_validate_ranges_and_request_deadline_is_bounded() {
        OpenCodeFlowLimits::default()
            .validate()
            .expect("límites por defecto");
        for (limits, reason) in [
            (
                OpenCodeFlowLimits {
                    total_timeout: Duration::from_millis(99),
                    ..OpenCodeFlowLimits::default()
                },
                "total_timeout",
            ),
            (
                OpenCodeFlowLimits {
                    total_timeout: Duration::from_secs(601),
                    ..OpenCodeFlowLimits::default()
                },
                "total_timeout",
            ),
            (
                OpenCodeFlowLimits {
                    request_timeout: Duration::from_millis(99),
                    ..OpenCodeFlowLimits::default()
                },
                "request_timeout",
            ),
            (
                OpenCodeFlowLimits {
                    request_timeout: Duration::from_secs(121),
                    ..OpenCodeFlowLimits::default()
                },
                "request_timeout",
            ),
            (
                OpenCodeFlowLimits {
                    cleanup_timeout: Duration::from_millis(99),
                    ..OpenCodeFlowLimits::default()
                },
                "cleanup_timeout",
            ),
            (
                OpenCodeFlowLimits {
                    cleanup_timeout: Duration::from_secs(61),
                    ..OpenCodeFlowLimits::default()
                },
                "cleanup_timeout",
            ),
        ] {
            assert_eq!(
                limits.validate().expect_err("límites inválidos"),
                RunnerError::OpenCodeFlowInvalid { reason }
            );
        }

        let cancel = CancellationToken::new();
        let now = Instant::now();
        let deadline = now + Duration::from_secs(2);
        assert_eq!(
            active_timeout(deadline, Duration::from_secs(1), &cancel).expect("plazo"),
            Duration::from_secs(1)
        );
        let bounded = active_timeout(
            Instant::now() + Duration::from_millis(25),
            Duration::from_secs(1),
            &cancel,
        )
        .expect("plazo restante");
        assert!(bounded > Duration::ZERO && bounded <= Duration::from_millis(25));
        assert_eq!(
            active_timeout(now, Duration::from_secs(1), &cancel).expect_err("vencido"),
            RunnerError::OpenCodeFlowTimedOut
        );
        cancel.cancel();
        assert_eq!(
            active_timeout(
                now + Duration::from_secs(1),
                Duration::from_secs(1),
                &cancel
            )
            .expect_err("cancelado"),
            RunnerError::OpenCodeFlowCancelled
        );
    }

    #[test]
    fn flow_errors_and_debug_are_static() {
        for error in [
            RunnerError::OpenCodeFlowInvalid { reason: "auth" },
            RunnerError::OpenCodeFlowTransportFailed,
            RunnerError::OpenCodeFlowTimedOut,
            RunnerError::OpenCodeFlowCancelled,
            RunnerError::OpenCodeFlowCleanupFailed,
        ] {
            let rendered = format!("{error} {error:?}");
            assert!(!rendered.contains("http://"));
            assert!(!rendered.contains("Basic"));
            assert!(!rendered.contains("ses_"));
        }
        let request = OpenCodeHttpRequest::new(
            "POST",
            "http://127.0.0.1:41234/api/session/ses_secreto/prompt".to_owned(),
            "Basic dXNlcjpzZWNyZXRv".to_owned(),
            Some(b"SECRET_BODY".to_vec()),
            Duration::from_secs(1),
            1024,
        );
        let debug = format!(
            "{request:?} {:?}",
            OpenCodeHttpResponse::new(200, b"SECRET".to_vec())
        );
        for forbidden in ["ses_secreto", "dXNlcjpzZWNyZXRv", "SECRET_BODY", "SECRET"] {
            assert!(
                !debug.contains(forbidden),
                "Debug filtró {forbidden}: {debug}"
            );
        }
    }
}
