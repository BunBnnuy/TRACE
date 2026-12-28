use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

use serde_json::{json, Value};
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

use super::logic::{
    export_incident_for_tokens, IncidentExportRequestPayload, IncidentExportSubmission,
    IncidentExportView, IncidentManager, PrivacyRegionPayload, ScreenshotPrivacyRegionsPayload,
};
use crate::logs::{
    install_selection_blocking, preview_application_logs_blocking,
    save_application_log_entries_blocking, LogsManager, PreviewApplicationLogsRequest,
    SaveApplicationLogsRequest,
};
use crate::review::{insert_bundle_for_test, ReviewDraft, ReviewManager};

static TEMP_COUNTER: AtomicU64 = AtomicU64::new(0);

const V02_SESSION_ID: &str = "TRACE-20261224-101530";
const V03_SESSION_ID: &str = "TRACE-20261224-111530";
const LOG_SECRET_MARKER: &str = "SECRETO_LOG_SINTETICO_NO_EXPORTAR";

struct TempRoot {
    path: PathBuf,
}

impl TempRoot {
    fn new(label: &str) -> Self {
        let counter = TEMP_COUNTER.fetch_add(1, Ordering::Relaxed);
        let path = std::env::temp_dir().join(format!(
            "trace-incident-bridge-{}-{}-{}-{counter}",
            label,
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|duration| duration.as_nanos())
                .unwrap_or(0)
        ));
        fs::create_dir_all(&path).expect("directorio temporal de prueba");
        Self { path }
    }
}

impl Drop for TempRoot {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.path);
    }
}

fn id(value: &str) -> Identifier {
    Identifier::new(value).expect("identificador sintético")
}

fn sha256_hex(bytes: &[u8]) -> String {
    crate::capture::sha256_hex(bytes)
}

fn png_bytes(rgb: [u8; 3]) -> Vec<u8> {
    let mut pixels = Vec::with_capacity(4 * 4 * 3);
    for _ in 0..16 {
        pixels.extend_from_slice(&rgb);
    }
    crate::capture::encode_png(4, 4, &pixels).expect("PNG sintético")
}

fn screenshot(id_text: &str, path: &str, width: u32, height: u32, png: &[u8]) -> Screenshot {
    Screenshot {
        id: id(id_text),
        path: RelativePngPath::new(path).expect("ruta PNG sintética"),
        caption: Some("Captura sintética".to_owned()),
        width: Some(width),
        height: Some(height),
        sha256: Some(Sha256Digest::new(sha256_hex(png)).expect("sha sintético")),
    }
}

fn environment() -> WindowsEnvironment {
    WindowsEnvironment {
        os_version: "Windows 10.0".to_owned(),
        os_build: Some("26300".to_owned()),
        locale: None,
        display_scale_percent: None,
    }
}

fn application() -> TargetApplication {
    TargetApplication {
        name: "app-sintetica.exe".to_owned(),
        version: None,
        executable: Some("app-sintetica.exe".to_owned()),
    }
}

fn base_v02(png1: &[u8], png2: &[u8]) -> InteractionSession {
    InteractionSession {
        contract_version: InteractionContractVersion::V0_2,
        session_id: id(V02_SESSION_ID),
        title: "Sesión manual · App sintética".to_owned(),
        captured_at: Timestamp::new("2026-12-24T10:15:30.000Z").expect("timestamp"),
        environment: environment(),
        application: application(),
        capture_policy: CapturePolicy::default(),
        interaction_policy: InteractionPolicy::default(),
        screenshots: vec![
            screenshot("captura-01", "screenshots/01-inicial.png", 4, 4, png1),
            screenshot("captura-02", "screenshots/02-tras-clic.png", 4, 4, png2),
        ],
        events: vec![
            InteractionTimelineEvent {
                at_ms: 0,
                event: InteractionEventKind::Marker(MarkerEvent {
                    kind: MarkerKind::Start,
                    label: "Inicio de la sesión manual".to_owned(),
                }),
            },
            InteractionTimelineEvent {
                at_ms: 0,
                event: InteractionEventKind::Screenshot(ScreenshotEvent {
                    screenshot_id: id("captura-01"),
                }),
            },
            InteractionTimelineEvent {
                at_ms: 1_250,
                event: InteractionEventKind::Click(ClickEvent {
                    button: PointerButton::Left,
                    x: 1,
                    y: 2,
                    target_width: 4,
                    target_height: 4,
                    hit: ClickHit::Child,
                    before_screenshot_id: Some(id("captura-01")),
                    after_capture: AfterCaptureInfo {
                        status: AfterCaptureStatus::Linked,
                        screenshot_id: Some(id("captura-02")),
                        captured_at_ms: Some(1_720),
                    },
                }),
            },
            InteractionTimelineEvent {
                at_ms: 1_720,
                event: InteractionEventKind::Screenshot(ScreenshotEvent {
                    screenshot_id: id("captura-02"),
                }),
            },
            InteractionTimelineEvent {
                at_ms: 2_500,
                event: InteractionEventKind::Marker(MarkerEvent {
                    kind: MarkerKind::End,
                    label: "Fin de la sesión manual".to_owned(),
                }),
            },
        ],
    }
}

fn base_v03(png1: &[u8], png2: &[u8]) -> UiaInteractionSession {
    let control = UiaControl {
        automation_id: Some("btnSave".to_owned()),
        control_type: "Button".to_owned(),
        name: Some("Guardar cambios".to_owned()),
        name_omitted: None,
        state: UiaState {
            enabled: true,
            focused: false,
            selected: false,
            expanded: None,
            checked: Some(false),
            offscreen: false,
            read_only: false,
        },
        rect: UiaControlRect {
            x: 0,
            y: 0,
            width: 3,
            height: 2,
        },
    };
    UiaInteractionSession {
        contract_version: UiaContractVersion::V0_3,
        session_id: id(V03_SESSION_ID),
        title: "Sesión manual UIA · App sintética".to_owned(),
        captured_at: Timestamp::new("2026-12-24T11:15:30.000Z").expect("timestamp"),
        environment: environment(),
        application: application(),
        capture_policy: CapturePolicy::default(),
        interaction_policy: InteractionPolicy::default(),
        uia_policy: UiaPolicy::default(),
        screenshots: vec![
            screenshot("captura-01", "screenshots/01-inicial.png", 4, 4, png1),
            screenshot("captura-02", "screenshots/02-tras-clic.png", 4, 4, png2),
        ],
        events: vec![
            UiaTimelineEvent {
                event_id: id("evt_0001"),
                at_ms: 0,
                event: UiaEventKind::Marker(MarkerEvent {
                    kind: MarkerKind::Start,
                    label: "Inicio de la sesión manual".to_owned(),
                }),
            },
            UiaTimelineEvent {
                event_id: id("evt_0002"),
                at_ms: 0,
                event: UiaEventKind::Screenshot(ScreenshotEvent {
                    screenshot_id: id("captura-01"),
                }),
            },
            UiaTimelineEvent {
                event_id: id("evt_0003"),
                at_ms: 1_250,
                event: UiaEventKind::Click(UiaClickEvent {
                    button: PointerButton::Left,
                    x: 1,
                    y: 2,
                    target_width: 4,
                    target_height: 4,
                    hit: ClickHit::Child,
                    before_screenshot_id: Some(id("captura-01")),
                    after_capture: AfterCaptureInfo {
                        status: AfterCaptureStatus::Linked,
                        screenshot_id: Some(id("captura-02")),
                        captured_at_ms: Some(1_720),
                    },
                    uia_observation_id: Some(id("evt_0004")),
                }),
            },
            UiaTimelineEvent {
                event_id: id("evt_0004"),
                at_ms: 1_300,
                event: UiaEventKind::UiaObservation(UiaObservationEvent {
                    click_event_id: id("evt_0003"),
                    status: UiaCaptureStatus::Captured,
                    control: Some(control),
                }),
            },
            UiaTimelineEvent {
                event_id: id("evt_0005"),
                at_ms: 1_720,
                event: UiaEventKind::Screenshot(ScreenshotEvent {
                    screenshot_id: id("captura-02"),
                }),
            },
            UiaTimelineEvent {
                event_id: id("evt_0006"),
                at_ms: 2_500,
                event: UiaEventKind::Marker(MarkerEvent {
                    kind: MarkerKind::End,
                    label: "Fin de la sesión manual".to_owned(),
                }),
            },
        ],
    }
}

fn write_bundle(
    base: &Path,
    name: &str,
    session_json: &str,
    screenshots: &[(&str, &[u8])],
) -> PathBuf {
    let root = base.join(name);
    fs::create_dir_all(&root).expect("crear bundle");
    fs::write(root.join("session.json"), session_json).expect("escribir session.json");
    fs::write(root.join("session.md"), "# Sesión sintética\n").expect("escribir session.md");
    fs::write(root.join("app.log"), format!("info {LOG_SECRET_MARKER}\n"))
        .expect("escribir log sintético");
    fs::write(
        root.join("logs.json"),
        format!(
            "{{\"log_selection_version\":\"1\",\"entries\":[{{\"message\":\"{LOG_SECRET_MARKER}\"}}]}}\n"
        ),
    )
    .expect("escribir selección de logs sintética");
    for (relative, bytes) in screenshots {
        let target = relative
            .split('/')
            .fold(root.clone(), |path, segment| path.join(segment));
        if let Some(parent) = target.parent() {
            fs::create_dir_all(parent).expect("crear carpeta screenshots");
        }
        fs::write(target, bytes).expect("escribir PNG sintético");
    }
    root
}

fn v02_bundle(base: &Path, name: &str) -> PathBuf {
    let png1 = png_bytes([255, 0, 0]);
    let png2 = png_bytes([0, 255, 0]);
    let session = base_v02(&png1, &png2);
    session.validate().expect("v0.2 sintética válida");
    let json = export_interaction_json(&session).expect("JSON v0.2");
    write_bundle(
        base,
        name,
        &json,
        &[
            ("screenshots/01-inicial.png", &png1),
            ("screenshots/02-tras-clic.png", &png2),
        ],
    )
}

fn v03_bundle(base: &Path, name: &str) -> PathBuf {
    let png1 = png_bytes([255, 0, 0]);
    let png2 = png_bytes([0, 255, 0]);
    let session = base_v03(&png1, &png2);
    session.validate().expect("v0.3 sintética válida");
    let json = export_uia_json(&session).expect("JSON v0.3");
    write_bundle(
        base,
        name,
        &json,
        &[
            ("screenshots/01-inicial.png", &png1),
            ("screenshots/02-tras-clic.png", &png2),
        ],
    )
}

fn review_draft(
    session_id: &str,
    expected: &str,
    observed: &str,
    markers: &[(usize, u64, &str)],
) -> ReviewDraft {
    let bug_markers: Vec<Value> = markers
        .iter()
        .map(|(event_index, at_ms, note)| {
            json!({
                "eventIndex": event_index,
                "atMs": at_ms,
                "note": note,
            })
        })
        .collect();
    serde_json::from_value(json!({
        "sessionId": session_id,
        "expected": expected,
        "observed": observed,
        "bugMarkers": bug_markers,
    }))
    .expect("borrador de revisión sintético")
}

fn write_review_json(
    root: &Path,
    session_id: &str,
    expected: &str,
    observed: &str,
    markers: &[(usize, u64, &str)],
) -> ReviewDraft {
    let session_bytes = fs::read(root.join("session.json")).expect("leer session.json");
    let session_sha = sha256_hex(&session_bytes);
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
    let file = json!({
        "review_version": "1",
        "session_id": session_id,
        "session_sha256": session_sha,
        "expected": expected,
        "observed": observed,
        "bug_markers": bug_markers,
    });
    let mut bytes = serde_json::to_vec_pretty(&file).expect("serializar review.json");
    bytes.push(b'\n');
    fs::write(root.join("review.json"), bytes).expect("escribir review.json");
    review_draft(session_id, expected, observed, markers)
}

fn submission_with_logs(
    session_id: &str,
    destination_id: &str,
    selected: &[&str],
    selected_logs: &[&str],
    review: Option<ReviewDraft>,
) -> IncidentExportSubmission {
    IncidentExportSubmission {
        session_id: session_id.to_owned(),
        destination_id: destination_id.to_owned(),
        request: IncidentExportRequestPayload {
            selected_screenshots: selected.iter().map(|value| (*value).to_owned()).collect(),
            selected_log_entries: selected_logs
                .iter()
                .map(|value| (*value).to_owned())
                .collect(),
            privacy_regions: Vec::new(),
        },
        review,
    }
}

fn submission(
    session_id: &str,
    destination_id: &str,
    selected: &[&str],
    review: Option<ReviewDraft>,
) -> IncidentExportSubmission {
    submission_with_logs(session_id, destination_id, selected, &[], review)
}

fn saved_logs_policy() -> Value {
    json!({
        "filters": { "minimum_level": "info" },
        "limits": {
            "max_bytes_per_file": 2_097_152,
            "max_total_bytes": 8_388_608,
            "max_line_bytes": 16_384,
            "max_entries": 2_000,
            "max_sources": 16,
            "max_message_chars": 2_000
        },
        "proximity_window_ms": 500
    })
}

#[allow(clippy::too_many_arguments)]
fn saved_log_entry(
    entry_id: &str,
    at_ms: u64,
    timestamp_utc: &str,
    level: &str,
    original_level: &str,
    source_id: &str,
    message: &str,
    correlated_evidence: Vec<Value>,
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
        "message_truncated": false,
        "correlated_evidence": correlated_evidence,
        "correlated_evidence_truncated": false
    })
}

fn synthetic_saved_log_entries() -> Vec<Value> {
    vec![
        saved_log_entry(
            "entry-10-aaaaaaaaaaaaaaaa",
            0,
            "2026-12-24T10:15:30.000Z",
            "info",
            "INFO",
            "source-01",
            "Entrada guardada uno seleccionada",
            vec![],
        ),
        saved_log_entry(
            "entry-11-bbbbbbbbbbbbbbbb",
            1_250,
            "2026-12-24T10:15:31.250Z",
            "error",
            "ERROR",
            "source-02",
            "ENTRADA_NO_SELECCIONADA_SENTINEL",
            vec![],
        ),
        saved_log_entry(
            "entry-12-cccccccccccccccc",
            2_500,
            "2026-12-24T10:15:32.500Z",
            "warning",
            "WARN",
            "source-01",
            "Entrada guardada tres seleccionada",
            vec![json!({
                "at_ms": 1_720,
                "kind": "action",
                "label": "Clic sintetico correlacionado",
                "delta_ms": 780,
                "match_kind": "proximity"
            })],
        ),
    ]
}

fn write_saved_logs_json(
    root: &Path,
    session_id: &str,
    session_sha256: &str,
    version: &str,
    policy: Value,
    entries: Vec<Value>,
) {
    let file = json!({
        "log_selection_version": version,
        "session_id": session_id,
        "session_sha256": session_sha256,
        "policy": policy,
        "entries": entries
    });
    let mut bytes = serde_json::to_vec_pretty(&file).expect("serializar logs.json");
    bytes.push(b'\n');
    fs::write(root.join("logs.json"), bytes).expect("escribir logs.json sintetico");
}

fn write_valid_saved_logs(root: &Path, session_id: &str, entries: Vec<Value>) {
    let session_bytes = fs::read(root.join("session.json")).expect("leer session.json");
    let session_sha = sha256_hex(&session_bytes);
    write_saved_logs_json(
        root,
        session_id,
        &session_sha,
        "1",
        saved_logs_policy(),
        entries,
    );
}

fn relative_files(root: &Path) -> Vec<String> {
    fn visit(root: &Path, current: &Path, out: &mut Vec<String>) {
        for entry in fs::read_dir(current).expect("leer directorio sintético") {
            let entry = entry.expect("entrada sintética");
            let path = entry.path();
            if path.is_dir() {
                visit(root, &path, out);
            } else {
                let relative = path
                    .strip_prefix(root)
                    .expect("ruta relativa")
                    .components()
                    .map(|component| component.as_os_str().to_string_lossy().into_owned())
                    .collect::<Vec<_>>()
                    .join("/");
                out.push(relative);
            }
        }
    }
    let mut out = Vec::new();
    visit(root, root, &mut out);
    out.sort();
    out
}

fn read_tree(root: &Path) -> BTreeMap<String, Vec<u8>> {
    relative_files(root)
        .into_iter()
        .map(|relative| {
            let bytes = fs::read(root.join(relative.split('/').collect::<PathBuf>()))
                .expect("leer archivo del paquete");
            (relative, bytes)
        })
        .collect()
}

fn crc32_test(data: &[u8]) -> u32 {
    let mut crc = 0xFFFF_FFFFu32;
    for &byte in data {
        crc ^= u32::from(byte);
        for _ in 0..8 {
            if crc & 1 != 0 {
                crc = (crc >> 1) ^ 0xEDB8_8320;
            } else {
                crc >>= 1;
            }
        }
    }
    !crc
}

fn parse_zip(bytes: &[u8]) -> BTreeMap<String, Vec<u8>> {
    let mut entries = BTreeMap::new();
    let mut offset = 0usize;
    loop {
        let signature = u32::from_le_bytes(
            bytes[offset..offset + 4]
                .try_into()
                .expect("firma ZIP local"),
        );
        if signature != 0x0403_4b50 {
            break;
        }
        let method = u16::from_le_bytes(
            bytes[offset + 8..offset + 10]
                .try_into()
                .expect("método ZIP"),
        );
        assert_eq!(method, 0, "el ZIP debe usar STORE");
        let crc = u32::from_le_bytes(bytes[offset + 14..offset + 18].try_into().expect("CRC ZIP"));
        let compressed = u32::from_le_bytes(
            bytes[offset + 18..offset + 22]
                .try_into()
                .expect("tamaño comprimido ZIP"),
        );
        let uncompressed = u32::from_le_bytes(
            bytes[offset + 22..offset + 26]
                .try_into()
                .expect("tamaño sin comprimir ZIP"),
        );
        assert_eq!(compressed, uncompressed);
        let name_len = u16::from_le_bytes(
            bytes[offset + 26..offset + 28]
                .try_into()
                .expect("longitud nombre ZIP"),
        ) as usize;
        let extra_len = u16::from_le_bytes(
            bytes[offset + 28..offset + 30]
                .try_into()
                .expect("longitud extra ZIP"),
        ) as usize;
        let name_start = offset + 30;
        let data_start = name_start + name_len + extra_len;
        let data_end = data_start + compressed as usize;
        let name = std::str::from_utf8(&bytes[name_start..name_start + name_len])
            .expect("nombre UTF-8 en ZIP")
            .to_owned();
        let data = bytes[data_start..data_end].to_vec();
        assert_eq!(crc32_test(&data), crc, "CRC32 válido para {name}");
        assert!(
            entries.insert(name, data).is_none(),
            "entrada ZIP duplicada"
        );
        offset = data_end;
    }

    let central_signature = u32::from_le_bytes(
        bytes[offset..offset + 4]
            .try_into()
            .expect("firma directorio central"),
    );
    assert_eq!(central_signature, 0x0201_4b50);
    let mut central_count = 0usize;
    while u32::from_le_bytes(
        bytes[offset..offset + 4]
            .try_into()
            .expect("firma directorio central"),
    ) == 0x0201_4b50
    {
        let name_len = u16::from_le_bytes(
            bytes[offset + 28..offset + 30]
                .try_into()
                .expect("nombre central ZIP"),
        ) as usize;
        let extra_len = u16::from_le_bytes(
            bytes[offset + 30..offset + 32]
                .try_into()
                .expect("extra central ZIP"),
        ) as usize;
        let comment_len = u16::from_le_bytes(
            bytes[offset + 32..offset + 34]
                .try_into()
                .expect("comentario central ZIP"),
        ) as usize;
        let name = std::str::from_utf8(&bytes[offset + 46..offset + 46 + name_len])
            .expect("nombre UTF-8 central")
            .to_owned();
        assert!(entries.contains_key(&name), "entrada central existente");
        central_count += 1;
        offset += 46 + name_len + extra_len + comment_len;
    }
    let eocd = u32::from_le_bytes(bytes[offset..offset + 4].try_into().expect("firma EOCD"));
    assert_eq!(eocd, 0x0605_4b50);
    let total_entries = u16::from_le_bytes(
        bytes[offset + 10..offset + 12]
            .try_into()
            .expect("total entradas EOCD"),
    ) as usize;
    assert_eq!(total_entries, entries.len());
    assert_eq!(central_count, entries.len());
    entries
}

fn assert_no_host_paths(files: &BTreeMap<String, Vec<u8>>, forbidden: &[String]) {
    for (relative, bytes) in files {
        if relative.ends_with(".png") {
            continue;
        }
        let text = std::str::from_utf8(bytes).expect("texto UTF-8 en paquete");
        for needle in forbidden {
            assert!(
                !needle.is_empty() && !text.contains(needle),
                "ruta o marca sintética filtrada en {relative}"
            );
        }
        assert!(!text.contains("C:\\Users\\"), "ruta absoluta en {relative}");
        assert!(
            !text.contains(LOG_SECRET_MARKER),
            "contenido de log filtrado en {relative}"
        );
    }
}

fn verify_manifest_and_zip(
    result: &super::logic::IncidentExportView,
    files: &BTreeMap<String, Vec<u8>>,
) {
    let package_dir = Path::new(&result.package_dir);
    let zip_path = Path::new(&result.zip_path);
    assert!(package_dir.is_dir(), "debe existir la carpeta del paquete");
    assert!(zip_path.is_file(), "debe existir el ZIP");
    let zip_bytes = fs::read(zip_path).expect("leer ZIP");
    assert_eq!(result.zip_sha256, sha256_hex(&zip_bytes));

    let manifest_value: Value =
        serde_json::from_slice(files.get("manifest.json").expect("manifest.json")).expect("json");
    assert_eq!(manifest_value["package_schema"], "trace-incident-package");
    assert_eq!(manifest_value["manifest_version"], "1");
    assert_eq!(manifest_value["session_id"], result.session_id);
    assert_eq!(manifest_value["contract_version"], result.contract_version);
    let entries = manifest_value["files"]
        .as_array()
        .expect("archivos manifiesto");
    let mut listed = BTreeMap::new();
    for entry in entries {
        let path = entry["path"].as_str().expect("ruta manifiesto").to_owned();
        let sha = entry["sha256"].as_str().expect("sha manifiesto").to_owned();
        let size = entry["bytes"].as_u64().expect("tamaño manifiesto");
        let bytes = files.get(&path).expect("archivo manifiesto existente");
        assert_eq!(size as usize, bytes.len());
        assert_eq!(sha, sha256_hex(bytes));
        assert!(listed.insert(path, ()).is_none());
    }
    for relative in files.keys() {
        if relative == "manifest.json" {
            assert!(!listed.contains_key(relative));
        } else {
            assert!(
                listed.contains_key(relative),
                "archivo ausente del manifiesto: {relative}"
            );
        }
    }

    let zip_entries = parse_zip(&zip_bytes);
    assert_eq!(&zip_entries, files);
    let names: Vec<&str> = zip_entries.keys().map(String::as_str).collect();
    let mut sorted = names.clone();
    sorted.sort();
    assert_eq!(names, sorted, "entradas ZIP ordenadas");
}

#[test]
fn exports_v02_with_latest_persisted_review_selected_png_and_verifiable_zip() {
    let temp = TempRoot::new("v02-ok");
    let root = v02_bundle(&temp.path, "bundle-v02");
    let first_review = write_review_json(
        &root,
        V02_SESSION_ID,
        "Esperado v1",
        "Observado v1",
        &[(0, 0, "marca previa")],
    );
    let original = read_tree(&root);

    let review_manager = ReviewManager::default();
    let opened = insert_bundle_for_test(&review_manager, &root).expect("abrir v0.2");
    assert_eq!(opened.contract_version, "0.2");
    let bundle_token = opened.token;

    // La revisión persistida cambia después de abrir el paquete: el backend
    // debe usar la versión vigente en disco y rechazar envíos obsoletos.
    let latest_review = write_review_json(
        &root,
        V02_SESSION_ID,
        "Esperado v2",
        "Observado v2",
        &[(2, 1_250, "clic sintético sin efecto")],
    );

    let destination = temp.path.join("destino-salida");
    fs::create_dir_all(&destination).expect("crear destino");
    let incident_manager = IncidentManager::default();
    let selection = incident_manager
        .register_destination(&destination)
        .expect("registrar destino");
    assert!(selection
        .destination_id
        .starts_with("incident-destination-"));
    assert_eq!(selection.display_name.as_deref(), Some("destino-salida"));
    let selection_json = serde_json::to_value(&selection).expect("serializar selección");
    let mut selection_keys: Vec<&str> = selection_json
        .as_object()
        .expect("objeto selección")
        .keys()
        .map(String::as_str)
        .collect();
    selection_keys.sort();
    assert_eq!(selection_keys, vec!["destinationId", "displayName"]);
    let selection_text = selection_json.to_string();
    assert!(!selection_text.contains(&destination.to_string_lossy().to_string()));
    assert!(!selection_text.contains("\\\\"));

    let stale = submission(
        V02_SESSION_ID,
        &selection.destination_id,
        &["captura-02"],
        Some(first_review),
    );
    let stale_error =
        export_incident_for_tokens(&review_manager, &incident_manager, &bundle_token, &stale)
            .expect_err("revisión obsoleta rechazada");
    assert_eq!(stale_error, "review_session_digest_mismatch");
    assert!(!stale_error.contains(&temp.path.to_string_lossy().to_string()));

    let valid = submission(
        V02_SESSION_ID,
        &selection.destination_id,
        &["captura-02"],
        Some(latest_review),
    );
    let result =
        export_incident_for_tokens(&review_manager, &incident_manager, &bundle_token, &valid)
            .expect("exportar v0.2");

    assert_eq!(result.session_id, V02_SESSION_ID);
    assert_eq!(result.contract_version, "0.2");
    assert_eq!(
        result.package_dir_name,
        format!("trace-incident-{V02_SESSION_ID}")
    );
    assert_eq!(
        result.zip_file_name,
        format!("{}.zip", result.package_dir_name)
    );
    assert_eq!(result.selected_screenshots.len(), 1);
    assert_eq!(result.selected_screenshots[0].screenshot_id, "captura-02");
    assert_eq!(
        result.selected_screenshots[0].package_path,
        "screenshots/02-tras-clic.png"
    );

    let result_json = serde_json::to_value(&result).expect("serializar resultado");
    let mut result_keys: Vec<&str> = result_json
        .as_object()
        .expect("objeto resultado")
        .keys()
        .map(String::as_str)
        .collect();
    result_keys.sort();
    assert_eq!(
        result_keys,
        vec![
            "contract_version",
            "package_dir",
            "package_dir_name",
            "package_token",
            "selected_log_entries",
            "selected_screenshots",
            "session_id",
            "zip_file_name",
            "zip_path",
            "zip_sha256",
        ]
    );
    assert!(result.selected_log_entries.is_empty());
    let shot_keys: Vec<&str> = result_json["selected_screenshots"][0]
        .as_object()
        .expect("objeto captura")
        .keys()
        .map(String::as_str)
        .collect();
    assert_eq!(
        shot_keys,
        vec!["height", "package_path", "screenshot_id", "sha256", "width"]
    );

    let files = read_tree(Path::new(&result.package_dir));
    let expected_files = vec![
        "AGENT_INSTRUCTIONS.md",
        "BUG_REPORT.md",
        "REPRODUCTION.md",
        "manifest.json",
        "screenshots/02-tras-clic.png",
        "steps.json",
    ];
    assert_eq!(
        files.keys().map(String::as_str).collect::<Vec<_>>(),
        expected_files
    );
    assert!(!files.contains_key("screenshots/01-inicial.png"));
    assert!(!files.contains_key("app.log"));
    assert!(!files.contains_key("logs.json"));
    assert!(!files.contains_key("session.json"));
    assert!(!files.contains_key("review.json"));
    assert_eq!(
        files.get("screenshots/02-tras-clic.png").expect("PNG"),
        &original["screenshots/02-tras-clic.png"]
    );

    let report = String::from_utf8(files["BUG_REPORT.md"].clone()).expect("utf8");
    assert!(report.contains("Esperado v2"));
    assert!(report.contains("Observado v2"));
    assert!(report.contains("clic sintético sin efecto"));
    assert!(!report.contains("Esperado v1"));
    assert!(!report.contains(LOG_SECRET_MARKER));

    verify_manifest_and_zip(&result, &files);
    assert_no_host_paths(
        &files,
        &[
            root.to_string_lossy().into_owned(),
            destination.to_string_lossy().into_owned(),
        ],
    );

    // Los originales y review.json permanecen intactos.
    let after = read_tree(&root);
    assert_eq!(after["session.json"], original["session.json"]);
    assert_eq!(after["session.md"], original["session.md"]);
    assert_eq!(after["app.log"], original["app.log"]);
    assert_eq!(after["logs.json"], original["logs.json"]);
    assert_eq!(
        after["screenshots/01-inicial.png"],
        original["screenshots/01-inicial.png"]
    );
    assert_eq!(
        after["screenshots/02-tras-clic.png"],
        original["screenshots/02-tras-clic.png"]
    );
    let review_value: Value =
        serde_json::from_slice(&after["review.json"]).expect("review.json válido");
    assert_eq!(review_value["expected"], "Esperado v2");

    // Sin sobrescritura: un segundo intento falla y no altera nada.
    let zip_before = fs::read(&result.zip_path).expect("ZIP previo");
    let package_before = read_tree(Path::new(&result.package_dir));
    let overwrite_error =
        export_incident_for_tokens(&review_manager, &incident_manager, &bundle_token, &valid)
            .expect_err("no debe sobrescribir");
    assert_eq!(overwrite_error, "output_already_exists");
    assert_eq!(fs::read(&result.zip_path).expect("ZIP intacto"), zip_before);
    assert_eq!(read_tree(Path::new(&result.package_dir)), package_before);
}

#[test]
fn exports_v03_and_rejects_invalid_tokens_selection_and_unsafe_destinations() {
    let temp = TempRoot::new("v03-errors");
    let root = v03_bundle(&temp.path, "bundle-v03");
    let review_manager = ReviewManager::default();
    let opened = insert_bundle_for_test(&review_manager, &root).expect("abrir v0.3");
    assert_eq!(opened.contract_version, "0.3");
    let bundle_token = opened.token;
    let incident_manager = IncidentManager::default();
    let destination = temp.path.join("destino-v03");
    fs::create_dir_all(&destination).expect("crear destino");
    let selection = incident_manager
        .register_destination(&destination)
        .expect("registrar destino");

    let valid = submission(
        V03_SESSION_ID,
        &selection.destination_id,
        &["captura-02"],
        None,
    );
    let result =
        export_incident_for_tokens(&review_manager, &incident_manager, &bundle_token, &valid)
            .expect("exportar v0.3");
    assert_eq!(result.contract_version, "0.3");
    assert_eq!(result.session_id, V03_SESSION_ID);
    assert_eq!(result.selected_screenshots.len(), 1);
    let files = read_tree(Path::new(&result.package_dir));
    assert!(files.contains_key("screenshots/02-tras-clic.png"));
    assert!(!files.contains_key("screenshots/01-inicial.png"));
    assert!(!files.contains_key("app.log"));
    assert!(!files.contains_key("logs.json"));
    verify_manifest_and_zip(&result, &files);
    assert_no_host_paths(
        &files,
        &[
            root.to_string_lossy().into_owned(),
            destination.to_string_lossy().into_owned(),
        ],
    );

    let second_destination = temp.path.join("destino-errores");
    fs::create_dir_all(&second_destination).expect("crear segundo destino");
    let second = incident_manager
        .register_destination(&second_destination)
        .expect("registrar segundo destino");

    let missing_destination = submission(
        V03_SESSION_ID,
        "incident-destination-inexistente",
        &["captura-01"],
        None,
    );
    assert_eq!(
        export_incident_for_tokens(
            &review_manager,
            &incident_manager,
            &bundle_token,
            &missing_destination
        )
        .expect_err("token destino inválido"),
        "invalid_output_parent"
    );
    let missing_bundle = submission(
        V03_SESSION_ID,
        &second.destination_id,
        &["captura-01"],
        None,
    );
    assert_eq!(
        export_incident_for_tokens(
            &review_manager,
            &incident_manager,
            "token-inexistente",
            &missing_bundle
        )
        .expect_err("token bundle inválido"),
        "invalid_source_root"
    );
    let wrong_session = submission(
        V02_SESSION_ID,
        &second.destination_id,
        &["captura-01"],
        None,
    );
    assert_eq!(
        export_incident_for_tokens(
            &review_manager,
            &incident_manager,
            &bundle_token,
            &wrong_session
        )
        .expect_err("sesión distinta"),
        "review_session_mismatch"
    );
    for (selected, expected_code) in [
        (vec!["../session.json"], "unknown_selected_screenshot"),
        (vec!["no-existe"], "unknown_selected_screenshot"),
        (
            vec!["captura-01", "captura-01"],
            "duplicate_selected_screenshot",
        ),
    ] {
        let bad = submission(V03_SESSION_ID, &second.destination_id, &selected, None);
        let error =
            export_incident_for_tokens(&review_manager, &incident_manager, &bundle_token, &bad)
                .expect_err("selección inválida");
        assert_eq!(error, expected_code);
    }

    let inside = root.join("salida-dentro");
    fs::create_dir_all(&inside).expect("crear destino dentro del origen");
    let inside_selection = incident_manager
        .register_destination(&inside)
        .expect("registrar destino dentro");
    let inside_submission = submission(
        V03_SESSION_ID,
        &inside_selection.destination_id,
        &["captura-01"],
        None,
    );
    assert_eq!(
        export_incident_for_tokens(
            &review_manager,
            &incident_manager,
            &bundle_token,
            &inside_submission
        )
        .expect_err("destino dentro del origen"),
        "output_inside_source"
    );

    let not_directory = temp.path.join("archivo.txt");
    fs::write(&not_directory, b"no es carpeta").expect("archivo sintético");
    assert_eq!(
        incident_manager
            .register_destination(&not_directory)
            .expect_err("archivo rechazado"),
        "invalid_output_parent"
    );
    assert_eq!(
        incident_manager
            .register_destination(&temp.path.join("no-existe"))
            .expect_err("carpeta inexistente rechazada"),
        "invalid_output_parent"
    );

    let entries_after: Vec<_> = fs::read_dir(&second_destination)
        .expect("listar segundo destino")
        .collect();
    assert!(
        entries_after.is_empty(),
        "los intentos fallidos no deben dejar salidas parciales"
    );
    assert!(!inside
        .join(format!("trace-incident-{V03_SESSION_ID}"))
        .exists());
}

#[test]
fn rejects_stale_or_unpersisted_review_and_supports_empty_selection_without_logs() {
    let temp = TempRoot::new("review-rules");
    let root = v02_bundle(&temp.path, "bundle-review");
    let persisted = write_review_json(
        &root,
        V02_SESSION_ID,
        "Esperado persistido",
        "Observado persistido",
        &[],
    );
    let review_manager = ReviewManager::default();
    let opened = insert_bundle_for_test(&review_manager, &root).expect("abrir bundle");
    let bundle_token = opened.token;
    let destination = temp.path.join("destino-review");
    fs::create_dir_all(&destination).expect("crear destino");
    let incident_manager = IncidentManager::default();
    let selection = incident_manager
        .register_destination(&destination)
        .expect("registrar destino");

    let missing_review = submission(
        V02_SESSION_ID,
        &selection.destination_id,
        &["captura-01"],
        None,
    );
    assert_eq!(
        export_incident_for_tokens(
            &review_manager,
            &incident_manager,
            &bundle_token,
            &missing_review
        )
        .expect_err("revisión persistida ausente en envío"),
        "review_session_digest_mismatch"
    );

    let different_review =
        review_draft(V02_SESSION_ID, "Otro esperado", "Observado persistido", &[]);
    let mismatch = submission(
        V02_SESSION_ID,
        &selection.destination_id,
        &["captura-01"],
        Some(different_review),
    );
    assert_eq!(
        export_incident_for_tokens(&review_manager, &incident_manager, &bundle_token, &mismatch)
            .expect_err("revisión distinta de la persistida"),
        "review_session_digest_mismatch"
    );
    assert!(fs::read_dir(&destination)
        .expect("leer destino")
        .next()
        .is_none());

    // Paquete sin review.json: una revisión enviada sin persistir se rechaza;
    // la selección vacía sin revisión sí exporta un paquete sin PNG ni logs.
    let fresh_root = v02_bundle(&temp.path, "bundle-sin-review");
    let fresh_opened = insert_bundle_for_test(&review_manager, &fresh_root).expect("abrir fresco");
    let fresh_token = fresh_opened.token;
    let unpersisted = submission(
        V02_SESSION_ID,
        &selection.destination_id,
        &[],
        Some(persisted),
    );
    assert_eq!(
        export_incident_for_tokens(
            &review_manager,
            &incident_manager,
            &fresh_token,
            &unpersisted
        )
        .expect_err("revisión no persistida"),
        "review_session_digest_mismatch"
    );

    let empty = submission(V02_SESSION_ID, &selection.destination_id, &[], None);
    let result =
        export_incident_for_tokens(&review_manager, &incident_manager, &fresh_token, &empty)
            .expect("exportar sin PNG ni review");
    assert!(result.selected_screenshots.is_empty());
    let files = read_tree(Path::new(&result.package_dir));
    let expected: Vec<&str> = vec![
        "AGENT_INSTRUCTIONS.md",
        "BUG_REPORT.md",
        "REPRODUCTION.md",
        "manifest.json",
        "steps.json",
    ];
    assert_eq!(
        files.keys().map(String::as_str).collect::<Vec<_>>(),
        expected
    );
    verify_manifest_and_zip(&result, &files);
    assert_no_host_paths(
        &files,
        &[
            root.to_string_lossy().into_owned(),
            destination.to_string_lossy().into_owned(),
        ],
    );

    // Si session.json cambia tras abrir el paquete, el token queda obsoleto.
    let changed_root = v02_bundle(&temp.path, "bundle-cambiado");
    let changed_opened =
        insert_bundle_for_test(&review_manager, &changed_root).expect("abrir cambiable");
    let changed_token = changed_opened.token;
    let mut session_value: Value =
        serde_json::from_slice(&fs::read(changed_root.join("session.json")).expect("leer session"))
            .expect("json");
    session_value["title"] = json!("Título cambiado tras abrir");
    fs::write(changed_root.join("session.json"), session_value.to_string())
        .expect("cambiar session.json");
    let changed_destination = temp.path.join("destino-cambiado");
    fs::create_dir_all(&changed_destination).expect("crear destino");
    let changed_selection = incident_manager
        .register_destination(&changed_destination)
        .expect("registrar destino");
    let changed = submission(V02_SESSION_ID, &changed_selection.destination_id, &[], None);
    assert_eq!(
        export_incident_for_tokens(&review_manager, &incident_manager, &changed_token, &changed)
            .expect_err("sesión cambiada"),
        "review_session_digest_mismatch"
    );
    assert!(fs::read_dir(&changed_destination)
        .expect("leer destino")
        .next()
        .is_none());
}

#[test]
fn accepts_frontend_submission_shape_and_rejects_extra_path_fields() {
    let payload = json!({
        "sessionId": V02_SESSION_ID,
        "destinationId": "destino-opaco-sintetico",
        "request": {
            "selected_screenshots": ["captura-01", "captura-02"],
            "selected_log_entries": ["entry-10-aaaaaaaaaaaaaaaa"]
        },
        "review": {
            "sessionId": V02_SESSION_ID,
            "expected": "Esperado sintético",
            "observed": "Observado sintético",
            "bugMarkers": [
                { "eventIndex": 2, "atMs": 1_250, "note": "nota sintética" }
            ]
        }
    });
    let parsed: IncidentExportSubmission =
        serde_json::from_value(payload.clone()).expect("forma camelCase del frontend");
    assert_eq!(parsed.session_id, V02_SESSION_ID);
    assert_eq!(parsed.destination_id, "destino-opaco-sintetico");
    assert_eq!(
        parsed.request.selected_screenshots,
        vec!["captura-01".to_owned(), "captura-02".to_owned()]
    );
    assert_eq!(
        parsed.request.selected_log_entries,
        vec!["entry-10-aaaaaaaaaaaaaaaa".to_owned()]
    );
    let mut without_log_selection = payload.clone();
    without_log_selection["request"] = json!({
        "selected_screenshots": ["captura-01"]
    });
    let legacy: IncidentExportSubmission =
        serde_json::from_value(without_log_selection).expect("forma sin logs compatible");
    assert!(legacy.request.selected_log_entries.is_empty());
    assert!(legacy.request.privacy_regions.is_empty());

    let with_privacy = json!({
        "sessionId": V02_SESSION_ID,
        "destinationId": "destino-opaco-sintetico",
        "request": {
            "selected_screenshots": ["captura-01"],
            "selected_log_entries": [],
            "privacy_regions": [{
                "screenshot_id": "captura-01",
                "regions": [{ "x": 1, "y": 1, "width": 2, "height": 2 }]
            }]
        },
        "review": null
    });
    let parsed_privacy: IncidentExportSubmission =
        serde_json::from_value(with_privacy).expect("forma con regiones sensibles");
    assert_eq!(parsed_privacy.request.privacy_regions.len(), 1);
    assert_eq!(
        parsed_privacy.request.privacy_regions[0].screenshot_id,
        "captura-01"
    );
    assert_eq!(
        parsed_privacy.request.privacy_regions[0].regions[0],
        PrivacyRegionPayload {
            x: 1,
            y: 1,
            width: 2,
            height: 2,
        }
    );
    let review = parsed.review.expect("revisión deserializada");
    assert_eq!(review.expected, "Esperado sintético");
    assert_eq!(review.bug_markers.len(), 1);
    assert_eq!(review.bug_markers[0].note, "nota sintética");

    let mut with_destination_path = payload.clone();
    with_destination_path["destinationPath"] = json!("C:\\ruta\\arbitraria");
    assert!(serde_json::from_value::<IncidentExportSubmission>(with_destination_path).is_err());

    let mut with_request_path = payload.clone();
    with_request_path["request"]["path"] = json!("screenshots/01-inicial.png");
    assert!(serde_json::from_value::<IncidentExportSubmission>(with_request_path).is_err());

    let mut with_logs_path = payload.clone();
    with_logs_path["request"]["logs_path"] = json!("C:\\privado\\app.log");
    assert!(serde_json::from_value::<IncidentExportSubmission>(with_logs_path).is_err());

    let mut with_review_extra = payload;
    with_review_extra["review"]["extra"] = json!(true);
    assert!(serde_json::from_value::<IncidentExportSubmission>(with_review_extra).is_err());
}

#[test]
fn destination_tokens_are_bounded_and_do_not_expose_paths() {
    let temp = TempRoot::new("destinations");
    let manager = IncidentManager::default();
    let destination = temp.path.join("carpeta-destino");
    fs::create_dir_all(&destination).expect("crear destino");

    let mut tokens = Vec::new();
    for _ in 0..17 {
        let selection = manager
            .register_destination(&destination)
            .expect("registrar destino");
        let text = serde_json::to_string(&selection).expect("serializar selección");
        assert!(!text.contains(&destination.to_string_lossy().to_string()));
        assert!(!text.contains("destinations"));
        assert!(!selection.destination_id.contains('/'));
        assert!(!selection.destination_id.contains('\\'));
        tokens.push(selection.destination_id);
    }
    assert_eq!(
        manager.destination_path(&tokens[0]).unwrap_err(),
        "invalid_output_parent"
    );
    assert!(manager.destination_path(&tokens[16]).is_ok());
    assert!(manager.destination_path("").is_err());
    assert!(manager.destination_path("token con espacios").is_err());
}

#[allow(clippy::too_many_arguments)]
fn attempt_export(
    temp: &TempRoot,
    review_manager: &ReviewManager,
    incident_manager: &IncidentManager,
    token: &str,
    session_id: &str,
    label: &str,
    screenshots: &[&str],
    log_entries: &[&str],
) -> (Result<IncidentExportView, String>, PathBuf) {
    let destination = temp.path.join(format!("destino-{label}"));
    fs::create_dir_all(&destination).expect("crear destino sintético");
    let selection = incident_manager
        .register_destination(&destination)
        .expect("registrar destino sintético");
    let submission = submission_with_logs(
        session_id,
        &selection.destination_id,
        screenshots,
        log_entries,
        None,
    );
    let result = export_incident_for_tokens(review_manager, incident_manager, token, &submission);
    (result, destination)
}

fn assert_rejected_export(
    temp: &TempRoot,
    review_manager: &ReviewManager,
    incident_manager: &IncidentManager,
    token: &str,
    label: &str,
    log_entries: &[&str],
    expected_code: &str,
) {
    let (result, destination) = attempt_export(
        temp,
        review_manager,
        incident_manager,
        token,
        V02_SESSION_ID,
        label,
        &[],
        log_entries,
    );
    let error = result.expect_err("la exportación debía fallar");
    assert_eq!(error, expected_code, "caso {label}");
    assert!(
        fs::read_dir(&destination)
            .expect("leer destino sintético")
            .next()
            .is_none(),
        "sin salidas parciales en {label}"
    );
    assert!(
        !error.contains(&temp.path.to_string_lossy().to_string()),
        "el error de {label} no debe incluir rutas"
    );
}

#[test]
fn exports_partially_selected_saved_logs_to_package_and_zip_without_raw_logs() {
    let temp = TempRoot::new("logs-partial");
    let root = v02_bundle(&temp.path, "bundle-logs-parcial");
    write_valid_saved_logs(&root, V02_SESSION_ID, synthetic_saved_log_entries());
    fs::write(
        root.join("app.log"),
        format!("LINEA_CRUDA_NO_EXPORTAR {LOG_SECRET_MARKER}\n"),
    )
    .expect("escribir log original sintético");
    let logs_before = fs::read(root.join("logs.json")).expect("leer logs.json sintético");

    let review_manager = ReviewManager::default();
    let opened = insert_bundle_for_test(&review_manager, &root).expect("abrir bundle");
    let incident_manager = IncidentManager::default();
    let (result, destination) = attempt_export(
        &temp,
        &review_manager,
        &incident_manager,
        &opened.token,
        V02_SESSION_ID,
        "logs-parcial",
        &["captura-01"],
        &["entry-12-cccccccccccccccc"],
    );
    let result = result.expect("exportar selección parcial de logs");

    assert_eq!(result.selected_screenshots.len(), 1);
    assert_eq!(result.selected_log_entries.len(), 1);
    let exported = &result.selected_log_entries[0];
    assert_eq!(exported.entry_id, "entry-12-cccccccccccccccc");
    assert_eq!(exported.at_ms, 2_500);
    assert_eq!(exported.timestamp_utc, "2026-12-24T10:15:32.500Z");
    assert_eq!(exported.level, "warning");
    assert_eq!(exported.source_id, "source-01");
    assert_eq!(exported.correlated_evidence_count, 1);
    let result_json = serde_json::to_value(&result).expect("serializar resultado");
    let mut log_keys: Vec<&str> = result_json["selected_log_entries"][0]
        .as_object()
        .expect("objeto de entrada de log")
        .keys()
        .map(String::as_str)
        .collect();
    log_keys.sort();
    assert_eq!(
        log_keys,
        vec![
            "at_ms",
            "correlated_evidence_count",
            "entry_id",
            "level",
            "source_id",
            "timestamp_utc",
        ]
    );

    let files = read_tree(Path::new(&result.package_dir));
    for required in [
        "filtered-logs.json",
        "LOG_REFERENCES.md",
        "BUG_REPORT.md",
        "manifest.json",
    ] {
        assert!(files.contains_key(required), "falta {required}");
    }
    assert!(!files.contains_key("logs.json"));
    assert!(!files.contains_key("app.log"));
    assert!(!files.contains_key("session.json"));
    assert!(!files.contains_key("review.json"));

    let filtered_text = String::from_utf8(files["filtered-logs.json"].clone()).expect("utf8");
    let filtered: Value = serde_json::from_str(&filtered_text).expect("JSON filtrado válido");
    assert_eq!(filtered["selection"]["selected_count"], 1);
    assert_eq!(filtered["entries"].as_array().expect("entradas").len(), 1);
    assert_eq!(
        filtered["entries"][0]["entry_id"],
        "entry-12-cccccccccccccccc"
    );
    assert!(!filtered_text.contains("entry-10-aaaaaaaaaaaaaaaa"));
    assert!(!filtered_text.contains("entry-11-bbbbbbbbbbbbbbbb"));
    assert!(!filtered_text.contains("ENTRADA_NO_SELECCIONADA_SENTINEL"));
    assert!(!filtered_text.contains("LINEA_CRUDA_NO_EXPORTAR"));

    let references = String::from_utf8(files["LOG_REFERENCES.md"].clone()).expect("utf8 markdown");
    assert!(references.contains("entry-12-cccccccccccccccc"));
    assert!(!references.contains("entry-10-aaaaaaaaaaaaaaaa"));
    assert!(!references.contains("ENTRADA_NO_SELECCIONADA_SENTINEL"));

    verify_manifest_and_zip(&result, &files);
    assert_no_host_paths(
        &files,
        &[
            root.to_string_lossy().into_owned(),
            destination.to_string_lossy().into_owned(),
            "ENTRADA_NO_SELECCIONADA_SENTINEL".to_owned(),
            "LINEA_CRUDA_NO_EXPORTAR".to_owned(),
        ],
    );
    assert_eq!(
        fs::read(root.join("logs.json")).expect("logs.json intacto"),
        logs_before
    );
}

#[test]
fn revalidates_replaced_logs_token_and_session_with_static_errors() {
    let temp = TempRoot::new("logs-replacement");
    let root = v02_bundle(&temp.path, "bundle-logs-reemplazo");
    write_valid_saved_logs(&root, V02_SESSION_ID, synthetic_saved_log_entries());
    let session_sha = sha256_hex(&fs::read(root.join("session.json")).expect("session.json"));

    let review_manager = ReviewManager::default();
    let opened = insert_bundle_for_test(&review_manager, &root).expect("abrir bundle");
    let incident_manager = IncidentManager::default();

    let (first, _) = attempt_export(
        &temp,
        &review_manager,
        &incident_manager,
        &opened.token,
        V02_SESSION_ID,
        "inicial",
        &[],
        &["entry-10-aaaaaaaaaaaaaaaa"],
    );
    let first = first.expect("exportar selección guardada inicial");
    assert_eq!(first.selected_log_entries.len(), 1);
    assert_eq!(
        first.selected_log_entries[0].entry_id,
        "entry-10-aaaaaaaaaaaaaaaa"
    );

    let replacement_entries = vec![
        saved_log_entry(
            "entry-20-dddddddddddddddd",
            0,
            "2026-12-24T10:15:30.000Z",
            "info",
            "INFO",
            "source-01",
            "ENTRADA_REEMPLAZADA_NO_ELEGIDA",
            vec![],
        ),
        saved_log_entry(
            "entry-21-eeeeeeeeeeeeeeee",
            1_250,
            "2026-12-24T10:15:31.250Z",
            "error",
            "ERROR",
            "source-02",
            "Entrada reemplazada veintiuno seleccionada",
            vec![],
        ),
    ];
    write_valid_saved_logs(&root, V02_SESSION_ID, replacement_entries.clone());

    // La selección anterior ya no existe tras reemplazar logs.json.
    assert_rejected_export(
        &temp,
        &review_manager,
        &incident_manager,
        &opened.token,
        "obsoleta",
        &["entry-10-aaaaaaaaaaaaaaaa"],
        "unknown_selected_log_entry",
    );

    let (replaced, replacement_destination) = attempt_export(
        &temp,
        &review_manager,
        &incident_manager,
        &opened.token,
        V02_SESSION_ID,
        "reemplazo",
        &[],
        &["entry-21-eeeeeeeeeeeeeeee"],
    );
    let replaced = replaced.expect("exportar selección tras reemplazo");
    assert_eq!(replaced.selected_log_entries.len(), 1);
    assert_eq!(
        replaced.selected_log_entries[0].entry_id,
        "entry-21-eeeeeeeeeeeeeeee"
    );
    let replaced_files = read_tree(Path::new(&replaced.package_dir));
    let replaced_filtered =
        String::from_utf8(replaced_files["filtered-logs.json"].clone()).expect("utf8");
    assert!(replaced_filtered.contains("entry-21-eeeeeeeeeeeeeeee"));
    assert!(replaced_filtered.contains("Entrada reemplazada veintiuno seleccionada"));
    assert!(!replaced_filtered.contains("entry-20-dddddddddddddddd"));
    assert!(!replaced_filtered.contains("ENTRADA_REEMPLAZADA_NO_ELEGIDA"));
    assert!(!replaced_filtered.contains("entry-10-aaaaaaaaaaaaaaaa"));
    assert!(!replaced_files.contains_key("logs.json"));
    verify_manifest_and_zip(&replaced, &replaced_files);
    assert_no_host_paths(
        &replaced_files,
        &[
            root.to_string_lossy().into_owned(),
            replacement_destination.to_string_lossy().into_owned(),
            "ENTRADA_REEMPLAZADA_NO_ELEGIDA".to_owned(),
        ],
    );

    // Errores de selección y contenido de logs: siempre estáticos y sin salida parcial.
    assert_rejected_export(
        &temp,
        &review_manager,
        &incident_manager,
        &opened.token,
        "duplicada",
        &["entry-20-dddddddddddddddd", "entry-20-dddddddddddddddd"],
        "duplicate_selected_log_entry",
    );
    assert_rejected_export(
        &temp,
        &review_manager,
        &incident_manager,
        &opened.token,
        "id-invalido",
        &["../session.json"],
        "invalid_selected_log_entry",
    );
    assert_rejected_export(
        &temp,
        &review_manager,
        &incident_manager,
        &opened.token,
        "desconocida",
        &["entry-99-zzzzzzzzzzzzzzzz"],
        "unknown_selected_log_entry",
    );
    let too_many: Vec<&str> = (0..=10_000).map(|_| "entry-20-dddddddddddddddd").collect();
    assert_rejected_export(
        &temp,
        &review_manager,
        &incident_manager,
        &opened.token,
        "demasiadas",
        &too_many,
        "too_many_selected_log_entries",
    );

    fs::write(root.join("logs.json"), b"{ roto").expect("corromper logs.json");
    assert_rejected_export(
        &temp,
        &review_manager,
        &incident_manager,
        &opened.token,
        "json-invalido",
        &["entry-20-dddddddddddddddd"],
        "invalid_saved_logs_json",
    );

    write_saved_logs_json(
        &root,
        V02_SESSION_ID,
        &session_sha,
        "2",
        saved_logs_policy(),
        replacement_entries.clone(),
    );
    assert_rejected_export(
        &temp,
        &review_manager,
        &incident_manager,
        &opened.token,
        "version",
        &["entry-20-dddddddddddddddd"],
        "unsupported_saved_logs_version",
    );

    write_saved_logs_json(
        &root,
        V03_SESSION_ID,
        &session_sha,
        "1",
        saved_logs_policy(),
        replacement_entries.clone(),
    );
    assert_rejected_export(
        &temp,
        &review_manager,
        &incident_manager,
        &opened.token,
        "sesion-logs",
        &["entry-20-dddddddddddddddd"],
        "saved_logs_session_mismatch",
    );

    write_saved_logs_json(
        &root,
        V02_SESSION_ID,
        &"0".repeat(64),
        "1",
        saved_logs_policy(),
        replacement_entries.clone(),
    );
    assert_rejected_export(
        &temp,
        &review_manager,
        &incident_manager,
        &opened.token,
        "hash-logs",
        &["entry-20-dddddddddddddddd"],
        "saved_logs_session_digest_mismatch",
    );

    let mut invalid_policy = saved_logs_policy();
    invalid_policy["limits"]["max_message_chars"] = json!(0);
    write_saved_logs_json(
        &root,
        V02_SESSION_ID,
        &session_sha,
        "1",
        invalid_policy,
        replacement_entries.clone(),
    );
    assert_rejected_export(
        &temp,
        &review_manager,
        &incident_manager,
        &opened.token,
        "politica",
        &["entry-20-dddddddddddddddd"],
        "invalid_saved_logs",
    );

    fs::remove_file(root.join("logs.json")).expect("retirar logs.json");
    assert_rejected_export(
        &temp,
        &review_manager,
        &incident_manager,
        &opened.token,
        "ausente",
        &["entry-20-dddddddddddddddd"],
        "source_file_missing",
    );

    // Restaurar logs válidos para comprobar token y sesión.
    write_valid_saved_logs(&root, V02_SESSION_ID, replacement_entries);
    assert_rejected_export(
        &temp,
        &review_manager,
        &incident_manager,
        "token-inexistente",
        "token",
        &["entry-20-dddddddddddddddd"],
        "invalid_source_root",
    );
    let (wrong_session, wrong_session_destination) = attempt_export(
        &temp,
        &review_manager,
        &incident_manager,
        &opened.token,
        V03_SESSION_ID,
        "sesion-ajena",
        &[],
        &["entry-20-dddddddddddddddd"],
    );
    assert_eq!(
        wrong_session.expect_err("sesión ajena rechazada"),
        "review_session_mismatch"
    );
    assert!(fs::read_dir(&wrong_session_destination)
        .expect("leer destino")
        .next()
        .is_none());

    // Cambiar session.json después de abrir invalida el token aunque los logs sean válidos.
    let mut session_value: Value =
        serde_json::from_slice(&fs::read(root.join("session.json")).expect("session.json"))
            .expect("json");
    session_value["title"] = json!("Título cambiado después de abrir");
    fs::write(
        root.join("session.json"),
        serde_json::to_vec(&session_value).expect("serializar sesión"),
    )
    .expect("modificar session.json");
    assert_rejected_export(
        &temp,
        &review_manager,
        &incident_manager,
        &opened.token,
        "sesion-cambiada",
        &["entry-20-dddddddddddddddd"],
        "review_session_digest_mismatch",
    );
}

#[test]
fn joint_logs_backend_saved_entries_export_through_incident_bridge() {
    let temp = TempRoot::new("logs-joint");
    let root = v02_bundle(&temp.path, "bundle-logs-conjunto");
    let source_log = temp.path.join("aplicacion-sintetica.log");
    fs::write(
        &source_log,
        concat!(
            "2026-12-24T10:15:30.000Z INFO inicio password=SECRETO_CONJUNTO_NO_EXPORTAR\n",
            "2026-12-24T10:15:31.250Z ERROR ENTRADA_NO_ELEGIDA_CONJUNTA\n",
        ),
    )
    .expect("escribir log sintético");

    let review_manager = ReviewManager::default();
    let opened = insert_bundle_for_test(&review_manager, &root).expect("abrir bundle");
    let token = opened.token.clone();
    let logs_manager = LogsManager::default();
    let selection = install_selection_blocking(
        &review_manager,
        &logs_manager,
        &token,
        V02_SESSION_ID,
        vec![source_log],
    )
    .expect("selección de fuente de log");
    let preview = preview_application_logs_blocking(
        &review_manager,
        &logs_manager,
        &token,
        PreviewApplicationLogsRequest {
            session_id: V02_SESSION_ID.to_owned(),
            selection_id: selection.selection_id,
            minimum_level: trace_logs::LogLevel::Info,
            proximity_window_ms: None,
            limits: None,
        },
    )
    .expect("vista previa de log");
    assert_eq!(preview.preview.entries.len(), 2);
    let saved = save_application_log_entries_blocking(
        &review_manager,
        &logs_manager,
        &token,
        SaveApplicationLogsRequest {
            session_id: V02_SESSION_ID.to_owned(),
            preview_id: preview.preview_id,
            entry_ids: preview
                .preview
                .entries
                .iter()
                .map(|entry| entry.entry_id.clone())
                .collect(),
        },
    )
    .expect("guardar entradas de log");
    assert_eq!(saved.entries.len(), 2);
    assert!(root.join("logs.json").is_file());

    let chosen = saved
        .entries
        .iter()
        .find(|entry| entry.message.contains("[REDACTADO]"))
        .expect("entrada saneada con marcador")
        .entry_id
        .clone();
    let non_chosen = saved
        .entries
        .iter()
        .find(|entry| entry.entry_id != chosen)
        .expect("entrada no elegida")
        .entry_id
        .clone();

    let incident_manager = IncidentManager::default();
    let (result, destination) = attempt_export(
        &temp,
        &review_manager,
        &incident_manager,
        &token,
        V02_SESSION_ID,
        "conjunto",
        &[],
        &[chosen.as_str()],
    );
    let result = result.expect("exportar entrada guardada conjunta");
    assert_eq!(result.selected_log_entries.len(), 1);
    assert_eq!(result.selected_log_entries[0].entry_id, chosen);
    let files = read_tree(Path::new(&result.package_dir));
    assert!(!files.contains_key("logs.json"));
    let filtered_text = String::from_utf8(files["filtered-logs.json"].clone()).expect("utf8");
    let references = String::from_utf8(files["LOG_REFERENCES.md"].clone()).expect("utf8");
    assert!(filtered_text.contains(&chosen));
    assert!(!filtered_text.contains(&non_chosen));
    assert!(!filtered_text.contains("SECRETO_CONJUNTO_NO_EXPORTAR"));
    assert!(!filtered_text.contains("ENTRADA_NO_ELEGIDA_CONJUNTA"));
    assert!(filtered_text.contains("[REDACTADO]"));
    assert!(!references.contains(&non_chosen));
    assert!(!references.contains("ENTRADA_NO_ELEGIDA_CONJUNTA"));
    assert!(!references.contains("SECRETO_CONJUNTO_NO_EXPORTAR"));
    verify_manifest_and_zip(&result, &files);
    assert_no_host_paths(
        &files,
        &[
            root.to_string_lossy().into_owned(),
            destination.to_string_lossy().into_owned(),
            "SECRETO_CONJUNTO_NO_EXPORTAR".to_owned(),
            "ENTRADA_NO_ELEGIDA_CONJUNTA".to_owned(),
        ],
    );

    // Reemplazar logs.json desde el backend de logs invalida la selección anterior.
    let second_source = temp.path.join("segundo-sintetico.log");
    fs::write(
        &second_source,
        "2026-12-24T10:15:32.500Z WARN Segunda seleccion guardada\n",
    )
    .expect("escribir segundo log sintético");
    let selection2 = install_selection_blocking(
        &review_manager,
        &logs_manager,
        &token,
        V02_SESSION_ID,
        vec![second_source],
    )
    .expect("segunda selección");
    let preview2 = preview_application_logs_blocking(
        &review_manager,
        &logs_manager,
        &token,
        PreviewApplicationLogsRequest {
            session_id: V02_SESSION_ID.to_owned(),
            selection_id: selection2.selection_id,
            minimum_level: trace_logs::LogLevel::Info,
            proximity_window_ms: None,
            limits: None,
        },
    )
    .expect("segunda vista previa");
    let saved2 = save_application_log_entries_blocking(
        &review_manager,
        &logs_manager,
        &token,
        SaveApplicationLogsRequest {
            session_id: V02_SESSION_ID.to_owned(),
            preview_id: preview2.preview_id,
            entry_ids: vec![preview2.preview.entries[0].entry_id.clone()],
        },
    )
    .expect("reemplazar logs.json");
    assert_eq!(saved2.entries.len(), 1);
    let new_entry_id = saved2.entries[0].entry_id.clone();
    assert_ne!(new_entry_id, chosen);

    let (stale, stale_destination) = attempt_export(
        &temp,
        &review_manager,
        &incident_manager,
        &token,
        V02_SESSION_ID,
        "conjunto-obsoleta",
        &[],
        &[chosen.as_str()],
    );
    assert_eq!(
        stale.expect_err("selección previa obsoleta"),
        "unknown_selected_log_entry"
    );
    assert!(fs::read_dir(&stale_destination)
        .expect("leer destino")
        .next()
        .is_none());

    let (fresh, _) = attempt_export(
        &temp,
        &review_manager,
        &incident_manager,
        &token,
        V02_SESSION_ID,
        "conjunto-reemplazo",
        &[],
        &[new_entry_id.as_str()],
    );
    let fresh = fresh.expect("exportar nueva selección conjunta");
    assert_eq!(fresh.selected_log_entries.len(), 1);
    assert_eq!(fresh.selected_log_entries[0].entry_id, new_entry_id);
    let fresh_files = read_tree(Path::new(&fresh.package_dir));
    let fresh_filtered =
        String::from_utf8(fresh_files["filtered-logs.json"].clone()).expect("utf8");
    assert!(fresh_filtered.contains(&new_entry_id));
    assert!(!fresh_filtered.contains(&chosen));
    assert!(fresh_filtered.contains("Segunda seleccion guardada"));
    assert!(!fresh_files.contains_key("logs.json"));
}

#[test]
fn privacy_regions_export_derivative_and_block_on_privacy_error() {
    let temp = TempRoot::new("privacy-bridge");
    let root = v02_bundle(&temp.path, "bundle-privacy");
    let original = read_tree(&root);
    let review_manager = ReviewManager::default();
    let opened = insert_bundle_for_test(&review_manager, &root).expect("abrir v0.2");
    let bundle_token = opened.token;
    let destination = temp.path.join("destino-privacidad");
    fs::create_dir_all(&destination).expect("crear destino");
    let incident_manager = IncidentManager::default();
    let selection = incident_manager
        .register_destination(&destination)
        .expect("registrar destino");

    let mut redacted = submission(
        V02_SESSION_ID,
        &selection.destination_id,
        &["captura-01"],
        None,
    );
    redacted.request.privacy_regions = vec![ScreenshotPrivacyRegionsPayload {
        screenshot_id: "captura-01".to_owned(),
        regions: vec![PrivacyRegionPayload {
            x: 1,
            y: 1,
            width: 2,
            height: 2,
        }],
    }];
    let result =
        export_incident_for_tokens(&review_manager, &incident_manager, &bundle_token, &redacted)
            .expect("exportar con regiones sensibles");
    let files = read_tree(Path::new(&result.package_dir));
    let derivative = files
        .get("screenshots/01-inicial.png")
        .expect("derivado censurado en paquete");
    assert_ne!(derivative, &original["screenshots/01-inicial.png"]);
    let derivative_sha = sha256_hex(derivative);
    assert_eq!(result.selected_screenshots[0].sha256, derivative_sha);
    verify_manifest_and_zip(&result, &files);

    let manifest: Value = serde_json::from_slice(&files["manifest.json"]).expect("manifest.json");
    let entry = manifest["files"]
        .as_array()
        .unwrap()
        .iter()
        .find(|entry| entry["path"] == "screenshots/01-inicial.png")
        .unwrap();
    assert_eq!(entry["sha256"], derivative_sha);
    assert_eq!(entry["bytes"].as_u64(), Some(derivative.len() as u64));
    let steps: Value = serde_json::from_slice(&files["steps.json"]).expect("steps.json");
    assert_eq!(steps["selected_screenshots"][0]["sha256"], derivative_sha);
    assert_eq!(read_tree(&root), original, "originales intactos");

    let bad_destination = temp.path.join("destino-error-privacidad");
    fs::create_dir_all(&bad_destination).expect("crear destino de error");
    let bad_selection = incident_manager
        .register_destination(&bad_destination)
        .expect("registrar destino de error");
    let mut invalid = submission(
        V02_SESSION_ID,
        &bad_selection.destination_id,
        &["captura-01"],
        None,
    );
    invalid.request.privacy_regions = vec![ScreenshotPrivacyRegionsPayload {
        screenshot_id: "captura-01".to_owned(),
        regions: vec![PrivacyRegionPayload {
            x: 4,
            y: 0,
            width: 1,
            height: 1,
        }],
    }];
    let error =
        export_incident_for_tokens(&review_manager, &incident_manager, &bundle_token, &invalid)
            .expect_err("región inválida bloquea la exportación");
    assert_eq!(error, "privacy_redaction_failed");
    assert!(
        fs::read_dir(&bad_destination).unwrap().next().is_none(),
        "sin salida parcial ni fallback al original"
    );
    assert_eq!(read_tree(&root), original);
}
