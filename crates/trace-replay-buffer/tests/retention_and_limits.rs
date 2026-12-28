mod common;

use common::{
    click_after, clock_at, control_button, default_enabled_buffer, enabled_buffer, png_bytes,
    screenshot, uia_captured, uia_degraded,
};
use trace_evidence::uia::UiaCaptureStatus;
use trace_replay_buffer::{
    MarkRequest, ReplayConfig, ReplayError, ScreenshotInput, SnapshotEvidence,
};

#[test]
fn default_duration_is_120_seconds_with_inclusive_boundary() {
    let clock = clock_at(0);
    let mut buffer = default_enabled_buffer(&clock);
    assert_eq!(buffer.config().duration_ms, 120_000);

    let first = buffer
        .capture_screenshot(screenshot(8, 8, 1))
        .expect("captura en 0");
    clock.advance_ms(120_000);
    let second = buffer
        .capture_screenshot(screenshot(8, 8, 2))
        .expect("captura en 120 s");
    assert_eq!(buffer.stats().live_screenshots, 2);

    clock.advance_ms(1);
    let third = buffer
        .capture_screenshot(screenshot(8, 8, 3))
        .expect("captura en 120,001 s");
    let stats = buffer.stats();
    assert_eq!(stats.live_screenshots, 2);
    assert_eq!(stats.live_events, 2);
    assert_eq!(
        stats.live_png_bytes,
        png_bytes(8, 8, 2).len() + png_bytes(8, 8, 3).len()
    );

    // El token de la captura evictada deja de ser válido.
    assert_eq!(
        buffer.record_click(click_after(Some(first))),
        Err(ReplayError::InvalidReference { kind: "screenshot" })
    );

    let _ = buffer
        .mark(MarkRequest::new("límite temporal"))
        .expect("marcar");
    let snapshot = buffer.export_snapshot().expect("exportar");
    snapshot.validate().expect("instantánea válida");
    let session = snapshot.evidence.as_v02().expect("sin UIA: v0.2");
    assert_eq!(session.events.len(), 5);
    let screenshot_times: Vec<u64> = session
        .events
        .iter()
        .filter_map(|event| match &event.event {
            trace_evidence::interaction::InteractionEventKind::Screenshot(_) => Some(event.at_ms),
            _ => None,
        })
        .collect();
    assert_eq!(screenshot_times, vec![120_000, 120_001]);
    assert_eq!(
        snapshot.screenshots[0].png,
        png_bytes(8, 8, 2),
        "la captura de 120 s se conserva en el límite inclusivo"
    );
    assert_eq!(snapshot.screenshots[1].png, png_bytes(8, 8, 3));
    assert_ne!(second, third);
    assert_eq!(
        snapshot.screenshots[0].path.as_str(),
        "screenshots/shot-000002.png"
    );
    assert_eq!(
        snapshot.screenshots[1].path.as_str(),
        "screenshots/shot-000003.png"
    );
}

#[test]
fn eviction_clears_an_evicted_before_screenshot_reference() {
    let clock = clock_at(0);
    let config = ReplayConfig {
        duration_ms: 1_000,
        ..ReplayConfig::default()
    };
    let mut buffer = enabled_buffer(&clock, config);

    let before = buffer
        .capture_screenshot(screenshot(200, 120, 1))
        .expect("captura previa");
    clock.advance_ms(500);
    let click = buffer
        .record_click(click_after(Some(before)))
        .expect("clic");
    clock.advance_ms(200);
    let after = buffer
        .capture_screenshot(screenshot(200, 120, 2))
        .expect("captura posterior");
    buffer
        .link_after_capture(click, after)
        .expect("vincular posterior");

    clock.advance_ms(400); // t=1100: la captura previa (t=0) ya supera 1000 ms.
    let _ = buffer
        .mark(MarkRequest::new("previa evictada"))
        .expect("marcar");
    let snapshot = buffer.export_snapshot().expect("exportar");

    assert_eq!(snapshot.screenshots.len(), 1);
    assert_eq!(snapshot.screenshots[0].png, png_bytes(200, 120, 2));
    let session = snapshot.evidence.as_v02().expect("v0.2");
    let click_event = session
        .events
        .iter()
        .find_map(|event| match &event.event {
            trace_evidence::interaction::InteractionEventKind::Click(click) => Some(click),
            _ => None,
        })
        .expect("clic");
    assert_eq!(click_event.before_screenshot_id, None);
    assert_eq!(
        click_event.after_capture.status,
        trace_evidence::interaction::AfterCaptureStatus::Linked
    );
    assert_eq!(
        click_event.after_capture.screenshot_id.as_ref(),
        Some(&snapshot.screenshots[0].screenshot_id)
    );
    assert_eq!(click_event.after_capture.captured_at_ms, Some(700));
    snapshot.validate().expect("referencias coherentes");
}

#[test]
fn byte_budget_is_strict_and_pending_capture_pins_its_bytes() {
    let a = png_bytes(24, 24, 1);
    let b = png_bytes(24, 24, 2);
    let c = png_bytes(24, 24, 3);
    let d = png_bytes(24, 24, 4);
    let max_len = [a.len(), b.len(), c.len(), d.len()]
        .into_iter()
        .max()
        .expect("tamaños");
    let config = ReplayConfig {
        max_bytes: max_len * 2,
        max_screenshot_bytes: max_len,
        max_screenshots: 10,
        ..ReplayConfig::default()
    };
    let clock = clock_at(0);
    let mut buffer = enabled_buffer(&clock, config);

    let ta = buffer
        .capture_screenshot(ScreenshotInput::new(a.clone()))
        .expect("captura a");
    let tb = buffer
        .capture_screenshot(ScreenshotInput::new(b.clone()))
        .expect("captura b");
    let tc = buffer
        .capture_screenshot(ScreenshotInput::new(c.clone()))
        .expect("captura c");
    let stats = buffer.stats();
    assert_eq!(stats.retained_screenshots, 2);
    assert_eq!(stats.retained_png_bytes, b.len() + c.len());
    assert!(stats.retained_png_bytes <= config.max_bytes);
    assert_eq!(
        buffer.record_click(click_after(Some(ta))),
        Err(ReplayError::InvalidReference { kind: "screenshot" })
    );
    assert_ne!(tb, tc);

    clock.advance_ms(10);
    let _ = buffer
        .mark(MarkRequest::new("presupuesto fijado"))
        .expect("marcar");
    let pinned = buffer.stats();
    assert_eq!(pinned.retained_png_bytes, b.len() + c.len());
    assert_eq!(pinned.pending_screenshots, 2);

    clock.advance_ms(10);
    let before_rejected = buffer.stats();
    assert_eq!(
        buffer.capture_screenshot(ScreenshotInput::new(d.clone())),
        Err(ReplayError::CapacityExceeded {
            resource: "bytes",
            limit: config.max_bytes,
        })
    );
    assert_eq!(
        buffer.stats(),
        before_rejected,
        "un rechazo por capacidad no debe evictar parcialmente"
    );

    assert!(buffer.discard_pending());
    let after_discard = buffer.stats();
    assert_eq!(after_discard.pending_screenshots, 0);
    assert_eq!(after_discard.retained_png_bytes, b.len() + c.len());

    let td = buffer
        .capture_screenshot(ScreenshotInput::new(d.clone()))
        .expect("captura d tras liberar el pendiente");
    assert_ne!(tc, td);
    let stats = buffer.stats();
    assert!(stats.retained_png_bytes <= config.max_bytes);
    assert_eq!(stats.retained_screenshots, 2);
    assert_eq!(stats.retained_events, 3); // capturas c, d y marcador
    assert_eq!(stats.retained_png_bytes, c.len() + d.len());

    let _ = buffer
        .mark(MarkRequest::new("presupuesto tras descartar"))
        .expect("marcar");
    let snapshot = buffer.export_snapshot().expect("exportar");
    assert_eq!(snapshot.screenshots.len(), 2);
    assert_eq!(snapshot.screenshots[0].png, c);
    assert_eq!(snapshot.screenshots[1].png, d);
    assert!(snapshot.validate().is_ok());
}

#[test]
fn screenshot_count_limit_evicts_oldest() {
    let clock = clock_at(0);
    let config = ReplayConfig {
        max_screenshots: 2,
        max_bytes: 1_000_000,
        max_screenshot_bytes: 1_000_000,
        ..ReplayConfig::default()
    };
    let mut buffer = enabled_buffer(&clock, config);

    let first = buffer
        .capture_screenshot(screenshot(16, 16, 1))
        .expect("primera");
    let second = buffer
        .capture_screenshot(screenshot(16, 16, 2))
        .expect("segunda");
    let third = buffer
        .capture_screenshot(screenshot(16, 16, 3))
        .expect("tercera");
    let stats = buffer.stats();
    assert_eq!(stats.live_screenshots, 2);
    assert_eq!(stats.retained_screenshots, 2);
    assert_eq!(stats.live_events, 2);
    assert_ne!(first, second);
    assert_ne!(second, third);
    assert_eq!(
        buffer.record_click(click_after(Some(first))),
        Err(ReplayError::InvalidReference { kind: "screenshot" })
    );

    let _ = buffer
        .mark(MarkRequest::new("tope de capturas"))
        .expect("marcar");
    let snapshot = buffer.export_snapshot().expect("exportar");
    assert_eq!(snapshot.screenshots.len(), 2);
    assert_eq!(snapshot.screenshots[0].png, png_bytes(16, 16, 2));
    assert_eq!(snapshot.screenshots[1].png, png_bytes(16, 16, 3));
}

#[test]
fn event_limit_counts_uia_observations_and_evicts_them_with_their_click() {
    let clock = clock_at(0);
    let config = ReplayConfig {
        max_events: 4,
        max_bytes: 10_000_000,
        max_screenshot_bytes: 1_000_000,
        max_screenshots: 10,
        ..ReplayConfig::default()
    };
    let mut buffer = enabled_buffer(&clock, config);

    let first = buffer
        .capture_screenshot(screenshot(16, 16, 1))
        .expect("captura 1"); // 1 evento
    clock.advance_ms(10);
    let click = buffer.record_click(click_after(Some(first))).expect("clic"); // 2 eventos
    clock.advance_ms(5);
    buffer
        .record_uia_observation(click, uia_captured(control_button()))
        .expect("UIA capturada"); // 3 eventos (clic + UIA)
    clock.advance_ms(5);
    let _ = buffer
        .capture_screenshot(screenshot(16, 16, 2))
        .expect("captura 2"); // 4 eventos
    assert_eq!(buffer.stats().retained_events, 4);

    clock.advance_ms(5);
    let _ = buffer
        .capture_screenshot(screenshot(16, 16, 3))
        .expect("captura 3: evicta la captura más antigua");
    let stats = buffer.stats();
    assert_eq!(stats.retained_events, 4);
    assert_eq!(stats.live_screenshots, 2); // capturas 2 y 3; el clic+UIA siguen.
    assert!(stats.retained_events <= config.max_events);

    let receipt = buffer
        .mark(MarkRequest::new("tope de eventos"))
        .expect("marcar: evicta el clic con su UIA");
    assert!(!receipt.context_open);
    let snapshot = buffer.export_snapshot().expect("exportar");
    snapshot.validate().expect("instantánea válida");
    assert_eq!(snapshot.contract_version(), "0.2");
    let SnapshotEvidence::V0_2(session) = &snapshot.evidence else {
        panic!("el clic con UIA fue evictado antes de la instantánea");
    };
    assert_eq!(snapshot.screenshots.len(), 2);
    assert!(session.events.iter().all(|event| !matches!(
        event.event,
        trace_evidence::interaction::InteractionEventKind::Click(_)
    )));
    assert_eq!(snapshot.evidence.session_id(), &snapshot.session_id);
    assert!(buffer.stats().retained_events <= config.max_events);
}

#[test]
fn event_limit_rejects_new_entries_when_pending_capture_pins_everything() {
    let clock = clock_at(0);
    let config = ReplayConfig {
        max_events: 3,
        ..ReplayConfig::default()
    };
    let mut buffer = enabled_buffer(&clock, config);
    let click = buffer.record_click(click_after(None)).expect("clic");
    buffer
        .record_uia_observation(click, uia_degraded(UiaCaptureStatus::Timeout))
        .expect("UIA degradada"); // clic+UIA = 2 eventos
    let receipt = buffer
        .mark(MarkRequest::new("tope justo").with_post_context_ms(200))
        .expect("marcar"); // + marcador = 3 eventos
    assert!(receipt.context_open);
    assert_eq!(buffer.stats().retained_events, 3);

    clock.advance_ms(100);
    let before = buffer.stats();
    assert_eq!(
        buffer.capture_screenshot(screenshot(8, 8, 1)),
        Err(ReplayError::CapacityExceeded {
            resource: "events",
            limit: 3,
        })
    );
    assert_eq!(buffer.stats(), before);

    clock.advance_ms(101); // ahora > plazo de 200 ms
    let snapshot = buffer.export_snapshot().expect("exportar pendiente");
    snapshot.validate().expect("v0.3 válida");
    assert_eq!(snapshot.contract_version(), "0.3");
    assert_eq!(snapshot.screenshots.len(), 0);

    // Al liberar el pendiente, el anillo vivo puede volver a evolucionar:
    // se evicta el clic+UIA más antiguo para hacer sitio a la captura.
    let shot = buffer
        .capture_screenshot(screenshot(8, 8, 2))
        .expect("captura tras exportar el pendiente");
    assert_eq!(buffer.stats().retained_events, 2); // marcador + captura
    let _ = buffer
        .mark(MarkRequest::new("tras liberar"))
        .expect("marcar");
    let snapshot = buffer.export_snapshot().expect("exportar de nuevo");
    assert!(snapshot.validate().is_ok());
    assert_eq!(snapshot.screenshots.len(), 1);
    assert!(snapshot.screenshots[0].png == png_bytes(8, 8, 2));
    let _ = shot;
}

#[test]
fn invalid_and_oversized_pngs_are_rejected_atomically() {
    let valid = png_bytes(16, 16, 9);
    let too_large = png_bytes(24, 24, 10);
    assert!(too_large.len() > valid.len());
    let config = ReplayConfig {
        max_screenshot_bytes: valid.len(),
        max_bytes: valid.len() * 2,
        ..ReplayConfig::default()
    };
    let clock = clock_at(0);
    let mut buffer = enabled_buffer(&clock, config);

    assert_eq!(
        buffer.capture_screenshot(ScreenshotInput::new(b"no es un PNG".to_vec())),
        Err(ReplayError::InvalidPng)
    );
    assert_eq!(
        buffer.capture_screenshot(ScreenshotInput::new(valid[..valid.len() / 2].to_vec())),
        Err(ReplayError::InvalidPng)
    );
    assert_eq!(
        buffer.capture_screenshot(ScreenshotInput::new(too_large.clone())),
        Err(ReplayError::ScreenshotTooLarge {
            bytes: too_large.len(),
            max: valid.len(),
        })
    );
    assert_eq!(buffer.stats().retained_events, 0);
    assert_eq!(buffer.stats().retained_png_bytes, 0);

    let token = buffer
        .capture_screenshot(ScreenshotInput::new(valid.clone()).with_caption("válida"))
        .expect("PNG válido en el límite exacto");
    assert_eq!(buffer.stats().live_png_bytes, valid.len());
    assert_eq!(buffer.stats().retained_events, 1);
    assert!(buffer.record_click(click_after(Some(token))).is_ok());
}

#[test]
fn poll_evicts_expired_live_entries_and_seals_post_context_without_new_entries() {
    let config = ReplayConfig {
        duration_ms: 100,
        max_screenshots: 2,
        ..ReplayConfig::default()
    };
    let clock = clock_at(0);
    let mut buffer = enabled_buffer(&clock, config);
    buffer
        .capture_screenshot(screenshot(8, 8, 21))
        .expect("captura viva");
    clock.advance_ms(40);
    buffer
        .mark(MarkRequest::new("poll").with_post_context_ms(200))
        .expect("marcador con contexto abierto");
    assert!(buffer.pending_marker().unwrap().context_open);

    clock.advance_ms(101);
    buffer.poll().expect("poll dentro del plazo");
    assert!(buffer.pending_marker().unwrap().context_open);
    assert_eq!(
        buffer.stats().live_events,
        0,
        "la captura vencida se evicta"
    );
    assert_eq!(
        buffer.stats().pending_events,
        2,
        "el pendiente queda fijado"
    );

    clock.advance_ms(100);
    buffer.poll().expect("poll tras el plazo");
    let pending = buffer.pending_marker().expect("pendiente sellado");
    assert!(!pending.context_open);
    assert_eq!(pending.captured_post_context_ms, Some(200));
    let snapshot = buffer.export_snapshot().expect("exportar tras sellar");
    assert_eq!(snapshot.marker.post_context_captured_ms, 200);
    assert_eq!(snapshot.range.ended_at_ms, 240);
}
