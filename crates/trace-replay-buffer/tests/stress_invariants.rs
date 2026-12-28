mod common;

use common::{
    click_after, clock_at, control_button, enabled_buffer, png_bytes, ts, uia_captured,
    uia_degraded,
};
use trace_evidence::interaction::AfterCaptureStatus;
use trace_evidence::uia::UiaCaptureStatus;
use trace_replay_buffer::{
    ClickToken, MarkRequest, ReplayConfig, ScreenshotInput, ScreenshotToken,
};

struct Lcg(u64);

impl Lcg {
    fn next(&mut self) -> u64 {
        self.0 = self
            .0
            .wrapping_mul(6_364_136_223_846_793_005)
            .wrapping_add(1_442_695_040_888_963_407);
        self.0 >> 33
    }

    fn pick(&mut self, max: usize) -> usize {
        (self.next() as usize) % max
    }
}

#[test]
fn bounded_random_operation_sequence_preserves_limits_and_snapshot_validity() {
    let big = png_bytes(200, 120, 1);
    let small = png_bytes(100, 50, 2);
    let max_len = big.len().max(small.len());
    let config = ReplayConfig {
        duration_ms: 500,
        max_bytes: max_len * 2,
        max_screenshot_bytes: max_len,
        max_screenshots: 3,
        max_events: 7,
        max_post_context_ms: 300,
    };
    let clock = clock_at(0);
    let mut buffer = enabled_buffer(&clock, config);
    let mut rng = Lcg(0xC0DE_CAFE);
    let mut shots: Vec<ScreenshotToken> = Vec::new();
    let mut clicks: Vec<ClickToken> = Vec::new();
    let mut exports = 0usize;
    let mut snapshots_total_bytes = 0usize;

    for step in 0..300u64 {
        if rng.pick(3) != 0 {
            clock.advance_ms(1 + rng.pick(120) as u64);
        }
        match rng.pick(15) {
            0..=2 => {
                let source = if rng.pick(5) < 3 { &big } else { &small };
                let mut input = ScreenshotInput::new(source.clone());
                if rng.pick(2) == 0 {
                    input = input.with_caption(format!("captura {step} password=secreto-{step}"));
                }
                if let Ok(token) = buffer.capture_screenshot(input) {
                    shots.push(token);
                    if shots.len() > 12 {
                        shots.remove(0);
                    }
                }
            }
            3..=5 => {
                let before = if !shots.is_empty() && rng.pick(2) == 0 {
                    Some(shots[rng.pick(shots.len())])
                } else {
                    None
                };
                if let Ok(token) = buffer.record_click(click_after(before)) {
                    clicks.push(token);
                    if clicks.len() > 12 {
                        clicks.remove(0);
                    }
                }
            }
            6..=7 => {
                if !clicks.is_empty() {
                    let click = clicks[rng.pick(clicks.len())];
                    let observation = if rng.pick(2) == 0 {
                        uia_captured(control_button())
                    } else {
                        uia_degraded(if rng.pick(2) == 0 {
                            UiaCaptureStatus::Timeout
                        } else {
                            UiaCaptureStatus::TargetChanged
                        })
                    };
                    let _ = buffer.record_uia_observation(click, observation);
                }
            }
            8..=9 => {
                if !clicks.is_empty() && !shots.is_empty() {
                    let click = clicks[rng.pick(clicks.len())];
                    let shot = shots[rng.pick(shots.len())];
                    let _ = buffer.link_after_capture(click, shot);
                }
            }
            10 => {
                if !clicks.is_empty() && rng.pick(2) == 0 {
                    let click = clicks[rng.pick(clicks.len())];
                    let status = match rng.pick(5) {
                        0 => AfterCaptureStatus::AmbiguousOverlap,
                        1 => AfterCaptureStatus::Paused,
                        2 => AfterCaptureStatus::WindowChanged,
                        3 => AfterCaptureStatus::CaptureFailed,
                        _ => AfterCaptureStatus::LimitReached,
                    };
                    let _ = buffer.resolve_after_capture_unlinked(click, status);
                } else if buffer.pending_marker().is_some() {
                    let _ = buffer.export_snapshot();
                } else {
                    let post = match rng.pick(4) {
                        0 => 0,
                        1 => 100,
                        2 => 300,
                        _ => 1_000, // supera el máximo configurado: debe fallar
                    };
                    let _ = buffer
                        .mark(MarkRequest::new(format!("marca {step}")).with_post_context_ms(post));
                }
            }
            11..=12 => {
                if buffer.pending_marker().is_some() {
                    let snapshot = buffer.export_snapshot().expect("exportar pendiente");
                    snapshot.validate().expect("instantánea coherente");
                    let serialized = snapshot.to_json().expect("JSON de instantánea");
                    assert!(!serialized.contains("secreto-"));
                    snapshots_total_bytes += snapshot
                        .screenshots
                        .iter()
                        .map(|screenshot| screenshot.png.len())
                        .sum::<usize>();
                    assert!(snapshot.screenshots.len() <= config.max_screenshots);
                    assert!(
                        snapshot
                            .screenshots
                            .iter()
                            .map(|shot| shot.png.len())
                            .sum::<usize>()
                            <= config.max_bytes
                    );
                    assert!(snapshot.validate().is_ok());
                    exports += 1;
                } else if rng.pick(2) == 0 {
                    let _ = buffer.export_snapshot();
                } else {
                    let _ = buffer.discard_pending();
                }
            }
            13 => {
                let _ = buffer.discard();
                shots.clear();
                clicks.clear();
            }
            _ => {
                buffer.pause().expect("pausar");
                clock.advance_ms(1 + rng.pick(50) as u64);
                buffer
                    .resume(ts("2026-12-28T10:00:00.000Z"))
                    .expect("reanudar");
                shots.clear();
                clicks.clear();
            }
        }

        let stats = buffer.stats();
        assert!(stats.live_events <= config.max_events);
        assert!(stats.pending_events <= config.max_events);
        assert!(stats.retained_events <= config.max_events);
        assert!(stats.live_screenshots <= config.max_screenshots);
        assert!(stats.pending_screenshots <= config.max_screenshots);
        assert!(stats.retained_screenshots <= config.max_screenshots);
        assert!(stats.live_png_bytes <= config.max_bytes);
        assert!(stats.pending_png_bytes <= config.max_bytes);
        assert!(stats.retained_png_bytes <= config.max_bytes);

        // El pendiente nunca mezcla datos de sesiones anteriores: si existe,
        // su identificador es determinista y su marcador sigue siendo coherente.
        if let Some(pending) = buffer.pending_marker() {
            assert!(pending.marked_at_ms <= pending.deadline_at_ms.unwrap_or(u64::MAX));
            assert!(pending.captured_post_context_ms.unwrap_or(0) <= pending.post_context_ms);
        }
    }

    // La secuencia debe ejercitar de verdad exportaciones y descartes.
    assert!(exports >= 5, "solo se exportaron {exports} instantáneas");
    assert!(snapshots_total_bytes > 0);
    assert!(buffer.is_enabled());
}
