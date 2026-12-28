mod common;

use common::{
    click_after, clock_at, control_button, default_enabled_buffer, id, screenshot, target,
    target_with, ts, uia_captured, T0,
};
use trace_evidence::interaction::{
    export_interaction_json, export_interaction_markdown, InteractionEventKind,
};
use trace_evidence::MarkerKind;
use trace_replay_buffer::{MarkRequest, ReplayError, ReplayState};

#[test]
fn mark_without_post_context_freezes_pre_roll_and_exports_voluntarily() {
    let clock = clock_at(0);
    let mut buffer = default_enabled_buffer(&clock);

    let before = buffer
        .capture_screenshot(screenshot(200, 120, 1))
        .expect("captura inicial");
    clock.advance_ms(1_000);
    let click = buffer
        .record_click(click_after(Some(before)))
        .expect("clic");
    clock.advance_ms(500);
    let after = buffer
        .capture_screenshot(screenshot(200, 120, 2))
        .expect("captura posterior");
    buffer
        .link_after_capture(click, after)
        .expect("vincular captura posterior");

    clock.advance_ms(100);
    let receipt = buffer
        .mark(MarkRequest::new("Fallo al guardar"))
        .expect("marcar");
    assert_eq!(receipt.snapshot_id, id("snapshot-000001"));
    assert_eq!(receipt.session_id, id("replay-000001"));
    assert_eq!(receipt.marked_at_ms, 1_600);
    assert_eq!(receipt.post_context_ms, 0);
    assert!(!receipt.context_open);
    assert_eq!(receipt.deadline_at_ms, None);

    // Nada se exporta automáticamente; el anillo sigue grabando tras marcar.
    let live_before_post = buffer.stats();
    assert_eq!(live_before_post.pending_events, 4);
    clock.advance_ms(1_000);
    let _post_mark_shot = buffer
        .capture_screenshot(screenshot(200, 120, 3))
        .expect("captura posterior al marcador sin contexto");
    assert!(buffer.pending_marker().is_some());
    assert!(!buffer.pending_marker().expect("pendiente").context_open);

    let snapshot = buffer.export_snapshot().expect("exportar");
    snapshot.validate().expect("instantánea válida");
    assert_eq!(snapshot.snapshot_id, id("snapshot-000001"));
    assert_eq!(snapshot.session_id, id("replay-000001"));
    assert_eq!(snapshot.target_id, id("objetivo-uno"));
    assert_eq!(snapshot.contract_version(), "0.2");
    assert_eq!(snapshot.range.started_at_ms, 0);
    assert_eq!(snapshot.range.marked_at_ms, 1_600);
    assert_eq!(snapshot.range.ended_at_ms, 1_600);
    assert_eq!(snapshot.marker.kind, MarkerKind::Anomaly);
    assert_eq!(snapshot.marker.label, "Fallo al guardar");
    assert_eq!(snapshot.marker.marked_at_ms, 1_600);
    assert_eq!(snapshot.marker.post_context_requested_ms, 0);
    assert_eq!(snapshot.marker.post_context_captured_ms, 0);
    assert_eq!(
        snapshot.screenshots.len(),
        2,
        "la captura post-marcador no entra"
    );

    let session = snapshot.evidence.as_v02().expect("v0.2");
    assert_eq!(session.session_id, id("replay-000001"));
    assert_eq!(session.title, "Captura retroactiva · Fallo al guardar");
    assert_eq!(session.captured_at, ts(T0));
    assert_eq!(
        session.events.last().expect("fin").at_ms,
        1_600,
        "el fin queda en el marcador"
    );
    assert_eq!(
        session
            .events
            .iter()
            .filter(|event| matches!(event.event, InteractionEventKind::Screenshot(_)))
            .count(),
        2
    );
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
        click_event.after_capture.screenshot_id,
        Some(id("shot-000003"))
    );
    assert_eq!(click_event.after_capture.captured_at_ms, Some(1_500));

    let evidence_json = snapshot.evidence_json().expect("JSON de evidencia");
    assert_eq!(
        evidence_json,
        export_interaction_json(session).expect("exportador real v0.2")
    );
    assert_eq!(
        snapshot.evidence_markdown().expect("Markdown de evidencia"),
        export_interaction_markdown(session).expect("exportador real v0.2")
    );
    assert!(evidence_json.contains("\"contract_version\": \"0.2\""));
    let snapshot_json = snapshot.to_json().expect("JSON de instantánea");
    let reparsed =
        trace_replay_buffer::ReplaySnapshot::from_json(&snapshot_json).expect("reparsear");
    assert_eq!(reparsed, snapshot);
    assert_eq!(reparsed.to_json().expect("reserializar"), snapshot_json);

    // Exportar consume el pendiente y no toca el anillo activo.
    assert!(buffer.pending_marker().is_none());
    assert_eq!(buffer.export_snapshot(), Err(ReplayError::NoPendingMarker));
    let stats = buffer.stats();
    assert_eq!(stats.pending_events, 0);
    assert_eq!(stats.live_screenshots, 3);
    assert_eq!(stats.retained_events, 5);

    // Se puede marcar de nuevo con un identificador de sesión explícito.
    clock.advance_ms(100);
    let custom = id("captura-personalizada");
    let receipt = buffer
        .mark(MarkRequest::new("Segundo fallo").with_session_id(custom.clone()))
        .expect("segundo marcador");
    assert_eq!(receipt.session_id, custom);
    let snapshot = buffer.export_snapshot().expect("segunda instantánea");
    assert_eq!(snapshot.session_id, custom);
    assert_eq!(snapshot.screenshots.len(), 3);
    assert_eq!(snapshot.evidence.as_v02().expect("v0.2").events.len(), 8);
    assert!(snapshot.validate().is_ok());
}

#[test]
fn post_context_collects_up_to_deadline_and_freeze_prevents_later_mutations() {
    let clock = clock_at(0);
    let mut buffer = default_enabled_buffer(&clock);

    let before = buffer
        .capture_screenshot(screenshot(200, 120, 1))
        .expect("captura previa");
    clock.advance_ms(1_000);
    let click = buffer
        .record_click(click_after(Some(before)))
        .expect("clic");
    clock.advance_ms(1_000);
    let receipt = buffer
        .mark(MarkRequest::new("Contexto posterior").with_post_context_ms(500))
        .expect("marcar");
    assert_eq!(receipt.marked_at_ms, 2_000);
    assert_eq!(receipt.deadline_at_ms, Some(2_500));
    assert!(receipt.context_open);

    let info = buffer.pending_marker().expect("pendiente");
    assert!(info.context_open);
    assert_eq!(info.post_context_ms, 500);
    assert_eq!(info.deadline_at_ms, Some(2_500));
    assert_eq!(info.captured_post_context_ms, Some(0));

    clock.advance_ms(500); // justo en el plazo, inclusive
    let after = buffer
        .capture_screenshot(screenshot(200, 120, 2))
        .expect("captura en el plazo");
    buffer
        .link_after_capture(click, after)
        .expect("vincular dentro del contexto posterior");
    assert_eq!(
        buffer
            .pending_marker()
            .expect("pendiente")
            .captured_post_context_ms,
        Some(500)
    );

    clock.advance_ms(1); // fuera del plazo: se sella en 2500 antes de grabar
    let _late = buffer
        .capture_screenshot(screenshot(200, 120, 3))
        .expect("captura tardía");
    buffer
        .record_uia_observation(click, uia_captured(control_button()))
        .expect("UIA tardía");
    assert!(!buffer.pending_marker().expect("pendiente").context_open);

    let snapshot = buffer.export_snapshot().expect("exportar");
    snapshot.validate().expect("instantánea válida");
    assert_eq!(snapshot.contract_version(), "0.2");
    assert_eq!(snapshot.range.marked_at_ms, 2_000);
    assert_eq!(snapshot.range.ended_at_ms, 2_500);
    assert_eq!(snapshot.marker.post_context_requested_ms, 500);
    assert_eq!(snapshot.marker.post_context_captured_ms, 500);
    assert_eq!(snapshot.screenshots.len(), 2);
    assert_eq!(snapshot.screenshots[0].png, common::png_bytes(200, 120, 1));
    assert_eq!(snapshot.screenshots[1].png, common::png_bytes(200, 120, 2));
    let session = snapshot
        .evidence
        .as_v02()
        .expect("UIA tardía fuera del congelado");
    let click_event = session
        .events
        .iter()
        .find_map(|event| match &event.event {
            InteractionEventKind::Click(click) => Some(click),
            _ => None,
        })
        .expect("clic");
    assert_eq!(click_event.after_capture.captured_at_ms, Some(2_500));

    // La UIA tardía y la captura tardía siguen vivas en el anillo, no en el pendiente.
    let stats = buffer.stats();
    assert_eq!(stats.pending_events, 0);
    assert_eq!(stats.live_screenshots, 3);
    assert_eq!(stats.live_events, 6); // 3 capturas + marcador + clic + UIA
}

#[test]
fn early_export_closes_post_context_with_partial_elapsed_time() {
    let clock = clock_at(0);
    let mut buffer = default_enabled_buffer(&clock);
    let _initial = buffer
        .capture_screenshot(screenshot(8, 8, 1))
        .expect("inicial");
    clock.advance_ms(1_000);
    let _ = buffer
        .mark(MarkRequest::new("Exportación temprana").with_post_context_ms(1_000))
        .expect("marcar");
    clock.advance_ms(300);
    let _post = buffer
        .capture_screenshot(screenshot(8, 8, 2))
        .expect("captura dentro del contexto");

    clock.advance_ms(100);
    let snapshot = buffer.export_snapshot().expect("exportar antes del plazo");
    snapshot.validate().expect("instantánea válida");
    assert_eq!(snapshot.range.marked_at_ms, 1_000);
    assert_eq!(snapshot.range.ended_at_ms, 1_400);
    assert_eq!(snapshot.marker.post_context_requested_ms, 1_000);
    assert_eq!(snapshot.marker.post_context_captured_ms, 400);
    assert_eq!(snapshot.screenshots.len(), 2);
    assert_eq!(snapshot.screenshots[1].png, common::png_bytes(8, 8, 2));

    clock.advance_ms(500);
    let _ = buffer
        .capture_screenshot(screenshot(8, 8, 3))
        .expect("captura tras exportar");
    assert!(buffer.pending_marker().is_none());
}

#[test]
fn pause_seals_pending_and_resume_never_mixes_generations() {
    let clock = clock_at(0);
    let mut buffer = default_enabled_buffer(&clock);
    let _first = buffer
        .capture_screenshot(screenshot(200, 120, 1))
        .expect("captura previa a pausa");
    clock.advance_ms(500);
    let receipt = buffer
        .mark(MarkRequest::new("Antes de pausa").with_post_context_ms(2_000))
        .expect("marcar");
    assert_eq!(receipt.marked_at_ms, 500);
    clock.advance_ms(300);
    let _second = buffer
        .capture_screenshot(screenshot(200, 120, 2))
        .expect("captura en contexto posterior");

    buffer.pause().expect("pausar");
    let paused = buffer.stats();
    assert_eq!(paused.state, ReplayState::Paused);
    assert_eq!(paused.live_events, 0);
    assert_eq!(paused.pending_screenshots, 2);
    assert_eq!(paused.pending_events, 3); // 2 capturas + marcador
    assert_eq!(paused.retained_events, 3);
    assert!(!buffer.pending_marker().expect("pendiente").context_open);
    assert_eq!(
        buffer
            .pending_marker()
            .expect("pendiente")
            .captured_post_context_ms,
        Some(300)
    );

    clock.advance_ms(1_000);
    assert_eq!(
        buffer.capture_screenshot(screenshot(200, 120, 3)),
        Err(ReplayError::Paused)
    );
    let resume_ts = ts("2026-12-28T10:05:00.000Z");
    buffer.resume(resume_ts.clone()).expect("reanudar");
    assert_eq!(buffer.state(), ReplayState::Active);

    let _third = buffer
        .capture_screenshot(screenshot(200, 120, 3))
        .expect("captura tras reanudar");
    clock.advance_ms(100);
    let click = buffer
        .record_click(click_after(None))
        .expect("clic tras reanudar");
    assert_eq!(
        buffer.mark(MarkRequest::new("No debe mezclarse")),
        Err(ReplayError::MarkerAlreadyPending)
    );
    assert_eq!(
        buffer.record_uia_observation(click, uia_captured(control_button())),
        Ok(())
    );

    // La captura antigua sigue congelada: no ve la captura ni el clic nuevos.
    let old_snapshot = buffer
        .export_snapshot()
        .expect("exportar pendiente antiguo");
    old_snapshot.validate().expect("antiguo válido");
    assert_eq!(old_snapshot.session_id, id("replay-000001"));
    assert_eq!(old_snapshot.captured_at, ts(T0));
    assert_eq!(old_snapshot.range.marked_at_ms, 500);
    assert_eq!(old_snapshot.range.ended_at_ms, 800);
    assert_eq!(old_snapshot.marker.post_context_captured_ms, 300);
    assert_eq!(old_snapshot.screenshots.len(), 2);
    assert_eq!(
        old_snapshot.screenshots[0].png,
        common::png_bytes(200, 120, 1)
    );
    assert_eq!(
        old_snapshot.screenshots[1].png,
        common::png_bytes(200, 120, 2)
    );
    assert_eq!(old_snapshot.contract_version(), "0.2");
    assert_eq!(
        old_snapshot.evidence.as_v02().expect("v0.2").events.len(),
        5
    );

    // El anillo nuevo contiene solo lo posterior a la reanudación.
    let live = buffer.stats();
    assert_eq!(live.pending_events, 0);
    assert_eq!(live.live_screenshots, 1);
    assert_eq!(live.retained_events, 3); // captura + clic + UIA

    clock.advance_ms(50);
    let receipt = buffer
        .mark(MarkRequest::new("Después de reanudar"))
        .expect("marcar generación nueva");
    assert_eq!(receipt.session_id, id("replay-000002"));
    assert_eq!(receipt.marked_at_ms, 150); // origen en 1800, marcador en 1950
    let new_snapshot = buffer.export_snapshot().expect("exportar generación nueva");
    new_snapshot.validate().expect("nueva válida");
    assert_eq!(new_snapshot.captured_at, resume_ts);
    assert_eq!(new_snapshot.contract_version(), "0.3");
    assert_eq!(new_snapshot.screenshots.len(), 1);
    assert_eq!(
        new_snapshot.screenshots[0].png,
        common::png_bytes(200, 120, 3)
    );
    assert_eq!(new_snapshot.range.marked_at_ms, 150);
    assert_eq!(new_snapshot.range.ended_at_ms, 150);
    assert_eq!(
        new_snapshot.screenshots[0].screenshot_id.as_str(),
        "shot-000004"
    );
}

#[test]
fn change_target_discards_everything_from_the_previous_target() {
    let clock = clock_at(0);
    let mut buffer = default_enabled_buffer(&clock);
    let old_shot = buffer
        .capture_screenshot(screenshot(16, 16, 1))
        .expect("captura objetivo uno");
    clock.advance_ms(100);
    let _ = buffer
        .mark(MarkRequest::new("Objetivo uno").with_post_context_ms(500))
        .expect("marcar objetivo uno");
    clock.advance_ms(100);
    let _ = buffer
        .capture_screenshot(screenshot(16, 16, 2))
        .expect("captura en contexto");
    assert_eq!(buffer.stats().pending_screenshots, 2);

    let new_target = target_with("objetivo-dos", "Segunda aplicación");
    let new_ts = ts("2026-12-28T11:00:00.000Z");
    buffer
        .change_target(new_target.clone(), new_ts.clone())
        .expect("cambiar objetivo");
    assert_eq!(buffer.state(), ReplayState::Active);
    assert_eq!(buffer.target(), Some(&new_target));
    assert!(buffer.pending_marker().is_none());
    assert_eq!(buffer.stats().retained_events, 0);
    assert_eq!(buffer.stats().retained_screenshots, 0);
    assert_eq!(buffer.stats().pending_events, 0);
    assert_eq!(buffer.export_snapshot(), Err(ReplayError::NoPendingMarker));
    assert_eq!(
        buffer.record_click(click_after(Some(old_shot))),
        Err(ReplayError::InvalidReference { kind: "screenshot" })
    );

    let _new_shot = buffer
        .capture_screenshot(screenshot(32, 32, 5))
        .expect("captura objetivo dos");
    let _ = buffer
        .mark(MarkRequest::new("Objetivo dos"))
        .expect("marcar objetivo dos");
    let snapshot = buffer.export_snapshot().expect("exportar objetivo dos");
    snapshot.validate().expect("instantánea válida");
    assert_eq!(snapshot.target_id, id("objetivo-dos"));
    assert_eq!(snapshot.captured_at, new_ts);
    assert_eq!(snapshot.range.marked_at_ms, 0);
    assert_eq!(snapshot.range.ended_at_ms, 0);
    assert_eq!(snapshot.session_id, id("replay-000002"));
    assert_eq!(snapshot.screenshots.len(), 1);
    assert_eq!(snapshot.screenshots[0].png, common::png_bytes(32, 32, 5));
    let session = snapshot.evidence.as_v02().expect("v0.2");
    assert_eq!(session.application.name, "Segunda aplicación");
    assert_eq!(session.captured_at, new_ts);

    // Cambiar objetivo en pausa también limpia y mantiene la pausa.
    buffer.pause().expect("pausar");
    let third_target = target_with("objetivo-tres", "Tercera aplicación");
    buffer
        .change_target(third_target.clone(), ts("2026-12-28T12:00:00.000Z"))
        .expect("cambiar objetivo en pausa");
    assert_eq!(buffer.state(), ReplayState::Paused);
    assert_eq!(buffer.target(), Some(&third_target));
    assert_eq!(buffer.stats().retained_events, 0);
    clock.advance_ms(50);
    buffer
        .resume(ts("2026-12-28T12:00:01.000Z"))
        .expect("reanudar objetivo tres");
    buffer
        .capture_screenshot(screenshot(8, 8, 7))
        .expect("captura objetivo tres");
    let _ = buffer
        .mark(MarkRequest::new("Objetivo tres"))
        .expect("marcar objetivo tres");
    let snapshot = buffer.export_snapshot().expect("exportar objetivo tres");
    assert_eq!(snapshot.target_id, id("objetivo-tres"));
    assert_eq!(snapshot.screenshots[0].png, common::png_bytes(8, 8, 7));
    assert_eq!(
        snapshot.evidence.as_v02().expect("v0.2").application.name,
        "Tercera aplicación"
    );
}

#[test]
fn discard_clears_ring_and_pending_without_changing_state_or_target() {
    let clock = clock_at(0);
    let mut buffer = default_enabled_buffer(&clock);
    let old_shot = buffer
        .capture_screenshot(screenshot(16, 16, 1))
        .expect("captura");
    let old_click = buffer
        .record_click(click_after(Some(old_shot)))
        .expect("clic");
    clock.advance_ms(100);
    let _ = buffer
        .mark(MarkRequest::new("Se descartará").with_post_context_ms(500))
        .expect("marcar");
    clock.advance_ms(100);
    let _ = buffer
        .capture_screenshot(screenshot(16, 16, 2))
        .expect("captura en contexto");
    assert!(buffer.pending_marker().is_some());
    let old_target = buffer.target().cloned().expect("objetivo");

    buffer.discard().expect("descartar");
    assert_eq!(buffer.state(), ReplayState::Active);
    assert_eq!(buffer.target(), Some(&old_target));
    assert!(buffer.pending_marker().is_none());
    let stats = buffer.stats();
    assert_eq!(
        stats.live_events + stats.pending_events + stats.retained_events,
        0
    );
    assert_eq!(stats.retained_png_bytes, 0);
    assert_eq!(buffer.export_snapshot(), Err(ReplayError::NoPendingMarker));
    assert_eq!(
        buffer.record_click(click_after(Some(old_shot))),
        Err(ReplayError::InvalidReference { kind: "screenshot" })
    );
    assert_eq!(
        buffer.record_uia_observation(old_click, uia_captured(control_button())),
        Err(ReplayError::InvalidReference { kind: "click" })
    );

    clock.advance_ms(100);
    let fresh = buffer
        .capture_screenshot(screenshot(24, 24, 3))
        .expect("captura nueva");
    assert_ne!(fresh, old_shot);
    let _ = buffer
        .mark(MarkRequest::new("Tras descartar"))
        .expect("marcar");
    let snapshot = buffer.export_snapshot().expect("exportar");
    snapshot.validate().expect("válida");
    assert_eq!(snapshot.screenshots.len(), 1);
    assert_eq!(snapshot.screenshots[0].png, common::png_bytes(24, 24, 3));
    let session = snapshot.evidence.as_v02().expect("v0.2");
    assert_eq!(session.events.len(), 4); // inicio, captura, marcador, fin
    assert_eq!(snapshot.range.marked_at_ms, 300);
    assert_eq!(snapshot.range.ended_at_ms, 300);
}

#[test]
fn marker_request_limits_labels_and_session_ids() {
    let clock = clock_at(0);
    let mut buffer = default_enabled_buffer(&clock);

    assert_eq!(
        buffer.mark(MarkRequest::new("   ")),
        Err(ReplayError::InvalidMarker {
            reason: "la etiqueta no puede estar vacía",
        })
    );
    assert_eq!(
        buffer.mark(MarkRequest::new("demasiado contexto").with_post_context_ms(10_001)),
        Err(ReplayError::InvalidPostContext { max_ms: 10_000 })
    );
    assert!(buffer.pending_marker().is_none());

    let first = buffer
        .mark(MarkRequest::new("uno"))
        .expect("primer marcador");
    assert_eq!(first.session_id, id("replay-000001"));
    assert_eq!(first.snapshot_id, id("snapshot-000001"));
    assert_eq!(
        buffer.mark(MarkRequest::new("dos")),
        Err(ReplayError::MarkerAlreadyPending)
    );
    assert!(buffer.discard_pending());
    assert!(!buffer.discard_pending());

    let custom = id("mi-sesion-1");
    let second = buffer
        .mark(MarkRequest::new("dos").with_session_id(custom.clone()))
        .expect("marcador con id explícito");
    assert_eq!(second.session_id, custom);
    assert_eq!(second.snapshot_id, id("snapshot-000002"));
    assert!(buffer.discard_pending());

    assert_eq!(
        buffer.mark(MarkRequest::new("tres").with_session_id(custom)),
        Err(ReplayError::InvalidMarker {
            reason: "session_id duplicado",
        })
    );
    let third = buffer
        .mark(MarkRequest::new("tres"))
        .expect("id automático");
    assert_eq!(third.session_id, id("replay-000003"));
    assert_eq!(third.snapshot_id, id("snapshot-000003"));
    let snapshot = buffer.export_snapshot().expect("exportar");
    assert_eq!(snapshot.session_id, id("replay-000003"));
    assert!(snapshot.validate().is_ok());

    // Una configuración con max_post_context_ms = 0 solo permite contexto cero.
    let mut buffer = common::inactive_buffer(
        trace_replay_buffer::ReplayConfig {
            max_post_context_ms: 0,
            ..trace_replay_buffer::ReplayConfig::default()
        },
        &clock,
    );
    buffer
        .enable(trace_replay_buffer::EnableOptions::new(target(), ts(T0)))
        .expect("habilitar");
    assert_eq!(
        buffer.mark(MarkRequest::new("sin contexto").with_post_context_ms(1)),
        Err(ReplayError::InvalidPostContext { max_ms: 0 })
    );
    assert!(buffer.mark(MarkRequest::new("sin contexto")).is_ok());
    // Evita que el helper de objetivo quede sin uso en compilaciones futuras.
    assert_eq!(target().target_id.as_str(), "objetivo-uno");
}
