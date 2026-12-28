//! Anotaciones de review separadas de la sesión original.
//!
//! El formato persistido `review.json` se corresponde con el contrato actual
//! de revisión local de TRACE (`review_version: "1"`), que vincula la revisión
//! a `session_id` y al SHA-256 de `session.json`. Las anotaciones también
//! pueden construirse en memoria; en ambos casos se validan y normalizan
//! contra la sesión antes de exportar.

use std::collections::HashSet;

use serde::{Deserialize, Serialize};
use trace_evidence::{filter_text, has_sensitive_content, MAX_LONG_TEXT_CHARS};

use crate::error::IncidentError;
use crate::limits::{
    MAX_REVIEW_JSON_BYTES, MAX_REVIEW_MARKERS, REVIEW_BUG_NOTE_MAX_CHARS, REVIEW_VERSION,
};
use crate::session::IncidentSession;

/// Marca de bug asociada a un evento concreto de la línea temporal.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct BugMarker {
    /// Índice basado en cero dentro de la línea temporal de la sesión.
    pub event_index: usize,
    /// `at_ms` del evento referenciado; ancla la marca a la sesión.
    pub at_ms: u64,
    /// Nota breve opcional de una línea; se normaliza y redacta al exportar.
    pub note: String,
}

/// Anotaciones de review de una sesión manual v0.2 o v0.3.
///
/// `expected` y `observed` expresan lo que el tester esperaba y observó; no
/// son observaciones objetivas de la sesión ni se verifican contra el escritorio.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ReviewAnnotations {
    /// Identificador de la sesión a la que pertenecen las anotaciones.
    pub session_id: String,
    /// Resultado esperado según el tester; puede estar vacío.
    pub expected: String,
    /// Resultado observado según el tester; puede estar vacío.
    pub observed: String,
    /// Marcas de bug asociadas a eventos de la sesión.
    pub bug_markers: Vec<BugMarker>,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct PersistedReviewFile {
    review_version: String,
    session_id: String,
    session_sha256: String,
    expected: String,
    observed: String,
    bug_markers: Vec<PersistedBugMarker>,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct PersistedBugMarker {
    event_index: usize,
    at_ms: u64,
    note: String,
}

impl ReviewAnnotations {
    /// Crea anotaciones vacías para una sesión, sin esperado, observado ni marcas.
    pub fn empty(session_id: impl Into<String>) -> Self {
        Self {
            session_id: session_id.into(),
            expected: String::new(),
            observed: String::new(),
            bug_markers: Vec::new(),
        }
    }

    /// Analiza el formato persistido `review.json` y comprueba su vínculo con
    /// la sesión de origen.
    ///
    /// Rechaza campos desconocidos, versiones distintas de `1`, otra sesión o
    /// un `session_sha256` que no coincida con el texto exacto recibido.
    pub fn parse_persisted_json(
        bytes: &[u8],
        expected_session_id: &str,
        expected_session_sha256: &str,
    ) -> Result<Self, IncidentError> {
        if bytes.len() > MAX_REVIEW_JSON_BYTES {
            return Err(IncidentError::SourceFileTooLarge {
                max: MAX_REVIEW_JSON_BYTES,
            });
        }
        let file: PersistedReviewFile =
            serde_json::from_slice(bytes).map_err(|_| IncidentError::InvalidReviewJson)?;
        if file.review_version != REVIEW_VERSION {
            return Err(IncidentError::UnsupportedReviewVersion);
        }
        if file.session_id != expected_session_id {
            return Err(IncidentError::ReviewSessionMismatch);
        }
        if file.session_sha256 != expected_session_sha256 {
            return Err(IncidentError::ReviewSessionDigestMismatch);
        }
        if file.bug_markers.len() > MAX_REVIEW_MARKERS {
            return Err(IncidentError::InvalidReview {
                field: "bug_markers",
                reason: "too_many_markers",
            });
        }
        Ok(Self {
            session_id: file.session_id,
            expected: file.expected,
            observed: file.observed,
            bug_markers: file
                .bug_markers
                .into_iter()
                .map(|marker| BugMarker {
                    event_index: marker.event_index,
                    at_ms: marker.at_ms,
                    note: marker.note,
                })
                .collect(),
        })
    }

    /// Valida contra `session` y devuelve una copia normalizada.
    ///
    /// - Comprueba que `session_id` coincide.
    /// - Acota y redacta `expected`, `observed` y las notas con las mismas
    ///   reglas que la revisión local de TRACE.
    /// - Exige índices existentes, `at_ms` coincidente, sin duplicados y ordena
    ///   las marcas por `event_index`.
    pub fn normalized_for(&self, session: &IncidentSession) -> Result<Self, IncidentError> {
        let expected_session_id = session.session_id().as_str();
        if self.session_id != expected_session_id {
            return Err(IncidentError::ReviewSessionMismatch);
        }

        let expected = normalize_multiline(&self.expected, "expected")?;
        let observed = normalize_multiline(&self.observed, "observed")?;

        if self.bug_markers.len() > MAX_REVIEW_MARKERS {
            return Err(IncidentError::InvalidReview {
                field: "bug_markers",
                reason: "too_many_markers",
            });
        }

        let event_at_ms = session.event_at_ms();
        let mut seen = HashSet::with_capacity(self.bug_markers.len());
        let mut markers = Vec::with_capacity(self.bug_markers.len());
        for marker in &self.bug_markers {
            if !seen.insert(marker.event_index) {
                return Err(IncidentError::InvalidReview {
                    field: "bug_markers",
                    reason: "duplicate_event_index",
                });
            }
            let Some(expected_at_ms) = event_at_ms.get(marker.event_index) else {
                return Err(IncidentError::InvalidReview {
                    field: "bug_markers",
                    reason: "unknown_event_index",
                });
            };
            if marker.at_ms != *expected_at_ms {
                return Err(IncidentError::InvalidReview {
                    field: "bug_markers",
                    reason: "at_ms_mismatch",
                });
            }
            let note = normalize_note(&marker.note)?;
            markers.push(BugMarker {
                event_index: marker.event_index,
                at_ms: marker.at_ms,
                note,
            });
        }
        markers.sort_by_key(|marker| marker.event_index);

        Ok(Self {
            session_id: expected_session_id.to_owned(),
            expected,
            observed,
            bug_markers: markers,
        })
    }
}

fn normalize_multiline(value: &str, field: &'static str) -> Result<String, IncidentError> {
    if value.chars().count() > MAX_LONG_TEXT_CHARS {
        return Err(IncidentError::InvalidReview {
            field,
            reason: "too_long",
        });
    }
    for ch in value.chars() {
        if matches!(ch, '\n' | '\r' | '\t') {
            continue;
        }
        if ch.is_control() {
            return Err(IncidentError::InvalidReview {
                field,
                reason: "disallowed_control_character",
            });
        }
    }
    if value.trim().is_empty() {
        return Ok(String::new());
    }
    let filtered = filter_text(value, MAX_LONG_TEXT_CHARS);
    if has_sensitive_content(&filtered) {
        return Err(IncidentError::InvalidReview {
            field,
            reason: "unredacted_sensitive_content",
        });
    }
    Ok(filtered)
}

fn normalize_note(value: &str) -> Result<String, IncidentError> {
    if value.chars().count() > REVIEW_BUG_NOTE_MAX_CHARS {
        return Err(IncidentError::InvalidReview {
            field: "bug_marker.note",
            reason: "too_long",
        });
    }
    if value.chars().any(char::is_control) {
        return Err(IncidentError::InvalidReview {
            field: "bug_marker.note",
            reason: "disallowed_control_character",
        });
    }
    let trimmed = value.trim();
    if trimmed.is_empty() {
        return Ok(String::new());
    }
    let filtered = filter_text(trimmed, REVIEW_BUG_NOTE_MAX_CHARS);
    if has_sensitive_content(&filtered) {
        return Err(IncidentError::InvalidReview {
            field: "bug_marker.note",
            reason: "unredacted_sensitive_content",
        });
    }
    Ok(filtered)
}
