//! Esquema de respuesta del modelo y validación estricta de citas.

use std::collections::{BTreeSet, HashSet};

use serde::{Deserialize, Serialize};

use crate::error::AnalysisError;
use crate::limits::{
    MAX_RESPONSE_BYTES, MAX_RESPONSE_CITATIONS, MAX_RESPONSE_FINDINGS, MAX_RESPONSE_LIMITATIONS,
    MAX_RESPONSE_LIMITATION_CHARS, MAX_RESPONSE_STATEMENT_CHARS, MAX_RESPONSE_SUMMARY_CHARS,
    RESPONSE_SCHEMA, RESPONSE_SCHEMA_VERSION,
};

/// Tipo de afirmación de un hallazgo en la respuesta del modelo.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum FindingKind {
    /// Observación respaldada por evidencia estructurada del contexto.
    Observation,
    /// Afirmación atribuida al tester o a un texto no confiable del paquete.
    TesterReport,
    /// Hipótesis o inferencia que no debe presentarse como hecho verificado.
    Hypothesis,
}

impl FindingKind {
    /// Nombre canónico en JSON.
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Observation => "observation",
            Self::TesterReport => "tester_report",
            Self::Hypothesis => "hypothesis",
        }
    }
}

/// Respuesta JSON validada de un modelo sobre el contexto preparado.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ModelResponse {
    /// Resumen breve de la respuesta.
    pub summary: String,
    /// Hallazgos con sus citas verificables del contexto.
    pub findings: Vec<ResponseFinding>,
    /// Limitaciones, incertidumbres u omisiones declaradas por el modelo.
    pub limitations: Vec<String>,
}

/// Hallazgo individual con tipo y citas de evidencia.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ResponseFinding {
    /// Enunciado del hallazgo.
    pub statement: String,
    /// Tipo de afirmación (`observation`, `tester_report` o `hypothesis`).
    pub kind: FindingKind,
    /// Uno o más IDs exactos presentes en `evidence_index` del contexto.
    pub evidence_ids: Vec<String>,
}

/// Esquema fijo incluido en el contexto para que el modelo responda JSON.
#[derive(Debug, Clone, Serialize)]
pub struct ResponseSchemaDocument {
    /// Esquema de la respuesta esperada.
    pub schema: &'static str,
    /// Versión del esquema de respuesta.
    pub schema_version: &'static str,
    /// Formato de salida exigido (un único objeto JSON sin Markdown).
    pub output_format: &'static str,
    /// Indica que no se admiten propiedades adicionales.
    pub additional_properties_allowed: bool,
    /// Campos obligatorios de la raíz.
    pub required_fields: Vec<&'static str>,
    /// Longitud máxima en caracteres de `summary`.
    pub summary_max_chars: usize,
    /// Número mínimo de hallazgos en `findings`.
    pub findings_min: usize,
    /// Número máximo de hallazgos en `findings`.
    pub findings_max: usize,
    /// Tipos permitidos en `findings[].kind`.
    pub finding_allowed_kinds: Vec<&'static str>,
    /// Longitud máxima en caracteres de `findings[].statement`.
    pub finding_statement_max_chars: usize,
    /// Número mínimo de citas por hallazgo.
    pub finding_evidence_ids_min: usize,
    /// Número máximo de citas por hallazgo.
    pub finding_evidence_ids_max: usize,
    /// Número máximo de limitaciones.
    pub limitations_max_items: usize,
    /// Longitud máxima en caracteres de cada limitación.
    pub limitation_max_chars: usize,
    /// Las citas deben existir exactamente en `evidence_index`.
    pub citations_must_exist_in_evidence_index: bool,
    /// Descripción del formato admitido de los IDs de evidencia.
    pub evidence_id_format: &'static str,
}

pub(crate) fn response_schema_document() -> ResponseSchemaDocument {
    ResponseSchemaDocument {
        schema: RESPONSE_SCHEMA,
        schema_version: RESPONSE_SCHEMA_VERSION,
        output_format: "single_json_object_without_markdown",
        additional_properties_allowed: false,
        required_fields: vec!["summary", "findings", "limitations"],
        summary_max_chars: MAX_RESPONSE_SUMMARY_CHARS,
        findings_min: 1,
        findings_max: MAX_RESPONSE_FINDINGS,
        finding_allowed_kinds: vec!["observation", "tester_report", "hypothesis"],
        finding_statement_max_chars: MAX_RESPONSE_STATEMENT_CHARS,
        finding_evidence_ids_min: 1,
        finding_evidence_ids_max: MAX_RESPONSE_CITATIONS,
        limitations_max_items: MAX_RESPONSE_LIMITATIONS,
        limitation_max_chars: MAX_RESPONSE_LIMITATION_CHARS,
        citations_must_exist_in_evidence_index: true,
        evidence_id_format: "prefijo exacto del contexto: event:<step_id>, image:<screenshot_id>, log:<entry_id> o annotation:<expected|observed>",
    }
}

fn invalid(field: &'static str, reason: &'static str) -> AnalysisError {
    AnalysisError::InvalidResponse { field, reason }
}

/// Valida los campos ya deserializados de una respuesta contra el catálogo de
/// IDs de evidencia del contexto.
pub(crate) fn validate_response_fields(
    known_ids: &BTreeSet<String>,
    response: &ModelResponse,
) -> Result<(), AnalysisError> {
    if response.summary.trim().is_empty() {
        return Err(invalid("summary", "empty"));
    }
    if response.summary.chars().count() > MAX_RESPONSE_SUMMARY_CHARS {
        return Err(invalid("summary", "too_long"));
    }
    if response.findings.is_empty() {
        return Err(invalid("findings", "empty"));
    }
    if response.findings.len() > MAX_RESPONSE_FINDINGS {
        return Err(invalid("findings", "too_many"));
    }
    for (index, finding) in response.findings.iter().enumerate() {
        if finding.statement.trim().is_empty() {
            return Err(invalid("findings.statement", "empty"));
        }
        if finding.statement.chars().count() > MAX_RESPONSE_STATEMENT_CHARS {
            return Err(invalid("findings.statement", "too_long"));
        }
        if finding.evidence_ids.is_empty() {
            return Err(invalid("findings.evidence_ids", "empty"));
        }
        if finding.evidence_ids.len() > MAX_RESPONSE_CITATIONS {
            return Err(invalid("findings.evidence_ids", "too_many"));
        }
        let mut seen = HashSet::with_capacity(finding.evidence_ids.len());
        for evidence_id in &finding.evidence_ids {
            if !seen.insert(evidence_id.as_str()) {
                return Err(invalid("findings.evidence_ids", "duplicate"));
            }
            if !known_ids.contains(evidence_id) {
                return Err(AnalysisError::UnknownEvidenceId {
                    finding_index: index,
                });
            }
        }
        if finding.kind == FindingKind::Observation
            && finding
                .evidence_ids
                .iter()
                .all(|id| id.starts_with("annotation:"))
        {
            return Err(invalid(
                "findings.evidence_ids",
                "observation_requires_non_annotation_evidence",
            ));
        }
    }
    if response.limitations.len() > MAX_RESPONSE_LIMITATIONS {
        return Err(invalid("limitations", "too_many"));
    }
    for limitation in &response.limitations {
        if limitation.trim().is_empty() {
            return Err(invalid("limitations", "empty"));
        }
        if limitation.chars().count() > MAX_RESPONSE_LIMITATION_CHARS {
            return Err(invalid("limitations", "too_long"));
        }
    }
    Ok(())
}

pub(crate) fn parse_and_validate_response(
    known_ids: &BTreeSet<String>,
    json: &str,
) -> Result<ModelResponse, AnalysisError> {
    if json.len() > MAX_RESPONSE_BYTES {
        return Err(invalid("response", "too_large"));
    }
    let response: ModelResponse =
        serde_json::from_str(json).map_err(|_| AnalysisError::InvalidResponseJson)?;
    validate_response_fields(known_ids, &response)?;
    Ok(response)
}
