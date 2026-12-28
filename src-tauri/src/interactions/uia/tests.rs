use std::sync::mpsc;
use std::time::{Duration, Instant};

use trace_evidence::uia::{UiaCaptureStatus, UiaNameOmission};
use trace_evidence::{UiaState, MAX_LABEL_CHARS};

use super::logic::{
    control_type_id_name, finalize_attempt, may_read_name, sanitize_control, RawUiaControl,
    UiaAttempt, UiaAttemptOutcome,
};
use crate::interactions::logic::ScreenRect;

fn target() -> ScreenRect {
    ScreenRect {
        left: 120,
        top: 80,
        width: 400,
        height: 300,
    }
}

fn state() -> UiaState {
    UiaState {
        enabled: true,
        focused: false,
        selected: false,
        expanded: None,
        checked: None,
        offscreen: false,
        read_only: false,
    }
}

fn raw_control(control_type_id: i32, name: Option<&str>) -> RawUiaControl {
    RawUiaControl {
        automation_id: Some("btnSave".to_owned()),
        control_type_id,
        name: name.map(str::to_owned),
        is_password: false,
        class_name: Some("Button".to_owned()),
        state: state(),
        bounds: ScreenRect {
            left: 140,
            top: 100,
            width: 120,
            height: 32,
        },
    }
}

#[test]
fn safe_button_keeps_sanitized_metadata_and_relative_rect() {
    let raw = raw_control(50000, Some("  Guardar   cambios \n"));
    let control = sanitize_control(&raw, target()).expect("control sintético válido");
    assert_eq!(control.control_type, "Button");
    assert_eq!(control.automation_id.as_deref(), Some("btnSave"));
    assert_eq!(control.name.as_deref(), Some("Guardar cambios"));
    assert_eq!(control.name_omitted, None);
    assert_eq!((control.rect.x, control.rect.y), (20, 20));
    assert_eq!((control.rect.width, control.rect.height), (120, 32));
    assert!(control.state.enabled);
    assert!(!control.state.read_only);
}

#[test]
fn rect_is_clipped_to_visible_target_and_invalid_bounds_degrade() {
    let mut raw = raw_control(50000, Some("Botón"));
    raw.bounds = ScreenRect {
        left: -50,
        top: 60,
        width: 220,
        height: 70,
    };
    let control = sanitize_control(&raw, target()).expect("recorte sintético");
    assert_eq!((control.rect.x, control.rect.y), (0, 0));
    assert_eq!((control.rect.width, control.rect.height), (50, 50));

    raw.bounds = ScreenRect {
        left: 0,
        top: 0,
        width: 10,
        height: 10,
    };
    assert_eq!(
        sanitize_control(&raw, target()).unwrap_err(),
        UiaCaptureStatus::TargetChanged
    );

    raw.bounds = ScreenRect {
        left: 140,
        top: 100,
        width: 0,
        height: 10,
    };
    assert_eq!(
        sanitize_control(&raw, target()).unwrap_err(),
        UiaCaptureStatus::ProviderError
    );
}

#[test]
fn password_and_editable_fields_never_keep_or_read_names() {
    let mut password = raw_control(50004, Some("password=secreto-sintetico"));
    password.is_password = true;
    password.class_name = Some("Edit".to_owned());
    assert!(!may_read_name(
        password.control_type_id,
        password.is_password,
        password.class_name.as_deref()
    ));
    let control = sanitize_control(&password, target()).expect("control sintético");
    assert_eq!(control.control_type, "Edit");
    assert_eq!(control.name, None);
    assert_eq!(control.name_omitted, Some(UiaNameOmission::PasswordField));

    for kind in [50004, 50003, 50016, 50030] {
        let raw = raw_control(kind, Some("nombre de campo editable"));
        assert!(!may_read_name(
            raw.control_type_id,
            raw.is_password,
            raw.class_name.as_deref()
        ));
        let control = sanitize_control(&raw, target()).expect("control sintético");
        assert_eq!(control.name, None, "tipo {kind}");
        assert_eq!(
            control.name_omitted,
            Some(UiaNameOmission::EditableField),
            "tipo {kind}"
        );
    }
}

#[test]
fn sensitive_content_is_omitted_and_never_serialized() {
    let mut raw = raw_control(50000, Some("usuario@example.test"));
    raw.automation_id = Some("token=valor-sintetico-123".to_owned());
    let control = sanitize_control(&raw, target()).expect("control sintético");
    assert_eq!(control.name, None);
    assert_eq!(control.name_omitted, Some(UiaNameOmission::SensitiveText));
    assert_eq!(control.automation_id, None);

    let raw = raw_control(50000, Some("password=sintetico-visible"));
    let control = sanitize_control(&raw, target()).expect("control sintético");
    assert_eq!(control.name, None);
    assert_eq!(control.name_omitted, Some(UiaNameOmission::SensitiveText));

    let raw = raw_control(50000, Some("1234567890123456"));
    let control = sanitize_control(&raw, target()).expect("control sintético");
    assert_eq!(control.name, None);
    assert_eq!(control.name_omitted, Some(UiaNameOmission::SensitiveText));
}

#[test]
fn non_label_and_content_controls_omit_names_and_long_safe_names_are_bounded() {
    for (kind, expected) in [
        (50020, UiaNameOmission::ContentText),
        (50033, UiaNameOmission::NonLabelControl),
        (50025, UiaNameOmission::NonLabelControl),
    ] {
        let raw = raw_control(kind, Some("contenido potencialmente sensible"));
        assert!(!may_read_name(kind, false, Some("Button")));
        let control = sanitize_control(&raw, target()).expect("control sintético");
        assert_eq!(control.control_type, control_type_id_name(kind));
        assert_eq!(control.name, None);
        assert_eq!(control.name_omitted, Some(expected));
    }

    let long_name = "A".repeat(MAX_LABEL_CHARS + 25);
    let raw = raw_control(50002, Some(&long_name));
    let control = sanitize_control(&raw, target()).expect("control sintético");
    let name = control.name.expect("nombre seguro conservado");
    assert!(name.chars().count() <= MAX_LABEL_CHARS);
    assert!(name.ends_with('…'));
}

#[test]
fn degraded_attempts_are_explicit_and_never_carry_a_control() {
    for status in [
        UiaCaptureStatus::Timeout,
        UiaCaptureStatus::Unsupported,
        UiaCaptureStatus::TargetChanged,
        UiaCaptureStatus::ProviderError,
        UiaCaptureStatus::QueueFull,
        UiaCaptureStatus::Stopped,
    ] {
        let finalized = finalize_attempt(UiaAttempt {
            click_seq: 7,
            observed_at_ms: 250,
            target_geometry: target(),
            outcome: UiaAttemptOutcome::Degraded(status),
        });
        assert_eq!(finalized.click_seq, 7);
        assert_eq!(finalized.observed_at_ms, 250);
        assert_eq!(finalized.status, status);
        assert!(finalized.control.is_none());
    }

    let captured = finalize_attempt(UiaAttempt {
        click_seq: 8,
        observed_at_ms: 300,
        target_geometry: target(),
        outcome: UiaAttemptOutcome::Captured(raw_control(50000, Some("Aceptar"))),
    });
    assert_eq!(captured.status, UiaCaptureStatus::Captured);
    assert_eq!(
        captured.control.as_ref().and_then(|c| c.name.as_deref()),
        Some("Aceptar")
    );
}

struct BlockingProvider {
    started: mpsc::Sender<u64>,
    finished: mpsc::Sender<u64>,
    release: mpsc::Receiver<()>,
}

impl super::UiaProvider for BlockingProvider {
    fn query(&mut self, request: &super::UiaRequest) -> UiaAttemptOutcome {
        let _ = self.started.send(request.click_seq);
        let _ = self.release.recv();
        let _ = self.finished.send(request.click_seq);
        UiaAttemptOutcome::Captured(raw_control(50000, Some("Tardío")))
    }
}

struct BlockingHandles {
    started: mpsc::Receiver<u64>,
    release: mpsc::Sender<()>,
    finished: mpsc::Receiver<u64>,
}

fn start_blocking_runtime(
    base: Instant,
    timeout_ms: u64,
    capacity: usize,
) -> (super::UiaRuntime, BlockingHandles) {
    let (started_tx, started_rx) = mpsc::channel();
    let (finished_tx, finished_rx) = mpsc::channel();
    let (release_tx, release_rx) = mpsc::channel();
    let (runtime, notice) =
        super::UiaRuntime::start_with_provider(base, timeout_ms, capacity, move || {
            Ok(Box::new(BlockingProvider {
                started: started_tx,
                finished: finished_tx,
                release: release_rx,
            }) as Box<dyn super::UiaProvider>)
        });
    assert!(
        notice.is_none(),
        "el runtime sintético debe iniciar sin aviso: {notice:?}"
    );
    (
        runtime,
        BlockingHandles {
            started: started_rx,
            release: release_tx,
            finished: finished_rx,
        },
    )
}

fn uia_request(click_seq: u64) -> super::UiaRequest {
    let target_geometry = target();
    super::UiaRequest {
        click_seq,
        point_x: target_geometry.left + 20,
        point_y: target_geometry.top + 20,
        target_hwnd: 0x1234,
        target_pid: 42,
        target_geometry,
    }
}

fn assert_timeout(attempt: &UiaAttempt, click_seq: u64, timeout_ms: u64) {
    assert_eq!(attempt.click_seq, click_seq);
    assert!(
        matches!(
            &attempt.outcome,
            UiaAttemptOutcome::Degraded(UiaCaptureStatus::Timeout)
        ),
        "se esperaba timeout para seq {click_seq}, obtenido {:?}",
        attempt.outcome
    );
    assert!(
        attempt.observed_at_ms >= timeout_ms,
        "observed_at_ms={} timeout_ms={timeout_ms}",
        attempt.observed_at_ms
    );
    assert_eq!(attempt.target_geometry, target());
}

#[test]
fn slow_provider_times_out_from_enqueue_and_discards_late_capture() {
    assert_eq!(super::UIA_QUERY_TIMEOUT_MS, 500);
    let base = Instant::now();
    let (runtime, handles) =
        start_blocking_runtime(base, super::UIA_QUERY_TIMEOUT_MS, super::UIA_QUEUE_CAPACITY);
    let enqueued_at_least_ms = base.elapsed().as_millis() as u64;
    let submitted = Instant::now();
    runtime.submit(uia_request(1)).expect("encolar consulta");
    assert_eq!(
        handles
            .started
            .recv_timeout(Duration::from_secs(1))
            .expect("proveedor iniciado"),
        1
    );
    let attempt = runtime
        .recv_timeout(Duration::from_secs(2))
        .expect("timeout puntual");
    let wall = submitted.elapsed();
    assert_timeout(&attempt, 1, super::UIA_QUERY_TIMEOUT_MS);
    assert!(
        attempt.observed_at_ms >= enqueued_at_least_ms + super::UIA_QUERY_TIMEOUT_MS,
        "observed_at_ms={} enlace={} timeout={}",
        attempt.observed_at_ms,
        enqueued_at_least_ms,
        super::UIA_QUERY_TIMEOUT_MS
    );
    assert!(
        attempt.observed_at_ms <= enqueued_at_least_ms + super::UIA_QUERY_TIMEOUT_MS + 250,
        "observed_at_ms={} enlace={}",
        attempt.observed_at_ms,
        enqueued_at_least_ms
    );
    assert!(
        wall >= Duration::from_millis(450),
        "timeout prematuro: {wall:?}"
    );
    assert!(
        wall < Duration::from_millis(1500),
        "timeout demasiado tarde: {wall:?}"
    );

    handles.release.send(()).expect("liberar proveedor");
    assert_eq!(
        handles
            .finished
            .recv_timeout(Duration::from_secs(1))
            .expect("respuesta tardía"),
        1
    );
    std::thread::sleep(Duration::from_millis(30));
    assert!(
        runtime.try_recv().is_none(),
        "la captura tardía debe descartarse"
    );
}

#[test]
fn pending_deadlines_are_independent_and_queue_is_bounded() {
    let timeout_ms = 200;
    let base = Instant::now();
    let (runtime, handles) = start_blocking_runtime(base, timeout_ms, 3);
    let started = Instant::now();
    runtime.submit(uia_request(1)).expect("seq 1");
    assert_eq!(
        handles
            .started
            .recv_timeout(Duration::from_secs(1))
            .expect("proveedor bloqueado en seq 1"),
        1
    );
    runtime.submit(uia_request(2)).expect("seq 2");
    runtime.submit(uia_request(3)).expect("seq 3");
    assert_eq!(
        runtime.submit(uia_request(4)),
        Err(UiaCaptureStatus::QueueFull)
    );

    let mut attempts = Vec::new();
    for _ in 0..3 {
        attempts.push(
            runtime
                .recv_timeout(Duration::from_millis(timeout_ms * 3))
                .expect("timeout independiente"),
        );
    }
    assert!(
        started.elapsed() < Duration::from_millis(timeout_ms * 3 + 250),
        "los plazos no deben esperar al proveedor bloqueado: {:?}",
        started.elapsed()
    );
    let mut sequences: Vec<u64> = attempts.iter().map(|attempt| attempt.click_seq).collect();
    sequences.sort_unstable();
    assert_eq!(sequences, vec![1, 2, 3]);
    for attempt in &attempts {
        assert_timeout(attempt, attempt.click_seq, timeout_ms);
        assert!(
            attempt.observed_at_ms <= timeout_ms + 300,
            "observed_at_ms={} timeout_ms={timeout_ms}",
            attempt.observed_at_ms
        );
    }
    assert!(
        handles.started.try_recv().is_err(),
        "el proveedor debe seguir bloqueado en la primera consulta"
    );

    runtime
        .submit(uia_request(5))
        .expect("la cola libera cupo al vencer");
    let fifth = runtime
        .recv_timeout(Duration::from_millis(timeout_ms + 500))
        .expect("timeout seq 5");
    assert_timeout(&fifth, 5, timeout_ms);

    handles.release.send(()).expect("liberar proveedor");
    assert_eq!(
        handles
            .finished
            .recv_timeout(Duration::from_secs(1))
            .expect("respuesta tardía"),
        1
    );
    std::thread::sleep(Duration::from_millis(30));
    assert!(
        runtime.try_recv().is_none(),
        "las respuestas tardías deben descartarse"
    );
}

#[test]
fn provider_capture_before_deadline_is_delivered_once_without_timeout() {
    let timeout_ms = 500;
    let base = Instant::now();
    let (runtime, handles) = start_blocking_runtime(base, timeout_ms, 4);
    runtime.submit(uia_request(1)).expect("seq 1");
    assert_eq!(
        handles
            .started
            .recv_timeout(Duration::from_secs(1))
            .expect("proveedor iniciado"),
        1
    );
    handles.release.send(()).expect("liberar proveedor");
    let attempt = runtime
        .recv_timeout(Duration::from_secs(1))
        .expect("captura puntual");
    assert_eq!(attempt.click_seq, 1);
    match &attempt.outcome {
        UiaAttemptOutcome::Captured(raw) => assert_eq!(raw.name.as_deref(), Some("Tardío")),
        other => panic!("se esperaba captura, obtenido {other:?}"),
    }
    assert!(attempt.observed_at_ms < timeout_ms + 150);

    std::thread::sleep(Duration::from_millis(timeout_ms + 100));
    assert!(
        runtime.try_recv().is_none(),
        "no debe emitirse un timeout posterior a la captura"
    );
}

#[test]
fn shutdown_is_bounded_and_cancels_pending_timeout() {
    let timeout_ms = 500;
    let base = Instant::now();
    let (mut runtime, handles) = start_blocking_runtime(base, timeout_ms, 4);
    runtime.submit(uia_request(1)).expect("seq 1");
    assert_eq!(
        handles
            .started
            .recv_timeout(Duration::from_secs(1))
            .expect("proveedor iniciado"),
        1
    );
    std::thread::sleep(Duration::from_millis(20));
    runtime.close_requests();
    let started = Instant::now();
    runtime.shutdown();
    let elapsed = started.elapsed();
    assert!(
        elapsed < Duration::from_millis(150),
        "shutdown no debe esperar al proveedor bloqueado: {elapsed:?}"
    );
    std::thread::sleep(Duration::from_millis(timeout_ms + 100));
    assert!(
        runtime.try_recv().is_none(),
        "shutdown debe cancelar el plazo pendiente"
    );
    handles.release.send(()).expect("liberar proveedor");
    assert_eq!(
        handles
            .finished
            .recv_timeout(Duration::from_secs(1))
            .expect("respuesta tardía"),
        1
    );
    std::thread::sleep(Duration::from_millis(30));
    assert!(
        runtime.try_recv().is_none(),
        "la respuesta tardía debe descartarse tras shutdown"
    );
}
