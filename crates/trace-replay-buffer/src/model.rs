//! Configuración, estado, objetivos, peticiones, entradas y recibos públicos.

use serde::{Deserialize, Serialize};
use trace_evidence::interaction::{ClickHit, PointerButton};
use trace_evidence::uia::{UiaCaptureStatus, UiaControl};
use trace_evidence::{Identifier, TargetApplication, Timestamp, WindowsEnvironment};

use crate::error::ReplayError;
use crate::limits::{
    DEFAULT_DURATION_MS, DEFAULT_MAX_BYTES, DEFAULT_MAX_EVENTS, DEFAULT_MAX_POST_CONTEXT_MS,
    DEFAULT_MAX_SCREENSHOTS, DEFAULT_MAX_SCREENSHOT_BYTES, MAX_CAPTURE_EVENTS, MAX_DURATION_MS,
    MAX_POST_CONTEXT_MS, MAX_SCREENSHOTS, MAX_SCREENSHOT_BYTES, MAX_TOTAL_BYTES,
    MIN_CAPTURE_EVENTS, MIN_DURATION_MS,
};

/// Configuración del búfer retroactivo.
///
/// Los valores por defecto son 120 s de retención, 64 MiB de PNG, 8 MiB por
/// captura, 60 capturas, 2 000 eventos internos y hasta 10 s de contexto
/// posterior. La configuración solo puede cambiarse mientras el búfer está
/// inactivo (`Disabled`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct ReplayConfig {
    /// Duración de la ventana temporal retenida en el anillo activo.
    pub duration_ms: u64,
    /// Presupuesto estricto de bytes PNG retenidos (anillo y pendiente).
    pub max_bytes: usize,
    /// Tamaño máximo de cada PNG individual.
    pub max_screenshot_bytes: usize,
    /// Número máximo de capturas PNG retenidas (anillo y pendiente).
    pub max_screenshots: usize,
    /// Número máximo de eventos internos retenidos (anillo y pendiente).
    ///
    /// Cada marcador, captura y clic cuenta uno; cada observación UIA cuenta
    /// uno adicional. Los marcadores de inicio y fin de sesión se añaden al
    /// exportar y no se descuentan de este valor.
    pub max_events: usize,
    /// Contexto posterior máximo que se puede pedir en [`MarkRequest`].
    pub max_post_context_ms: u64,
}

impl Default for ReplayConfig {
    fn default() -> Self {
        Self {
            duration_ms: DEFAULT_DURATION_MS,
            max_bytes: DEFAULT_MAX_BYTES,
            max_screenshot_bytes: DEFAULT_MAX_SCREENSHOT_BYTES,
            max_screenshots: DEFAULT_MAX_SCREENSHOTS,
            max_events: DEFAULT_MAX_EVENTS,
            max_post_context_ms: DEFAULT_MAX_POST_CONTEXT_MS,
        }
    }
}

impl ReplayConfig {
    /// Valida todos los rangos y relaciones de la configuración.
    pub fn validate(&self) -> Result<(), ReplayError> {
        if !(MIN_DURATION_MS..=MAX_DURATION_MS).contains(&self.duration_ms) {
            return Err(ReplayError::InvalidConfig {
                field: "duration_ms",
                reason: "fuera del rango permitido",
            });
        }
        if self.max_bytes == 0 || self.max_bytes > MAX_TOTAL_BYTES {
            return Err(ReplayError::InvalidConfig {
                field: "max_bytes",
                reason: "debe estar entre 1 byte y el máximo total permitido",
            });
        }
        if self.max_screenshot_bytes == 0 || self.max_screenshot_bytes > MAX_SCREENSHOT_BYTES {
            return Err(ReplayError::InvalidConfig {
                field: "max_screenshot_bytes",
                reason: "debe estar entre 1 byte y el máximo por captura permitido",
            });
        }
        if self.max_screenshot_bytes > self.max_bytes {
            return Err(ReplayError::InvalidConfig {
                field: "max_screenshot_bytes",
                reason: "no puede superar max_bytes",
            });
        }
        if self.max_screenshots == 0 || self.max_screenshots > MAX_SCREENSHOTS {
            return Err(ReplayError::InvalidConfig {
                field: "max_screenshots",
                reason: "fuera del rango permitido",
            });
        }
        if !(MIN_CAPTURE_EVENTS..=MAX_CAPTURE_EVENTS).contains(&self.max_events) {
            return Err(ReplayError::InvalidConfig {
                field: "max_events",
                reason: "fuera del rango permitido",
            });
        }
        if self.max_post_context_ms > MAX_POST_CONTEXT_MS {
            return Err(ReplayError::InvalidConfig {
                field: "max_post_context_ms",
                reason: "supera el máximo permitido",
            });
        }
        Ok(())
    }
}

/// Objetivo único al que se vincula una grabación del búfer.
///
/// `target_id` es una clave opaca y segura (por ejemplo, el identificador de
/// ventana elegido por el anfitrión). No se admiten datos de otros objetivos.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CaptureTarget {
    /// Clave opaca del objetivo; identifica la ventana o superficie observada.
    pub target_id: Identifier,
    /// Aplicación observada, con textos saneados antes de retenerse.
    pub application: TargetApplication,
    /// Entorno Windows de la captura.
    pub environment: WindowsEnvironment,
}

impl CaptureTarget {
    /// Construye un objetivo a partir de sus metadatos.
    pub fn new(
        target_id: Identifier,
        application: TargetApplication,
        environment: WindowsEnvironment,
    ) -> Self {
        Self {
            target_id,
            application,
            environment,
        }
    }
}

/// Estado del búfer retroactivo.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ReplayState {
    /// Inactivo por defecto: no retiene datos ni acepta capturas.
    Disabled,
    /// Habilitado explícitamente y grabando en el anillo activo.
    Active,
    /// Habilitado pero sin grabar; el anillo activo está vacío.
    Paused,
}

/// Petición explícita para marcar un instante y abrir una captura pendiente.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct MarkRequest {
    /// Etiqueta breve del marcador; se redacta y acota antes de retenerse.
    pub label: String,
    /// Contexto posterior opcional en milisegundos; `0` no captura contexto.
    pub post_context_ms: u64,
    /// Identificador de sesión opcional; si falta se genera uno determinista.
    pub session_id: Option<Identifier>,
}

impl MarkRequest {
    /// Crea una petición de marcador sin contexto posterior.
    pub fn new(label: impl Into<String>) -> Self {
        Self {
            label: label.into(),
            post_context_ms: 0,
            session_id: None,
        }
    }

    /// Añade contexto posterior en milisegundos.
    pub fn with_post_context_ms(mut self, post_context_ms: u64) -> Self {
        self.post_context_ms = post_context_ms;
        self
    }

    /// Fija un identificador de sesión explícito para la instantánea.
    pub fn with_session_id(mut self, session_id: Identifier) -> Self {
        self.session_id = Some(session_id);
        self
    }
}

/// Recibo devuelto al crear un marcador pendiente.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct MarkerReceipt {
    /// Identificador de la instantánea futura.
    pub snapshot_id: Identifier,
    /// Identificador de la sesión de evidencia que se generará.
    pub session_id: Identifier,
    /// Offset del marcador respecto del origen del segmento actual.
    pub marked_at_ms: u64,
    /// Contexto posterior solicitado.
    pub post_context_ms: u64,
    /// Indica si el contexto posterior sigue abierto a nuevas entradas.
    pub context_open: bool,
    /// Offset del cierre del contexto posterior, si se solicitó.
    pub deadline_at_ms: Option<u64>,
}

/// Información de solo lectura sobre la captura pendiente.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PendingMarkerInfo {
    /// Identificador de la instantánea futura.
    pub snapshot_id: Identifier,
    /// Identificador de la sesión de evidencia que se generará.
    pub session_id: Identifier,
    /// Objetivo al que está vinculada la captura pendiente.
    pub target_id: Identifier,
    /// Offset del marcador respecto del origen de su segmento.
    pub marked_at_ms: u64,
    /// Contexto posterior solicitado.
    pub post_context_ms: u64,
    /// Offset del cierre del contexto posterior, si se solicitó.
    pub deadline_at_ms: Option<u64>,
    /// Indica si todavía se admiten entradas dentro del contexto posterior.
    pub context_open: bool,
    /// Contexto posterior transcurrido o finalmente capturado.
    pub captured_post_context_ms: Option<u64>,
}

/// Estadísticas de retención actuales.
///
/// Las métricas `live_*` describen el anillo activo; `pending_*` la captura
/// marcada pendiente; `retained_*` la unión única sujeta a los límites
/// estrictos de la configuración.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct BufferStats {
    /// Estado actual.
    pub state: ReplayState,
    /// Eventos internos en el anillo activo.
    pub live_events: usize,
    /// Capturas en el anillo activo.
    pub live_screenshots: usize,
    /// Bytes PNG en el anillo activo.
    pub live_png_bytes: usize,
    /// Eventos internos en la captura pendiente.
    pub pending_events: usize,
    /// Capturas en la captura pendiente.
    pub pending_screenshots: usize,
    /// Bytes PNG en la captura pendiente.
    pub pending_png_bytes: usize,
    /// Eventos internos únicos retenidos (anillo unido a pendiente).
    pub retained_events: usize,
    /// Capturas únicas retenidas (anillo unido a pendiente).
    pub retained_screenshots: usize,
    /// Bytes PNG únicos retenidos (anillo unido a pendiente).
    pub retained_png_bytes: usize,
}

/// Token opaco que identifica una captura dentro de la época activa.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct ScreenshotToken {
    pub(crate) epoch: u64,
    pub(crate) seq: u64,
}

/// Token opaco que identifica un clic dentro de la época activa.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct ClickToken {
    pub(crate) epoch: u64,
    pub(crate) seq: u64,
}

/// Captura PNG ya codificada que se ofrece al búfer.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ScreenshotInput {
    /// Bytes PNG completos; en JSON se transportan como base64.
    #[serde(with = "crate::codec")]
    pub png: Vec<u8>,
    /// Descripción opcional de una línea.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub caption: Option<String>,
}

impl ScreenshotInput {
    /// Crea una entrada de captura con los bytes PNG indicados.
    pub fn new(png: impl Into<Vec<u8>>) -> Self {
        Self {
            png: png.into(),
            caption: None,
        }
    }

    /// Añade una descripción breve.
    pub fn with_caption(mut self, caption: impl Into<String>) -> Self {
        self.caption = Some(caption.into());
        self
    }
}

/// Clic observado que se incorpora al búfer.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ClickInput {
    /// Botón izquierdo o derecho.
    pub button: PointerButton,
    /// Coordenada X relativa al objetivo.
    pub x: u32,
    /// Coordenada Y relativa al objetivo.
    pub y: u32,
    /// Ancho visible del objetivo.
    pub target_width: u32,
    /// Alto visible del objetivo.
    pub target_height: u32,
    /// Zona objetivo o hija que recibió el clic.
    pub hit: ClickHit,
    /// Captura confirmada anterior al clic, si existe.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub before_screenshot: Option<ScreenshotToken>,
}

/// Observación UIA ofrecida para un clic.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct UiaObservationInput {
    /// Estado de la observación UIA.
    pub status: UiaCaptureStatus,
    /// Control UIA solo cuando el estado es `captured`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub control: Option<UiaControl>,
}

impl UiaObservationInput {
    /// Observación degradada sin control.
    pub fn degraded(status: UiaCaptureStatus) -> Self {
        Self {
            status,
            control: None,
        }
    }
}

/// Parámetros para habilitar explícitamente el búfer.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct EnableOptions {
    /// Objetivo único de la grabación.
    pub target: CaptureTarget,
    /// Instante UTC correspondiente al origen `at_ms = 0` del segmento.
    pub captured_at: Timestamp,
}

impl EnableOptions {
    /// Construye las opciones de habilitación.
    pub fn new(target: CaptureTarget, captured_at: Timestamp) -> Self {
        Self {
            target,
            captured_at,
        }
    }
}
