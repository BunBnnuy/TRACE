//! # trace-replay-buffer · núcleo de captura retroactiva para TRACE
//!
//! Crate Rust autónomo y en memoria para capturar de forma **opt-in** una
//! ventana temporal acotada de evidencia QA en Windows y exportar, solo por
//! petición explícita, una instantánea coherente con los contratos reales de
//! `trace-evidence` v0.2 y v0.3.
//!
//! ## Garantías de diseño
//!
//! - **Inactivo por defecto**: [`ReplayBuffer::new`] no retiene ni acepta
//!   datos hasta [`ReplayBuffer::enable`].
//! - **Por objetivo**: cada grabación se vincula a un único [`CaptureTarget`].
//!   [`ReplayBuffer::change_target`] descarta por completo el anillo y la
//!   captura pendiente antes de aceptar el nuevo objetivo.
//! - **Duración configurable**: [`ReplayConfig::duration_ms`] vale 120 s por
//!   defecto. La eviction temporal es deslizante respecto del reloj monotónico.
//! - **Límites estrictos**: eventos, capturas y bytes PNG retenidos nunca
//!   superan [`ReplayConfig`]. La unión del anillo activo y la captura
//!   pendiente se contabiliza una sola vez.
//! - **Eviction coherente**: capturas, eventos y UIA se resuelven juntos al
//!   construir la instantánea. Nunca se emiten referencias colgantes: una
//!   captura previa evictada deja `before_screenshot_id` ausente, una captura
//!   posterior ausente degrada el estado a `stopped`, y cada clic de una
//!   sesión v0.3 conserva o sintetiza una observación UIA degradada.
//! - **Marcador con contexto posterior opcional**: [`ReplayBuffer::mark`]
//!   congela la porción previa y, si se pide, admite entradas posteriores
//!   hasta el plazo. [`ReplayBuffer::export_snapshot`] es siempre voluntario.
//! - **Aislamiento**: pausa, reanudación, cambio de objetivo y descarte abren
//!   épocas nuevas e invalidan tokens antiguos sin mezclar sesiones ni datos.
//! - **Sin efectos externos**: no instala hooks, no usa APIs de escritorio, no
//!   lee ni escribe archivos y no depende de Tauri. Los PNG se reciben como
//!   bytes en memoria y [`ReplaySnapshot`] es serializable para integrarlo
//!   como valor de retorno de un comando Tauri.
//!
//! ## Flujo mínimo
//!
//! ```
//! use trace_replay_buffer::{
//!     CaptureTarget, EnableOptions, MarkRequest, ReplayBuffer, ReplayConfig,
//! };
//! use trace_evidence::{Identifier, TargetApplication, Timestamp, WindowsEnvironment};
//!
//! fn ejemplo() -> Result<(), trace_replay_buffer::ReplayError> {
//!     let target = CaptureTarget::new(
//!         Identifier::new("objetivo-1")?,
//!         TargetApplication {
//!             name: "Aplicación sintética".to_owned(),
//!             version: None,
//!             executable: None,
//!         },
//!         WindowsEnvironment {
//!             os_version: "Windows 11".to_owned(),
//!             os_build: None,
//!             locale: None,
//!             display_scale_percent: None,
//!         },
//!     );
//!     let captured_at = Timestamp::new("2026-12-28T10:00:00Z")?;
//!     let mut buffer = ReplayBuffer::with_config(ReplayConfig::default())?;
//!     buffer.enable(EnableOptions::new(target, captured_at))?;
//!     // ... capture_screenshot / record_click / record_uia_observation ...
//!     let receipt = buffer.mark(MarkRequest::new("Guardar no responde").with_post_context_ms(500))?;
//!     let _ = receipt;
//!     let snapshot = buffer.export_snapshot()?;
//!     let evidence_json = snapshot.evidence_json()?;
//!     let _ = evidence_json;
//!     Ok(())
//! }
//! ```
//!
//! Véanse `README.md` y `docs/CONTRACT-v0.1.md` para la API completa,
//! límites, formato de instantánea e integración con Tauri.

#![forbid(unsafe_code)]
#![warn(missing_docs)]

mod buffer;
mod clock;
mod codec;
mod error;
pub mod limits;
mod model;
mod sanitize;
mod snapshot;

pub use buffer::ReplayBuffer;
pub use clock::{ReplayClock, SimulatedClock, SystemClock};
pub use error::ReplayError;
pub use model::{
    BufferStats, CaptureTarget, ClickInput, ClickToken, EnableOptions, MarkRequest, MarkerReceipt,
    PendingMarkerInfo, ReplayConfig, ReplayState, ScreenshotInput, ScreenshotToken,
    UiaObservationInput,
};
pub use snapshot::{
    ReplayScreenshot, ReplaySnapshot, ReplaySnapshotVersion, SnapshotEvidence, SnapshotMarker,
    SnapshotRange,
};
