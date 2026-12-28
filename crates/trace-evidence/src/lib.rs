//! # trace-evidence · Contrato v0.1
//!
//! Crate autónomo para representar, validar y exportar evidencia de una
//! sesión QA de Windows en el marco de **TRACE Test Reproduction & AI Capture
//! Engine**.
//!
//! ## Piezas principales
//!
//! - [`TraceSession`]: sesión con contexto Windows, política de captura,
//!   catálogo de capturas PNG, línea temporal y resultado esperado/observado.
//! - [`TimelineEvent`] y [`EventKind`]: marcadores, acciones, capturas, UIA y
//!   logs filtrados con offsets `at_ms` no decrecientes.
//! - [`RelativePngPath`]: única forma de referenciar un PNG; rechaza rutas
//!   absolutas, navegación, unidades, UNC, ADS y nombres reservados de Windows.
//! - [`redact_sensitive`] y [`filter_text`]: redacción defensiva de secretos y
//!   acotado de textos antes de incorporarlos a la evidencia.
//! - [`export_json`] y [`export_markdown`]: exportación determinista que valida
//!   la sesión y falla de forma cerrada ante secretos detectados o datos
//!   inválidos.
//!
//! El crate no depende de JUMP, no usa `unsafe`, no lee ni escribe archivos y
//! no genera imágenes PNG: solo describe referencias relativas a PNG que el
//! llamador debe alojar en la raíz del bundle junto a las exportaciones.
//!
//! Véase `docs/CONTRACT-v0.1.md` y el ejemplo `examples/synthetic_session.rs`.

#![forbid(unsafe_code)]
#![warn(missing_docs)]

pub mod error;
pub mod export;
pub mod interaction;
pub mod model;
pub mod redact;
pub mod types;
pub mod uia;

pub use error::ContractError;
pub use export::{export_json, export_markdown};
pub use interaction::{
    export_interaction_json, export_interaction_markdown, AfterCaptureInfo, AfterCaptureStatus,
    ClickEvent, ClickHit, InteractionContractVersion, InteractionEventKind, InteractionPolicy,
    InteractionSession, InteractionTimelineEvent, PointerButton, TargetScope,
};
pub use model::{
    ActionEvent, ActionKind, CapturePolicy, EventKind, ExpectedObserved, LogEvent, LogLevel,
    MarkerEvent, MarkerKind, Screenshot, ScreenshotEvent, TargetApplication, TimelineEvent,
    TraceSession, UiaEvent, UiaNode, UiaRect, UiaState, Verdict, WindowsEnvironment,
    DEFAULT_MAX_UIA_NODES, MAX_EVENTS, MAX_FIELD_CHARS, MAX_IMAGE_DIMENSION, MAX_LABEL_CHARS,
    MAX_LOG_MESSAGE_CHARS, MAX_LONG_TEXT_CHARS, MAX_PATTERNS_PER_NODE, MAX_SCREENSHOTS,
    MAX_TITLE_CHARS, MAX_UIA_EXTENT, MAX_UIA_NODES,
};
pub use redact::{filter_text, has_sensitive_content, redact_sensitive, REDACTED};
pub use types::{
    ContractVersion, Identifier, RelativePngPath, Sha256Digest, Timestamp, MAX_IDENTIFIER_CHARS,
    MAX_PNG_PATH_SEGMENTS, MAX_PNG_SEGMENT_CHARS, MAX_RELATIVE_PNG_PATH_CHARS,
};
pub use uia::{
    export_uia_json, export_uia_markdown, is_editable_control_type, is_supported_control_type,
    UiaCaptureStatus, UiaClickEvent, UiaContractVersion, UiaControl, UiaControlRect, UiaEventKind,
    UiaInteractionSession, UiaNameOmission, UiaObservationEvent, UiaPolicy, UiaTargetScope,
    UiaTimelineEvent,
};
