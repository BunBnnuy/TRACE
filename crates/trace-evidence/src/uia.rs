//! Contrato de evidencia v0.3: sesiones manuales con observaciones UIA.
//!
//! Esta extensión es aditiva: no modifica los contratos v0.1 ni v0.2. Una
//! sesión v0.3 solo representa clics izquierdo/derecho con coordenadas
//! relativas y una observación UIA por clic, asociada mediante referencias de
//! evento estables. Cada observación identifica como máximo un control del
//! proceso/ventana objetivo con AutomationId, tipo, nombre seguro opcional,
//! estado y rectángulo relativo al objetivo.
//!
//! La política fija exige opt-in, limita la consulta al HWND/PID objetivo y
//! excluye valores, texto sensible, contraseñas y nombres de campos editables.
//! No existe ningún campo para valores, teclado, texto libre del usuario,
//! portapapeles, recorrido del puntero ni coordenadas absolutas de pantalla.

use std::collections::{HashMap, HashSet};
use std::fmt::Write as _;

use serde::{Deserialize, Serialize};

use crate::error::ContractError;
use crate::interaction::{
    AfterCaptureInfo, AfterCaptureStatus, ClickHit, InteractionPolicy, PointerButton,
};
use crate::model::{
    CapturePolicy, MarkerEvent, Screenshot, ScreenshotEvent, TargetApplication, UiaState,
    WindowsEnvironment, MAX_EVENTS, MAX_FIELD_CHARS, MAX_IMAGE_DIMENSION, MAX_LABEL_CHARS,
    MAX_SCREENSHOTS, MAX_TITLE_CHARS, MAX_UIA_EXTENT,
};
use crate::redact::{filter_text, has_sensitive_content};
use crate::types::{Identifier, Timestamp};

/// Versión del contrato de interacciones con UIA soportada por este módulo.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum UiaContractVersion {
    /// Contrato de interacciones con UIA v0.3.
    #[default]
    #[serde(rename = "0.3")]
    V0_3,
}

impl UiaContractVersion {
    /// Versión actual del contrato de interacciones con UIA.
    pub const CURRENT: Self = Self::V0_3;
    /// Representación canónica en JSON y Markdown.
    pub const AS_STR: &'static str = "0.3";
}

impl std::fmt::Display for UiaContractVersion {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(Self::AS_STR)
    }
}

/// Ámbito permitido para las consultas UIA.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum UiaTargetScope {
    /// Solo la ventana objetivo seleccionada y su proceso.
    TargetWindowAndPid,
}

/// Política fija y comprobable de la captura UIA opt-in.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct UiaPolicy {
    /// La captura UIA debe haberse activado explícitamente.
    pub opt_in: bool,
    /// Ámbito de la consulta UIA; solo la ventana y el proceso objetivo.
    pub target_scope: UiaTargetScope,
    /// Debe ser `false`: nunca se leen ni persisten valores de controles.
    pub collects_values: bool,
    /// Debe ser `false`: no se observa ni persiste teclado.
    pub collects_keyboard: bool,
    /// Debe ser `false`: no se persiste texto introducido o mostrado.
    pub collects_text: bool,
    /// Debe ser `false`: no se observa ni persiste el portapapeles.
    pub collects_clipboard: bool,
    /// Debe ser `false`: no se persiste el recorrido del puntero.
    pub collects_pointer_path: bool,
    /// Debe ser `true`: el texto sensible se excluye en origen.
    pub excludes_sensitive_text: bool,
    /// Debe ser `true`: los campos de contraseña se excluyen.
    pub excludes_passwords: bool,
    /// Debe ser `true`: se excluyen los nombres de campos editables.
    pub excludes_editable_field_names: bool,
}

impl Default for UiaPolicy {
    fn default() -> Self {
        Self {
            opt_in: true,
            target_scope: UiaTargetScope::TargetWindowAndPid,
            collects_values: false,
            collects_keyboard: false,
            collects_text: false,
            collects_clipboard: false,
            collects_pointer_path: false,
            excludes_sensitive_text: true,
            excludes_passwords: true,
            excludes_editable_field_names: true,
        }
    }
}

/// Estado de la observación UIA asociada a un clic.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum UiaCaptureStatus {
    /// Se identificó el control objetivo y se guardó su metadato seguro.
    Captured,
    /// La consulta UIA agotó el tiempo de espera y se degradó explícitamente.
    Timeout,
    /// UI Automation o COM no está disponible; la observación se degradó.
    Unsupported,
    /// El objetivo cambió, se cerró o el control no pertenece al HWND/PID.
    TargetChanged,
    /// El proveedor UIA falló o devolvió propiedades/geometría inválidas.
    ProviderError,
    /// La cola acotada de consultas estaba llena; no se bloqueó el hook.
    QueueFull,
    /// La sesión se detuvo antes de completar la consulta.
    Stopped,
}

impl UiaCaptureStatus {
    /// Nombre canónico en JSON y Markdown.
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Captured => "captured",
            Self::Timeout => "timeout",
            Self::Unsupported => "unsupported",
            Self::TargetChanged => "target_changed",
            Self::ProviderError => "provider_error",
            Self::QueueFull => "queue_full",
            Self::Stopped => "stopped",
        }
    }
}

/// Motivo por el que un nombre de control no se incluye en la evidencia.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum UiaNameOmission {
    /// El control es un campo de contraseña.
    PasswordField,
    /// El control es un campo editable; su nombre puede contener datos.
    EditableField,
    /// El nombre contenía texto potencialmente sensible.
    SensitiveText,
    /// El control expone contenido de texto en lugar de una etiqueta.
    ContentText,
    /// El tipo de control no tiene un nombre de etiqueta seguro.
    NonLabelControl,
}

impl UiaNameOmission {
    /// Nombre canónico en JSON y Markdown.
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::PasswordField => "password_field",
            Self::EditableField => "editable_field",
            Self::SensitiveText => "sensitive_text",
            Self::ContentText => "content_text",
            Self::NonLabelControl => "non_label_control",
        }
    }
}

/// Rectángulo de un control relativo al rectángulo visible del objetivo.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct UiaControlRect {
    /// Coordenada X relativa al borde izquierdo visible del objetivo.
    pub x: u32,
    /// Coordenada Y relativa al borde superior visible del objetivo.
    pub y: u32,
    /// Ancho visible recortado al objetivo.
    pub width: u32,
    /// Alto visible recortado al objetivo.
    pub height: u32,
}

/// Metadato seguro del control UIA identificado al clic.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct UiaControl {
    /// AutomationId filtrado; nunca es el valor del control.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub automation_id: Option<String>,
    /// Tipo de control UIA canónico, por ejemplo `Button` o `Edit`.
    pub control_type: String,
    /// Nombre accesible seguro; ausente si la política lo excluye.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    /// Motivo explícito de omisión cuando no se incluye el nombre.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub name_omitted: Option<UiaNameOmission>,
    /// Indicadores de estado leídos sin consultar valores.
    pub state: UiaState,
    /// Rectángulo visible relativo al objetivo.
    pub rect: UiaControlRect,
}

/// Observación UIA asociada a un clic concreto.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct UiaObservationEvent {
    /// `event_id` del evento `click` al que pertenece la observación.
    pub click_event_id: Identifier,
    /// Estado de la observación; si no es `captured`, el control debe faltar.
    pub status: UiaCaptureStatus,
    /// Control identificado; solo presente cuando `status` es `captured`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub control: Option<UiaControl>,
}

/// Clic observado con referencia a su observación UIA.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct UiaClickEvent {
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
    /// `event_id` de la observación UIA asociada; obligatorio en v0.3.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub uia_observation_id: Option<Identifier>,
}

/// Evento de la línea temporal v0.3.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum UiaEventKind {
    /// Marcador de inicio, pausa, reanudación o fin.
    Marker(MarkerEvent),
    /// Captura PNG referenciada del catálogo.
    Screenshot(ScreenshotEvent),
    /// Clic izquierdo o derecho con coordenadas relativas.
    Click(UiaClickEvent),
    /// Observación UIA asociada a un clic.
    UiaObservation(UiaObservationEvent),
}

/// Evento temporal v0.3 con identificador estable y offset monotónico.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct UiaTimelineEvent {
    /// Identificador único del evento dentro de la sesión.
    pub event_id: Identifier,
    /// Milisegundos monotónicos desde el inicio de la sesión.
    pub at_ms: u64,
    /// Carga útil tipada del evento.
    pub event: UiaEventKind,
}

/// Sesión manual opt-in con observaciones UIA asociadas por evento.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct UiaInteractionSession {
    /// Versión del contrato; debe ser `0.3`.
    pub contract_version: UiaContractVersion,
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
    /// Política fija y opt-in de la observación UIA.
    pub uia_policy: UiaPolicy,
    /// Catálogo de capturas PNG referenciadas por ruta relativa.
    pub screenshots: Vec<Screenshot>,
    /// Eventos ordenados de forma no decreciente por `at_ms`.
    pub events: Vec<UiaTimelineEvent>,
}

impl UiaInteractionSession {
    /// Valida todas las invariantes del contrato v0.3.
    pub fn validate(&self) -> Result<(), ContractError> {
        validate_text("session.title", &self.title, MAX_TITLE_CHARS, false)?;
        validate_environment(&self.environment)?;
        validate_application(&self.application)?;
        validate_capture_policy(&self.capture_policy)?;
        validate_interaction_policy(&self.interaction_policy)?;
        validate_uia_policy(&self.uia_policy)?;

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

        let mut event_ids: HashSet<&str> = HashSet::with_capacity(self.events.len());
        let mut previous_ms: Option<u64> = None;
        let mut screenshot_event_times: HashMap<&str, u64> =
            HashMap::with_capacity(self.events.len());
        for (index, timeline_event) in self.events.iter().enumerate() {
            if !event_ids.insert(timeline_event.event_id.as_str()) {
                return Err(ContractError::InvalidInteraction {
                    field: "event.event_id",
                    reason: "identificador de evento duplicado",
                });
            }
            if let Some(previous) = previous_ms {
                if timeline_event.at_ms < previous {
                    return Err(ContractError::EventsOutOfOrder { index });
                }
            }
            previous_ms = Some(timeline_event.at_ms);

            match &timeline_event.event {
                UiaEventKind::Marker(marker) => {
                    validate_text("marker.label", &marker.label, MAX_LABEL_CHARS, false)?;
                }
                UiaEventKind::Screenshot(screenshot) => {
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
                UiaEventKind::Click(click) => validate_click_coordinates(click)?,
                UiaEventKind::UiaObservation(observation) => {
                    validate_observation_shape(observation)?;
                }
            }
        }

        let screenshots_by_id: HashMap<&str, &Screenshot> = self
            .screenshots
            .iter()
            .map(|screenshot| (screenshot.id.as_str(), screenshot))
            .collect();
        let events_by_id: HashMap<&str, (usize, &UiaTimelineEvent)> = self
            .events
            .iter()
            .enumerate()
            .map(|(index, event)| (event.event_id.as_str(), (index, event)))
            .collect();

        for (index, timeline_event) in self.events.iter().enumerate() {
            match &timeline_event.event {
                UiaEventKind::Click(click) => {
                    validate_click_capture_links(
                        timeline_event.at_ms,
                        click,
                        &screenshot_ids,
                        &screenshot_event_times,
                        &screenshots_by_id,
                    )?;
                }
                UiaEventKind::UiaObservation(observation) => {
                    let Some((click_index, click_event)) =
                        events_by_id.get(observation.click_event_id.as_str())
                    else {
                        return Err(ContractError::InvalidInteraction {
                            field: "uia_observation.click_event_id",
                            reason: "referencia a un evento de clic inexistente",
                        });
                    };
                    let UiaEventKind::Click(click) = &click_event.event else {
                        return Err(ContractError::InvalidInteraction {
                            field: "uia_observation.click_event_id",
                            reason: "la observación debe referenciar un evento de clic",
                        });
                    };
                    if *click_index >= index {
                        return Err(ContractError::InvalidInteraction {
                            field: "uia_observation.click_event_id",
                            reason: "el clic referenciado debe ser anterior a la observación",
                        });
                    }
                    if timeline_event.at_ms < click_event.at_ms {
                        return Err(ContractError::InvalidInteraction {
                            field: "uia_observation.at_ms",
                            reason: "la observación debe ser simultánea o posterior al clic",
                        });
                    }
                    if click.uia_observation_id.as_ref() != Some(&timeline_event.event_id) {
                        return Err(ContractError::InvalidInteraction {
                            field: "click.uia_observation_id",
                            reason: "el clic debe referenciar la observación UIA recíproca",
                        });
                    }
                    match (observation.status, &observation.control) {
                        (UiaCaptureStatus::Captured, Some(control)) => {
                            validate_control_geometry(
                                control,
                                timeline_event.at_ms,
                                click.target_width,
                                click.target_height,
                            )?;
                        }
                        (UiaCaptureStatus::Captured, None) => {
                            return Err(ContractError::InvalidInteraction {
                                field: "uia_observation.control",
                                reason: "una observación capturada requiere control",
                            });
                        }
                        (_, Some(_)) => {
                            return Err(ContractError::InvalidInteraction {
                                field: "uia_observation.control",
                                reason: "una observación degradada no puede incluir control",
                            });
                        }
                        (_, None) => {}
                    }
                }
                UiaEventKind::Marker(_) | UiaEventKind::Screenshot(_) => {}
            }
        }
        Ok(())
    }

    /// Devuelve una copia con textos libres filtrados y nombres UIA seguros.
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
            match &mut timeline_event.event {
                UiaEventKind::Marker(marker) => {
                    marker.label = filter_text(&marker.label, MAX_LABEL_CHARS);
                }
                UiaEventKind::UiaObservation(observation) => {
                    if let Some(control) = &mut observation.control {
                        if let Some(automation_id) = &control.automation_id {
                            if has_sensitive_content(automation_id) {
                                control.automation_id = None;
                            } else {
                                control.automation_id =
                                    Some(filter_text(automation_id, MAX_FIELD_CHARS));
                            }
                        }
                        if let Some(name) = &control.name {
                            let omission =
                                if control.name_omitted == Some(UiaNameOmission::PasswordField) {
                                    Some(UiaNameOmission::PasswordField)
                                } else if is_editable_control_type(&control.control_type) {
                                    Some(UiaNameOmission::EditableField)
                                } else if has_sensitive_content(name) || is_sensitive_name(name) {
                                    Some(UiaNameOmission::SensitiveText)
                                } else {
                                    None
                                };
                            if let Some(reason) = omission {
                                control.name = None;
                                control.name_omitted = Some(reason);
                            } else {
                                control.name = Some(filter_text(name, MAX_LABEL_CHARS));
                            }
                        }
                    }
                }
                UiaEventKind::Screenshot(_) | UiaEventKind::Click(_) => {}
            }
        }
        clean
    }

    /// Valida y exporta la sesión como JSON pretty con salto de línea final.
    pub fn to_json(&self) -> Result<String, ContractError> {
        export_uia_json(self)
    }

    /// Valida y exporta la sesión como Markdown con salto de línea final.
    pub fn to_markdown(&self) -> Result<String, ContractError> {
        export_uia_markdown(self)
    }
}

/// Valida y exporta una sesión v0.3 como JSON pretty determinista.
pub fn export_uia_json(session: &UiaInteractionSession) -> Result<String, ContractError> {
    session.validate()?;
    let mut output = serde_json::to_string_pretty(session)
        .map_err(|error| ContractError::Serialization(error.to_string()))?;
    output.push('\n');
    Ok(output)
}

/// Valida y exporta una sesión v0.3 como Markdown determinista.
pub fn export_uia_markdown(session: &UiaInteractionSession) -> Result<String, ContractError> {
    session.validate()?;
    Ok(render_markdown(session))
}

/// Indica si el tipo canónico corresponde a un campo editable cuyo nombre se omite.
pub fn is_editable_control_type(control_type: &str) -> bool {
    matches!(control_type, "Edit" | "Document" | "ComboBox" | "Spinner")
}

/// Comprueba si un tipo de control UIA pertenece a la lista blanca del contrato.
pub fn is_supported_control_type(control_type: &str) -> bool {
    SUPPORTED_CONTROL_TYPES.contains(&control_type)
}

const SUPPORTED_CONTROL_TYPES: &[&str] = &[
    "Button",
    "Calendar",
    "CheckBox",
    "ComboBox",
    "Edit",
    "Hyperlink",
    "Image",
    "ListItem",
    "List",
    "Menu",
    "MenuBar",
    "MenuItem",
    "ProgressBar",
    "RadioButton",
    "ScrollBar",
    "Slider",
    "Spinner",
    "StatusBar",
    "Tab",
    "TabItem",
    "Text",
    "ToolBar",
    "ToolTip",
    "Tree",
    "TreeItem",
    "Custom",
    "Group",
    "Thumb",
    "DataGrid",
    "DataItem",
    "Document",
    "SplitButton",
    "Window",
    "Pane",
    "Header",
    "HeaderItem",
    "Table",
    "TitleBar",
    "Separator",
    "SemanticZoom",
    "AppBar",
];

fn validate_uia_policy(policy: &UiaPolicy) -> Result<(), ContractError> {
    if !policy.opt_in {
        return Err(ContractError::InvalidInteraction {
            field: "uia_policy.opt_in",
            reason: "la observación UIA requiere opt-in explícito",
        });
    }
    if policy.target_scope != UiaTargetScope::TargetWindowAndPid {
        return Err(ContractError::InvalidInteraction {
            field: "uia_policy.target_scope",
            reason: "solo se admite la ventana y el proceso objetivo",
        });
    }
    if policy.collects_values
        || policy.collects_keyboard
        || policy.collects_text
        || policy.collects_clipboard
        || policy.collects_pointer_path
    {
        return Err(ContractError::InvalidInteraction {
            field: "uia_policy",
            reason: "no se admiten valores, teclado, texto, portapapeles ni recorrido del puntero",
        });
    }
    if !policy.excludes_sensitive_text
        || !policy.excludes_passwords
        || !policy.excludes_editable_field_names
    {
        return Err(ContractError::InvalidInteraction {
            field: "uia_policy",
            reason: "la política debe excluir texto sensible, contraseñas y campos editables",
        });
    }
    Ok(())
}

fn validate_observation_shape(observation: &UiaObservationEvent) -> Result<(), ContractError> {
    match (observation.status, &observation.control) {
        (UiaCaptureStatus::Captured, Some(control)) => validate_control(control),
        (UiaCaptureStatus::Captured, None) => Err(ContractError::InvalidInteraction {
            field: "uia_observation.control",
            reason: "una observación capturada requiere control",
        }),
        (_, Some(_)) => Err(ContractError::InvalidInteraction {
            field: "uia_observation.control",
            reason: "una observación degradada no puede incluir control",
        }),
        (_, None) => Ok(()),
    }
}

fn validate_control(control: &UiaControl) -> Result<(), ContractError> {
    if !is_supported_control_type(&control.control_type) {
        return Err(ContractError::InvalidInteraction {
            field: "uia.control.control_type",
            reason: "tipo de control UIA no admitido",
        });
    }
    validate_optional_text(
        "uia.control.automation_id",
        control.automation_id.as_deref(),
        MAX_FIELD_CHARS,
        false,
    )?;
    if let Some(name) = &control.name {
        validate_text("uia.control.name", name, MAX_LABEL_CHARS, false)?;
        if control.name_omitted.is_some() {
            return Err(ContractError::InvalidInteraction {
                field: "uia.control.name",
                reason: "un nombre incluido no puede declararse omitido",
            });
        }
        if is_editable_control_type(&control.control_type) {
            return Err(ContractError::InvalidInteraction {
                field: "uia.control.name",
                reason: "los campos editables no pueden incluir nombre",
            });
        }
        if is_sensitive_name(name) {
            return Err(ContractError::InvalidInteraction {
                field: "uia.control.name",
                reason: "el nombre del control parece texto sensible",
            });
        }
    }
    let rect = control.rect;
    if rect.width == 0
        || rect.height == 0
        || rect.width > MAX_UIA_EXTENT
        || rect.height > MAX_UIA_EXTENT
        || rect.x > MAX_UIA_EXTENT
        || rect.y > MAX_UIA_EXTENT
    {
        return Err(ContractError::InvalidInteraction {
            field: "uia.control.rect",
            reason: "rectángulo UIA fuera de rango",
        });
    }
    Ok(())
}

fn validate_control_geometry(
    control: &UiaControl,
    _event_at_ms: u64,
    target_width: u32,
    target_height: u32,
) -> Result<(), ContractError> {
    validate_control(control)?;
    let rect = control.rect;
    let Some(right) = rect.x.checked_add(rect.width) else {
        return Err(ContractError::InvalidInteraction {
            field: "uia.control.rect",
            reason: "rectángulo UIA desbordado",
        });
    };
    let Some(bottom) = rect.y.checked_add(rect.height) else {
        return Err(ContractError::InvalidInteraction {
            field: "uia.control.rect",
            reason: "rectángulo UIA desbordado",
        });
    };
    if right > target_width || bottom > target_height {
        return Err(ContractError::InvalidInteraction {
            field: "uia.control.rect",
            reason: "el rectángulo UIA debe quedar dentro del objetivo del clic",
        });
    }
    Ok(())
}

fn validate_click_coordinates(click: &UiaClickEvent) -> Result<(), ContractError> {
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
    if click.uia_observation_id.is_none() {
        return Err(ContractError::InvalidInteraction {
            field: "click.uia_observation_id",
            reason: "una sesión v0.3 requiere observación UIA referenciada",
        });
    }
    Ok(())
}

fn validate_click_capture_links(
    click_at_ms: u64,
    click: &UiaClickEvent,
    screenshot_ids: &HashSet<&str>,
    screenshot_event_times: &HashMap<&str, u64>,
    screenshots_by_id: &HashMap<&str, &Screenshot>,
) -> Result<(), ContractError> {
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
        if *captured_at > click_at_ms {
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
            if *event_time != captured_at_ms || captured_at_ms <= click_at_ms {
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
                            reason: "las dimensiones posteriores deben coincidir con el clic",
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
                    reason:
                        "una captura no vinculada no debe declarar screenshot_id ni captured_at_ms",
                });
            }
        }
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

fn validate_capture_policy(policy: &CapturePolicy) -> Result<(), ContractError> {
    if !policy.redact_secrets {
        return Err(ContractError::InvalidPolicy {
            reason: "redact_secrets debe ser true",
        });
    }
    if policy.max_uia_nodes == 0 || policy.max_uia_nodes > crate::model::MAX_UIA_NODES as u32 {
        return Err(ContractError::InvalidPolicy {
            reason: "max_uia_nodes debe estar entre 1 y 500",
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

fn is_sensitive_name(value: &str) -> bool {
    if has_sensitive_content(value) || value.contains('@') {
        return true;
    }
    let lower = value.to_lowercase();
    for word in lower.split(|ch: char| !ch.is_alphanumeric()) {
        if matches!(
            word,
            "password"
                | "passwd"
                | "pwd"
                | "passcode"
                | "secret"
                | "secreto"
                | "token"
                | "credencial"
                | "credenciales"
                | "credential"
                | "credentials"
                | "contraseña"
                | "contrasena"
                | "cookie"
                | "bearer"
                | "cvv"
                | "otp"
                | "pin"
        ) {
            return true;
        }
    }
    let mut digit_run = 0usize;
    for ch in value.chars() {
        if ch.is_ascii_digit() {
            digit_run += 1;
            if digit_run >= 8 {
                return true;
            }
        } else {
            digit_run = 0;
        }
    }
    false
}

fn render_markdown(session: &UiaInteractionSession) -> String {
    let mut out = String::new();
    let _ = writeln!(
        out,
        "# TRACE · Sesión manual con UIA `{}`",
        session.session_id
    );
    out.push('\n');
    let _ = writeln!(out, "## Resumen");
    out.push('\n');
    let _ = writeln!(out, "**Título:** {}", escape_inline(&session.title));
    out.push('\n');
    let _ = writeln!(out, "- **Contrato:** `{}`", UiaContractVersion::AS_STR);
    let _ = writeln!(out, "- **Capturada (UTC):** `{}`", session.captured_at);
    let _ = writeln!(out, "- **Aplicación:** {}", application_line(session));
    let _ = writeln!(out, "- **Entorno Windows:** {}", environment_line(session));
    let _ = writeln!(out, "- **Política de captura:** {}", policy_line(session));
    let _ = writeln!(
        out,
        "- **Alcance:** solo clics izquierdo y derecho sobre el objetivo o sus hijos; coordenadas relativas al objetivo; sin teclado, texto, portapapeles ni recorrido del puntero."
    );
    let _ = writeln!(
        out,
        "- **UI Automation:** opt-in · ámbito ventana/PID objetivo · sin valores, texto sensible, contraseñas ni nombres de campos editables."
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
            UiaEventKind::Marker(marker) => {
                let _ = writeln!(
                    out,
                    "### `{time}` · Marcador · {} (`{}`)",
                    marker_kind_label_es(marker.kind),
                    timeline_event.event_id
                );
                out.push('\n');
                let _ = writeln!(out, "{}", escape_inline(&marker.label));
                out.push('\n');
            }
            UiaEventKind::Screenshot(event) => {
                let _ = writeln!(
                    out,
                    "### `{time}` · Captura `{}` (`{}`)",
                    event.screenshot_id, timeline_event.event_id
                );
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
            UiaEventKind::Click(click) => {
                let button = match click.button {
                    PointerButton::Left => "Clic izquierdo",
                    PointerButton::Right => "Clic derecho",
                };
                let _ = writeln!(
                    out,
                    "### `{time}` · {button} (`{}`)",
                    timeline_event.event_id
                );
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
                if let Some(observation_id) = &click.uia_observation_id {
                    let _ = writeln!(out, "- **Observación UIA:** `{observation_id}`");
                }
                out.push('\n');
            }
            UiaEventKind::UiaObservation(observation) => {
                let _ = writeln!(
                    out,
                    "### `{time}` · Observación UIA (`{}`) · clic `{}`",
                    timeline_event.event_id, observation.click_event_id
                );
                out.push('\n');
                match (observation.status, &observation.control) {
                    (UiaCaptureStatus::Captured, Some(control)) => {
                        let _ = writeln!(out, "- **Estado UIA:** capturado");
                        let _ = writeln!(
                            out,
                            "- **Control:** `{}` · AutomationId {}",
                            control.control_type,
                            match &control.automation_id {
                                Some(id) => format!("`{}`", escape_inline(id)),
                                None => "no disponible".to_owned(),
                            }
                        );
                        let name_line = match &control.name {
                            Some(name) => format!("«{}»", escape_inline(name)),
                            None => match control.name_omitted {
                                Some(reason) => {
                                    format!("omitido (`{}`)", reason.as_str())
                                }
                                None => "no disponible".to_owned(),
                            },
                        };
                        let _ = writeln!(out, "- **Nombre seguro:** {name_line}");
                        let _ = writeln!(
                            out,
                            "- **Estado del control:** {}",
                            state_line(&control.state)
                        );
                        let _ = writeln!(
                            out,
                            "- **Rectángulo relativo:** `x={}, y={}, {}×{}` px",
                            control.rect.x, control.rect.y, control.rect.width, control.rect.height
                        );
                    }
                    (status, _) => {
                        let _ = writeln!(
                            out,
                            "- **Estado UIA:** no disponible (`{}`)",
                            status.as_str()
                        );
                    }
                }
                out.push('\n');
            }
        }
    }
    out
}

fn state_line(state: &UiaState) -> String {
    let mut parts = vec![if state.enabled {
        "habilitado".to_owned()
    } else {
        "deshabilitado".to_owned()
    }];
    if state.focused {
        parts.push("con foco".to_owned());
    }
    if state.selected {
        parts.push("seleccionado".to_owned());
    }
    if let Some(checked) = state.checked {
        parts.push(if checked {
            "marcado".to_owned()
        } else {
            "sin marcar".to_owned()
        });
    }
    if let Some(expanded) = state.expanded {
        parts.push(if expanded {
            "expandido".to_owned()
        } else {
            "colapsado".to_owned()
        });
    }
    if state.offscreen {
        parts.push("fuera de pantalla".to_owned());
    }
    if state.read_only {
        parts.push("solo lectura".to_owned());
    }
    parts.join(", ")
}

fn application_line(session: &UiaInteractionSession) -> String {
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

fn environment_line(session: &UiaInteractionSession) -> String {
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

fn policy_line(session: &UiaInteractionSession) -> String {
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
