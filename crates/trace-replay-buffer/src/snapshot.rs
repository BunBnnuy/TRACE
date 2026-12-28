//! Instantánea coherente y serializable para exportación voluntaria.
//!
//! Una instantánea contiene la sesión real de `trace-evidence` v0.2 o v0.3,
//! los PNG en memoria (base64 al serializar) y metadatos de trazabilidad del
//! marcador. No escribe archivos ni conoce Tauri; el anfitrión decide qué hacer
//! con este valor solo tras una petición explícita.

use std::collections::HashSet;
use std::fmt;

use serde::{Deserialize, Serialize};
use trace_evidence::interaction::{
    export_interaction_json, export_interaction_markdown, InteractionSession,
};
use trace_evidence::uia::{
    export_uia_json, export_uia_markdown, UiaEventKind, UiaInteractionSession,
};
use trace_evidence::{
    Identifier, MarkerKind, RelativePngPath, Sha256Digest, Timestamp, MAX_EVENTS,
};

use crate::error::ReplayError;
use crate::limits::{MAX_SCREENSHOTS, MAX_SCREENSHOT_BYTES, MAX_TOTAL_BYTES};
use crate::sanitize::{sha256_digest, validate_png};

/// Versión del sobre de instantánea del búfer retroactivo.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum ReplaySnapshotVersion {
    /// Esquema de instantánea v1.
    #[default]
    #[serde(rename = "1")]
    V1,
}

impl ReplaySnapshotVersion {
    /// Versión actual del sobre de instantánea.
    pub const CURRENT: Self = Self::V1;
    /// Representación canónica en JSON.
    pub const AS_STR: &'static str = "1";
}

impl fmt::Display for ReplaySnapshotVersion {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(Self::AS_STR)
    }
}

/// Evidencia real de `trace-evidence` incluida en la instantánea.
///
/// En JSON se serializa como `{"contract_version":"0.2","session":{...}}` o
/// `{"contract_version":"0.3","session":{...}}`, donde `session` es
/// exactamente un `InteractionSession` o un `UiaInteractionSession`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "contract_version", content = "session")]
pub enum SnapshotEvidence {
    /// Sesión de interacciones v0.2, sin observaciones UIA.
    #[serde(rename = "0.2")]
    V0_2(Box<InteractionSession>),
    /// Sesión de interacciones con UIA v0.3.
    #[serde(rename = "0.3")]
    V0_3(Box<UiaInteractionSession>),
}

impl SnapshotEvidence {
    /// Versión de contrato de la sesión incluida.
    pub const fn contract_version(&self) -> &'static str {
        match self {
            Self::V0_2(_) => "0.2",
            Self::V0_3(_) => "0.3",
        }
    }

    /// Referencia a la sesión v0.2, si corresponde.
    pub fn as_v02(&self) -> Option<&InteractionSession> {
        match self {
            Self::V0_2(session) => Some(session),
            Self::V0_3(_) => None,
        }
    }

    /// Referencia a la sesión v0.3, si corresponde.
    pub fn as_v03(&self) -> Option<&UiaInteractionSession> {
        match self {
            Self::V0_2(_) => None,
            Self::V0_3(session) => Some(session),
        }
    }

    /// Identificador de sesión de la evidencia.
    pub fn session_id(&self) -> &Identifier {
        match self {
            Self::V0_2(session) => &session.session_id,
            Self::V0_3(session) => &session.session_id,
        }
    }

    /// Instante UTC de inicio declarado por la sesión.
    pub fn captured_at(&self) -> &Timestamp {
        match self {
            Self::V0_2(session) => &session.captured_at,
            Self::V0_3(session) => &session.captured_at,
        }
    }

    /// Valida la sesión con el contrato real correspondiente.
    pub fn validate(&self) -> Result<(), ReplayError> {
        match self {
            Self::V0_2(session) => session.validate().map_err(ReplayError::Evidence),
            Self::V0_3(session) => session.validate().map_err(ReplayError::Evidence),
        }
    }

    /// Exporta la sesión real como JSON pretty determinista con salto final.
    pub fn to_json(&self) -> Result<String, ReplayError> {
        match self {
            Self::V0_2(session) => export_interaction_json(session).map_err(ReplayError::Evidence),
            Self::V0_3(session) => export_uia_json(session).map_err(ReplayError::Evidence),
        }
    }

    /// Exporta la sesión real como Markdown determinista con salto final.
    pub fn to_markdown(&self) -> Result<String, ReplayError> {
        match self {
            Self::V0_2(session) => {
                export_interaction_markdown(session).map_err(ReplayError::Evidence)
            }
            Self::V0_3(session) => export_uia_markdown(session).map_err(ReplayError::Evidence),
        }
    }
}

/// Metadatos del marcador de bug que originó la instantánea.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SnapshotMarker {
    /// Tipo de marcador; siempre `anomaly` en las instantáneas generadas.
    pub kind: MarkerKind,
    /// Etiqueta saneada del marcador.
    pub label: String,
    /// Offset del marcador dentro de la sesión.
    pub marked_at_ms: u64,
    /// Contexto posterior solicitado al marcar.
    pub post_context_requested_ms: u64,
    /// Contexto posterior realmente incluido (puede ser menor si se exporta o pausa antes).
    pub post_context_captured_ms: u64,
}

/// Intervalo temporal cubierto por la instantánea, en offsets de sesión.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SnapshotRange {
    /// Inicio de la sesión; siempre `0`.
    pub started_at_ms: u64,
    /// Offset del marcador de bug.
    pub marked_at_ms: u64,
    /// Offset del marcador de fin de la captura.
    pub ended_at_ms: u64,
}

/// Captura PNG coherente con el catálogo de la sesión incluida.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ReplayScreenshot {
    /// Identificador de la captura en el catálogo de la sesión.
    pub screenshot_id: Identifier,
    /// Ruta relativa segura incluida en el catálogo de la sesión.
    pub path: RelativePngPath,
    /// Ancho real en píxeles.
    pub width: u32,
    /// Alto real en píxeles.
    pub height: u32,
    /// Descripción opcional ya saneada.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub caption: Option<String>,
    /// SHA-256 de los bytes exactos de `png`.
    pub sha256: Sha256Digest,
    /// Bytes PNG completos; en JSON se serializan como base64 estándar.
    #[serde(with = "crate::codec")]
    pub png: Vec<u8>,
}

/// Instantánea coherente lista para revisión o exportación voluntaria.
///
/// `Serialize`/`Deserialize` facilitan su uso como valor de retorno de un
/// comando Tauri. Para obtener una instancia desde JSON externo debe usarse
/// [`ReplaySnapshot::from_json`], que valida la coherencia completa; si se
/// deserializa directamente con Serde, el llamador debe invocar
/// [`ReplaySnapshot::validate`] antes de confiar en ella.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ReplaySnapshot {
    /// Versión del sobre de instantánea.
    pub snapshot_version: ReplaySnapshotVersion,
    /// Identificador determinista de esta instantánea.
    pub snapshot_id: Identifier,
    /// Identificador de la sesión de evidencia incluida.
    pub session_id: Identifier,
    /// Clave opaca del objetivo observado.
    pub target_id: Identifier,
    /// Instante UTC de inicio de la sesión.
    pub captured_at: Timestamp,
    /// Intervalo temporal de la evidencia.
    pub range: SnapshotRange,
    /// Marcador de bug y contexto posterior.
    pub marker: SnapshotMarker,
    /// Sesión real de `trace-evidence` v0.2 o v0.3.
    pub evidence: SnapshotEvidence,
    /// PNG referenciados por el catálogo de la sesión.
    pub screenshots: Vec<ReplayScreenshot>,
}

impl ReplaySnapshot {
    /// Versión de contrato de la sesión incluida (`"0.2"` o `"0.3"`).
    pub const fn contract_version(&self) -> &'static str {
        self.evidence.contract_version()
    }

    /// Valida la sesión real y comprueba la coherencia de toda la instantánea.
    ///
    /// Verifica contratos v0.2/v0.3, correspondencia catálogo/PNG, dimensiones,
    /// SHA-256, marcadores de inicio/fin, marcador de bug, rango temporal y
    /// límites absolutos de tamaño y elementos.
    pub fn validate(&self) -> Result<(), ReplayError> {
        if self.range.started_at_ms != 0 {
            return Err(invalid("range.started_at_ms", "debe ser 0"));
        }
        if self.range.marked_at_ms > self.range.ended_at_ms {
            return Err(invalid(
                "range.marked_at_ms",
                "no puede ser posterior al fin",
            ));
        }
        if self.marker.marked_at_ms != self.range.marked_at_ms {
            return Err(invalid(
                "marker.marked_at_ms",
                "no coincide con el rango de la instantánea",
            ));
        }
        if self.marker.kind != MarkerKind::Anomaly {
            return Err(invalid("marker.kind", "debe ser anomaly"));
        }
        if self.marker.post_context_captured_ms > self.marker.post_context_requested_ms {
            return Err(invalid(
                "marker.post_context_captured_ms",
                "no puede superar el contexto solicitado",
            ));
        }
        self.evidence.validate()?;
        if self.evidence.session_id() != &self.session_id {
            return Err(invalid("session_id", "no coincide con la evidencia"));
        }
        if self.evidence.captured_at() != &self.captured_at {
            return Err(invalid("captured_at", "no coincide con la evidencia"));
        }

        self.validate_timeline_shape()?;
        self.validate_screenshots()
    }

    fn validate_timeline_shape(&self) -> Result<(), ReplayError> {
        // (at_ms, marcador si lo hay)
        let entries: Vec<(u64, Option<(MarkerKind, &str)>)> = match &self.evidence {
            SnapshotEvidence::V0_2(session) => {
                if session.events.is_empty() || session.events.len() > MAX_EVENTS {
                    return Err(invalid("evidence.events", "cantidad inválida"));
                }
                session
                    .events
                    .iter()
                    .map(|event| match &event.event {
                        trace_evidence::interaction::InteractionEventKind::Marker(marker) => {
                            (event.at_ms, Some((marker.kind, marker.label.as_str())))
                        }
                        _ => (event.at_ms, None),
                    })
                    .collect()
            }
            SnapshotEvidence::V0_3(session) => {
                if session.events.is_empty() || session.events.len() > MAX_EVENTS {
                    return Err(invalid("evidence.events", "cantidad inválida"));
                }
                let mut has_observation = false;
                let mut entries = Vec::with_capacity(session.events.len());
                for event in &session.events {
                    match &event.event {
                        UiaEventKind::Marker(marker) => {
                            entries.push((event.at_ms, Some((marker.kind, marker.label.as_str()))));
                        }
                        UiaEventKind::UiaObservation(_) => {
                            has_observation = true;
                            entries.push((event.at_ms, None));
                        }
                        UiaEventKind::Screenshot(_) | UiaEventKind::Click(_) => {
                            entries.push((event.at_ms, None));
                        }
                    }
                }
                if !has_observation {
                    return Err(invalid(
                        "evidence.contract_version",
                        "v0.3 requiere al menos una observación UIA",
                    ));
                }
                entries
            }
        };

        let Some((first_at, first_marker)) = entries.first() else {
            return Err(invalid("evidence.events", "línea temporal vacía"));
        };
        if *first_at != 0 || first_marker.map(|(kind, _)| kind) != Some(MarkerKind::Start) {
            return Err(invalid(
                "evidence.events",
                "debe comenzar con el marcador de inicio en 0",
            ));
        }
        let Some((last_at, last_marker)) = entries.last() else {
            return Err(invalid("evidence.events", "línea temporal vacía"));
        };
        if *last_at != self.range.ended_at_ms
            || last_marker.map(|(kind, _)| kind) != Some(MarkerKind::End)
        {
            return Err(invalid(
                "evidence.events",
                "debe terminar con el marcador de fin del rango",
            ));
        }
        if entries
            .iter()
            .any(|(at_ms, _)| *at_ms > self.range.ended_at_ms)
        {
            return Err(invalid(
                "evidence.events",
                "hay eventos posteriores al fin del rango",
            ));
        }
        let marker_matches = entries.iter().any(|(at_ms, marker)| {
            *at_ms == self.marker.marked_at_ms
                && matches!(marker, Some((MarkerKind::Anomaly, label)) if *label == self.marker.label)
        });
        if !marker_matches {
            return Err(invalid(
                "marker",
                "no existe el marcador de anomalía declarado en la línea temporal",
            ));
        }
        Ok(())
    }

    fn validate_screenshots(&self) -> Result<(), ReplayError> {
        if self.screenshots.len() > MAX_SCREENSHOTS {
            return Err(invalid("screenshots", "demasiadas capturas"));
        }
        let catalog: &[trace_evidence::Screenshot] = match &self.evidence {
            SnapshotEvidence::V0_2(session) => &session.screenshots,
            SnapshotEvidence::V0_3(session) => &session.screenshots,
        };
        if catalog.len() != self.screenshots.len() {
            return Err(invalid(
                "screenshots",
                "el catálogo y los PNG no coinciden en cantidad",
            ));
        }

        let mut ids = HashSet::with_capacity(self.screenshots.len());
        let mut paths = HashSet::with_capacity(self.screenshots.len());
        let mut total_bytes = 0usize;
        for (image, entry) in self.screenshots.iter().zip(catalog.iter()) {
            if image.screenshot_id != entry.id
                || image.path != entry.path
                || entry.width != Some(image.width)
                || entry.height != Some(image.height)
                || entry.caption != image.caption
                || entry.sha256.as_ref() != Some(&image.sha256)
            {
                return Err(invalid(
                    "screenshots",
                    "la captura no coincide con el catálogo de la sesión",
                ));
            }
            if !ids.insert(image.screenshot_id.as_str()) {
                return Err(invalid("screenshots", "identificador duplicado"));
            }
            if !paths.insert(image.path.as_str()) {
                return Err(invalid("screenshots", "ruta duplicada"));
            }
            if image.png.len() > MAX_SCREENSHOT_BYTES {
                return Err(invalid(
                    "screenshots.png",
                    "captura individual demasiado grande",
                ));
            }
            total_bytes = total_bytes
                .checked_add(image.png.len())
                .ok_or_else(|| invalid("screenshots.png", "tamaño total desbordado"))?;
            if total_bytes > MAX_TOTAL_BYTES {
                return Err(invalid("screenshots.png", "tamaño total excedido"));
            }
            let (width, height) =
                validate_png(&image.png).map_err(|_| invalid("screenshots.png", "PNG inválido"))?;
            if width != image.width || height != image.height {
                return Err(invalid(
                    "screenshots.png",
                    "las dimensiones reales no coinciden con las declaradas",
                ));
            }
            if sha256_digest(&image.png) != image.sha256 {
                return Err(invalid("screenshots.sha256", "el resumen no coincide"));
            }
        }
        Ok(())
    }

    /// Exporta la sesión de evidencia real como JSON pretty con salto final.
    pub fn evidence_json(&self) -> Result<String, ReplayError> {
        self.validate()?;
        self.evidence.to_json()
    }

    /// Exporta la sesión de evidencia real como Markdown con salto final.
    pub fn evidence_markdown(&self) -> Result<String, ReplayError> {
        self.validate()?;
        self.evidence.to_markdown()
    }

    /// Valida y serializa la instantánea completa como JSON pretty con salto final.
    pub fn to_json(&self) -> Result<String, ReplayError> {
        self.validate()?;
        let mut output =
            serde_json::to_string_pretty(self).map_err(|_| ReplayError::Serialization)?;
        output.push('\n');
        Ok(output)
    }

    /// Deserializa una instantánea desde JSON y valida toda su coherencia.
    pub fn from_json(json: &str) -> Result<Self, ReplayError> {
        let snapshot: Self = serde_json::from_str(json)
            .map_err(|_| invalid("json", "representación inválida o campos desconocidos"))?;
        snapshot.validate()?;
        Ok(snapshot)
    }
}

fn invalid(field: &'static str, reason: &'static str) -> ReplayError {
    ReplayError::InvalidSnapshot { field, reason }
}
