//! # trace-analysis — vista previa acotada de entrada a modelos desde un
//! paquete de incidente ya exportado
//!
//! Biblioteca Rust independiente que consume un paquete local generado por
//! `trace-incident` (por ejemplo, la exportación del commit `1717180`) y
//! prepara una vista previa estructurada y acotada para modelos, sin ejecutar
//! CLI, sin usar la red, sin invocar modelos y sin tocar el escritorio.
//!
//! ## Qué valida
//!
//! - [`IncidentPackage::open`] verifica `manifest.json`, rutas relativas
//!   seguras, que no haya archivos no listados, tamaños, SHA-256, cabeceras PNG,
//!   `steps.json`, `filtered-logs.json` y referencias internas (capturas, UIA,
//!   correlaciones de logs, incertidumbres y vínculos con el manifiesto).
//! - Solo lee el directorio del paquete exportado; nunca recorre ni abre la
//!   sesión original (`session.json`, `logs.json` de origen, etc.).
//! - Los documentos Markdown del paquete se comprueban por tamaño y SHA-256,
//!   pero su contenido no se interpreta para elegir imágenes ni logs.
//!
//! ## Selección explícita y desmarcada por defecto
//!
//! [`AnalysisRequest::new`] (y `Default`) no selecciona nada. Las imágenes y
//! las entradas de log filtradas solo se incorporan si el llamador indica
//! explícitamente sus IDs con [`AnalysisRequest::with_screenshot`] y
//! [`AnalysisRequest::with_log_entry`]. Las referencias en Markdown, leyendas,
//! mensajes u otros campos libres nunca activan selecciones.
//!
//! ## Contexto y citas verificables
//!
//! [`IncidentPackage::prepare_model_input`] devuelve un
//! [`ModelInputPreview`] con:
//!
//! - instrucciones fijas de la biblioteca separadas del contenido del paquete;
//! - hechos verificados, observaciones estructuradas y datos no confiables en
//!   secciones distintas (`facts`, `observations`, `untrusted_data`);
//! - IDs de evidencia, índice exacto de citas, omisiones y esquema de respuesta
//!   con reglas de citación;
//! - imágenes verificadas en `selected_images` y el contexto JSON acotado.
//!
//! [`ModelInputPreview::validate_response_json`] y
//! [`ModelInputPreview::validate_response`] rechazan respuestas que citen IDs
//! inventados, dupliquen citas, excedan límites o incumplan el esquema.
//!
//! ## Ejemplo
//!
//! ```no_run
//! use std::path::Path;
//! use trace_analysis::{AnalysisRequest, IncidentPackage};
//!
//! fn preparar() -> Result<(), trace_analysis::AnalysisError> {
//!     let package = IncidentPackage::open(Path::new("trace-incident-S"))?;
//!     // Selección explícita: vacía por defecto, sin imágenes ni logs.
//!     let request = AnalysisRequest::new();
//!     let preview = package.prepare_model_input(&request)?;
//!     let _context_json = preview.context_json()?;
//!     let _images = &preview.selected_images;
//!     Ok(())
//! }
//! ```
//!
//! ## Límites de diseño
//!
//! - Sin `unsafe`, sin procesos, sin red, sin modelos y sin APIs de escritorio.
//! - Integridad, no autenticación: el manifiesto detecta cambios accidentales
//!   o manipulaciones que no actualicen también el propio manifiesto, pero no
//!   firma ni autentica el origen de la evidencia.
//! - El contexto está acotado por límites duros de imágenes, logs, eventos,
//!   correlaciones, caracteres no confiables y bytes JSON.
//! - Las comprobaciones de rutas son locales y no cubren mutaciones
//!   concurrentes maliciosas del sistema de archivos.
//!
//! Véase `README.md` para la API completa, el esquema del contexto, la
//! validación de respuestas y las limitaciones detalladas.

#![forbid(unsafe_code)]
#![warn(missing_docs)]

mod context;
mod contract;
mod digest;
mod error;
mod fs_safe;
mod logs;
mod model;
mod package;
mod png;
mod response;
mod steps;

pub mod limits;

pub use context::{
    AfterCaptureObservation, AnalysisRequest, ContextFacts, ContextOmission, ContextUncertainty,
    CorrelatedEvidenceObservation, EvidenceIndexEntry, ImageObservation, LogObservation,
    ModelInputContext, ModelInputPreview, Observations, SelectedImage, TimelineEventData,
    TimelineObservation, TrustedInstructions, UiaControlObservation, UiaRectObservation,
    UiaStateObservation, UntrustedDataItem,
};
pub use error::AnalysisError;
pub use limits::*;
pub use package::{IncidentPackage, LogEntryCandidate, ScreenshotCandidate};
pub use response::{FindingKind, ModelResponse, ResponseFinding, ResponseSchemaDocument};

/// Prepara la vista previa de entrada a modelos para un paquete ya validado.
///
/// Equivale a [`IncidentPackage::prepare_model_input`]. La petición vacía no
/// incluye ninguna imagen ni entrada de log.
pub fn prepare_model_input(
    package: &IncidentPackage,
    request: &AnalysisRequest,
) -> Result<ModelInputPreview, AnalysisError> {
    package.prepare_model_input(request)
}
