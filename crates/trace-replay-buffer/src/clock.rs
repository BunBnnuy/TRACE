//! Reloj monotónico inyectable y reloj simulado determinista.

use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Arc;
use std::time::Instant;

/// Fuente de tiempo monotónico en milisegundos.
///
/// El búfer comprueba que el valor nunca disminuya; si el reloj retrocede,
/// las operaciones que lo consultan fallan con
/// [`ReplayError::ClockRegressed`](crate::ReplayError::ClockRegressed). Las
/// operaciones de pausa, descarte y deshabilitado siguen siendo seguras.
pub trait ReplayClock: Send + Sync {
    /// Milisegundos monotónicos actuales.
    fn now_ms(&self) -> u64;
}

/// Reloj monotónico de producción basado en [`Instant`].
#[derive(Debug, Clone)]
pub struct SystemClock {
    origin: Instant,
}

impl SystemClock {
    /// Crea un reloj cuyo origen es el instante actual.
    pub fn new() -> Self {
        Self {
            origin: Instant::now(),
        }
    }
}

impl Default for SystemClock {
    fn default() -> Self {
        Self::new()
    }
}

impl ReplayClock for SystemClock {
    fn now_ms(&self) -> u64 {
        let millis = self.origin.elapsed().as_millis();
        u64::try_from(millis).unwrap_or(u64::MAX)
    }
}

/// Reloj simulado compartido y controlable manualmente.
///
/// Las copias comparten el mismo contador, por lo que las pruebas pueden
/// conservar una copia para avanzar el tiempo mientras el búfer usa otra.
#[derive(Debug, Clone)]
pub struct SimulatedClock {
    now_ms: Arc<AtomicU64>,
}

impl SimulatedClock {
    /// Crea un reloj simulado detenido en `start_ms`.
    pub fn new(start_ms: u64) -> Self {
        Self {
            now_ms: Arc::new(AtomicU64::new(start_ms)),
        }
    }

    /// Lee el instante simulado actual.
    pub fn now_ms(&self) -> u64 {
        self.now_ms.load(Ordering::SeqCst)
    }

    /// Avanza el reloj en `delta_ms` de forma saturante y devuelve el nuevo valor.
    pub fn advance_ms(&self, delta_ms: u64) -> u64 {
        let mut current = self.now_ms.load(Ordering::SeqCst);
        loop {
            let next = current.saturating_add(delta_ms);
            match self.now_ms.compare_exchange_weak(
                current,
                next,
                Ordering::SeqCst,
                Ordering::SeqCst,
            ) {
                Ok(_) => return next,
                Err(actual) => current = actual,
            }
        }
    }

    /// Fija el reloj en `value`.
    ///
    /// No impone monotonía: el búfer rechazará un retroceso en su siguiente
    /// operación que consulte el reloj. Sirve para probar esa defensa.
    pub fn set_ms(&self, value: u64) {
        self.now_ms.store(value, Ordering::SeqCst);
    }
}

impl ReplayClock for SimulatedClock {
    fn now_ms(&self) -> u64 {
        Self::now_ms(self)
    }
}
