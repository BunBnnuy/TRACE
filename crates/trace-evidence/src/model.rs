//! Modelo de datos del contrato de evidencia v0.1.
//!
//! Todas las estructuras implementan `serde` y pueden validarse con
//! [`TraceSession::validate`]. Las exportaciones vuelven a validar antes de
//! emitir cualquier contenido.

use std::collections::{HashMap, HashSet};

use serde::{Deserialize, Serialize};

use crate::error::ContractError;
use crate::redact::{filter_text, has_sensitive_content};
use crate::types::{ContractVersion, Identifier, RelativePngPath, Sha256Digest, Timestamp};

/// Máximo de caracteres del título de la sesión.
pub const MAX_TITLE_CHARS: usize = 200;
/// Máximo de caracteres de campos cortos (entorno, aplicación, UIA).
pub const MAX_FIELD_CHARS: usize = 240;
/// Máximo de caracteres de etiquetas, resúmenes y descripciones de captura.
pub const MAX_LABEL_CHARS: usize = 400;
/// Máximo de caracteres de un mensaje de log filtrado.
pub const MAX_LOG_MESSAGE_CHARS: usize = 2_000;
/// Máximo de caracteres de los textos esperado, observado y notas.
pub const MAX_LONG_TEXT_CHARS: usize = 4_000;
/// Máximo de eventos en la línea temporal.
pub const MAX_EVENTS: usize = 10_000;
/// Máximo de capturas PNG referenciadas en una sesión.
pub const MAX_SCREENSHOTS: usize = 500;
/// Máximo absoluto de nodos UIA por instantánea.
pub const MAX_UIA_NODES: usize = 500;
/// Máximo de patrones UIA por nodo.
pub const MAX_PATTERNS_PER_NODE: usize = 16;
/// Lado máximo, en píxeles, de una captura PNG referenciada.
pub const MAX_IMAGE_DIMENSION: u32 = 32_768;
/// Extensión máxima de los límites de un nodo UIA.
pub const MAX_UIA_EXTENT: u32 = 100_000;
/// Valor por defecto de `CapturePolicy::max_uia_nodes`.
pub const DEFAULT_MAX_UIA_NODES: u32 = 100;

/// Sesión completa de evidencia QA para Windows.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct TraceSession {
    /// Versión del contrato; debe ser `0.1`.
    pub contract_version: ContractVersion,
    /// Identificador estable de la sesión.
    pub session_id: Identifier,
    /// Título breve de una línea.
    pub title: String,
    /// Inicio de la sesión en UTC; los eventos usan offsets relativos.
    pub captured_at: Timestamp,
    /// Contexto del sistema Windows.
    pub environment: WindowsEnvironment,
    /// Aplicación observada.
    pub application: TargetApplication,
    /// Política declarada de filtrado y redacción.
    pub capture_policy: CapturePolicy,
    /// Resultado esperado frente al observado; opcional.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub outcome: Option<ExpectedObserved>,
    /// Catálogo de capturas PNG referenciadas por ruta relativa.
    pub screenshots: Vec<Screenshot>,
    /// Eventos ordenados de forma no decreciente por `at_ms`.
    pub events: Vec<TimelineEvent>,
}

/// Contexto Windows sin nombres de usuario, host ni rutas del perfil.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct WindowsEnvironment {
    /// Edición y versión, por ejemplo `Windows 11 Pro 23H2`.
    pub os_version: String,
    /// Compilación del sistema, por ejemplo `22631.4460`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub os_build: Option<String>,
    /// Idioma/región, por ejemplo `es-ES`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub locale: Option<String>,
    /// Escala de visualización en porcentaje (25..=500).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub display_scale_percent: Option<u16>,
}

/// Aplicación de escritorio bajo prueba.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct TargetApplication {
    /// Nombre visible de la aplicación.
    pub name: String,
    /// Versión declarada por la aplicación.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub version: Option<String>,
    /// Nombre de archivo del ejecutable, sin directorios ni unidad.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub executable: Option<String>,
}

/// Política de captura aplicada a la sesión.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CapturePolicy {
    /// Solo se admiten eventos de log con nivel igual o superior.
    pub minimum_log_level: LogLevel,
    /// Máximo de nodos por instantánea UIA (1..=500).
    pub max_uia_nodes: u32,
    /// Debe ser `true`; el contrato no admite capturar secretos sin redactar.
    pub redact_secrets: bool,
}

impl Default for CapturePolicy {
    fn default() -> Self {
        Self {
            minimum_log_level: LogLevel::Info,
            max_uia_nodes: DEFAULT_MAX_UIA_NODES,
            redact_secrets: true,
        }
    }
}

/// Nivel de un log filtrado, ordenado de menor a mayor severidad.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum LogLevel {
    /// Depuración.
    Debug,
    /// Informativo.
    Info,
    /// Advertencia.
    Warning,
    /// Error.
    Error,
}

impl LogLevel {
    /// Nombre canónico en JSON y Markdown.
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Debug => "debug",
            Self::Info => "info",
            Self::Warning => "warning",
            Self::Error => "error",
        }
    }
}

/// Referencia a una captura PNG incluida en el bundle de evidencia.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Screenshot {
    /// Identificador único de la captura dentro de la sesión.
    pub id: Identifier,
    /// Ruta relativa a la raíz del bundle, con extensión `.png`.
    pub path: RelativePngPath,
    /// Descripción breve de una línea.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub caption: Option<String>,
    /// Ancho en píxeles; debe aparecer junto con `height`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub width: Option<u32>,
    /// Alto en píxeles; debe aparecer junto con `width`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub height: Option<u32>,
    /// SHA-256 opcional de los bytes exactos del PNG.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sha256: Option<Sha256Digest>,
}

/// Evento ubicado en la línea temporal mediante un offset relativo.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct TimelineEvent {
    /// Milisegundos desde el inicio de la sesión; no es un reloj de pared.
    pub at_ms: u64,
    /// Carga útil tipada del evento.
    pub event: EventKind,
}

/// Carga útil de un evento temporal.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum EventKind {
    /// Marcador narrativo o hito de reproducción.
    Marker(MarkerEvent),
    /// Acción realizada por QA, descrita sin volcar entradas crudas.
    Action(ActionEvent),
    /// Referencia a una captura PNG del catálogo `screenshots`.
    Screenshot(ScreenshotEvent),
    /// Instantánea filtrada del árbol de UI Automation.
    Uia(UiaEvent),
    /// Línea de log ya filtrada y redactada.
    Log(LogEvent),
}

/// Tipos de marcador de reproducción.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MarkerKind {
    /// Inicio de la reproducción.
    Start,
    /// Paso reproducible.
    Step,
    /// Punto de control.
    Checkpoint,
    /// Anomalía observada.
    Anomaly,
    /// Fin de la reproducción.
    End,
}

impl MarkerKind {
    /// Nombre canónico en JSON y Markdown.
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Start => "start",
            Self::Step => "step",
            Self::Checkpoint => "checkpoint",
            Self::Anomaly => "anomaly",
            Self::End => "end",
        }
    }
}

/// Marcador narrativo en la línea temporal.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct MarkerEvent {
    /// Clase de marcador.
    pub kind: MarkerKind,
    /// Texto breve de una línea.
    pub label: String,
}

/// Tipos de acción QA permitidos.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ActionKind {
    /// Iniciar o abrir la aplicación.
    Launch,
    /// Enfocar una ventana.
    Focus,
    /// Clic primario.
    Click,
    /// Doble clic.
    DoubleClick,
    /// Clic secundario.
    RightClick,
    /// Escribir texto; el valor escrito no se captura.
    TypeText,
    /// Pulsar una tecla o combinación; no se capturan secretos.
    PressKey,
    /// Seleccionar un elemento.
    Select,
    /// Invocar un control.
    Invoke,
    /// Esperar un intervalo o condición.
    Wait,
    /// Acción personalizada descrita de forma segura.
    Custom,
}

impl ActionKind {
    /// Nombre canónico en JSON y Markdown.
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Launch => "launch",
            Self::Focus => "focus",
            Self::Click => "click",
            Self::DoubleClick => "double_click",
            Self::RightClick => "right_click",
            Self::TypeText => "type_text",
            Self::PressKey => "press_key",
            Self::Select => "select",
            Self::Invoke => "invoke",
            Self::Wait => "wait",
            Self::Custom => "custom",
        }
    }
}

/// Acción QA resumida sin valores de entrada crudos.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ActionEvent {
    /// Clase de acción.
    pub kind: ActionKind,
    /// Resumen de una línea, ya filtrado.
    pub summary: String,
}

/// Evento que enlaza el instante de captura con un PNG del catálogo.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ScreenshotEvent {
    /// Identificador de una entrada de `screenshots`.
    pub screenshot_id: Identifier,
}

/// Instantánea filtrada de UIA en un instante.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct UiaEvent {
    /// Título de la ventana, de una línea y sin datos sensibles.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub window_title: Option<String>,
    /// Nodo que tenía el foco, si existe en `nodes`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub focused_node_id: Option<Identifier>,
    /// Nodos UIA en orden de captura; cada `parent_id` debe existir.
    pub nodes: Vec<UiaNode>,
}

/// Rectángulo de pantalla en píxeles físicos.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct UiaRect {
    /// Coordenada X del borde izquierdo; puede ser negativa.
    pub left: i32,
    /// Coordenada Y del borde superior; puede ser negativa.
    pub top: i32,
    /// Ancho positivo.
    pub width: u32,
    /// Alto positivo.
    pub height: u32,
}

/// Estado booleano filtrado de un nodo UIA.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct UiaState {
    /// El control está habilitado.
    pub enabled: bool,
    /// El control tiene el foco.
    #[serde(default)]
    pub focused: bool,
    /// El control está seleccionado.
    #[serde(default)]
    pub selected: bool,
    /// Estado expandido/colapsado, si aplica.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub expanded: Option<bool>,
    /// Estado marcado/desmarcado, si aplica.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub checked: Option<bool>,
    /// El control está fuera de pantalla.
    #[serde(default)]
    pub offscreen: bool,
    /// El control es de solo lectura.
    #[serde(default)]
    pub read_only: bool,
}

/// Nodo UIA con lista blanca de atributos; nunca incluye `Value` ni secretos.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct UiaNode {
    /// Identificador local único dentro de la instantánea.
    pub id: Identifier,
    /// Identificador del nodo padre dentro de la misma instantánea.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub parent_id: Option<Identifier>,
    /// Tipo de control UIA, por ejemplo `Button` o `Window`.
    pub control_type: String,
    /// Nombre accesible filtrado, de una línea.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    /// AutomationId filtrado, de una línea.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub automation_id: Option<String>,
    /// Clase Win32 filtrada, de una línea.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub class_name: Option<String>,
    /// Límites en píxeles físicos.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub bounds: Option<UiaRect>,
    /// Indicadores de estado filtrados.
    pub state: UiaState,
    /// Patrones UIA disponibles, por ejemplo `Invoke`.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub patterns: Vec<String>,
}

/// Resultado de log filtrado; el offset temporal vive en el evento contenedor.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct LogEvent {
    /// Severidad del registro.
    pub level: LogLevel,
    /// Origen lógico del registro, sin rutas ni usuario.
    pub source: Identifier,
    /// Mensaje de una o varias líneas, redactado y acotado.
    pub message: String,
}

impl LogEvent {
    /// Filtra, redacta y acota un mensaje crudo antes de crear el evento.
    ///
    /// Falla si el resultado queda vacío o contiene un patrón sensible no
    /// redactado. No se debe pasar contenido que nunca debió capturarse.
    pub fn filtered(
        level: LogLevel,
        source: Identifier,
        raw_message: &str,
    ) -> Result<Self, ContractError> {
        let event = Self {
            level,
            source,
            message: filter_text(raw_message, MAX_LOG_MESSAGE_CHARS),
        };
        validate_text("log.message", &event.message, MAX_LOG_MESSAGE_CHARS, true)?;
        Ok(event)
    }
}

/// Evaluación explícita de lo esperado frente a lo observado.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ExpectedObserved {
    /// Veredicto QA.
    pub verdict: Verdict,
    /// Resultado esperado, en texto plano multilínea.
    pub expected: String,
    /// Resultado realmente observado, en texto plano multilínea.
    pub observed: String,
    /// Notas opcionales, en texto plano multilínea.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub notes: Option<String>,
}

/// Veredicto de la comparación esperado/observado.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Verdict {
    /// Comportamiento conforme.
    Pass,
    /// Diferencia reproducible.
    Fail,
    /// Reproducción bloqueada.
    Blocked,
    /// Evidencia insuficiente.
    Inconclusive,
}

impl Verdict {
    /// Nombre canónico en JSON y Markdown.
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Pass => "pass",
            Self::Fail => "fail",
            Self::Blocked => "blocked",
            Self::Inconclusive => "inconclusive",
        }
    }
}

impl TraceSession {
    /// Valida todas las invariantes del contrato v0.1.
    ///
    /// Las exportaciones llaman a este método antes de emitir contenido. Los
    /// errores no incluyen valores libres de la sesión.
    pub fn validate(&self) -> Result<(), ContractError> {
        validate_text("session.title", &self.title, MAX_TITLE_CHARS, false)?;
        validate_environment(&self.environment)?;
        validate_application(&self.application)?;
        validate_policy(&self.capture_policy)?;
        if let Some(outcome) = &self.outcome {
            validate_text(
                "outcome.expected",
                &outcome.expected,
                MAX_LONG_TEXT_CHARS,
                true,
            )?;
            validate_text(
                "outcome.observed",
                &outcome.observed,
                MAX_LONG_TEXT_CHARS,
                true,
            )?;
            validate_optional_text(
                "outcome.notes",
                outcome.notes.as_deref(),
                MAX_LONG_TEXT_CHARS,
                true,
            )?;
        }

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
        for (event_index, timeline_event) in self.events.iter().enumerate() {
            if let Some(previous) = previous_ms {
                if timeline_event.at_ms < previous {
                    return Err(ContractError::EventsOutOfOrder { index: event_index });
                }
            }
            previous_ms = Some(timeline_event.at_ms);

            match &timeline_event.event {
                EventKind::Marker(marker) => {
                    validate_text("marker.label", &marker.label, MAX_LABEL_CHARS, false)?;
                }
                EventKind::Action(action) => {
                    validate_text("action.summary", &action.summary, MAX_LABEL_CHARS, false)?;
                }
                EventKind::Screenshot(screenshot) => {
                    if !screenshot_ids.contains(screenshot.screenshot_id.as_str()) {
                        return Err(ContractError::UnknownScreenshot { event_index });
                    }
                }
                EventKind::Uia(uia) => {
                    validate_uia(event_index, uia, self.capture_policy.max_uia_nodes as usize)?;
                }
                EventKind::Log(log) => {
                    if log.level < self.capture_policy.minimum_log_level {
                        return Err(ContractError::LogBelowPolicy { event_index });
                    }
                    validate_text("log.message", &log.message, MAX_LOG_MESSAGE_CHARS, true)?;
                }
            }
        }
        Ok(())
    }

    /// Devuelve una copia con todos los textos libres redactados y acotados.
    ///
    /// No altera identificadores, rutas, tipos ni estructura. No valida por
    /// sí sola: el llamador debe invocar [`TraceSession::validate`] o una
    /// función de exportación sobre el resultado. Los campos opcionales que
    /// quedan vacíos no se convierten automáticamente en `None`.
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
                EventKind::Marker(marker) => {
                    marker.label = filter_text(&marker.label, MAX_LABEL_CHARS);
                }
                EventKind::Action(action) => {
                    action.summary = filter_text(&action.summary, MAX_LABEL_CHARS);
                }
                EventKind::Screenshot(_) => {}
                EventKind::Uia(uia) => {
                    uia.window_title = clean_optional(&uia.window_title, MAX_LABEL_CHARS);
                    for node in &mut uia.nodes {
                        node.control_type = filter_text(&node.control_type, MAX_FIELD_CHARS);
                        node.name = clean_optional(&node.name, MAX_FIELD_CHARS);
                        node.automation_id = clean_optional(&node.automation_id, MAX_FIELD_CHARS);
                        node.class_name = clean_optional(&node.class_name, MAX_FIELD_CHARS);
                        for pattern in &mut node.patterns {
                            *pattern = filter_text(pattern, MAX_FIELD_CHARS);
                        }
                    }
                }
                EventKind::Log(log) => {
                    log.message = filter_text(&log.message, MAX_LOG_MESSAGE_CHARS);
                }
            }
        }

        if let Some(outcome) = &mut clean.outcome {
            outcome.expected = filter_text(&outcome.expected, MAX_LONG_TEXT_CHARS);
            outcome.observed = filter_text(&outcome.observed, MAX_LONG_TEXT_CHARS);
            outcome.notes = clean_optional(&outcome.notes, MAX_LONG_TEXT_CHARS);
        }
        clean
    }

    /// Valida y exporta la sesión como JSON pretty con salto de línea final.
    pub fn to_json(&self) -> Result<String, ContractError> {
        crate::export::export_json(self)
    }

    /// Valida y exporta la sesión como Markdown con salto de línea final.
    pub fn to_markdown(&self) -> Result<String, ContractError> {
        crate::export::export_markdown(self)
    }
}

fn clean_optional(value: &Option<String>, max_chars: usize) -> Option<String> {
    value.as_deref().map(|text| filter_text(text, max_chars))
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
    if policy.max_uia_nodes == 0 || policy.max_uia_nodes as usize > MAX_UIA_NODES {
        return Err(ContractError::InvalidPolicy {
            reason: "max_uia_nodes debe estar entre 1 y 500",
        });
    }
    Ok(())
}

fn validate_uia(event_index: usize, uia: &UiaEvent, max_nodes: usize) -> Result<(), ContractError> {
    validate_optional_text(
        "uia.window_title",
        uia.window_title.as_deref(),
        MAX_LABEL_CHARS,
        false,
    )?;
    if uia.nodes.is_empty() {
        return Err(ContractError::EmptyUiaSnapshot { event_index });
    }
    if uia.nodes.len() > max_nodes {
        return Err(ContractError::UiaTooManyNodes {
            event_index,
            max: max_nodes,
        });
    }

    let mut by_id: HashMap<&str, usize> = HashMap::with_capacity(uia.nodes.len());
    for (node_index, node) in uia.nodes.iter().enumerate() {
        if by_id.insert(node.id.as_str(), node_index).is_some() {
            return Err(ContractError::DuplicateUiaNodeId {
                event_index,
                node_index,
            });
        }
        validate_text(
            "uia.node.control_type",
            &node.control_type,
            MAX_FIELD_CHARS,
            false,
        )?;
        validate_optional_text(
            "uia.node.name",
            node.name.as_deref(),
            MAX_FIELD_CHARS,
            false,
        )?;
        validate_optional_text(
            "uia.node.automation_id",
            node.automation_id.as_deref(),
            MAX_FIELD_CHARS,
            false,
        )?;
        validate_optional_text(
            "uia.node.class_name",
            node.class_name.as_deref(),
            MAX_FIELD_CHARS,
            false,
        )?;
        if let Some(bounds) = node.bounds {
            if bounds.width == 0
                || bounds.height == 0
                || bounds.width > MAX_UIA_EXTENT
                || bounds.height > MAX_UIA_EXTENT
            {
                return Err(ContractError::InvalidBounds {
                    event_index,
                    node_index,
                });
            }
        }
        if node.patterns.len() > MAX_PATTERNS_PER_NODE {
            return Err(ContractError::TooManyPatterns {
                event_index,
                node_index,
                max: MAX_PATTERNS_PER_NODE,
            });
        }
        for pattern in &node.patterns {
            validate_text("uia.node.pattern", pattern, MAX_FIELD_CHARS, false)?;
        }
    }

    for (node_index, node) in uia.nodes.iter().enumerate() {
        if let Some(parent_id) = &node.parent_id {
            if !by_id.contains_key(parent_id.as_str()) {
                return Err(ContractError::UnknownUiaParent {
                    event_index,
                    node_index,
                });
            }
        }
    }
    if let Some(focused_node_id) = &uia.focused_node_id {
        if !by_id.contains_key(focused_node_id.as_str()) {
            return Err(ContractError::UnknownUiaFocus { event_index });
        }
    }

    for start in 0..uia.nodes.len() {
        let mut current = Some(start);
        let mut steps = 0usize;
        while let Some(node_index) = current {
            steps += 1;
            if steps > uia.nodes.len() {
                return Err(ContractError::UiaParentCycle { event_index });
            }
            current = match &uia.nodes[node_index].parent_id {
                Some(parent_id) => Some(*by_id.get(parent_id.as_str()).ok_or(
                    ContractError::UnknownUiaParent {
                        event_index,
                        node_index,
                    },
                )?),
                None => None,
            };
        }
    }
    Ok(())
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
