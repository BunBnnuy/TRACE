//! # trace-incident — paquetes locales de incidente para TRACE
//!
//! Biblioteca Rust autónoma que convierte una sesión validada de
//! `trace-evidence` v0.2 o v0.3 y unas anotaciones de review en un **paquete
//! local portable** y su ZIP, sin ejecutar acciones ni tocar el escritorio.
//! Opcionalmente incorpora una selección explícita de entradas guardadas en
//! `logs.json`.
//!
//! ## Qué genera
//!
//! - [`BUG_REPORT_FILE`]: observaciones de la sesión, anotaciones del tester
//!   (esperado, observado y marcas de bug) e incertidumbre, en secciones
//!   separadas.
//! - [`REPRODUCTION_FILE`]: guía declarativa de reproducción con coordenadas
//!   relativas al objetivo.
//! - [`AGENT_INSTRUCTIONS_FILE`]: política fija para agentes; todo texto
//!   procedente de la sesión o de review se trata como dato no confiable.
//! - [`STEPS_FILE`]: pasos JSON declarativos con esquema propio
//!   `trace-incident-steps` v1. No se declara compatibilidad directa con JUMP;
//!   cualquier runtime externo requiere un adaptador del anfitrión.
//! - [`MANIFEST_FILE`]: inventario con tipo, tamaño y SHA-256 de cada archivo.
//! - PNG explícitamente seleccionados, leídos, decodificados y comprobados
//!   contra su catálogo, además del ZIP determinista del paquete. Si la
//!   solicitud aporta regiones sensibles confirmadas para una captura, se
//!   incluye únicamente el derivado censurado sin metadatos generado con
//!   `trace-privacy`; un error bloquea la exportación sin sustituirlo por el
//!   original.
//! - Opcionalmente, [`FILTERED_LOGS_FILE`] y [`LOG_REFERENCES_FILE`] con solo
//!   las entradas de `logs.json` seleccionadas explícitamente, re-saneadas,
//!   con correlación temporal no causal e incertidumbre.
//!
//! ## Flujo básico
//!
//! ```no_run
//! use std::path::Path;
//! use trace_incident::{
//!     export_incident_package, IncidentExportRequest, IncidentSource,
//! };
//!
//! fn exportar() -> Result<(), trace_incident::IncidentError> {
//!     let source = IncidentSource::open(Path::new("bundle-valido"))?;
//!     let mut request = IncidentExportRequest::new();
//!     // Selección explícita: solo estos PNG se validan e incluyen.
//!     // `request.with_log_entry(...)` añade opcionalmente IDs de `logs.json`.
//!     let _ = &mut request;
//!     let result = export_incident_package(&source, &request, Path::new("salida"))?;
//!     let _ = (
//!         result.package_dir,
//!         result.zip_path,
//!         result.selected_log_entries,
//!     );
//!     Ok(())
//! }
//! ```
//!
//! ## Límites de diseño
//!
//! - No ejecuta clics, scripts, comandos ni automatización de escritorio.
//! - No lee logs ni capturas no seleccionadas; el origen solo aporta
//!   `session.json`, `review.json` opcional, los PNG seleccionados y, si la
//!   solicitud lo pide, `logs.json` para validar y exportar solo las entradas
//!   elegidas (nunca archivos de log originales, rutas ni líneas crudas).
//! - No sobrescribe originales ni salidas existentes: falla si el paquete o el
//!   ZIP ya existen y publica el resultado de forma atómica. Tampoco modifica
//!   los PNG del origen al aplicar regiones sensibles: el derivado censurado
//!   solo vive en la salida nueva.
//! - No admite rutas absolutas en los artefactos generados; las rutas locales
//!   solo existen como argumentos y valores de retorno del anfitrión.
//! - No inventa compatibilidad directa con JUMP ni incluye un flujo JUMP.
//! - La validación de secretos es la heurística de `trace-evidence`/review;
//!   no sustituye excluirlos en origen. El manifiesto no firma ni autentica la
//!   evidencia.
//!
//! Véase `README.md` para la API completa, el esquema de `steps.json` y los
//! límites detallados.

#![forbid(unsafe_code)]
#![warn(missing_docs)]

mod digest;
mod error;
mod export;
mod facts;
mod fs_safe;
pub mod limits;
mod logs;
mod png;
mod render;
mod review;
mod session;
mod source;
mod zip;

pub use error::IncidentError;
pub use export::{
    export_incident_package, ExportedLogEntry, ExportedScreenshot, IncidentExport,
    IncidentExportRequest, ScreenshotPrivacyRegions,
};
pub use limits::{
    AGENT_INSTRUCTIONS_FILE, BUG_REPORT_FILE, FILTERED_LOGS_FILE, LOGS_SCHEMA, LOGS_SCHEMA_VERSION,
    LOG_REFERENCES_FILE, MANIFEST_FILE, MANIFEST_SCHEMA, MANIFEST_VERSION, MAX_DECODED_PNG_BYTES,
    MAX_LOG_ENTRY_ID_CHARS, MAX_REVIEW_JSON_BYTES, MAX_REVIEW_MARKERS,
    MAX_SAVED_CORRELATIONS_PER_ENTRY, MAX_SAVED_LOGS_BYTES, MAX_SCREENSHOT_BYTES,
    MAX_SELECTED_LOG_ENTRIES, MAX_SELECTED_SCREENSHOTS, MAX_SESSION_JSON_BYTES,
    MAX_TOTAL_SCREENSHOT_BYTES, PACKAGE_SCHEMA, REPRODUCTION_FILE, REVIEW_BUG_NOTE_MAX_CHARS,
    REVIEW_VERSION, SAVED_LOGS_VERSION, STEPS_FILE, STEPS_SCHEMA, STEPS_SCHEMA_VERSION,
};
pub use review::{BugMarker, ReviewAnnotations};
pub use session::IncidentSession;
pub use source::IncidentSource;
pub use trace_privacy::PixelRect as PrivacyRegion;
