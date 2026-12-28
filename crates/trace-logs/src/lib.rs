//! # trace-logs · TRACE-009
//!
//! Biblioteca Rust independiente para construir una **vista previa revisable**
//! de logs de aplicación antes de exportarlos como evidencia de una sesión de
//! TRACE.
//!
//! ## Garantías de diseño
//!
//! - Solo se leen archivos locales seleccionados explícitamente con extensión
//!   `.log`, `.txt` o `.jsonl`; nunca directorios, comodines, rutas UNC,
//!   dispositivos ni archivos simbólicos.
//! - Cada archivo y la petición completa están acotados por bytes, líneas,
//!   fuentes y entradas. Los límites duros no son desactivables.
//! - Las marcas de tiempo deben ser RFC 3339 con zona explícita (`Z` o
//!   `±HH:MM`); `-00:00` se rechaza porque no identifica una zona.
//! - Las entradas se filtran por la ventana de sesión y por nivel mínimo.
//! - Cada mensaje se anonimiza defensivamente **antes** de crear una entrada
//!   de la vista previa o de correlacionarlo. Los textos omitidos no se
//!   incluyen en la salida.
//! - La vista previa nunca contiene rutas, nombres de archivo, líneas crudas
//!   ni valores de campos desconocidos. Las fuentes se identifican como
//!   `source-01`, `source-02`, etc.
//! - Cada entrada aceptada calcula `at_ms` respecto al inicio de la sesión y
//!   se correlaciona por igualdad de `at_ms` con los eventos de
//!   `trace-evidence` que el llamador resuma en [`EvidenceEvent`].
//! - Las omisiones y la incertidumbre se reportan de forma estructurada y
//!   serializable con `serde`.
//!
//! El crate no depende de Tauri, de JUMP ni de `trace-evidence`; tampoco
//! escribe archivos ni exporta evidencia. La integración prevista con Tauri se
//! describe en `docs/TAURI-INTEGRATION.md` y el contrato en
//! `docs/CONTRACT-v0.1.md`.

#![forbid(unsafe_code)]
#![warn(missing_docs)]

pub mod error;
pub mod model;
mod parser;
pub mod preview;
pub mod sanitize;
pub mod timestamp;

pub use error::{LimitField, LimitRule, PreviewError, SessionWindowError, TimestampError};
pub use model::{
    AppliedLogPolicy, CorrelatedEvidenceEvent, EvidenceEvent, EvidenceEventKind, LogFilters,
    LogLevel, LogLimits, LogPreview, LogPreviewEntry, LogPreviewRequest, LogsContractVersion,
    OmissionCount, OmissionDetail, OmissionReason, OmissionReport, PreviewSession, PreviewSummary,
    SourceFormat, SourceStatus, SourceSummary, Uncertainty, UncertaintyKind,
    DEFAULT_MAX_BYTES_PER_FILE, DEFAULT_MAX_ENTRIES, DEFAULT_MAX_LINE_BYTES,
    DEFAULT_MAX_MESSAGE_CHARS, DEFAULT_MAX_SOURCES, DEFAULT_MAX_TOTAL_BYTES,
    HARD_MAX_BYTES_PER_FILE, HARD_MAX_ENTRIES, HARD_MAX_EVIDENCE_EVENTS, HARD_MAX_LINE_BYTES,
    HARD_MAX_MESSAGE_CHARS, HARD_MAX_SOURCES, HARD_MAX_TOTAL_BYTES, MAX_EVIDENCE_LABEL_CHARS,
    MAX_OMISSION_DETAILS, MAX_SESSION_ID_CHARS,
};
pub use preview::preview_logs;
pub use sanitize::{
    sanitize_message, SanitizedMessage, REDACTED, REDACTED_EMAIL, REDACTED_IDENTITY, REDACTED_IP,
    REDACTED_PATH, REDACTED_URL,
};
pub use timestamp::{ExplicitTimestamp, SessionWindow};
