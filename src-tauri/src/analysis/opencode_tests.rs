use std::collections::{BTreeMap, HashMap, HashSet};
use std::fs;
use std::io::{Read, Write};
use std::net::{SocketAddr, TcpListener, TcpStream};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{mpsc, Arc, Mutex};
use std::thread::{self, JoinHandle};
use std::time::Duration;

use serde_json::{json, Value};
use trace_runner::{
    ApprovedAnalysis, CancellationToken, ClaudeEffort, OpenCodeFlowLimits, OpenCodeLocalAuth,
    OpenCodeLocalEndpoint, OpenCodeModel, OpenCodeRequestOptions, OpenCodeSessionFlow, RunnerError,
};

use super::logic::{
    prepare_preview, provider_views_with_availability, run_analysis_core, save_report,
    validate_confirmed_submission, validate_confirmed_submission_for_provider, AnalysisExecution,
    AnalysisExecutor, AnalysisManager, PrepareAnalysisSubmission, RunAnalysisSubmission,
    ERROR_CONTEXT_MISMATCH, ERROR_PREVIEW_MISSING, ERROR_PROVIDER_UNAVAILABLE,
    ERROR_REPORT_MISSING, PROVIDER_OPENCODE, REASON_OPENCODE_UNSUPPORTED,
};
use crate::incident::logic::{ExportedPackageRef, ExportedPackageSelection};

use super::tests::common;

const SESSION_ID: &str = "TRACE-SINTETICA-02";
const PASSWORD: &str = "backend-local-opencode-password-0123456789";
const OPENCODE_SESSION_ID: &str = "ses_backend_synthetic01";
const OPENCODE_TURN_ID: &str = "msg_backend_user01";
const OPENCODE_IDLE_ID: &str = "msg_backend_idle01";
const OPENCODE_ASSISTANT_ID: &str = "msg_backend_assistant01";
const EVIDENCE_IMAGE: &str = "image:shot-inicial";
const EVIDENCE_LOG: &str = "log:entry-10-aaaaaaaaaaaaaaaa";
const UNSELECTED_LOG: &str = "log:entry-12-cccccccccccccccc";

fn make_package() -> (common::TempDir, PathBuf) {
    let temp = common::TempDir::new("analysis-opencode");
    let package_dir = common::base_v02_with_logs_export(
        &temp,
        &["shot-inicial", "shot-despues"],
        &["entry-10-aaaaaaaaaaaaaaaa", "entry-12-cccccccccccccccc"],
        "El botón debía guardar",
        "El botón no guardó",
    );
    (temp, package_dir)
}

fn package_ref(token: &str, package_dir: &Path) -> ExportedPackageRef {
    ExportedPackageRef {
        token: token.to_owned(),
        path: package_dir.to_path_buf(),
        session_id: SESSION_ID.to_owned(),
        bundle_token: "bundle-opencode-test".to_owned(),
        selection: ExportedPackageSelection::default(),
    }
}

fn prepare_submission(screens: &[&str], logs: &[&str]) -> PrepareAnalysisSubmission {
    PrepareAnalysisSubmission {
        session_id: SESSION_ID.to_owned(),
        request: super::logic::AnalysisRequestPayload {
            selected_screenshots: screens.iter().map(|value| (*value).to_owned()).collect(),
            selected_log_entries: logs.iter().map(|value| (*value).to_owned()).collect(),
        },
    }
}

fn opencode_submission(context_json: &str) -> RunAnalysisSubmission {
    RunAnalysisSubmission {
        session_id: SESSION_ID.to_owned(),
        provider_id: PROVIDER_OPENCODE.to_owned(),
        request: super::logic::AnalysisRequestPayload {
            selected_screenshots: vec!["shot-inicial".to_owned()],
            selected_log_entries: vec!["entry-10-aaaaaaaaaaaaaaaa".to_owned()],
        },
        context_json: context_json.to_owned(),
        model: None,
        effort: None,
    }
}

fn valid_opencode_response_json() -> String {
    json!({
        "summary": "Resumen OpenCode local del backend",
        "findings": [
            {
                "statement": "La captura aprobada muestra el estado inicial",
                "kind": "observation",
                "evidence_ids": [EVIDENCE_IMAGE]
            },
            {
                "statement": "El registro aprobado confirma el inicio",
                "kind": "observation",
                "evidence_ids": [EVIDENCE_LOG]
            }
        ],
        "limitations": ["Simulación local en loopback"]
    })
    .to_string()
}

fn tree_snapshot(root: &Path) -> BTreeMap<String, Vec<u8>> {
    fn walk(root: &Path, dir: &Path, out: &mut BTreeMap<String, Vec<u8>>) {
        let mut entries: Vec<_> = fs::read_dir(dir)
            .expect("leer directorio")
            .map(|entry| entry.expect("entrada").path())
            .collect();
        entries.sort();
        for path in entries {
            if path.is_dir() {
                walk(root, &path, out);
            } else {
                let relative = path
                    .strip_prefix(root)
                    .expect("ruta relativa")
                    .to_string_lossy()
                    .replace('\\', "/");
                out.insert(relative, fs::read(&path).expect("leer archivo"));
            }
        }
    }
    let mut out = BTreeMap::new();
    walk(root, root, &mut out);
    out
}

fn report_directory(package_dir: &Path) -> PathBuf {
    package_dir
        .parent()
        .expect("padre del paquete")
        .join(format!("trace-report-{SESSION_ID}"))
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

#[derive(Clone)]
struct RecordedRequest {
    method: String,
    path: String,
    body: Vec<u8>,
    auth_present: bool,
    auth_ok: bool,
}

struct ServerState {
    expected_authorization: String,
    assistant_text: String,
    wait_delay: Duration,
    wait_signal: Option<mpsc::Sender<()>>,
    requests: Vec<RecordedRequest>,
    sessions: HashSet<String>,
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
}

struct TestServer {
    addr: SocketAddr,
    state: Arc<Mutex<ServerState>>,
    stop: Arc<AtomicBool>,
    thread: Option<JoinHandle<()>>,
}

impl TestServer {
    fn start(assistant_text: String) -> Self {
        let listener = TcpListener::bind(("127.0.0.1", 0)).expect("listener loopback");
        listener
            .set_nonblocking(true)
            .expect("listener no bloqueante");
        let addr = listener.local_addr().expect("dirección local");
        let expected_authorization = format!(
            "Basic {}",
            base64_encode(format!("opencode:{PASSWORD}").as_bytes())
        );
        let state = Arc::new(Mutex::new(ServerState {
            expected_authorization,
            assistant_text,
            wait_delay: Duration::ZERO,
            wait_signal: None,
            requests: Vec::new(),
            sessions: HashSet::new(),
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

    fn set_wait_delay(&self, delay: Duration) {
        self.state.lock().expect("estado servidor").wait_delay = delay;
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
        204 => "No Content",
        400 => "Bad Request",
        401 => "Unauthorized",
        404 => "Not Found",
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
    let (expected_authorization, assistant_text, wait_delay, wait_signal) = {
        let guard = state.lock().expect("estado servidor");
        (
            guard.expected_authorization.clone(),
            guard.assistant_text.clone(),
            guard.wait_delay,
            guard.wait_signal.clone(),
        )
    };
    let auth_value = request.headers.get("authorization").cloned();
    let auth_present = auth_value.is_some();
    let auth_ok = auth_value.as_deref() == Some(expected_authorization.as_str());
    let path = request.target.split('?').next().unwrap_or("").to_owned();
    state
        .lock()
        .expect("estado servidor")
        .requests
        .push(RecordedRequest {
            method: request.method.clone(),
            path: path.clone(),
            body: request.body.clone(),
            auth_present,
            auth_ok,
        });
    if !auth_ok {
        return json_reply(401, json!({"error": {"code": "unauthorized"}}));
    }

    if request.method == "POST" && path == "/api/session" {
        let Ok(payload) = serde_json::from_slice::<Value>(&request.body) else {
            return json_reply(400, json!({"error": {"code": "invalid_json"}}));
        };
        if payload["agent"] != "trace-analysis"
            || payload["model"]["providerID"] != "poc-local"
            || payload["model"]["id"] != "poc-model"
        {
            return json_reply(400, json!({"error": {"code": "invalid_session_request"}}));
        }
        state
            .lock()
            .expect("estado servidor")
            .sessions
            .insert(OPENCODE_SESSION_ID.to_owned());
        return json_reply(200, json!({"data": {"id": OPENCODE_SESSION_ID}}));
    }

    if request.method == "POST" {
        if let Some(session_id) = strip_route(&path, "/api/session/", "/prompt") {
            if !session_exists(state, session_id) {
                return json_reply(404, json!({"error": {"code": "session_not_found"}}));
            }
            if serde_json::from_slice::<Value>(&request.body).is_err() {
                return json_reply(400, json!({"error": {"code": "invalid_prompt"}}));
            }
            return json_reply(
                200,
                json!({
                    "data": {
                        "id": OPENCODE_TURN_ID,
                        "sessionID": session_id,
                        "type": "user",
                        "role": "user"
                    }
                }),
            );
        }
    }

    if request.method == "POST" {
        if let Some(session_id) = strip_route(&path, "/api/experimental/session/", "/wait") {
            if !session_exists(state, session_id) {
                return json_reply(404, json!({"error": {"code": "session_not_found"}}));
            }
            if let Some(signal) = wait_signal {
                let _ = signal.send(());
            }
            if !wait_delay.is_zero() {
                thread::sleep(wait_delay);
            }
            return ServerReply {
                status: 204,
                body: Vec::new(),
            };
        }
    }

    if request.method == "GET" {
        if let Some(session_id) = strip_route(&path, "/api/session/", "/message") {
            if !session_exists(state, session_id) {
                return json_reply(404, json!({"error": {"code": "session_not_found"}}));
            }
            return json_reply(
                200,
                json!({
                    "data": [
                        {
                            "id": OPENCODE_IDLE_ID,
                            "time": {"created": 5},
                            "type": "idle",
                            "outcome": "succeeded"
                        },
                        {
                            "id": OPENCODE_ASSISTANT_ID,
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
                                "text": assistant_text
                            }],
                            "finish": "stop"
                        },
                        {
                            "id": OPENCODE_TURN_ID,
                            "time": {"created": 1},
                            "type": "user",
                            "text": "Prompt sintético del backend",
                            "files": []
                        }
                    ],
                    "cursor": {"previous": null, "next": null}
                }),
            );
        }
    }

    if request.method == "DELETE" {
        if let Some(session_id) = strip_route(&path, "/api/session/", "") {
            let removed = state
                .lock()
                .expect("estado servidor")
                .sessions
                .remove(session_id);
            if removed {
                return ServerReply {
                    status: 204,
                    body: Vec::new(),
                };
            }
            return json_reply(404, json!({"error": {"code": "session_not_found"}}));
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
    }
}

struct OpenCodeLocalExecutor {
    flow: OpenCodeSessionFlow,
    options: OpenCodeRequestOptions,
    calls: AtomicUsize,
}

impl OpenCodeLocalExecutor {
    fn new(server: &TestServer, temp: &common::TempDir) -> Self {
        let model = OpenCodeModel::new("poc-local", "poc-model").expect("modelo");
        let workspace = temp.path().join("opencode-workspace");
        let options = OpenCodeRequestOptions::new(
            model,
            "http://127.0.0.1:41234/v1",
            &workspace.to_string_lossy(),
        )
        .expect("opciones OpenCode");
        let endpoint = OpenCodeLocalEndpoint::new(&server.base_url()).expect("endpoint local");
        let auth = OpenCodeLocalAuth::new(PASSWORD).expect("auth local de prueba");
        let flow = OpenCodeSessionFlow::new(endpoint, auth, OpenCodeFlowLimits::default())
            .expect("flujo local");
        Self {
            flow,
            options,
            calls: AtomicUsize::new(0),
        }
    }

    fn calls(&self) -> usize {
        self.calls.load(Ordering::SeqCst)
    }
}

impl AnalysisExecutor for OpenCodeLocalExecutor {
    fn provider_id(&self) -> &'static str {
        PROVIDER_OPENCODE
    }

    fn execute(
        &self,
        approved: ApprovedAnalysis,
        _model: Option<&str>,
        _effort: Option<ClaudeEffort>,
        cancel: &CancellationToken,
    ) -> Result<AnalysisExecution, RunnerError> {
        self.calls.fetch_add(1, Ordering::SeqCst);
        let outcome = self.flow.run_loopback(&approved, &self.options, cancel)?;
        Ok(AnalysisExecution {
            response: outcome.validated().response().clone(),
            provider_id: PROVIDER_OPENCODE,
            model: Some(self.options.model().reference()),
        })
    }
}

#[test]
fn opencode_backend_flow_generates_report_with_opencode_attribution_hashes_and_citations() {
    let (temp, package_dir) = make_package();
    let package = package_ref("pkg-opencode-success", &package_dir);
    let manager = AnalysisManager::default();
    let server = TestServer::start(valid_opencode_response_json());
    let before = tree_snapshot(&package_dir);
    let report_dir = report_directory(&package_dir);

    let preview = prepare_preview(
        &manager,
        &package,
        &prepare_submission(&["shot-inicial"], &["entry-10-aaaaaaaaaaaaaaaa"]),
    )
    .expect("vista previa sintética");
    assert_eq!(preview.selected_images.len(), 1);
    assert_eq!(preview.selected_images[0].evidence_id, EVIDENCE_IMAGE);
    assert!(preview.context_json.contains(EVIDENCE_IMAGE));
    assert!(preview.context_json.contains(EVIDENCE_LOG));
    assert!(!preview.context_json.contains(UNSELECTED_LOG));
    assert!(!preview
        .context_json
        .contains("ENTRADA_NO_SELECCIONADA_SENTINEL"));
    assert!(!preview.context_json.contains("image:shot-despues"));

    // Antes del consentimiento no hay llamadas ni informe.
    assert!(server.requests().is_empty());
    assert_eq!(
        save_report(&manager, &package).unwrap_err(),
        ERROR_REPORT_MISSING
    );
    assert!(!report_dir.exists());
    assert_eq!(tree_snapshot(&package_dir), before);

    let submission = opencode_submission(&preview.context_json);
    // La compuerta de producción sigue cerrada para OpenCode.
    assert_eq!(
        validate_confirmed_submission(&manager, &package, &submission).unwrap_err(),
        ERROR_PROVIDER_UNAVAILABLE
    );
    let views = provider_views_with_availability(Ok(()));
    let opencode_view = views
        .iter()
        .find(|view| view.id == PROVIDER_OPENCODE)
        .expect("vista OpenCode");
    assert!(!opencode_view.available);
    assert_eq!(
        opencode_view.unavailable_reason,
        Some(REASON_OPENCODE_UNSUPPORTED)
    );

    validate_confirmed_submission_for_provider(&manager, &package, &submission, PROVIDER_OPENCODE)
        .expect("confirmación exacta de prueba");
    let executor = OpenCodeLocalExecutor::new(&server, &temp);
    let result = run_analysis_core(&manager, &package, &submission, &executor)
        .expect("flujo OpenCode real en backend");
    assert_eq!(executor.calls(), 1);
    assert_eq!(
        result.response.summary,
        "Resumen OpenCode local del backend"
    );
    assert_eq!(result.response.findings[0].evidence_ids, [EVIDENCE_IMAGE]);
    assert_eq!(result.response.findings[1].evidence_ids, [EVIDENCE_LOG]);
    assert_eq!(
        result.response.limitations,
        ["Simulación local en loopback"]
    );

    let requests = server.requests();
    assert_eq!(requests.len(), 5);
    let expected = [
        ("POST", "/api/session"),
        ("POST", "/api/session/ses_backend_synthetic01/prompt"),
        (
            "POST",
            "/api/experimental/session/ses_backend_synthetic01/wait",
        ),
        ("GET", "/api/session/ses_backend_synthetic01/message"),
        ("DELETE", "/api/session/ses_backend_synthetic01"),
    ];
    for (index, (method, path)) in expected.iter().enumerate() {
        assert_eq!(requests[index].method, *method);
        assert_eq!(requests[index].path, *path);
        assert!(requests[index].auth_present);
        assert!(requests[index].auth_ok);
    }
    assert!(requests[2].body.is_empty());
    assert!(requests[3].body.is_empty());
    assert!(requests[4].body.is_empty());
    assert_eq!(server.sessions(), Vec::<String>::new());

    let created: Value = serde_json::from_slice(&requests[0].body).expect("sesión OpenCode JSON");
    assert_eq!(created["agent"], "trace-analysis");
    assert_eq!(created["model"]["providerID"], "poc-local");
    assert_eq!(created["model"]["id"], "poc-model");
    let expected_workspace = temp
        .path()
        .join("opencode-workspace")
        .to_string_lossy()
        .into_owned();
    assert_eq!(created["location"]["directory"], expected_workspace);

    let prompt: Value = serde_json::from_slice(&requests[1].body).expect("prompt OpenCode JSON");
    let prompt_text = prompt["text"].as_str().expect("texto de prompt");
    assert!(prompt_text.contains(&preview.context_json));
    let files = prompt["files"].as_array().expect("archivos de prompt");
    assert_eq!(files.len(), 1);
    assert_eq!(files[0]["name"], "shot-inicial.png");
    assert_eq!(
        files[0]["description"],
        format!(
            "evidence_id={}; sha256={}",
            EVIDENCE_IMAGE, preview.selected_images[0].sha256
        )
    );
    assert!(files[0]["uri"]
        .as_str()
        .expect("URI inline")
        .starts_with("data:image/png;base64,"));
    assert!(!prompt["text"]
        .as_str()
        .unwrap()
        .contains("image:shot-despues"));
    assert!(!prompt["text"].as_str().unwrap().contains(UNSELECTED_LOG));

    let expected_context_sha = common::sha256_hex(preview.context_json.as_bytes());
    let expected_manifest_sha =
        common::sha256_hex(&fs::read(package_dir.join("manifest.json")).expect("manifiesto"));
    assert!(result.report.available);
    assert_eq!(result.report.session_id, SESSION_ID);
    assert_eq!(result.report.context_sha256, expected_context_sha);
    assert_eq!(result.report.manifest_sha256, expected_manifest_sha);
    assert_eq!(result.report.markdown_file_name, "AI_ANALYSIS.md");
    assert_eq!(result.report.json_file_name, "ai-analysis.json");
    assert!(result.report.markdown_bytes > 0);
    assert!(result.report.json_bytes > 0);
    assert_eq!(tree_snapshot(&package_dir), before, "sin mutar el paquete");

    let published = save_report(&manager, &package).expect("publicar informe OpenCode");
    assert_eq!(
        published.directory_name,
        format!("trace-report-{SESSION_ID}")
    );
    assert_eq!(published.markdown_file_name, "AI_ANALYSIS.md");
    assert_eq!(published.json_file_name, "ai-analysis.json");
    let markdown = fs::read_to_string(report_dir.join("AI_ANALYSIS.md")).expect("markdown");
    let report_json = fs::read_to_string(report_dir.join("ai-analysis.json")).expect("json");
    assert_eq!(markdown.len(), published.markdown_bytes);
    assert_eq!(report_json.len(), published.json_bytes);
    let parsed: Value = serde_json::from_str(&report_json).expect("JSON de informe");
    assert_eq!(parsed["provider"]["provider_id"], PROVIDER_OPENCODE);
    assert_eq!(parsed["provider"]["model"], "poc-local/poc-model");
    assert_eq!(parsed["context"]["context_sha256"], expected_context_sha);
    assert_eq!(parsed["context"]["manifest_sha256"], expected_manifest_sha);
    assert!(parsed["summary"]
        .as_str()
        .expect("summary")
        .contains("Resumen OpenCode local del backend"));
    assert!(markdown.contains("opencode"));
    assert!(markdown.contains("poc\\-local\\/poc\\-model"));
    assert!(report_json.contains("\"provider_id\": \"opencode\""));
    assert!(report_json.contains("\"model\": \"poc-local/poc-model\""));
    for artifact in [&markdown, &report_json] {
        assert!(artifact.contains(EVIDENCE_IMAGE));
        assert!(artifact.contains(EVIDENCE_LOG));
        for forbidden in [
            "claude_code",
            "Claude",
            "shot-despues",
            UNSELECTED_LOG,
            "ENTRADA_NO_SELECCIONADA_SENTINEL",
            temp.path().to_string_lossy().as_ref(),
        ] {
            assert!(!artifact.contains(forbidden), "filtrado: {forbidden}");
        }
    }
    assert!(!markdown.contains("claude_code"));
    assert!(!report_json.contains("claude_code"));
    assert_eq!(tree_snapshot(&package_dir), before);
    assert!(!package_dir.join("AI_ANALYSIS.md").exists());

    // Una nueva selección invalida la vista previa y el informe en memoria,
    // sin nuevas llamadas al servidor ni nuevos archivos.
    let _changed_preview = prepare_preview(
        &manager,
        &package,
        &prepare_submission(&["shot-despues"], &[]),
    )
    .expect("vista previa de selección distinta");
    assert_eq!(
        save_report(&manager, &package).unwrap_err(),
        ERROR_REPORT_MISSING
    );
    assert_eq!(
        run_analysis_core(&manager, &package, &submission, &executor).unwrap_err(),
        ERROR_CONTEXT_MISMATCH
    );
    assert_eq!(executor.calls(), 1);
    assert_eq!(server.requests().len(), 5);
    assert_eq!(tree_snapshot(&package_dir), before);
}

#[test]
fn opencode_backend_consent_and_selection_changes_make_no_calls_or_reports() {
    let (temp, package_dir) = make_package();
    let package = package_ref("pkg-opencode-gates", &package_dir);
    let manager = AnalysisManager::default();
    let server = TestServer::start(valid_opencode_response_json());
    let before = tree_snapshot(&package_dir);
    let report_dir = report_directory(&package_dir);

    // Sin vista previa preparada no hay consentimiento ni ejecución.
    let unconfirmed = opencode_submission("{}");
    let executor = OpenCodeLocalExecutor::new(&server, &temp);
    assert_eq!(
        run_analysis_core(&manager, &package, &unconfirmed, &executor).unwrap_err(),
        ERROR_PREVIEW_MISSING
    );
    assert_eq!(executor.calls(), 0);
    assert!(server.requests().is_empty());
    assert_eq!(
        save_report(&manager, &package).unwrap_err(),
        ERROR_REPORT_MISSING
    );
    assert!(!report_dir.exists());
    assert_eq!(tree_snapshot(&package_dir), before);

    let preview = prepare_preview(
        &manager,
        &package,
        &prepare_submission(&["shot-inicial"], &["entry-10-aaaaaaaaaaaaaaaa"]),
    )
    .expect("vista previa");
    assert!(server.requests().is_empty());
    assert_eq!(
        save_report(&manager, &package).unwrap_err(),
        ERROR_REPORT_MISSING
    );

    let submission = opencode_submission(&preview.context_json);
    let mut changed_selection = submission.clone();
    changed_selection.request.selected_log_entries.clear();
    assert_eq!(
        validate_confirmed_submission_for_provider(
            &manager,
            &package,
            &changed_selection,
            PROVIDER_OPENCODE
        )
        .unwrap_err(),
        ERROR_CONTEXT_MISMATCH
    );
    assert_eq!(
        run_analysis_core(&manager, &package, &changed_selection, &executor).unwrap_err(),
        ERROR_CONTEXT_MISMATCH
    );

    let mut altered_context = submission.clone();
    altered_context.context_json.push(' ');
    assert_eq!(
        validate_confirmed_submission_for_provider(
            &manager,
            &package,
            &altered_context,
            PROVIDER_OPENCODE
        )
        .unwrap_err(),
        ERROR_CONTEXT_MISMATCH
    );
    assert_eq!(
        run_analysis_core(&manager, &package, &altered_context, &executor).unwrap_err(),
        ERROR_CONTEXT_MISMATCH
    );

    let mut with_model = submission.clone();
    with_model.model = Some("sonnet".to_owned());
    assert_eq!(
        validate_confirmed_submission_for_provider(
            &manager,
            &package,
            &with_model,
            PROVIDER_OPENCODE
        )
        .unwrap_err(),
        "invalid_model"
    );
    let mut with_effort = submission.clone();
    with_effort.effort = Some("high".to_owned());
    assert_eq!(
        validate_confirmed_submission_for_provider(
            &manager,
            &package,
            &with_effort,
            PROVIDER_OPENCODE
        )
        .unwrap_err(),
        "invalid_effort"
    );

    // Cambiar la selección preparada invalida la vista previa anterior.
    let _other_preview = prepare_preview(
        &manager,
        &package,
        &prepare_submission(&["shot-despues"], &[]),
    )
    .expect("nueva vista previa");
    assert_eq!(
        run_analysis_core(&manager, &package, &submission, &executor).unwrap_err(),
        ERROR_CONTEXT_MISMATCH
    );
    assert_eq!(executor.calls(), 0);
    assert!(server.requests().is_empty());
    assert_eq!(
        save_report(&manager, &package).unwrap_err(),
        ERROR_REPORT_MISSING
    );
    assert!(!report_dir.exists());
    assert_eq!(tree_snapshot(&package_dir), before);
}

#[test]
fn opencode_backend_cancellation_during_wait_cleans_session_and_leaves_no_report() {
    let (temp, package_dir) = make_package();
    let package = package_ref("pkg-opencode-cancel", &package_dir);
    let manager = AnalysisManager::default();
    let server = TestServer::start(valid_opencode_response_json());
    server.set_wait_delay(Duration::from_millis(500));
    let wait_signal = server.wait_signal();
    let before = tree_snapshot(&package_dir);
    let report_dir = report_directory(&package_dir);

    let preview = prepare_preview(
        &manager,
        &package,
        &prepare_submission(&["shot-inicial"], &["entry-10-aaaaaaaaaaaaaaaa"]),
    )
    .expect("vista previa");
    let submission = opencode_submission(&preview.context_json);
    assert!(server.requests().is_empty());

    let thread_manager = manager.clone();
    let thread_package = package.clone();
    let thread_submission = submission.clone();
    let base_url = server.base_url();
    let workspace = temp.path().join("opencode-workspace");
    let workspace = workspace.to_string_lossy().into_owned();
    let handle = thread::spawn(move || {
        let model = OpenCodeModel::new("poc-local", "poc-model").expect("modelo");
        let options = OpenCodeRequestOptions::new(model, "http://127.0.0.1:41234/v1", &workspace)
            .expect("opciones");
        let endpoint = OpenCodeLocalEndpoint::new(&base_url).expect("endpoint");
        let auth = OpenCodeLocalAuth::new(PASSWORD).expect("auth");
        let flow =
            OpenCodeSessionFlow::new(endpoint, auth, OpenCodeFlowLimits::default()).expect("flujo");
        let executor = OpenCodeLocalExecutor {
            flow,
            options,
            calls: AtomicUsize::new(0),
        };
        let result = run_analysis_core(
            &thread_manager,
            &thread_package,
            &thread_submission,
            &executor,
        );
        (result, executor.calls())
    });

    wait_signal
        .recv_timeout(Duration::from_secs(3))
        .expect("espera de wait iniciada");
    assert!(manager.cancel_active(&package.token));
    let (result, calls) = handle.join().expect("hilo de análisis");
    assert_eq!(calls, 1);
    assert_eq!(result.unwrap_err(), "opencode_flow_cancelled");
    assert!(!manager.cancel_active(&package.token));

    let requests = server.requests();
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
                "/api/session/ses_backend_synthetic01/prompt".to_owned()
            ),
            (
                "POST".to_owned(),
                "/api/experimental/session/ses_backend_synthetic01/wait".to_owned()
            ),
            (
                "DELETE".to_owned(),
                "/api/session/ses_backend_synthetic01".to_owned()
            ),
        ]
    );
    assert!(requests
        .iter()
        .all(|item| item.auth_present && item.auth_ok));
    assert_eq!(server.sessions(), Vec::<String>::new());
    assert_eq!(
        requests
            .iter()
            .filter(|item| item.method == "DELETE")
            .count(),
        1
    );
    assert_eq!(
        save_report(&manager, &package).unwrap_err(),
        ERROR_REPORT_MISSING
    );
    assert!(!report_dir.exists());
    assert_eq!(tree_snapshot(&package_dir), before);
}

#[test]
fn opencode_backend_validation_error_cleans_session_and_leaves_no_report() {
    let (temp, package_dir) = make_package();
    let package = package_ref("pkg-opencode-invalid", &package_dir);
    let manager = AnalysisManager::default();
    let invalid_response = json!({
        "summary": "SECRETO_RESUMEN_OPENCODE",
        "findings": [{
            "statement": "SECRETO_ENUNCIADO_OPENCODE",
            "kind": "observation",
            "evidence_ids": ["event:step-999999"]
        }],
        "limitations": []
    })
    .to_string();
    let server = TestServer::start(invalid_response);
    let before = tree_snapshot(&package_dir);
    let report_dir = report_directory(&package_dir);
    let preview = prepare_preview(
        &manager,
        &package,
        &prepare_submission(&["shot-inicial"], &["entry-10-aaaaaaaaaaaaaaaa"]),
    )
    .expect("vista previa");
    let submission = opencode_submission(&preview.context_json);
    let executor = OpenCodeLocalExecutor::new(&server, &temp);

    let error = run_analysis_core(&manager, &package, &submission, &executor)
        .expect_err("respuesta OpenCode inválida");
    assert_eq!(error, "unknown_evidence_id");
    for secret in [
        "SECRETO_RESUMEN_OPENCODE",
        "SECRETO_ENUNCIADO_OPENCODE",
        "step-999999",
        OPENCODE_SESSION_ID,
        PASSWORD,
        "http://127.0.0.1",
    ] {
        assert!(!error.contains(secret), "error filtró {secret}: {error}");
    }
    assert_eq!(executor.calls(), 1);
    let requests = server.requests();
    assert_eq!(requests.len(), 5);
    assert_eq!(requests[4].method, "DELETE");
    assert!(requests
        .iter()
        .all(|item| item.auth_present && item.auth_ok));
    assert_eq!(server.sessions(), Vec::<String>::new());
    assert_eq!(
        save_report(&manager, &package).unwrap_err(),
        ERROR_REPORT_MISSING
    );
    assert!(!report_dir.exists());
    assert_eq!(tree_snapshot(&package_dir), before);
}
