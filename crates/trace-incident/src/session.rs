//! Sesiones `trace-evidence` v0.2 y v0.3 aceptadas por el exportador.

use trace_evidence::interaction::{export_interaction_json, InteractionSession};
use trace_evidence::uia::{export_uia_json, UiaInteractionSession};
use trace_evidence::{Identifier, Screenshot, TargetApplication, Timestamp, WindowsEnvironment};

use crate::error::IncidentError;
use crate::limits::MAX_SESSION_JSON_BYTES;

/// Sesión de evidencia validada, en su variante v0.2 o v0.3.
///
/// Conserva el modelo tipado de `trace-evidence`. La validación se realiza al
/// analizar el JSON y puede repetirse con [`IncidentSession::validate`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum IncidentSession {
    /// Sesión manual de interacción v0.2 (sin observaciones UIA).
    V0_2(InteractionSession),
    /// Sesión manual con observaciones UIA v0.3.
    V0_3(UiaInteractionSession),
}

impl IncidentSession {
    /// Analiza y valida una sesión desde bytes UTF-8 de `session.json`.
    ///
    /// Rechaza contratos distintos de `0.2`/`0.3`, campos desconocidos,
    /// versiones incoherentes y cualquier violación del contrato real de
    /// `trace-evidence`.
    pub fn parse_json_bytes(bytes: &[u8]) -> Result<Self, IncidentError> {
        if bytes.len() > MAX_SESSION_JSON_BYTES {
            return Err(IncidentError::SourceFileTooLarge {
                max: MAX_SESSION_JSON_BYTES,
            });
        }
        let text = std::str::from_utf8(bytes).map_err(|_| IncidentError::InvalidSessionJson)?;
        Self::parse_json_str(text)
    }

    /// Analiza y valida una sesión desde texto JSON de `session.json`.
    pub fn parse_json_str(text: &str) -> Result<Self, IncidentError> {
        if text.len() > MAX_SESSION_JSON_BYTES {
            return Err(IncidentError::SourceFileTooLarge {
                max: MAX_SESSION_JSON_BYTES,
            });
        }
        let value: serde_json::Value =
            serde_json::from_str(text).map_err(|_| IncidentError::InvalidSessionJson)?;
        let version = value
            .get("contract_version")
            .and_then(serde_json::Value::as_str)
            .ok_or(IncidentError::UnsupportedSessionContract)?;
        let session = match version {
            "0.2" => {
                let parsed: InteractionSession = serde_json::from_value(value)
                    .map_err(|_| IncidentError::InvalidSessionContract { contract: "0.2" })?;
                parsed
                    .validate()
                    .map_err(|_| IncidentError::InvalidSessionContract { contract: "0.2" })?;
                Self::V0_2(parsed)
            }
            "0.3" => {
                let parsed: UiaInteractionSession = serde_json::from_value(value)
                    .map_err(|_| IncidentError::InvalidSessionContract { contract: "0.3" })?;
                parsed
                    .validate()
                    .map_err(|_| IncidentError::InvalidSessionContract { contract: "0.3" })?;
                Self::V0_3(parsed)
            }
            _ => return Err(IncidentError::UnsupportedSessionContract),
        };
        Ok(session)
    }

    /// Revalida la sesión con el contrato real de `trace-evidence`.
    pub fn validate(&self) -> Result<(), IncidentError> {
        match self {
            Self::V0_2(session) => session
                .validate()
                .map_err(|_| IncidentError::InvalidSessionContract { contract: "0.2" }),
            Self::V0_3(session) => session
                .validate()
                .map_err(|_| IncidentError::InvalidSessionContract { contract: "0.3" }),
        }
    }

    /// Versión de contrato (`"0.2"` o `"0.3"`).
    pub fn contract_version(&self) -> &'static str {
        match self {
            Self::V0_2(_) => "0.2",
            Self::V0_3(_) => "0.3",
        }
    }

    /// Identificador validado de la sesión.
    pub fn session_id(&self) -> &Identifier {
        match self {
            Self::V0_2(session) => &session.session_id,
            Self::V0_3(session) => &session.session_id,
        }
    }

    /// Título breve registrado en la sesión.
    pub fn title(&self) -> &str {
        match self {
            Self::V0_2(session) => &session.title,
            Self::V0_3(session) => &session.title,
        }
    }

    /// Instante UTC de captura de la sesión.
    pub fn captured_at(&self) -> &Timestamp {
        match self {
            Self::V0_2(session) => &session.captured_at,
            Self::V0_3(session) => &session.captured_at,
        }
    }

    /// Entorno Windows declarado en la sesión.
    pub fn environment(&self) -> &WindowsEnvironment {
        match self {
            Self::V0_2(session) => &session.environment,
            Self::V0_3(session) => &session.environment,
        }
    }

    /// Aplicación objetivo declarada en la sesión.
    pub fn application(&self) -> &TargetApplication {
        match self {
            Self::V0_2(session) => &session.application,
            Self::V0_3(session) => &session.application,
        }
    }

    /// Catálogo de capturas PNG de la sesión, validado por el contrato.
    pub fn screenshots(&self) -> &[Screenshot] {
        match self {
            Self::V0_2(session) => &session.screenshots,
            Self::V0_3(session) => &session.screenshots,
        }
    }

    /// Número de eventos de la línea temporal.
    pub fn event_count(&self) -> usize {
        match self {
            Self::V0_2(session) => session.events.len(),
            Self::V0_3(session) => session.events.len(),
        }
    }

    /// Offsets `at_ms` de todos los eventos, en orden de la línea temporal.
    pub(crate) fn event_at_ms(&self) -> Vec<u64> {
        match self {
            Self::V0_2(session) => session.events.iter().map(|event| event.at_ms).collect(),
            Self::V0_3(session) => session.events.iter().map(|event| event.at_ms).collect(),
        }
    }

    /// Exporta la sesión con el exportador canónico de su contrato.
    pub(crate) fn canonical_json(&self) -> Result<String, IncidentError> {
        match self {
            Self::V0_2(session) => export_interaction_json(session)
                .map_err(|_| IncidentError::InvalidSessionContract { contract: "0.2" }),
            Self::V0_3(session) => export_uia_json(session)
                .map_err(|_| IncidentError::InvalidSessionContract { contract: "0.3" }),
        }
    }
}
