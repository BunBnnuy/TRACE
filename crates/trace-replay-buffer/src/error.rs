//! Errores del búfer retroactivo.
//!
//! Todos los mensajes y códigos son estáticos: nunca incluyen etiquetas,
//! captions, nombres UIA, bytes de imágenes ni contenido de la sesión.

use std::fmt;

use trace_evidence::ContractError;

/// Error de configuración, estado, validación o exportación del búfer.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ReplayError {
    /// La configuración no cumple los rangos permitidos.
    InvalidConfig {
        /// Campo lógico de la configuración.
        field: &'static str,
        /// Motivo estático del rechazo.
        reason: &'static str,
    },
    /// Se intentó habilitar un búfer que ya estaba habilitado.
    AlreadyEnabled,
    /// La operación requiere un búfer habilitado explícitamente.
    NotEnabled,
    /// La operación de captura requiere grabación activa, no pausa.
    Paused,
    /// Ya existe un marcador pendiente de exportar o descartar.
    MarkerAlreadyPending,
    /// No hay ningún marcador pendiente que exportar.
    NoPendingMarker,
    /// La operación no es válida en el estado actual.
    InvalidState {
        /// Operación rechazada.
        operation: &'static str,
    },
    /// El reloj suministrado retrocedió respecto de la última lectura.
    ClockRegressed {
        /// Último valor monotónico observado.
        last_ms: u64,
        /// Valor leído en la operación actual.
        now_ms: u64,
    },
    /// La suma de tiempos o plazos desbordaría `u64`.
    TimeOverflow,
    /// Un contador interno de secuencia se agotó.
    CounterOverflow,
    /// El objetivo contiene campos inválidos o inseguros.
    InvalidTarget {
        /// Campo lógico del objetivo.
        field: &'static str,
        /// Motivo estático.
        reason: &'static str,
    },
    /// La etiqueta del marcador no es válida.
    InvalidMarker {
        /// Motivo estático.
        reason: &'static str,
    },
    /// El contexto posterior solicitado supera el máximo configurado.
    InvalidPostContext {
        /// Máximo configurado en milisegundos.
        max_ms: u64,
    },
    /// Los bytes no forman un PNG completo y decodificable dentro de límites.
    InvalidPng,
    /// Una captura PNG supera el tamaño máximo por captura.
    ScreenshotTooLarge {
        /// Bytes recibidos.
        bytes: usize,
        /// Máximo permitido por captura.
        max: usize,
    },
    /// El clic contiene coordenadas o dimensiones fuera del contrato.
    InvalidClick {
        /// Campo lógico.
        field: &'static str,
        /// Motivo estático.
        reason: &'static str,
    },
    /// Un token o referencia ya no pertenece al anillo activo actual.
    InvalidReference {
        /// Tipo de referencia rechazada.
        kind: &'static str,
    },
    /// El clic ya tiene una observación UIA y no admite otra.
    DuplicateObservation,
    /// La captura posterior del clic ya estaba resuelta.
    AfterAlreadyResolved,
    /// La captura posterior vinculada debe ser estrictamente posterior al clic.
    AfterNotLater,
    /// Las dimensiones de la captura posterior no coinciden con el clic.
    AfterDimensionsMismatch,
    /// Estado no vinculado inválido para resolver una captura posterior.
    InvalidAfterStatus,
    /// La observación UIA no cumple forma, tipo, privacidad o geometría.
    InvalidUia {
        /// Campo lógico.
        field: &'static str,
        /// Motivo estático.
        reason: &'static str,
    },
    /// La operación excede un límite estricto y no hay elementos evictables.
    CapacityExceeded {
        /// Recurso limitado: `events`, `screenshots` o `bytes`.
        resource: &'static str,
        /// Límite configurado.
        limit: usize,
    },
    /// La sesión de evidencia generada o recibida no cumple su contrato.
    Evidence(ContractError),
    /// La instantánea no es coherente con su propia evidencia.
    InvalidSnapshot {
        /// Campo lógico.
        field: &'static str,
        /// Motivo estático.
        reason: &'static str,
    },
    /// No se pudo serializar la instantánea.
    Serialization,
}

impl ReplayError {
    /// Código estable y corto para integraciones (por ejemplo, Tauri).
    pub const fn code(&self) -> &'static str {
        match self {
            Self::InvalidConfig { .. } => "invalid_config",
            Self::AlreadyEnabled => "already_enabled",
            Self::NotEnabled => "not_enabled",
            Self::Paused => "paused",
            Self::MarkerAlreadyPending => "marker_already_pending",
            Self::NoPendingMarker => "no_pending_marker",
            Self::InvalidState { .. } => "invalid_state",
            Self::ClockRegressed { .. } => "clock_regressed",
            Self::TimeOverflow => "time_overflow",
            Self::CounterOverflow => "counter_overflow",
            Self::InvalidTarget { .. } => "invalid_target",
            Self::InvalidMarker { .. } => "invalid_marker",
            Self::InvalidPostContext { .. } => "invalid_post_context",
            Self::InvalidPng => "invalid_png",
            Self::ScreenshotTooLarge { .. } => "screenshot_too_large",
            Self::InvalidClick { .. } => "invalid_click",
            Self::InvalidReference { .. } => "invalid_reference",
            Self::DuplicateObservation => "duplicate_observation",
            Self::AfterAlreadyResolved => "after_already_resolved",
            Self::AfterNotLater => "after_not_later",
            Self::AfterDimensionsMismatch => "after_dimensions_mismatch",
            Self::InvalidAfterStatus => "invalid_after_status",
            Self::InvalidUia { .. } => "invalid_uia",
            Self::CapacityExceeded { .. } => "capacity_exceeded",
            Self::Evidence(_) => "evidence_contract",
            Self::InvalidSnapshot { .. } => "invalid_snapshot",
            Self::Serialization => "serialization",
        }
    }
}

impl fmt::Display for ReplayError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::InvalidConfig { field, reason } => {
                write!(f, "configuración inválida en '{field}': {reason}")
            }
            Self::AlreadyEnabled => f.write_str("el búfer ya está habilitado"),
            Self::NotEnabled => f.write_str("el búfer está inactivo; habilítalo explícitamente"),
            Self::Paused => f.write_str("el búfer está en pausa y no graba"),
            Self::MarkerAlreadyPending => {
                f.write_str("ya hay un marcador pendiente de exportar o descartar")
            }
            Self::NoPendingMarker => f.write_str("no hay ningún marcador pendiente"),
            Self::InvalidState { operation } => {
                write!(f, "operación no válida en el estado actual: {operation}")
            }
            Self::ClockRegressed { last_ms, now_ms } => write!(
                f,
                "el reloj retrocedió: {now_ms} ms es anterior a {last_ms} ms"
            ),
            Self::TimeOverflow => f.write_str("desbordamiento de tiempo"),
            Self::CounterOverflow => f.write_str("desbordamiento de contador interno"),
            Self::InvalidTarget { field, reason } => {
                write!(f, "objetivo inválido en '{field}': {reason}")
            }
            Self::InvalidMarker { reason } => write!(f, "marcador inválido: {reason}"),
            Self::InvalidPostContext { max_ms } => {
                write!(f, "contexto posterior fuera de límite (máximo {max_ms} ms)")
            }
            Self::InvalidPng => f.write_str("PNG inválido o demasiado grande al decodificar"),
            Self::ScreenshotTooLarge { bytes, max } => {
                write!(f, "captura PNG de {bytes} bytes supera el máximo {max}")
            }
            Self::InvalidClick { field, reason } => {
                write!(f, "clic inválido en '{field}': {reason}")
            }
            Self::InvalidReference { kind } => {
                write!(f, "referencia obsoleta o inexistente: {kind}")
            }
            Self::DuplicateObservation => f.write_str("el clic ya tiene una observación UIA"),
            Self::AfterAlreadyResolved => {
                f.write_str("la captura posterior del clic ya estaba resuelta")
            }
            Self::AfterNotLater => {
                f.write_str("la captura posterior debe ser estrictamente posterior al clic")
            }
            Self::AfterDimensionsMismatch => {
                f.write_str("las dimensiones posteriores no coinciden con el objetivo del clic")
            }
            Self::InvalidAfterStatus => {
                f.write_str("estado no vinculado inválido para la captura posterior")
            }
            Self::InvalidUia { field, reason } => {
                write!(f, "observación UIA inválida en '{field}': {reason}")
            }
            Self::CapacityExceeded { resource, limit } => {
                write!(f, "límite estricto alcanzado en {resource} ({limit})")
            }
            Self::Evidence(error) => write!(f, "evidencia inválida: {error}"),
            Self::InvalidSnapshot { field, reason } => {
                write!(f, "instantánea incoherente en '{field}': {reason}")
            }
            Self::Serialization => f.write_str("no se pudo serializar la instantánea"),
        }
    }
}

impl std::error::Error for ReplayError {}

impl From<ContractError> for ReplayError {
    fn from(value: ContractError) -> Self {
        Self::Evidence(value)
    }
}
