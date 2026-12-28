#![allow(dead_code)]

use std::collections::BTreeMap;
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
use trace_incident::{export_incident_package, IncidentExportRequest, IncidentSource};

static TEMP_COUNTER: AtomicU64 = AtomicU64::new(0);

pub struct TempDir {
    path: PathBuf,
}

impl TempDir {
    pub fn new(label: &str) -> Self {
        let sequence = TEMP_COUNTER.fetch_add(1, Ordering::Relaxed);
        let path = std::env::temp_dir().join(format!(
            "trace-catalog-test-{}-{}-{}",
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

pub fn screenshot(
    screenshot_id: &str,
    path: &str,
    width: u32,
    height: u32,
    digest: &str,
    caption: &str,
) -> Screenshot {
    Screenshot {
        id: id(screenshot_id),
        path: RelativePngPath::new(path).expect("ruta PNG sintética"),
        caption: Some(caption.to_owned()),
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

pub fn make_v02_click(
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

pub fn v02_session(session_id: &str, title_marker: &str, shas: &[&str; 3]) -> InteractionSession {
    InteractionSession {
        contract_version: InteractionContractVersion::V0_2,
        session_id: id(session_id),
        title: format!("Sesión sintética {title_marker}"),
        captured_at: Timestamp::new("2026-12-24T10:15:30.000Z").expect("timestamp"),
        environment: base_environment(),
        application: base_application(),
        capture_policy: CapturePolicy::default(),
        interaction_policy: InteractionPolicy::default(),
        screenshots: vec![
            screenshot(
                "shot-inicial",
                "screenshots/01-inicial.png",
                4,
                3,
                shas[0],
                &format!("Caption inicial {title_marker}"),
            ),
            screenshot(
                "shot-despues",
                "screenshots/02-despues.png",
                4,
                3,
                shas[1],
                &format!("Caption despues {title_marker}"),
            ),
            screenshot(
                "shot-no-seleccionada",
                "screenshots/03-no-seleccionada.png",
                4,
                3,
                shas[2],
                "Caption no seleccionada",
            ),
        ],
        events: vec![
            InteractionTimelineEvent {
                at_ms: 0,
                event: InteractionEventKind::Marker(MarkerEvent {
                    kind: MarkerKind::Start,
                    label: format!("Inicio sintético {title_marker}"),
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

pub fn v03_session(
    session_id: &str,
    title_marker: &str,
    shas: &[&str; 2],
) -> UiaInteractionSession {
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
        session_id: id(session_id),
        title: format!("Sesión UIA sintética {title_marker}"),
        captured_at: Timestamp::new("2026-12-24T11:00:00Z").expect("timestamp"),
        environment: base_environment(),
        application: base_application(),
        capture_policy: CapturePolicy::default(),
        interaction_policy: InteractionPolicy::default(),
        uia_policy: UiaPolicy::default(),
        screenshots: vec![
            screenshot(
                "uia-antes",
                "capturas/01-antes.png",
                6,
                4,
                shas[0],
                &format!("Caption UIA antes {title_marker}"),
            ),
            screenshot(
                "uia-despues",
                "capturas/02-despues.png",
                6,
                4,
                shas[1],
                "Caption UIA despues",
            ),
        ],
        events: vec![
            UiaTimelineEvent {
                event_id: id("evt-001"),
                at_ms: 0,
                event: UiaEventKind::Marker(MarkerEvent {
                    kind: MarkerKind::Start,
                    label: format!("Inicio UIA sintético {title_marker}"),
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
                        automation_id: Some(format!("btnGuardar-{title_marker}")),
                        control_type: "Button".to_owned(),
                        name: Some(format!("Control {title_marker}")),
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

pub fn write_pngs(root: &Path, files: &[(&str, &[u8])]) {
    for (relative, bytes) in files {
        let path = root.join(relative);
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent).expect("crear carpeta PNG");
        }
        fs::write(path, bytes).expect("escribir PNG sintético");
    }
}

pub fn write_v02_bundle(
    root: &Path,
    session: &InteractionSession,
    pngs: &[(&str, &[u8])],
) -> String {
    fs::create_dir_all(root).expect("crear origen");
    session.validate().expect("sesión v0.2 sintética válida");
    let session_json = export_interaction_json(session).expect("JSON v0.2");
    fs::write(root.join("session.json"), &session_json).expect("escribir session.json");
    write_pngs(root, pngs);
    sha256_hex(session_json.as_bytes())
}

pub fn write_v03_bundle(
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

pub fn write_review_json(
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

pub fn export_v02(
    temp: &TempDir,
    session: &InteractionSession,
    pngs: &[(&str, &[u8])],
    selection: &[&str],
    expected: &str,
    observed: &str,
    markers: &[(usize, u64, &str)],
) -> PathBuf {
    let seq = TEMP_COUNTER.fetch_add(1, Ordering::Relaxed);
    let source_root = temp.path().join(format!("origen-v02-{seq}"));
    let session_sha = write_v02_bundle(&source_root, session, pngs);
    write_review_json(
        &source_root,
        session.session_id.as_str(),
        &session_sha,
        expected,
        observed,
        markers,
    );
    let mut request = IncidentExportRequest::new();
    for shot in selection {
        request = request.with_screenshot(id(shot));
    }
    let source = IncidentSource::open(&source_root).expect("abrir origen sintético");
    let output_parent = temp.path().join(format!("salida-v02-{seq}"));
    fs::create_dir_all(&output_parent).expect("crear salida sintética");
    export_incident_package(&source, &request, &output_parent)
        .expect("exportar paquete sintético")
        .package_dir
}

pub fn export_v03(
    temp: &TempDir,
    session: &UiaInteractionSession,
    pngs: &[(&str, &[u8])],
    selection: &[&str],
    expected: &str,
    observed: &str,
    markers: &[(usize, u64, &str)],
) -> PathBuf {
    let seq = TEMP_COUNTER.fetch_add(1, Ordering::Relaxed);
    let source_root = temp.path().join(format!("origen-v03-{seq}"));
    let session_sha = write_v03_bundle(&source_root, session, pngs);
    write_review_json(
        &source_root,
        session.session_id.as_str(),
        &session_sha,
        expected,
        observed,
        markers,
    );
    let mut request = IncidentExportRequest::new();
    for shot in selection {
        request = request.with_screenshot(id(shot));
    }
    let source = IncidentSource::open(&source_root).expect("abrir origen sintético");
    let output_parent = temp.path().join(format!("salida-v03-{seq}"));
    fs::create_dir_all(&output_parent).expect("crear directorio salida");
    export_incident_package(&source, &request, &output_parent)
        .expect("exportar paquete sintético")
        .package_dir
}

/// Inventario completo en memoria para comprobar que los originales no cambian.
pub fn snapshot_tree(root: &Path) -> BTreeMap<String, Vec<u8>> {
    fn visit(root: &Path, current: &Path, out: &mut BTreeMap<String, Vec<u8>>) {
        let mut entries: Vec<_> = fs::read_dir(current)
            .expect("leer directorio del árbol")
            .map(|entry| entry.expect("entrada del árbol"))
            .collect();
        entries.sort_by_key(|entry| entry.file_name());
        for entry in entries {
            let path = entry.path();
            let relative = path
                .strip_prefix(root)
                .expect("ruta relativa del árbol")
                .to_string_lossy()
                .replace('\\', "/");
            if path.is_dir() {
                visit(root, &path, out);
            } else {
                out.insert(relative, fs::read(&path).expect("leer archivo del árbol"));
            }
        }
    }
    let mut out = BTreeMap::new();
    visit(root, root, &mut out);
    out
}
