use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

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
use trace_logs::{EvidenceEventKind, EvidenceMatchKind, LogLevel, OmissionReason};

use super::logic::{
    read_saved_logs_file, LOGS_FILE_NAME, MAX_SAVED_LOGS_BYTES, SAVED_LOGS_VERSION,
};
use super::{
    discard_application_log_preview_blocking, discard_log_source_selection_blocking,
    install_selection_blocking, open_saved_application_logs_blocking,
    preview_application_logs_blocking, save_application_log_entries_blocking, LogsError,
    LogsManager, PreviewApplicationLogsRequest, SaveApplicationLogsRequest,
};
use crate::review::{open_bundle_at, ReviewDraft, ReviewManager};

const SESSION_ID: &str = "TRACE-20261224-101530";
static TEMP_COUNTER: AtomicU64 = AtomicU64::new(0);

struct TempRoot {
    path: PathBuf,
}

impl TempRoot {
    fn new(label: &str) -> Self {
        let counter = TEMP_COUNTER.fetch_add(1, Ordering::Relaxed);
        let path = std::env::temp_dir().join(format!(
            "trace-log-backend-unit-{}-{}-{}-{counter}",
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
        sha256: Some(Sha256Digest::new(crate::capture::sha256_hex(png)).expect("sha sintético")),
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
        session_id: id(SESSION_ID),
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
        session_id: id(SESSION_ID),
        title: "Sesión manual · App sintética".to_owned(),
        captured_at: Timestamp::new("2026-12-24T10:15:30.000Z").expect("timestamp"),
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

fn v02_bundle(base: &Path) -> PathBuf {
    let png1 = png_bytes([255, 0, 0]);
    let png2 = png_bytes([0, 255, 0]);
    let session = base_v02(&png1, &png2);
    session.validate().expect("v0.2 sintética válida");
    let json = export_interaction_json(&session).expect("JSON v0.2");
    write_bundle(
        base,
        "TRACE-20261224-101530",
        &json,
        &[
            ("screenshots/01-inicial.png", &png1),
            ("screenshots/02-tras-clic.png", &png2),
        ],
    )
}

fn v03_bundle(base: &Path) -> PathBuf {
    let png1 = png_bytes([255, 0, 0]);
    let png2 = png_bytes([0, 255, 0]);
    let session = base_v03(&png1, &png2);
    session.validate().expect("v0.3 sintética válida");
    let json = export_uia_json(&session).expect("JSON v0.3");
    write_bundle(
        base,
        "TRACE-20261224-101530",
        &json,
        &[
            ("screenshots/01-inicial.png", &png1),
            ("screenshots/02-tras-clic.png", &png2),
        ],
    )
}

fn open_managers(root: &Path) -> (ReviewManager, LogsManager, String) {
    let review = ReviewManager::default();
    let token = review
        .insert(open_bundle_at(root).expect("abrir bundle"))
        .token;
    (review, LogsManager::default(), token)
}

fn request(selection_id: &str) -> PreviewApplicationLogsRequest {
    PreviewApplicationLogsRequest {
        session_id: SESSION_ID.to_owned(),
        selection_id: selection_id.to_owned(),
        minimum_level: LogLevel::Info,
        proximity_window_ms: None,
        limits: None,
    }
}

fn digest_file(path: &Path) -> String {
    crate::capture::sha256_hex(&fs::read(path).expect("leer archivo sintético"))
}

fn save_request(preview_id: &str, entry_ids: Vec<String>) -> SaveApplicationLogsRequest {
    SaveApplicationLogsRequest {
        session_id: SESSION_ID.to_owned(),
        preview_id: preview_id.to_owned(),
        entry_ids,
    }
}

fn write_log(path: &Path, lines: &str) {
    fs::write(path, lines).expect("escribir log sintético");
}

#[test]
fn v02_preview_uses_real_session_window_levels_and_sanitizes_without_paths() {
    let temp = TempRoot::new("v02-preview");
    let root = v02_bundle(&temp.path);
    let (review, logs, token) = open_managers(&root);
    let log_path = temp.path.join("app-sintetica.log");
    write_log(
        &log_path,
        concat!(
            "2026-12-24T10:15:29.999Z INFO antes de sesion\n",
            "2026-12-24T10:15:30.000Z INFO inicio exacto Authorization: Bearer synthetic-token-abc\n",
            "2026-12-24T10:15:30.400Z DEBUG debug fuera de nivel password=super-secreto-sintetico\n",
            "2026-12-24T12:15:31.250+02:00 FATAL fallo con offset equivalente ruta=C:\\ruta\\secreta\\archivo.txt\n",
            "2026-12-24T10:15:32.500Z WARN fin exacto\n",
            "2026-12-24T10:15:32.501Z ERROR despues de sesion\n",
            "2026-12-24T10:15:31.000 INFO sin zona horaria\n",
        ),
    );
    let selection =
        install_selection_blocking(&review, &logs, &token, SESSION_ID, vec![log_path.clone()])
            .expect("selección");
    assert_eq!(selection.count, 1);
    assert!(!selection
        .selection_id
        .contains(&temp.path.to_string_lossy().to_string()));

    let result =
        preview_application_logs_blocking(&review, &logs, &token, request(&selection.selection_id))
            .expect("vista previa v0.2");
    assert!(result.preview_id.starts_with("preview-"));
    let preview = &result.preview;
    assert_eq!(preview.session_id, SESSION_ID);
    assert_eq!(preview.session.started_at_utc, "2026-12-24T10:15:30Z");
    assert_eq!(preview.session.ended_at_utc, "2026-12-24T10:15:32.500Z");
    assert_eq!(preview.session.duration_ms, 2_500);
    assert_eq!(preview.entries.len(), 3);
    assert_eq!(
        preview
            .entries
            .iter()
            .map(|entry| entry.at_ms)
            .collect::<Vec<_>>(),
        vec![0, 1_250, 2_500]
    );
    for entry in &preview.entries {
        assert!(entry.entry_id.starts_with("entry-"));
        assert!(!entry.entry_id.starts_with("log-"));
    }
    assert_eq!(preview.entries[1].timestamp_utc, "2026-12-24T10:15:31.250Z");
    assert_eq!(preview.entries[1].timestamp_offset_minutes, 120);
    assert_eq!(preview.entries[1].original_level, "FATAL");
    assert!(preview.entries[1].anonymized);
    assert!(preview.entries[1].message.contains("[RUTA]"));
    let collapsed = preview
        .uncertainties
        .iter()
        .find(|item| {
            matches!(
                item.kind,
                trace_logs::UncertaintyKind::LevelCollapsed { .. }
            )
        })
        .expect("incertidumbre de nivel colapsado");
    assert_eq!(
        collapsed.entry_id.as_deref(),
        Some(preview.entries[1].entry_id.as_str())
    );
    assert!(!collapsed
        .entry_id
        .as_deref()
        .is_some_and(|value| value.starts_with("log-")));
    assert!(preview
        .omissions
        .by_reason
        .iter()
        .any(|item| item.reason == OmissionReason::BeforeSession));
    assert!(preview
        .omissions
        .by_reason
        .iter()
        .any(|item| item.reason == OmissionReason::AfterSession));
    assert!(preview
        .omissions
        .by_reason
        .iter()
        .any(|item| item.reason == OmissionReason::BelowMinimumLevel));
    assert!(preview
        .omissions
        .by_reason
        .iter()
        .any(|item| item.reason == OmissionReason::MissingTimezone));

    let start = &preview.entries[0];
    assert_eq!(start.correlated_evidence.len(), 2);
    assert!(start
        .correlated_evidence
        .iter()
        .any(|event| event.kind == EvidenceEventKind::Marker));
    assert!(start
        .correlated_evidence
        .iter()
        .any(|event| event.kind == EvidenceEventKind::Screenshot));
    let end = &preview.entries[2];
    assert_eq!(end.correlated_evidence.len(), 1);
    assert_eq!(end.correlated_evidence[0].kind, EvidenceEventKind::Marker);
    assert!(end.correlated_evidence[0].match_kind.is_none());
    assert!(preview.policy.proximity_window_ms.is_none());

    let json = serde_json::to_string(&result).expect("serializar vista");
    assert!(!json.contains("app-sintetica.log"));
    assert!(!json.contains(&temp.path.to_string_lossy().to_string()));
    assert!(!json.contains("synthetic-token-abc"));
    assert!(!json.contains("super-secreto-sintetico"));
    assert!(!json.contains("C:\\\\ruta\\\\secreta"));
    assert!(!json.contains("sin zona horaria"));

    let mut debug_request = request(&selection.selection_id);
    debug_request.minimum_level = LogLevel::Debug;
    let debug_preview = preview_application_logs_blocking(&review, &logs, &token, debug_request)
        .expect("vista previa debug");
    assert_eq!(debug_preview.preview.entries.len(), 4);
    assert!(debug_preview
        .preview
        .entries
        .iter()
        .any(|entry| entry.level == LogLevel::Debug && entry.at_ms == 400));
    let debug_json = serde_json::to_string(&debug_preview).expect("serializar debug");
    assert!(!debug_json.contains("super-secreto-sintetico"));
    assert!(!debug_json.contains("app-sintetica.log"));
}

#[test]
fn v03_preview_maps_uia_evidence_and_optional_proximity_is_opt_in() {
    let temp = TempRoot::new("v03-proximity");
    let root = v03_bundle(&temp.path);
    let (review, logs, token) = open_managers(&root);
    let log_path = temp.path.join("uia.jsonl");
    write_log(
        &log_path,
        concat!(
            r#"{"timestamp":"2026-12-24T10:15:31.250Z","level":"info","message":"clic exacto","campo_extra":"no debe salir"}"#,
            "\n",
            r#"{"timestamp":"2026-12-24T10:15:31.300Z","level":"warning","message":"observacion exacta"}"#,
            "\n",
            r#"{"timestamp":"2026-12-24T10:15:31.310Z","level":"error","message":"cerca de uia"}"#,
            "\n",
        ),
    );
    let selection =
        install_selection_blocking(&review, &logs, &token, SESSION_ID, vec![log_path.clone()])
            .expect("selección");
    let exact_only =
        preview_application_logs_blocking(&review, &logs, &token, request(&selection.selection_id))
            .expect("vista exacta");
    assert_eq!(exact_only.preview.entries.len(), 3);
    let near = exact_only
        .preview
        .entries
        .iter()
        .find(|entry| entry.at_ms == 1_310)
        .expect("entrada cercana");
    assert!(near.correlated_evidence.is_empty());
    assert!(exact_only.preview.policy.proximity_window_ms.is_none());
    let exact_json = serde_json::to_string(&exact_only).expect("json exacto");
    assert!(!exact_json.contains("proximity_window_ms"));
    assert!(!exact_json.contains("match_kind"));
    assert!(!exact_json.contains("delta_ms"));
    assert!(!exact_json.contains("campo_extra"));
    assert!(!exact_json.contains("no debe salir"));
    assert!(!exact_json.contains("uia.jsonl"));

    let mut with_proximity = request(&selection.selection_id);
    with_proximity.proximity_window_ms = Some(50);
    let prox = preview_application_logs_blocking(&review, &logs, &token, with_proximity)
        .expect("vista con proximidad");
    assert_eq!(prox.preview.policy.proximity_window_ms, Some(50));
    let exact_obs = prox
        .preview
        .entries
        .iter()
        .find(|entry| entry.at_ms == 1_300)
        .expect("observación exacta");
    assert_eq!(exact_obs.correlated_evidence.len(), 1);
    assert_eq!(
        exact_obs.correlated_evidence[0].kind,
        EvidenceEventKind::Uia
    );
    assert_eq!(
        exact_obs.correlated_evidence[0].match_kind,
        Some(EvidenceMatchKind::Exact)
    );
    assert_eq!(exact_obs.correlated_evidence[0].delta_ms, Some(0));
    let near = prox
        .preview
        .entries
        .iter()
        .find(|entry| entry.at_ms == 1_310)
        .expect("entrada cercana con proximidad");
    assert_eq!(near.correlated_evidence.len(), 1);
    assert_eq!(near.correlated_evidence[0].kind, EvidenceEventKind::Uia);
    assert_eq!(near.correlated_evidence[0].at_ms, 1_300);
    assert_eq!(near.correlated_evidence[0].delta_ms, Some(10));
    assert_eq!(
        near.correlated_evidence[0].match_kind,
        Some(EvidenceMatchKind::Proximity)
    );

    for (value, expected) in [
        (0, LogsError::MustBePositive),
        (2_001, LogsError::ExceedsHardMaximum { hard_max_ms: 2_000 }),
    ] {
        let mut invalid = request(&selection.selection_id);
        invalid.proximity_window_ms = Some(value);
        let error = preview_application_logs_blocking(&review, &logs, &token, invalid)
            .expect_err("proximidad inválida");
        assert_eq!(error, expected);
    }
    let mut invalid_limits = request(&selection.selection_id);
    invalid_limits.limits = Some(trace_logs::LogLimits {
        max_entries: 0,
        ..trace_logs::LogLimits::default()
    });
    let error = preview_application_logs_blocking(&review, &logs, &token, invalid_limits)
        .expect_err("límites inválidos");
    assert_eq!(
        error,
        LogsError::InvalidLimits {
            field: "max_entries"
        }
    );
}

#[test]
fn validates_session_token_and_invalidates_stale_selection_and_preview() {
    let temp = TempRoot::new("invalidation");
    let root = v02_bundle(&temp.path);
    let (review, logs, token) = open_managers(&root);
    let first_log = temp.path.join("primero.log");
    let second_log = temp.path.join("segundo.log");
    write_log(&first_log, "2026-12-24T10:15:30.000Z INFO primero\n");
    write_log(&second_log, "2026-12-24T10:15:32.500Z WARN segundo\n");

    let mut wrong_session = request("selection-inexistente");
    wrong_session.session_id = "TRACE-OTRA".to_owned();
    assert_eq!(
        preview_application_logs_blocking(&review, &logs, &token, wrong_session)
            .expect_err("sesión ajena"),
        LogsError::SessionMismatch
    );
    assert_eq!(
        preview_application_logs_blocking(
            &review,
            &logs,
            "token-inexistente",
            request("selection-inexistente"),
        )
        .expect_err("token ajeno"),
        LogsError::SessionNotFound
    );

    let first =
        install_selection_blocking(&review, &logs, &token, SESSION_ID, vec![first_log.clone()])
            .expect("primera selección");
    let first_preview =
        preview_application_logs_blocking(&review, &logs, &token, request(&first.selection_id))
            .expect("primera vista");
    let first_entry_id = first_preview.preview.entries[0].entry_id.clone();

    let second =
        install_selection_blocking(&review, &logs, &token, SESSION_ID, vec![second_log.clone()])
            .expect("segunda selección");
    assert_ne!(first.selection_id, second.selection_id);
    assert_eq!(
        preview_application_logs_blocking(&review, &logs, &token, request(&first.selection_id))
            .expect_err("selección obsoleta"),
        LogsError::SelectionNotFound
    );
    assert_eq!(
        save_application_log_entries_blocking(
            &review,
            &logs,
            &token,
            save_request(&first_preview.preview_id, vec![first_entry_id.clone()]),
        )
        .expect_err("vista obsoleta"),
        LogsError::PreviewNotFound
    );

    let p2 =
        preview_application_logs_blocking(&review, &logs, &token, request(&second.selection_id))
            .expect("vista 2");
    let mut debug = request(&second.selection_id);
    debug.minimum_level = LogLevel::Debug;
    let p3 = preview_application_logs_blocking(&review, &logs, &token, debug).expect("vista 3");
    assert_eq!(
        save_application_log_entries_blocking(
            &review,
            &logs,
            &token,
            save_request(&p2.preview_id, vec![p2.preview.entries[0].entry_id.clone()]),
        )
        .expect_err("vista reemplazada"),
        LogsError::PreviewNotFound
    );
    let p3_entry = p3.preview.entries[0].entry_id.clone();

    discard_application_log_preview_blocking(&review, &logs, &token, SESSION_ID, &p3.preview_id)
        .expect("descartar vista");
    assert_eq!(
        save_application_log_entries_blocking(
            &review,
            &logs,
            &token,
            save_request(&p3.preview_id, vec![p3_entry]),
        )
        .expect_err("vista descartada"),
        LogsError::PreviewNotFound
    );

    let p4 =
        preview_application_logs_blocking(&review, &logs, &token, request(&second.selection_id))
            .expect("vista 4");
    discard_log_source_selection_blocking(&review, &logs, &token, SESSION_ID, &second.selection_id)
        .expect("descartar selección");
    assert_eq!(
        preview_application_logs_blocking(&review, &logs, &token, request(&second.selection_id))
            .expect_err("selección descartada"),
        LogsError::SelectionNotFound
    );
    assert_eq!(
        save_application_log_entries_blocking(
            &review,
            &logs,
            &token,
            save_request(&p4.preview_id, vec![p4.preview.entries[0].entry_id.clone()]),
        )
        .expect_err("vista de selección descartada"),
        LogsError::PreviewNotFound
    );

    let third =
        install_selection_blocking(&review, &logs, &token, SESSION_ID, vec![first_log.clone()])
            .expect("tercera selección");
    let _p5 =
        preview_application_logs_blocking(&review, &logs, &token, request(&third.selection_id))
            .expect("vista 5");
    review.remove(&token);
    logs.invalidate_session_token(&token);
    assert_eq!(
        preview_application_logs_blocking(&review, &logs, &token, request(&third.selection_id))
            .expect_err("sesión cerrada"),
        LogsError::SessionNotFound
    );
}

#[test]
fn save_reopen_only_explicit_entries_atomically_and_preserve_originals() {
    let temp = TempRoot::new("save-reopen");
    let root = v02_bundle(&temp.path);
    let before_bundle = open_bundle_at(&root).expect("abrir para review");
    before_bundle
        .save_review(&ReviewDraft {
            session_id: SESSION_ID.to_owned(),
            expected: "resultado esperado sintético".to_owned(),
            observed: "resultado observado sintético".to_owned(),
            bug_markers: vec![],
        })
        .expect("review.json sintético");
    let (review, logs, token) = open_managers(&root);
    let log_path = temp.path.join("seleccion.log");
    write_log(
        &log_path,
        concat!(
            "2026-12-24T10:15:30.000Z INFO inicio con password=secreto-original\n",
            "2026-12-24T10:15:31.250Z ERROR evento intermedio no elegido\n",
            "2026-12-24T10:15:32.500Z WARN fin elegido ruta=C:\\ruta\\sintetica\\log.txt\n",
        ),
    );
    let originals = [
        "session.json",
        "session.md",
        "review.json",
        "screenshots/01-inicial.png",
        "screenshots/02-tras-clic.png",
    ];
    let bundle_hashes: Vec<String> = originals
        .iter()
        .map(|relative| digest_file(&root.join(relative)))
        .collect();
    let log_hash = digest_file(&log_path);

    let selection =
        install_selection_blocking(&review, &logs, &token, SESSION_ID, vec![log_path.clone()])
            .expect("selección");
    let preview =
        preview_application_logs_blocking(&review, &logs, &token, request(&selection.selection_id))
            .expect("vista previa");
    assert_eq!(preview.preview.entries.len(), 3);
    let first_id = preview.preview.entries[0].entry_id.clone();
    let middle_id = preview.preview.entries[1].entry_id.clone();
    let last_id = preview.preview.entries[2].entry_id.clone();
    assert!(preview.preview.entries[0].message.contains("[REDACTADO]"));
    assert!(!preview.preview.entries[0]
        .message
        .contains("secreto-original"));

    let saved = save_application_log_entries_blocking(
        &review,
        &logs,
        &token,
        save_request(&preview.preview_id, vec![last_id.clone(), first_id.clone()]),
    )
    .expect("guardar selección explícita");
    assert_eq!(saved.saved_version, SAVED_LOGS_VERSION);
    assert_eq!(saved.session_id, SESSION_ID);
    assert_eq!(saved.entries.len(), 2);
    assert_eq!(saved.entries[0].entry_id, first_id);
    assert_eq!(saved.entries[1].entry_id, last_id);
    assert!(!saved
        .entries
        .iter()
        .any(|entry| entry.entry_id == middle_id));
    assert!(saved.entries[1].message.contains("[RUTA]"));

    let logs_path = root.join(LOGS_FILE_NAME);
    let logs_text = fs::read_to_string(&logs_path).expect("leer logs.json");
    let logs_json: serde_json::Value = serde_json::from_str(&logs_text).expect("json logs");
    assert_eq!(logs_json["log_selection_version"], "1");
    assert_eq!(logs_json["session_id"], SESSION_ID);
    assert_eq!(
        logs_json["session_sha256"],
        crate::capture::sha256_hex(&fs::read(root.join("session.json")).expect("session"))
    );
    assert_eq!(logs_json["entries"].as_array().map(Vec::len), Some(2));
    assert_eq!(logs_json["policy"]["filters"]["minimum_level"], "info");
    assert!(!logs_text.contains("secreto-original"));
    assert!(!logs_text.contains("C:\\\\ruta\\\\sintetica"));
    assert!(!logs_text.contains(&log_path.to_string_lossy().to_string()));
    assert!(!logs_text.contains("seleccion.log"));
    assert!(!logs_text.contains("evento intermedio no elegido"));

    for (relative, expected_hash) in originals.iter().zip(bundle_hashes.iter()) {
        assert_eq!(
            &digest_file(&root.join(relative)),
            expected_hash,
            "el original {relative} no debe cambiar"
        );
    }
    assert_eq!(digest_file(&log_path), log_hash);
    let leftovers: Vec<String> = fs::read_dir(&root)
        .expect("listar raíz")
        .filter_map(Result::ok)
        .map(|entry| entry.file_name().to_string_lossy().into_owned())
        .filter(|name| name.contains(".tmp-"))
        .collect();
    assert!(leftovers.is_empty());

    let (reopen_review, reopen_logs, reopen_token) = open_managers(&root);
    let reopened = open_saved_application_logs_blocking(
        &reopen_review,
        &reopen_logs,
        &reopen_token,
        SESSION_ID,
    )
    .expect("reabrir logs.json")
    .expect("logs.json presente");
    assert_eq!(reopened, saved);

    let logs_before_bad = fs::read(&logs_path).expect("logs base");
    let error = save_application_log_entries_blocking(
        &review,
        &logs,
        &token,
        save_request(&preview.preview_id, vec![]),
    )
    .expect_err("selección vacía");
    assert_eq!(error, LogsError::EmptyEntrySelection);
    let error = save_application_log_entries_blocking(
        &review,
        &logs,
        &token,
        save_request(
            &preview.preview_id,
            vec![first_id.clone(), first_id.clone()],
        ),
    )
    .expect_err("duplicados");
    assert_eq!(error, LogsError::DuplicateEntrySelection);
    for bad_id in ["log-000001", "../session.json"] {
        let error = save_application_log_entries_blocking(
            &review,
            &logs,
            &token,
            save_request(&preview.preview_id, vec![bad_id.to_owned()]),
        )
        .expect_err("ID opaco inválido");
        assert_eq!(error, LogsError::InvalidEntrySelection);
    }
    assert_eq!(fs::read(&logs_path).expect("logs intacto"), logs_before_bad);

    let mut wrong_session = save_request(&preview.preview_id, vec![first_id.clone()]);
    wrong_session.session_id = "TRACE-OTRA".to_owned();
    assert_eq!(
        save_application_log_entries_blocking(&review, &logs, &token, wrong_session)
            .expect_err("sesión ajena"),
        LogsError::SessionMismatch
    );
    assert_eq!(
        save_application_log_entries_blocking(
            &review,
            &logs,
            &token,
            save_request("preview-inexistente", vec![first_id.clone()]),
        )
        .expect_err("vista inexistente"),
        LogsError::PreviewNotFound
    );
}

#[test]
fn saved_file_is_validated_sanitized_and_rejects_mismatch_or_unsafe_paths() {
    let temp = TempRoot::new("saved-validation");
    let root = v02_bundle(&temp.path);
    let (review, logs, token) = open_managers(&root);
    let log_path = temp.path.join("app.log");
    write_log(
        &log_path,
        "2026-12-24T10:15:30.000Z INFO inicio sintetico\n",
    );
    let selection =
        install_selection_blocking(&review, &logs, &token, SESSION_ID, vec![log_path.clone()])
            .expect("selección");
    let preview =
        preview_application_logs_blocking(&review, &logs, &token, request(&selection.selection_id))
            .expect("vista");
    let saved = save_application_log_entries_blocking(
        &review,
        &logs,
        &token,
        save_request(
            &preview.preview_id,
            vec![preview.preview.entries[0].entry_id.clone()],
        ),
    )
    .expect("guardar base");
    let logs_path = root.join(LOGS_FILE_NAME);
    let base_bytes = fs::read(&logs_path).expect("logs base");

    let mut tampered: serde_json::Value = serde_json::from_slice(&base_bytes).expect("json base");
    tampered["entries"][0]["message"] =
        serde_json::json!("texto password=secreto-tamper Authorization: Bearer token-tamper");
    if let Some(correlated) = tampered["entries"][0]["correlated_evidence"].get_mut(0) {
        correlated["label"] = serde_json::json!("ruta C:\\ruta\\sintetica\\archivo.txt");
    }
    fs::write(
        &logs_path,
        serde_json::to_vec(&tampered).expect("serializar tamper"),
    )
    .expect("escribir tamper");
    let sanitized = open_saved_application_logs_blocking(&review, &logs, &token, SESSION_ID)
        .expect("reabrir saneado")
        .expect("vista guardada");
    assert!(sanitized.entries[0].message.contains("[REDACTADO]"));
    assert!(!sanitized.entries[0].message.contains("secreto-tamper"));
    assert!(!sanitized.entries[0].message.contains("token-tamper"));
    assert!(sanitized.entries[0].anonymized);
    for correlated in &sanitized.entries[0].correlated_evidence {
        if let Some(label) = &correlated.label {
            assert!(!label.contains("C:\\\\ruta\\\\sintetica"));
            assert!(!label.contains("archivo.txt"));
        }
    }

    let assert_invalid = |value: serde_json::Value, expected: LogsError| {
        fs::write(
            &logs_path,
            serde_json::to_vec(&value).expect("serializar inválido"),
        )
        .expect("escribir inválido");
        assert_eq!(
            open_saved_application_logs_blocking(&review, &logs, &token, SESSION_ID)
                .expect_err("archivo inválido"),
            expected
        );
    };
    let mut value: serde_json::Value = serde_json::from_slice(&base_bytes).expect("json base");
    value["session_id"] = serde_json::json!("TRACE-OTRA");
    assert_invalid(value, LogsError::SavedLogsSessionMismatch);

    let mut value: serde_json::Value = serde_json::from_slice(&base_bytes).expect("json base");
    value["session_sha256"] = serde_json::json!("0".repeat(64));
    assert_invalid(value, LogsError::SavedLogsSessionMismatch);

    let mut value: serde_json::Value = serde_json::from_slice(&base_bytes).expect("json base");
    value["log_selection_version"] = serde_json::json!("2");
    assert_invalid(value, LogsError::SavedLogsInvalid);

    let mut value: serde_json::Value = serde_json::from_slice(&base_bytes).expect("json base");
    value["campo_extra"] = serde_json::json!(true);
    assert_invalid(value, LogsError::SavedLogsInvalid);

    let mut value: serde_json::Value = serde_json::from_slice(&base_bytes).expect("json base");
    value["entries"][0]["entry_id"] = serde_json::json!("../session.json");
    assert_invalid(value, LogsError::SavedLogsInvalid);

    let mut value: serde_json::Value = serde_json::from_slice(&base_bytes).expect("json base");
    value["entries"][0]["timestamp_utc"] = serde_json::json!("2026-12-24T10:15:30");
    assert_invalid(value, LogsError::SavedLogsInvalid);

    fs::write(&logs_path, "{ no-json").expect("json roto");
    assert_eq!(
        open_saved_application_logs_blocking(&review, &logs, &token, SESSION_ID)
            .expect_err("json roto"),
        LogsError::SavedLogsInvalid
    );

    fs::remove_file(&logs_path).expect("quitar archivo");
    fs::create_dir(&logs_path).expect("crear directorio logs.json");
    assert_eq!(
        open_saved_application_logs_blocking(&review, &logs, &token, SESSION_ID)
            .expect_err("directorio logs.json"),
        LogsError::SavedLogsPathUnsafe
    );
    assert!(save_application_log_entries_blocking(
        &review,
        &logs,
        &token,
        save_request(
            &preview.preview_id,
            vec![preview.preview.entries[0].entry_id.clone()]
        ),
    )
    .is_err());
    fs::remove_dir(&logs_path).expect("quitar directorio");
    fs::write(&logs_path, &base_bytes).expect("restaurar logs");

    assert!(read_saved_logs_file(&root)
        .expect("lectura directa")
        .is_some_and(|bytes| bytes.len() < MAX_SAVED_LOGS_BYTES));
    assert_eq!(saved.saved_version, "1");
}

#[test]
fn changed_session_invalidates_logs_artifacts_and_is_rejected_on_reopen() {
    let temp = TempRoot::new("changed-session");
    let root = v02_bundle(&temp.path);
    let (review, logs, token) = open_managers(&root);
    let log_path = temp.path.join("app.log");
    write_log(&log_path, "2026-12-24T10:15:30.000Z INFO inicio\n");
    let selection =
        install_selection_blocking(&review, &logs, &token, SESSION_ID, vec![log_path.clone()])
            .expect("selección");
    let preview =
        preview_application_logs_blocking(&review, &logs, &token, request(&selection.selection_id))
            .expect("vista");
    let saved = save_application_log_entries_blocking(
        &review,
        &logs,
        &token,
        save_request(
            &preview.preview_id,
            vec![preview.preview.entries[0].entry_id.clone()],
        ),
    )
    .expect("guardar");
    assert_eq!(saved.entries.len(), 1);

    let session_path = root.join("session.json");
    let original = fs::read(&session_path).expect("session original");
    let mut value: serde_json::Value = serde_json::from_slice(&original).expect("json");
    value["title"] = serde_json::json!("Título sintético cambiado");
    fs::write(
        &session_path,
        serde_json::to_vec(&value).expect("serializar"),
    )
    .expect("cambiar");

    assert_eq!(
        open_saved_application_logs_blocking(&review, &logs, &token, SESSION_ID)
            .expect_err("sesión cambiada"),
        LogsError::SessionChanged
    );
    assert_eq!(
        preview_application_logs_blocking(&review, &logs, &token, request(&selection.selection_id))
            .expect_err("sesión aún cambiada"),
        LogsError::SessionChanged
    );
    fs::write(&session_path, original).expect("restaurar session");
    assert_eq!(
        preview_application_logs_blocking(&review, &logs, &token, request(&selection.selection_id))
            .expect_err("selección invalidada"),
        LogsError::SelectionNotFound
    );
}

#[test]
fn errors_serialize_with_static_codes() {
    assert_eq!(
        serde_json::to_value(LogsError::SelectionNotFound).expect("error"),
        serde_json::json!({ "code": "selection_not_found" })
    );
    assert_eq!(
        serde_json::to_value(LogsError::PreviewNotFound).expect("error"),
        serde_json::json!({ "code": "preview_not_found" })
    );
    assert_eq!(
        serde_json::to_value(LogsError::ExceedsHardMaximum { hard_max_ms: 2_000 }).expect("error"),
        serde_json::json!({ "code": "exceeds_hard_maximum", "hard_max_ms": 2_000 })
    );
    assert!(!LogsError::SavedLogsInvalid.to_string().contains("\\\\"));
}

#[cfg(target_os = "windows")]
#[test]
fn rejects_logs_json_junction_without_touching_outside_target() {
    use std::process::Command;

    fn make_junction(link: &Path, target: &Path) -> bool {
        Command::new("cmd")
            .args([
                "/C",
                "mklink",
                "/J",
                &link.to_string_lossy(),
                &target.to_string_lossy(),
            ])
            .status()
            .map(|status| status.success())
            .unwrap_or(false)
    }

    fn remove_junction(link: &Path) {
        let _ = Command::new("cmd")
            .args(["/C", "rmdir", &link.to_string_lossy()])
            .status();
    }

    let temp = TempRoot::new("logs-reparse");
    let root = v02_bundle(&temp.path);
    let (review, logs, token) = open_managers(&root);
    let outside = temp.path.join("fuera");
    fs::create_dir_all(&outside).expect("dir fuera");
    fs::write(outside.join("marca.txt"), "contenido ajeno").expect("archivo fuera");
    let logs_path = root.join(LOGS_FILE_NAME);
    assert!(
        make_junction(&logs_path, &outside),
        "crear junction logs.json"
    );
    assert_eq!(
        open_saved_application_logs_blocking(&review, &logs, &token, SESSION_ID)
            .expect_err("junction rechazada"),
        LogsError::SavedLogsPathUnsafe
    );
    let log_path = temp.path.join("app.log");
    write_log(&log_path, "2026-12-24T10:15:30.000Z INFO inicio\n");
    let selection =
        install_selection_blocking(&review, &logs, &token, SESSION_ID, vec![log_path.clone()])
            .expect("selección");
    let preview =
        preview_application_logs_blocking(&review, &logs, &token, request(&selection.selection_id))
            .expect("vista");
    assert_eq!(
        save_application_log_entries_blocking(
            &review,
            &logs,
            &token,
            save_request(
                &preview.preview_id,
                vec![preview.preview.entries[0].entry_id.clone()]
            ),
        )
        .expect_err("no escribir mediante junction"),
        LogsError::SavedLogsPathUnsafe
    );
    remove_junction(&logs_path);
    assert!(outside.join("marca.txt").is_file());
    assert!(!outside.join(LOGS_FILE_NAME).exists());
}
