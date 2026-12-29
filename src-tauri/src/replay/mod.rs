//! Captura retroactiva opt-in en memoria para TRACE.
//!
//! La sesión reutiliza el filtro de clics, la captura dirigida de ventanas,
//! UI Automation con timeout y el indicador nativo de la sesión manual. El
//! anillo y la instantánea pendiente viven en `trace-replay-buffer`; aquí solo
//! se orquestan el hook, el worker de captura y la exportación voluntaria a un
//! bundle `session.json` + `session.md` + PNG compatible con la revisión.

pub(crate) mod logic;
#[cfg(test)]
mod tests;

use std::collections::VecDeque;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, AtomicU8, AtomicUsize, Ordering};
use std::sync::mpsc::{self, Receiver, Sender};
use std::sync::{Arc, Mutex, MutexGuard, OnceLock};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

use serde::{Deserialize, Serialize};
use trace_evidence::interaction::AfterCaptureStatus;
use trace_evidence::uia::UiaCaptureStatus;
use trace_evidence::{Identifier, Timestamp, MAX_TITLE_CHARS};
use trace_replay_buffer::limits::{
    DEFAULT_MAX_BYTES, DEFAULT_MAX_EVENTS, DEFAULT_MAX_POST_CONTEXT_MS, DEFAULT_MAX_SCREENSHOTS,
    DEFAULT_MAX_SCREENSHOT_BYTES, MAX_POST_CONTEXT_MS,
};
use trace_replay_buffer::{
    BufferStats, CaptureTarget, ClickInput, ClickToken, EnableOptions, MarkRequest, ReplayBuffer,
    ReplayConfig, ReplayError, ReplaySnapshot, ScreenshotInput, ScreenshotToken,
    UiaObservationInput,
};

use crate::capture;
use crate::interactions::uia::{finalize_attempt, UiaAttempt, UiaRuntime, UIA_STOP_GRACE_MS};
use crate::interactions::{
    self, capture_after_target, indicator_set, parse_target_hwnd, prepare_metadata,
    request_from_click, spawn_replay_mouse_hook, stop_replay_mouse_hook, target_liveness,
    AcceptedClick, AfterAttempt, IndicatorState, MouseHookBinding, ProcessWatch, ScreenRect,
    TargetLiveness, AFTER_CAPTURE_DELAY_MS, CLICK_QUEUE_CAPACITY, STATE_ACTIVE, STATE_PAUSED,
};

pub use logic::ReplayExportResult;
use logic::{
    build_replay_config, parse_hotkey, replay_error_message, validate_mark_options,
    write_replay_bundle, HotkeySpec, ReplayConfigInput, CLOSE_RECOVERY_EMPTY_NOTICE,
    CLOSE_RECOVERY_FAILED_NOTICE, CLOSE_RECOVERY_LABEL, CLOSE_RECOVERY_NOTICE, DEFAULT_HOTKEY,
    DEFAULT_MARK_LABEL, DEFAULT_POST_CONTEXT_MS, DEFAULT_RETENTION_SECONDS,
};

const STATE_STOPPING: u8 = 3;
const STATE_STOPPED: u8 = 4;
const CAPTURE_INTERVAL_MS: u64 = 2_000;
const HOTKEY_ID: i32 = 0x5452;

static MANAGER: OnceLock<Mutex<ReplayManager>> = OnceLock::new();
static SESSION_GATE: OnceLock<Mutex<()>> = OnceLock::new();

#[derive(Default)]
struct ReplayManager {
    current: Option<CurrentReplay>,
}

fn manager() -> MutexGuard<'static, ReplayManager> {
    MANAGER
        .get_or_init(|| Mutex::new(ReplayManager::default()))
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
}

/// Cerrojo compartido con el arranque de la sesión manual para hacer atómica
/// la exclusión mutua entre ambos modos.
pub(crate) fn session_arbiter() -> MutexGuard<'static, ()> {
    SESSION_GATE
        .get_or_init(|| Mutex::new(()))
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
}

/// Solicitud explícita de activación retroactiva sobre una única ventana.
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct StartReplayRequest {
    pub handle: String,
    pub process_id: u32,
    #[serde(default)]
    pub uia_enabled: bool,
    /// Recuperación opt-in solo para esta sesión: si el objetivo se cierra o
    /// pierde mientras se captura sin marca previa, congela en RAM una
    /// instantánea etiquetada «Cierre detectado» para guardar/descartar.
    /// Desactivada por defecto y no aplicable a pausa, parada manual ni cierre
    /// de TRACE.
    #[serde(default)]
    pub recover_unmarked_on_close: bool,
    #[serde(default)]
    pub retention_seconds: Option<u64>,
    #[serde(default)]
    pub max_total_mb: Option<u64>,
    #[serde(default)]
    pub max_screenshots: Option<usize>,
    #[serde(default)]
    pub hotkey: Option<String>,
    #[serde(default)]
    pub label: Option<String>,
    #[serde(default)]
    pub post_context_ms: Option<u64>,
}

/// Petición del botón o del atajo para marcar un bug.
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MarkReplayRequest {
    #[serde(default)]
    pub label: Option<String>,
    #[serde(default)]
    pub post_context_ms: Option<u64>,
}

/// Actualización de etiqueta, contexto posterior o atajo.
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct UpdateReplayOptionsRequest {
    #[serde(default)]
    pub label: Option<String>,
    #[serde(default)]
    pub post_context_ms: Option<u64>,
    #[serde(default)]
    pub hotkey: Option<String>,
}

/// Guardado voluntario de la instantánea pendiente en una carpeta elegida.
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SaveReplaySnapshotRequest {
    pub destination: String,
}

/// Configuración efectiva de retención y límites.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ReplayConfigView {
    pub duration_ms: u64,
    pub max_bytes: usize,
    pub max_screenshot_bytes: usize,
    pub max_screenshots: usize,
    pub max_events: usize,
    pub max_post_context_ms: u64,
}

impl ReplayConfigView {
    fn from_config(config: &ReplayConfig) -> Self {
        Self {
            duration_ms: config.duration_ms,
            max_bytes: config.max_bytes,
            max_screenshot_bytes: config.max_screenshot_bytes,
            max_screenshots: config.max_screenshots,
            max_events: config.max_events,
            max_post_context_ms: config.max_post_context_ms,
        }
    }

    fn defaults() -> Self {
        Self {
            duration_ms: DEFAULT_RETENTION_SECONDS.saturating_mul(1_000),
            max_bytes: DEFAULT_MAX_BYTES,
            max_screenshot_bytes: DEFAULT_MAX_SCREENSHOT_BYTES,
            max_screenshots: DEFAULT_MAX_SCREENSHOTS,
            max_events: DEFAULT_MAX_EVENTS,
            max_post_context_ms: DEFAULT_MAX_POST_CONTEXT_MS.max(MAX_POST_CONTEXT_MS),
        }
    }
}

/// Estadísticas de retención actuales del búfer.
#[derive(Debug, Clone, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ReplayStatsView {
    pub live_events: usize,
    pub live_screenshots: usize,
    pub live_png_bytes: usize,
    pub pending_events: usize,
    pub pending_screenshots: usize,
    pub pending_png_bytes: usize,
    pub retained_events: usize,
    pub retained_screenshots: usize,
    pub retained_png_bytes: usize,
}

impl From<BufferStats> for ReplayStatsView {
    fn from(stats: BufferStats) -> Self {
        Self {
            live_events: stats.live_events,
            live_screenshots: stats.live_screenshots,
            live_png_bytes: stats.live_png_bytes,
            pending_events: stats.pending_events,
            pending_screenshots: stats.pending_screenshots,
            pending_png_bytes: stats.pending_png_bytes,
            retained_events: stats.retained_events,
            retained_screenshots: stats.retained_screenshots,
            retained_png_bytes: stats.retained_png_bytes,
        }
    }
}

/// Estado visible de la instantánea marcada pendiente.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ReplayPendingView {
    pub snapshot_id: String,
    pub session_id: String,
    pub label: String,
    pub marked_at_ms: u64,
    pub post_context_ms: u64,
    pub deadline_at_ms: Option<u64>,
    pub context_open: bool,
    pub captured_post_context_ms: Option<u64>,
    pub unsaved_snapshot: bool,
    pub recovered_on_close: bool,
}

/// Estado del atajo global configurado.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ReplayHotkeyView {
    pub configured: String,
    pub registered: bool,
    pub conflict: bool,
    pub message: Option<String>,
}

#[derive(Debug, Clone)]
struct HotkeyStatus {
    configured: String,
    registered: bool,
    conflict: bool,
    message: Option<String>,
}

impl HotkeyStatus {
    fn inactive(configured: String) -> Self {
        Self {
            configured,
            registered: false,
            conflict: false,
            message: None,
        }
    }

    fn view(&self) -> ReplayHotkeyView {
        ReplayHotkeyView {
            configured: self.configured.clone(),
            registered: self.registered,
            conflict: self.conflict,
            message: self.message.clone(),
        }
    }
}

/// Estado observable de la captura retroactiva para la interfaz.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ReplayStateView {
    pub phase: String,
    pub target_title: Option<String>,
    pub target_handle: Option<String>,
    pub target_process_id: Option<u32>,
    pub elapsed_ms: u64,
    pub uia_enabled: bool,
    pub recover_unmarked_on_close: bool,
    pub uia_captured: u32,
    pub uia_degraded: u32,
    pub clicks: u32,
    pub label: String,
    pub post_context_ms: u64,
    pub config: ReplayConfigView,
    pub stats: ReplayStatsView,
    pub hotkey: ReplayHotkeyView,
    pub pending: Option<ReplayPendingView>,
    pub stop_reason: Option<String>,
    pub notice: Option<String>,
    pub exported: Option<ReplayExportResult>,
}

impl ReplayStateView {
    fn idle() -> Self {
        Self {
            phase: "idle".to_owned(),
            target_title: None,
            target_handle: None,
            target_process_id: None,
            elapsed_ms: 0,
            uia_enabled: false,
            recover_unmarked_on_close: false,
            uia_captured: 0,
            uia_degraded: 0,
            clicks: 0,
            label: DEFAULT_MARK_LABEL.to_owned(),
            post_context_ms: DEFAULT_POST_CONTEXT_MS,
            config: ReplayConfigView::defaults(),
            stats: ReplayStatsView::default(),
            hotkey: ReplayHotkeyView {
                configured: DEFAULT_HOTKEY.to_owned(),
                registered: false,
                conflict: false,
                message: None,
            },
            pending: None,
            stop_reason: None,
            notice: None,
            exported: None,
        }
    }
}

#[derive(Debug, Clone)]
struct MarkOptions {
    label: String,
    post_context_ms: u64,
}

#[derive(Debug, Clone)]
struct UnsavedSnapshot {
    snapshot: ReplaySnapshot,
    recovered_on_close: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ReplayControl {
    Stop,
}

struct ReplayShared {
    state: Arc<AtomicU8>,
    epoch: Arc<AtomicU64>,
    target_hwnd: Arc<AtomicUsize>,
    target_pid: Arc<AtomicU32>,
    hook_thread_id: Arc<AtomicU32>,
    latest_click_seq: Arc<AtomicU64>,
    next_click_seq: Arc<AtomicU64>,
    base: Instant,
    target_title: String,
    target_handle: String,
    uia_enabled: bool,
    recover_unmarked_on_close: bool,
    buffer: Mutex<ReplayBuffer>,
    mark_options: Mutex<MarkOptions>,
    pending_label: Mutex<Option<String>>,
    notice: Mutex<Option<String>>,
    stop_reason: Mutex<Option<String>>,
    hotkey_status: Mutex<HotkeyStatus>,
    active_hotkey_stop: Mutex<Option<Arc<AtomicBool>>>,
    unsaved_snapshot: Mutex<Option<UnsavedSnapshot>>,
    exported: Mutex<Option<ReplayExportResult>>,
    exporting: AtomicBool,
    clicks: AtomicU32,
    uia_captured: AtomicU32,
    uia_degraded: AtomicU32,
    elapsed_at_stop_ms: AtomicU64,
}

impl ReplayShared {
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
        if state == STATE_STOPPED || state == STATE_STOPPING {
            let stopped = self.elapsed_at_stop_ms.load(Ordering::Acquire);
            if stopped > 0 {
                return stopped;
            }
        }
        self.base.elapsed().as_millis().min(u128::from(u64::MAX)) as u64
    }
}

struct CurrentReplay {
    shared: Arc<ReplayShared>,
    control_tx: Sender<ReplayControl>,
    threads: Option<ReplayThreads>,
    hotkey: Option<HotkeyRegistration>,
}

struct ReplayThreads {
    hook: JoinHandle<()>,
    worker: JoinHandle<()>,
}

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
}

fn set_notice(shared: &ReplayShared, message: Option<String>) {
    *lock(&shared.notice) = message;
}

fn notice_once(shared: &ReplayShared, message: &str) {
    let mut notice = lock(&shared.notice);
    if notice.is_none() {
        *notice = Some(message.to_owned());
    }
}

fn lock_buffer(shared: &ReplayShared) -> MutexGuard<'_, ReplayBuffer> {
    lock(&shared.buffer)
}

fn poll_buffer(shared: &ReplayShared) {
    let result = lock_buffer(shared).poll();
    if let Err(error) = result {
        notice_once(shared, &replay_error_message(&error));
    }
}

fn view_for(current: &mut CurrentReplay) -> ReplayStateView {
    let shared = current.shared.clone();
    let phase = match shared.state.load(Ordering::Acquire) {
        STATE_ACTIVE => "active",
        STATE_PAUSED => "paused",
        STATE_STOPPING => "stopping",
        STATE_STOPPED => "stopped",
        _ => "idle",
    };
    let (config, stats, pending_buffer) = {
        let buffer = lock_buffer(&shared);
        (
            ReplayConfigView::from_config(buffer.config()),
            ReplayStatsView::from(buffer.stats()),
            buffer.pending_marker(),
        )
    };
    let option_view = lock(&shared.mark_options).clone();
    let pending = if let Some(info) = pending_buffer {
        let pending_label = lock(&shared.pending_label)
            .clone()
            .unwrap_or_else(|| option_view.label.clone());
        Some(ReplayPendingView {
            snapshot_id: info.snapshot_id.as_str().to_owned(),
            session_id: info.session_id.as_str().to_owned(),
            label: pending_label,
            marked_at_ms: info.marked_at_ms,
            post_context_ms: info.post_context_ms,
            deadline_at_ms: info.deadline_at_ms,
            context_open: info.context_open,
            captured_post_context_ms: info.captured_post_context_ms,
            unsaved_snapshot: false,
            recovered_on_close: false,
        })
    } else {
        lock(&shared.unsaved_snapshot)
            .as_ref()
            .map(|unsaved| ReplayPendingView {
                snapshot_id: unsaved.snapshot.snapshot_id.as_str().to_owned(),
                session_id: unsaved.snapshot.session_id.as_str().to_owned(),
                label: unsaved.snapshot.marker.label.clone(),
                marked_at_ms: unsaved.snapshot.marker.marked_at_ms,
                post_context_ms: unsaved.snapshot.marker.post_context_requested_ms,
                deadline_at_ms: None,
                context_open: false,
                captured_post_context_ms: Some(unsaved.snapshot.marker.post_context_captured_ms),
                unsaved_snapshot: true,
                recovered_on_close: unsaved.recovered_on_close,
            })
    };
    let view = ReplayStateView {
        phase: phase.to_owned(),
        target_title: Some(shared.target_title.clone()),
        target_handle: Some(shared.target_handle.clone()),
        target_process_id: Some(shared.target_pid.load(Ordering::Acquire)),
        elapsed_ms: shared.elapsed_ms(),
        uia_enabled: shared.uia_enabled,
        recover_unmarked_on_close: shared.recover_unmarked_on_close,
        uia_captured: shared.uia_captured.load(Ordering::Acquire),
        uia_degraded: shared.uia_degraded.load(Ordering::Acquire),
        clicks: shared.clicks.load(Ordering::Acquire),
        label: option_view.label,
        post_context_ms: option_view.post_context_ms,
        config,
        stats,
        hotkey: lock(&shared.hotkey_status).view(),
        pending,
        stop_reason: lock(&shared.stop_reason).clone(),
        notice: lock(&shared.notice).clone(),
        exported: lock(&shared.exported).clone(),
    };
    view
}

fn has_pending_work(shared: &ReplayShared) -> bool {
    if lock(&shared.unsaved_snapshot).is_some() {
        return true;
    }
    lock_buffer(shared).pending_marker().is_some()
}

fn signal_hotkey_stop(shared: &ReplayShared) {
    if let Some(flag) = lock(&shared.active_hotkey_stop).as_ref() {
        flag.store(true, Ordering::Release);
    }
}

fn clear_hotkey_signal(shared: &ReplayShared) {
    *lock(&shared.active_hotkey_stop) = None;
}

fn stop_current_threads(current: &mut CurrentReplay) {
    let _ = current.control_tx.send(ReplayControl::Stop);
    if let Some(threads) = current.threads.take() {
        let _ = threads.worker.join();
        stop_replay_mouse_hook(&current.shared.hook_thread_id);
        let _ = threads.hook.join();
    }
    indicator_set(IndicatorState::Hidden);
}

fn reap_if_stopped(current: &mut CurrentReplay) {
    if current.shared.state.load(Ordering::Acquire) != STATE_STOPPED {
        return;
    }
    signal_hotkey_stop(&current.shared);
    current.hotkey.take();
    clear_hotkey_signal(&current.shared);
    stop_current_threads(current);
    let mut status = lock(&current.shared.hotkey_status);
    status.registered = false;
}

fn stop_and_preserve(current: &mut CurrentReplay, reason: &str) {
    reap_if_stopped(current);
    let state = current.shared.state.load(Ordering::Acquire);
    if state == STATE_STOPPED {
        return;
    }
    if state != STATE_ACTIVE && state != STATE_PAUSED {
        return;
    }
    current
        .shared
        .state
        .store(STATE_STOPPING, Ordering::Release);
    current.shared.epoch.fetch_add(1, Ordering::AcqRel);
    *lock(&current.shared.stop_reason) = Some(reason.to_owned());
    signal_hotkey_stop(&current.shared);
    current.hotkey.take();
    clear_hotkey_signal(&current.shared);
    stop_current_threads(current);
    if current.shared.elapsed_at_stop_ms.load(Ordering::Acquire) == 0 {
        let elapsed = current
            .shared
            .base
            .elapsed()
            .as_millis()
            .min(u128::from(u64::MAX)) as u64;
        current
            .shared
            .elapsed_at_stop_ms
            .store(elapsed, Ordering::Release);
    }
    current.shared.state.store(STATE_STOPPED, Ordering::Release);
    let mut status = lock(&current.shared.hotkey_status);
    status.registered = false;
}

fn finalize_and_drop(current: &mut CurrentReplay) {
    reap_if_stopped(current);
    let state = current.shared.state.load(Ordering::Acquire);
    if state == STATE_ACTIVE || state == STATE_PAUSED {
        stop_and_preserve(current, "user");
    } else {
        // También cubre una parada automática a medio terminar: nunca se deja
        // un hook o hilo vivo detrás de una sesión descartada.
        signal_hotkey_stop(&current.shared);
        current.hotkey.take();
        clear_hotkey_signal(&current.shared);
        stop_current_threads(current);
    }
    {
        let mut buffer = lock_buffer(&current.shared);
        let _ = buffer.discard();
        buffer.disable();
    }
    *lock(&current.shared.unsaved_snapshot) = None;
    *lock(&current.shared.pending_label) = None;
    clear_hotkey_signal(&current.shared);
}

fn mark_shared(shared: &ReplayShared, label: &str, post_context_ms: u64) -> Result<(), String> {
    if shared.exporting.load(Ordering::Acquire) {
        return Err(
            "Hay un guardado en curso; espera a que termine antes de marcar otro bug.".to_owned(),
        );
    }
    if lock(&shared.unsaved_snapshot).is_some() {
        return Err(
            "Hay una instantánea pendiente de guardar. Reintenta el guardado o descártala antes de marcar otro bug."
                .to_owned(),
        );
    }
    let (label, post_context_ms) = validate_mark_options(label, post_context_ms)?;
    if shared.state.load(Ordering::Acquire) != STATE_ACTIVE {
        return Err(if shared.state.load(Ordering::Acquire) == STATE_PAUSED {
            "La captura retroactiva está en pausa; reanúdala para marcar un bug.".to_owned()
        } else {
            "La captura retroactiva no está activa.".to_owned()
        });
    }
    let mut buffer = lock_buffer(shared);
    buffer
        .mark(MarkRequest::new(label.clone()).with_post_context_ms(post_context_ms))
        .map(|_| {
            *lock(&shared.pending_label) = Some(label);
        })
        .map_err(|error| replay_error_message(&error))
}

fn hotkey_callback(shared: &Arc<ReplayShared>) -> impl Fn() + Send + 'static {
    let weak = Arc::downgrade(shared);
    move || {
        let Some(shared) = weak.upgrade() else {
            return;
        };
        let options = lock(&shared.mark_options).clone();
        let result = mark_shared(&shared, &options.label, options.post_context_ms);
        match result {
            Ok(()) => set_notice(&shared, None),
            Err(message) => {
                if shared.state.load(Ordering::Acquire) == STATE_ACTIVE {
                    notice_once(&shared, &format!("Atajo: {message}"));
                }
            }
        }
    }
}

fn hotkey_conflict_status(configured: &str) -> HotkeyStatus {
    HotkeyStatus {
        configured: configured.to_owned(),
        registered: false,
        conflict: true,
        message: Some(
            "El atajo ya está en uso por otra aplicación. No se modificó su registro; usa el botón Marcar bug o elige otro atajo."
                .to_owned(),
        ),
    }
}

fn register_hotkey_for(
    shared: &Arc<ReplayShared>,
    spec: &HotkeySpec,
) -> Result<HotkeyRegistration, HotkeyRegisterError> {
    hotkey_platform::register_hotkey(spec, hotkey_callback(shared))
}

fn apply_hotkey_registration(
    current: &mut CurrentReplay,
    spec: &HotkeySpec,
    allow_conflict: bool,
) -> Result<(), String> {
    match register_hotkey_for(&current.shared, spec) {
        Ok(registration) => {
            let stop_flag = registration.stop_flag();
            signal_hotkey_stop(&current.shared);
            current.hotkey.take();
            *lock(&current.shared.active_hotkey_stop) = Some(stop_flag);
            current.hotkey = Some(registration);
            *lock(&current.shared.hotkey_status) = HotkeyStatus {
                configured: spec.canonical.clone(),
                registered: true,
                conflict: false,
                message: None,
            };
            Ok(())
        }
        Err(HotkeyRegisterError::Conflict) => {
            *lock(&current.shared.hotkey_status) = hotkey_conflict_status(&spec.canonical);
            notice_once(
                &current.shared,
                "El atajo elegido está ocupado por otra aplicación. La captura sigue activa y puedes marcar con el botón.",
            );
            if allow_conflict {
                Ok(())
            } else {
                Err(
                    "Ese atajo ya está en uso por otra aplicación. Se mantiene el atajo anterior."
                        .to_owned(),
                )
            }
        }
        Err(HotkeyRegisterError::Unavailable) => {
            *lock(&current.shared.hotkey_status) = HotkeyStatus {
                configured: spec.canonical.clone(),
                registered: false,
                conflict: false,
                message: Some(
                    "El atajo global no está disponible en este entorno; usa el botón Marcar bug."
                        .to_owned(),
                ),
            };
            if allow_conflict {
                Ok(())
            } else {
                Err("No se pudo registrar el nuevo atajo global.".to_owned())
            }
        }
    }
}

// ---------------------------------------------------------------------------
// Comandos internos (expuestos por Tauri en lib.rs)
// ---------------------------------------------------------------------------

/// Indica si hay una sesión retroactiva activa, en pausa o pendiente de cerrar.
pub(crate) fn is_occupied() -> bool {
    let mut guard = manager();
    if let Some(current) = guard.current.as_mut() {
        reap_if_stopped(current);
        true
    } else {
        false
    }
}

/// Inicia una sesión retroactiva explícita sobre una única ventana.
pub(crate) fn start_session(request: StartReplayRequest) -> Result<ReplayStateView, String> {
    let _gate = session_arbiter();
    let mut guard = manager();
    if let Some(current) = guard.current.as_mut() {
        reap_if_stopped(current);
        let state = current.shared.state.load(Ordering::Acquire);
        if state == STATE_STOPPED {
            if has_pending_work(&current.shared) {
                return Err(
                    "Hay una instantánea pendiente de guardar o descartar. Resuélvela antes de iniciar otra captura retroactiva."
                        .to_owned(),
                );
            }
            if let Some(mut previous) = guard.current.take() {
                finalize_and_drop(&mut previous);
            }
        } else {
            return Err(match state {
                STATE_ACTIVE | STATE_PAUSED => {
                    "Ya hay una captura retroactiva en curso. Páusala o descártala antes de iniciar otra."
                }
                _ => "La captura retroactiva anterior aún se está deteniendo.",
            }
            .to_owned());
        }
    }
    if interactions::is_occupied() {
        return Err(
            "Hay una sesión manual abierta. Detenla, expórtala o descártala antes de activar la captura retroactiva."
                .to_owned(),
        );
    }

    let config = build_replay_config(ReplayConfigInput {
        retention_seconds: request.retention_seconds,
        max_total_mb: request.max_total_mb,
        max_screenshots: request.max_screenshots,
    })?;
    let hotkey_spec = parse_hotkey(request.hotkey.as_deref().unwrap_or(DEFAULT_HOTKEY))?;
    let (label, post_context_ms) = validate_mark_options(
        request.label.as_deref().unwrap_or(DEFAULT_MARK_LABEL),
        request.post_context_ms.unwrap_or(DEFAULT_POST_CONTEXT_MS),
    )?;
    if request.process_id == 0 {
        return Err(
            "El PID de la ventana no es válido. Actualiza la lista y vuelve a seleccionar una ventana."
                .to_owned(),
        );
    }
    let _ = capture::inspect_session_target(&request.handle, request.process_id)?;
    let hwnd = parse_target_hwnd(&request.handle)?;

    let initial_capture =
        capture::capture_window_frame_for_session(&request.handle, request.process_id);
    let (title, process_name, os_version, os_build, captured_at_source, initial_png) =
        match initial_capture {
            Ok(captured) => {
                let png = capture::encode_png(captured.width, captured.height, &captured.rgb)
                    .map_err(|_| {
                        "No se pudo preparar la captura inicial como PNG. No se activó la captura retroactiva."
                            .to_owned()
                    })?;
                (
                    captured.window_title.clone(),
                    captured.process_name.clone(),
                    captured.os_version.clone(),
                    captured.os_build.clone(),
                    captured.captured_at.clone(),
                    Some((png, captured.width, captured.height)),
                )
            }
            Err(_) => {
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
                )
            }
        };

    let (meta, captured_at) = prepare_metadata(
        &title,
        process_name.as_deref(),
        &os_version,
        os_build.as_deref(),
        &captured_at_source,
        "Ventana seleccionada",
    )?;
    let target_identifier = Identifier::new(request.handle.trim().to_owned()).map_err(|_| {
        "El identificador de la ventana no es válido para la evidencia retroactiva.".to_owned()
    })?;
    let target = CaptureTarget::new(
        target_identifier,
        meta.application.clone(),
        meta.environment.clone(),
    );
    let mut buffer =
        ReplayBuffer::with_config(config).map_err(|error| replay_error_message(&error))?;
    buffer
        .enable(EnableOptions::new(target, captured_at))
        .map_err(|error| replay_error_message(&error))?;

    let mut initial_notice = None;
    let initial_last_shot = if let Some((png, width, height)) = initial_png {
        match buffer.capture_screenshot(ScreenshotInput::new(png).with_caption("Captura inicial")) {
            Ok(token) => Some((token, width, height)),
            Err(error) => {
                initial_notice = Some(replay_error_message(&error));
                None
            }
        }
    } else {
        None
    };

    let base = Instant::now();
    let target_title = capture::inline_text(&title, MAX_TITLE_CHARS, "Ventana seleccionada");
    let shared = Arc::new(ReplayShared {
        state: Arc::new(AtomicU8::new(STATE_ACTIVE)),
        epoch: Arc::new(AtomicU64::new(1)),
        target_hwnd: Arc::new(AtomicUsize::new(hwnd)),
        target_pid: Arc::new(AtomicU32::new(request.process_id)),
        hook_thread_id: Arc::new(AtomicU32::new(0)),
        latest_click_seq: Arc::new(AtomicU64::new(0)),
        next_click_seq: Arc::new(AtomicU64::new(1)),
        base,
        target_title,
        target_handle: request.handle.clone(),
        uia_enabled: request.uia_enabled,
        recover_unmarked_on_close: request.recover_unmarked_on_close,
        buffer: Mutex::new(buffer),
        mark_options: Mutex::new(MarkOptions {
            label,
            post_context_ms,
        }),
        pending_label: Mutex::new(None),
        notice: Mutex::new(initial_notice),
        stop_reason: Mutex::new(None),
        hotkey_status: Mutex::new(HotkeyStatus::inactive(hotkey_spec.canonical.clone())),
        active_hotkey_stop: Mutex::new(None),
        unsaved_snapshot: Mutex::new(None),
        exported: Mutex::new(None),
        exporting: AtomicBool::new(false),
        clicks: AtomicU32::new(0),
        uia_captured: AtomicU32::new(0),
        uia_degraded: AtomicU32::new(0),
        elapsed_at_stop_ms: AtomicU64::new(0),
    });

    let (uia_runtime, uia_notice) = if request.uia_enabled {
        let (runtime, notice) = UiaRuntime::start(base);
        (Some(runtime), notice)
    } else {
        (None, None)
    };
    if let Some(notice) = uia_notice {
        notice_once(&shared, &notice);
    }

    let (control_tx, control_rx) = mpsc::channel::<ReplayControl>();
    let (click_tx, click_rx) = mpsc::sync_channel::<AcceptedClick>(CLICK_QUEUE_CAPACITY);
    let hook = match spawn_replay_mouse_hook(shared.hook_binding(), click_tx) {
        Ok(hook) => hook,
        Err(message) => {
            {
                let mut buffer = lock_buffer(&shared);
                let _ = buffer.discard();
                buffer.disable();
            }
            indicator_set(IndicatorState::Hidden);
            return Err(message);
        }
    };
    let worker_shared = shared.clone();
    let worker = match thread::Builder::new()
        .name("trace-replay-worker".to_owned())
        .spawn(move || {
            run_replay_worker(
                worker_shared,
                control_rx,
                click_rx,
                uia_runtime,
                initial_last_shot,
            )
        }) {
        Ok(worker) => worker,
        Err(_) => {
            stop_replay_mouse_hook(&shared.hook_thread_id);
            let _ = hook.join();
            {
                let mut buffer = lock_buffer(&shared);
                let _ = buffer.discard();
                buffer.disable();
            }
            indicator_set(IndicatorState::Hidden);
            return Err(
                "No se pudo iniciar el hilo de captura retroactiva. Vuelve a intentarlo."
                    .to_owned(),
            );
        }
    };
    indicator_set(IndicatorState::ReplayRecording);

    let mut current = CurrentReplay {
        shared: shared.clone(),
        control_tx,
        threads: Some(ReplayThreads { hook, worker }),
        hotkey: None,
    };
    let _ = apply_hotkey_registration(&mut current, &hotkey_spec, true);
    guard.current = Some(current);
    let current = guard
        .current
        .as_mut()
        .expect("sesión retroactiva recién insertada");
    Ok(view_for(current))
}

/// Pausa la captura, sella una instantánea pendiente y libera el anillo activo.
pub(crate) fn pause_session() -> Result<ReplayStateView, String> {
    let mut guard = manager();
    let Some(current) = guard.current.as_mut() else {
        return Err("No hay ninguna captura retroactiva activa que pausar.".to_owned());
    };
    reap_if_stopped(current);
    let state = current.shared.state.load(Ordering::Acquire);
    if state == STATE_PAUSED {
        return Ok(view_for(current));
    }
    if state != STATE_ACTIVE {
        return Err("La captura retroactiva ya no está activa.".to_owned());
    }
    {
        let mut buffer = lock_buffer(&current.shared);
        buffer
            .pause()
            .map_err(|error| replay_error_message(&error))?;
    }
    current.shared.epoch.fetch_add(1, Ordering::AcqRel);
    current.shared.state.store(STATE_PAUSED, Ordering::Release);
    signal_hotkey_stop(&current.shared);
    current.hotkey.take();
    clear_hotkey_signal(&current.shared);
    {
        let mut status = lock(&current.shared.hotkey_status);
        status.registered = false;
        status.conflict = false;
        status.message = None;
    }
    indicator_set(IndicatorState::ReplayPaused);
    Ok(view_for(current))
}

/// Reanuda la captura en una época nueva y vacía.
pub(crate) fn resume_session() -> Result<ReplayStateView, String> {
    let mut guard = manager();
    let Some(current) = guard.current.as_mut() else {
        return Err("No hay ninguna captura retroactiva en pausa que reanudar.".to_owned());
    };
    reap_if_stopped(current);
    let state = current.shared.state.load(Ordering::Acquire);
    if state == STATE_ACTIVE {
        return Ok(view_for(current));
    }
    if state != STATE_PAUSED {
        return Err("La captura retroactiva ya no está en pausa.".to_owned());
    }
    let captured_at = Timestamp::new(capture::current_utc_timestamp()).map_err(|_| {
        "No se pudo registrar una hora UTC válida para reanudar la captura retroactiva.".to_owned()
    })?;
    {
        let mut buffer = lock_buffer(&current.shared);
        buffer
            .resume(captured_at)
            .map_err(|error| replay_error_message(&error))?;
    }
    current.shared.epoch.fetch_add(1, Ordering::AcqRel);
    current.shared.state.store(STATE_ACTIVE, Ordering::Release);
    let configured = lock(&current.shared.hotkey_status).configured.clone();
    if let Ok(spec) = parse_hotkey(&configured) {
        let _ = apply_hotkey_registration(current, &spec, true);
    }
    indicator_set(IndicatorState::ReplayRecording);
    Ok(view_for(current))
}

/// Detiene la captura sin escribir archivos. La instantánea pendiente, si
/// existe, queda congelada para guardarla o descartarla.
pub(crate) fn stop_session() -> Result<ReplayStateView, String> {
    let mut guard = manager();
    let Some(current) = guard.current.as_mut() else {
        return Ok(ReplayStateView::idle());
    };
    reap_if_stopped(current);
    if current.shared.state.load(Ordering::Acquire) != STATE_STOPPED {
        stop_and_preserve(current, "user");
    }
    Ok(view_for(current))
}

/// Descarta toda la sesión retroactiva y vuelve a `idle`.
pub(crate) fn discard_session() -> Result<ReplayStateView, String> {
    let mut guard = manager();
    let Some(mut current) = guard.current.take() else {
        return Ok(ReplayStateView::idle());
    };
    finalize_and_drop(&mut current);
    indicator_set(IndicatorState::Hidden);
    Ok(ReplayStateView::idle())
}

fn discard_pending_from(shared: &ReplayShared) {
    let pending = lock(&shared.unsaved_snapshot).take();
    let recovered = pending
        .as_ref()
        .is_some_and(|unsaved| unsaved.recovered_on_close);
    if pending.is_none() {
        let _ = lock_buffer(shared).discard_pending();
    }
    *lock(&shared.pending_label) = None;
    if recovered {
        set_notice(shared, None);
    }
}

/// Descarta solo la instantánea pendiente; el anillo activo sigue grabando.
pub(crate) fn discard_pending_snapshot() -> Result<ReplayStateView, String> {
    let mut guard = manager();
    let Some(current) = guard.current.as_mut() else {
        return Err("No hay ninguna captura retroactiva con instantánea pendiente.".to_owned());
    };
    reap_if_stopped(current);
    discard_pending_from(&current.shared);
    Ok(view_for(current))
}

/// Marca un bug usando la etiqueta y el contexto posterior indicados.
pub(crate) fn mark_bug(request: MarkReplayRequest) -> Result<ReplayStateView, String> {
    let mut guard = manager();
    let Some(current) = guard.current.as_mut() else {
        return Err("La captura retroactiva no está activa.".to_owned());
    };
    reap_if_stopped(current);
    let options = lock(&current.shared.mark_options).clone();
    let label = request.label.unwrap_or(options.label);
    let post_context_ms = request.post_context_ms.unwrap_or(options.post_context_ms);
    mark_shared(&current.shared, &label, post_context_ms)?;
    let normalized = validate_mark_options(&label, post_context_ms)?;
    *lock(&current.shared.mark_options) = MarkOptions {
        label: normalized.0,
        post_context_ms: normalized.1,
    };
    set_notice(&current.shared, None);
    Ok(view_for(current))
}

/// Actualiza etiqueta, contexto posterior o atajo sin reiniciar la captura.
pub(crate) fn update_options(
    request: UpdateReplayOptionsRequest,
) -> Result<ReplayStateView, String> {
    let mut guard = manager();
    let Some(current) = guard.current.as_mut() else {
        return Err("La captura retroactiva no está activa.".to_owned());
    };
    reap_if_stopped(current);
    let previous = lock(&current.shared.mark_options).clone();
    let label = request.label.unwrap_or(previous.label);
    let post_context_ms = request.post_context_ms.unwrap_or(previous.post_context_ms);
    let (label, post_context_ms) = validate_mark_options(&label, post_context_ms)?;

    let new_spec = match request.hotkey {
        Some(raw) => Some(parse_hotkey(&raw)?),
        None => None,
    };

    if let Some(spec) = new_spec {
        let state = current.shared.state.load(Ordering::Acquire);
        let configured = lock(&current.shared.hotkey_status).configured.clone();
        let already_active = current.hotkey.is_some() && spec.canonical == configured;
        if state == STATE_ACTIVE && !already_active {
            let previous_status = lock(&current.shared.hotkey_status).clone();
            let previous_notice = lock(&current.shared.notice).clone();
            if let Err(message) = apply_hotkey_registration(current, &spec, false) {
                *lock(&current.shared.hotkey_status) = previous_status;
                *lock(&current.shared.notice) = previous_notice;
                return Err(message);
            }
        } else if state != STATE_ACTIVE {
            let mut status = lock(&current.shared.hotkey_status);
            status.configured = spec.canonical.clone();
            status.registered = false;
            status.conflict = false;
            status.message = None;
        }
    }
    *lock(&current.shared.mark_options) = MarkOptions {
        label,
        post_context_ms,
    };
    Ok(view_for(current))
}

/// Guarda voluntariamente la instantánea pendiente en un bundle compatible
/// con la revisión v0.2/v0.3. Un fallo de disco conserva la instantánea en
/// memoria para reintentar; cancelar el selector no llega a este comando.
pub(crate) fn save_snapshot(request: SaveReplaySnapshotRequest) -> Result<ReplayStateView, String> {
    let destination = capture::validate_destination(&request.destination)?;
    let mut guard = manager();
    let Some(current) = guard.current.as_mut() else {
        return Err("No hay ninguna instantánea retroactiva para guardar.".to_owned());
    };
    reap_if_stopped(current);
    let shared = current.shared.clone();
    shared.exporting.store(true, Ordering::Release);
    let save_result = (|| -> Result<(), String> {
        let saved = if let Some(unsaved) = lock(&shared.unsaved_snapshot).take() {
            unsaved
        } else {
            let mut buffer = lock_buffer(&shared);
            match buffer.export_snapshot() {
                Ok(snapshot) => UnsavedSnapshot {
                    snapshot,
                    recovered_on_close: false,
                },
                Err(error) => return Err(replay_error_message(&error)),
            }
        };
        match write_replay_bundle(&destination, &saved.snapshot) {
            Ok(result) => {
                interactions::remember_exported_bundle(PathBuf::from(&result.bundle_directory));
                *lock(&shared.exported) = Some(result);
                *lock(&shared.pending_label) = None;
                set_notice(&shared, None);
                Ok(())
            }
            Err(message) => {
                *lock(&shared.unsaved_snapshot) = Some(saved);
                Err(message)
            }
        }
    })();
    shared.exporting.store(false, Ordering::Release);
    save_result?;
    reap_if_stopped(current);
    poll_buffer(&current.shared);
    Ok(view_for(current))
}

/// Devuelve el estado observable y aplica la eviction temporal pendiente.
pub(crate) fn get_state() -> ReplayStateView {
    let mut guard = manager();
    let Some(current) = guard.current.as_mut() else {
        return ReplayStateView::idle();
    };
    reap_if_stopped(current);
    poll_buffer(&current.shared);
    view_for(current)
}

/// Detiene y libera todos los recursos nativos (cierre de la aplicación).
pub(crate) fn shutdown() {
    let mut guard = manager();
    let Some(mut current) = guard.current.take() else {
        return;
    };
    signal_hotkey_stop(&current.shared);
    current.hotkey.take();
    clear_hotkey_signal(&current.shared);
    finalize_and_drop(&mut current);
    indicator_set(IndicatorState::Hidden);
}

// ---------------------------------------------------------------------------
// Worker de captura (reutiliza captura dirigida, filtro de clics y UIA)
// ---------------------------------------------------------------------------

struct PendingAfterClick {
    token: ClickToken,
    deadline_ms: u64,
    geometry: ScreenRect,
}

fn drain_replay_uia(
    shared: &ReplayShared,
    uia: &Option<UiaRuntime>,
    pending_uia: &mut VecDeque<(u64, ClickToken)>,
    record: bool,
) {
    while let Some(attempt) = uia.as_ref().and_then(UiaRuntime::try_recv) {
        apply_replay_uia_attempt(shared, pending_uia, attempt, record);
    }
}

fn apply_replay_uia_attempt(
    shared: &ReplayShared,
    pending_uia: &mut VecDeque<(u64, ClickToken)>,
    attempt: UiaAttempt,
    record: bool,
) {
    let seq = attempt.click_seq;
    let Some(position) = pending_uia.iter().position(|(pending, _)| *pending == seq) else {
        return;
    };
    let (_, token) = pending_uia
        .remove(position)
        .expect("posición de UIA pendiente comprobada");
    if !record {
        return;
    }
    let finalized = finalize_attempt(attempt);
    let input = UiaObservationInput {
        status: finalized.status,
        control: finalized.control,
    };
    let accepted = lock_buffer(shared)
        .record_uia_observation(token, input)
        .is_ok();
    if accepted {
        if finalized.status == UiaCaptureStatus::Captured {
            shared.uia_captured.fetch_add(1, Ordering::AcqRel);
        } else {
            shared.uia_degraded.fetch_add(1, Ordering::AcqRel);
        }
    }
}

fn record_degraded_uia(shared: &ReplayShared, token: ClickToken, status: UiaCaptureStatus) {
    let accepted = lock_buffer(shared)
        .record_uia_observation(token, UiaObservationInput::degraded(status))
        .is_ok();
    if accepted {
        shared.uia_degraded.fetch_add(1, Ordering::AcqRel);
    }
}

fn record_replay_click(
    shared: &ReplayShared,
    click: &AcceptedClick,
    last_shot: Option<(ScreenshotToken, u32, u32)>,
    pending_after: &mut Option<PendingAfterClick>,
) -> Option<ClickToken> {
    if shared.state.load(Ordering::Acquire) != STATE_ACTIVE
        || click.epoch != shared.epoch.load(Ordering::Acquire)
    {
        return None;
    }
    let now_ms = shared.base.elapsed().as_millis().min(u128::from(u64::MAX)) as u64;
    let deadline_ms = now_ms
        .max(click.at_ms)
        .saturating_add(AFTER_CAPTURE_DELAY_MS);
    let before = last_shot
        .filter(|(_, width, height)| *width == click.width && *height == click.height)
        .map(|(token, _, _)| token);
    let mut buffer = lock_buffer(shared);
    if let Some(previous) = pending_after.take() {
        let _ = buffer
            .resolve_after_capture_unlinked(previous.token, AfterCaptureStatus::AmbiguousOverlap);
    }
    let mut input = ClickInput {
        button: click.button,
        x: click.x,
        y: click.y,
        target_width: click.width,
        target_height: click.height,
        hit: click.hit,
        before_screenshot: before,
    };
    let mut recorded = buffer.record_click(input.clone());
    if matches!(recorded, Err(ReplayError::InvalidReference { .. })) && before.is_some() {
        input.before_screenshot = None;
        recorded = buffer.record_click(input);
    }
    let token = match recorded {
        Ok(token) => token,
        Err(error) => {
            if matches!(error, ReplayError::CapacityExceeded { .. }) {
                notice_once(
                    shared,
                    "Se alcanzó el límite de retención; algunos clics o capturas pueden omitirse.",
                );
            }
            return None;
        }
    };
    *pending_after = Some(PendingAfterClick {
        token,
        deadline_ms,
        geometry: click.geometry,
    });
    shared.clicks.fetch_add(1, Ordering::AcqRel);
    Some(token)
}

fn store_periodic_frame(
    shared: &ReplayShared,
    png: Vec<u8>,
    width: u32,
    height: u32,
    last_shot: &mut Option<(ScreenshotToken, u32, u32)>,
) {
    match lock_buffer(shared)
        .capture_screenshot(ScreenshotInput::new(png).with_caption("Captura periódica"))
    {
        Ok(token) => {
            *last_shot = Some((token, width, height));
        }
        Err(ReplayError::CapacityExceeded { .. }) => {
            notice_once(
                shared,
                "Se alcanzó el límite de memoria o de capturas; la retención continúa dentro de sus límites.",
            );
        }
        Err(_) => {}
    }
}

fn status_from_after_attempt(attempt: &AfterAttempt) -> AfterCaptureStatus {
    match attempt {
        AfterAttempt::WindowChanged => AfterCaptureStatus::WindowChanged,
        AfterAttempt::CaptureFailed | AfterAttempt::Captured { .. } => {
            AfterCaptureStatus::CaptureFailed
        }
        AfterAttempt::TargetClosed => AfterCaptureStatus::TargetClosed,
        AfterAttempt::Paused => AfterCaptureStatus::Paused,
        AfterAttempt::Stopped => AfterCaptureStatus::Stopped,
        AfterAttempt::AmbiguousOverlap => AfterCaptureStatus::AmbiguousOverlap,
    }
}

fn finish_after_capture(
    shared: &ReplayShared,
    attempt: AfterAttempt,
    pending: &mut Option<PendingAfterClick>,
    last_shot: &mut Option<(ScreenshotToken, u32, u32)>,
) {
    let Some(pending_click) = pending.take() else {
        return;
    };
    if shared.state.load(Ordering::Acquire) != STATE_ACTIVE {
        let status = if shared.state.load(Ordering::Acquire) == STATE_PAUSED {
            AfterCaptureStatus::Paused
        } else {
            AfterCaptureStatus::Stopped
        };
        let _ = lock_buffer(shared).resolve_after_capture_unlinked(pending_click.token, status);
        return;
    }
    match attempt {
        AfterAttempt::Captured { frame, geometry } => {
            if geometry != pending_click.geometry
                || frame.width != pending_click.geometry.width
                || frame.height != pending_click.geometry.height
            {
                let _ = lock_buffer(shared).resolve_after_capture_unlinked(
                    pending_click.token,
                    AfterCaptureStatus::WindowChanged,
                );
                return;
            }
            let mut buffer = lock_buffer(shared);
            match buffer.capture_screenshot(
                ScreenshotInput::new(frame.png).with_caption("Después del clic"),
            ) {
                Ok(shot) => match buffer.link_after_capture(pending_click.token, shot) {
                    Ok(()) => {
                        *last_shot = Some((shot, frame.width, frame.height));
                    }
                    Err(ReplayError::AfterDimensionsMismatch) => {
                        let _ = buffer.resolve_after_capture_unlinked(
                            pending_click.token,
                            AfterCaptureStatus::WindowChanged,
                        );
                    }
                    Err(_) => {}
                },
                Err(ReplayError::CapacityExceeded { .. }) => {
                    let _ = buffer.resolve_after_capture_unlinked(
                        pending_click.token,
                        AfterCaptureStatus::LimitReached,
                    );
                    notice_once(
                        shared,
                        "Se alcanzó el límite de retención; la captura posterior al clic no se añadió.",
                    );
                }
                Err(_) => {
                    let _ = buffer.resolve_after_capture_unlinked(
                        pending_click.token,
                        AfterCaptureStatus::CaptureFailed,
                    );
                }
            }
        }
        other => {
            let status = status_from_after_attempt(&other);
            let _ = lock_buffer(shared).resolve_after_capture_unlinked(pending_click.token, status);
        }
    }
}

struct ReplayWorkerPlatform<O, L, F, C, I, S> {
    open_process: O,
    target_liveness: L,
    capture_frame: F,
    capture_after: C,
    indicator_set: I,
    stop_hook_thread: S,
}

fn run_replay_worker(
    shared: Arc<ReplayShared>,
    control_rx: Receiver<ReplayControl>,
    click_rx: Receiver<AcceptedClick>,
    uia: Option<UiaRuntime>,
    last_shot: Option<(ScreenshotToken, u32, u32)>,
) {
    let platform = ReplayWorkerPlatform {
        open_process: ProcessWatch::open,
        target_liveness,
        capture_frame: |handle: &str, process_id: u32| {
            let captured = capture::capture_window_frame_for_session(handle, process_id).ok()?;
            let png = capture::encode_png(captured.width, captured.height, &captured.rgb).ok()?;
            Some((png, captured.width, captured.height))
        },
        capture_after: capture_after_target,
        indicator_set,
        stop_hook_thread: |shared: &ReplayShared| stop_replay_mouse_hook(&shared.hook_thread_id),
    };
    run_replay_worker_with(shared, control_rx, click_rx, uia, last_shot, platform);
}

fn run_replay_worker_with<O, L, F, C, I, S>(
    shared: Arc<ReplayShared>,
    control_rx: Receiver<ReplayControl>,
    click_rx: Receiver<AcceptedClick>,
    mut uia: Option<UiaRuntime>,
    mut last_shot: Option<(ScreenshotToken, u32, u32)>,
    mut platform: ReplayWorkerPlatform<O, L, F, C, I, S>,
) where
    O: FnMut(u32) -> Option<ProcessWatch>,
    L: FnMut(usize, u32, &mut Option<ProcessWatch>) -> TargetLiveness,
    F: FnMut(&str, u32) -> Option<(Vec<u8>, u32, u32)>,
    C: FnMut(usize, u32, ScreenRect) -> AfterAttempt,
    I: Fn(IndicatorState),
    S: Fn(&ReplayShared),
{
    let process_id = shared.target_pid.load(Ordering::Acquire);
    let hwnd = shared.target_hwnd.load(Ordering::Acquire);
    let handle = shared.target_handle.clone();
    let mut process = (platform.open_process)(process_id);
    let mut pending_uia: VecDeque<(u64, ClickToken)> = VecDeque::new();
    let mut pending_after: Option<PendingAfterClick> = None;
    let mut next_capture_ms: u64 = 0;
    let mut stop_reason = "user";
    let mut lost_while_active = false;

    loop {
        match control_rx.try_recv() {
            Ok(ReplayControl::Stop) | Err(mpsc::TryRecvError::Disconnected) => break,
            Err(mpsc::TryRecvError::Empty) => {}
        }
        let state = shared.state.load(Ordering::Acquire);
        if state == STATE_STOPPING {
            break;
        }
        if state == STATE_ACTIVE {
            drain_replay_uia(&shared, &uia, &mut pending_uia, true);
            poll_buffer(&shared);

            let mut queued_click = match click_rx.try_recv() {
                Ok(click) => Some(click),
                Err(mpsc::TryRecvError::Empty) => None,
                Err(mpsc::TryRecvError::Disconnected) => break,
            };
            if queued_click.is_none() {
                let now_ms = shared.base.elapsed().as_millis().min(u128::from(u64::MAX)) as u64;
                let due = pending_after
                    .as_ref()
                    .is_some_and(|pending| now_ms >= pending.deadline_ms);
                if due {
                    let attempt = pending_after.as_ref().map(|pending| {
                        (platform.capture_after)(hwnd, process_id, pending.geometry)
                    });
                    if let Some(attempt) = attempt {
                        finish_after_capture(&shared, attempt, &mut pending_after, &mut last_shot);
                    }
                } else {
                    match click_rx.recv_timeout(Duration::from_millis(10)) {
                        Ok(click) => queued_click = Some(click),
                        Err(mpsc::RecvTimeoutError::Timeout) => {}
                        Err(mpsc::RecvTimeoutError::Disconnected) => break,
                    }
                }
            }

            if let Some(click) = queued_click {
                if let Some(token) =
                    record_replay_click(&shared, &click, last_shot, &mut pending_after)
                {
                    if let Some(runtime) = uia.as_ref() {
                        let request = request_from_click(&click, hwnd, process_id);
                        match runtime.submit(request) {
                            Ok(()) => pending_uia.push_back((click.seq, token)),
                            Err(status) => record_degraded_uia(&shared, token, status),
                        }
                    }
                }
            }

            let now_ms = shared.base.elapsed().as_millis().min(u128::from(u64::MAX)) as u64;
            if now_ms >= next_capture_ms {
                if shared.state.load(Ordering::Acquire) == STATE_ACTIVE {
                    if let Some((png, width, height)) =
                        (platform.capture_frame)(&handle, process_id)
                    {
                        if shared.state.load(Ordering::Acquire) == STATE_ACTIVE {
                            store_periodic_frame(&shared, png, width, height, &mut last_shot);
                        }
                    }
                }
                next_capture_ms = now_ms.saturating_add(CAPTURE_INTERVAL_MS);
            }

            match (platform.target_liveness)(hwnd, process_id, &mut process) {
                TargetLiveness::Alive => {}
                TargetLiveness::WindowClosed => {
                    let current = shared.state.load(Ordering::Acquire);
                    if current == STATE_ACTIVE {
                        lost_while_active = true;
                    }
                    if current != STATE_STOPPING {
                        stop_reason = "target_closed";
                    }
                    break;
                }
                TargetLiveness::AppClosed => {
                    let current = shared.state.load(Ordering::Acquire);
                    if current == STATE_ACTIVE {
                        lost_while_active = true;
                    }
                    if current != STATE_STOPPING {
                        stop_reason = "app_closed";
                    }
                    break;
                }
            }
        } else {
            // En pausa no se encolan capturas ni clics; se descartan resultados
            // UIA tardíos y la captura posterior pendiente para que no alteren
            // una instantánea ya sellada ni la época reanudada.
            pending_after = None;
            drain_replay_uia(&shared, &uia, &mut pending_uia, false);
            let _ = click_rx.recv_timeout(Duration::from_millis(40));
            if state == STATE_PAUSED {
                match (platform.target_liveness)(hwnd, process_id, &mut process) {
                    TargetLiveness::Alive => {}
                    TargetLiveness::WindowClosed => {
                        stop_reason = "target_closed";
                        break;
                    }
                    TargetLiveness::AppClosed => {
                        stop_reason = "app_closed";
                        break;
                    }
                }
            }
        }
    }

    let stop_at_ms = shared.base.elapsed().as_millis().min(u128::from(u64::MAX)) as u64;

    // Cierre acotado de UIA: nunca se espera indefinidamente a COM.
    if let Some(runtime) = uia.as_mut() {
        runtime.close_requests();
        let deadline = Instant::now() + Duration::from_millis(UIA_STOP_GRACE_MS);
        while !pending_uia.is_empty() {
            while let Some(attempt) = runtime.try_recv() {
                apply_replay_uia_attempt(&shared, &mut pending_uia, attempt, true);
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
                apply_replay_uia_attempt(&shared, &mut pending_uia, attempt, true);
            }
        }
        runtime.shutdown();
        while let Some(attempt) = runtime.try_recv() {
            apply_replay_uia_attempt(&shared, &mut pending_uia, attempt, true);
        }
        while let Some((_, token)) = pending_uia.pop_front() {
            record_degraded_uia(&shared, token, UiaCaptureStatus::Stopped);
        }
        runtime.join_if_finished();
    }

    let after_status = match stop_reason {
        "target_closed" | "app_closed" => AfterCaptureStatus::TargetClosed,
        _ => AfterCaptureStatus::Stopped,
    };
    // Recuperación opt-in solo para una pérdida confirmada mientras la sesión
    // seguía activa, sin marca ni instantánea previas y con evidencia viva. Se
    // reutiliza mark + export_snapshot para congelar una instantánea validada en
    // RAM; nunca se escribe un archivo aquí. Cualquier error descarta el
    // pendiente parcial antes de vaciar el anillo.
    let recover_requested = lost_while_active
        && shared.recover_unmarked_on_close
        && shared.state.load(Ordering::Acquire) == STATE_ACTIVE
        && lock(&shared.unsaved_snapshot).is_none();
    let mut recovered_snapshot = None;
    let mut recovery_empty = false;
    let mut recovery_failed = false;
    {
        let mut buffer = lock_buffer(&shared);
        if let Some(pending) = pending_after.take() {
            let _ = buffer.resolve_after_capture_unlinked(pending.token, after_status);
        }
        if recover_requested && buffer.is_recording() && buffer.pending_marker().is_none() {
            if buffer.stats().live_events == 0 {
                recovery_empty = true;
            } else {
                match buffer.mark(MarkRequest::new(CLOSE_RECOVERY_LABEL)) {
                    Ok(_) => match buffer.export_snapshot() {
                        Ok(snapshot) => recovered_snapshot = Some(snapshot),
                        Err(_) => {
                            let _ = buffer.discard_pending();
                            recovery_failed = true;
                        }
                    },
                    Err(_) => {
                        let _ = buffer.discard_pending();
                        recovery_failed = true;
                    }
                }
            }
        }
        let _ = buffer.pause();
    }
    if recover_requested {
        if let Some(snapshot) = recovered_snapshot {
            let mut unsaved = lock(&shared.unsaved_snapshot);
            if unsaved.is_none() {
                *unsaved = Some(UnsavedSnapshot {
                    snapshot,
                    recovered_on_close: true,
                });
                drop(unsaved);
                set_notice(&shared, Some(CLOSE_RECOVERY_NOTICE.to_owned()));
            }
        } else if recovery_empty {
            set_notice(&shared, Some(CLOSE_RECOVERY_EMPTY_NOTICE.to_owned()));
        } else if recovery_failed {
            set_notice(&shared, Some(CLOSE_RECOVERY_FAILED_NOTICE.to_owned()));
        }
    }
    *lock(&shared.stop_reason) = Some(stop_reason.to_owned());
    shared
        .elapsed_at_stop_ms
        .store(stop_at_ms, Ordering::Release);
    signal_hotkey_stop(&shared);
    shared.state.store(STATE_STOPPED, Ordering::Release);
    (platform.indicator_set)(IndicatorState::Hidden);
    (platform.stop_hook_thread)(&shared);
}

// ---------------------------------------------------------------------------
// Atajo global: RegisterHotKey en un hilo propio, sin hook de teclado.
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum HotkeyRegisterError {
    Conflict,
    Unavailable,
}

#[cfg(target_os = "windows")]
mod hotkey_platform {
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::sync::mpsc;
    use std::sync::Arc;
    use std::thread::{self, JoinHandle};
    use std::time::Duration;

    use windows::Win32::UI::Input::KeyboardAndMouse::{
        RegisterHotKey, UnregisterHotKey, HOT_KEY_MODIFIERS, MOD_NOREPEAT,
    };
    use windows::Win32::UI::WindowsAndMessaging::{
        PeekMessageW, MSG, PM_NOREMOVE, PM_REMOVE, WM_HOTKEY,
    };

    use super::logic::HotkeySpec;
    use super::{HotkeyRegisterError, HOTKEY_ID};

    pub(crate) struct HotkeyRegistration {
        stop: Arc<AtomicBool>,
        join: Option<JoinHandle<()>>,
    }

    impl HotkeyRegistration {
        pub(crate) fn stop_flag(&self) -> Arc<AtomicBool> {
            self.stop.clone()
        }

        fn stop_inner(&mut self) {
            self.stop.store(true, Ordering::Release);
            if let Some(join) = self.join.take() {
                let _ = join.join();
            }
        }
    }

    impl Drop for HotkeyRegistration {
        fn drop(&mut self) {
            self.stop_inner();
        }
    }

    enum RegisterReply {
        Registered,
        Conflict,
        Unavailable,
    }

    /// Registra el atajo en un hilo dedicado con `RegisterHotKey` y cola de
    /// mensajes propia. No instala ningún hook de teclado ni activa ventanas.
    /// El bucle consulta la cola y un indicador de parada para desregistrar el
    /// atajo en cuanto la captura se pausa o se detiene, incluso si la parada
    /// la inicia el worker al cerrarse la ventana objetivo.
    pub(crate) fn register_hotkey<F>(
        spec: &HotkeySpec,
        callback: F,
    ) -> Result<HotkeyRegistration, HotkeyRegisterError>
    where
        F: Fn() + Send + 'static,
    {
        let (reply_tx, reply_rx) = mpsc::channel::<RegisterReply>();
        let stop = Arc::new(AtomicBool::new(false));
        let thread_stop = stop.clone();
        let modifiers = spec.modifiers | MOD_NOREPEAT.0;
        let virtual_key = spec.virtual_key;
        let join = thread::Builder::new()
            .name("trace-replay-hotkey".to_owned())
            .spawn(move || {
                // SAFETY: hilo dedicado con cola de mensajes; el atajo se
                // desregistra antes de salir y no se captura teclado general.
                unsafe {
                    let mut message = MSG::default();
                    let _ = PeekMessageW(&mut message, None, 0, 0, PM_NOREMOVE);
                    match RegisterHotKey(None, HOTKEY_ID, HOT_KEY_MODIFIERS(modifiers), virtual_key)
                    {
                        Ok(()) => {
                            let _ = reply_tx.send(RegisterReply::Registered);
                            while !thread_stop.load(Ordering::Acquire) {
                                let mut queued = MSG::default();
                                while PeekMessageW(&mut queued, None, 0, 0, PM_REMOVE).as_bool() {
                                    if queued.message == WM_HOTKEY
                                        && queued.wParam.0 as i32 == HOTKEY_ID
                                    {
                                        callback();
                                    }
                                }
                                thread::sleep(Duration::from_millis(10));
                            }
                            let _ = UnregisterHotKey(None, HOTKEY_ID);
                        }
                        Err(error) => {
                            let code = error.code().0 as u32;
                            let reply = if error.code()
                                == windows::Win32::Foundation::ERROR_HOTKEY_ALREADY_REGISTERED
                                    .to_hresult()
                                || (code & 0xFFFF) == 1409
                            {
                                RegisterReply::Conflict
                            } else {
                                RegisterReply::Unavailable
                            };
                            let _ = reply_tx.send(reply);
                        }
                    }
                }
            })
            .map_err(|_| HotkeyRegisterError::Unavailable)?;
        match reply_rx.recv_timeout(Duration::from_secs(2)) {
            Ok(RegisterReply::Registered) => Ok(HotkeyRegistration {
                stop,
                join: Some(join),
            }),
            Ok(RegisterReply::Conflict) => {
                let _ = join.join();
                Err(HotkeyRegisterError::Conflict)
            }
            Ok(RegisterReply::Unavailable) => {
                let _ = join.join();
                Err(HotkeyRegisterError::Unavailable)
            }
            Err(_) => {
                stop.store(true, Ordering::Release);
                let _ = join.join();
                Err(HotkeyRegisterError::Unavailable)
            }
        }
    }
}

#[cfg(not(target_os = "windows"))]
mod hotkey_platform {
    use std::sync::atomic::AtomicBool;
    use std::sync::Arc;

    use super::logic::HotkeySpec;
    use super::HotkeyRegisterError;

    pub(crate) struct HotkeyRegistration {
        stop: Arc<AtomicBool>,
    }

    impl HotkeyRegistration {
        pub(crate) fn stop_flag(&self) -> Arc<AtomicBool> {
            self.stop.clone()
        }
    }

    pub(crate) fn register_hotkey<F>(
        _spec: &HotkeySpec,
        _callback: F,
    ) -> Result<HotkeyRegistration, HotkeyRegisterError>
    where
        F: Fn() + Send + 'static,
    {
        Err(HotkeyRegisterError::Unavailable)
    }
}

use hotkey_platform::HotkeyRegistration;
