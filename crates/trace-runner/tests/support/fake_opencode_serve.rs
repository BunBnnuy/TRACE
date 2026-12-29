//! Proceso nativo sintético usado solo por las pruebas unitarias de
//! `trace-runner` para simular `opencode serve` en loopback.
//!
//! No es OpenCode ni se ejecuta en producción. Comprueba los argumentos
//! documentados, el entorno construido desde cero, sirve el contrato HTTP
//! mínimo observado (con autenticación Basic local) y registra las rutas
//! recibidas en un archivo hermano del ejecutable para las aserciones.

use std::env;
use std::fs::{self, OpenOptions};
use std::io::{Read, Write};
use std::net::{TcpListener, TcpStream};
use std::path::PathBuf;
use std::process;
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::Duration;

const MODE_PREFIX: &str = "trace-runner-opencode-sim-";
const SESSION_ID: &str = "ses_supervisor_synthetic01";
const TURN_ID: &str = "msg_supervisor_user01";

fn main() {
    if env::args().nth(1).as_deref() == Some("--grandchild-heartbeat") {
        let path = PathBuf::from(env::args().nth(2).expect("ruta de latido"));
        loop {
            if let Ok(mut file) = OpenOptions::new().create(true).append(true).open(&path) {
                let _ = file.write_all(b".\n");
                let _ = file.flush();
            }
            thread::sleep(Duration::from_millis(20));
        }
    }
    let exe = env::current_exe().expect("ejecutable sintético");
    let mode = exe
        .file_stem()
        .and_then(|name| name.to_str())
        .and_then(|name| name.strip_prefix(MODE_PREFIX))
        .unwrap_or("")
        .to_owned();
    let args: Vec<String> = env::args().skip(1).collect();
    let expected = ["serve", "--hostname", "127.0.0.1", "--port", "0"];
    if args.iter().map(String::as_str).collect::<Vec<_>>() != expected {
        let _ = fs::write(sidecar(".started"), "args_bad");
        process::exit(2);
    }
    if !check_env() {
        let _ = fs::write(sidecar(".started"), "env_bad");
        process::exit(3);
    }
    let _ = fs::write(sidecar(".started"), "args_ok env_ok");
    let cwd = env::current_dir().expect("cwd temporal");
    let _ = fs::write(
        sidecar(".cwd"),
        cwd.as_os_str().to_string_lossy().as_bytes(),
    );

    let password = env::var("OPENCODE_PASSWORD").expect("password local de prueba");
    let mut expected_auth = format!(
        "Basic {}",
        base64_encode(format!("opencode:{password}").as_bytes())
    );
    if mode == "wrong-password" {
        expected_auth = format!(
            "Basic {}",
            base64_encode(b"opencode:different-password-0123456789")
        );
    }

    match mode.as_str() {
        "no-url" => loop {
            let _ = append_file(".heartbeat", b".\n");
            thread::sleep(Duration::from_millis(20));
        },
        "bad-url" => {
            println!("http://127.0.0.2:4444");
            let _ = std::io::stdout().flush();
            sleep_forever();
        }
        "external-url" => {
            println!("http://192.0.2.1:4444");
            let _ = std::io::stdout().flush();
            sleep_forever();
        }
        "https-url" => {
            println!("https://127.0.0.1:4444");
            let _ = std::io::stdout().flush();
            sleep_forever();
        }
        "exit-early" => {
            thread::sleep(Duration::from_millis(30));
            process::exit(5);
        }
        "flood-stdout" => {
            let chunk = [b'x'; 4096];
            for _ in 0..20 {
                let _ = std::io::stdout().write_all(&chunk);
            }
            let _ = std::io::stdout().flush();
            sleep_forever();
        }
        "flood-stderr" => {
            let chunk = [b'x'; 4096];
            for _ in 0..20 {
                let _ = std::io::stderr().write_all(&chunk);
            }
            let _ = std::io::stderr().flush();
            sleep_forever();
        }
        "tree-success" => {
            let current = env::current_exe().expect("ejecutable actual");
            let heartbeat = sidecar(".grandchild-heartbeat");
            thread::sleep(Duration::from_millis(30));
            let _grandchild = process::Command::new(current)
                .arg("--grandchild-heartbeat")
                .arg(&heartbeat)
                .stdin(process::Stdio::null())
                .stdout(process::Stdio::null())
                .stderr(process::Stdio::null())
                .spawn()
                .expect("lanzar nieto sintético");
            run_server(mode, expected_auth);
        }
        _ => run_server(mode, expected_auth),
    }
}

fn sleep_forever() -> ! {
    loop {
        thread::sleep(Duration::from_secs(1));
    }
}

fn sidecar(suffix: &str) -> PathBuf {
    let mut value = env::current_exe()
        .expect("ejecutable actual")
        .into_os_string();
    value.push(suffix);
    PathBuf::from(value)
}

fn append_file(suffix: &str, bytes: &[u8]) {
    if let Ok(mut file) = OpenOptions::new()
        .create(true)
        .append(true)
        .open(sidecar(suffix))
    {
        let _ = file.write_all(bytes);
        let _ = file.flush();
    }
}

fn check_env() -> bool {
    let allowed = [
        "home",
        "userprofile",
        "appdata",
        "localappdata",
        "xdg_config_home",
        "xdg_data_home",
        "xdg_state_home",
        "xdg_cache_home",
        "temp",
        "tmp",
        "tmpdir",
        "opencode_config_dir",
        "opencode_db",
        "opencode_config_content",
        "opencode_disable_project_config",
        "opencode_disable_claude_code",
        "opencode_disable_models_fetch",
        "opencode_disable_autoupdate",
        "opencode_password",
        "path",
        "no_color",
        "term",
        "lang",
        "lc_all",
        "systemroot",
        "windir",
        "systemdrive",
    ];
    for (key, _) in env::vars_os() {
        let lower = key.to_string_lossy().to_ascii_lowercase();
        if !allowed.contains(&lower.as_str()) {
            return false;
        }
    }
    let Some(password) = env::var("OPENCODE_PASSWORD").ok() else {
        return false;
    };
    if password.len() < 16 {
        return false;
    }
    if env::var("OPENCODE_DB").ok().as_deref() != Some(":memory:") {
        return false;
    }
    for key in [
        "HOME",
        "XDG_CONFIG_HOME",
        "XDG_DATA_HOME",
        "XDG_STATE_HOME",
        "XDG_CACHE_HOME",
        "TEMP",
        "TMP",
        "TMPDIR",
        "OPENCODE_CONFIG_DIR",
        "OPENCODE_CONFIG_CONTENT",
        "OPENCODE_DISABLE_PROJECT_CONFIG",
        "OPENCODE_DISABLE_CLAUDE_CODE",
        "OPENCODE_DISABLE_MODELS_FETCH",
        "OPENCODE_DISABLE_AUTOUPDATE",
        "PATH",
        "NO_COLOR",
        "TERM",
        "LANG",
        "LC_ALL",
    ] {
        if env::var_os(key).is_none() {
            return false;
        }
    }
    let config = env::var("OPENCODE_CONFIG_CONTENT").unwrap_or_default();
    config.contains("trace-analysis")
        && config.contains("poc-local")
        && config.contains("\"permissions\"")
        && config.contains("\"policies\"")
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

struct ServerState {
    mode: String,
    port: u16,
    expected_auth: String,
    assistant_text: Option<String>,
}

struct ParsedRequest {
    method: String,
    target: String,
    headers: Vec<(String, String)>,
    body: Vec<u8>,
}

fn run_server(mode: String, expected_auth: String) {
    let listener = TcpListener::bind(("127.0.0.1", 0)).expect("listener loopback");
    let port = listener.local_addr().expect("dirección local").port();
    thread::sleep(Duration::from_millis(40));
    println!("listening on http://127.0.0.1:{port}");
    let _ = std::io::stdout().flush();
    let state = Arc::new(Mutex::new(ServerState {
        mode,
        port,
        expected_auth,
        assistant_text: None,
    }));
    loop {
        match listener.accept() {
            Ok((stream, _)) => {
                let connection_state = Arc::clone(&state);
                thread::spawn(move || handle_connection(stream, connection_state));
            }
            Err(_) => break,
        }
    }
}

fn handle_connection(mut stream: TcpStream, state: Arc<Mutex<ServerState>>) {
    let _ = stream.set_read_timeout(Some(Duration::from_secs(5)));
    let _ = stream.set_write_timeout(Some(Duration::from_secs(5)));
    let Some(request) = read_http_request(&mut stream) else {
        return;
    };
    let path = request.target.split('?').next().unwrap_or("").to_owned();
    let authorization = request
        .headers
        .iter()
        .find(|(name, _)| name == "authorization")
        .map(|(_, value)| value.clone());
    let (mode, port, expected_auth) = {
        let guard = state.lock().expect("estado simulado");
        (guard.mode.clone(), guard.port, guard.expected_auth.clone())
    };
    let auth_present = authorization.is_some();
    let auth_ok = authorization.as_deref() == Some(expected_auth.as_str());
    append_file(
        ".requests",
        format!(
            "{} {} auth={} present={}\n",
            request.method,
            path,
            if auth_ok { "ok" } else { "bad" },
            if auth_present { "yes" } else { "no" }
        )
        .as_bytes(),
    );
    if !auth_ok {
        respond(&mut stream, 401, br#"{"error":{"code":"unauthorized"}}"#);
        return;
    }

    if path == "/api/info" {
        if mode == "info-hang" {
            thread::sleep(Duration::from_secs(5));
            respond(
                &mut stream,
                200,
                format!(r#"{{"data":{{"version":"2.6.7","urls":["http://127.0.0.1:{port}"]}}}}"#)
                    .as_bytes(),
            );
            return;
        }
        let body = match mode.as_str() {
            "wrong-version" => {
                format!(r#"{{"data":{{"version":"0.0.0","urls":["http://127.0.0.1:{port}"]}}}}"#)
            }
            "wrong-urls" => {
                r#"{"data":{"version":"2.6.7","urls":["http://localhost:1"]}}"#.to_owned()
            }
            "duplicate-json" => format!(
                r#"{{"data":{{"version":"2.6.7","version":"2.6.7","urls":["http://127.0.0.1:{port}"]}}}}"#
            ),
            "oversize-info" => "x".repeat(70_000),
            _ => format!(r#"{{"data":{{"version":"2.6.7","urls":["http://127.0.0.1:{port}"]}}}}"#),
        };
        respond(&mut stream, 200, body.as_bytes());
        return;
    }

    if request.method == "POST" && path == "/api/session" {
        respond(
            &mut stream,
            200,
            format!(r#"{{"data":{{"id":"{SESSION_ID}"}}}}"#).as_bytes(),
        );
        return;
    }

    let prompt_prefix = format!("/api/session/{SESSION_ID}/prompt");
    if request.method == "POST" && path == prompt_prefix {
        let evidence = find_evidence(&request.body).unwrap_or_else(|| "image:shot-inicial".into());
        let response = if mode == "unknown-citation" {
            r#"{"summary":"Respuesta sintética con cita inventada","findings":[{"statement":"Cita no aprobada","kind":"observation","evidence_ids":["event:step-999999"]}],"limitations":[]}"#.to_owned()
        } else {
            format!(
                r#"{{"summary":"Respuesta sintética supervisada","findings":[{{"statement":"Hallazgo sintético supervisado","kind":"observation","evidence_ids":["{evidence}"]}}],"limitations":["Proceso simulado local"]}}"#
            )
        };
        state.lock().expect("estado simulado").assistant_text = Some(response);
        respond(
            &mut stream,
            200,
            format!(
                r#"{{"data":{{"id":"{TURN_ID}","sessionID":"{SESSION_ID}","type":"user","role":"user"}}}}"#
            )
            .as_bytes(),
        );
        return;
    }

    let wait_prefix = format!("/api/experimental/session/{SESSION_ID}/wait");
    if request.method == "POST" && path == wait_prefix {
        if mode == "wait-delay" {
            thread::sleep(Duration::from_millis(300));
        }
        respond(&mut stream, 204, b"");
        return;
    }

    let message_prefix = format!("/api/session/{SESSION_ID}/message");
    if request.method == "GET" && path == message_prefix {
        let assistant = state
            .lock()
            .expect("estado simulado")
            .assistant_text
            .clone()
            .unwrap_or_default();
        let escaped = json_escape(&assistant);
        let body = format!(
            r#"{{"data":[{{"id":"msg_supervisor_idle01","time":{{"created":5}},"type":"idle","outcome":"succeeded"}},{{"id":"msg_supervisor_assistant01","time":{{"created":2,"completed":4}},"type":"assistant","agent":"trace-analysis","model":{{"providerID":"poc-local","id":"poc-model","variant":"default"}},"content":[{{"type":"text","text":"{escaped}"}}],"finish":"stop"}},{{"id":"{TURN_ID}","time":{{"created":1}},"type":"user","text":"Prompt sintético del supervisor","files":[]}}],"cursor":{{"previous":null,"next":null}}}}"#
        );
        respond(&mut stream, 200, body.as_bytes());
        return;
    }

    let delete_path = format!("/api/session/{SESSION_ID}");
    if request.method == "DELETE" && path == delete_path {
        respond(&mut stream, 204, b"");
        return;
    }

    respond(&mut stream, 404, br#"{"error":{"code":"not_found"}}"#);
}

fn find_evidence(body: &[u8]) -> Option<String> {
    let text = String::from_utf8_lossy(body);
    for prefix in ["image:", "log:"] {
        if let Some(start) = text.find(prefix) {
            let candidate: String = text[start..]
                .chars()
                .take_while(|ch| ch.is_ascii_alphanumeric() || matches!(ch, ':' | '_' | '-'))
                .collect();
            if candidate.len() > prefix.len() {
                return Some(candidate);
            }
        }
    }
    None
}

fn json_escape(value: &str) -> String {
    let mut out = String::with_capacity(value.len());
    for ch in value.chars() {
        match ch {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            ch if ch.is_control() => {}
            ch => out.push(ch),
        }
    }
    out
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
    let mut headers = Vec::new();
    for line in lines {
        let (name, value) = line.split_once(':')?;
        headers.push((name.trim().to_ascii_lowercase(), value.trim().to_owned()));
    }
    if headers.iter().any(|(name, _)| name == "transfer-encoding") {
        return None;
    }
    let content_length = headers
        .iter()
        .find(|(name, _)| name == "content-length")
        .and_then(|(_, value)| value.parse::<usize>().ok())
        .unwrap_or(0);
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

fn respond(stream: &mut TcpStream, status: u16, body: &[u8]) {
    let reason = match status {
        200 => "OK",
        204 => "No Content",
        400 => "Bad Request",
        401 => "Unauthorized",
        404 => "Not Found",
        _ => "Status",
    };
    let mut head = format!(
        "HTTP/1.1 {} {}\r\nConnection: close\r\nContent-Length: {}\r\n",
        status,
        reason,
        body.len()
    );
    if !body.is_empty() {
        head.push_str("Content-Type: application/json\r\n");
    }
    head.push_str("\r\n");
    let _ = stream.write_all(head.as_bytes());
    let _ = stream.write_all(body);
    let _ = stream.flush();
    let _ = stream.shutdown(std::net::Shutdown::Write);
}
