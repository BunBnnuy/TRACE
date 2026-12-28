mod common;

use common::{
    click_after, clock_at, control_button, default_enabled_buffer, enabled_buffer, id, png_bytes,
    screenshot, ts, uia_captured, uia_degraded,
};
use trace_evidence::interaction::{
    export_interaction_json, export_interaction_markdown, AfterCaptureInfo, AfterCaptureStatus,
    InteractionEventKind,
};
use trace_evidence::uia::{
    export_uia_json, export_uia_markdown, UiaCaptureStatus, UiaControl, UiaControlRect,
    UiaEventKind, UiaNameOmission,
};
use trace_evidence::{MarkerKind, Sha256Digest};
use trace_replay_buffer::{
    MarkRequest, ReplayError, ReplaySnapshot, ReplayState, SnapshotEvidence, UiaObservationInput,
};

fn sample_v03_snapshot() -> ReplaySnapshot {
    let clock = clock_at(0);
    let mut buffer = default_enabled_buffer(&clock);
    let before = buffer
        .capture_screenshot(screenshot(200, 120, 1))
        .expect("captura inicial");
    clock.advance_ms(100);
    let click = buffer
        .record_click(click_after(Some(before)))
        .expect("clic");
    clock.advance_ms(50);
    buffer
        .record_uia_observation(click, uia_captured(control_button()))
        .expect("UIA");
    clock.advance_ms(50);
    let after = buffer
        .capture_screenshot(screenshot(200, 120, 2))
        .expect("captura posterior");
    buffer
        .link_after_capture(click, after)
        .expect("vincular posterior");
    clock.advance_ms(100);
    let _ = buffer
        .mark(MarkRequest::new("Fallo con UIA"))
        .expect("marcar");
    buffer.export_snapshot().expect("exportar")
}

#[test]
fn v02_snapshot_reuses_real_interaction_contract_and_exports_deterministically() {
    let clock = clock_at(0);
    let mut buffer = default_enabled_buffer(&clock);
    let first = buffer
        .capture_screenshot(screenshot(200, 120, 1).with_caption("Antes"))
        .expect("captura 1");
    clock.advance_ms(100);
    let first_click = buffer
        .record_click(click_after(Some(first)))
        .expect("clic 1");
    clock.advance_ms(50);
    let second = buffer
        .capture_screenshot(screenshot(200, 120, 2))
        .expect("captura 2");
    buffer
        .link_after_capture(first_click, second)
        .expect("vincular captura posterior");
    clock.advance_ms(50);
    let second_click = buffer
        .record_click(click_after(Some(second)))
        .expect("clic 2");
    buffer
        .resolve_after_capture_unlinked(second_click, AfterCaptureStatus::CaptureFailed)
        .expect("resolver no vinculada");
    clock.advance_ms(100);
    let _ = buffer.mark(MarkRequest::new("Fallo v0.2")).expect("marcar");
    let snapshot = buffer.export_snapshot().expect("exportar");

    assert_eq!(snapshot.contract_version(), "0.2");
    let SnapshotEvidence::V0_2(session) = &snapshot.evidence else {
        panic!("se esperaba contrato v0.2");
    };
    assert_eq!(session.session_id, snapshot.session_id);
    assert_eq!(session.captured_at, snapshot.captured_at);
    assert_eq!(session.screenshots.len(), 2);
    assert_eq!(session.screenshots[0].id, id("shot-000001"));
    assert_eq!(
        session.screenshots[0].path.as_str(),
        "screenshots/shot-000001.png"
    );
    assert_eq!(session.screenshots[0].caption.as_deref(), Some("Antes"));
    assert_eq!(
        session.screenshots[1].path.as_str(),
        "screenshots/shot-000003.png"
    );
    assert_eq!(session.title, "Captura retroactiva · Fallo v0.2");

    let at_times: Vec<u64> = session.events.iter().map(|event| event.at_ms).collect();
    assert_eq!(at_times, vec![0, 0, 100, 150, 200, 300, 300]);
    assert!(matches!(
        session.events.first().map(|event| &event.event),
        Some(InteractionEventKind::Marker(marker)) if marker.kind == MarkerKind::Start
    ));
    assert!(matches!(
        session.events.last().map(|event| &event.event),
        Some(InteractionEventKind::Marker(marker)) if marker.kind == MarkerKind::End
    ));

    let clicks: Vec<_> = session
        .events
        .iter()
        .filter_map(|event| match &event.event {
            InteractionEventKind::Click(click) => Some(click),
            _ => None,
        })
        .collect();
    assert_eq!(clicks.len(), 2);
    assert_eq!(clicks[0].before_screenshot_id, Some(id("shot-000001")));
    assert_eq!(
        clicks[0].after_capture,
        AfterCaptureInfo {
            status: AfterCaptureStatus::Linked,
            screenshot_id: Some(id("shot-000003")),
            captured_at_ms: Some(150),
        }
    );
    assert_eq!(clicks[1].before_screenshot_id, Some(id("shot-000003")));
    assert_eq!(
        clicks[1].after_capture,
        AfterCaptureInfo {
            status: AfterCaptureStatus::CaptureFailed,
            screenshot_id: None,
            captured_at_ms: None,
        }
    );
    assert_eq!(clicks[0].x, 20);
    assert_eq!(clicks[0].y, 15);
    assert_eq!(clicks[0].target_width, 200);
    assert_eq!(clicks[0].target_height, 120);

    snapshot.validate().expect("instantánea válida");
    let evidence_json = snapshot.evidence_json().expect("JSON real v0.2");
    assert_eq!(evidence_json, export_interaction_json(session).unwrap());
    assert_eq!(evidence_json, session.to_json().unwrap());
    assert_eq!(
        snapshot.evidence_markdown().expect("Markdown real v0.2"),
        export_interaction_markdown(session).unwrap()
    );
    assert!(evidence_json.starts_with("{\n  \"contract_version\": \"0.2\""));
    assert!(!evidence_json.contains("uia_policy"));

    let snapshot_json = snapshot.to_json().expect("JSON de instantánea");
    assert!(snapshot_json.starts_with("{\n  \"snapshot_version\": \"1\""));
    assert!(snapshot_json.contains("\"contract_version\": \"0.2\""));
    assert!(snapshot_json.contains("\"session\": {"));
    assert!(snapshot_json.contains("\"png\": \""));
    assert!(!snapshot_json.contains("\"png\": ["));
    assert_eq!(
        ReplaySnapshot::from_json(&snapshot_json).expect("reparsear"),
        snapshot
    );
    assert_eq!(snapshot.to_json().unwrap(), snapshot_json);
}

#[test]
fn v03_snapshot_orders_uia_events_and_keeps_reciprocal_references() {
    let clock = clock_at(0);
    let mut buffer = default_enabled_buffer(&clock);
    let first = buffer
        .capture_screenshot(screenshot(200, 120, 1))
        .expect("captura 1");

    clock.advance_ms(100);
    let click_one = buffer
        .record_click(click_after(Some(first)))
        .expect("clic 1");
    clock.advance_ms(50);
    buffer
        .record_uia_observation(click_one, uia_captured(control_button()))
        .expect("UIA 1");

    clock.advance_ms(100);
    let click_two = buffer
        .record_click(click_after(Some(first)))
        .expect("clic 2");
    buffer
        .record_uia_observation(click_two, uia_degraded(UiaCaptureStatus::Timeout))
        .expect("UIA 2 degradada");

    clock.advance_ms(50);
    let second = buffer
        .capture_screenshot(screenshot(200, 120, 2))
        .expect("captura 2");
    buffer
        .link_after_capture(click_one, second)
        .expect("vincular captura posterior");

    clock.advance_ms(100);
    let _click_three = buffer
        .record_click(click_after(Some(second)))
        .expect("clic 3 sin UIA");
    clock.advance_ms(50);
    let _ = buffer
        .mark(MarkRequest::new("Fallo con UIA"))
        .expect("marcar");
    let snapshot = buffer.export_snapshot().expect("exportar");

    assert_eq!(snapshot.contract_version(), "0.3");
    snapshot.validate().expect("v0.3 coherente");
    let SnapshotEvidence::V0_3(session) = &snapshot.evidence else {
        panic!("se esperaba contrato v0.3");
    };
    assert_eq!(
        session
            .events
            .iter()
            .map(|event| event.at_ms)
            .collect::<Vec<_>>(),
        vec![0, 0, 100, 150, 250, 250, 300, 400, 400, 450, 450]
    );
    let event_ids: Vec<&str> = session
        .events
        .iter()
        .map(|event| event.event_id.as_str())
        .collect();
    assert_eq!(event_ids[0], "evt-start");
    assert_eq!(event_ids[1], "evt-000001");
    assert_eq!(event_ids[2], "evt-000002");
    assert_eq!(event_ids[3], "uia-000002");
    assert_eq!(event_ids[4], "evt-000003");
    assert_eq!(event_ids[5], "uia-000003");
    assert_eq!(event_ids[6], "evt-000004");
    assert_eq!(event_ids[7], "evt-000005");
    assert_eq!(event_ids[8], "uia-000005");
    assert_eq!(event_ids[10], "evt-end");
    let mut unique_ids = std::collections::HashSet::new();
    assert!(event_ids
        .iter()
        .all(|event_id| unique_ids.insert(*event_id)));

    let mut clicks = Vec::new();
    let mut observations = Vec::new();
    for event in &session.events {
        match &event.event {
            UiaEventKind::Click(click) => clicks.push((event, click)),
            UiaEventKind::UiaObservation(observation) => {
                observations.push((event, observation));
            }
            _ => {}
        }
    }
    assert_eq!(clicks.len(), 3);
    assert_eq!(observations.len(), 3);
    for ((click_event, click), (observation_event, observation)) in
        clicks.iter().zip(observations.iter())
    {
        let click_id = click.uia_observation_id.as_ref().expect("id UIA en clic");
        assert_eq!(click_id, &observation_event.event_id);
        assert_eq!(&observation.click_event_id, &click_event.event_id);
        assert!(observation_event.at_ms >= click_event.at_ms);
    }

    let (_, first_click) = clicks[0];
    assert_eq!(first_click.before_screenshot_id, Some(id("shot-000001")));
    assert_eq!(first_click.after_capture.status, AfterCaptureStatus::Linked);
    assert_eq!(
        first_click.after_capture.screenshot_id,
        Some(id("shot-000004"))
    );
    assert_eq!(first_click.after_capture.captured_at_ms, Some(300));

    let (_, second_click) = clicks[1];
    assert_eq!(
        second_click.after_capture.status,
        AfterCaptureStatus::Stopped
    );
    assert_eq!(second_click.after_capture.screenshot_id, None);
    let (_, third_click) = clicks[2];
    assert_eq!(third_click.before_screenshot_id, Some(id("shot-000004")));
    assert_eq!(
        third_click.after_capture.status,
        AfterCaptureStatus::Stopped
    );

    let (_, first_observation) = observations[0];
    assert_eq!(first_observation.status, UiaCaptureStatus::Captured);
    let control = first_observation.control.as_ref().expect("control");
    assert_eq!(control.control_type, "Button");
    assert_eq!(control.automation_id.as_deref(), Some("btnGuardar"));
    assert_eq!(control.name.as_deref(), Some("Guardar cambios"));
    assert_eq!(
        control.rect,
        UiaControlRect {
            x: 20,
            y: 10,
            width: 80,
            height: 30
        }
    );
    let (second_event, second_observation) = observations[1];
    assert_eq!(second_event.at_ms, 250);
    assert_eq!(second_observation.status, UiaCaptureStatus::Timeout);
    assert_eq!(second_observation.control, None);
    let (_, third_observation) = observations[2];
    assert_eq!(third_observation.status, UiaCaptureStatus::Stopped);
    assert_eq!(third_observation.control, None);

    let evidence_json = snapshot.evidence_json().expect("JSON real v0.3");
    assert_eq!(evidence_json, export_uia_json(session).unwrap());
    assert_eq!(
        snapshot.evidence_markdown().expect("Markdown real v0.3"),
        export_uia_markdown(session).unwrap()
    );
    assert!(evidence_json.contains("\"contract_version\": \"0.3\""));
    assert!(evidence_json.contains("\"type\": \"uia_observation\""));
    assert!(evidence_json.contains("\"status\": \"timeout\""));
    assert!(evidence_json.contains("\"status\": \"stopped\""));
    assert!(!evidence_json.contains("\"value\""));
    let reparsed = ReplaySnapshot::from_json(&snapshot.to_json().unwrap()).unwrap();
    assert_eq!(reparsed, snapshot);
}

#[test]
fn link_and_resolve_validate_tokens_time_dimensions_and_state() {
    let clock = clock_at(0);
    let mut buffer = default_enabled_buffer(&clock);
    let before = buffer
        .capture_screenshot(screenshot(200, 120, 1))
        .expect("captura previa");
    clock.advance_ms(10);
    let click_a = buffer
        .record_click(click_after(Some(before)))
        .expect("clic a");
    clock.advance_ms(10);
    let after = buffer
        .capture_screenshot(screenshot(200, 120, 2))
        .expect("captura posterior");

    assert_eq!(
        buffer.link_after_capture(click_a, before),
        Err(ReplayError::AfterNotLater)
    );
    buffer
        .link_after_capture(click_a, after)
        .expect("vínculo válido");
    assert_eq!(
        buffer.link_after_capture(click_a, after),
        Err(ReplayError::AfterAlreadyResolved)
    );

    let click_b = buffer
        .record_click(click_after(None))
        .expect("clic b en el mismo instante que la captura");
    assert_eq!(
        buffer.link_after_capture(click_b, after),
        Err(ReplayError::AfterNotLater)
    );
    clock.advance_ms(10);
    let click_c = buffer.record_click(click_after(None)).expect("clic c");
    clock.advance_ms(10);
    let small = buffer
        .capture_screenshot(screenshot(100, 50, 3))
        .expect("captura pequeña");
    assert_eq!(
        buffer.link_after_capture(click_c, small),
        Err(ReplayError::AfterDimensionsMismatch)
    );
    assert_eq!(
        buffer.resolve_after_capture_unlinked(click_c, AfterCaptureStatus::Linked),
        Err(ReplayError::InvalidAfterStatus)
    );
    buffer
        .resolve_after_capture_unlinked(click_c, AfterCaptureStatus::WindowChanged)
        .expect("resolver no vinculada");
    assert_eq!(
        buffer.link_after_capture(click_c, small),
        Err(ReplayError::AfterAlreadyResolved)
    );
    assert_eq!(
        buffer.resolve_after_capture_unlinked(click_c, AfterCaptureStatus::CaptureFailed),
        Err(ReplayError::AfterAlreadyResolved)
    );

    // Entradas de clic inválidas no modifican la retención.
    let before_invalid = buffer.stats();
    for mutation in [
        (|click: &mut trace_replay_buffer::ClickInput| click.target_width = 0) as fn(&mut _),
        |click| click.target_height = 0,
        |click| click.target_width = 32_769,
        |click| click.target_height = 32_769,
        |click| click.x = click.target_width,
        |click| click.y = click.target_height,
    ] {
        let mut invalid = click_after(None);
        mutation(&mut invalid);
        assert!(matches!(
            buffer.record_click(invalid),
            Err(ReplayError::InvalidClick { .. })
        ));
    }
    assert_eq!(buffer.stats(), before_invalid);

    // Los tokens de una época anterior se rechazan tras pausar y reanudar.
    buffer.pause().expect("pausar");
    clock.advance_ms(10);
    buffer
        .resume(ts("2026-12-28T10:01:00.000Z"))
        .expect("reanudar");
    assert_eq!(
        buffer.link_after_capture(click_a, after),
        Err(ReplayError::InvalidReference { kind: "click" })
    );
    assert_eq!(
        buffer.record_click(click_after(Some(after))),
        Err(ReplayError::InvalidReference { kind: "screenshot" })
    );

    let fresh_click = buffer.record_click(click_after(None)).expect("clic nuevo");
    assert_eq!(
        buffer.record_uia_observation(click_a, uia_degraded(UiaCaptureStatus::Timeout)),
        Err(ReplayError::InvalidReference { kind: "click" })
    );
    assert_eq!(
        buffer.record_uia_observation(fresh_click, uia_degraded(UiaCaptureStatus::Timeout),),
        Ok(())
    );
    assert_eq!(
        buffer.record_uia_observation(fresh_click, uia_degraded(UiaCaptureStatus::Timeout),),
        Err(ReplayError::DuplicateObservation)
    );
}

#[test]
fn eviction_removes_uia_with_its_click_and_unresolved_after_becomes_stopped() {
    let clock = clock_at(0);
    let config = trace_replay_buffer::ReplayConfig {
        duration_ms: 1_000,
        ..trace_replay_buffer::ReplayConfig::default()
    };
    let mut buffer = enabled_buffer(&clock, config);
    let shot = buffer
        .capture_screenshot(screenshot(200, 120, 1))
        .expect("captura");
    clock.advance_ms(10);
    let click = buffer.record_click(click_after(Some(shot))).expect("clic");
    buffer
        .record_uia_observation(click, uia_captured(control_button()))
        .expect("UIA");
    clock.advance_ms(10);
    let after = buffer
        .capture_screenshot(screenshot(200, 120, 2))
        .expect("captura posterior");
    buffer.link_after_capture(click, after).expect("vínculo");
    assert_eq!(buffer.stats().retained_events, 4); // captura, clic, UIA, captura

    clock.set_ms(1_201); // todas las entradas superan 1000 ms
    let _ = buffer
        .mark(MarkRequest::new("todo evictado"))
        .expect("marcar");
    let stats = buffer.stats();
    assert_eq!(stats.live_events, 1); // solo el marcador
    assert_eq!(stats.live_screenshots, 0);
    let snapshot = buffer.export_snapshot().expect("exportar");
    snapshot
        .validate()
        .expect("válida sin referencias huérfanas");
    assert_eq!(snapshot.contract_version(), "0.2");
    assert_eq!(snapshot.screenshots.len(), 0);
    assert_eq!(snapshot.range.marked_at_ms, 1_201);
    assert_eq!(snapshot.range.ended_at_ms, 1_201);
    let session = snapshot.evidence.as_v02().expect("v0.2");
    assert_eq!(session.events.len(), 3); // inicio, marcador de bug, fin
    assert!(session
        .events
        .iter()
        .all(|event| !matches!(event.event, InteractionEventKind::Click(_))));

    // Captura posterior sin resolver antes del marcador: se degrada a stopped.
    let clock = clock_at(5_000);
    let mut buffer = default_enabled_buffer(&clock);
    let shot = buffer
        .capture_screenshot(screenshot(200, 120, 3))
        .expect("captura");
    let _click = buffer.record_click(click_after(Some(shot))).expect("clic");
    let _ = buffer
        .mark(MarkRequest::new("clic sin captura posterior"))
        .expect("marcar");
    let snapshot = buffer.export_snapshot().expect("exportar");
    let session = snapshot.evidence.as_v02().expect("v0.2");
    let click_event = session
        .events
        .iter()
        .find_map(|event| match &event.event {
            InteractionEventKind::Click(click) => Some(click),
            _ => None,
        })
        .expect("clic");
    assert_eq!(click_event.before_screenshot_id, Some(id("shot-000001")));
    assert_eq!(
        click_event.after_capture.status,
        AfterCaptureStatus::Stopped
    );
    assert_eq!(click_event.after_capture.screenshot_id, None);
    assert_eq!(click_event.after_capture.captured_at_ms, None);
    snapshot.validate().expect("válida");
}

#[test]
fn snapshot_validation_rejects_tampering_and_incoherent_contracts() {
    let snapshot = sample_v03_snapshot();
    snapshot.validate().expect("base válida");
    let json = snapshot.to_json().expect("JSON");

    let mut tampered = snapshot.clone();
    tampered.session_id = id("otra-sesion");
    assert!(matches!(
        tampered.validate(),
        Err(ReplayError::InvalidSnapshot {
            field: "session_id",
            ..
        })
    ));

    let mut tampered = snapshot.clone();
    tampered.captured_at = ts("2026-12-28T11:11:11.000Z");
    assert!(matches!(
        tampered.validate(),
        Err(ReplayError::InvalidSnapshot {
            field: "captured_at",
            ..
        })
    ));

    let mut tampered = snapshot.clone();
    tampered.range.started_at_ms = 1;
    assert!(matches!(
        tampered.validate(),
        Err(ReplayError::InvalidSnapshot {
            field: "range.started_at_ms",
            ..
        })
    ));

    let mut tampered = snapshot.clone();
    tampered.range.ended_at_ms += 1;
    assert!(matches!(
        tampered.validate(),
        Err(ReplayError::InvalidSnapshot {
            field: "evidence.events",
            ..
        })
    ));

    let mut tampered = snapshot.clone();
    tampered.marker.post_context_captured_ms = tampered.marker.post_context_requested_ms + 1;
    assert!(matches!(
        tampered.validate(),
        Err(ReplayError::InvalidSnapshot {
            field: "marker.post_context_captured_ms",
            ..
        })
    ));

    let mut tampered = snapshot.clone();
    tampered.marker.kind = MarkerKind::Checkpoint;
    assert!(matches!(
        tampered.validate(),
        Err(ReplayError::InvalidSnapshot {
            field: "marker.kind",
            ..
        })
    ));

    let mut tampered = snapshot.clone();
    tampered.marker.label = "otra etiqueta".to_owned();
    assert!(matches!(
        tampered.validate(),
        Err(ReplayError::InvalidSnapshot {
            field: "marker",
            ..
        })
    ));

    let mut tampered = snapshot.clone();
    tampered.screenshots.pop();
    assert!(matches!(
        tampered.validate(),
        Err(ReplayError::InvalidSnapshot {
            field: "screenshots",
            ..
        })
    ));

    let mut tampered = snapshot.clone();
    tampered.screenshots[0].png = png_bytes(200, 120, 77);
    assert!(matches!(
        tampered.validate(),
        Err(ReplayError::InvalidSnapshot {
            field: "screenshots.sha256",
            ..
        })
    ));

    let mut tampered = snapshot.clone();
    let other_digest = Sha256Digest::new("00".repeat(32)).unwrap();
    tampered.screenshots[0].sha256 = other_digest;
    assert!(matches!(
        tampered.validate(),
        Err(ReplayError::InvalidSnapshot {
            field: "screenshots",
            ..
        })
    ));

    let mut tampered = snapshot.clone();
    tampered.screenshots[0].caption = Some("otra".to_owned());
    assert!(matches!(
        tampered.validate(),
        Err(ReplayError::InvalidSnapshot {
            field: "screenshots",
            ..
        })
    ));

    let mut tampered = snapshot.clone();
    if let SnapshotEvidence::V0_3(session) = &mut tampered.evidence {
        session.events[2].event_id = session.events[1].event_id.clone();
    }
    assert!(matches!(
        tampered.validate(),
        Err(ReplayError::Evidence(
            trace_evidence::ContractError::InvalidInteraction { .. }
        ))
    ));

    let mut json_value: serde_json::Value = serde_json::from_str(&json).unwrap();
    json_value["campo_desconocido"] = serde_json::json!(true);
    assert!(matches!(
        ReplaySnapshot::from_json(&json_value.to_string()),
        Err(ReplayError::InvalidSnapshot { field: "json", .. })
    ));
    let broken = json.replace("iVBOR", "AAAAA");
    assert!(matches!(
        ReplaySnapshot::from_json(&broken),
        Err(ReplayError::InvalidSnapshot { .. })
    ));
    assert!(ReplaySnapshot::from_json("{no es json").is_err());
    assert_eq!(ReplaySnapshot::from_json(&json).unwrap(), snapshot);
}

#[test]
fn uia_input_shape_geometry_and_type_are_validated_before_mutation() {
    let clock = clock_at(0);
    let mut buffer = default_enabled_buffer(&clock);
    let click = buffer.record_click(click_after(None)).expect("clic");
    let before = buffer.stats();

    assert_eq!(
        buffer.record_uia_observation(
            click,
            UiaObservationInput {
                status: UiaCaptureStatus::Captured,
                control: None,
            },
        ),
        Err(ReplayError::InvalidUia {
            field: "uia_observation.control",
            reason: "una observación capturada requiere control",
        })
    );
    assert_eq!(
        buffer.record_uia_observation(
            click,
            UiaObservationInput {
                status: UiaCaptureStatus::Timeout,
                control: Some(control_button()),
            },
        ),
        Err(ReplayError::InvalidUia {
            field: "uia_observation.control",
            reason: "una observación degradada no puede incluir control",
        })
    );

    let mut unsupported = control_button();
    unsupported.control_type = "PasswordBox".to_owned();
    assert!(matches!(
        buffer.record_uia_observation(click, uia_captured(unsupported)),
        Err(ReplayError::InvalidUia {
            field: "uia.control.control_type",
            ..
        })
    ));

    let mut outside = control_button();
    outside.rect.x = 190;
    assert!(matches!(
        buffer.record_uia_observation(click, uia_captured(outside)),
        Err(ReplayError::InvalidUia {
            field: "uia.control.rect",
            ..
        })
    ));

    let mut zero = control_button();
    zero.rect.width = 0;
    assert!(matches!(
        buffer.record_uia_observation(click, uia_captured(zero)),
        Err(ReplayError::InvalidUia {
            field: "uia.control.rect",
            ..
        })
    ));
    assert_eq!(
        buffer.stats(),
        before,
        "los rechazos no añaden la observación"
    );

    buffer
        .record_uia_observation(click, uia_captured(control_button()))
        .expect("UIA válida");
    assert_eq!(buffer.stats().live_events, 2);
    assert_eq!(
        buffer.record_uia_observation(click, uia_captured(control_button())),
        Err(ReplayError::DuplicateObservation)
    );

    let click_two = buffer.record_click(click_after(None)).expect("clic 2");
    buffer.discard().expect("descartar");
    assert_eq!(
        buffer.record_uia_observation(click_two, uia_degraded(UiaCaptureStatus::Timeout)),
        Err(ReplayError::InvalidReference { kind: "click" })
    );

    // Un control con nombre en tipo editable se sanea a omisión explícita,
    // no se rechaza, y el resultado sigue siendo válido en el contrato v0.3.
    let mut editable = UiaControl {
        automation_id: Some("txtEdad".to_owned()),
        control_type: "Edit".to_owned(),
        name: Some("Edad del cliente".to_owned()),
        name_omitted: None,
        state: Default::default(),
        rect: UiaControlRect {
            x: 0,
            y: 0,
            width: 50,
            height: 20,
        },
    };
    editable.state.enabled = true;
    let click_three = buffer.record_click(click_after(None)).expect("clic 3");
    buffer
        .record_uia_observation(click_three, uia_captured(editable))
        .expect("UIA saneada");
    let _ = buffer.mark(MarkRequest::new("editable")).expect("marcar");
    let snapshot = buffer.export_snapshot().expect("exportar");
    snapshot.validate().expect("v0.3 válida");
    let SnapshotEvidence::V0_3(session) = &snapshot.evidence else {
        panic!("v0.3");
    };
    let control = session
        .events
        .iter()
        .find_map(|event| match &event.event {
            UiaEventKind::UiaObservation(observation) => observation.control.as_ref(),
            _ => None,
        })
        .expect("control");
    assert_eq!(control.name, None);
    assert_eq!(control.name_omitted, Some(UiaNameOmission::EditableField));
    assert_eq!(control.automation_id.as_deref(), Some("txtEdad"));
    let _ = ReplayState::Active;
}
