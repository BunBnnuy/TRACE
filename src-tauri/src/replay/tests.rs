use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, AtomicU8, AtomicUsize, Ordering};
use std::sync::{mpsc, Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant};

use trace_evidence::interaction::{
    AfterCaptureStatus, ClickHit, InteractionEventKind, PointerButton,
};
use trace_evidence::uia::{UiaCaptureStatus, UiaControl, UiaControlRect};
use trace_evidence::{
    Identifier, Sha256Digest, TargetApplication, Timestamp, UiaState, WindowsEnvironment,
};
use trace_replay_buffer::{
    CaptureTarget, ClickInput, EnableOptions, MarkRequest, ReplayBuffer, ReplayConfig, ReplayError,
    ScreenshotInput, SimulatedClock, SnapshotEvidence, UiaObservationInput,
};

use crate::interactions::logic::FrameImage;
use crate::interactions::uia::{UiaAttemptOutcome, UiaProvider, UiaRequest, UiaRuntime};
use crate::interactions::{
    AcceptedClick, AfterAttempt, IndicatorState, ProcessWatch, ScreenRect, TargetLiveness,
    STATE_ACTIVE,
};

use super::logic::{
    build_replay_config, parse_hotkey, validate_mark_options, write_replay_bundle,
    ReplayConfigInput, DEFAULT_HOTKEY,
};
use super::{
    run_replay_worker_with, HotkeyStatus, MarkOptions, ReplayConfigView, ReplayControl,
    ReplayShared, ReplayWorkerPlatform, STATE_STOPPED,
};

static TEMP_COUNTER: AtomicU64 = AtomicU64::new(0);

struct TempRoot {
    path: PathBuf,
}

impl TempRoot {
    fn new(label: &str) -> Self {
        let counter = TEMP_COUNTER.fetch_add(1, Ordering::Relaxed);
        let path = std::env::temp_dir().join(format!(
            "trace-replay-unit-{}-{}-{}-{counter}",
            label,
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|duration| duration.as_nanos())
                .unwrap_or(0)
        ));
        fs::create_dir_all(&path).expect("directorio temporal sintético");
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

fn ts(value: &str) -> Timestamp {
    Timestamp::new(value).expect("timestamp sintético")
}

fn target(target_id: &str) -> CaptureTarget {
    CaptureTarget::new(
        id(target_id),
        TargetApplication {
            name: "app-sintetica.exe".to_owned(),
            version: None,
            executable: Some("app-sintetica.exe".to_owned()),
        },
        WindowsEnvironment {
            os_version: "Windows 10.0".to_owned(),
            os_build: Some("26300".to_owned()),
            locale: None,
            display_scale_percent: None,
        },
    )
}

fn synthetic_png(rgb: [u8; 3]) -> Vec<u8> {
    let mut pixels = Vec::with_capacity(4 * 4 * 3);
    for _ in 0..16 {
        pixels.extend_from_slice(&rgb);
    }
    crate::capture::encode_png(4, 4, &pixels).expect("PNG sintético")
}

fn button_control() -> UiaControl {
    UiaControl {
        automation_id: Some("btnGuardar".to_owned()),
        control_type: "Button".to_owned(),
        name: Some("Guardar cambios".to_owned()),
        name_omitted: None,
        state: UiaState {
            enabled: true,
            ..UiaState::default()
        },
        rect: UiaControlRect {
            x: 0,
            y: 0,
            width: 2,
            height: 2,
        },
    }
}

fn click(before: Option<trace_replay_buffer::ScreenshotToken>) -> ClickInput {
    ClickInput {
        button: PointerButton::Left,
        x: 1,
        y: 1,
        target_width: 4,
        target_height: 4,
        hit: ClickHit::Child,
        before_screenshot: before,
    }
}

fn synthetic_snapshot(with_uia: bool) -> trace_replay_buffer::ReplaySnapshot {
    let clock = SimulatedClock::new(0);
    let mut buffer = ReplayBuffer::with_config_and_clock(
        ReplayConfig {
            max_post_context_ms: 60_000,
            ..ReplayConfig::default()
        },
        Box::new(clock.clone()),
    )
    .expect("configuración sintética");
    buffer
        .enable(EnableOptions::new(
            target("ventana-sintetica"),
            ts("2026-12-28T10:00:00.000Z"),
        ))
        .expect("habilitar búfer sintético");
    let first = buffer
        .capture_screenshot(ScreenshotInput::new(synthetic_png([255, 0, 0])).with_caption("Antes"))
        .expect("captura inicial");
    clock.advance_ms(1_000);
    let click_token = buffer
        .record_click(click(Some(first)))
        .expect("clic sintético");
    if with_uia {
        clock.advance_ms(100);
        buffer
            .record_uia_observation(
                click_token,
                UiaObservationInput {
                    status: UiaCaptureStatus::Captured,
                    control: Some(button_control()),
                },
            )
            .expect("observación UIA sintética");
    }
    clock.advance_ms(300);
    let after = buffer
        .capture_screenshot(
            ScreenshotInput::new(synthetic_png([0, 255, 0])).with_caption("Después"),
        )
        .expect("captura posterior");
    buffer
        .link_after_capture(click_token, after)
        .expect("vincular captura posterior");
    clock.advance_ms(200);
    buffer
        .mark(MarkRequest::new("Fallo sintético").with_post_context_ms(1_000))
        .expect("marcar bug sintético");
    clock.advance_ms(250);
    let snapshot = buffer.export_snapshot().expect("exportar instantánea");
    snapshot.validate().expect("instantánea válida");
    snapshot
}

#[test]
fn default_retention_is_120_seconds_and_memory_limits_are_real() {
    let config = build_replay_config(ReplayConfigInput {
        retention_seconds: None,
        max_total_mb: None,
        max_screenshots: None,
    })
    .expect("configuración por defecto");
    assert_eq!(config.duration_ms, 120_000);
    assert_eq!(config.max_bytes, 64 * 1024 * 1024);
    assert_eq!(config.max_screenshot_bytes, 8 * 1024 * 1024);
    assert_eq!(config.max_screenshots, 60);
    assert_eq!(config.max_post_context_ms, 60_000);
    assert_eq!(ReplayConfigView::defaults().duration_ms, 120_000);

    let tiny = build_replay_config(ReplayConfigInput {
        retention_seconds: Some(7),
        max_total_mb: Some(1),
        max_screenshots: Some(3),
    })
    .expect("límites pequeños válidos");
    assert_eq!(tiny.duration_ms, 7_000);
    assert_eq!(tiny.max_bytes, 1024 * 1024);
    assert_eq!(tiny.max_screenshot_bytes, 1024 * 1024);
    assert_eq!(tiny.max_screenshots, 3);

    assert!(build_replay_config(ReplayConfigInput {
        retention_seconds: Some(0),
        ..ReplayConfigInput {
            retention_seconds: None,
            max_total_mb: None,
            max_screenshots: None
        }
    })
    .is_err());
    assert!(build_replay_config(ReplayConfigInput {
        retention_seconds: Some(601),
        max_total_mb: None,
        max_screenshots: None,
    })
    .is_err());
    assert!(build_replay_config(ReplayConfigInput {
        retention_seconds: None,
        max_total_mb: Some(0),
        max_screenshots: None,
    })
    .is_err());
    assert!(build_replay_config(ReplayConfigInput {
        retention_seconds: None,
        max_total_mb: Some(257),
        max_screenshots: None,
    })
    .is_err());
    assert!(build_replay_config(ReplayConfigInput {
        retention_seconds: None,
        max_total_mb: None,
        max_screenshots: Some(0),
    })
    .is_err());
    assert!(build_replay_config(ReplayConfigInput {
        retention_seconds: None,
        max_total_mb: None,
        max_screenshots: Some(501),
    })
    .is_err());
}

#[test]
fn hotkey_parser_only_accepts_bounded_combinations() {
    let spec = parse_hotkey("ctrl+alt+b").expect("atajo válido");
    assert_eq!(spec.canonical, "Ctrl+Alt+B");
    assert_eq!(spec.modifiers, 0x0002 | 0x0001);
    assert_eq!(spec.virtual_key, 0x42);
    let default = parse_hotkey(DEFAULT_HOTKEY).expect("atajo por defecto");
    assert_eq!(default.canonical, DEFAULT_HOTKEY);
    let f12 = parse_hotkey("Shift+F12").expect("F12 con Shift");
    assert_eq!(f12.canonical, "Shift+F12");
    assert_eq!(f12.virtual_key, 0x7B);

    for invalid in [
        "",
        "B",
        "Ctrl",
        "Ctrl+Alt",
        "Ctrl+Alt+B+C",
        "Ctrl+Ctrl+B",
        "Ctrl++B",
        "Ctrl+Alt+Ñ",
        "Ctrl+Alt+F25",
        "Alt+Shift+Escape",
    ] {
        assert!(
            parse_hotkey(invalid).is_err(),
            "atajo inválido aceptado: {invalid}"
        );
    }
}

#[test]
fn mark_options_reject_empty_label_and_excess_context() {
    assert_eq!(
        validate_mark_options("  Bug de guardado  ", 3_000).unwrap(),
        ("Bug de guardado".to_owned(), 3_000)
    );
    assert!(validate_mark_options("   ", 0).is_err());
    assert!(validate_mark_options("Bug", 60_001).is_err());
    assert!(validate_mark_options("x".repeat(121).as_str(), 0).is_err());
}

#[test]
fn retention_poll_honours_memory_limits_and_target_isolation() {
    let config = build_replay_config(ReplayConfigInput {
        retention_seconds: Some(2),
        max_total_mb: Some(1),
        max_screenshots: Some(1),
    })
    .expect("configuración acotada");
    let clock = SimulatedClock::new(0);
    let mut buffer = ReplayBuffer::with_config_and_clock(config, Box::new(clock.clone()))
        .expect("búfer sintético");
    buffer
        .enable(EnableOptions::new(
            target("objetivo-a"),
            ts("2026-12-28T10:00:00.000Z"),
        ))
        .expect("activar búfer");
    let first = buffer
        .capture_screenshot(ScreenshotInput::new(synthetic_png([1, 2, 3])))
        .expect("primera captura");
    clock.advance_ms(500);
    let second = buffer
        .capture_screenshot(ScreenshotInput::new(synthetic_png([4, 5, 6])))
        .expect("segunda captura dentro del límite");
    assert_eq!(buffer.stats().retained_screenshots, 1);
    assert_eq!(
        buffer.record_click(click(Some(first))),
        Err(ReplayError::InvalidReference { kind: "screenshot" }),
        "el token evictado no debe seguir siendo válido"
    );

    let click_token = buffer
        .record_click(click(Some(second)))
        .expect("clic sobre la captura viva");
    buffer
        .mark(MarkRequest::new("Bug sintético"))
        .expect("marcador pendiente fijado");
    assert_eq!(buffer.stats().retained_screenshots, 1);
    assert_eq!(
        buffer.capture_screenshot(ScreenshotInput::new(synthetic_png([7, 8, 9]))),
        Err(ReplayError::CapacityExceeded {
            resource: "screenshots",
            limit: 1,
        }),
        "el pendiente fijado no se evicta y el límite es estricto"
    );

    clock.advance_ms(2_001);
    buffer.poll().expect("poll sin retroceso de reloj");
    let stats = buffer.stats();
    assert_eq!(stats.live_screenshots, 0);
    assert_eq!(stats.live_events, 0);
    assert_eq!(stats.pending_screenshots, 1);
    assert_eq!(stats.retained_screenshots, 1);
    assert_eq!(stats.retained_png_bytes, synthetic_png([4, 5, 6]).len());

    let snapshot = buffer.export_snapshot().expect("exportar pendiente");
    assert!(matches!(snapshot.evidence, SnapshotEvidence::V0_2(_)));
    assert_eq!(snapshot.screenshots.len(), 1);
    assert_eq!(snapshot.marker.post_context_captured_ms, 0);
    assert_eq!(buffer.stats().retained_screenshots, 0);

    buffer
        .change_target(target("objetivo-b"), ts("2026-12-28T10:01:00.000Z"))
        .expect("cambiar objetivo");
    assert_eq!(buffer.stats().retained_events, 0);
    assert_eq!(buffer.stats().retained_screenshots, 0);
    assert!(buffer
        .target()
        .is_some_and(|value| value.target_id == id("objetivo-b")));
    assert_eq!(
        buffer.resolve_after_capture_unlinked(click_token, AfterCaptureStatus::Stopped),
        Err(ReplayError::InvalidReference { kind: "click" }),
        "los tokens de la época anterior no cruzan el cambio de objetivo"
    );
    assert_eq!(
        buffer.record_click(click(Some(second))),
        Err(ReplayError::InvalidReference { kind: "screenshot" })
    );
}

#[test]
fn v02_export_writes_review_compatible_bundle_without_overwriting() {
    let root = TempRoot::new("v02");
    let snapshot = synthetic_snapshot(false);
    let exported = write_replay_bundle(&root.path, &snapshot).expect("exportar v0.2");
    assert_eq!(exported.contract_version, "0.2");
    assert_eq!(exported.session_id, "replay-000001");
    assert_eq!(exported.screenshot_count, 2);
    assert_eq!(exported.click_count, 1);
    assert_eq!(exported.post_context_requested_ms, 1_000);
    assert_eq!(exported.post_context_captured_ms, 250);

    let bundle = Path::new(&exported.bundle_directory);
    let session_json = fs::read_to_string(bundle.join("session.json")).expect("session.json");
    let session_md = fs::read_to_string(bundle.join("session.md")).expect("session.md");
    assert!(session_json.starts_with("{\n  \"contract_version\": \"0.2\""));
    assert!(session_json.ends_with('\n'));
    for image in &snapshot.screenshots {
        assert!(session_json.contains(&format!("\"id\": \"{}\"", image.screenshot_id.as_str())));
        assert!(session_json.contains(&format!("\"path\": \"{}\"", image.path.as_str())));
    }
    assert!(!session_json.contains("\"screen_x\""));
    assert!(session_md.contains("Fallo sintético"));
    for image in &snapshot.screenshots {
        let path = bundle.join(image.path.as_str());
        let bytes = fs::read(&path).expect("PNG exportado");
        assert_eq!(bytes, image.png);
        assert_eq!(
            Sha256Digest::new(crate::capture::sha256_hex(&bytes)).unwrap(),
            image.sha256
        );
    }
    let top_level = fs::read_dir(bundle)
        .expect("bundle legible")
        .filter_map(Result::ok)
        .map(|entry| entry.file_name().to_string_lossy().into_owned())
        .collect::<Vec<_>>();
    assert_eq!(top_level.len(), 3, "bundle exacto: {top_level:?}");
    assert!(top_level.contains(&"screenshots".to_owned()));

    let opened = crate::review::open_bundle_at(bundle).expect("revisión abre v0.2");
    assert_eq!(opened.session_id(), "replay-000001");
    assert_eq!(opened.contract_version(), "0.2");
    for image in &snapshot.screenshots {
        let loaded = opened
            .load_screenshot(image.screenshot_id.as_str())
            .expect("revisión carga captura");
        assert_eq!((loaded.width, loaded.height), (4, 4));
        assert_eq!(loaded.integrity, "verified");
    }

    let second = write_replay_bundle(&root.path, &snapshot).expect("segunda exportación");
    assert_ne!(second.bundle_directory, exported.bundle_directory);
    assert!(Path::new(&second.bundle_directory)
        .join("session.json")
        .is_file());
    assert!(bundle.join("session.json").is_file());
}

#[test]
fn v03_export_preserves_uia_and_is_review_compatible() {
    let root = TempRoot::new("v03");
    let snapshot = synthetic_snapshot(true);
    let exported = write_replay_bundle(&root.path, &snapshot).expect("exportar v0.3");
    assert_eq!(exported.contract_version, "0.3");
    let session_json = fs::read_to_string(&exported.session_json_path).expect("session.json");
    assert!(session_json.starts_with("{\n  \"contract_version\": \"0.3\""));
    assert!(session_json.contains("\"status\": \"captured\""));
    assert!(session_json.contains("\"control_type\": \"Button\""));
    assert!(session_json.contains("\"automation_id\": \"btnGuardar\""));
    assert!(fs::read_to_string(&exported.session_markdown_path)
        .expect("session.md")
        .contains("Observación UIA"));
    let opened = crate::review::open_bundle_at(Path::new(&exported.bundle_directory))
        .expect("revisión abre v0.3");
    assert_eq!(opened.contract_version(), "0.3");
    assert_eq!(opened.session_id(), "replay-000001");
}

fn worker_buffer() -> ReplayBuffer {
    let mut buffer = ReplayBuffer::with_config(ReplayConfig {
        max_post_context_ms: 60_000,
        ..ReplayConfig::default()
    })
    .expect("búfer sintético del worker");
    buffer
        .enable(EnableOptions::new(
            target("worker-sintetico"),
            ts("2026-12-28T10:00:00.000Z"),
        ))
        .expect("habilitar búfer del worker");
    buffer
}

fn worker_shared(buffer: ReplayBuffer, uia_enabled: bool) -> Arc<ReplayShared> {
    let base = Instant::now();
    Arc::new(ReplayShared {
        state: Arc::new(AtomicU8::new(STATE_ACTIVE)),
        epoch: Arc::new(AtomicU64::new(1)),
        target_hwnd: Arc::new(AtomicUsize::new(0x1001)),
        target_pid: Arc::new(AtomicU32::new(4201)),
        hook_thread_id: Arc::new(AtomicU32::new(0)),
        latest_click_seq: Arc::new(AtomicU64::new(0)),
        next_click_seq: Arc::new(AtomicU64::new(1)),
        base,
        target_title: "Ventana sintética".to_owned(),
        target_handle: "0x1001".to_owned(),
        uia_enabled,
        buffer: Mutex::new(buffer),
        mark_options: Mutex::new(MarkOptions {
            label: "Bug sintético".to_owned(),
            post_context_ms: 0,
        }),
        pending_label: Mutex::new(None),
        notice: Mutex::new(None),
        stop_reason: Mutex::new(None),
        hotkey_status: Mutex::new(HotkeyStatus::inactive("Ctrl+Alt+B".to_owned())),
        active_hotkey_stop: Mutex::new(None),
        unsaved_snapshot: Mutex::new(None),
        exported: Mutex::new(None),
        exporting: AtomicBool::new(false),
        clicks: AtomicU32::new(0),
        uia_captured: AtomicU32::new(0),
        uia_degraded: AtomicU32::new(0),
        elapsed_at_stop_ms: AtomicU64::new(0),
    })
}

fn worker_geometry() -> ScreenRect {
    ScreenRect {
        left: 0,
        top: 0,
        width: 4,
        height: 4,
    }
}

fn worker_click(seq: u64, at_ms: u64) -> AcceptedClick {
    AcceptedClick {
        at_ms,
        epoch: 1,
        seq,
        button: PointerButton::Left,
        x: 1,
        y: 1,
        width: 4,
        height: 4,
        hit: ClickHit::Child,
        geometry: worker_geometry(),
    }
}

fn worker_attempt(rgb: [u8; 3]) -> AfterAttempt {
    let png = synthetic_png(rgb);
    AfterAttempt::Captured {
        frame: FrameImage {
            width: 4,
            height: 4,
            sha256: crate::capture::sha256_hex(&png),
            png,
        },
        geometry: worker_geometry(),
    }
}

#[test]
fn worker_records_periodic_and_after_click_capture_without_real_hooks() {
    let shared = worker_shared(worker_buffer(), false);
    let (control_tx, control_rx) = mpsc::channel();
    let (click_tx, click_rx) = mpsc::sync_channel(8);
    let indicator_states = Arc::new(Mutex::new(Vec::new()));
    let stop_hook_called = Arc::new(AtomicBool::new(false));
    let platform = ReplayWorkerPlatform {
        open_process: |_pid: u32| -> Option<ProcessWatch> { None },
        target_liveness: |_hwnd: usize, _pid: u32, _watch: &mut Option<ProcessWatch>| {
            TargetLiveness::Alive
        },
        capture_frame: |_handle: &str, _pid: u32| Some((synthetic_png([0, 0, 255]), 4, 4)),
        capture_after: |_hwnd: usize, _pid: u32, _geometry: ScreenRect| worker_attempt([0, 255, 0]),
        indicator_set: {
            let states = indicator_states.clone();
            move |state: IndicatorState| {
                states.lock().unwrap().push(state);
            }
        },
        stop_hook_thread: {
            let called = stop_hook_called.clone();
            move |_shared: &ReplayShared| called.store(true, Ordering::Release)
        },
    };
    let worker_shared = shared.clone();
    let join = thread::spawn(move || {
        run_replay_worker_with(worker_shared, control_rx, click_rx, None, None, platform);
    });

    thread::sleep(Duration::from_millis(80));
    let at_ms = shared.base.elapsed().as_millis() as u64;
    click_tx
        .send(worker_click(1, at_ms))
        .expect("clic sintético al worker");
    let deadline = Instant::now() + Duration::from_secs(2);
    while shared.clicks.load(Ordering::Acquire) == 0 {
        assert!(
            Instant::now() < deadline,
            "el worker debe registrar el clic"
        );
        thread::sleep(Duration::from_millis(10));
    }
    thread::sleep(Duration::from_millis(520));

    let snapshot = {
        let mut buffer = shared.buffer.lock().unwrap();
        buffer
            .mark(MarkRequest::new("worker v0.2"))
            .expect("marcar snapshot sintético");
        buffer
            .export_snapshot()
            .expect("exportar snapshot sintético")
    };
    snapshot.validate().expect("snapshot v0.2 válido");
    assert!(
        snapshot.screenshots.len() >= 2,
        "capturas periódica y posterior"
    );
    match &snapshot.evidence {
        SnapshotEvidence::V0_2(session) => {
            let click = session
                .events
                .iter()
                .find_map(|event| match &event.event {
                    InteractionEventKind::Click(click) => Some(click),
                    _ => None,
                })
                .expect("clic en evidencia v0.2");
            assert_eq!((click.x, click.y), (1, 1));
            assert!(
                click.before_screenshot_id.is_some(),
                "captura previa vinculada"
            );
            assert_eq!(click.after_capture.status, AfterCaptureStatus::Linked);
            assert!(click.after_capture.screenshot_id.is_some());
        }
        SnapshotEvidence::V0_3(_) => panic!("sin UIA la evidencia debe ser v0.2"),
    }

    control_tx
        .send(ReplayControl::Stop)
        .expect("detener worker sintético");
    join.join().expect("worker sintético");
    assert_eq!(shared.state.load(Ordering::Acquire), STATE_STOPPED);
    assert_eq!(shared.stop_reason.lock().unwrap().as_deref(), Some("user"));
    assert!(stop_hook_called.load(Ordering::Acquire));
    assert_eq!(
        indicator_states.lock().unwrap().last().copied(),
        Some(IndicatorState::Hidden)
    );
    assert_eq!(shared.buffer.lock().unwrap().stats().live_screenshots, 0);
}

struct SyntheticUiaProvider;

impl UiaProvider for SyntheticUiaProvider {
    fn query(&mut self, request: &UiaRequest) -> UiaAttemptOutcome {
        UiaAttemptOutcome::Captured(crate::interactions::uia::logic::RawUiaControl {
            automation_id: Some("btnOk".to_owned()),
            control_type_id: 50000,
            name: Some("Guardar".to_owned()),
            is_password: false,
            class_name: Some("Button".to_owned()),
            state: UiaState {
                enabled: true,
                ..UiaState::default()
            },
            bounds: request.target_geometry,
        })
    }
}

#[test]
fn worker_reuses_uia_timeout_runtime_for_v03_snapshot() {
    let shared = worker_shared(worker_buffer(), true);
    let (runtime, notice) = UiaRuntime::start_with_provider(shared.base, 500, 4, || {
        Ok(Box::new(SyntheticUiaProvider) as Box<dyn UiaProvider>)
    });
    assert!(notice.is_none(), "proveedor UIA sintético disponible");
    let (control_tx, control_rx) = mpsc::channel();
    let (click_tx, click_rx) = mpsc::sync_channel(8);
    let platform = ReplayWorkerPlatform {
        open_process: |_pid: u32| -> Option<ProcessWatch> { None },
        target_liveness: |_hwnd: usize, _pid: u32, _watch: &mut Option<ProcessWatch>| {
            TargetLiveness::Alive
        },
        capture_frame: |_handle: &str, _pid: u32| None,
        capture_after: |_hwnd: usize, _pid: u32, _geometry: ScreenRect| AfterAttempt::CaptureFailed,
        indicator_set: |_state: IndicatorState| {},
        stop_hook_thread: |_shared: &ReplayShared| {},
    };
    let worker_shared = shared.clone();
    let join = thread::spawn(move || {
        run_replay_worker_with(
            worker_shared,
            control_rx,
            click_rx,
            Some(runtime),
            None,
            platform,
        );
    });

    let at_ms = shared.base.elapsed().as_millis() as u64;
    click_tx
        .send(worker_click(7, at_ms))
        .expect("clic sintético con UIA");
    let deadline = Instant::now() + Duration::from_secs(2);
    while shared.uia_captured.load(Ordering::Acquire) == 0 {
        assert!(
            Instant::now() < deadline,
            "la observación UIA sintética debe llegar al búfer"
        );
        thread::sleep(Duration::from_millis(10));
    }

    let snapshot = {
        let mut buffer = shared.buffer.lock().unwrap();
        buffer
            .mark(MarkRequest::new("worker v0.3"))
            .expect("marcar snapshot UIA");
        buffer.export_snapshot().expect("exportar snapshot UIA")
    };
    snapshot.validate().expect("snapshot v0.3 válido");
    match &snapshot.evidence {
        SnapshotEvidence::V0_3(session) => {
            let observation = session
                .events
                .iter()
                .find_map(|event| match &event.event {
                    trace_evidence::uia::UiaEventKind::UiaObservation(observation) => {
                        Some(observation)
                    }
                    _ => None,
                })
                .expect("observación UIA en v0.3");
            assert_eq!(observation.status, UiaCaptureStatus::Captured);
            let control = observation.control.as_ref().expect("control UIA capturado");
            assert_eq!(control.automation_id.as_deref(), Some("btnOk"));
            assert_eq!(control.name.as_deref(), Some("Guardar"));
        }
        SnapshotEvidence::V0_2(_) => panic!("con UIA capturada la evidencia debe ser v0.3"),
    }

    control_tx
        .send(ReplayControl::Stop)
        .expect("detener worker UIA");
    join.join().expect("worker UIA");
    assert_eq!(shared.state.load(Ordering::Acquire), STATE_STOPPED);
}

#[test]
fn worker_stops_automatically_when_target_closes() {
    let shared = worker_shared(worker_buffer(), false);
    let (_control_tx, control_rx) = mpsc::channel::<ReplayControl>();
    let (_click_tx, click_rx) = mpsc::sync_channel(8);
    let checks = Arc::new(AtomicUsize::new(0));
    let stop_hook_called = Arc::new(AtomicBool::new(false));
    let platform = ReplayWorkerPlatform {
        open_process: |_pid: u32| -> Option<ProcessWatch> { None },
        target_liveness: {
            let checks = checks.clone();
            move |_hwnd: usize, _pid: u32, _watch: &mut Option<ProcessWatch>| {
                if checks.fetch_add(1, Ordering::AcqRel) == 0 {
                    TargetLiveness::Alive
                } else {
                    TargetLiveness::WindowClosed
                }
            }
        },
        capture_frame: |_handle: &str, _pid: u32| None,
        capture_after: |_hwnd: usize, _pid: u32, _geometry: ScreenRect| AfterAttempt::TargetClosed,
        indicator_set: |_state: IndicatorState| {},
        stop_hook_thread: {
            let called = stop_hook_called.clone();
            move |_shared: &ReplayShared| called.store(true, Ordering::Release)
        },
    };
    let worker_shared = shared.clone();
    let (done_tx, done_rx) = mpsc::channel();
    thread::spawn(move || {
        run_replay_worker_with(worker_shared, control_rx, click_rx, None, None, platform);
        let _ = done_tx.send(());
    });
    done_rx
        .recv_timeout(Duration::from_secs(2))
        .expect("el worker debe detenerse al cerrarse el objetivo");
    assert_eq!(shared.state.load(Ordering::Acquire), STATE_STOPPED);
    assert_eq!(
        shared.stop_reason.lock().unwrap().as_deref(),
        Some("target_closed")
    );
    assert!(stop_hook_called.load(Ordering::Acquire));
    assert_eq!(shared.buffer.lock().unwrap().stats().live_events, 0);
}
