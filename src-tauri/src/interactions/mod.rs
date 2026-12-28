//! Sesión manual explícita de interacción (primer tramo de TRACE-006).
//!
//! El backend mantiene una única sesión en memoria, con destino local elegido
//! antes de iniciar. Solo se persisten clics izquierdo/derecho aceptados por el
//! filtro de origen sobre la ventana objetivo (o sus hijos) y capturas dirigidas
//! de esa misma ventana. Al detener la sesión no se escribe nada todavía: la
//! exportación a disco es un paso explícito posterior y escribe un bundle nuevo.

pub(crate) mod logic;
#[cfg(test)]
mod tests;
pub(crate) mod uia;

#[cfg(target_os = "windows")]
#[path = "windows.rs"]
mod platform;

#[cfg(not(target_os = "windows"))]
mod platform {
    use std::sync::atomic::AtomicU32;
    use std::sync::mpsc::SyncSender;
    use std::thread::JoinHandle;

    use super::logic::{AcceptedClick, AfterAttempt, ScreenRect};
    use super::MouseHookBinding;

    pub(crate) struct ProcessWatch;

    impl ProcessWatch {
        pub(super) fn open(_process_id: u32) -> Option<Self> {
            None
        }
    }

    #[derive(Debug, Clone, Copy, PartialEq, Eq)]
    pub(crate) enum TargetLiveness {
        Alive,
        WindowClosed,
        AppClosed,
    }

    pub(super) fn parse_hwnd(_handle: &str) -> Result<usize, String> {
        Err("La sesión manual solo está disponible en Windows.".to_owned())
    }

    pub(super) fn target_liveness(
        _hwnd: usize,
        _process_id: u32,
        _process: &mut Option<ProcessWatch>,
    ) -> TargetLiveness {
        TargetLiveness::AppClosed
    }

    pub(super) fn spawn_mouse_hook(
        _binding: MouseHookBinding,
        _sender: SyncSender<AcceptedClick>,
    ) -> Result<JoinHandle<()>, String> {
        Err("La sesión manual solo está disponible en Windows.".to_owned())
    }

    pub(super) fn stop_hook_thread(_thread_id: &AtomicU32) {}

    pub(super) fn capture_after_target(
        _hwnd: usize,
        _process_id: u32,
        _expected: ScreenRect,
    ) -> AfterAttempt {
        AfterAttempt::CaptureFailed
    }

    #[derive(Debug, Clone, Copy, PartialEq, Eq)]
    pub(crate) enum IndicatorState {
        Hidden = 0,
        Recording = 1,
        Paused = 2,
        ReplayRecording = 3,
        ReplayPaused = 4,
    }

    pub(super) fn indicator_set(_state: IndicatorState) {}
}

use std::collections::VecDeque;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, AtomicU8, AtomicUsize, Ordering};
use std::sync::mpsc::{self, Receiver, RecvTimeoutError, Sender, SyncSender};
use std::sync::{Arc, Mutex, MutexGuard, OnceLock};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

use serde::{Deserialize, Serialize};
use trace_evidence::interaction::AfterCaptureStatus;
use trace_evidence::uia::UiaCaptureStatus;
use trace_evidence::{
    filter_text, TargetApplication, Timestamp, WindowsEnvironment, MAX_FIELD_CHARS, MAX_TITLE_CHARS,
};

use crate::capture;

pub use logic::InteractionExportResult;
use logic::{
    encode_frame, AfterCaptureOutcome, FinishedSession, FrameImage, InteractionRecorder,
    RecordClickError, SessionMeta, StopReason,
};
pub(crate) use logic::{AcceptedClick, AfterAttempt, ScreenRect};
pub(crate) use platform::{
    capture_after_target, indicator_set, target_liveness, IndicatorState, ProcessWatch,
    TargetLiveness,
};
use uia::{
    attempt_status, UiaAttempt, UiaAttemptOutcome, UiaRequest, UiaRuntime, UIA_STOP_GRACE_MS,
};

pub(crate) const STATE_ACTIVE: u8 = 1;
pub(crate) const STATE_PAUSED: u8 = 2;
const STATE_STOPPING: u8 = 3;
const STATE_STOPPED: u8 = 4;

pub(crate) const AFTER_CAPTURE_DELAY_MS: u64 = 300;
pub(crate) const CLICK_QUEUE_CAPACITY: usize = 256;
const DEFAULT_TITLE: &str = "Ventana seleccionada";
const INITIAL_CAPTURE_NOTICE: &str =
    "La captura inicial no está disponible para esta ventana; la sesión continuará sin ella.";

/// Atómicas compartidas entre la sesión y el hook de ratón.
///
/// Permite reutilizar exactamente el mismo filtro de origen en la sesión
/// manual y en la captura retroactiva sin compartir el resto de su estado.
#[derive(Clone)]
pub(crate) struct MouseHookBinding {
    pub(crate) state: Arc<AtomicU8>,
    pub(crate) epoch: Arc<AtomicU64>,
    pub(crate) target_hwnd: Arc<AtomicUsize>,
    pub(crate) target_pid: Arc<AtomicU32>,
    pub(crate) hook_thread_id: Arc<AtomicU32>,
    pub(crate) base: Instant,
    pub(crate) latest_click_seq: Arc<AtomicU64>,
    pub(crate) next_click_seq: Arc<AtomicU64>,
}

impl MouseHookBinding {
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn new(
        state: Arc<AtomicU8>,
        epoch: Arc<AtomicU64>,
        target_hwnd: Arc<AtomicUsize>,
        target_pid: Arc<AtomicU32>,
        hook_thread_id: Arc<AtomicU32>,
        base: Instant,
        latest_click_seq: Arc<AtomicU64>,
        next_click_seq: Arc<AtomicU64>,
    ) -> Self {
        Self {
            state,
            epoch,
            target_hwnd,
            target_pid,
            hook_thread_id,
            base,
            latest_click_seq,
            next_click_seq,
        }
    }
}

pub(crate) fn spawn_replay_mouse_hook(
    binding: MouseHookBinding,
    sender: SyncSender<AcceptedClick>,
) -> Result<JoinHandle<()>, String> {
    platform::spawn_mouse_hook(binding, sender)
}

pub(crate) fn stop_replay_mouse_hook(thread_id: &AtomicU32) {
    platform::stop_hook_thread(thread_id);
}

pub(crate) fn parse_target_hwnd(handle: &str) -> Result<usize, String> {
    platform::parse_hwnd(handle)
}

/// Solicitud explícita para iniciar una sesión manual.
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct StartInteractionRequest {
    pub handle: String,
    pub process_id: u32,
    pub destination: String,
    /// Activa de forma opt-in la captura de metadatos UIA seguros.
    #[serde(default)]
    pub uia_enabled: bool,
}

/// Estado observable de la sesión manual para la interfaz.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct InteractionStateView {
    pub phase: String,
    pub destination: Option<String>,
    pub target_title: Option<String>,
    pub target_handle: Option<String>,
    pub target_process_id: Option<u32>,
    pub elapsed_ms: u64,
    pub clicks: u32,
    pub screenshots: u32,
    pub initial_capture_available: bool,
    pub notice: Option<String>,
    pub stop_reason: Option<String>,
    pub exported: Option<InteractionExportResult>,
    pub uia_enabled: bool,
    pub uia_captured: u32,
    pub uia_degraded: u32,
}

impl InteractionStateView {
    fn idle() -> Self {
        Self {
            phase: "idle".to_owned(),
            destination: None,
            target_title: None,
            target_handle: None,
            target_process_id: None,
            elapsed_ms: 0,
            clicks: 0,
            screenshots: 0,
            initial_capture_available: false,
            notice: None,
            stop_reason: None,
            exported: None,
            uia_enabled: false,
            uia_captured: 0,
            uia_degraded: 0,
        }
    }
}

pub(crate) struct SharedSession {
    pub(crate) state: Arc<AtomicU8>,
    pub(crate) epoch: Arc<AtomicU64>,
    pub(crate) target_hwnd: Arc<AtomicUsize>,
    pub(crate) target_pid: Arc<AtomicU32>,
    pub(crate) base: Instant,
    final_elapsed_ms: AtomicU64,
    clicks: AtomicU32,
    screenshots: AtomicU32,
    uia_enabled: bool,
    uia_captured: AtomicU32,
    uia_degraded: AtomicU32,
    initial_capture_available: AtomicBool,
    pub(crate) hook_thread_id: Arc<AtomicU32>,
    pub(crate) latest_click_seq: Arc<AtomicU64>,
    pub(crate) next_click_seq: Arc<AtomicU64>,
    stop_reason: Mutex<Option<StopReason>>,
    notice: Mutex<Option<String>>,
    finished: Mutex<Option<FinishedSession>>,
}

impl SharedSession {
    fn new(
        hwnd: usize,
        process_id: u32,
        base: Instant,
        initial_capture_available: bool,
        uia_enabled: bool,
        notice: Option<String>,
    ) -> Self {
        Self {
            state: Arc::new(AtomicU8::new(STATE_ACTIVE)),
            epoch: Arc::new(AtomicU64::new(1)),
            target_hwnd: Arc::new(AtomicUsize::new(hwnd)),
            target_pid: Arc::new(AtomicU32::new(process_id)),
            base,
            final_elapsed_ms: AtomicU64::new(0),
            clicks: AtomicU32::new(0),
            screenshots: AtomicU32::new(u32::from(initial_capture_available)),
            uia_enabled,
            uia_captured: AtomicU32::new(0),
            uia_degraded: AtomicU32::new(0),
            initial_capture_available: AtomicBool::new(initial_capture_available),
            hook_thread_id: Arc::new(AtomicU32::new(0)),
            latest_click_seq: Arc::new(AtomicU64::new(0)),
            next_click_seq: Arc::new(AtomicU64::new(1)),
            stop_reason: Mutex::new(None),
            notice: Mutex::new(notice),
            finished: Mutex::new(None),
        }
    }

    fn hook_binding(&self) -> MouseHookBinding {
        MouseHookBinding::new(
            self.state.clone(),
            self.epoch.clone(),
            self.target_hwnd.clone(),
            self.target_pid.clone(),
            self.hook_thread_id.clone(),
            self.base,
            self.latest_click_seq.clone(),
            self.next_click_seq.clone(),
        )
    }

    fn elapsed_ms(&self) -> u64 {
        let state = self.state.load(Ordering::Acquire);
        if state == STATE_STOPPED {
            return self.final_elapsed_ms.load(Ordering::Acquire);
        }
        let now = self.base.elapsed().as_millis().min(u128::from(u64::MAX)) as u64;
        if state == STATE_STOPPING {
            let finalized = self.final_elapsed_ms.load(Ordering::Acquire);
            if finalized > 0 {
                return finalized;
            }
        }
        now
    }
}

enum ControlCommand {
    Pause { at_ms: u64 },
    Resume { at_ms: u64 },
    Stop { at_ms: u64, reason: StopReason },
}

struct SessionThreads {
    hook: JoinHandle<()>,
    worker: JoinHandle<()>,
}

struct CurrentSession {
    shared: Arc<SharedSession>,
    control_tx: Sender<ControlCommand>,
    destination: String,
    target_title: String,
    target_handle: String,
    target_pid: u32,
    threads: Option<SessionThreads>,
    exported: Option<InteractionExportResult>,
}

struct InteractionManager {
    current: Option<CurrentSession>,
}

static MANAGER: OnceLock<Mutex<InteractionManager>> = OnceLock::new();
static LAST_EXPORTED_BUNDLE: OnceLock<Mutex<Option<PathBuf>>> = OnceLock::new();

fn manager() -> MutexGuard<'static, InteractionManager> {
    MANAGER
        .get_or_init(|| Mutex::new(InteractionManager { current: None }))
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
}

/// Devuelve la carpeta del último bundle exportado por este proceso.
/// Solo la usa el backend para abrir la revisión sin aceptar rutas del frontend.
pub(crate) fn last_exported_bundle() -> Option<PathBuf> {
    LAST_EXPORTED_BUNDLE
        .get_or_init(|| Mutex::new(None))
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
        .clone()
}

/// Registra el último bundle exportado para habilitar su revisión posterior
/// sin aceptar rutas desde el frontend.
pub(crate) fn remember_exported_bundle(path: PathBuf) {
    if let Ok(mut last) = LAST_EXPORTED_BUNDLE.get_or_init(|| Mutex::new(None)).lock() {
        *last = Some(path);
    }
}

/// Indica si la sesión manual está activa, en pausa o pendiente de exportar.
pub(crate) fn is_occupied() -> bool {
    get_state().phase != "idle"
}

fn begin_stopping(shared: &SharedSession) {
    let previous = shared.state.swap(STATE_STOPPING, Ordering::AcqRel);
    if previous != STATE_STOPPING {
        shared.epoch.fetch_add(1, Ordering::AcqRel);
    }
}

fn update_counts(shared: &SharedSession, recorder: &InteractionRecorder) {
    shared
        .clicks
        .store(recorder.clicks_recorded(), Ordering::Release);
    shared
        .screenshots
        .store(recorder.screenshots_recorded(), Ordering::Release);
    shared
        .initial_capture_available
        .store(recorder.initial_capture_available(), Ordering::Release);
}

fn merge_notices(first: Option<String>, second: Option<String>) -> Option<String> {
    match (first, second) {
        (Some(first), Some(second)) => Some(format!("{first} {second}")),
        (Some(first), None) => Some(first),
        (None, Some(second)) => Some(second),
        (None, None) => None,
    }
}

fn note_uia_degraded(shared: &SharedSession) {
    let mut notice = shared
        .notice
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    if notice
        .as_deref()
        .is_some_and(|text| text.contains("observación UIA"))
    {
        return;
    }
    let message =
        "Alguna observación UIA se degradó explícitamente y se exportará sin control asociado.";
    match notice.as_mut() {
        Some(existing) => {
            existing.push(' ');
            existing.push_str(message);
        }
        None => *notice = Some(message.to_owned()),
    }
}

fn note_uia_attempt_observed(shared: &SharedSession, attempt: &UiaAttempt) {
    if attempt_status(attempt) == UiaCaptureStatus::Captured {
        shared.uia_captured.fetch_add(1, Ordering::AcqRel);
    } else {
        shared.uia_degraded.fetch_add(1, Ordering::AcqRel);
        note_uia_degraded(shared);
    }
}

/// Publica cada intento UIA en el estado compartido en cuanto se resuelve;
/// usa una referencia débil para no retener la sesión si el proveedor queda colgado.
fn attach_uia_feedback(runtime: &UiaRuntime, shared: &Arc<SharedSession>) {
    let shared = Arc::downgrade(shared);
    runtime.set_feedback(move |attempt| {
        if let Some(shared) = shared.upgrade() {
            note_uia_attempt_observed(&shared, attempt);
        }
    });
}

fn consume_uia_attempt(
    attempt: UiaAttempt,
    recorder: &mut InteractionRecorder,
    pending_uia: &mut VecDeque<u64>,
    max_uia_observed: &mut u64,
) {
    let seq = attempt.click_seq;
    let observed_at_ms = attempt.observed_at_ms;
    if let Some(position) = pending_uia.iter().position(|pending| *pending == seq) {
        pending_uia.remove(position);
    }
    if recorder.record_uia_attempt(attempt) {
        *max_uia_observed = (*max_uia_observed).max(observed_at_ms);
    }
}

fn drain_uia_results(
    uia: &Option<UiaRuntime>,
    recorder: &mut InteractionRecorder,
    pending_uia: &mut VecDeque<u64>,
    max_uia_observed: &mut u64,
) {
    while let Some(attempt) = uia.as_ref().and_then(UiaRuntime::try_recv) {
        consume_uia_attempt(attempt, recorder, pending_uia, max_uia_observed);
    }
}

fn submit_uia_request(
    request: UiaRequest,
    uia: &Option<UiaRuntime>,
    recorder: &mut InteractionRecorder,
    shared: &SharedSession,
    pending_uia: &mut VecDeque<u64>,
    max_uia_observed: &mut u64,
) {
    let Some(runtime) = uia.as_ref() else {
        return;
    };
    let click_seq = request.click_seq;
    let geometry = request.target_geometry;
    match runtime.submit(request) {
        Ok(()) => pending_uia.push_back(click_seq),
        Err(status) => {
            let attempt = UiaAttempt {
                click_seq,
                observed_at_ms: shared.elapsed_ms(),
                target_geometry: geometry,
                outcome: UiaAttemptOutcome::Degraded(status),
            };
            note_uia_attempt_observed(shared, &attempt);
            consume_uia_attempt(attempt, recorder, pending_uia, max_uia_observed);
        }
    }
}

pub(crate) fn request_from_click(
    click: &AcceptedClick,
    hwnd: usize,
    process_id: u32,
) -> UiaRequest {
    let point_x = i64::from(click.geometry.left) + i64::from(click.x);
    let point_y = i64::from(click.geometry.top) + i64::from(click.y);
    UiaRequest {
        click_seq: click.seq,
        point_x: point_x.clamp(i64::from(i32::MIN), i64::from(i32::MAX)) as i32,
        point_y: point_y.clamp(i64::from(i32::MIN), i64::from(i32::MAX)) as i32,
        target_hwnd: hwnd,
        target_pid: process_id,
        target_geometry: click.geometry,
    }
}

struct WorkerPlatform<O, L, C, I, S> {
    open_process: O,
    target_liveness: L,
    capture_after_target: C,
    indicator_set: I,
    stop_hook_thread: S,
}

fn run_worker(
    recorder: InteractionRecorder,
    shared: Arc<SharedSession>,
    control_rx: Receiver<ControlCommand>,
    click_rx: Receiver<AcceptedClick>,
    uia: Option<UiaRuntime>,
) {
    let platform = WorkerPlatform {
        open_process: ProcessWatch::open,
        target_liveness: platform::target_liveness,
        capture_after_target: platform::capture_after_target,
        indicator_set: platform::indicator_set,
        stop_hook_thread: |shared: &SharedSession| {
            platform::stop_hook_thread(&shared.hook_thread_id)
        },
    };
    run_worker_with(recorder, shared, control_rx, click_rx, uia, platform);
}

fn run_worker_with<O, L, C, I, S>(
    mut recorder: InteractionRecorder,
    shared: Arc<SharedSession>,
    control_rx: Receiver<ControlCommand>,
    click_rx: Receiver<AcceptedClick>,
    mut uia: Option<UiaRuntime>,
    platform: WorkerPlatform<O, L, C, I, S>,
) where
    O: FnMut(u32) -> Option<ProcessWatch>,
    L: FnMut(usize, u32, &mut Option<ProcessWatch>) -> TargetLiveness,
    C: FnMut(usize, u32, ScreenRect) -> AfterAttempt,
    I: Fn(IndicatorState),
    S: Fn(&SharedSession),
{
    let WorkerPlatform {
        mut open_process,
        mut target_liveness,
        mut capture_after_target,
        indicator_set,
        stop_hook_thread,
    } = platform;
    let process_id = shared.target_pid.load(Ordering::Acquire);
    let hwnd = shared.target_hwnd.load(Ordering::Acquire);
    let mut process = open_process(process_id);

    let mut pending_click: Option<AcceptedClick> = None;
    let mut pending_uia: VecDeque<u64> = VecDeque::new();
    let mut max_uia_observed: u64 = 0;
    let (reason, stop_at_ms) = 'worker: loop {
        drain_uia_results(&uia, &mut recorder, &mut pending_uia, &mut max_uia_observed);
        // Los comandos de control se aplican antes que cualquier clic ya
        // recibido para respetar el orden pausa/reanudación frente al hook.
        loop {
            match control_rx.try_recv() {
                Ok(ControlCommand::Pause { at_ms }) => {
                    recorder.pause(at_ms);
                    update_counts(&shared, &recorder);
                }
                Ok(ControlCommand::Resume { at_ms }) => {
                    recorder.resume(at_ms);
                }
                Ok(ControlCommand::Stop { at_ms, reason }) => {
                    break 'worker (reason, at_ms);
                }
                Err(_) => break,
            }
        }

        if let Some(click) = pending_click.take() {
            if shared.state.load(Ordering::Acquire) == STATE_ACTIVE
                && click.epoch == shared.epoch.load(Ordering::Acquire)
            {
                let deadline = click.at_ms.saturating_add(AFTER_CAPTURE_DELAY_MS);
                let uia_request = uia
                    .as_ref()
                    .map(|_| request_from_click(&click, hwnd, process_id));
                match recorder.record_click(click, deadline) {
                    Ok(()) => {
                        update_counts(&shared, &recorder);
                        if let Some(request) = uia_request {
                            submit_uia_request(
                                request,
                                &uia,
                                &mut recorder,
                                &shared,
                                &mut pending_uia,
                                &mut max_uia_observed,
                            );
                        }
                    }
                    Err(RecordClickError::LimitReached) => {
                        begin_stopping(&shared);
                        let at = shared.elapsed_ms();
                        break 'worker (StopReason::LimitReached, at);
                    }
                }
            }
        } else {
            match click_rx.recv_timeout(Duration::from_millis(40)) {
                Ok(click) => {
                    pending_click = Some(click);
                    continue;
                }
                Err(RecvTimeoutError::Timeout) => {}
                Err(RecvTimeoutError::Disconnected) => {
                    begin_stopping(&shared);
                    let at = shared.elapsed_ms();
                    break 'worker (StopReason::User, at);
                }
            }
        }

        let state = shared.state.load(Ordering::Acquire);
        if state == STATE_ACTIVE || state == STATE_PAUSED {
            match target_liveness(hwnd, process_id, &mut process) {
                TargetLiveness::Alive => {}
                liveness => {
                    begin_stopping(&shared);
                    let at = shared.elapsed_ms();
                    let reason = match liveness {
                        TargetLiveness::AppClosed => StopReason::AppClosed,
                        TargetLiveness::WindowClosed | TargetLiveness::Alive => {
                            StopReason::TargetClosed
                        }
                    };
                    break 'worker (reason, at);
                }
            }
        }

        if state == STATE_ACTIVE {
            if let Some(deadline) = recorder.pending_deadline_ms() {
                if shared.elapsed_ms() >= deadline {
                    let Some(seq) = recorder.pending_seq() else {
                        continue;
                    };
                    if shared.latest_click_seq.load(Ordering::Acquire) != seq {
                        recorder.cancel_pending(AfterCaptureStatus::AmbiguousOverlap);
                        update_counts(&shared, &recorder);
                        continue;
                    }
                    let Some(geometry) = recorder.pending_geometry() else {
                        continue;
                    };
                    let attempt = capture_after_target(hwnd, process_id, geometry);
                    let after_state = shared.state.load(Ordering::Acquire);
                    if after_state != STATE_ACTIVE {
                        let status = if after_state == STATE_PAUSED {
                            AfterCaptureStatus::Paused
                        } else {
                            AfterCaptureStatus::Stopped
                        };
                        recorder.cancel_pending(status);
                        update_counts(&shared, &recorder);
                        continue;
                    }
                    if shared.latest_click_seq.load(Ordering::Acquire) != seq {
                        recorder.cancel_pending(AfterCaptureStatus::AmbiguousOverlap);
                        update_counts(&shared, &recorder);
                        continue;
                    }
                    let completed_at = shared.elapsed_ms();
                    let outcome = recorder.complete_after_capture(completed_at, seq, attempt);
                    update_counts(&shared, &recorder);
                    match outcome {
                        AfterCaptureOutcome::Unlinked(AfterCaptureStatus::TargetClosed) => {
                            begin_stopping(&shared);
                            let at = shared.elapsed_ms();
                            break 'worker (StopReason::TargetClosed, at);
                        }
                        AfterCaptureOutcome::Unlinked(AfterCaptureStatus::LimitReached) => {
                            begin_stopping(&shared);
                            let at = shared.elapsed_ms();
                            break 'worker (StopReason::LimitReached, at);
                        }
                        _ => {}
                    }
                }
            }
        }
    };

    begin_stopping(&shared);
    if let Some(runtime) = uia.as_mut() {
        runtime.close_requests();
        let deadline = Instant::now() + Duration::from_millis(UIA_STOP_GRACE_MS);
        while !pending_uia.is_empty() {
            while let Some(attempt) = runtime.try_recv() {
                consume_uia_attempt(
                    attempt,
                    &mut recorder,
                    &mut pending_uia,
                    &mut max_uia_observed,
                );
            }
            if pending_uia.is_empty() {
                break;
            }
            let now = Instant::now();
            if now >= deadline {
                break;
            }
            let wait = deadline
                .saturating_duration_since(now)
                .min(Duration::from_millis(20));
            if let Some(attempt) = runtime.recv_timeout(wait) {
                consume_uia_attempt(
                    attempt,
                    &mut recorder,
                    &mut pending_uia,
                    &mut max_uia_observed,
                );
            }
        }
        runtime.shutdown();
        while let Some(attempt) = runtime.try_recv() {
            consume_uia_attempt(
                attempt,
                &mut recorder,
                &mut pending_uia,
                &mut max_uia_observed,
            );
        }
        while let Some(seq) = pending_uia.pop_front() {
            let attempt = UiaAttempt {
                click_seq: seq,
                observed_at_ms: stop_at_ms,
                target_geometry: ScreenRect {
                    left: 0,
                    top: 0,
                    width: 0,
                    height: 0,
                },
                outcome: UiaAttemptOutcome::Degraded(UiaCaptureStatus::Stopped),
            };
            note_uia_attempt_observed(&shared, &attempt);
            consume_uia_attempt(
                attempt,
                &mut recorder,
                &mut pending_uia,
                &mut max_uia_observed,
            );
        }
        runtime.join_if_finished();
    }
    let final_stop_ms = stop_at_ms.max(max_uia_observed);
    recorder.stop(final_stop_ms, reason);
    let built = recorder.build();
    let duration_ms = final_stop_ms;
    match built {
        Ok(built) => {
            shared.clicks.store(built.click_count, Ordering::Release);
            shared
                .screenshots
                .store(built.screenshot_count, Ordering::Release);
            shared
                .uia_captured
                .store(built.uia_captured_count, Ordering::Release);
            shared
                .uia_degraded
                .store(built.uia_degraded_count, Ordering::Release);
            *shared
                .stop_reason
                .lock()
                .unwrap_or_else(|poisoned| poisoned.into_inner()) = Some(reason);
            *shared
                .finished
                .lock()
                .unwrap_or_else(|poisoned| poisoned.into_inner()) =
                Some(FinishedSession { built, duration_ms });
        }
        Err(_) => {
            *shared
                .stop_reason
                .lock()
                .unwrap_or_else(|poisoned| poisoned.into_inner()) = Some(reason);
            *shared
                .notice
                .lock()
                .unwrap_or_else(|poisoned| poisoned.into_inner()) = Some(
                "No se pudo construir la evidencia de la sesión. No se exportó ningún archivo."
                    .to_owned(),
            );
        }
    }
    shared
        .final_elapsed_ms
        .store(duration_ms, Ordering::Release);
    shared.state.store(STATE_STOPPED, Ordering::Release);
    indicator_set(IndicatorState::Hidden);
    stop_hook_thread(&shared);
}

fn state_view(current: &CurrentSession) -> InteractionStateView {
    let state = current.shared.state.load(Ordering::Acquire);
    let phase = if current.exported.is_some() {
        "exported"
    } else {
        match state {
            STATE_ACTIVE => "active",
            STATE_PAUSED => "paused",
            STATE_STOPPING => "stopping",
            STATE_STOPPED => "stopped",
            _ => "idle",
        }
    };
    let stop_reason = current
        .shared
        .stop_reason
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
        .map(|reason| reason.as_str().to_owned());
    let notice = current
        .shared
        .notice
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
        .clone();
    InteractionStateView {
        phase: phase.to_owned(),
        destination: Some(current.destination.clone()),
        target_title: Some(current.target_title.clone()),
        target_handle: Some(current.target_handle.clone()),
        target_process_id: Some(current.target_pid),
        elapsed_ms: current.shared.elapsed_ms(),
        clicks: current.shared.clicks.load(Ordering::Acquire),
        screenshots: current.shared.screenshots.load(Ordering::Acquire),
        initial_capture_available: current
            .shared
            .initial_capture_available
            .load(Ordering::Acquire),
        notice,
        stop_reason,
        exported: current.exported.clone(),
        uia_enabled: current.shared.uia_enabled,
        uia_captured: current.shared.uia_captured.load(Ordering::Acquire),
        uia_degraded: current.shared.uia_degraded.load(Ordering::Acquire),
    }
}

fn reap_if_stopped(current: &mut CurrentSession) {
    if current.shared.state.load(Ordering::Acquire) == STATE_STOPPED {
        if let Some(threads) = current.threads.take() {
            platform::stop_hook_thread(&current.shared.hook_thread_id);
            let _ = threads.hook.join();
            let _ = threads.worker.join();
            platform::indicator_set(IndicatorState::Hidden);
        }
    }
}

fn join_stopping(current: &mut CurrentSession) {
    if let Some(threads) = current.threads.take() {
        let _ = threads.worker.join();
        platform::stop_hook_thread(&current.shared.hook_thread_id);
        let _ = threads.hook.join();
        platform::indicator_set(IndicatorState::Hidden);
    }
}

pub(crate) fn prepare_metadata(
    title_source: &str,
    process_name: Option<&str>,
    os_version_source: &str,
    os_build_source: Option<&str>,
    captured_at_source: &str,
    fallback_title: &str,
) -> Result<(SessionMeta, Timestamp), String> {
    let title_body = capture::inline_text(title_source, MAX_TITLE_CHARS, fallback_title);
    let title = filter_text(&format!("Sesión manual · {title_body}"), MAX_TITLE_CHARS);
    let application_name = match process_name {
        Some(name) => capture::inline_text(name, MAX_FIELD_CHARS, DEFAULT_TITLE),
        None => title_body,
    };
    let executable = capture::executable_file_name(process_name);
    let os_version = capture::inline_text(os_version_source, MAX_FIELD_CHARS, "Windows");
    let os_build = capture::optional_inline_text(os_build_source, MAX_FIELD_CHARS);
    let captured_at = Timestamp::new(captured_at_source).map_err(|_| {
        "No se pudo registrar una hora UTC válida para la sesión. No se inició la observación."
            .to_owned()
    })?;
    let stamp = capture::stamp_from_timestamp(&captured_at)?;
    let session_id = format!("TRACE-{stamp}");
    let meta = SessionMeta {
        session_id,
        title,
        captured_at: captured_at.clone(),
        environment: WindowsEnvironment {
            os_version,
            os_build,
            locale: None,
            display_scale_percent: None,
        },
        application: TargetApplication {
            name: application_name,
            version: None,
            executable,
        },
    };
    Ok((meta, captured_at))
}

fn frame_from_captured(captured: &capture::CapturedWindow) -> Result<FrameImage, String> {
    if captured.width == 0 || captured.height == 0 {
        return Err(
            "La ventana seleccionada no devolvió una imagen válida. No se inició la sesión."
                .to_owned(),
        );
    }
    encode_frame(captured.width, captured.height, &captured.rgb).map_err(|_| {
        "No se pudo preparar la captura inicial como PNG. No se inició la sesión.".to_owned()
    })
}

/// Inicia una sesión manual explícita sobre una ventana ya seleccionada.
pub(crate) fn start_session(
    request: StartInteractionRequest,
) -> Result<InteractionStateView, String> {
    // La exclusión con la captura retroactiva se decide bajo el mismo cerrojo
    // que usa el arranque retroactivo, antes de tocar el destino o el hook.
    let _session_gate = crate::replay::session_arbiter();
    if crate::replay::is_occupied() {
        return Err(
            "Hay una captura retroactiva en curso o pendiente de guardar. Descártala antes de iniciar una sesión manual."
                .to_owned(),
        );
    }
    let mut guard = manager();
    let manager = &mut *guard;

    if let Some(current) = manager.current.as_mut() {
        reap_if_stopped(current);
        if current.exported.is_none() {
            let state = current.shared.state.load(Ordering::Acquire);
            let message = match state {
                STATE_ACTIVE | STATE_PAUSED => {
                    "Ya hay una sesión manual en curso. Páusala o detenla antes de iniciar otra."
                }
                _ => {
                    "Hay una sesión detenida pendiente de exportar o descartar. Ciérrala antes de iniciar otra."
                }
            };
            return Err(message.to_owned());
        }
    }
    if let Some(mut previous) = manager.current.take() {
        reap_if_stopped(&mut previous);
        if previous.threads.is_some() {
            join_stopping(&mut previous);
        }
    }

    let destination_path = capture::validate_destination(&request.destination)?;
    if request.process_id == 0 {
        return Err(
            "El PID de la ventana no es válido. Actualiza la lista y vuelve a seleccionar una ventana."
                .to_owned(),
        );
    }

    let _ = capture::inspect_session_target(&request.handle, request.process_id)?;
    let hwnd = platform::parse_hwnd(&request.handle)?;

    let initial_capture =
        capture::capture_window_frame_for_session(&request.handle, request.process_id);
    let (title, process_name, os_version, os_build, captured_at_source, initial_frame, notice) =
        match initial_capture {
            Ok(captured) => {
                let frame = frame_from_captured(&captured)?;
                (
                    captured.window_title.clone(),
                    captured.process_name.clone(),
                    captured.os_version.clone(),
                    captured.os_build.clone(),
                    captured.captured_at.clone(),
                    Some(frame),
                    None,
                )
            }
            Err(_) => {
                // Si el objetivo sigue siendo válido, la captura inicial es
                // opcional; si ya no lo es, se informa el error de validación.
                let (title, process_name) =
                    capture::inspect_session_target(&request.handle, request.process_id)?;
                let (os_version, os_build) = capture::current_windows_environment();
                let captured_at_source = capture::current_utc_timestamp();
                (
                    title,
                    process_name,
                    os_version,
                    os_build,
                    captured_at_source,
                    None,
                    Some(INITIAL_CAPTURE_NOTICE.to_owned()),
                )
            }
        };

    let (meta, _captured_at) = prepare_metadata(
        &title,
        process_name.as_deref(),
        &os_version,
        os_build.as_deref(),
        &captured_at_source,
        DEFAULT_TITLE,
    )?;
    let base = Instant::now();
    let recorder = if request.uia_enabled {
        InteractionRecorder::new_with_uia(meta, initial_frame, true)
    } else {
        InteractionRecorder::new(meta, initial_frame)
    }
    .map_err(|_| {
        "No se pudo preparar la evidencia de la sesión. No se inició la observación.".to_owned()
    })?;
    let (uia_runtime, uia_notice) = if request.uia_enabled {
        let (runtime, uia_notice) = UiaRuntime::start(base);
        (Some(runtime), uia_notice)
    } else {
        (None, None)
    };
    let notice = merge_notices(notice, uia_notice);
    let shared = Arc::new(SharedSession::new(
        hwnd,
        request.process_id,
        base,
        recorder.initial_capture_available(),
        request.uia_enabled,
        notice,
    ));
    if let Some(runtime) = uia_runtime.as_ref() {
        attach_uia_feedback(runtime, &shared);
    }

    let (control_tx, control_rx) = mpsc::channel::<ControlCommand>();
    let (click_tx, click_rx) = mpsc::sync_channel::<AcceptedClick>(CLICK_QUEUE_CAPACITY);
    let worker_shared = shared.clone();
    let worker = thread::Builder::new()
        .name("trace-interaction-worker".to_owned())
        .spawn(move || run_worker(recorder, worker_shared, control_rx, click_rx, uia_runtime))
        .map_err(|_| {
            "No se pudo iniciar el hilo de la sesión manual. Vuelve a intentarlo.".to_owned()
        })?;

    let hook = match platform::spawn_mouse_hook(shared.hook_binding(), click_tx) {
        Ok(hook) => hook,
        Err(message) => {
            begin_stopping(&shared);
            let at = shared.elapsed_ms();
            let _ = control_tx.send(ControlCommand::Stop {
                at_ms: at,
                reason: StopReason::User,
            });
            let _ = worker.join();
            platform::indicator_set(IndicatorState::Hidden);
            return Err(message);
        }
    };

    platform::indicator_set(IndicatorState::Recording);
    manager.current = Some(CurrentSession {
        shared,
        control_tx,
        destination: capture::path_to_string(&destination_path),
        target_title: title,
        target_handle: request.handle,
        target_pid: request.process_id,
        threads: Some(SessionThreads { hook, worker }),
        exported: None,
    });
    Ok(state_view(
        manager.current.as_ref().expect("sesión recién insertada"),
    ))
}

/// Pausa la observación; el hook deja de aceptar clics inmediatamente.
pub(crate) fn pause_session() -> Result<InteractionStateView, String> {
    let mut guard = manager();
    let Some(current) = guard.current.as_mut() else {
        return Err("No hay ninguna sesión manual activa que pausar.".to_owned());
    };
    reap_if_stopped(current);
    let state = current.shared.state.load(Ordering::Acquire);
    if state == STATE_PAUSED {
        return Ok(state_view(current));
    }
    if state != STATE_ACTIVE {
        return Err("La sesión manual ya no está activa.".to_owned());
    }
    if current
        .shared
        .state
        .compare_exchange(
            STATE_ACTIVE,
            STATE_PAUSED,
            Ordering::AcqRel,
            Ordering::Acquire,
        )
        .is_err()
    {
        return Err("La sesión manual cambió de estado. Vuelve a intentarlo.".to_owned());
    }
    current.shared.epoch.fetch_add(1, Ordering::AcqRel);
    let at_ms = current.shared.elapsed_ms();
    if current
        .control_tx
        .send(ControlCommand::Pause { at_ms })
        .is_err()
    {
        return Err("No se pudo comunicar con la sesión manual.".to_owned());
    }
    platform::indicator_set(IndicatorState::Paused);
    Ok(state_view(current))
}

/// Reanuda la observación tras una pausa.
pub(crate) fn resume_session() -> Result<InteractionStateView, String> {
    let mut guard = manager();
    let Some(current) = guard.current.as_mut() else {
        return Err("No hay ninguna sesión manual en pausa que reanudar.".to_owned());
    };
    reap_if_stopped(current);
    let state = current.shared.state.load(Ordering::Acquire);
    if state == STATE_ACTIVE {
        return Ok(state_view(current));
    }
    if state != STATE_PAUSED {
        return Err("La sesión manual ya no está en pausa.".to_owned());
    }
    if current
        .shared
        .state
        .compare_exchange(
            STATE_PAUSED,
            STATE_ACTIVE,
            Ordering::AcqRel,
            Ordering::Acquire,
        )
        .is_err()
    {
        return Err("La sesión manual cambió de estado. Vuelve a intentarlo.".to_owned());
    }
    current.shared.epoch.fetch_add(1, Ordering::AcqRel);
    let at_ms = current.shared.elapsed_ms();
    if current
        .control_tx
        .send(ControlCommand::Resume { at_ms })
        .is_err()
    {
        return Err("No se pudo comunicar con la sesión manual.".to_owned());
    }
    platform::indicator_set(IndicatorState::Recording);
    Ok(state_view(current))
}

/// Detiene la observación sin escribir archivos todavía.
pub(crate) fn stop_session() -> Result<InteractionStateView, String> {
    let mut guard = manager();
    let Some(current) = guard.current.as_mut() else {
        return Err("No hay ninguna sesión manual que detener.".to_owned());
    };
    reap_if_stopped(current);
    let state = current.shared.state.load(Ordering::Acquire);
    if state == STATE_STOPPED || current.exported.is_some() {
        return Ok(state_view(current));
    }
    if state == STATE_STOPPING {
        join_stopping(current);
        return Ok(state_view(current));
    }
    if state != STATE_ACTIVE && state != STATE_PAUSED {
        return Ok(state_view(current));
    }
    begin_stopping(&current.shared);
    let at_ms = current.shared.elapsed_ms();
    let _ = current.control_tx.send(ControlCommand::Stop {
        at_ms,
        reason: StopReason::User,
    });
    if let Some(threads) = current.threads.take() {
        let _ = threads.worker.join();
        platform::stop_hook_thread(&current.shared.hook_thread_id);
        let _ = threads.hook.join();
    }
    platform::indicator_set(IndicatorState::Hidden);
    Ok(state_view(current))
}

/// Exporta la sesión detenida a una carpeta nueva del destino local elegido.
pub(crate) fn export_session() -> Result<InteractionStateView, String> {
    let mut guard = manager();
    let Some(current) = guard.current.as_mut() else {
        return Err("No hay ninguna sesión manual detenida para exportar.".to_owned());
    };
    reap_if_stopped(current);
    if current.exported.is_some() {
        return Err("La sesión manual ya se exportó.".to_owned());
    }
    let state = current.shared.state.load(Ordering::Acquire);
    if state == STATE_STOPPING {
        join_stopping(current);
    } else if state != STATE_STOPPED {
        return Err("Detén la sesión manual antes de exportar la evidencia.".to_owned());
    }
    if current.shared.state.load(Ordering::Acquire) != STATE_STOPPED {
        return Err("La sesión manual aún se está deteniendo. Vuelve a intentarlo.".to_owned());
    }
    let destination = capture::validate_destination(&current.destination)?;
    let shared = current.shared.clone();
    let result = {
        let finished_guard = shared
            .finished
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        let Some(finished) = finished_guard.as_ref() else {
            return Err(
                "No hay evidencia válida preparada para exportar. No se guardó ningún archivo."
                    .to_owned(),
            );
        };
        logic::export_bundle(&destination, finished)?
    };
    let exported_path = PathBuf::from(&result.bundle_directory);
    remember_exported_bundle(exported_path);
    current.exported = Some(result);
    Ok(state_view(current))
}

/// Descarta la sesión detenida o ya exportada y libera la memoria asociada.
pub(crate) fn discard_session() -> Result<InteractionStateView, String> {
    let mut guard = manager();
    let Some(current) = guard.current.as_mut() else {
        return Ok(InteractionStateView::idle());
    };
    reap_if_stopped(current);
    let state = current.shared.state.load(Ordering::Acquire);
    if state == STATE_ACTIVE || state == STATE_PAUSED {
        return Err("Detén la sesión manual antes de descartarla.".to_owned());
    }
    if state == STATE_STOPPING {
        return Err(
            "Espera a que la sesión manual termine de detenerse antes de descartarla.".to_owned(),
        );
    }
    let Some(mut current) = guard.current.take() else {
        return Ok(InteractionStateView::idle());
    };
    if current.threads.is_some() {
        join_stopping(&mut current);
    }
    platform::indicator_set(IndicatorState::Hidden);
    Ok(InteractionStateView::idle())
}

/// Consulta el estado actual sin bloquear la interfaz.
pub(crate) fn get_state() -> InteractionStateView {
    let mut guard = manager();
    let Some(current) = guard.current.as_mut() else {
        return InteractionStateView::idle();
    };
    reap_if_stopped(current);
    state_view(current)
}
