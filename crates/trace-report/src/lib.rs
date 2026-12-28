//! # trace-report — informe revisable a partir de una respuesta de análisis de IA
//!
//! Biblioteca Rust independiente que convierte una respuesta JSON de un modelo
//! sobre un [`trace_analysis::ModelInputPreview`] en dos artefactos
//! deterministas:
//!
//! - `AI_ANALYSIS.md`: informe en español para revisión humana.
//! - `ai-analysis.json`: documento versionado con esquema `trace-ai-analysis`
//!   v1.
//!
//! ## Garantías principales
//!
//! - [`build_report`] revalida siempre la respuesta y sus citas con
//!   [`trace_analysis::ModelInputPreview::validate_response_json`] antes de
//!   generar cualquier salida. Una cita inventada, un campo desconocido o un
//!   exceso de límites se rechaza.
//! - Los hallazgos se separan en observaciones, relatos del tester e
//!   hipótesis, y el informe deja explícito que el contenido fue generado por
//!   IA y requiere revisión humana.
//! - Cada hallazgo enlaza sus citas con los datos del contexto: paso y tiempo
//!   de eventos, ruta relativa y SHA-256 de imágenes, metadatos de logs y
//!   anotaciones. Nunca se incluyen bytes de imágenes ni rutas absolutas.
//! - Incluye limitaciones declaradas por la IA, limitaciones fijas del
//!   informe, omisiones del contexto y los SHA-256 del contexto exacto
//!   enviado y del manifiesto del paquete.
//! - Todo texto del modelo, del proveedor y de campos no confiables se trata
//!   como dato: en Markdown se escapa la puntuación ASCII y se neutralizan
//!   controles y formatos invisibles; en JSON se guarda neutralizado en una
//!   sola línea.
//! - [`AiReport::write_beside_package`] publica opcionalmente el informe en un
//!   directorio nuevo junto al paquete, sin sobrescribir ni modificar el
//!   paquete original, con staging y `rename` atómicos y rechazo de enlaces
//!   simbólicos o puntos de reanálisis en el destino.
//!
//! ## Ejemplo
//!
//! ```no_run
//! use trace_analysis::ModelInputPreview;
//! use trace_report::{build_report, ProviderMetadata, ReportError};
//!
//! fn generar_informe(
//!     preview: &ModelInputPreview,
//!     respuesta_json: &str,
//! ) -> Result<(), ReportError> {
//!     let proveedor = ProviderMetadata::new("proveedor").with_model("modelo");
//!     let informe = build_report(preview, respuesta_json, &proveedor)?;
//!     let _markdown = informe.markdown();
//!     let _json = informe.json();
//!     Ok(())
//! }
//! ```
//!
//! ## Límites de diseño
//!
//! - Sin `unsafe`, sin procesos, sin red, sin modelos y sin APIs de escritorio.
//! - La salida depende solo de la vista previa, la respuesta y los metadatos
//!   del proveedor; no se consultan reloj, entorno ni sistema de archivos.
//! - La publicación es local; las comprobaciones de enlaces y reparse points
//!   no cubren mutaciones concurrentes maliciosas del sistema de archivos.
//! - La integridad del informe no autentica el paquete ni convierte las
//!   afirmaciones de la IA en hechos verificados.
//!
//! Véase `README.md` para el esquema completo, la API y las pruebas.

#![forbid(unsafe_code)]
#![warn(missing_docs)]

mod build;
mod digest;
mod document;
mod error;
mod escape;
mod fs_safe;
pub mod limits;
mod render;
mod report;
mod write;

pub use build::build_report;
pub use document::{
    AfterCaptureDocument, AiAnalysis, ContextOmissionDocument, ContextUncertaintyDocument,
    CorrelatedEvidenceDocument, EvidenceContext, EvidenceLink, FindingsSections, ProviderDocument,
    ProviderMetadata, ReportContext, ReportEvent, ReportFinding, ReviewNotice, UiaControlDocument,
    UiaRectDocument, UiaStateDocument, UntrustedText,
};
pub use error::ReportError;
pub use limits::*;
pub use report::AiReport;
pub use write::{write_report_beside_package, PublishedReport};
