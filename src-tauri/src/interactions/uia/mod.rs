//! Integración Windows UI Automation (TRACE-007).
//!
//! Las consultas UIA se ejecutan en un hilo dedicado con cola acotada para no
//! bloquear el hook de ratón ni la interfaz. Cada petición queda asociada al
//! `seq` de un clic aceptado; si COM/UIA falla, la cola se llena o la consulta
//! no termina a tiempo, se registra una observación degradada explícita.

pub(crate) mod logic;
#[cfg(test)]
mod tests;

#[cfg(target_os = "windows")]
#[path = "windows.rs"]
mod platform;

#[cfg(not(target_os = "windows"))]
mod platform {
    use std::sync::mpsc::{Receiver, Sender};
    use std::time::Instant;

    use trace_evidence::uia::UiaCaptureStatus;

    use super::logic::{UiaAttempt, UiaAttemptOutcome, UiaRequest};

    pub(super) fn worker_loop(
        base: Instant,
        requests: Receiver<UiaRequest>,
        results: Sender<UiaAttempt>,
    ) {
        while let Ok(request) = requests.recv() {
            let observed_at_ms = base.elapsed().as_millis().min(u128::from(u64::MAX)) as u64;
            let attempt = UiaAttempt {
                click_seq: request.click_seq,
                observed_at_ms,
                target_geometry: request.target_geometry,
                outcome: UiaAttemptOutcome::Degraded(UiaCaptureStatus::Unsupported),
            };
            if results.send(attempt).is_err() {
                break;
            }
        }
    }
}

use std::sync::mpsc::{self, Receiver, RecvTimeoutError, SyncSender, TrySendError};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

use trace_evidence::uia::UiaCaptureStatus;

pub(crate) use logic::{finalize_attempt, UiaAttempt, UiaAttemptOutcome, UiaRequest};

/// Capacidad de la cola de consultas UIA pendientes.
pub(crate) const UIA_QUEUE_CAPACITY: usize = 64;
/// Espera máxima al detener para recoger resultados UIA ya en curso.
pub(crate) const UIA_STOP_GRACE_MS: u64 = 200;

/// Hilo y canales de la captura UIA de una sesión.
pub(crate) struct UiaRuntime {
    request_tx: Option<SyncSender<UiaRequest>>,
    result_rx: Receiver<UiaAttempt>,
    thread: Option<JoinHandle<()>>,
}

impl UiaRuntime {
    /// Arranca el hilo UIA; si no se puede, devuelve un aviso y toda petición
    /// posterior se degradará de forma explícita.
    pub(crate) fn start(base: Instant) -> (Self, Option<String>) {
        let (request_tx, request_rx) = mpsc::sync_channel::<UiaRequest>(UIA_QUEUE_CAPACITY);
        let (result_tx, result_rx) = mpsc::channel::<UiaAttempt>();
        let spawned = thread::Builder::new()
            .name("trace-uia-worker".to_owned())
            .spawn(move || platform::worker_loop(base, request_rx, result_tx));
        match spawned {
            Ok(thread) => (
                Self {
                    request_tx: Some(request_tx),
                    result_rx,
                    thread: Some(thread),
                },
                None,
            ),
            Err(_) => {
                drop(request_tx);
                (
                    Self {
                        request_tx: None,
                        result_rx,
                        thread: None,
                    },
                    Some(
                        "La observación UIA no está disponible; las observaciones se registrarán como degradadas."
                            .to_owned(),
                    ),
                )
            }
        }
    }

    /// Encola una petición sin bloquear; devuelve el estado degradado si no cabe.
    pub(crate) fn submit(&self, request: UiaRequest) -> Result<(), UiaCaptureStatus> {
        let Some(sender) = self.request_tx.as_ref() else {
            return Err(UiaCaptureStatus::Unsupported);
        };
        match sender.try_send(request) {
            Ok(()) => Ok(()),
            Err(TrySendError::Full(_)) => Err(UiaCaptureStatus::QueueFull),
            Err(TrySendError::Disconnected(_)) => Err(UiaCaptureStatus::Unsupported),
        }
    }

    /// Recoge un resultado UIA ya disponible sin bloquear.
    pub(crate) fn try_recv(&self) -> Option<UiaAttempt> {
        self.result_rx.try_recv().ok()
    }

    /// Espera acotada por un resultado UIA.
    pub(crate) fn recv_timeout(&self, timeout: Duration) -> Option<UiaAttempt> {
        match self.result_rx.recv_timeout(timeout) {
            Ok(attempt) => Some(attempt),
            Err(RecvTimeoutError::Timeout) | Err(RecvTimeoutError::Disconnected) => None,
        }
    }

    /// Cierra la entrada de peticiones para que el hilo termine tras lo pendiente.
    pub(crate) fn close_requests(&mut self) {
        self.request_tx.take();
    }

    /// Une el hilo solo si ya terminó; una consulta UIA colgada nunca bloquea.
    pub(crate) fn join_if_finished(&mut self) {
        if self.thread.as_ref().is_some_and(JoinHandle::is_finished) {
            if let Some(handle) = self.thread.take() {
                let _ = handle.join();
            }
        }
    }
}
