//! Límites y valores por defecto del búfer retroactivo.
//!
//! Los límites de elementos y bytes se aplican de forma estricta sobre el
//! conjunto retenido (anillo activo unido a la captura marcada pendiente).
//! Los bytes contabilizados son los bytes PNG de las capturas; el resto de
//! metadatos está acotado por los propios límites de elementos y de texto de
//! `trace-evidence`.

/// Duración por defecto de la ventana de retención: 120 segundos.
pub const DEFAULT_DURATION_MS: u64 = 120_000;
/// Duración mínima configurable de la ventana de retención.
pub const MIN_DURATION_MS: u64 = 1;
/// Duración máxima configurable de la ventana de retención: 10 minutos.
pub const MAX_DURATION_MS: u64 = 600_000;

/// Presupuesto por defecto de bytes PNG retenidos: 64 MiB.
pub const DEFAULT_MAX_BYTES: usize = 64 * 1024 * 1024;
/// Presupuesto máximo configurable de bytes PNG retenidos: 256 MiB.
pub const MAX_TOTAL_BYTES: usize = 256 * 1024 * 1024;
/// Tamaño máximo por defecto de una captura PNG: 8 MiB.
pub const DEFAULT_MAX_SCREENSHOT_BYTES: usize = 8 * 1024 * 1024;
/// Tamaño máximo configurable de una captura PNG: 32 MiB.
pub const MAX_SCREENSHOT_BYTES: usize = 32 * 1024 * 1024;

/// Número máximo de capturas retenidas por defecto.
pub const DEFAULT_MAX_SCREENSHOTS: usize = 60;
/// Número máximo de capturas retenidas, alineado con `trace-evidence`.
pub const MAX_SCREENSHOTS: usize = trace_evidence::MAX_SCREENSHOTS;

/// Número máximo de eventos internos retenidos por defecto.
pub const DEFAULT_MAX_EVENTS: usize = 2_000;
/// Número mínimo de eventos internos configurable.
///
/// El mínimo permite un marcador de bug y, opcionalmente, un clic con su
/// observación UIA; los marcadores de inicio y fin de sesión se añaden aparte.
pub const MIN_CAPTURE_EVENTS: usize = 3;
/// Número máximo de eventos internos configurable.
///
/// Se reservan dos eventos de `trace-evidence` para los marcadores de inicio y
/// fin que añade cada instantánea. Una observación UIA cuenta como un evento
/// adicional aunque se almacene junto a su clic.
pub const MAX_CAPTURE_EVENTS: usize = trace_evidence::MAX_EVENTS - 2;

/// Contexto posterior máximo permitido por defecto al marcar: 10 segundos.
pub const DEFAULT_MAX_POST_CONTEXT_MS: u64 = 10_000;
/// Contexto posterior máximo configurable: 60 segundos.
pub const MAX_POST_CONTEXT_MS: u64 = 60_000;
/// Límite de bytes decodificados al validar un PNG en memoria: 64 MiB.
pub const MAX_DECODED_PNG_BYTES: usize = 64 * 1024 * 1024;
