#![allow(dead_code)]

use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use trace_evidence::interaction::{
    export_interaction_json, AfterCaptureInfo, AfterCaptureStatus, ClickEvent, ClickHit,
    InteractionContractVersion, InteractionEventKind, InteractionPolicy, InteractionSession,
    InteractionTimelineEvent, PointerButton,
};
use trace_evidence::uia::{
    export_uia_json, UiaCaptureStatus, UiaClickEvent, UiaContractVersion, UiaControl,
    UiaControlRect, UiaEventKind, UiaInteractionSession, UiaObservationEvent, UiaPolicy,
    UiaTimelineEvent,
};
use trace_evidence::{
    CapturePolicy, Identifier, MarkerEvent, MarkerKind, RelativePngPath, Screenshot,
    ScreenshotEvent, Sha256Digest, TargetApplication, Timestamp, UiaState, WindowsEnvironment,
};
use trace_incident::{
    export_incident_package, IncidentExport, IncidentExportRequest, IncidentSource,
};

static TEMP_COUNTER: AtomicU64 = AtomicU64::new(0);

pub struct TempDir {
    path: PathBuf,
}

impl TempDir {
    pub fn new(label: &str) -> Self {
        let sequence = TEMP_COUNTER.fetch_add(1, Ordering::Relaxed);
        let path = std::env::temp_dir().join(format!(
            "trace-report-test-{}-{}-{}",
            std::process::id(),
            sequence,
            label
        ));
        fs::create_dir_all(&path).expect("crear directorio temporal sintético");
        Self { path }
    }

    pub fn path(&self) -> &Path {
        &self.path
    }
}

impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.path);
    }
}

pub fn id(value: &str) -> Identifier {
    Identifier::new(value).expect("identificador sintético")
}

pub fn sha256_hex(bytes: &[u8]) -> String {
    let digest = Sha256::digest(bytes);
    let mut out = String::new();
    for byte in digest {
        use std::fmt::Write as _;
        let _ = write!(out, "{byte:02x}");
    }
    out
}

pub fn make_png(width: u32, height: u32, rgb: [u8; 3]) -> Vec<u8> {
    let mut output = Vec::new();
    {
        let mut encoder = png::Encoder::new(&mut output, width, height);
        encoder.set_color(png::ColorType::Rgb);
        encoder.set_depth(png::BitDepth::Eight);
        let mut writer = encoder.write_header().expect("cabecera PNG sintética");
        let mut pixels = Vec::with_capacity((width * height * 3) as usize);
        for _ in 0..width * height {
            pixels.extend_from_slice(&rgb);
        }
        writer
            .write_image_data(&pixels)
            .expect("datos PNG sintéticos");
    }
    output
}

pub fn png_fixtures() -> (Vec<u8>, Vec<u8>, Vec<u8>) {
    (
        make_png(4, 3, [10, 20, 30]),
        make_png(4, 3, [40, 50, 60]),
        make_png(4, 3, [70, 80, 90]),
    )
}

pub fn screenshot(
    screenshot_id: &str,
    path: &str,
    width: u32,
    height: u32,
    digest: &str,
) -> Screenshot {
    Screenshot {
        id: id(screenshot_id),
        path: RelativePngPath::new(path).expect("ruta PNG sintética"),
        caption: Some(format!("Captura sintética {screenshot_id}")),
        width: Some(width),
        height: Some(height),
        sha256: Some(Sha256Digest::new(digest).expect("SHA sintético")),
    }
}

fn base_environment() -> WindowsEnvironment {
    WindowsEnvironment {
        os_version: "Windows 11 Pro 23H2".to_owned(),
        os_build: Some("22631.0000".to_owned()),
        locale: Some("es-ES".to_owned()),
        display_scale_percent: Some(100),
    }
}

fn base_application() -> TargetApplication {
    TargetApplication {
        name: "App sintética".to_owned(),
        version: Some("1.0.0-sintetica".to_owned()),
        executable: Some("app-sintetica.exe".to_owned()),
    }
}

fn make_v02_click(
    at_ms: u64,
    button: PointerButton,
    before: Option<&str>,
    after: AfterCaptureInfo,
) -> InteractionTimelineEvent {
    InteractionTimelineEvent {
        at_ms,
        event: InteractionEventKind::Click(ClickEvent {
            button,
            x: 2,
            y: 1,
            target_width: 4,
            target_height: 3,
            hit: ClickHit::Target,
            before_screenshot_id: before.map(id),
            after_capture: after,
        }),
    }
}

fn base_v02_session(shas: &[&str; 3], marker_label: &str) -> InteractionSession {
    InteractionSession {
        contract_version: InteractionContractVersion::V0_2,
        session_id: id("TRACE-SINTETICA-02"),
        title: "Título sintético".to_owned(),
        captured_at: Timestamp::new("2026-12-24T10:15:30.000Z").expect("timestamp"),
        environment: base_environment(),
        application: base_application(),
        capture_policy: CapturePolicy::default(),
        interaction_policy: InteractionPolicy::default(),
        screenshots: vec![
            screenshot("shot-inicial", "screenshots/01-inicial.png", 4, 3, shas[0]),
            screenshot("shot-despues", "screenshots/02-despues.png", 4, 3, shas[1]),
            screenshot(
                "shot-no-seleccionada",
                "screenshots/03-no-seleccionada.png",
                4,
                3,
                shas[2],
            ),
        ],
        events: vec![
            InteractionTimelineEvent {
                at_ms: 0,
                event: InteractionEventKind::Marker(MarkerEvent {
                    kind: MarkerKind::Start,
                    label: marker_label.to_owned(),
                }),
            },
            InteractionTimelineEvent {
                at_ms: 0,
                event: InteractionEventKind::Screenshot(ScreenshotEvent {
                    screenshot_id: id("shot-inicial"),
                }),
            },
            make_v02_click(
                1_000,
                PointerButton::Left,
                Some("shot-inicial"),
                AfterCaptureInfo {
                    status: AfterCaptureStatus::Linked,
                    screenshot_id: Some(id("shot-despues")),
                    captured_at_ms: Some(1_500),
                },
            ),
            InteractionTimelineEvent {
                at_ms: 1_500,
                event: InteractionEventKind::Screenshot(ScreenshotEvent {
                    screenshot_id: id("shot-despues"),
                }),
            },
            make_v02_click(
                2_000,
                PointerButton::Right,
                Some("shot-despues"),
                AfterCaptureInfo {
                    status: AfterCaptureStatus::AmbiguousOverlap,
                    screenshot_id: None,
                    captured_at_ms: None,
                },
            ),
            InteractionTimelineEvent {
                at_ms: 2_500,
                event: InteractionEventKind::Marker(MarkerEvent {
                    kind: MarkerKind::End,
                    label: "Fin sintético".to_owned(),
                }),
            },
        ],
    }
}

fn base_v03_session(shas: &[&str; 2], control_name: &str) -> UiaInteractionSession {
    let safe_state = UiaState {
        enabled: true,
        focused: false,
        selected: false,
        expanded: None,
        checked: Some(true),
        offscreen: false,
        read_only: false,
    };
    UiaInteractionSession {
        contract_version: UiaContractVersion::V0_3,
        session_id: id("TRACE-SINTETICA-03"),
        title: "Sesión UIA sintética".to_owned(),
        captured_at: Timestamp::new("2026-12-24T11:00:00Z").expect("timestamp"),
        environment: base_environment(),
        application: base_application(),
        capture_policy: CapturePolicy::default(),
        interaction_policy: InteractionPolicy::default(),
        uia_policy: UiaPolicy::default(),
        screenshots: vec![
            screenshot("uia-antes", "capturas/01-antes.png", 6, 4, shas[0]),
            screenshot("uia-despues", "capturas/02-despues.png", 6, 4, shas[1]),
        ],
        events: vec![
            UiaTimelineEvent {
                event_id: id("evt-001"),
                at_ms: 0,
                event: UiaEventKind::Marker(MarkerEvent {
                    kind: MarkerKind::Start,
                    label: "Inicio UIA sintético".to_owned(),
                }),
            },
            UiaTimelineEvent {
                event_id: id("evt-002"),
                at_ms: 0,
                event: UiaEventKind::Screenshot(ScreenshotEvent {
                    screenshot_id: id("uia-antes"),
                }),
            },
            UiaTimelineEvent {
                event_id: id("evt-003"),
                at_ms: 1_000,
                event: UiaEventKind::Click(UiaClickEvent {
                    button: PointerButton::Left,
                    x: 3,
                    y: 2,
                    target_width: 6,
                    target_height: 4,
                    hit: ClickHit::Child,
                    before_screenshot_id: Some(id("uia-antes")),
                    after_capture: AfterCaptureInfo {
                        status: AfterCaptureStatus::Linked,
                        screenshot_id: Some(id("uia-despues")),
                        captured_at_ms: Some(1_800),
                    },
                    uia_observation_id: Some(id("evt-004")),
                }),
            },
            UiaTimelineEvent {
                event_id: id("evt-004"),
                at_ms: 1_200,
                event: UiaEventKind::UiaObservation(UiaObservationEvent {
                    click_event_id: id("evt-003"),
                    status: UiaCaptureStatus::Captured,
                    control: Some(UiaControl {
                        automation_id: Some("btnGuardar".to_owned()),
                        control_type: "Button".to_owned(),
                        name: Some(control_name.to_owned()),
                        name_omitted: None,
                        state: safe_state,
                        rect: UiaControlRect {
                            x: 1,
                            y: 1,
                            width: 2,
                            height: 2,
                        },
                    }),
                }),
            },
            UiaTimelineEvent {
                event_id: id("evt-005"),
                at_ms: 1_800,
                event: UiaEventKind::Screenshot(ScreenshotEvent {
                    screenshot_id: id("uia-despues"),
                }),
            },
            UiaTimelineEvent {
                event_id: id("evt-006"),
                at_ms: 2_200,
                event: UiaEventKind::Click(UiaClickEvent {
                    button: PointerButton::Right,
                    x: 1,
                    y: 1,
                    target_width: 6,
                    target_height: 4,
                    hit: ClickHit::Target,
                    before_screenshot_id: Some(id("uia-despues")),
                    after_capture: AfterCaptureInfo {
                        status: AfterCaptureStatus::AmbiguousOverlap,
                        screenshot_id: None,
                        captured_at_ms: None,
                    },
                    uia_observation_id: Some(id("evt-007")),
                }),
            },
            UiaTimelineEvent {
                event_id: id("evt-007"),
                at_ms: 2_250,
                event: UiaEventKind::UiaObservation(UiaObservationEvent {
                    click_event_id: id("evt-006"),
                    status: UiaCaptureStatus::Timeout,
                    control: None,
                }),
            },
            UiaTimelineEvent {
                event_id: id("evt-008"),
                at_ms: 3_000,
                event: UiaEventKind::Marker(MarkerEvent {
                    kind: MarkerKind::End,
                    label: "Fin UIA sintético".to_owned(),
                }),
            },
        ],
    }
}

fn write_pngs(root: &Path, files: &[(&str, &[u8])]) {
    for (relative, bytes) in files {
        let path = root.join(relative);
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent).expect("crear carpeta PNG");
        }
        fs::write(path, bytes).expect("escribir PNG sintético");
    }
}

fn write_v02_bundle(root: &Path, session: &InteractionSession, pngs: &[(&str, &[u8])]) -> String {
    fs::create_dir_all(root).expect("crear origen");
    session.validate().expect("sesión v0.2 sintética válida");
    let session_json = export_interaction_json(session).expect("JSON v0.2");
    fs::write(root.join("session.json"), &session_json).expect("escribir session.json");
    write_pngs(root, pngs);
    sha256_hex(session_json.as_bytes())
}

fn write_v03_bundle(
    root: &Path,
    session: &UiaInteractionSession,
    pngs: &[(&str, &[u8])],
) -> String {
    fs::create_dir_all(root).expect("crear origen");
    session.validate().expect("sesión v0.3 sintética válida");
    let session_json = export_uia_json(session).expect("JSON v0.3");
    fs::write(root.join("session.json"), &session_json).expect("escribir session.json");
    write_pngs(root, pngs);
    sha256_hex(session_json.as_bytes())
}

fn write_review_json(
    root: &Path,
    session_id: &str,
    session_sha256: &str,
    expected: &str,
    observed: &str,
    markers: &[(usize, u64, &str)],
) {
    let bug_markers: Vec<Value> = markers
        .iter()
        .map(|(event_index, at_ms, note)| {
            json!({
                "event_index": event_index,
                "at_ms": at_ms,
                "note": note,
            })
        })
        .collect();
    let review = json!({
        "review_version": "1",
        "session_id": session_id,
        "session_sha256": session_sha256,
        "expected": expected,
        "observed": observed,
        "bug_markers": bug_markers,
    });
    let mut bytes = serde_json::to_vec_pretty(&review).expect("serializar review sintético");
    bytes.push(b'\n');
    fs::write(root.join("review.json"), bytes).expect("escribir review.json sintético");
}

fn default_policy() -> Value {
    json!({
        "filters": { "minimum_level": "info" },
        "limits": {
            "max_bytes_per_file": 2 * 1024 * 1024,
            "max_total_bytes": 8 * 1024 * 1024,
            "max_line_bytes": 16 * 1024,
            "max_entries": 2_000,
            "max_sources": 16,
            "max_message_chars": 2_000
        },
        "proximity_window_ms": 500
    })
}

fn correlation(
    at_ms: u64,
    kind: &str,
    label: Option<&str>,
    delta_ms: Option<i64>,
    match_kind: Option<&str>,
    tie: bool,
) -> Value {
    let mut map = serde_json::Map::new();
    map.insert("at_ms".to_owned(), json!(at_ms));
    map.insert("kind".to_owned(), json!(kind));
    if let Some(label) = label {
        map.insert("label".to_owned(), json!(label));
    }
    if let Some(delta_ms) = delta_ms {
        map.insert("delta_ms".to_owned(), json!(delta_ms));
    }
    if let Some(match_kind) = match_kind {
        map.insert("match_kind".to_owned(), json!(match_kind));
    }
    if tie {
        map.insert("tie".to_owned(), json!(true));
    }
    Value::Object(map)
}

#[allow(clippy::too_many_arguments)]
fn log_entry(
    entry_id: &str,
    at_ms: u64,
    timestamp_utc: &str,
    level: &str,
    original_level: &str,
    source_id: &str,
    message: &str,
    message_truncated: bool,
    correlations: Vec<Value>,
    correlations_truncated: bool,
) -> Value {
    json!({
        "entry_id": entry_id,
        "at_ms": at_ms,
        "timestamp_utc": timestamp_utc,
        "timestamp_offset_minutes": 0,
        "level": level,
        "original_level": original_level,
        "source_id": source_id,
        "message": message,
        "anonymized": false,
        "message_truncated": message_truncated,
        "correlated_evidence": correlations,
        "correlated_evidence_truncated": correlations_truncated
    })
}

fn write_logs_file(
    root: &Path,
    session_sha256: &str,
    session_id: &str,
    policy: Value,
    entries: Vec<Value>,
) {
    let file = json!({
        "log_selection_version": "1",
        "session_id": session_id,
        "session_sha256": session_sha256,
        "policy": policy,
        "entries": entries
    });
    let mut bytes = serde_json::to_vec_pretty(&file).expect("serializar logs.json");
    bytes.push(b'\n');
    fs::write(root.join("logs.json"), bytes).expect("escribir logs.json sintético");
}

/// Exporta un paquete sintético real con `trace-incident`: dos capturas
/// seleccionadas, logs seleccionados (incluida una entrada con correlación
/// temporal y mensaje truncado) y anotaciones de review.
pub fn export_v02_package(
    temp: &TempDir,
    expected: &str,
    observed: &str,
    bug_note: &str,
    marker_label: &str,
    log_message: &str,
) -> PathBuf {
    let (png_a, png_b, png_c) = png_fixtures();
    let sha_a = sha256_hex(&png_a);
    let sha_b = sha256_hex(&png_b);
    let sha_c = sha256_hex(&png_c);
    let session = base_v02_session(&[&sha_a, &sha_b, &sha_c], marker_label);
    let source_root = temp.path().join("origen");
    let session_sha = write_v02_bundle(
        &source_root,
        &session,
        &[
            ("screenshots/01-inicial.png", &png_a),
            ("screenshots/02-despues.png", &png_b),
            ("screenshots/03-no-seleccionada.png", &png_c),
        ],
    );
    write_review_json(
        &source_root,
        "TRACE-SINTETICA-02",
        &session_sha,
        expected,
        observed,
        &[(2, 1_000, bug_note)],
    );
    let entries = vec![
        log_entry(
            "entry-10-aaaaaaaaaaaaaaaa",
            0,
            "2026-12-24T10:15:30.000Z",
            "info",
            "INFO",
            "source-01",
            "Inicio sintético permitido",
            false,
            vec![correlation(
                0,
                "marker",
                Some("Inicio sintético"),
                Some(0),
                Some("exact"),
                false,
            )],
            false,
        ),
        log_entry(
            "entry-12-cccccccccccccccc",
            1_250,
            "2026-12-24T10:15:31.250Z",
            "warning",
            "WARN",
            "source-01",
            log_message,
            true,
            vec![correlation(
                1_000,
                "action",
                Some("Etiqueta sintética"),
                Some(250),
                Some("proximity"),
                true,
            )],
            true,
        ),
    ];
    write_logs_file(
        &source_root,
        &session_sha,
        "TRACE-SINTETICA-02",
        default_policy(),
        entries,
    );

    let request = IncidentExportRequest::new()
        .with_screenshot(id("shot-inicial"))
        .with_screenshot(id("shot-despues"))
        .with_log_entry("entry-10-aaaaaaaaaaaaaaaa")
        .with_log_entry("entry-12-cccccccccccccccc");
    let output_parent = temp.path().join("salida");
    fs::create_dir_all(&output_parent).expect("crear salida sintética");
    let source = IncidentSource::open(&source_root).expect("abrir origen sintético");
    let export: IncidentExport = export_incident_package(&source, &request, &output_parent)
        .expect("exportar paquete sintético");
    export.package_dir
}

/// Exporta un paquete sintético real v0.3 con observaciones UIA y un nombre de
/// control potencialmente hostil, sin logs ni review.
pub fn export_v03_package(temp: &TempDir, control_name: &str) -> PathBuf {
    let png_a = make_png(6, 4, [11, 22, 33]);
    let png_b = make_png(6, 4, [44, 55, 66]);
    let sha_a = sha256_hex(&png_a);
    let sha_b = sha256_hex(&png_b);
    let session = base_v03_session(&[&sha_a, &sha_b], control_name);
    let source_root = temp.path().join("origen-v03");
    let _session_sha = write_v03_bundle(
        &source_root,
        &session,
        &[
            ("capturas/01-antes.png", &png_a),
            ("capturas/02-despues.png", &png_b),
        ],
    );
    let request = IncidentExportRequest::new()
        .with_screenshot(id("uia-antes"))
        .with_screenshot(id("uia-despues"));
    let output_parent = temp.path().join("salida");
    fs::create_dir_all(&output_parent).expect("crear salida sintética");
    let source = IncidentSource::open(&source_root).expect("abrir origen sintético v0.3");
    let export: IncidentExport = export_incident_package(&source, &request, &output_parent)
        .expect("exportar paquete sintético v0.3");
    export.package_dir
}

/// Instantánea determinista de todos los archivos de un árbol (rutas relativas
/// con `/` y bytes), para comprobar que el paquete original no cambia.
pub fn snapshot_tree(root: &Path) -> std::collections::BTreeMap<String, Vec<u8>> {
    fn visit(root: &Path, current: &Path, out: &mut std::collections::BTreeMap<String, Vec<u8>>) {
        for entry in fs::read_dir(current).expect("leer árbol sintético") {
            let entry = entry.expect("entrada del árbol");
            let path = entry.path();
            let meta = fs::symlink_metadata(&path).expect("metadatos del árbol");
            if meta.is_dir() {
                visit(root, &path, out);
            } else {
                let relative = path
                    .strip_prefix(root)
                    .expect("ruta relativa del árbol")
                    .to_string_lossy()
                    .replace('\\', "/");
                out.insert(relative, fs::read(&path).expect("leer archivo del árbol"));
            }
        }
    }
    let mut out = std::collections::BTreeMap::new();
    visit(root, root, &mut out);
    out
}
