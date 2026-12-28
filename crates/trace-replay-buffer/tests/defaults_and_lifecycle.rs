mod common;

use common::{
    clock_at, default_enabled_buffer, enabled_buffer, id, inactive_buffer, screenshot, target,
    target_with, ts, T0,
};
use trace_evidence::interaction::AfterCaptureStatus;
use trace_replay_buffer::limits::{
    DEFAULT_DURATION_MS, DEFAULT_MAX_BYTES, DEFAULT_MAX_EVENTS, DEFAULT_MAX_POST_CONTEXT_MS,
    DEFAULT_MAX_SCREENSHOTS, DEFAULT_MAX_SCREENSHOT_BYTES, MAX_CAPTURE_EVENTS, MAX_DURATION_MS,
    MAX_POST_CONTEXT_MS, MAX_SCREENSHOTS, MAX_SCREENSHOT_BYTES, MAX_TOTAL_BYTES,
    MIN_CAPTURE_EVENTS, MIN_DURATION_MS,
};
use trace_replay_buffer::{
    EnableOptions, MarkRequest, ReplayBuffer, ReplayConfig, ReplayError, ReplayState,
};

#[test]
fn default_is_inactive_and_every_capture_entry_point_requires_opt_in() {
    assert_eq!(ReplayBuffer::new().state(), ReplayState::Disabled);

    let config = ReplayConfig::default();
    assert_eq!(config.duration_ms, 120_000);
    assert_eq!(config.duration_ms, DEFAULT_DURATION_MS);
    assert_eq!(config.max_bytes, DEFAULT_MAX_BYTES);
    assert_eq!(config.max_screenshot_bytes, DEFAULT_MAX_SCREENSHOT_BYTES);
    assert_eq!(config.max_screenshots, DEFAULT_MAX_SCREENSHOTS);
    assert_eq!(config.max_events, DEFAULT_MAX_EVENTS);
    assert_eq!(config.max_post_context_ms, DEFAULT_MAX_POST_CONTEXT_MS);

    let clock = clock_at(1_000);
    let mut buffer = inactive_buffer(config, &clock);
    assert_eq!(buffer.state(), ReplayState::Disabled);
    assert!(!buffer.is_enabled());
    assert!(!buffer.is_recording());
    assert!(buffer.target().is_none());
    assert!(buffer.pending_marker().is_none());
    let stats = buffer.stats();
    assert_eq!(stats.live_events + stats.pending_events, 0);
    assert_eq!(stats.retained_events, 0);
    assert_eq!(stats.retained_screenshots, 0);
    assert_eq!(stats.retained_png_bytes, 0);

    assert_eq!(
        buffer.capture_screenshot(screenshot(8, 8, 1)),
        Err(ReplayError::NotEnabled)
    );
    assert_eq!(
        buffer.record_click(common::click_after(None)),
        Err(ReplayError::NotEnabled)
    );
    assert_eq!(
        buffer.mark(MarkRequest::new("no debe grabarse")),
        Err(ReplayError::NotEnabled)
    );
    assert_eq!(buffer.pause(), Err(ReplayError::NotEnabled));
    assert_eq!(
        buffer.change_target(target(), ts(T0)),
        Err(ReplayError::NotEnabled)
    );
    assert!(!buffer.discard_pending());
    assert_eq!(buffer.discard(), Ok(()));
    assert_eq!(buffer.stats().retained_events, 0);
}

#[test]
fn configuration_is_validated_and_locked_while_enabled() {
    let clock = clock_at(0);
    let mut buffer = inactive_buffer(ReplayConfig::default(), &clock);

    assert_eq!(
        ReplayConfig {
            duration_ms: MIN_DURATION_MS - 1,
            ..ReplayConfig::default()
        }
        .validate(),
        Err(ReplayError::InvalidConfig {
            field: "duration_ms",
            reason: "fuera del rango permitido",
        })
    );
    assert_eq!(
        ReplayConfig {
            duration_ms: MAX_DURATION_MS + 1,
            ..ReplayConfig::default()
        }
        .validate(),
        Err(ReplayError::InvalidConfig {
            field: "duration_ms",
            reason: "fuera del rango permitido",
        })
    );
    assert!(ReplayConfig {
        duration_ms: MIN_DURATION_MS,
        max_bytes: 64,
        max_screenshot_bytes: 32,
        max_screenshots: 1,
        max_events: MIN_CAPTURE_EVENTS,
        max_post_context_ms: 0,
    }
    .validate()
    .is_ok());
    assert!(ReplayConfig {
        max_bytes: MAX_TOTAL_BYTES + 1,
        max_screenshot_bytes: MAX_SCREENSHOT_BYTES,
        ..ReplayConfig::default()
    }
    .validate()
    .is_err());
    assert!(ReplayConfig {
        max_screenshot_bytes: MAX_SCREENSHOT_BYTES + 1,
        max_bytes: MAX_TOTAL_BYTES,
        ..ReplayConfig::default()
    }
    .validate()
    .is_err());
    assert!(ReplayConfig {
        max_bytes: 100,
        max_screenshot_bytes: 101,
        ..ReplayConfig::default()
    }
    .validate()
    .is_err());
    assert!(ReplayConfig {
        max_screenshots: MAX_SCREENSHOTS + 1,
        ..ReplayConfig::default()
    }
    .validate()
    .is_err());
    assert!(ReplayConfig {
        max_events: MIN_CAPTURE_EVENTS - 1,
        ..ReplayConfig::default()
    }
    .validate()
    .is_err());
    assert!(ReplayConfig {
        max_events: MAX_CAPTURE_EVENTS + 1,
        ..ReplayConfig::default()
    }
    .validate()
    .is_err());
    assert!(ReplayConfig {
        max_post_context_ms: MAX_POST_CONTEXT_MS + 1,
        ..ReplayConfig::default()
    }
    .validate()
    .is_err());

    let custom = ReplayConfig {
        duration_ms: 5_000,
        ..ReplayConfig::default()
    };
    buffer.set_config(custom).expect("configurar inactivo");
    assert_eq!(*buffer.config(), custom);

    let options = EnableOptions::new(target(), ts(T0));
    buffer.enable(options).expect("habilitar");
    assert!(buffer.is_enabled());
    assert!(buffer.is_recording());
    assert_eq!(buffer.state(), ReplayState::Active);
    assert_eq!(buffer.target(), Some(&target()));

    assert_eq!(
        buffer.set_config(ReplayConfig::default()),
        Err(ReplayError::InvalidState {
            operation: "set_config"
        })
    );
    assert_eq!(
        buffer.enable(EnableOptions::new(target_with("otro", "Otra"), ts(T0))),
        Err(ReplayError::AlreadyEnabled)
    );

    buffer.pause().expect("pausar");
    assert_eq!(buffer.state(), ReplayState::Paused);
    assert!(buffer.is_enabled());
    assert!(!buffer.is_recording());
    assert_eq!(
        buffer.set_config(ReplayConfig::default()),
        Err(ReplayError::InvalidState {
            operation: "set_config"
        })
    );
    assert_eq!(buffer.resume(ts("2026-12-28T10:00:05.000Z")), Ok(()));

    buffer.disable();
    assert_eq!(buffer.state(), ReplayState::Disabled);
    buffer
        .set_config(ReplayConfig::default())
        .expect("configuración editable tras deshabilitar");
    assert_eq!(*buffer.config(), ReplayConfig::default());
}

#[test]
fn invalid_target_is_rejected_without_enabling() {
    let clock = clock_at(0);
    let mut buffer = inactive_buffer(ReplayConfig::default(), &clock);

    let mut invalid = target();
    invalid.application.name = "   ".to_owned();
    assert!(matches!(
        buffer.enable(EnableOptions::new(invalid.clone(), ts(T0))),
        Err(ReplayError::InvalidTarget {
            field: "application.name",
            ..
        })
    ));
    assert_eq!(buffer.state(), ReplayState::Disabled);

    invalid.application.name = "App".to_owned();
    invalid.application.executable = Some("../ruta.exe".to_owned());
    assert!(matches!(
        buffer.enable(EnableOptions::new(invalid.clone(), ts(T0))),
        Err(ReplayError::InvalidTarget {
            field: "application.executable",
            ..
        })
    ));

    invalid.application.executable = Some("app.exe".to_owned());
    invalid.environment.display_scale_percent = Some(501);
    assert!(matches!(
        buffer.enable(EnableOptions::new(invalid, ts(T0))),
        Err(ReplayError::InvalidTarget {
            field: "environment.display_scale_percent",
            ..
        })
    ));
    assert_eq!(buffer.state(), ReplayState::Disabled);
    assert!(buffer.target().is_none());

    buffer
        .enable(EnableOptions::new(target(), ts(T0)))
        .expect("objetivo válido");
}

#[test]
fn pause_resets_active_ring_and_resume_opens_a_fresh_epoch() {
    let clock = clock_at(1_000);
    let mut buffer = default_enabled_buffer(&clock);
    let old_shot = buffer
        .capture_screenshot(screenshot(16, 16, 1))
        .expect("captura antes de pausar");
    clock.advance_ms(100);
    let old_click = buffer
        .record_click(common::click_after(Some(old_shot)))
        .expect("clic antes de pausar");

    buffer.pause().expect("pausar");
    assert_eq!(buffer.state(), ReplayState::Paused);
    assert_eq!(buffer.pending_marker(), None);
    let stats = buffer.stats();
    assert_eq!(stats.live_events, 0);
    assert_eq!(stats.live_screenshots, 0);
    assert_eq!(stats.live_png_bytes, 0);
    assert_eq!(stats.retained_events, 0);
    assert_eq!(stats.retained_png_bytes, 0);
    buffer.pause().expect("pausa idempotente");

    assert_eq!(
        buffer.capture_screenshot(screenshot(16, 16, 2)),
        Err(ReplayError::Paused)
    );
    assert_eq!(
        buffer.record_click(common::click_after(None)),
        Err(ReplayError::Paused)
    );
    assert_eq!(
        buffer.mark(MarkRequest::new("pausado")),
        Err(ReplayError::Paused)
    );

    clock.advance_ms(500);
    buffer
        .resume(ts("2026-12-28T10:01:00.000Z"))
        .expect("reanudar");
    assert_eq!(buffer.state(), ReplayState::Active);
    assert_eq!(buffer.stats().retained_events, 0);

    // Los tokens de la época anterior no son reutilizables.
    assert_eq!(
        buffer.record_click(common::click_after(Some(old_shot))),
        Err(ReplayError::InvalidReference { kind: "screenshot" })
    );
    assert_eq!(
        buffer.record_uia_observation(
            old_click,
            common::uia_degraded(trace_evidence::uia::UiaCaptureStatus::Timeout)
        ),
        Err(ReplayError::InvalidReference { kind: "click" })
    );

    let new_shot = buffer
        .capture_screenshot(screenshot(16, 16, 3))
        .expect("captura tras reanudar");
    assert_ne!(new_shot, old_shot);
    buffer
        .mark(MarkRequest::new("sesión nueva"))
        .expect("marcar tras reanudar");
    let snapshot = buffer.export_snapshot().expect("exportar");
    assert_eq!(snapshot.session_id, id("replay-000001"));
    assert_eq!(snapshot.screenshots.len(), 1);
    assert_eq!(snapshot.captured_at, ts("2026-12-28T10:01:00.000Z"));
    assert_eq!(snapshot.range.marked_at_ms, 0);

    buffer.disable();
    assert_eq!(buffer.state(), ReplayState::Disabled);
    assert!(buffer.target().is_none());
    assert_eq!(buffer.stats().retained_events, 0);
    assert!(matches!(
        buffer.capture_screenshot(screenshot(16, 16, 4)),
        Err(ReplayError::NotEnabled)
    ));

    // Se puede volver a habilitar con otro objetivo y sin datos anteriores.
    clock.advance_ms(100);
    buffer
        .enable(EnableOptions::new(
            target_with("objetivo-dos", "Segunda aplicación"),
            ts("2026-12-28T10:02:00.000Z"),
        ))
        .expect("rehabilitar");
    assert_eq!(
        buffer.target().expect("objetivo").target_id,
        id("objetivo-dos")
    );
    assert_eq!(buffer.stats().retained_events, 0);
    buffer
        .mark(MarkRequest::new("segunda sesión"))
        .expect("marcar");
    let snapshot = buffer.export_snapshot().expect("exportar");
    assert_eq!(snapshot.target_id, id("objetivo-dos"));
    assert_eq!(snapshot.screenshots.len(), 0);
    assert_eq!(snapshot.session_id, id("replay-000002"));
}

#[test]
fn clock_regression_blocks_capture_but_pause_discard_and_disable_stay_safe() {
    let clock = clock_at(100);
    let mut buffer = default_enabled_buffer(&clock);
    buffer
        .capture_screenshot(screenshot(8, 8, 1))
        .expect("captura");
    clock.advance_ms(100);
    buffer
        .capture_screenshot(screenshot(8, 8, 2))
        .expect("captura en 200 ms");
    let before = buffer.stats();

    clock.set_ms(150);
    assert_eq!(
        buffer.capture_screenshot(screenshot(8, 8, 2)),
        Err(ReplayError::ClockRegressed {
            last_ms: 200,
            now_ms: 150,
        })
    );
    assert_eq!(buffer.stats(), before);
    assert_eq!(
        buffer.mark(MarkRequest::new("reloj atrasado")),
        Err(ReplayError::ClockRegressed {
            last_ms: 200,
            now_ms: 150,
        })
    );
    assert!(buffer.pending_marker().is_none());

    // La pausa usa el último instante monotónico conocido y no falla.
    buffer.pause().expect("pausa segura");
    assert_eq!(buffer.state(), ReplayState::Paused);
    assert_eq!(buffer.stats().retained_events, 0);
    assert_eq!(
        buffer.resume(ts("2026-12-28T10:00:10.000Z")),
        Err(ReplayError::ClockRegressed {
            last_ms: 200,
            now_ms: 150,
        })
    );

    // Descartar y deshabilitar no dependen del reloj.
    assert_eq!(buffer.discard(), Ok(()));
    buffer.disable();
    assert_eq!(buffer.state(), ReplayState::Disabled);

    // Tras deshabilitar se reinicia la línea base del reloj.
    buffer
        .enable(EnableOptions::new(target(), ts(T0)))
        .expect("rehabilitar con reloj nuevo");
    assert!(buffer.is_recording());
}

#[test]
fn invalid_after_status_and_missing_pending_errors_are_explicit() {
    let clock = clock_at(0);
    let mut buffer = default_enabled_buffer(&clock);
    assert_eq!(buffer.export_snapshot(), Err(ReplayError::NoPendingMarker));
    assert!(!buffer.discard_pending());

    let click = buffer
        .record_click(common::click_after(None))
        .expect("clic");
    assert_eq!(
        buffer.resolve_after_capture_unlinked(click, AfterCaptureStatus::Linked),
        Err(ReplayError::InvalidAfterStatus)
    );
    assert_eq!(
        buffer.resolve_after_capture_unlinked(click, AfterCaptureStatus::CaptureFailed),
        Ok(())
    );
    assert_eq!(
        buffer.resolve_after_capture_unlinked(click, AfterCaptureStatus::WindowChanged),
        Err(ReplayError::AfterAlreadyResolved)
    );

    let _ = buffer.mark(MarkRequest::new("marcado")).expect("marcar");
    assert_eq!(
        buffer.mark(MarkRequest::new("otro")),
        Err(ReplayError::MarkerAlreadyPending)
    );
    assert!(buffer.discard_pending());
    assert!(!buffer.discard_pending());
    let _ = buffer
        .mark(MarkRequest::new("marcado de nuevo"))
        .expect("marcar");
    buffer.pause().expect("pausar");
    let snapshot = buffer.export_snapshot().expect("exportar en pausa");
    assert!(snapshot.validate().is_ok());
    assert_eq!(buffer.export_snapshot(), Err(ReplayError::NoPendingMarker));
    let _ = enabled_buffer;
}
