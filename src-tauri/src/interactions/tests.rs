use std::fs;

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
