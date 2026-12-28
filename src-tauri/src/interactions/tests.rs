use std::fs;
use std::sync::mpsc;

use trace_evidence::interaction::{
    AfterCaptureStatus as Status, ClickHit, InteractionEventKind, PointerButton,
};
use trace_evidence::{TargetApplication, Timestamp, WindowsEnvironment};

use super::logic::{
    encode_frame, export_bundle, AcceptedClick, AfterAttempt as Attempt, AfterCaptureOutcome,
    FinishedSession, FrameImage, InteractionRecorder, RecordClickError, ScreenRect, SessionMeta,
    StopReason, MAX_INTERACTION_CLICKS,
};

fn meta() -> SessionMeta {
    SessionMeta {
        session_id: "TRACE-20261224-101530".to_owned(),
        title: "Sesión manual · App sintética".to_owned(),
        captured_at: Timestamp::new("2026-12-24T10:15:30.000Z").expect("timestamp sintético"),
        environment: WindowsEnvironment {
            os_version: "Windows 10.0".to_owned(),
            os_build: Some("26300".to_owned()),
            locale: None,
            display_scale_percent: None,
        },
        application: TargetApplication {
            name: "app-sintetica.exe".to_owned(),
            version: None,
            executable: Some("app-sintetica.exe".to_owned()),
        },
    }
}

fn frame(rgb: [u8; 3]) -> FrameImage {
    let mut pixels = Vec::with_capacity(4 * 4 * 3);
    for _ in 0..16 {
        pixels.extend_from_slice(&rgb);
    }
    encode_frame(4, 4, &pixels).expect("PNG sintético")
}

fn geometry() -> ScreenRect {
    ScreenRect {
        left: -120,
        top: 80,
        width: 4,
        height: 4,
    }
}

fn click(seq: u64, at_ms: u64, x: u32, y: u32) -> AcceptedClick {
    AcceptedClick {
        at_ms,
        epoch: 1,
        seq,
        button: if seq.is_multiple_of(2) {
            PointerButton::Right
        } else {
            PointerButton::Left
        },
        x,
        y,
        width: 4,
        height: 4,
        hit: if seq.is_multiple_of(2) {
            ClickHit::Target
        } else {
            ClickHit::Child
        },
        geometry: geometry(),
    }
}

fn recorder_with_initial() -> InteractionRecorder {
    InteractionRecorder::new(meta(), Some(frame([255, 0, 0]))).expect("recorder sintético")
}

fn clicks_only(
    built: &super::logic::BuiltInteraction,
) -> Vec<&trace_evidence::interaction::ClickEvent> {
    built
        .session
        .events
        .iter()
        .filter_map(|event| match &event.event {
            InteractionEventKind::Click(click) => Some(click),
            _ => None,
        })
        .collect()
}

#[test]
fn relative_coordinates_reject_points_outside_visible_target() {
    let rect = ScreenRect {
        left: -120,
        top: 80,
        width: 4,
        height: 3,
    };
    assert_eq!(rect.relative_point(-120, 80), Some((0, 0)));
    assert_eq!(rect.relative_point(-117, 82), Some((3, 2)));
    assert_eq!(rect.relative_point(-121, 80), None);
    assert_eq!(rect.relative_point(-117, 83), None);
    assert_eq!(rect.relative_point(-116, 80), None);
    assert_eq!(rect.relative_point(-120, 79), None);
    assert_eq!(
        ScreenRect {
            left: 0,
            top: 0,
            width: 0,
            height: 5,
        }
        .relative_point(0, 0),
        None
    );
}

#[test]
fn initial_and_post_click_captures_link_when_unambiguous() {
    let mut recorder = recorder_with_initial();
    assert!(recorder.initial_capture_available());
    assert_eq!(recorder.screenshots_recorded(), 1);

    recorder
        .record_click(click(1, 150, 2, 3), 450)
        .expect("primer clic");
    assert_eq!(recorder.pending_deadline_ms(), Some(450));
    assert_eq!(recorder.pending_seq(), Some(1));

    let outcome = recorder.complete_after_capture(
        460,
        1,
        Attempt::Captured {
            frame: frame([0, 255, 0]),
            geometry: geometry(),
        },
    );
    assert_eq!(
        outcome,
        AfterCaptureOutcome::Linked(
            trace_evidence::Identifier::new("captura-02").expect("id sintético")
        )
    );
    assert_eq!(recorder.screenshots_recorded(), 2);

    recorder
        .record_click(click(2, 900, 0, 0), 1200)
        .expect("segundo clic");
    recorder.cancel_pending(Status::Stopped);
    recorder.stop(1300, StopReason::User);
    let built = recorder.build().expect("evidencia v0.2 válida");
    built.session.validate().expect("contrato v0.2");
    assert_eq!(built.click_count, 2);
    assert_eq!(built.screenshot_count, 2);

    let clicks = clicks_only(&built);
    assert_eq!(clicks.len(), 2);
    assert_eq!(clicks[0].button, PointerButton::Left);
    assert_eq!(clicks[0].hit, ClickHit::Child);
    assert_eq!((clicks[0].x, clicks[0].y), (2, 3));
    assert_eq!((clicks[0].target_width, clicks[0].target_height), (4, 4));
    assert_eq!(
        clicks[0]
            .before_screenshot_id
            .as_ref()
            .map(|id| id.as_str()),
        Some("captura-01")
    );
    assert_eq!(clicks[0].after_capture.status, Status::Linked);
    assert_eq!(
        clicks[0]
            .after_capture
            .screenshot_id
            .as_ref()
            .map(|id| id.as_str()),
        Some("captura-02")
    );
    assert_eq!(clicks[0].after_capture.captured_at_ms, Some(460));
    assert_eq!(clicks[1].button, PointerButton::Right);
    assert_eq!(clicks[1].hit, ClickHit::Target);
    assert_eq!(
        clicks[1]
            .before_screenshot_id
            .as_ref()
            .map(|id| id.as_str()),
        Some("captura-02")
    );
    assert_eq!(clicks[1].after_capture.status, Status::Stopped);

    let paths: Vec<&str> = built
        .frames
        .iter()
        .map(|frame| frame.relative_path.as_str())
        .collect();
    assert_eq!(
        paths,
        vec!["screenshots/01-inicial.png", "screenshots/02-tras-clic.png"]
    );

    let json = built.session.to_json().expect("JSON v0.2");
    assert!(!json.contains("-120"));
    assert!(!json.contains("\"screen_x\""));
    assert!(!json.contains("\"screen_y\""));
    assert!(!json.contains("\"screen_rect\""));
    assert!(json.contains("\"target_width\": 4"));
    let markdown = built.session.to_markdown().expect("Markdown v0.2");
    assert!(markdown.contains("**Posición relativa:** `x=2, y=3` de `4×4` px"));
    assert!(markdown.contains("**Captura posterior:** `captura-02` en `00:00:00.460`"));
}

#[test]
fn rapid_clicks_mark_previous_capture_ambiguous_and_link_only_latest() {
    let mut recorder = recorder_with_initial();
    recorder.record_click(click(1, 100, 1, 1), 400).unwrap();
    recorder.record_click(click(2, 180, 2, 2), 480).unwrap();

    assert_eq!(
        recorder.complete_after_capture(
            420,
            1,
            Attempt::Captured {
                frame: frame([0, 255, 0]),
                geometry: geometry(),
            }
        ),
        AfterCaptureOutcome::StalePending
    );
    assert_eq!(
        recorder.complete_after_capture(
            500,
            2,
            Attempt::Captured {
                frame: frame([0, 0, 255]),
                geometry: geometry(),
            }
        ),
        AfterCaptureOutcome::Linked(
            trace_evidence::Identifier::new("captura-02").expect("id sintético")
        )
    );
    recorder.stop(600, StopReason::User);
    let built = recorder.build().expect("evidencia válida");
    assert_eq!(built.screenshot_count, 2);
    let clicks = clicks_only(&built);
    assert_eq!(clicks[0].after_capture.status, Status::AmbiguousOverlap);
    assert!(clicks[0].after_capture.screenshot_id.is_none());
    assert!(clicks[0].after_capture.captured_at_ms.is_none());
    assert_eq!(clicks[1].after_capture.status, Status::Linked);
    assert_eq!(
        clicks[1]
            .after_capture
            .screenshot_id
            .as_ref()
            .map(|id| id.as_str()),
        Some("captura-02")
    );
}

#[test]
fn pause_cancels_pending_without_collecting_and_resume_is_marked() {
    let mut recorder = recorder_with_initial();
    recorder.record_click(click(1, 100, 1, 1), 400).unwrap();
    recorder.pause(220);
    assert_eq!(recorder.pending_deadline_ms(), None);
    assert_eq!(
        recorder.complete_after_capture(
            420,
            1,
            Attempt::Captured {
                frame: frame([0, 255, 0]),
                geometry: geometry(),
            }
        ),
        AfterCaptureOutcome::NothingPending
    );
    recorder.resume(700);
    recorder.record_click(click(2, 800, 3, 2), 1100).unwrap();
    recorder.complete_after_capture(
        1120,
        2,
        Attempt::Captured {
            frame: frame([0, 0, 255]),
            geometry: geometry(),
        },
    );
    recorder.stop(1200, StopReason::User);
    let built = recorder.build().expect("evidencia válida");
    assert_eq!(built.screenshot_count, 2);
    let clicks = clicks_only(&built);
    assert_eq!(clicks[0].after_capture.status, Status::Paused);
    assert_eq!(clicks[1].after_capture.status, Status::Linked);
    assert!(built.session.events.iter().any(|event| {
        matches!(
            &event.event,
            InteractionEventKind::Marker(marker)
                if marker.kind == trace_evidence::MarkerKind::Checkpoint
                    && marker.label == "Pausa de observación"
        )
    }));
    assert!(built.session.events.iter().any(|event| {
        matches!(
            &event.event,
            InteractionEventKind::Marker(marker)
                if marker.kind == trace_evidence::MarkerKind::Checkpoint
                    && marker.label == "Reanudación de observación"
        )
    }));
}

#[test]
fn stop_target_closed_and_app_closed_produce_explicit_unlinked_statuses() {
    for (reason, expected_status, expected_label) in [
        (StopReason::User, Status::Stopped, "Fin de la sesión manual"),
        (
            StopReason::TargetClosed,
            Status::TargetClosed,
            "Fin de la sesión manual: objetivo cerrado",
        ),
        (
            StopReason::AppClosed,
            Status::TargetClosed,
            "Fin de la sesión manual: aplicación cerrada",
        ),
    ] {
        let mut recorder = recorder_with_initial();
        recorder.record_click(click(1, 100, 1, 1), 400).unwrap();
        recorder.stop(650, reason);
        let built = recorder.build().expect("evidencia válida");
        let clicks = clicks_only(&built);
        assert_eq!(clicks[0].after_capture.status, expected_status);
        assert!(built.session.events.iter().any(|event| {
            matches!(
                &event.event,
                InteractionEventKind::Marker(marker)
                    if marker.kind == trace_evidence::MarkerKind::End
                        && marker.label == expected_label
            )
        }));
        assert_eq!(built.screenshot_count, 1);
    }
}

#[test]
fn ambiguous_or_failed_post_capture_attempts_are_never_linked() {
    let cases = [
        (
            Attempt::Captured {
                frame: frame([0, 255, 0]),
                geometry: ScreenRect {
                    left: 0,
                    top: 80,
                    width: 4,
                    height: 4,
                },
            },
            Status::WindowChanged,
        ),
        (Attempt::WindowChanged, Status::WindowChanged),
        (Attempt::CaptureFailed, Status::CaptureFailed),
        (Attempt::TargetClosed, Status::TargetClosed),
        (Attempt::Paused, Status::Paused),
        (Attempt::Stopped, Status::Stopped),
        (Attempt::AmbiguousOverlap, Status::AmbiguousOverlap),
    ];
    for (attempt, expected) in cases {
        let mut recorder = recorder_with_initial();
        recorder.record_click(click(1, 100, 1, 1), 400).unwrap();
        let outcome = recorder.complete_after_capture(500, 1, attempt);
        assert_eq!(outcome, AfterCaptureOutcome::Unlinked(expected));
        recorder.stop(600, StopReason::User);
        let built = recorder.build().expect("evidencia válida");
        let clicks = clicks_only(&built);
        assert_eq!(clicks[0].after_capture.status, expected);
        assert!(clicks[0].after_capture.screenshot_id.is_none());
        assert!(clicks[0].after_capture.captured_at_ms.is_none());
        assert_eq!(built.screenshot_count, 1);
    }
}

#[test]
fn invalid_frame_or_dimension_change_is_not_attributed() {
    let mut recorder = recorder_with_initial();
    recorder.record_click(click(1, 100, 1, 1), 400).unwrap();
    let invalid = FrameImage {
        width: 4,
        height: 4,
        png: vec![1, 2, 3],
        sha256: "no-es-sha".to_owned(),
    };
    assert_eq!(
        recorder.complete_after_capture(
            500,
            1,
            Attempt::Captured {
                frame: invalid,
                geometry: geometry(),
            }
        ),
        AfterCaptureOutcome::Unlinked(Status::CaptureFailed)
    );
    recorder.stop(600, StopReason::User);
    let built = recorder.build().expect("evidencia válida");
    assert_eq!(built.screenshot_count, 1);

    let mut recorder = recorder_with_initial();
    recorder.record_click(click(1, 100, 1, 1), 400).unwrap();
    let mut wrong_size = frame([0, 255, 0]);
    wrong_size.width = 5;
    assert_eq!(
        recorder.complete_after_capture(
            500,
            1,
            Attempt::Captured {
                frame: wrong_size,
                geometry: geometry(),
            }
        ),
        AfterCaptureOutcome::Unlinked(Status::WindowChanged)
    );
    recorder.stop(600, StopReason::User);
    let built = recorder.build().expect("evidencia válida");
    assert_eq!(built.screenshot_count, 1);
}

#[test]
fn session_without_initial_capture_stays_valid_and_sanitizes_free_text() {
    let mut session_meta = meta();
    session_meta.title = "Sesión manual · password=sintetico-secreto".to_owned();
    let mut recorder =
        InteractionRecorder::new(session_meta, None).expect("recorder sin captura inicial");
    assert!(!recorder.initial_capture_available());
    recorder.record_click(click(1, 50, 1, 1), 350).unwrap();
    recorder.cancel_pending(Status::Stopped);
    recorder.stop(500, StopReason::User);
    let built = recorder
        .build()
        .expect("evidencia válida sin captura inicial");
    assert_eq!(built.screenshot_count, 0);
    let json = built.session.to_json().expect("JSON v0.2");
    assert!(!json.contains("sintetico-secreto"));
    assert!(json.contains("[REDACTADO]"));
    let clicks = clicks_only(&built);
    assert!(clicks[0].before_screenshot_id.is_none());
    assert_eq!(clicks[0].after_capture.status, Status::Stopped);
}

#[test]
fn click_limit_is_enforced_with_synthetic_clicks() {
    let mut recorder = recorder_with_initial();
    for index in 0..MAX_INTERACTION_CLICKS {
        recorder
            .record_click(
                click(u64::from(index) + 1, u64::from(index) * 2, 0, 0),
                100_000,
            )
            .expect("clic dentro del límite");
        recorder.cancel_pending(Status::Stopped);
    }
    assert_eq!(
        recorder.record_click(click(999_999, 100_000, 0, 0), 200_000),
        Err(RecordClickError::LimitReached)
    );
    recorder.stop(200_000, StopReason::LimitReached);
    let built = recorder.build().expect("evidencia válida en el límite");
    assert_eq!(built.click_count, MAX_INTERACTION_CLICKS);
}

#[test]
fn export_writes_new_bundle_with_png_json_markdown_and_cleans_partial_failures() {
    let base = std::env::temp_dir().join(format!(
        "trace-interaction-unit-{}-{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|duration| duration.as_nanos())
            .unwrap_or(0)
    ));
    fs::create_dir(&base).expect("directorio temporal sintético");

    let mut recorder = recorder_with_initial();
    recorder.record_click(click(1, 150, 2, 1), 450).unwrap();
    recorder.complete_after_capture(
        480,
        1,
        Attempt::Captured {
            frame: frame([0, 255, 0]),
            geometry: geometry(),
        },
    );
    recorder.stop(700, StopReason::User);
    let built = recorder.build().expect("evidencia válida");
    let expected_frames = built.frames.clone();
    let finished = FinishedSession {
        built,
        duration_ms: 700,
    };

    let first = export_bundle(&base, &finished).expect("primera exportación");
    assert_eq!(first.session_id, "TRACE-20261224-101530");
    assert_eq!(first.click_count, 1);
    assert_eq!(first.screenshot_count, 2);
    assert_eq!(first.duration_ms, 700);
    let first_dir = base.join(&first.session_id);
    assert!(first_dir.join("session.json").is_file());
    assert!(first_dir.join("session.md").is_file());
    assert!(first_dir.join("screenshots/01-inicial.png").is_file());
    assert!(first_dir.join("screenshots/02-tras-clic.png").is_file());
    assert_eq!(
        fs::read(first_dir.join("screenshots/01-inicial.png")).unwrap(),
        expected_frames[0].png
    );
    let json = fs::read_to_string(first_dir.join("session.json")).unwrap();
    assert!(json.contains("\"contract_version\": \"0.2\""));
    assert!(json.contains("\"session_id\": \"TRACE-20261224-101530\""));
    assert!(json.contains("\"type\": \"click\""));
    let markdown = fs::read_to_string(first_dir.join("session.md")).unwrap();
    assert!(markdown.contains("![Captura inicial](screenshots/01-inicial.png)"));
    assert!(markdown.contains("screenshots/02-tras-clic.png"));

    let second = export_bundle(&base, &finished).expect("segunda exportación sin sobrescribir");
    assert_eq!(second.session_id, "TRACE-20261224-101530-2");
    assert!(base.join("TRACE-20261224-101530-2/session.json").is_file());
    assert!(base.join("TRACE-20261224-101530/session.json").is_file());

    let mut broken = finished.clone();
    broken.built.frames.pop();
    let error = export_bundle(&base, &broken).expect_err("debe fallar sin frame");
    assert!(error.contains("No se guardó ningún archivo"));
    let bundles: Vec<String> = fs::read_dir(&base)
        .unwrap()
        .filter_map(|entry| entry.ok())
        .map(|entry| entry.file_name().to_string_lossy().into_owned())
        .collect();
    assert_eq!(
        bundles.len(),
        2,
        "no debe quedar una carpeta parcial tras el fallo: {bundles:?}"
    );

    let _ = fs::remove_dir_all(&base);
}

fn raw_button(name: &str) -> super::uia::logic::RawUiaControl {
    super::uia::logic::RawUiaControl {
        automation_id: Some("btnOk".to_owned()),
        control_type_id: 50000,
        name: Some(name.to_owned()),
        is_password: false,
        class_name: Some("Button".to_owned()),
        state: trace_evidence::UiaState {
            enabled: true,
            focused: false,
            selected: false,
            expanded: None,
            checked: None,
            offscreen: false,
            read_only: false,
        },
        bounds: geometry(),
    }
}

fn captured_attempt(
    seq: u64,
    observed_at_ms: u64,
    raw: super::uia::logic::RawUiaControl,
) -> super::uia::UiaAttempt {
    super::uia::UiaAttempt {
        click_seq: seq,
        observed_at_ms,
        target_geometry: geometry(),
        outcome: super::uia::UiaAttemptOutcome::Captured(raw),
    }
}

#[test]
fn uia_recorder_links_click_and_observation_events_and_degrades_missing() {
    use trace_evidence::uia::{UiaCaptureStatus, UiaEventKind, UiaNameOmission};

    let mut recorder = InteractionRecorder::new_with_uia(meta(), Some(frame([255, 0, 0])), true)
        .expect("recorder UIA sintético");
    recorder.record_click(click(1, 150, 2, 1), 450).unwrap();
    recorder.record_click(click(2, 300, 0, 0), 600).unwrap();
    assert!(recorder.record_uia_attempt(captured_attempt(1, 210, raw_button("Guardar"))));
    assert!(!recorder.record_uia_attempt(captured_attempt(1, 220, raw_button("Duplicado"))));
    assert!(!recorder.record_uia_attempt(super::uia::UiaAttempt {
        click_seq: 99,
        observed_at_ms: 230,
        target_geometry: geometry(),
        outcome: super::uia::UiaAttemptOutcome::Degraded(UiaCaptureStatus::Timeout),
    }));
    assert_eq!(recorder.uia_captured_recorded(), 1);
    assert_eq!(recorder.uia_degraded_recorded(), 0);
    recorder.cancel_pending(Status::Stopped);
    recorder.stop(800, StopReason::User);

    let built = recorder.build().expect("evidencia v0.3 válida");
    assert_eq!(built.uia_captured_count, 1);
    assert_eq!(built.uia_degraded_count, 1);
    assert_eq!(
        built.session.contract_version,
        trace_evidence::interaction::InteractionContractVersion::V0_2
    );
    let uia = built.uia_session.as_ref().expect("sesión UIA v0.3");
    uia.validate().expect("contrato v0.3");

    let mut clicks = Vec::new();
    let mut observations = Vec::new();
    for event in &uia.events {
        match &event.event {
            UiaEventKind::Click(click) => {
                let observation_id = click
                    .uia_observation_id
                    .as_ref()
                    .expect("clic con observación referenciada")
                    .clone();
                clicks.push((event.event_id.clone(), event.at_ms, observation_id));
            }
            UiaEventKind::UiaObservation(observation) => {
                observations.push((event.event_id.clone(), event.at_ms, observation.clone()));
            }
            _ => {}
        }
    }
    assert_eq!(clicks.len(), 2);
    assert_eq!(observations.len(), 2);
    for (click_id, click_at, observation_id) in &clicks {
        let (obs_id, obs_at, observation) = observations
            .iter()
            .find(|(obs_id, _, _)| obs_id == observation_id)
            .expect("observación recíproca");
        assert_eq!(&observation.click_event_id, click_id);
        assert_eq!(obs_id, observation_id);
        assert!(*obs_at >= *click_at);
    }
    let first = &observations[0].2;
    assert_eq!(first.status, UiaCaptureStatus::Captured);
    let control = first.control.as_ref().expect("control capturado");
    assert_eq!(control.control_type, "Button");
    assert_eq!(control.automation_id.as_deref(), Some("btnOk"));
    assert_eq!(control.name.as_deref(), Some("Guardar"));
    assert_eq!(control.name_omitted, None);
    assert_eq!((control.rect.x, control.rect.y), (0, 0));
    assert_eq!((control.rect.width, control.rect.height), (4, 4));

    let second = &observations[1].2;
    assert_eq!(second.status, UiaCaptureStatus::Stopped);
    assert!(second.control.is_none());
    assert_eq!(second.control.as_ref().and_then(|c| c.name_omitted), None);
    let _ = UiaNameOmission::PasswordField;

    let json = uia.to_json().expect("JSON v0.3");
    assert!(json.contains("\"contract_version\": \"0.3\""));
    assert!(!json.contains("\"value\""));
    assert!(!json.contains("-120"));
    assert!(json.contains("\"click_event_id\""));
    assert!(json.contains("\"uia_observation_id\""));
    let markdown = uia.to_markdown().expect("Markdown v0.3");
    assert!(markdown.contains("**Estado UIA:** capturado"));
    assert!(markdown.contains("**Estado UIA:** no disponible (`stopped`)"));
}

#[test]
fn uia_v03_export_writes_bundle_and_excludes_password_text() {
    use trace_evidence::uia::{UiaCaptureStatus, UiaEventKind, UiaNameOmission};

    let mut recorder = InteractionRecorder::new_with_uia(meta(), Some(frame([255, 0, 0])), true)
        .expect("recorder UIA sintético");
    recorder.record_click(click(1, 100, 1, 1), 400).unwrap();
    let mut raw = raw_button("password=secreto-sintetico");
    raw.control_type_id = 50004;
    raw.is_password = true;
    raw.class_name = Some("Edit".to_owned());
    raw.automation_id = Some("token=valor-sintetico".to_owned());
    assert!(recorder.record_uia_attempt(captured_attempt(1, 150, raw)));
    recorder.cancel_pending(Status::Stopped);
    recorder.stop(500, StopReason::User);
    let built = recorder.build().expect("evidencia v0.3 válida");
    let uia = built.uia_session.as_ref().expect("sesión UIA");
    let json = uia.to_json().expect("JSON v0.3");
    assert!(!json.contains("secreto-sintetico"));
    assert!(!json.contains("valor-sintetico"));
    assert!(!json.contains("\"value\""));
    let control = uia
        .events
        .iter()
        .find_map(|event| match &event.event {
            UiaEventKind::UiaObservation(observation)
                if observation.status == UiaCaptureStatus::Captured =>
            {
                observation.control.as_ref()
            }
            _ => None,
        })
        .expect("control capturado");
    assert_eq!(control.name, None);
    assert_eq!(control.name_omitted, Some(UiaNameOmission::PasswordField));
    assert_eq!(control.automation_id, None);

    let base = std::env::temp_dir().join(format!(
        "trace-uia-unit-{}-{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|duration| duration.as_nanos())
            .unwrap_or(0)
    ));
    fs::create_dir(&base).expect("directorio temporal sintético");
    let finished = FinishedSession {
        built,
        duration_ms: 500,
    };
    let exported = export_bundle(&base, &finished).expect("exportación v0.3");
    assert_eq!(exported.contract_version, "0.3");
    assert_eq!(exported.uia_observation_count, 1);
    assert_eq!(exported.uia_captured_count, 1);
    assert_eq!(exported.uia_degraded_count, 0);
    let dir = base.join(&exported.session_id);
    let json_file = fs::read_to_string(dir.join("session.json")).unwrap();
    let md_file = fs::read_to_string(dir.join("session.md")).unwrap();
    assert!(json_file.contains("\"contract_version\": \"0.3\""));
    assert!(json_file.contains("\"name_omitted\": \"password_field\""));
    assert!(!json_file.contains("secreto-sintetico"));
    assert!(!md_file.contains("secreto-sintetico"));
    assert!(md_file.contains("password_field"));
    assert!(dir.join("screenshots/01-inicial.png").is_file());
    let _ = fs::remove_dir_all(&base);
}

#[test]
fn uia_disabled_keeps_v02_evidence_and_ignores_uia_attempts() {
    let mut recorder = recorder_with_initial();
    recorder.record_click(click(1, 100, 1, 1), 400).unwrap();
    assert!(!recorder.record_uia_attempt(captured_attempt(1, 120, raw_button("Ignorado"))));
    recorder.cancel_pending(Status::Stopped);
    recorder.stop(500, StopReason::User);
    let built = recorder.build().expect("evidencia v0.2");
    assert!(built.uia_session.is_none());
    assert_eq!(built.uia_captured_count, 0);
    assert_eq!(built.uia_degraded_count, 0);
    assert!(built.session.to_json().unwrap().contains("\"0.2\""));
    assert!(!built.session.to_json().unwrap().contains("uia_observation"));
}

#[test]
fn uia_degraded_statuses_are_preserved_without_control() {
    use trace_evidence::uia::{UiaCaptureStatus, UiaEventKind};

    for status in [
        UiaCaptureStatus::Timeout,
        UiaCaptureStatus::Unsupported,
        UiaCaptureStatus::TargetChanged,
        UiaCaptureStatus::ProviderError,
        UiaCaptureStatus::QueueFull,
    ] {
        let mut recorder =
            InteractionRecorder::new_with_uia(meta(), Some(frame([0, 255, 0])), true)
                .expect("recorder UIA sintético");
        recorder.record_click(click(1, 100, 1, 1), 400).unwrap();
        assert!(recorder.record_uia_attempt(super::uia::UiaAttempt {
            click_seq: 1,
            observed_at_ms: 130,
            target_geometry: geometry(),
            outcome: super::uia::UiaAttemptOutcome::Degraded(status),
        }));
        recorder.cancel_pending(Status::Stopped);
        recorder.stop(500, StopReason::User);
        let built = recorder.build().expect("evidencia degradada válida");
        assert_eq!(built.uia_captured_count, 0);
        assert_eq!(built.uia_degraded_count, 1);
        let uia = built.uia_session.as_ref().expect("sesión UIA");
        let observation = uia
            .events
            .iter()
            .find_map(|event| match &event.event {
                UiaEventKind::UiaObservation(observation) => Some(observation),
                _ => None,
            })
            .expect("observación");
        assert_eq!(observation.status, status);
        assert!(observation.control.is_none());
        let json = uia.to_json().unwrap();
        assert!(json.contains(&format!("\"status\": \"{}\"", status.as_str())));
        assert!(!json.contains("\"control\""));
    }
}

#[test]
fn uia_timeout_is_preserved_and_late_capture_is_discarded() {
    use trace_evidence::uia::{UiaCaptureStatus, UiaEventKind};

    let mut recorder = InteractionRecorder::new_with_uia(meta(), Some(frame([0, 0, 255])), true)
        .expect("recorder UIA sintético");
    recorder.record_click(click(1, 100, 1, 1), 400).unwrap();
    assert!(recorder.record_uia_attempt(super::uia::UiaAttempt {
        click_seq: 1,
        observed_at_ms: 600,
        target_geometry: geometry(),
        outcome: super::uia::UiaAttemptOutcome::Degraded(UiaCaptureStatus::Timeout),
    }));
    assert!(
        !recorder.record_uia_attempt(captured_attempt(1, 700, raw_button("Tardío"))),
        "una captura posterior al timeout debe descartarse"
    );
    assert_eq!(recorder.uia_captured_recorded(), 0);
    assert_eq!(recorder.uia_degraded_recorded(), 1);
    recorder.cancel_pending(Status::Stopped);
    recorder.stop(800, StopReason::User);

    let built = recorder.build().expect("evidencia con timeout válida");
    assert_eq!(built.uia_captured_count, 0);
    assert_eq!(built.uia_degraded_count, 1);
    let uia = built.uia_session.as_ref().expect("sesión UIA");
    uia.validate().expect("contrato v0.3");
    let observation = uia
        .events
        .iter()
        .find_map(|event| match &event.event {
            UiaEventKind::UiaObservation(observation) => Some(observation),
            _ => None,
        })
        .expect("observación UIA");
    assert_eq!(observation.status, UiaCaptureStatus::Timeout);
    assert!(observation.control.is_none());
}

struct BlockingFeedbackProvider {
    started: mpsc::Sender<()>,
    finished: mpsc::Sender<()>,
    release: mpsc::Receiver<()>,
}

impl super::uia::UiaProvider for BlockingFeedbackProvider {
    fn query(&mut self, _request: &super::uia::UiaRequest) -> super::uia::UiaAttemptOutcome {
        let _ = self.started.send(());
        let _ = self.release.recv();
        let _ = self.finished.send(());
        super::uia::UiaAttemptOutcome::Captured(raw_button("Tardío"))
    }
}

#[test]
fn uia_feedback_is_observable_while_post_capture_is_blocked() {
    use std::sync::atomic::Ordering;
    use std::sync::Arc;
    use std::time::{Duration, Instant};

    use trace_evidence::uia::{UiaCaptureStatus, UiaEventKind};

    let base = Instant::now();
    let timeout_ms = super::uia::UIA_QUERY_TIMEOUT_MS;
    assert_eq!(timeout_ms, 500);

    let (uia_started_tx, uia_started_rx) = mpsc::channel();
    let (uia_finished_tx, uia_finished_rx) = mpsc::channel();
    let (release_uia_tx, release_uia_rx) = mpsc::channel();
    let (runtime, notice) =
        super::uia::UiaRuntime::start_with_provider(base, timeout_ms, 4, move || {
            Ok(Box::new(BlockingFeedbackProvider {
                started: uia_started_tx,
                finished: uia_finished_tx,
                release: release_uia_rx,
            }) as Box<dyn super::uia::UiaProvider>)
        });
    assert!(notice.is_none(), "runtime sintético sin aviso: {notice:?}");

    let recorder = InteractionRecorder::new_with_uia(meta(), Some(frame([255, 0, 0])), true)
        .expect("recorder UIA sintético");
    let shared = Arc::new(super::SharedSession::new(
        0x1234, 42, base, true, true, None,
    ));
    super::attach_uia_feedback(&runtime, &shared);
    let observable = Arc::clone(&shared);

    let (control_tx, control_rx) = mpsc::channel();
    let (click_tx, click_rx) = mpsc::sync_channel(4);
    let (capture_started_tx, capture_started_rx) = mpsc::channel();
    let (capture_finished_tx, capture_finished_rx) = mpsc::channel();
    let (release_capture_tx, release_capture_rx) = mpsc::channel::<()>();
    let platform = super::WorkerPlatform {
        open_process: |_| -> Option<super::ProcessWatch> { None },
        target_liveness: |_hwnd: usize, _pid: u32, _process: &mut Option<super::ProcessWatch>| {
            super::TargetLiveness::Alive
        },
        capture_after_target: move |_hwnd: usize, _pid: u32, _geometry: ScreenRect| {
            let _ = capture_started_tx.send(());
            let _ = release_capture_rx.recv();
            let _ = capture_finished_tx.send(());
            Attempt::CaptureFailed
        },
        indicator_set: |_state: super::IndicatorState| {},
        stop_hook_thread: |_shared: &super::SharedSession| {},
    };
    let (worker_done_tx, worker_done_rx) = mpsc::channel();
    let worker = std::thread::spawn(move || {
        super::run_worker_with(
            recorder,
            shared,
            control_rx,
            click_rx,
            Some(runtime),
            platform,
        );
        let _ = worker_done_tx.send(());
    });

    let submitted_at = Instant::now();
    observable.latest_click_seq.store(1, Ordering::Release);
    click_tx.send(click(1, 0, 1, 1)).expect("clic sintético");
    assert!(
        uia_started_rx.recv_timeout(Duration::from_secs(1)).is_ok(),
        "el proveedor UIA debe iniciar la consulta bloqueada"
    );
    assert!(
        capture_started_rx
            .recv_timeout(Duration::from_secs(1))
            .is_ok(),
        "la captura posterior debe quedar bloqueada"
    );
    assert!(
        capture_finished_rx.try_recv().is_err(),
        "la captura debe seguir retenida durante la comprobación"
    );

    let wait_deadline = Instant::now() + Duration::from_secs(2);
    while observable.uia_degraded.load(Ordering::Acquire) != 1 {
        assert!(
            Instant::now() < wait_deadline,
            "el aviso y el contador UIA no se actualizaron con la captura bloqueada"
        );
        std::thread::sleep(Duration::from_millis(5));
    }
    let feedback_elapsed = submitted_at.elapsed();
    assert!(
        feedback_elapsed >= Duration::from_millis(timeout_ms.saturating_sub(50)),
        "el aviso UIA no debe adelantarse al plazo: {feedback_elapsed:?}"
    );
    assert!(
        feedback_elapsed < Duration::from_millis(1500),
        "el aviso UIA debe ser puntual aunque la captura siga bloqueada: {feedback_elapsed:?}"
    );
    assert_eq!(observable.uia_captured.load(Ordering::Acquire), 0);
    assert_eq!(observable.clicks.load(Ordering::Acquire), 1);
    let visible_notice = observable
        .notice
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
        .clone();
    assert!(
        visible_notice
            .as_deref()
            .is_some_and(|text| text.contains("observación UIA")),
        "aviso visible ausente o tardío: {visible_notice:?}"
    );
    assert!(
        capture_finished_rx.try_recv().is_err(),
        "la captura debe seguir bloqueada cuando el estado UIA ya es observable"
    );

    release_capture_tx.send(()).expect("liberar captura");
    release_uia_tx.send(()).expect("liberar proveedor UIA");
    assert!(
        capture_finished_rx
            .recv_timeout(Duration::from_secs(1))
            .is_ok(),
        "la captura debe liberarse tras la comprobación"
    );
    assert!(
        uia_finished_rx.recv_timeout(Duration::from_secs(1)).is_ok(),
        "la consulta UIA tardía debe terminar y descartarse"
    );

    let stop_at_ms = observable.elapsed_ms();
    control_tx
        .send(super::ControlCommand::Stop {
            at_ms: stop_at_ms,
            reason: StopReason::User,
        })
        .expect("detener sesión sintética");
    worker_done_rx
        .recv_timeout(Duration::from_secs(3))
        .expect("el worker debe detenerse sin esperar al proveedor bloqueado");
    worker.join().expect("worker sintético");

    assert_eq!(
        observable.state.load(Ordering::Acquire),
        super::STATE_STOPPED
    );
    assert_eq!(observable.uia_degraded.load(Ordering::Acquire), 1);
    assert_eq!(observable.uia_captured.load(Ordering::Acquire), 0);
    let finished_guard = observable
        .finished
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    let finished = finished_guard.as_ref().expect("evidencia sintética final");
    assert_eq!(finished.built.click_count, 1);
    assert_eq!(finished.built.screenshot_count, 1);
    assert_eq!(finished.built.uia_captured_count, 0);
    assert_eq!(finished.built.uia_degraded_count, 1);
    let uia = finished
        .built
        .uia_session
        .as_ref()
        .expect("sesión UIA v0.3");
    let observation = uia
        .events
        .iter()
        .find_map(|event| match &event.event {
            UiaEventKind::UiaObservation(observation) => Some(observation),
            _ => None,
        })
        .expect("observación UIA asociada");
    assert_eq!(observation.status, UiaCaptureStatus::Timeout);
    assert!(observation.control.is_none());
    let json = uia.to_json().expect("JSON UIA sintético");
    assert!(
        !json.contains("Tardío"),
        "la captura tardía debe descartarse"
    );
    assert!(json.contains("\"status\": \"timeout\""));
}

#[test]
fn uia_stop_marks_pending_as_stopped_within_bounded_grace() {
    use std::sync::atomic::Ordering;
    use std::sync::Arc;
    use std::time::{Duration, Instant};

    use trace_evidence::uia::{UiaCaptureStatus, UiaEventKind};

    let base = Instant::now();
    let timeout_ms = 2_000;
    let (uia_started_tx, uia_started_rx) = mpsc::channel();
    let (uia_finished_tx, uia_finished_rx) = mpsc::channel();
    let (release_uia_tx, release_uia_rx) = mpsc::channel();
    let (runtime, notice) =
        super::uia::UiaRuntime::start_with_provider(base, timeout_ms, 4, move || {
            Ok(Box::new(BlockingFeedbackProvider {
                started: uia_started_tx,
                finished: uia_finished_tx,
                release: release_uia_rx,
            }) as Box<dyn super::uia::UiaProvider>)
        });
    assert!(notice.is_none(), "runtime sintético sin aviso: {notice:?}");

    let recorder = InteractionRecorder::new_with_uia(meta(), Some(frame([0, 255, 0])), true)
        .expect("recorder UIA sintético");
    let shared = Arc::new(super::SharedSession::new(
        0x1234, 42, base, true, true, None,
    ));
    super::attach_uia_feedback(&runtime, &shared);
    let observable = Arc::clone(&shared);

    let (control_tx, control_rx) = mpsc::channel();
    let (click_tx, click_rx) = mpsc::sync_channel(4);
    let platform = super::WorkerPlatform {
        open_process: |_| -> Option<super::ProcessWatch> { None },
        target_liveness: |_hwnd: usize, _pid: u32, _process: &mut Option<super::ProcessWatch>| {
            super::TargetLiveness::Alive
        },
        capture_after_target: |_hwnd: usize, _pid: u32, _geometry: ScreenRect| {
            Attempt::CaptureFailed
        },
        indicator_set: |_state: super::IndicatorState| {},
        stop_hook_thread: |_shared: &super::SharedSession| {},
    };
    let (worker_done_tx, worker_done_rx) = mpsc::channel();
    let worker = std::thread::spawn(move || {
        super::run_worker_with(
            recorder,
            shared,
            control_rx,
            click_rx,
            Some(runtime),
            platform,
        );
        let _ = worker_done_tx.send(());
    });

    observable.latest_click_seq.store(1, Ordering::Release);
    click_tx.send(click(1, 0, 1, 1)).expect("clic sintético");
    assert!(
        uia_started_rx.recv_timeout(Duration::from_secs(1)).is_ok(),
        "el proveedor UIA debe iniciar la consulta bloqueada"
    );
    let stop_sent_at = Instant::now();
    control_tx
        .send(super::ControlCommand::Stop {
            at_ms: observable.elapsed_ms(),
            reason: StopReason::User,
        })
        .expect("detener sesión sintética");
    worker_done_rx
        .recv_timeout(Duration::from_secs(2))
        .expect("el worker debe cerrar con una gracia acotada");
    assert!(
        stop_sent_at.elapsed() < Duration::from_millis(1_200),
        "la parada no debe esperar al proveedor bloqueado: {:?}",
        stop_sent_at.elapsed()
    );
    worker.join().expect("worker sintético");

    release_uia_tx.send(()).expect("liberar proveedor UIA");
    assert!(
        uia_finished_rx.recv_timeout(Duration::from_secs(1)).is_ok(),
        "la consulta UIA tardía debe terminar y descartarse"
    );

    assert_eq!(
        observable.state.load(Ordering::Acquire),
        super::STATE_STOPPED
    );
    assert_eq!(observable.uia_degraded.load(Ordering::Acquire), 1);
    assert_eq!(observable.uia_captured.load(Ordering::Acquire), 0);
    let finished_guard = observable
        .finished
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    let finished = finished_guard.as_ref().expect("evidencia sintética final");
    assert_eq!(finished.built.uia_captured_count, 0);
    assert_eq!(finished.built.uia_degraded_count, 1);
    let uia = finished
        .built
        .uia_session
        .as_ref()
        .expect("sesión UIA v0.3");
    let observation = uia
        .events
        .iter()
        .find_map(|event| match &event.event {
            UiaEventKind::UiaObservation(observation) => Some(observation),
            _ => None,
        })
        .expect("observación UIA asociada");
    assert_eq!(observation.status, UiaCaptureStatus::Stopped);
    assert!(observation.control.is_none());
    let json = uia.to_json().expect("JSON UIA sintético");
    assert!(
        !json.contains("Tardío"),
        "la respuesta tardía no debe entrar en la evidencia"
    );
    assert!(json.contains("\"status\": \"stopped\""));
}
