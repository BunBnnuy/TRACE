//! Contrato de evidencia v0.2 para sesiones manuales de interacción.
//!
//! Esta extensión es aditiva: no modifica el modelo, la validación ni las
//! exportaciones del contrato v0.1. Una sesión de interacción solo admite
//! clics izquierdo y derecho sobre el objetivo, con coordenadas relativas a su
//! rectángulo visible y offsets monotónicos en milisegundos. El esquema no
//! tiene campos para teclado, texto, portapapeles, recorrido del puntero ni
//! coordenadas absolutas de pantalla.

use std::collections::{HashMap, HashSet};
use std::fmt::Write as _;

use serde::{Deserialize, Serialize};

use crate::error::ContractError;
use crate::model::{
    CapturePolicy, MarkerEvent, Screenshot, ScreenshotEvent, TargetApplication, WindowsEnvironment,
    MAX_EVENTS, MAX_FIELD_CHARS, MAX_IMAGE_DIMENSION, MAX_LABEL_CHARS, MAX_SCREENSHOTS,
    MAX_TITLE_CHARS, MAX_UIA_NODES,
};
use crate::redact::{filter_text, has_sensitive_content};
use crate::types::{Identifier, Timestamp};

/// Versión del contrato de interacciones soportada por este módulo.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum InteractionContractVersion {
    /// Contrato de interacciones v0.2.
    #[default]
    #[serde(rename = "0.2")]
    V0_2,
}

impl InteractionContractVersion {
    /// Versión actual del contrato de interacciones.
    pub const CURRENT: Self = Self::V0_2;
    /// Representación canónica en JSON y Markdown.
    pub const AS_STR: &'static str = "0.2";
}

impl std::fmt::Display for InteractionContractVersion {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(Self::AS_STR)
    }
}

/// Botón del puntero admitido en una sesión de interacción.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PointerButton {
    /// Botón primario.
    Left,
    /// Botón secundario.
    Right,
}

impl PointerButton {
    /// Nombre canónico en JSON y Markdown.
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Left => "left",
            Self::Right => "right",
        }
    }
}

/// Ámbito del objetivo que recibió el clic.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ClickHit {
    /// La ventana objetivo seleccionada.
    Target,
    /// Una ventana hija de la ventana objetivo.
    Child,
}

impl ClickHit {
    /// Nombre canónico en JSON y Markdown.
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Target => "target",
            Self::Child => "child",
        }
    }
}

/// Ámbito permitido para los clics observados.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TargetScope {
    /// Solamente la ventana objetivo y sus ventanas hijas.
    TargetAndChildren,
}

/// Estado de la captura posterior asociada a un clic.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AfterCaptureStatus {
    /// La captura se tomó y quedó vinculada al clic.
    Linked,
    /// Llegó otro clic antes de capturar y el estado ya no es atribuible.
    AmbiguousOverlap,
    /// La sesión se pausó antes de completar la captura.
    Paused,
    /// La geometría, el foco o la visibilidad del objetivo cambiaron.
    WindowChanged,
    /// La captura dirigida falló o devolvió una imagen inválida.
    CaptureFailed,
    /// La sesión se detuvo antes de completar la captura.
    Stopped,
    /// El objetivo o su aplicación se cerraron antes de la captura.
    TargetClosed,
    /// Se alcanzó el límite de capturas o eventos del contrato.
    LimitReached,
}

impl AfterCaptureStatus {
    /// Nombre canónico en JSON y Markdown.
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Linked => "linked",
            Self::AmbiguousOverlap => "ambiguous_overlap",
            Self::Paused => "paused",
            Self::WindowChanged => "window_changed",
            Self::CaptureFailed => "capture_failed",
            Self::Stopped => "stopped",
            Self::TargetClosed => "target_closed",
            Self::LimitReached => "limit_reached",
        }
    }
}

/// Política fija y comprobable de la sesión de interacción.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct InteractionPolicy {
    /// Botones observados; debe contener exactamente izquierdo y derecho.
    pub buttons: Vec<PointerButton>,
    /// Objetivo y sus hijos; no se admiten otras superficies.
    pub target_scope: TargetScope,
    /// Las coordenadas se expresan respecto del rectángulo visible del objetivo.
    pub relative_coordinates: bool,
    /// Debe ser `false`: no se observa ni persiste teclado.
    pub collects_keyboard: bool,
    /// Debe ser `false`: no se observa ni persiste texto.
    pub collects_text: bool,
    /// Debe ser `false`: no se observa ni persiste el portapapeles.
    pub collects_clipboard: bool,
    /// Debe ser `false`: no se persiste el recorrido del puntero.
    pub collects_pointer_path: bool,
}

impl Default for InteractionPolicy {
    fn default() -> Self {
        Self {
            buttons: vec![PointerButton::Left, PointerButton::Right],
            target_scope: TargetScope::TargetAndChildren,
            relative_coordinates: true,
            collects_keyboard: false,
            collects_text: false,
            collects_clipboard: false,
            collects_pointer_path: false,
        }
    }
}

/// Información de la captura posterior a un clic.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct AfterCaptureInfo {
    /// Resultado de la captura posterior.
    pub status: AfterCaptureStatus,
    /// Captura vinculada; solo presente cuando `status` es `linked`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub screenshot_id: Option<Identifier>,
    /// Offset monotónico en que se tomó la captura vinculada.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub captured_at_ms: Option<u64>,
}

/// Clic observado sobre el objetivo o una ventana hija.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ClickEvent {
    /// Botón izquierdo o derecho.
    pub button: PointerButton,
    /// Coordenada X relativa al borde izquierdo visible del objetivo.
    pub x: u32,
    /// Coordenada Y relativa al borde superior visible del objetivo.
    pub y: u32,
    /// Ancho visible del objetivo en el momento del clic.
    pub target_width: u32,
    /// Alto visible del objetivo en el momento del clic.
    pub target_height: u32,
    /// Si el clic cayó sobre el objetivo o sobre un hijo.
    pub hit: ClickHit,
    /// Última captura confirmada anterior al clic, si existe.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub before_screenshot_id: Option<Identifier>,
    /// Estado y vínculo de la captura posterior.
    pub after_capture: AfterCaptureInfo,
}

/// Evento de la línea temporal de una sesión de interacción.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum InteractionEventKind {
    /// Marcador de inicio, pausa, reanudación o fin.
    Marker(MarkerEvent),
    /// Clic izquierdo o derecho con coordenadas relativas.
    Click(ClickEvent),
    /// Captura PNG referenciada del catálogo.
    Screenshot(ScreenshotEvent),
}

/// Evento temporal con offset monotónico relativo al inicio de la sesión.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct InteractionTimelineEvent {
    /// Milisegundos monotónicos desde el inicio de la sesión.
    pub at_ms: u64,
    /// Carga útil tipada del evento.
    pub event: InteractionEventKind,
}

/// Sesión manual de interacción con evidencia exportable.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct InteractionSession {
    /// Versión del contrato; debe ser `0.2`.
    pub contract_version: InteractionContractVersion,
    /// Identificador estable de la sesión y de su carpeta de bundle.
    pub session_id: Identifier,
    /// Título breve de una línea.
    pub title: String,
    /// Inicio de la sesión en UTC; los eventos usan offsets relativos.
    pub captured_at: Timestamp,
    /// Contexto del sistema Windows.
    pub environment: WindowsEnvironment,
    /// Aplicación observada.
    pub application: TargetApplication,
    /// Política declarada de captura y redacción.
    pub capture_policy: CapturePolicy,
    /// Política fija de alcance de interacción.
    pub interaction_policy: InteractionPolicy,
    /// Catálogo de capturas PNG referenciadas por ruta relativa.
    pub screenshots: Vec<Screenshot>,
    /// Eventos ordenados de forma no decreciente por `at_ms`.
    pub events: Vec<InteractionTimelineEvent>,
}

impl InteractionSession {
    /// Valida todas las invariantes del contrato de interacciones v0.2.
    pub fn validate(&self) -> Result<(), ContractError> {
        validate_text("session.title", &self.title, MAX_TITLE_CHARS, false)?;
        validate_environment(&self.environment)?;
        validate_application(&self.application)?;
        validate_policy(&self.capture_policy)?;
        validate_interaction_policy(&self.interaction_policy)?;

        if self.screenshots.len() > MAX_SCREENSHOTS {
            return Err(ContractError::TooManyItems {
                field: "screenshots",
                max: MAX_SCREENSHOTS,
            });
        }
        let mut screenshot_ids: HashSet<&str> = HashSet::with_capacity(self.screenshots.len());
        for (index, screenshot) in self.screenshots.iter().enumerate() {
            if !screenshot_ids.insert(screenshot.id.as_str()) {
                return Err(ContractError::DuplicateScreenshotId { index });
            }
            validate_optional_text(
                "screenshot.caption",
                screenshot.caption.as_deref(),
                MAX_LABEL_CHARS,
                false,
            )?;
            match (screenshot.width, screenshot.height) {
                (None, None) => {}
                (Some(width), Some(height)) => {
                    if width == 0
                        || height == 0
                        || width > MAX_IMAGE_DIMENSION
                        || height > MAX_IMAGE_DIMENSION
                    {
                        return Err(ContractError::InvalidDimensions { index });
                    }
                }
                _ => return Err(ContractError::InvalidDimensions { index }),
            }
        }

        if self.events.is_empty() {
            return Err(ContractError::EmptyTimeline);
        }
        if self.events.len() > MAX_EVENTS {
            return Err(ContractError::TooManyItems {
                field: "events",
                max: MAX_EVENTS,
            });
        }

        let mut previous_ms: Option<u64> = None;
        let mut screenshot_event_times: HashMap<&str, u64> =
            HashMap::with_capacity(self.events.len());
        for (index, timeline_event) in self.events.iter().enumerate() {
            if let Some(previous) = previous_ms {
                if timeline_event.at_ms < previous {
                    return Err(ContractError::EventsOutOfOrder { index });
                }
            }
            previous_ms = Some(timeline_event.at_ms);

            match &timeline_event.event {
                InteractionEventKind::Marker(marker) => {
                    validate_text("marker.label", &marker.label, MAX_LABEL_CHARS, false)?;
                }
                InteractionEventKind::Screenshot(screenshot) => {
                    if !screenshot_ids.contains(screenshot.screenshot_id.as_str()) {
                        return Err(ContractError::UnknownScreenshot { event_index: index });
                    }
                    if screenshot_event_times
                        .insert(screenshot.screenshot_id.as_str(), timeline_event.at_ms)
                        .is_some()
                    {
                        return Err(ContractError::InvalidInteraction {
                            field: "screenshot_event",
                            reason: "una captura del catálogo solo puede referenciarse una vez",
                        });
                    }
                }
                InteractionEventKind::Click(click) => {
                    validate_click_coordinates(click)?;
                }
            }
        }

        let screenshots_by_id: HashMap<&str, &Screenshot> = self
            .screenshots
            .iter()
            .map(|screenshot| (screenshot.id.as_str(), screenshot))
            .collect();
        for timeline_event in &self.events {
            let InteractionEventKind::Click(click) = &timeline_event.event else {
                continue;
            };
            if let Some(before_id) = &click.before_screenshot_id {
                if !screenshot_ids.contains(before_id.as_str()) {
                    return Err(ContractError::InvalidInteraction {
                        field: "click.before_screenshot_id",
                        reason: "referencia a una captura inexistente",
                    });
                }
                let Some(captured_at) = screenshot_event_times.get(before_id.as_str()) else {
                    return Err(ContractError::InvalidInteraction {
                        field: "click.before_screenshot_id",
                        reason: "la captura previa no tiene evento temporal",
                    });
                };
                if *captured_at > timeline_event.at_ms {
                    return Err(ContractError::InvalidInteraction {
                        field: "click.before_screenshot_id",
                        reason: "la captura previa debe ser anterior o simultánea al clic",
                    });
                }
            }

            match click.after_capture.status {
                AfterCaptureStatus::Linked => {
                    let Some(after_id) = &click.after_capture.screenshot_id else {
                        return Err(ContractError::InvalidInteraction {
                            field: "click.after_capture.screenshot_id",
                            reason: "una captura vinculada requiere screenshot_id",
                        });
                    };
                    let Some(captured_at_ms) = click.after_capture.captured_at_ms else {
                        return Err(ContractError::InvalidInteraction {
                            field: "click.after_capture.captured_at_ms",
                            reason: "una captura vinculada requiere captured_at_ms",
                        });
                    };
                    if !screenshot_ids.contains(after_id.as_str()) {
                        return Err(ContractError::InvalidInteraction {
                            field: "click.after_capture.screenshot_id",
                            reason: "referencia a una captura inexistente",
                        });
                    }
                    let Some(event_time) = screenshot_event_times.get(after_id.as_str()) else {
                        return Err(ContractError::InvalidInteraction {
                            field: "click.after_capture.screenshot_id",
                            reason: "la captura posterior no tiene evento temporal",
                        });
                    };
                    if *event_time != captured_at_ms || captured_at_ms <= timeline_event.at_ms {
                        return Err(ContractError::InvalidInteraction {
                            field: "click.after_capture.captured_at_ms",
                            reason: "la captura posterior debe ser estrictamente posterior al clic",
                        });
                    }
                    if let Some(screenshot) = screenshots_by_id.get(after_id.as_str()) {
                        if let (Some(width), Some(height)) = (screenshot.width, screenshot.height) {
                            if width != click.target_width || height != click.target_height {
                                return Err(ContractError::InvalidInteraction {
                                    field: "click.after_capture.screenshot_id",
                                    reason:
                                        "las dimensiones posteriores deben coincidir con el clic",
                                });
                            }
                        }
                    }
                }
                _ => {
                    if click.after_capture.screenshot_id.is_some()
                        || click.after_capture.captured_at_ms.is_some()
                    {
                        return Err(ContractError::InvalidInteraction {
                            field: "click.after_capture",
                            reason: "una captura no vinculada no debe declarar screenshot_id ni captured_at_ms",
                        });
                    }
                }
            }
        }
        Ok(())
    }

    /// Devuelve una copia con todos los textos libres redactados y acotados.
    pub fn sanitized(&self) -> Self {
        let mut clean = self.clone();
        clean.title = filter_text(&clean.title, MAX_TITLE_CHARS);
        clean.environment.os_version = filter_text(&clean.environment.os_version, MAX_FIELD_CHARS);
        clean.environment.os_build = clean_optional(&clean.environment.os_build, MAX_FIELD_CHARS);
        clean.environment.locale = clean_optional(&clean.environment.locale, MAX_FIELD_CHARS);
        clean.application.name = filter_text(&clean.application.name, MAX_FIELD_CHARS);
        clean.application.version = clean_optional(&clean.application.version, MAX_FIELD_CHARS);
        clean.application.executable =
            clean_optional(&clean.application.executable, MAX_FIELD_CHARS);
        for screenshot in &mut clean.screenshots {
            screenshot.caption = clean_optional(&screenshot.caption, MAX_LABEL_CHARS);
        }
        for timeline_event in &mut clean.events {
            if let InteractionEventKind::Marker(marker) = &mut timeline_event.event {
                marker.label = filter_text(&marker.label, MAX_LABEL_CHARS);
            }
        }
        clean
    }

    /// Valida y exporta la sesión como JSON pretty con salto de línea final.
    pub fn to_json(&self) -> Result<String, ContractError> {
        export_interaction_json(self)
    }

    /// Valida y exporta la sesión como Markdown con salto de línea final.
    pub fn to_markdown(&self) -> Result<String, ContractError> {
        export_interaction_markdown(self)
    }
}

/// Valida y exporta una sesión de interacción como JSON pretty determinista.
pub fn export_interaction_json(session: &InteractionSession) -> Result<String, ContractError> {
    session.validate()?;
    let mut output = serde_json::to_string_pretty(session)
        .map_err(|error| ContractError::Serialization(error.to_string()))?;
    output.push('\n');
    Ok(output)
}

/// Valida y exporta una sesión de interacción como Markdown determinista.
pub fn export_interaction_markdown(session: &InteractionSession) -> Result<String, ContractError> {
    session.validate()?;
    Ok(render_markdown(session))
}

fn validate_click_coordinates(click: &ClickEvent) -> Result<(), ContractError> {
    if click.target_width == 0
        || click.target_height == 0
        || click.target_width > MAX_IMAGE_DIMENSION
        || click.target_height > MAX_IMAGE_DIMENSION
    {
        return Err(ContractError::InvalidInteraction {
            field: "click.target",
            reason: "dimensiones del objetivo fuera de rango",
        });
    }
    if click.x >= click.target_width || click.y >= click.target_height {
        return Err(ContractError::InvalidInteraction {
            field: "click.point",
            reason: "coordenada relativa fuera del objetivo",
        });
    }
    Ok(())
}

fn validate_interaction_policy(policy: &InteractionPolicy) -> Result<(), ContractError> {
    let has_left = policy.buttons.contains(&PointerButton::Left);
    let has_right = policy.buttons.contains(&PointerButton::Right);
    if policy.buttons.len() != 2 || !has_left || !has_right {
        return Err(ContractError::InvalidInteraction {
            field: "interaction_policy.buttons",
            reason: "solo se admiten clics izquierdo y derecho",
        });
    }
    if !policy.relative_coordinates {
        return Err(ContractError::InvalidInteraction {
            field: "interaction_policy.relative_coordinates",
            reason: "las coordenadas deben ser relativas al objetivo",
        });
    }
    if policy.collects_keyboard
        || policy.collects_text
        || policy.collects_clipboard
        || policy.collects_pointer_path
    {
        return Err(ContractError::InvalidInteraction {
            field: "interaction_policy",
            reason: "no se admite teclado, texto, portapapeles ni recorrido del puntero",
        });
    }
    Ok(())
}

fn validate_environment(environment: &WindowsEnvironment) -> Result<(), ContractError> {
    validate_text(
        "environment.os_version",
        &environment.os_version,
        MAX_FIELD_CHARS,
        false,
    )?;
    validate_optional_text(
        "environment.os_build",
        environment.os_build.as_deref(),
        MAX_FIELD_CHARS,
        false,
    )?;
    validate_optional_text(
        "environment.locale",
        environment.locale.as_deref(),
        MAX_FIELD_CHARS,
        false,
    )?;
    if let Some(scale) = environment.display_scale_percent {
        if !(25..=500).contains(&scale) {
            return Err(ContractError::InvalidDisplayScale);
        }
    }
    Ok(())
}

fn validate_application(application: &TargetApplication) -> Result<(), ContractError> {
    validate_text(
        "application.name",
        &application.name,
        MAX_FIELD_CHARS,
        false,
    )?;
    validate_optional_text(
        "application.version",
        application.version.as_deref(),
        MAX_FIELD_CHARS,
        false,
    )?;
    if let Some(executable) = &application.executable {
        validate_text("application.executable", executable, MAX_FIELD_CHARS, false)?;
        let valid_shape = !executable.starts_with('.')
            && !executable.ends_with('.')
            && !executable.contains("..")
            && executable
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'_' | b'-'));
        if !valid_shape {
            return Err(ContractError::InvalidExecutable);
        }
    }
    Ok(())
}

fn validate_policy(policy: &CapturePolicy) -> Result<(), ContractError> {
    if !policy.redact_secrets {
        return Err(ContractError::InvalidPolicy {
            reason: "redact_secrets debe ser true",
        });
    }
    if policy.max_uia_nodes == 0 || policy.max_uia_nodes > MAX_UIA_NODES as u32 {
        return Err(ContractError::InvalidPolicy {
            reason: "max_uia_nodes debe estar entre 1 y 500",
        });
    }
    Ok(())
}

fn clean_optional(value: &Option<String>, max_chars: usize) -> Option<String> {
    value.as_deref().map(|text| filter_text(text, max_chars))
}

fn validate_optional_text(
    field: &'static str,
    value: Option<&str>,
    max_chars: usize,
    allow_newlines: bool,
) -> Result<(), ContractError> {
    match value {
        Some(text) => validate_text(field, text, max_chars, allow_newlines),
        None => Ok(()),
    }
}

fn validate_text(
    field: &'static str,
    value: &str,
    max_chars: usize,
    allow_newlines: bool,
) -> Result<(), ContractError> {
    if value.trim().is_empty() {
        return Err(ContractError::InvalidText {
            field,
            reason: "no puede estar vacío",
        });
    }
    let count = value.chars().count();
    if count > max_chars {
        return Err(ContractError::TextTooLong {
            field,
            max: max_chars,
            actual: count,
        });
    }
    for ch in value.chars() {
        if allow_newlines && matches!(ch, '\n' | '\r' | '\t') {
            continue;
        }
        if ch.is_control() {
            let reason = if allow_newlines {
                "carácter de control no permitido"
            } else {
                "se esperaba texto de una sola línea"
            };
            return Err(ContractError::InvalidText { field, reason });
        }
    }
    if has_sensitive_content(value) {
        return Err(ContractError::InvalidText {
            field,
            reason: "posible secreto sin redactar",
        });
    }
    Ok(())
}

fn render_markdown(session: &InteractionSession) -> String {
    let mut out = String::new();
    let _ = writeln!(out, "# TRACE · Sesión manual `{}`", session.session_id);
    out.push('\n');
    let _ = writeln!(out, "## Resumen");
    out.push('\n');
    let _ = writeln!(out, "**Título:** {}", escape_inline(&session.title));
    out.push('\n');
    let _ = writeln!(
        out,
        "- **Contrato:** `{}`",
        InteractionContractVersion::AS_STR
    );
    let _ = writeln!(out, "- **Capturada (UTC):** `{}`", session.captured_at);
    let _ = writeln!(out, "- **Aplicación:** {}", application_line(session));
    let _ = writeln!(out, "- **Entorno Windows:** {}", environment_line(session));
    let _ = writeln!(out, "- **Política de captura:** {}", policy_line(session));
    let _ = writeln!(
        out,
        "- **Alcance:** solo clics izquierdo y derecho sobre el objetivo o sus hijos; coordenadas relativas al objetivo; sin teclado, texto, portapapeles ni recorrido del puntero."
    );
    out.push('\n');

    let screenshots: HashMap<&str, &Screenshot> = session
        .screenshots
        .iter()
        .map(|screenshot| (screenshot.id.as_str(), screenshot))
        .collect();

    let _ = writeln!(out, "## Referencias PNG");
    out.push('\n');
    if session.screenshots.is_empty() {
        let _ = writeln!(out, "Sin capturas referenciadas.");
        out.push('\n');
    } else {
        for screenshot in &session.screenshots {
            let mut line = format!(
                "- `{}` — `{}`",
                screenshot.id.as_str(),
                screenshot.path.as_str()
            );
            if let (Some(width), Some(height)) = (screenshot.width, screenshot.height) {
                let _ = write!(line, " — {width}×{height} px");
            }
            if let Some(digest) = &screenshot.sha256 {
                let _ = write!(line, " — SHA-256 `{}`", digest.as_str());
            }
            if let Some(caption) = &screenshot.caption {
                let _ = write!(line, " — {}", escape_inline(caption));
            }
            let _ = writeln!(out, "{line}");
        }
        out.push('\n');
    }

    let _ = writeln!(out, "## Línea temporal");
    out.push('\n');
    for timeline_event in &session.events {
        let time = format_offset(timeline_event.at_ms);
        match &timeline_event.event {
            InteractionEventKind::Marker(marker) => {
                let _ = writeln!(
                    out,
                    "### `{time}` · Marcador · {}",
                    marker_kind_label_es(marker.kind)
                );
                out.push('\n');
                let _ = writeln!(out, "{}", escape_inline(&marker.label));
                out.push('\n');
            }
            InteractionEventKind::Screenshot(event) => {
                let _ = writeln!(out, "### `{time}` · Captura `{}`", event.screenshot_id);
                out.push('\n');
                if let Some(screenshot) = screenshots.get(event.screenshot_id.as_str()) {
                    let alt = match &screenshot.caption {
                        Some(caption) => escape_inline(caption),
                        None => format!("Captura {}", screenshot.id),
                    };
                    let _ = writeln!(out, "![{alt}]({})", screenshot.path.as_str());
                } else {
                    let _ = writeln!(out, "Captura referenciada no disponible.");
                }
                out.push('\n');
            }
            InteractionEventKind::Click(click) => {
                let button = match click.button {
                    PointerButton::Left => "Clic izquierdo",
                    PointerButton::Right => "Clic derecho",
                };
                let _ = writeln!(out, "### `{time}` · {button}");
                out.push('\n');
                let _ = writeln!(
                    out,
                    "- **Posición relativa:** `x={}, y={}` de `{}×{}` px",
                    click.x, click.y, click.target_width, click.target_height
                );
                let hit = match click.hit {
                    ClickHit::Target => "objetivo",
                    ClickHit::Child => "hijo del objetivo",
                };
                let _ = writeln!(out, "- **Zona:** {hit}");
                let before = match &click.before_screenshot_id {
                    Some(id) => format!("`{id}`"),
                    None => "no disponible".to_owned(),
                };
                let _ = writeln!(out, "- **Captura previa:** {before}");
                let after = match click.after_capture.status {
                    AfterCaptureStatus::Linked => {
                        let id_text = click
                            .after_capture
                            .screenshot_id
                            .as_ref()
                            .map(|id| format!("`{id}`"))
                            .unwrap_or_else(|| "no disponible".to_owned());
                        let captured_at = click
                            .after_capture
                            .captured_at_ms
                            .map(format_offset)
                            .unwrap_or_else(|| "—".to_owned());
                        format!("{id_text} en `{captured_at}`")
                    }
                    status => format!("no vinculada (`{}`)", status.as_str()),
                };
                let _ = writeln!(out, "- **Captura posterior:** {after}");
                out.push('\n');
            }
        }
    }
    out
}

fn application_line(session: &InteractionSession) -> String {
    let application = &session.application;
    let mut line = escape_inline(&application.name);
    if let Some(version) = &application.version {
        let _ = write!(line, " {}", escape_inline(version));
    }
    if let Some(executable) = &application.executable {
        let _ = write!(line, " · ejecutable `{executable}`");
    }
    line
}

fn environment_line(session: &InteractionSession) -> String {
    let environment = &session.environment;
    let mut line = escape_inline(&environment.os_version);
    if let Some(build) = &environment.os_build {
        let _ = write!(line, " · build «{}»", escape_inline(build));
    }
    if let Some(locale) = &environment.locale {
        let _ = write!(line, " · locale «{}»", escape_inline(locale));
    }
    if let Some(scale) = environment.display_scale_percent {
        let _ = write!(line, " · escala `{scale} %`");
    }
    line
}

fn policy_line(session: &InteractionSession) -> String {
    let policy = &session.capture_policy;
    format!(
        "nivel mínimo de log `{}` · máximo UIA `{}` nodos · secretos redactados: sí",
        policy.minimum_log_level.as_str(),
        policy.max_uia_nodes
    )
}

fn format_offset(at_ms: u64) -> String {
    let total_seconds = at_ms / 1_000;
    let millis = at_ms % 1_000;
    let seconds = total_seconds % 60;
    let minutes = (total_seconds / 60) % 60;
    let hours = total_seconds / 3_600;
    format!("{hours:02}:{minutes:02}:{seconds:02}.{millis:03}")
}

fn marker_kind_label_es(kind: crate::model::MarkerKind) -> &'static str {
    use crate::model::MarkerKind;
    match kind {
        MarkerKind::Start => "inicio",
        MarkerKind::Step => "paso",
        MarkerKind::Checkpoint => "punto de control",
        MarkerKind::Anomaly => "anomalía",
        MarkerKind::End => "fin",
    }
}

fn escape_inline(input: &str) -> String {
    let mut out = String::with_capacity(input.len() + 8);
    for ch in input.chars() {
        match ch {
            '\\' | '`' | '*' | '_' | '{' | '}' | '[' | ']' | '<' | '>' | '#' | '+' | '-' | '.'
            | '!' | '|' | '~' | '&' => {
                out.push('\\');
                out.push(ch);
            }
            '\r' | '\n' | '\t' => out.push(' '),
            c if c.is_control() => {}
            c => out.push(c),
        }
    }
    out
}
