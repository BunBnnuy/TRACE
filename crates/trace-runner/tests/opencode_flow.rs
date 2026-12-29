mod common;

use std::collections::{HashMap, HashSet};
use std::io::{Read, Write};
use std::net::{SocketAddr, TcpListener, TcpStream};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{mpsc, Arc, Mutex};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

use serde_json::{json, Value};
use trace_analysis::{AnalysisRequest, IncidentPackage};
use trace_runner::{
    ApprovedAnalysis, CancellationToken, OpenCodeFlowLimits, OpenCodeHttpContract,
    OpenCodeHttpRequest, OpenCodeHttpResponse, OpenCodeHttpTransport, OpenCodeLocalAuth,
    OpenCodeLocalEndpoint, OpenCodeLoopbackTransport, OpenCodeModel, OpenCodeRequestOptions,
    OpenCodeSessionFlow, RunnerError, OPENCODE_FLOW_MAX_TIMEOUT,
    OPENCODE_HTTP_MAX_SESSION_RESPONSE_BYTES,
};

use common::*;

const PASSWORD: &str = "synthetic-local-flow-password-0123456789";
const SESSION_ID: &str = "ses_flow_synthetic01";
const TURN_ID: &str = "msg_flow_user01";
const IDLE_ID: &str = "msg_flow_idle01";
const ASSISTANT_ID: &str = "msg_flow_assistant01";
const EVIDENCE_IMAGE: &str = "image:shot-inicial";
const EVIDENCE_LOG: &str = "log:entry-10-aaaaaaaaaaaaaaaa";
const SECRET_MARKER: &str = "SECRET_FLOW_SENTINEL_NO_DEBE_FILTRARSE";

fn synthetic_approved(select_image: bool) -> (TempDir, ApprovedAnalysis) {
    let temp = TempDir::new("opencode-flow");
    let package_dir = base_v02_with_logs_export(
        &temp,
        &["shot-inicial"],
        &["entry-10-aaaaaaaaaaaaaaaa"],
        "El botón debía guardar",
        "El botón no guardó",
    );
    let package = IncidentPackage::open(&package_dir).expect("abrir paquete sintético");
    let mut request = AnalysisRequest::new().with_log_entry("entry-10-aaaaaaaaaaaaaaaa");
    if select_image {
        request = request.with_screenshot("shot-inicial");
    }
    let preview = package
        .prepare_model_input(&request)
        .expect("vista previa sintética");
    let approved = ApprovedAnalysis::approve(preview).expect("aprobar vista previa");
    (temp, approved)
}

fn valid_response_json() -> String {
    json!({
        "summary": "Resumen sintético válido del flujo",
        "findings": [
            {
                "statement": "La captura muestra el estado inicial",
                "kind": "observation",
                "evidence_ids": [EVIDENCE_IMAGE]
            },
            {
                "statement": "El registro confirma el inicio",
                "kind": "observation",
                "evidence_ids": [EVIDENCE_LOG]
            }
        ],
        "limitations": ["Flujo local sintético"]
    })
    .to_string()
}

fn request_options(temp: &TempDir) -> OpenCodeRequestOptions {
    let model = OpenCodeModel::new("poc-local", "poc-model").expect("modelo válido");
    let workspace = temp.path().join("workspace");
    OpenCodeRequestOptions::new(
        model,
        "http://127.0.0.1:41234/v1",
        &workspace.to_string_lossy(),
    )
    .expect("opciones válidas")
}

fn base64_encode(bytes: &[u8]) -> String {
    const TABLE: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::new();
    for chunk in bytes.chunks(3) {
        let b0 = chunk[0];
        let b1 = chunk.get(1).copied().unwrap_or(0);
        let b2 = chunk.get(2).copied().unwrap_or(0);
        out.push(TABLE[(b0 >> 2) as usize] as char);
        out.push(TABLE[(((b0 & 0x03) << 4) | (b1 >> 4)) as usize] as char);
        if chunk.len() > 1 {
            out.push(TABLE[(((b1 & 0x0f) << 2) | (b2 >> 6)) as usize] as char);
        } else {
            out.push('=');
        }
        if chunk.len() > 2 {
            out.push(TABLE[(b2 & 0x3f) as usize] as char);
        } else {
            out.push('=');
        }
    }
    out
}

#[derive(Debug, Clone)]
struct ReplyConfig {
    status: u16,
    body: Option<Vec<u8>>,
    delay: Duration,
    location: Option<String>,
}

impl ReplyConfig {
    fn new(status: u16) -> Self {
        Self {
            status,
            body: None,
            delay: Duration::ZERO,
            location: None,
        }
    }
}

#[derive(Debug, Clone)]
struct ServerConfig {
    session_id: String,
    prompt_response_id: String,
    user_message_id: String,
    assistant_text: String,
    session: ReplyConfig,
    prompt: ReplyConfig,
    wait: ReplyConfig,
    messages: ReplyConfig,
    delete: ReplyConfig,
}

impl ServerConfig {
    fn new(assistant_text: String) -> Self {
        Self {
            session_id: SESSION_ID.to_owned(),
            prompt_response_id: TURN_ID.to_owned(),
            user_message_id: TURN_ID.to_owned(),
            assistant_text,
            session: ReplyConfig::new(200),
            prompt: ReplyConfig::new(200),
            wait: ReplyConfig::new(204),
            messages: ReplyConfig::new(200),
            delete: ReplyConfig::new(204),
        }
    }
}

#[derive(Clone)]
struct RecordedRequest {
    method: String,
    path: String,
    body: Vec<u8>,
    auth_present: bool,
    auth_ok: bool,
    content_type: Option<String>,
}

struct ServerState {
    expected_authorization: String,
    config: ServerConfig,
    requests: Vec<RecordedRequest>,
    sessions: HashSet<String>,
    wait_signal: Option<mpsc::Sender<()>>,
}

struct ParsedRequest {
    method: String,
    target: String,
    headers: HashMap<String, String>,
    body: Vec<u8>,
}

struct ServerReply {
    status: u16,
    body: Vec<u8>,
    location: Option<String>,
}

struct TestServer {
    addr: SocketAddr,
    state: Arc<Mutex<ServerState>>,
    stop: Arc<AtomicBool>,
    thread: Option<JoinHandle<()>>,
}

impl TestServer {
    fn start(password: &str, assistant_text: String) -> Self {
        let listener = TcpListener::bind(("127.0.0.1", 0)).expect("listener loopback");
        listener
            .set_nonblocking(true)
            .expect("listener no bloqueante");
        let addr = listener.local_addr().expect("dirección local");
        let expected_authorization = format!(
            "Basic {}",
            base64_encode(format!("opencode:{password}").as_bytes())
        );
        let state = Arc::new(Mutex::new(ServerState {
            expected_authorization,
            config: ServerConfig::new(assistant_text),
            requests: Vec::new(),
            sessions: HashSet::new(),
            wait_signal: None,
        }));
        let stop = Arc::new(AtomicBool::new(false));
        let accept_state = Arc::clone(&state);
        let accept_stop = Arc::clone(&stop);
        let thread = thread::spawn(move || {
            while !accept_stop.load(Ordering::Acquire) {
                match listener.accept() {
                    Ok((stream, _)) => {
                        let _ = stream.set_nonblocking(false);
                        let connection_state = Arc::clone(&accept_state);
                        thread::spawn(move || handle_connection(stream, connection_state));
                    }
                    Err(error) if error.kind() == std::io::ErrorKind::WouldBlock => {
                        thread::sleep(Duration::from_millis(5));
                    }
                    Err(_) => break,
                }
            }
        });
        Self {
            addr,
            state,
            stop,
            thread: Some(thread),
        }
    }

    fn base_url(&self) -> String {
        format!("http://{}", self.addr)
    }

    fn config<R>(&self, change: impl FnOnce(&mut ServerConfig) -> R) -> R {
        change(&mut self.state.lock().expect("estado servidor").config)
    }

    fn requests(&self) -> Vec<RecordedRequest> {
        self.state.lock().expect("estado servidor").requests.clone()
    }

    fn sessions(&self) -> Vec<String> {
        let mut sessions: Vec<String> = self
            .state
            .lock()
            .expect("estado servidor")
            .sessions
            .iter()
            .cloned()
            .collect();
        sessions.sort();
        sessions
    }

    fn wait_signal(&self) -> mpsc::Receiver<()> {
        let (sender, receiver) = mpsc::channel();
        self.state.lock().expect("estado servidor").wait_signal = Some(sender);
        receiver
    }
}

impl Drop for TestServer {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Release);
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}

fn handle_connection(mut stream: TcpStream, state: Arc<Mutex<ServerState>>) {
    let _ = stream.set_read_timeout(Some(Duration::from_secs(5)));
    let _ = stream.set_write_timeout(Some(Duration::from_secs(5)));
    let Some(request) = read_http_request(&mut stream) else {
        return;
    };
    let reply = dispatch_request(&state, request);
    let reason = match reply.status {
        200 => "OK",
        201 => "Created",
        204 => "No Content",
        302 => "Found",
        400 => "Bad Request",
        401 => "Unauthorized",
        404 => "Not Found",
        413 => "Payload Too Large",
        500 => "Internal Server Error",
        _ => "Status",
    };
    let mut head = format!(
        "HTTP/1.1 {} {}\r\nConnection: close\r\nContent-Length: {}\r\n",
        reply.status,
        reason,
        reply.body.len()
    );
    if !reply.body.is_empty() {
        head.push_str("Content-Type: application/json\r\n");
    }
    if let Some(location) = reply.location {
        head.push_str(&format!("Location: {location}\r\n"));
    }
    head.push_str("\r\n");
    let _ = stream.write_all(head.as_bytes());
    let _ = stream.write_all(&reply.body);
    let _ = stream.flush();
    let _ = stream.shutdown(std::net::Shutdown::Write);
}

fn read_http_request(stream: &mut TcpStream) -> Option<ParsedRequest> {
    let mut buffer = Vec::new();
    let mut chunk = [0u8; 4096];
    let header_end = loop {
        let read = stream.read(&mut chunk).ok()?;
        if read == 0 {
            return None;
        }
        buffer.extend_from_slice(&chunk[..read]);
        if let Some(index) = find_bytes(&buffer, b"\r\n\r\n") {
            break index + 4;
        }
        if buffer.len() > 64 * 1024 {
            return None;
        }
    };
    let head = std::str::from_utf8(&buffer[..header_end - 4]).ok()?;
    let mut lines = head.split("\r\n");
    let mut request_line = lines.next()?.split_whitespace();
    let method = request_line.next()?.to_owned();
    let target = request_line.next()?.to_owned();
    let version = request_line.next()?;
    if version != "HTTP/1.1" && version != "HTTP/1.0" {
        return None;
    }
    let mut headers = HashMap::new();
    for line in lines {
        let (name, value) = line.split_once(':')?;
        headers.insert(name.trim().to_ascii_lowercase(), value.trim().to_owned());
    }
    if headers.contains_key("transfer-encoding") {
        return None;
    }
    let content_length = match headers.get("content-length") {
        Some(value) => value.parse::<usize>().ok()?,
        None => 0,
    };
    if content_length > 96 * 1024 * 1024 {
        return None;
    }
    let mut body = buffer[header_end..].to_vec();
    while body.len() < content_length {
        let read = stream.read(&mut chunk).ok()?;
        if read == 0 {
            break;
        }
        body.extend_from_slice(&chunk[..read]);
    }
    if body.len() != content_length {
        return None;
    }
    Some(ParsedRequest {
        method,
        target,
        headers,
        body,
    })
}

fn find_bytes(haystack: &[u8], needle: &[u8]) -> Option<usize> {
    haystack
        .windows(needle.len())
        .position(|window| window == needle)
}

fn dispatch_request(state: &Arc<Mutex<ServerState>>, request: ParsedRequest) -> ServerReply {
    let (expected_authorization, config) = {
        let state = state.lock().expect("estado servidor");
        (state.expected_authorization.clone(), state.config.clone())
    };
    let auth_value = request.headers.get("authorization").cloned();
    let auth_present = auth_value.is_some();
    let auth_ok = auth_value.as_deref() == Some(expected_authorization.as_str());
    let path = request.target.split('?').next().unwrap_or("").to_owned();
    {
        let mut guard = state.lock().expect("estado servidor");
        guard.requests.push(RecordedRequest {
            method: request.method.clone(),
            path: path.clone(),
            body: request.body.clone(),
            auth_present,
            auth_ok,
            content_type: request.headers.get("content-type").cloned(),
        });
    }
    if !auth_ok {
        return json_reply(401, json!({"error": {"code": "unauthorized"}}));
    }
    if request.method == "POST" && path == "/api/session" {
        if !request.body.is_empty() {
            let parsed: Result<Value, _> = serde_json::from_slice(&request.body);
            if parsed.is_err() {
                return json_reply(400, json!({"error": {"code": "invalid_json"}}));
            }
        }
        if !config.session.delay.is_zero() {
            thread::sleep(config.session.delay);
        }
        let body = config.session.body.clone().unwrap_or_else(|| {
            serde_json::to_vec(&json!({"data": {"id": config.session_id}})).expect("sesión JSON")
        });
        if config.session.status == 200 || config.session.status == 201 {
            state
                .lock()
                .expect("estado servidor")
                .sessions
                .insert(config.session_id.clone());
        }
        return ServerReply {
            status: config.session.status,
            body,
            location: config.session.location,
        };
    }

    if request.method == "POST" {
        if let Some(session_id) = strip_route(&path, "/api/session/", "/prompt") {
            if !session_exists(state, session_id) {
                return json_reply(404, json!({"error": {"code": "session_not_found"}}));
            }
            if request.body.is_empty() || serde_json::from_slice::<Value>(&request.body).is_err() {
                return json_reply(400, json!({"error": {"code": "invalid_prompt"}}));
            }
            if !config.prompt.delay.is_zero() {
                thread::sleep(config.prompt.delay);
            }
            let body = config.prompt.body.clone().unwrap_or_else(|| {
                serde_json::to_vec(&json!({
                    "data": {
                        "id": config.prompt_response_id,
                        "sessionID": session_id,
                        "type": "user",
                        "role": "user",
                        "delivery": "steer"
                    }
                }))
                .expect("prompt JSON")
            });
            return ServerReply {
                status: config.prompt.status,
                body,
                location: config.prompt.location,
            };
        }
    }

    if request.method == "POST" {
        if let Some(session_id) = strip_route(&path, "/api/experimental/session/", "/wait") {
            if !session_exists(state, session_id) {
                return json_reply(404, json!({"error": {"code": "session_not_found"}}));
            }
            let signal = state.lock().expect("estado servidor").wait_signal.clone();
            if let Some(signal) = signal {
                let _ = signal.send(());
            }
            if !config.wait.delay.is_zero() {
                thread::sleep(config.wait.delay);
            }
            return ServerReply {
                status: config.wait.status,
                body: config.wait.body.clone().unwrap_or_default(),
                location: config.wait.location,
            };
        }
    }

    if request.method == "GET" {
        if let Some(session_id) = strip_route(&path, "/api/session/", "/message") {
            if !session_exists(state, session_id) {
                return json_reply(404, json!({"error": {"code": "session_not_found"}}));
            }
            if !config.messages.delay.is_zero() {
                thread::sleep(config.messages.delay);
            }
            let body = config.messages.body.clone().unwrap_or_else(|| {
                serde_json::to_vec(&json!({
                    "data": [
                        {
                            "id": IDLE_ID,
                            "time": {"created": 5},
                            "type": "idle",
                            "outcome": "succeeded"
                        },
                        {
                            "id": ASSISTANT_ID,
                            "time": {"created": 2, "completed": 4},
                            "type": "assistant",
                            "agent": "trace-analysis",
                            "model": {
                                "providerID": "poc-local",
                                "id": "poc-model",
                                "variant": "default"
                            },
                            "content": [{
                                "type": "text",
                                "text": config.assistant_text
                            }],
                            "finish": "stop"
                        },
                        {
                            "id": config.user_message_id,
                            "time": {"created": 1},
                            "type": "user",
                            "text": "Prompt sintético con contenido no libre",
                            "files": []
                        }
                    ],
                    "cursor": {"previous": null, "next": null}
                }))
                .expect("mensajes JSON")
            });
            return ServerReply {
                status: config.messages.status,
                body,
                location: config.messages.location,
            };
        }
    }

    if request.method == "DELETE" {
        if let Some(session_id) = strip_route(&path, "/api/session/", "") {
            if !session_exists(state, session_id) {
                return json_reply(404, json!({"error": {"code": "session_not_found"}}));
            }
            if !config.delete.delay.is_zero() {
                thread::sleep(config.delete.delay);
            }
            if config.delete.status == 200 || config.delete.status == 204 {
                state
                    .lock()
                    .expect("estado servidor")
                    .sessions
                    .remove(session_id);
            }
            return ServerReply {
                status: config.delete.status,
                body: config.delete.body.clone().unwrap_or_default(),
                location: config.delete.location,
            };
        }
    }

    json_reply(404, json!({"error": {"code": "not_found"}}))
}

fn strip_route<'a>(path: &'a str, prefix: &str, suffix: &str) -> Option<&'a str> {
    let rest = path.strip_prefix(prefix)?;
    let id = if suffix.is_empty() {
        if rest.is_empty() || rest.contains('/') {
            return None;
        }
        rest
    } else {
        let value = rest.strip_suffix(suffix)?;
        if value.is_empty() || value.contains('/') {
            return None;
        }
        value
    };
    Some(id)
}

fn session_exists(state: &Arc<Mutex<ServerState>>, session_id: &str) -> bool {
    state
        .lock()
        .expect("estado servidor")
        .sessions
        .contains(session_id)
}

fn json_reply(status: u16, value: Value) -> ServerReply {
    ServerReply {
        status,
        body: serde_json::to_vec(&value).expect("respuesta JSON"),
        location: None,
    }
}

fn local_endpoint(server: &TestServer) -> OpenCodeLocalEndpoint {
    OpenCodeLocalEndpoint::new(&server.base_url()).expect("endpoint local")
}

fn local_auth(password: &str) -> OpenCodeLocalAuth {
    OpenCodeLocalAuth::new(password).expect("auth local de prueba")
}

fn flow_for(server: &TestServer, limits: OpenCodeFlowLimits) -> OpenCodeSessionFlow {
    OpenCodeSessionFlow::new(local_endpoint(server), local_auth(PASSWORD), limits)
        .expect("flujo local")
}

fn assert_static_flow_error(error: &RunnerError) {
    let rendered = format!("{error} {error:?} {}", error.code());
    for forbidden in [
        PASSWORD,
        "Basic ",
        SESSION_ID,
        TURN_ID,
        EVIDENCE_IMAGE,
        EVIDENCE_LOG,
        SECRET_MARKER,
        "Resumen sintético",
        "iVBOR",
        "http://127.0.0.1:",
    ] {
        assert!(
            !rendered.contains(forbidden),
            "error filtró {forbidden}: {rendered}"
        );
    }
}

struct ObservedRequest {
    method: String,
    url: String,
    body: Vec<u8>,
    timeout: Duration,
    max_response_bytes: usize,
    auth_basic: bool,
    content_type: Option<String>,
}

struct ObservingTransport {
    inner: OpenCodeLoopbackTransport,
    requests: Vec<ObservedRequest>,
}

impl ObservingTransport {
    fn new() -> Self {
        Self {
            inner: OpenCodeLoopbackTransport::new().expect("transporte loopback"),
            requests: Vec::new(),
        }
    }
}

impl OpenCodeHttpTransport for ObservingTransport {
    fn send(
        &mut self,
        request: OpenCodeHttpRequest,
        cancel: &CancellationToken,
    ) -> Result<OpenCodeHttpResponse, RunnerError> {
        let mut auth_basic = false;
        let mut content_type = None;
        for (name, value) in request.headers() {
            if name == "authorization" {
                auth_basic = value.starts_with("Basic ");
            }
            if name == "content-type" {
                content_type = Some(value.to_owned());
            }
        }
        self.requests.push(ObservedRequest {
            method: request.method().to_owned(),
            url: request.url().to_owned(),
            body: request.body().to_vec(),
            timeout: request.timeout(),
            max_response_bytes: request.max_response_bytes(),
            auth_basic,
            content_type,
        });
        self.inner.send(request, cancel)
    }
}

#[test]
fn full_local_flow_authenticates_over_loopback_and_cleans_session() {
    let (temp, approved) = synthetic_approved(true);
    let options = request_options(&temp);
    let contract = OpenCodeHttpContract::build(&approved, &options).expect("contrato");
    let response_json = valid_response_json();
    let server = TestServer::start(PASSWORD, response_json.clone());
    let flow = flow_for(&server, OpenCodeFlowLimits::default());
    let cancel = CancellationToken::new();

    let mut transport = ObservingTransport::new();
    let outcome = flow
        .run_with_transport(&mut transport, &approved, &options, &cancel)
        .expect("flujo local completo");

    assert_eq!(outcome.validated().session_id(), SESSION_ID);
    assert_eq!(outcome.validated().turn_id(), TURN_ID);
    assert_eq!(outcome.validated().assistant_message_id(), ASSISTANT_ID);
    assert_eq!(outcome.validated().provider_id(), "poc-local");
    assert_eq!(outcome.validated().model_id(), "poc-model");
    assert_eq!(outcome.validated().citations(), 2);
    assert_eq!(outcome.validated().response_bytes(), response_json.len());
    assert_eq!(outcome.validated().response().findings.len(), 2);
    assert_eq!(outcome.metadata().requests, 5);
    assert_eq!(
        outcome.metadata().prompt_request_bytes,
        contract.prompt_body_bytes()
    );
    assert_eq!(outcome.metadata().inline_images, 1);
    assert_eq!(
        outcome.metadata().assistant_response_bytes,
        response_json.len()
    );
    assert_eq!(outcome.metadata().citations, 2);
    assert!(outcome.metadata().session_response_bytes > 0);
    assert!(outcome.metadata().prompt_response_bytes > 0);
    assert!(outcome.metadata().messages_response_bytes > 0);

    let requests = server.requests();
    assert_eq!(requests.len(), 5);
    let expected = [
        ("POST", "/api/session"),
        ("POST", "/api/session/ses_flow_synthetic01/prompt"),
        (
            "POST",
            "/api/experimental/session/ses_flow_synthetic01/wait",
        ),
        ("GET", "/api/session/ses_flow_synthetic01/message"),
        ("DELETE", "/api/session/ses_flow_synthetic01"),
    ];
    for (index, (method, path)) in expected.iter().enumerate() {
        assert_eq!(requests[index].method, *method);
        assert_eq!(requests[index].path, *path);
        assert!(requests[index].auth_present);
        assert!(requests[index].auth_ok);
    }
    assert_eq!(requests[0].body, contract.session_create_json().as_bytes());
    assert_eq!(requests[1].body, contract.prompt_json().as_bytes());
    assert_eq!(
        requests[0].content_type.as_deref(),
        Some("application/json; charset=utf-8")
    );
    assert_eq!(
        requests[1].content_type.as_deref(),
        Some("application/json; charset=utf-8")
    );
    for index in [2usize, 3, 4] {
        assert!(requests[index].body.is_empty());
        assert!(requests[index].content_type.is_none());
    }
    assert_eq!(server.sessions(), Vec::<String>::new());
    assert_eq!(
        requests
            .iter()
            .filter(|item| item.method == "DELETE")
            .count(),
        1
    );

    let observed = &transport.requests;
    assert_eq!(observed.len(), 5);
    assert_eq!(
        observed[0].max_response_bytes,
        OPENCODE_HTTP_MAX_SESSION_RESPONSE_BYTES
    );
    assert_eq!(
        observed[1].max_response_bytes,
        trace_runner::OPENCODE_HTTP_MAX_PROMPT_RESPONSE_BYTES
    );
    assert_eq!(
        observed[2].max_response_bytes,
        trace_runner::OPENCODE_FLOW_MAX_CONTROL_RESPONSE_BYTES
    );
    assert_eq!(
        observed[3].max_response_bytes,
        trace_runner::OPENCODE_HTTP_MAX_MESSAGES_RESPONSE_BYTES
    );
    assert_eq!(
        observed[4].max_response_bytes,
        trace_runner::OPENCODE_FLOW_MAX_CONTROL_RESPONSE_BYTES
    );
    assert_eq!(observed[0].method, "POST");
    assert_eq!(observed[4].method, "DELETE");
    assert_eq!(observed[0].body, contract.session_create_json().as_bytes());
    assert_eq!(observed[1].body, contract.prompt_json().as_bytes());
    assert_eq!(
        observed[0].url,
        format!("{}/api/session", server.base_url())
    );
    for request in observed {
        assert!(request
            .url
            .starts_with(&format!("{}/api/", server.base_url())));
        assert!(request.auth_basic);
        assert!(request.timeout <= OPENCODE_FLOW_MAX_TIMEOUT);
    }
    assert_eq!(
        observed[0].content_type.as_deref(),
        Some("application/json; charset=utf-8")
    );
    assert_eq!(
        observed[1].content_type.as_deref(),
        Some("application/json; charset=utf-8")
    );
    assert!(observed[2].content_type.is_none());
    assert!(observed[3].content_type.is_none());
    assert!(observed[4].content_type.is_none());

    let debug = format!(
        "{outcome:?} {flow:?} {:?} {:?}",
        local_auth(PASSWORD),
        OpenCodeLoopbackTransport::new().expect("transporte")
    );
    for forbidden in [
        PASSWORD,
        "Basic ",
        SESSION_ID,
        TURN_ID,
        "Resumen sintético",
        "La captura muestra",
        EVIDENCE_IMAGE,
        EVIDENCE_LOG,
        "iVBOR",
        "poc-local",
        "poc-model",
    ] {
        assert!(
            !debug.contains(forbidden),
            "Debug filtró {forbidden}: {debug}"
        );
    }
}

#[test]
fn flow_accepts_inbox_receipt_and_zero_image_approved_context() {
    let (_temp, approved) = synthetic_approved(false);
    let temp = TempDir::new("opencode-flow-no-images");
    let options = request_options(&temp);
    let response_json = json!({
        "summary": "Resumen sin imágenes",
        "findings": [{
            "statement": "El registro confirma el inicio",
            "kind": "observation",
            "evidence_ids": [EVIDENCE_LOG]
        }],
        "limitations": []
    })
    .to_string();
    let server = TestServer::start(PASSWORD, response_json.clone());
    server.config(|config| {
        config.prompt_response_id = "inb_flow_receipt01".to_owned();
        config.user_message_id = TURN_ID.to_owned();
    });
    let flow = flow_for(&server, OpenCodeFlowLimits::default());
    let cancel = CancellationToken::new();
    let outcome = flow
        .run_loopback(&approved, &options, &cancel)
        .expect("flujo con recibo inb_ y sin imágenes");
    assert_eq!(outcome.validated().turn_id(), TURN_ID);
    assert_eq!(outcome.metadata().inline_images, 0);
    assert_eq!(outcome.validated().citations(), 1);
    assert_eq!(server.requests().len(), 5);
    assert_eq!(server.sessions(), Vec::<String>::new());
    for request in server.requests() {
        assert!(request.auth_ok);
    }
    let prompt_path = format!("/api/session/{SESSION_ID}/prompt");
    let prompt_request = server
        .requests()
        .into_iter()
        .find(|request| request.path == prompt_path)
        .expect("prompt registrado");
    let parsed: Value = serde_json::from_slice(&prompt_request.body).expect("prompt JSON");
    assert_eq!(parsed["files"], json!([]));
}

#[test]
fn wrong_or_invalid_local_auth_is_rejected_without_session() {
    let (temp, approved) = synthetic_approved(true);
    let options = request_options(&temp);
    let server = TestServer::start(PASSWORD, valid_response_json());
    let wrong_password = "another-synthetic-local-password-0001";
    let flow = OpenCodeSessionFlow::new(
        local_endpoint(&server),
        local_auth(wrong_password),
        OpenCodeFlowLimits::default(),
    )
    .expect("flujo con auth incorrecta");
    let cancel = CancellationToken::new();
    let error = flow
        .run_loopback(&approved, &options, &cancel)
        .expect_err("autenticación incorrecta");
    assert_eq!(
        error,
        RunnerError::OpenCodeFlowInvalid {
            reason: "unauthorized"
        }
    );
    assert_eq!(error.code(), "opencode_flow_invalid");
    assert_static_flow_error(&error);
    assert!(!format!("{error} {error:?}").contains(wrong_password));
    let requests = server.requests();
    assert_eq!(requests.len(), 1);
    assert_eq!(requests[0].method, "POST");
    assert_eq!(requests[0].path, "/api/session");
    assert!(requests[0].auth_present);
    assert!(!requests[0].auth_ok);
    assert_eq!(server.sessions(), Vec::<String>::new());

    for invalid in [
        "",
        "short",
        "with space password 123456",
        "con\ntrol-1234567890123",
        "ññññññññññññññññ",
    ] {
        assert_eq!(
            OpenCodeLocalAuth::new(invalid).expect_err("auth inválida"),
            RunnerError::OpenCodeFlowInvalid { reason: "auth" }
        );
    }
}

#[test]
fn local_destination_blocks_redirects_and_ignores_proxy_environment() {
    let (temp, approved) = synthetic_approved(true);
    let options = request_options(&temp);
    let cancel = CancellationToken::new();

    // Redirección en creación de sesión: no se sigue ni se crea sesión.
    let redirect_server = TestServer::start(PASSWORD, valid_response_json());
    redirect_server.config(|config| {
        config.session.status = 302;
        config.session.location = Some("http://127.0.0.1:9/api/redirected".to_owned());
    });
    let flow = flow_for(&redirect_server, OpenCodeFlowLimits::default());
    let error = flow
        .run_loopback(&approved, &options, &cancel)
        .expect_err("redirección bloqueada");
    assert_eq!(
        error,
        RunnerError::OpenCodeFlowInvalid {
            reason: "redirect_not_allowed"
        }
    );
    assert_static_flow_error(&error);
    let requests = redirect_server.requests();
    assert_eq!(requests.len(), 1);
    assert_eq!(requests[0].path, "/api/session");
    assert_eq!(
        requests
            .iter()
            .filter(|item| item.path == "/api/redirected")
            .count(),
        0
    );
    assert_eq!(redirect_server.sessions(), Vec::<String>::new());

    // Redirección en prompt: se limpia la sesión ya creada.
    let prompt_redirect = TestServer::start(PASSWORD, valid_response_json());
    prompt_redirect.config(|config| {
        config.prompt.status = 302;
        config.prompt.location = Some("http://127.0.0.1:9/otro".to_owned());
    });
    let flow = flow_for(&prompt_redirect, OpenCodeFlowLimits::default());
    let error = flow
        .run_loopback(&approved, &options, &cancel)
        .expect_err("redirección de prompt bloqueada");
    assert_eq!(
        error,
        RunnerError::OpenCodeFlowInvalid {
            reason: "redirect_not_allowed"
        }
    );
    let requests = prompt_redirect.requests();
    let phases: Vec<(String, String)> = requests
        .iter()
        .map(|item| (item.method.clone(), item.path.clone()))
        .collect();
    assert_eq!(
        phases,
        vec![
            ("POST".to_owned(), "/api/session".to_owned()),
            (
                "POST".to_owned(),
                "/api/session/ses_flow_synthetic01/prompt".to_owned()
            ),
            (
                "DELETE".to_owned(),
                "/api/session/ses_flow_synthetic01".to_owned()
            ),
        ]
    );
    assert_eq!(prompt_redirect.sessions(), Vec::<String>::new());

    // Proxy en entorno: el cliente debe ignorarlo y hablar directo al loopback.
    let proxy_listener = TcpListener::bind(("127.0.0.1", 0)).expect("proxy simulado");
    proxy_listener
        .set_nonblocking(true)
        .expect("proxy no bloqueante");
    let proxy_url = format!(
        "http://{}",
        proxy_listener.local_addr().expect("proxy addr")
    );
    let _guard = EnvProxyGuard::set(&proxy_url);
    let server = TestServer::start(PASSWORD, valid_response_json());
    let flow = flow_for(&server, OpenCodeFlowLimits::default());
    let outcome = flow
        .run_loopback(&approved, &options, &cancel)
        .expect("flujo directo sin proxy");
    assert_eq!(outcome.metadata().requests, 5);
    assert_eq!(server.sessions(), Vec::<String>::new());
    match proxy_listener.accept() {
        Err(error) if error.kind() == std::io::ErrorKind::WouldBlock => {}
        Ok(_) => panic!("el cliente usó el proxy del entorno"),
        Err(error) => panic!("error aceptando en proxy simulado: {error}"),
    }
}

struct EnvProxyGuard {
    saved: Vec<(&'static str, Option<std::ffi::OsString>)>,
}

impl EnvProxyGuard {
    fn set(proxy_url: &str) -> Self {
        let keys = ["HTTP_PROXY", "http_proxy", "ALL_PROXY", "all_proxy"];
        let saved = keys
            .iter()
            .map(|key| (*key, std::env::var_os(key)))
            .collect();
        for key in keys {
            std::env::set_var(key, proxy_url);
        }
        Self { saved }
    }
}

impl Drop for EnvProxyGuard {
    fn drop(&mut self) {
        for (key, value) in &self.saved {
            match value {
                Some(value) => std::env::set_var(key, value),
                None => std::env::remove_var(key),
            }
        }
    }
}

#[test]
fn flow_timeout_on_wait_still_cleans_session_and_respects_request_deadline() {
    let (temp, approved) = synthetic_approved(true);
    let options = request_options(&temp);
    let server = TestServer::start(PASSWORD, valid_response_json());
    server.config(|config| {
        config.wait.delay = Duration::from_millis(1000);
    });
    let limits = OpenCodeFlowLimits {
        total_timeout: Duration::from_secs(3),
        request_timeout: Duration::from_millis(150),
        cleanup_timeout: Duration::from_millis(500),
    };
    let flow = flow_for(&server, limits);
    let cancel = CancellationToken::new();
    let started = Instant::now();
    let error = flow
        .run_loopback(&approved, &options, &cancel)
        .expect_err("timeout de wait");
    let elapsed = started.elapsed();
    assert_eq!(error, RunnerError::OpenCodeFlowTimedOut);
    assert_eq!(error.code(), "opencode_flow_timeout");
    assert_static_flow_error(&error);
    assert!(
        elapsed < Duration::from_millis(800),
        "el timeout tardó {elapsed:?}"
    );
    let requests = server.requests();
    let methods: Vec<(String, String)> = requests
        .iter()
        .map(|item| (item.method.clone(), item.path.clone()))
        .collect();
    assert_eq!(methods.len(), 4);
    assert_eq!(methods[2].0, "POST");
    assert!(methods[2].1.ends_with("/wait"));
    assert_eq!(methods[3].0, "DELETE");
    assert!(requests.iter().all(|item| item.auth_ok));
    assert_eq!(server.sessions(), Vec::<String>::new());
}

#[test]
fn cleanup_failure_and_primary_error_precedence_are_static() {
    let (temp, approved) = synthetic_approved(true);
    let options = request_options(&temp);
    let cancel = CancellationToken::new();

    let server = TestServer::start(PASSWORD, valid_response_json());
    server.config(|config| {
        config.delete.status = 500;
    });
    let flow = flow_for(&server, OpenCodeFlowLimits::default());
    let error = flow
        .run_loopback(&approved, &options, &cancel)
        .expect_err("fallo de limpieza");
    assert_eq!(error, RunnerError::OpenCodeFlowCleanupFailed);
    assert_eq!(error.code(), "opencode_flow_cleanup_failed");
    assert_static_flow_error(&error);
    assert_eq!(
        server
            .requests()
            .iter()
            .filter(|item| item.method == "DELETE")
            .count(),
        1
    );
    assert_eq!(server.sessions(), vec![SESSION_ID.to_owned()]);

    let server = TestServer::start(PASSWORD, valid_response_json());
    server.config(|config| {
        config.wait.status = 500;
        config.delete.status = 500;
    });
    let flow = flow_for(&server, OpenCodeFlowLimits::default());
    let error = flow
        .run_loopback(&approved, &options, &cancel)
        .expect_err("error primario con limpieza fallida");
    assert_eq!(
        error,
        RunnerError::OpenCodeFlowInvalid {
            reason: "unexpected_status"
        }
    );
    assert_static_flow_error(&error);
    assert_eq!(
        server
            .requests()
            .iter()
            .filter(|item| item.method == "DELETE")
            .count(),
        1
    );
}

#[test]
fn cleanup_timeout_is_bounded_and_reported_after_success() {
    let (temp, approved) = synthetic_approved(true);
    let options = request_options(&temp);
    let server = TestServer::start(PASSWORD, valid_response_json());
    server.config(|config| {
        config.delete.delay = Duration::from_millis(800);
    });
    let limits = OpenCodeFlowLimits {
        total_timeout: Duration::from_secs(2),
        request_timeout: Duration::from_millis(800),
        cleanup_timeout: Duration::from_millis(120),
    };
    let flow = flow_for(&server, limits);
    let cancel = CancellationToken::new();
    let started = Instant::now();
    let error = flow
        .run_loopback(&approved, &options, &cancel)
        .expect_err("timeout de limpieza");
    let elapsed = started.elapsed();
    assert_eq!(error, RunnerError::OpenCodeFlowCleanupFailed);
    assert_static_flow_error(&error);
    assert!(
        elapsed < Duration::from_millis(700),
        "limpieza tardó {elapsed:?}"
    );
    assert_eq!(
        server
            .requests()
            .iter()
            .filter(|item| item.method == "DELETE")
            .count(),
        1
    );
}

#[test]
fn total_deadline_caps_remaining_request_time_and_cleans_session() {
    let (temp, approved) = synthetic_approved(true);
    let options = request_options(&temp);
    let server = TestServer::start(PASSWORD, valid_response_json());
    server.config(|config| {
        config.wait.delay = Duration::from_millis(250);
        config.messages.delay = Duration::from_millis(1000);
    });
    let limits = OpenCodeFlowLimits {
        total_timeout: Duration::from_millis(600),
        request_timeout: Duration::from_millis(600),
        cleanup_timeout: Duration::from_millis(500),
    };
    let flow = flow_for(&server, limits);
    let cancel = CancellationToken::new();
    let mut transport = ObservingTransport::new();
    let error = flow
        .run_with_transport(&mut transport, &approved, &options, &cancel)
        .expect_err("deadline total");
    assert_eq!(error, RunnerError::OpenCodeFlowTimedOut);
    assert_static_flow_error(&error);
    let messages_request = transport
        .requests
        .iter()
        .find(|item| item.method == "GET" && item.url.ends_with("/message"))
        .expect("petición de mensajes enviada antes del deadline");
    assert!(messages_request.timeout < Duration::from_millis(550));
    assert!(transport
        .requests
        .iter()
        .any(|item| item.method == "DELETE"));
    assert_eq!(server.sessions(), Vec::<String>::new());
}

#[test]
fn validation_prompt_errors_and_cancel_still_cleanup_session() {
    let (temp, approved) = synthetic_approved(true);
    let options = request_options(&temp);
    let cancel = CancellationToken::new();

    // Error de validación de respuesta/citas en mensajes: se borra la sesión.
    let bad_citation = json!({
        "summary": SECRET_MARKER,
        "findings": [{
            "statement": SECRET_MARKER,
            "kind": "observation",
            "evidence_ids": ["event:step-999999"]
        }],
        "limitations": []
    })
    .to_string();
    let server = TestServer::start(PASSWORD, bad_citation);
    let flow = flow_for(&server, OpenCodeFlowLimits::default());
    let error = flow
        .run_loopback(&approved, &options, &cancel)
        .expect_err("cita inventada");
    assert_eq!(error.code(), "unknown_evidence_id");
    assert_static_flow_error(&error);
    assert_eq!(server.requests().len(), 5);
    assert_eq!(server.sessions(), Vec::<String>::new());

    // Error de vínculo en prompt: se borra la sesión creada y no se espera.
    let server = TestServer::start(PASSWORD, valid_response_json());
    server.config(|config| {
        config.prompt.body = Some(
            serde_json::to_vec(&json!({
                "data": {
                    "id": TURN_ID,
                    "sessionID": "ses_otra_sesion",
                    "type": "user"
                }
            }))
            .expect("prompt mismatch JSON"),
        );
    });
    let flow = flow_for(&server, OpenCodeFlowLimits::default());
    let error = flow
        .run_loopback(&approved, &options, &cancel)
        .expect_err("sesión de prompt ajena");
    assert_eq!(
        error,
        RunnerError::OpenCodeResponseInvalid {
            reason: "session_mismatch"
        }
    );
    let phases: Vec<String> = server
        .requests()
        .iter()
        .map(|item| item.method.clone())
        .collect();
    assert_eq!(phases, vec!["POST", "POST", "DELETE"]);
    assert_eq!(server.sessions(), Vec::<String>::new());

    // Cancelación durante wait: no se pide mensaje y la limpieza sigue ocurriendo.
    let server = TestServer::start(PASSWORD, valid_response_json());
    server.config(|config| {
        config.wait.delay = Duration::from_millis(400);
    });
    let wait_signal = server.wait_signal();
    let flow = flow_for(&server, OpenCodeFlowLimits::default());
    let cancel = CancellationToken::new();
    let thread_cancel = cancel.clone();
    let cancel_handle = thread::spawn(move || {
        if wait_signal.recv_timeout(Duration::from_secs(2)).is_ok() {
            thread_cancel.cancel();
        }
    });
    let error = flow
        .run_loopback(&approved, &options, &cancel)
        .expect_err("cancelación durante wait");
    let _ = cancel_handle.join();
    assert_eq!(error, RunnerError::OpenCodeFlowCancelled);
    assert_eq!(error.code(), "opencode_flow_cancelled");
    assert_static_flow_error(&error);
    let requests = server.requests();
    let phases: Vec<String> = requests.iter().map(|item| item.method.clone()).collect();
    assert_eq!(phases, vec!["POST", "POST", "POST", "DELETE"]);
    assert!(requests.iter().all(|item| item.auth_ok));
    assert_eq!(server.sessions(), Vec::<String>::new());

    // Cancelación previa: cero peticiones y ninguna sesión.
    let server = TestServer::start(PASSWORD, valid_response_json());
    let flow = flow_for(&server, OpenCodeFlowLimits::default());
    let cancel = CancellationToken::new();
    cancel.cancel();
    let error = flow
        .run_loopback(&approved, &options, &cancel)
        .expect_err("cancelación previa");
    assert_eq!(error, RunnerError::OpenCodeFlowCancelled);
    assert!(server.requests().is_empty());
    assert_eq!(server.sessions(), Vec::<String>::new());
}

#[test]
fn oversized_session_and_assistant_responses_are_bounded_and_cleanup_safe() {
    let (temp, approved) = synthetic_approved(true);
    let options = request_options(&temp);
    let cancel = CancellationToken::new();

    let server = TestServer::start(PASSWORD, valid_response_json());
    server.config(|config| {
        config.session.body = Some(vec![b' '; OPENCODE_HTTP_MAX_SESSION_RESPONSE_BYTES + 1]);
        config.session.status = 200;
    });
    let flow = flow_for(&server, OpenCodeFlowLimits::default());
    let error = flow
        .run_loopback(&approved, &options, &cancel)
        .expect_err("sesión sobredimensionada");
    assert_eq!(
        error,
        RunnerError::ResponseTooLarge {
            max: OPENCODE_HTTP_MAX_SESSION_RESPONSE_BYTES
        }
    );
    assert_static_flow_error(&error);
    assert_eq!(server.requests().len(), 1);

    let mut padded = valid_response_json();
    padded.push_str(&" ".repeat(64 * 1024 + 1 - padded.len()));
    let server = TestServer::start(PASSWORD, padded);
    let flow = flow_for(&server, OpenCodeFlowLimits::default());
    let error = flow
        .run_loopback(&approved, &options, &cancel)
        .expect_err("texto de asistente sobredimensionado");
    assert_eq!(error, RunnerError::ResponseTooLarge { max: 64 * 1024 });
    assert_static_flow_error(&error);
    assert_eq!(server.requests().len(), 5);
    assert_eq!(server.sessions(), Vec::<String>::new());
}

struct ScriptedTransport {
    valid_response: String,
    fail_on_prompt: bool,
    calls: Vec<(String, String)>,
}

impl ScriptedTransport {
    fn new(valid_response: String) -> Self {
        Self {
            valid_response,
            fail_on_prompt: false,
            calls: Vec::new(),
        }
    }
}

impl OpenCodeHttpTransport for ScriptedTransport {
    fn send(
        &mut self,
        request: OpenCodeHttpRequest,
        _cancel: &CancellationToken,
    ) -> Result<OpenCodeHttpResponse, RunnerError> {
        let method = request.method().to_owned();
        let url = request.url().to_owned();
        self.calls.push((method.clone(), url.clone()));
        if url.ends_with("/api/session") && method == "POST" {
            return Ok(OpenCodeHttpResponse::new(
                200,
                serde_json::to_vec(&json!({"data": {"id": SESSION_ID}})).expect("sesión"),
            ));
        }
        if url.ends_with("/prompt") && method == "POST" {
            if self.fail_on_prompt {
                return Err(RunnerError::OpenCodeFlowTransportFailed);
            }
            return Ok(OpenCodeHttpResponse::new(
                200,
                serde_json::to_vec(&json!({
                    "data": {
                        "id": TURN_ID,
                        "sessionID": SESSION_ID,
                        "type": "user"
                    }
                }))
                .expect("prompt"),
            ));
        }
        if url.ends_with("/wait") && method == "POST" {
            return Ok(OpenCodeHttpResponse::new(204, Vec::new()));
        }
        if url.ends_with("/message") && method == "GET" {
            let body = serde_json::to_vec(&json!({
                "data": [
                    {
                        "id": IDLE_ID,
                        "time": {"created": 5},
                        "type": "idle",
                        "outcome": "succeeded"
                    },
                    {
                        "id": ASSISTANT_ID,
                        "time": {"created": 2, "completed": 4},
                        "type": "assistant",
                        "agent": "trace-analysis",
                        "model": {"providerID": "poc-local", "id": "poc-model"},
                        "content": [{"type": "text", "text": self.valid_response}],
                        "finish": "stop"
                    },
                    {
                        "id": TURN_ID,
                        "time": {"created": 1},
                        "type": "user",
                        "text": "prompt",
                        "files": []
                    }
                ],
                "cursor": {"previous": null, "next": null}
            }))
            .expect("mensajes");
            return Ok(OpenCodeHttpResponse::new(200, body));
        }
        if method == "DELETE" && url.ends_with(&format!("/api/session/{SESSION_ID}")) {
            return Ok(OpenCodeHttpResponse::new(204, Vec::new()));
        }
        Ok(OpenCodeHttpResponse::new(
            404,
            br#"{"error":{"code":"not_found"}}"#.to_vec(),
        ))
    }
}

#[test]
fn injected_transport_failure_after_session_creation_still_cleans_up() {
    let (temp, approved) = synthetic_approved(true);
    let options = request_options(&temp);
    let server = TestServer::start(PASSWORD, valid_response_json());
    let endpoint = local_endpoint(&server);
    let flow = OpenCodeSessionFlow::new(
        endpoint,
        local_auth(PASSWORD),
        OpenCodeFlowLimits::default(),
    )
    .expect("flujo");
    let mut transport = ScriptedTransport::new(valid_response_json());
    transport.fail_on_prompt = true;
    let cancel = CancellationToken::new();
    let error = flow
        .run_with_transport(&mut transport, &approved, &options, &cancel)
        .expect_err("fallo de transporte en prompt");
    assert_eq!(error, RunnerError::OpenCodeFlowTransportFailed);
    assert_static_flow_error(&error);
    let calls: Vec<&str> = transport
        .calls
        .iter()
        .map(|(method, _)| method.as_str())
        .collect();
    assert_eq!(calls, vec!["POST", "POST", "DELETE"]);
    assert!(server.requests().is_empty());
}

#[test]
fn missing_new_endpoint_or_invalid_limits_fail_before_network() {
    for invalid in [
        "http://localhost:41234",
        "http://127.0.0.1:41234/v1",
        "https://127.0.0.1:41234",
        "http://127.0.0.1:0",
    ] {
        assert_eq!(
            OpenCodeLocalEndpoint::new(invalid).expect_err("endpoint inválido"),
            RunnerError::OpenCodeFlowInvalid {
                reason: "server_url"
            }
        );
    }
    let (temp, approved) = synthetic_approved(true);
    let options = request_options(&temp);
    let server = TestServer::start(PASSWORD, valid_response_json());
    let invalid = OpenCodeFlowLimits {
        total_timeout: Duration::from_millis(50),
        ..OpenCodeFlowLimits::default()
    };
    assert_eq!(
        OpenCodeSessionFlow::new(local_endpoint(&server), local_auth(PASSWORD), invalid)
            .expect_err("límites inválidos"),
        RunnerError::OpenCodeFlowInvalid {
            reason: "total_timeout"
        }
    );
    let cancel = CancellationToken::new();
    let flow = flow_for(&server, OpenCodeFlowLimits::default());
    assert!(flow
        .run_with_transport(
            &mut ScriptedTransport::new(valid_response_json()),
            &approved,
            &options,
            &cancel,
        )
        .is_ok());
    assert!(server.requests().is_empty());
}
