//! Integración Windows UI Automation (TRACE-007).
//!
//! Las consultas UIA se ejecutan en un hilo dedicado con cola acotada para no
//! bloquear el hook de ratón ni la interfaz. Cada petición queda asociada al
//! `seq` de un clic aceptado y tiene un plazo propio desde su encolado; si
//! COM/UIA falla, la cola se llena o el plazo vence, se registra una
//! observación degradada explícita. Las respuestas que llegan tarde se
//! descartan sin esperar al proveedor bloqueado. Cada intento se notifica al
//! estado observable en cuanto se resuelve, aunque la interacción siga
//! esperando una captura lenta.

pub(crate) mod logic;
#[cfg(test)]
mod tests;

#[cfg(target_os = "windows")]
#[path = "windows.rs"]
mod platform;

#[cfg(not(target_os = "windows"))]
mod platform {
    use super::UiaProvider;

    pub(super) fn new_provider() -> Result<Box<dyn UiaProvider>, ()> {
        Err(())
    }
}

use std::collections::{HashMap, VecDeque};
use std::sync::mpsc::{self, Receiver, SyncSender, TrySendError};
use std::sync::{Arc, Condvar, Mutex, OnceLock};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

use trace_evidence::uia::UiaCaptureStatus;

use crate::interactions::logic::ScreenRect;
pub(crate) use logic::{
    attempt_status, finalize_attempt, UiaAttempt, UiaAttemptOutcome, UiaRequest,
};

/// Plazo máximo para completar una consulta UIA desde su encolado.
pub(crate) const UIA_QUERY_TIMEOUT_MS: u64 = 500;
/// Capacidad acotada compartida por consultas UIA pendientes y resultados listos.
pub(crate) const UIA_QUEUE_CAPACITY: usize = 64;
/// Espera máxima al detener para recoger resultados UIA ya en curso.
pub(crate) const UIA_STOP_GRACE_MS: u64 = 200;
const UIA_UNAVAILABLE_NOTICE: &str =
    "La observación UIA no está disponible; las observaciones se registrarán como degradadas.";

/// Proveedor síncrono de una consulta UIA; puede bloquearse en COM.
pub(crate) trait UiaProvider {
    fn query(&mut self, request: &UiaRequest) -> UiaAttemptOutcome;
}

fn elapsed_ms(base: Instant) -> u64 {
    base.elapsed().as_millis().min(u128::from(u64::MAX)) as u64
}

struct PendingUia {
    deadline_ms: u64,
    target_geometry: ScreenRect,
}

struct RuntimeState {
    pending: HashMap<u64, PendingUia>,
    completed: VecDeque<UiaAttempt>,
    closed: bool,
}

type Feedback = Arc<dyn Fn(&UiaAttempt) + Send + Sync>;

struct RuntimeShared {
    base: Instant,
    timeout_ms: u64,
    max_pending: usize,
    state: Mutex<RuntimeState>,
    wake: Condvar,
    results_ready: Condvar,
    feedback: OnceLock<Feedback>,
}

impl RuntimeShared {
    fn now_ms(&self) -> u64 {
        elapsed_ms(self.base)
    }

    fn emit_locked(&self, state: &mut RuntimeState, attempt: UiaAttempt) {
        if let Some(feedback) = self.feedback.get() {
            feedback(&attempt);
        }
        debug_assert!(state.completed.len() < self.max_pending);
        state.completed.push_back(attempt);
    }

    fn can_query(&self, click_seq: u64) -> bool {
        let state = self
            .state
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        if state.closed {
            return false;
        }
        state
            .pending
            .get(&click_seq)
            .is_some_and(|pending| self.now_ms() < pending.deadline_ms)
    }

    fn complete_provider(&self, click_seq: u64, outcome: UiaAttemptOutcome) {
        {
            let mut state = self
                .state
                .lock()
                .unwrap_or_else(|poisoned| poisoned.into_inner());
            if state.closed {
                return;
            }
            let Some(pending) = state.pending.remove(&click_seq) else {
                return;
            };
            let now = self.now_ms();
            let (observed_at_ms, outcome) = if now >= pending.deadline_ms {
                (
                    pending.deadline_ms,
                    UiaAttemptOutcome::Degraded(UiaCaptureStatus::Timeout),
                )
            } else {
                (now, outcome)
            };
            let attempt = UiaAttempt {
                click_seq,
                observed_at_ms,
                target_geometry: pending.target_geometry,
                outcome,
            };
            self.emit_locked(&mut state, attempt);
        }
        self.results_ready.notify_all();
    }

    fn try_recv(&self) -> Option<UiaAttempt> {
        let mut state = self
            .state
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        state.completed.pop_front()
    }

    fn recv_timeout(&self, timeout: Duration) -> Option<UiaAttempt> {
        let deadline = Instant::now() + timeout;
        let mut state = self
            .state
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        loop {
            if let Some(attempt) = state.completed.pop_front() {
                return Some(attempt);
            }
            if state.closed {
                return None;
            }
            let now = Instant::now();
            if now >= deadline {
                return None;
            }
            let (guard, _) = self
                .results_ready
                .wait_timeout(state, deadline.saturating_duration_since(now))
                .unwrap_or_else(|poisoned| poisoned.into_inner());
            state = guard;
        }
    }

    fn close(&self) {
        let mut state = self
            .state
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        state.closed = true;
        state.pending.clear();
        drop(state);
        self.wake.notify_all();
        self.results_ready.notify_all();
    }
}

fn provider_loop<F>(factory: F, requests: Receiver<UiaRequest>, shared: Arc<RuntimeShared>)
where
    F: FnOnce() -> Result<Box<dyn UiaProvider>, ()>,
{
    let mut provider = factory().ok();
    while let Ok(request) = requests.recv() {
        if !shared.can_query(request.click_seq) {
            continue;
        }
        let outcome = match provider.as_mut() {
            Some(provider) => provider.query(&request),
            None => UiaAttemptOutcome::Degraded(UiaCaptureStatus::Unsupported),
        };
        shared.complete_provider(request.click_seq, outcome);
    }
}

fn timeout_loop(shared: Arc<RuntimeShared>) {
    let mut state = shared
        .state
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    loop {
        if state.closed {
            return;
        }
        let next_deadline = state
            .pending
            .values()
            .map(|pending| pending.deadline_ms)
            .min();
        let Some(deadline_ms) = next_deadline else {
            state = shared
                .wake
                .wait(state)
                .unwrap_or_else(|poisoned| poisoned.into_inner());
            continue;
        };
        let now = shared.now_ms();
        if now >= deadline_ms {
            let expired: Vec<u64> = state
                .pending
                .iter()
                .filter(|(_, pending)| pending.deadline_ms <= now)
                .map(|(&click_seq, _)| click_seq)
                .collect();
            let mut attempts = Vec::with_capacity(expired.len());
            for click_seq in expired {
                if let Some(pending) = state.pending.remove(&click_seq) {
                    attempts.push(UiaAttempt {
                        click_seq,
                        observed_at_ms: pending.deadline_ms,
                        target_geometry: pending.target_geometry,
                        outcome: UiaAttemptOutcome::Degraded(UiaCaptureStatus::Timeout),
                    });
                }
            }
            for attempt in attempts {
                shared.emit_locked(&mut state, attempt);
            }
            drop(state);
            shared.results_ready.notify_all();
            state = shared
                .state
                .lock()
                .unwrap_or_else(|poisoned| poisoned.into_inner());
            continue;
        }
        let wait = Duration::from_millis(deadline_ms.saturating_sub(now));
        let (guard, _) = shared
            .wake
            .wait_timeout(state, wait)
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        state = guard;
    }
}

/// Hilo y canales de la captura UIA de una sesión.
pub(crate) struct UiaRuntime {
    request_tx: Option<SyncSender<UiaRequest>>,
    provider_thread: Option<JoinHandle<()>>,
    timeout_thread: Option<JoinHandle<()>>,
    shared: Arc<RuntimeShared>,
}

impl UiaRuntime {
    /// Arranca los hilos UIA; si no se pueden crear, devuelve un aviso y toda
    /// petición posterior se degradará de forma explícita.
    pub(crate) fn start(base: Instant) -> (Self, Option<String>) {
        Self::start_with_provider(
            base,
            UIA_QUERY_TIMEOUT_MS,
            UIA_QUEUE_CAPACITY,
            platform::new_provider,
        )
    }

    pub(crate) fn start_with_provider<F>(
        base: Instant,
        timeout_ms: u64,
        capacity: usize,
        factory: F,
    ) -> (Self, Option<String>)
    where
        F: FnOnce() -> Result<Box<dyn UiaProvider>, ()> + Send + 'static,
    {
        let capacity = capacity.max(1);
        let (request_tx, request_rx) = mpsc::sync_channel::<UiaRequest>(capacity);
        let shared = Arc::new(RuntimeShared {
            base,
            timeout_ms,
            max_pending: capacity,
            state: Mutex::new(RuntimeState {
                pending: HashMap::new(),
                completed: VecDeque::with_capacity(capacity),
                closed: false,
            }),
            wake: Condvar::new(),
            results_ready: Condvar::new(),
            feedback: OnceLock::new(),
        });

        let timeout_shared = Arc::clone(&shared);
        let timeout_thread = match thread::Builder::new()
            .name("trace-uia-timeout".to_owned())
            .spawn(move || timeout_loop(timeout_shared))
        {
            Ok(handle) => handle,
            Err(_) => {
                shared.close();
                return (
                    Self::unavailable(shared),
                    Some(UIA_UNAVAILABLE_NOTICE.to_owned()),
                );
            }
        };

        let provider_shared = Arc::clone(&shared);
        let provider_thread = match thread::Builder::new()
            .name("trace-uia-worker".to_owned())
            .spawn(move || provider_loop(factory, request_rx, provider_shared))
        {
            Ok(handle) => handle,
            Err(_) => {
                drop(request_tx);
                shared.close();
                let _ = timeout_thread.join();
                return (
                    Self::unavailable(shared),
                    Some(UIA_UNAVAILABLE_NOTICE.to_owned()),
                );
            }
        };

        (
            Self {
                request_tx: Some(request_tx),
                provider_thread: Some(provider_thread),
                timeout_thread: Some(timeout_thread),
                shared,
            },
            None,
        )
    }

    fn unavailable(shared: Arc<RuntimeShared>) -> Self {
        Self {
            request_tx: None,
            provider_thread: None,
            timeout_thread: None,
            shared,
        }
    }

    /// Registra el observador que recibe cada intento en cuanto se resuelve,
    /// sin esperar a que el hilo de interacción consuma la cola acotada.
    pub(crate) fn set_feedback<F>(&self, feedback: F)
    where
        F: Fn(&UiaAttempt) + Send + Sync + 'static,
    {
        let _ = self.shared.feedback.set(Arc::new(feedback));
    }

    /// Encola una petición sin bloquear; devuelve el estado degradado si no cabe.
    pub(crate) fn submit(&self, request: UiaRequest) -> Result<(), UiaCaptureStatus> {
        let Some(sender) = self.request_tx.as_ref() else {
            return Err(UiaCaptureStatus::Unsupported);
        };
        let click_seq = request.click_seq;
        let target_geometry = request.target_geometry;
        let mut state = self
            .shared
            .state
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        if state.closed {
            return Err(UiaCaptureStatus::Unsupported);
        }
        if state.pending.len().saturating_add(state.completed.len()) >= self.shared.max_pending {
            return Err(UiaCaptureStatus::QueueFull);
        }
        debug_assert!(!state.pending.contains_key(&click_seq));
        let deadline_ms = self.shared.now_ms().saturating_add(self.shared.timeout_ms);
        state.pending.insert(
            click_seq,
            PendingUia {
                deadline_ms,
                target_geometry,
            },
        );
        match sender.try_send(request) {
            Ok(()) => {
                drop(state);
                self.shared.wake.notify_all();
                Ok(())
            }
            Err(TrySendError::Full(_)) => {
                state.pending.remove(&click_seq);
                Err(UiaCaptureStatus::QueueFull)
            }
            Err(TrySendError::Disconnected(_)) => {
                state.pending.remove(&click_seq);
                Err(UiaCaptureStatus::Unsupported)
            }
        }
    }

    /// Recoge un resultado UIA ya disponible sin bloquear.
    pub(crate) fn try_recv(&self) -> Option<UiaAttempt> {
        self.shared.try_recv()
    }

    /// Espera acotada por un resultado UIA.
    pub(crate) fn recv_timeout(&self, timeout: Duration) -> Option<UiaAttempt> {
        self.shared.recv_timeout(timeout)
    }

    /// Cierra la entrada de peticiones para que el hilo termine tras lo pendiente.
    pub(crate) fn close_requests(&mut self) {
        self.request_tx.take();
    }

    /// Cancela plazos pendientes y libera los hilos propios sin esperar a COM.
    pub(crate) fn shutdown(&mut self) {
        self.request_tx.take();
        self.shared.close();
        if let Some(handle) = self.timeout_thread.take() {
            let _ = handle.join();
        }
    }

    /// Une el hilo proveedor solo si ya terminó; una consulta COM colgada nunca bloquea.
    pub(crate) fn join_if_finished(&mut self) {
        if self
            .provider_thread
            .as_ref()
            .is_some_and(|handle| handle.is_finished())
        {
            if let Some(handle) = self.provider_thread.take() {
                let _ = handle.join();
            }
        }
    }
}

impl Drop for UiaRuntime {
    fn drop(&mut self) {
        self.shutdown();
    }
}
