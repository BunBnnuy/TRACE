mod common;

use base64::Engine as _;
use common::{
    click_after, clock_at, default_enabled_buffer, enabled_buffer, id, inactive_buffer, screenshot,
    target, ts, uia_degraded, T0,
};
use trace_evidence::uia::{UiaCaptureStatus, UiaEventKind};
use trace_replay_buffer::{
    ClickInput, EnableOptions, MarkRequest, ReplayBuffer, ReplayConfig, ReplayError,
    ReplaySnapshot, ScreenshotInput, SimulatedClock, SnapshotEvidence,
};

fn deterministic_scenario() -> ReplaySnapshot {
    // El reloj parte de un valor absoluto arbitrario: los offsets deben ser
    // relativos al origen del segmento, no al valor bruto del reloj.
    let clock = clock_at(10_000);
    let mut buffer = default_enabled_buffer(&clock);
    let before = buffer
        .capture_screenshot(screenshot(16, 16, 7))
        .expect("captura inicial");
    clock.advance_ms(250);
    let mut click_input = click_after(Some(before));
    click_input.target_width = 16;
    click_input.target_height = 16;
    click_input.x = 4;
    click_input.y = 4;
    let click = buffer.record_click(click_input).expect("clic");
    clock.advance_ms(50);
    buffer
        .record_uia_observation(click, uia_degraded(UiaCaptureStatus::Timeout))
        .expect("UIA");
    clock.advance_ms(100);
    let after = buffer
        .capture_screenshot(screenshot(16, 16, 8))
        .expect("captura posterior");
    buffer.link_after_capture(click, after).expect("vínculo");
    clock.advance_ms(100);
    let _ = buffer
        .mark(MarkRequest::new("Escenario determinista").with_post_context_ms(300))
        .expect("marcar");
    clock.advance_ms(200);
    let _ = buffer
        .capture_screenshot(screenshot(16, 16, 9))
        .expect("captura en contexto");
    clock.advance_ms(100);
    let _ = buffer
        .capture_screenshot(screenshot(16, 16, 10))
        .expect("captura en el plazo exacto");
    buffer.export_snapshot().expect("exportar")
}

#[test]
fn identical_simulated_runs_produce_identical_bytes_and_offsets() {
    let first = deterministic_scenario();
    let second = deterministic_scenario();
    assert_eq!(first, second);
    assert_eq!(
        first.to_json().expect("JSON 1"),
        second.to_json().expect("JSON 2")
    );
    assert_eq!(
        first.evidence_json().expect("evidencia 1"),
        second.evidence_json().expect("evidencia 2")
    );
    assert_eq!(
        first.evidence_markdown().expect("markdown 1"),
        second.evidence_markdown().expect("markdown 2")
    );

    assert_eq!(first.range.started_at_ms, 0);
    assert_eq!(first.range.marked_at_ms, 500);
    assert_eq!(first.range.ended_at_ms, 800);
    assert_eq!(first.marker.post_context_requested_ms, 300);
    assert_eq!(first.marker.post_context_captured_ms, 300);
    assert_eq!(first.screenshots.len(), 4);
    assert_eq!(
        first.screenshot_ids(),
        vec!["shot-000001", "shot-000003", "shot-000005", "shot-000006"]
    );
    let SnapshotEvidence::V0_3(session) = &first.evidence else {
        panic!("v0.3");
    };
    let at_times: Vec<u64> = session.events.iter().map(|event| event.at_ms).collect();
    assert_eq!(at_times, vec![0, 0, 250, 300, 400, 500, 700, 800, 800]);
    let observation_positions: Vec<(usize, u64)> = session
        .events
        .iter()
        .enumerate()
        .filter_map(|(index, event)| match event.event {
            UiaEventKind::UiaObservation(_) => Some((index, event.at_ms)),
            _ => None,
        })
        .collect();
    assert_eq!(observation_positions, vec![(3, 300)]);
}

trait SnapshotIdsForTest {
    fn screenshot_ids(&self) -> Vec<&str>;
}

impl SnapshotIdsForTest for ReplaySnapshot {
    fn screenshot_ids(&self) -> Vec<&str> {
        self.screenshots
            .iter()
            .map(|screenshot| screenshot.screenshot_id.as_str())
            .collect()
    }
}

#[test]
fn public_inputs_config_and_requests_roundtrip_through_json() {
    let default_config: ReplayConfig = serde_json::from_str("{}").expect("defaults");
    assert_eq!(default_config, ReplayConfig::default());
    let partial: ReplayConfig = serde_json::from_str(r#"{"duration_ms":5000}"#).expect("parcial");
    assert_eq!(partial.duration_ms, 5_000);
    assert_eq!(partial.max_bytes, ReplayConfig::default().max_bytes);
    assert!(serde_json::from_str::<ReplayConfig>(r#"{"desconocido":1}"#).is_err());

    let request = MarkRequest::new("Fallo")
        .with_post_context_ms(250)
        .with_session_id(id("sesion-sintetica"));
    let request_json = serde_json::to_string(&request).unwrap();
    assert_eq!(
        serde_json::from_str::<MarkRequest>(&request_json).unwrap(),
        request
    );
    assert_eq!(
        serde_json::from_str::<MarkRequest>("{}").unwrap(),
        MarkRequest::default()
    );

    let png = common::png_bytes(8, 8, 2);
    let input = ScreenshotInput::new(png.clone()).with_caption("Breve");
    let value = serde_json::to_value(&input).unwrap();
    assert!(value["png"].is_string(), "el PNG viaja en base64");
    assert_eq!(value["caption"], "Breve");
    let decoded = base64::engine::general_purpose::STANDARD
        .decode(value["png"].as_str().unwrap())
        .unwrap();
    assert_eq!(decoded, png);
    assert_eq!(
        serde_json::from_value::<ScreenshotInput>(value.clone()).unwrap(),
        input
    );
    let mut broken = value;
    broken["png"] = serde_json::json!("no-base64-@@");
    assert!(serde_json::from_value::<ScreenshotInput>(broken).is_err());

    let target = target();
    let options = EnableOptions::new(target.clone(), ts(T0));
    let options_json = serde_json::to_string(&options).unwrap();
    assert_eq!(
        serde_json::from_str::<EnableOptions>(&options_json).unwrap(),
        options
    );

    let clock = clock_at(0);
    let mut buffer = enabled_buffer(&clock, ReplayConfig::default());
    let token = buffer
        .capture_screenshot(ScreenshotInput::new(png.clone()))
        .expect("captura");
    let token_json = serde_json::to_string(&token).unwrap();
    assert_eq!(
        serde_json::from_str::<trace_replay_buffer::ScreenshotToken>(&token_json).unwrap(),
        token
    );
    let click = ClickInput {
        button: trace_evidence::interaction::PointerButton::Right,
        x: 1,
        y: 2,
        target_width: 10,
        target_height: 10,
        hit: trace_evidence::interaction::ClickHit::Target,
        before_screenshot: Some(token),
    };
    let click_json = serde_json::to_string(&click).unwrap();
    assert_eq!(
        serde_json::from_str::<ClickInput>(&click_json).unwrap(),
        click
    );
    assert_eq!(
        serde_json::from_str::<ScreenshotInput>(r#"{"png":""}"#).unwrap(),
        ScreenshotInput::new(Vec::new())
    );

    let _ = buffer;
    assert_eq!(target.target_id.as_str(), "objetivo-uno");
}

#[test]
fn snapshot_serializes_as_a_tauri_friendly_value_with_base64_pngs() {
    let snapshot = deterministic_scenario();
    let value = serde_json::to_value(&snapshot).expect("valor IPC");
    assert_eq!(value["snapshot_version"], "1");
    assert_eq!(value["evidence"]["contract_version"], "0.3");
    assert!(value["evidence"]["session"].is_object());
    assert_eq!(value["evidence"]["session"]["session_id"], "replay-000001");
    assert_eq!(value["screenshots"].as_array().unwrap().len(), 4);
    let first_png = value["screenshots"][0]["png"].as_str().unwrap();
    assert_eq!(
        base64::engine::general_purpose::STANDARD
            .decode(first_png)
            .unwrap(),
        common::png_bytes(16, 16, 7)
    );
    assert!(value.get("png").is_none());
    let reparsed: ReplaySnapshot = serde_json::from_value(value).expect("deserializar directo");
    assert_eq!(reparsed, snapshot);
    reparsed
        .validate()
        .expect("validación explícita tras Serde");
    let translated_to_session = match &reparsed.evidence {
        SnapshotEvidence::V0_3(session) => session.to_json().expect("export real"),
        SnapshotEvidence::V0_2(_) => unreachable!(),
    };
    assert_eq!(translated_to_session, reparsed.evidence_json().unwrap());
}

#[test]
fn simulated_clock_is_shared_advances_deterministically_and_saturates() {
    let first = SimulatedClock::new(100);
    let second = first.clone();
    assert_eq!(first.now_ms(), 100);
    assert_eq!(first.advance_ms(25), 125);
    assert_eq!(second.now_ms(), 125);
    second.set_ms(7);
    assert_eq!(first.now_ms(), 7);

    let near_end = SimulatedClock::new(u64::MAX - 5);
    assert_eq!(near_end.advance_ms(10), u64::MAX);
    assert_eq!(near_end.advance_ms(10), u64::MAX);

    let clock = clock_at(0);
    let buffer = inactive_buffer(ReplayConfig::default(), &clock);
    assert!(!buffer.is_enabled());
}

#[test]
fn buffers_and_errors_have_stable_codes_and_types_are_send() {
    fn assert_send<T: Send>() {}
    assert_send::<ReplayBuffer>();
    assert_send::<ReplaySnapshot>();
    assert_send::<ReplayError>();

    let cases = [
        (ReplayError::AlreadyEnabled, "already_enabled"),
        (ReplayError::NotEnabled, "not_enabled"),
        (ReplayError::Paused, "paused"),
        (ReplayError::MarkerAlreadyPending, "marker_already_pending"),
        (ReplayError::NoPendingMarker, "no_pending_marker"),
        (ReplayError::InvalidPng, "invalid_png"),
        (ReplayError::Serialization, "serialization"),
    ];
    for (error, code) in cases {
        assert_eq!(error.code(), code);
        assert!(!error.to_string().is_empty());
    }
}
