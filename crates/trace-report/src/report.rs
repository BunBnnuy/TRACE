//! Resultado generado en memoria y publicación opcional junto al paquete.

use std::path::Path;

use crate::document::AiAnalysis;
use crate::error::ReportError;
use crate::write::{write_report_beside_package, PublishedReport};

/// Informe generado en memoria, listo para revisar o publicar.
///
/// Los campos solo pueden construirse mediante [`crate::build_report`], que
/// revalida siempre la respuesta con `trace-analysis`. Los dos artefactos son
/// cadenas UTF-8 deterministas con salto de línea final.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AiReport {
    pub(crate) analysis: AiAnalysis,
    pub(crate) markdown: String,
    pub(crate) json: String,
}

impl AiReport {
    pub(crate) fn new(analysis: AiAnalysis, markdown: String, json: String) -> Self {
        Self {
            analysis,
            markdown,
            json,
        }
    }

    /// Documento estructurado que se serializa como `ai-analysis.json`.
    pub fn analysis(&self) -> &AiAnalysis {
        &self.analysis
    }

    /// Contenido exacto de `AI_ANALYSIS.md`.
    pub fn markdown(&self) -> &str {
        &self.markdown
    }

    /// Contenido exacto de `ai-analysis.json` (JSON legible con salto final).
    pub fn json(&self) -> &str {
        &self.json
    }

    /// Identificador validado de la sesión del paquete analizado.
    pub fn session_id(&self) -> &str {
        &self.analysis.context.session_id
    }

    /// SHA-256 de los bytes exactos del contexto enviado al modelo.
    pub fn context_sha256(&self) -> &str {
        &self.analysis.context.context_sha256
    }

    /// SHA-256 de los bytes exactos de `manifest.json` del paquete.
    pub fn manifest_sha256(&self) -> &str {
        &self.analysis.context.manifest_sha256
    }

    /// Publica opcionalmente el informe en un directorio nuevo junto al paquete.
    ///
    /// Equivale a [`write_report_beside_package`]. No modifica el paquete,
    /// rechaza destinos existentes y enlaces simbólicos o puntos de reanálisis,
    /// y publica ambos archivos de forma atómica creando primero un directorio
    /// de staging en el mismo padre.
    pub fn write_beside_package(&self, package_dir: &Path) -> Result<PublishedReport, ReportError> {
        write_report_beside_package(package_dir, self)
    }
}
