//! Errores estáticos y serializables.
//!
//! Ningún error incluye rutas, nombres de archivo, líneas crudas, etiquetas ni
//! valores de la petición: solo códigos, campos de configuración y contadores.

use std::fmt;

use serde::{Deserialize, Serialize};

/// Motivo por el que una marca de tiempo RFC 3339 no es válida.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TimestampError {
    /// La cadena está vacía.
    Empty,
    /// La cadena es más corta que `YYYY-MM-DDTHH:MM:SS`.
    TooShort,
    /// La cadena supera la longitud máxima admitida.
    TooLong,
    /// La forma general no corresponde a RFC 3339 estricto.
    InvalidFormat,
    /// Falta la zona horaria explícita.
    MissingTimezone,
    /// Se usó `-00:00`, que en RFC 3339 significa desplazamiento desconocido.
    UnknownOffset,
    /// Fecha inexistente en el calendario gregoriano.
    InvalidDate,
    /// Hora fuera de rango.
    InvalidTime,
    /// Desplazamiento horario fuera de `±23:59`.
    InvalidOffset,
    /// El resultado no cabe en un año RFC 3339 de cuatro dígitos.
    OutOfRange,
}

impl TimestampError {
    /// Código estable en ASCII para interfaces y pruebas.
    pub const fn code(self) -> &'static str {
        match self {
            Self::Empty => "empty",
            Self::TooShort => "too_short",
            Self::TooLong => "too_long",
            Self::InvalidFormat => "invalid_format",
            Self::MissingTimezone => "missing_timezone",
            Self::UnknownOffset => "unknown_offset",
            Self::InvalidDate => "invalid_date",
            Self::InvalidTime => "invalid_time",
            Self::InvalidOffset => "invalid_offset",
            Self::OutOfRange => "out_of_range",
        }
    }
}

impl fmt::Display for TimestampError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::Empty => "timestamp RFC 3339 vacío",
            Self::TooShort => "timestamp RFC 3339 demasiado corto",
            Self::TooLong => "timestamp RFC 3339 demasiado largo",
            Self::InvalidFormat => "formato RFC 3339 inválido",
            Self::MissingTimezone => "falta la zona horaria explícita",
            Self::UnknownOffset => "desplazamiento -00:00 no explícito",
            Self::InvalidDate => "fecha inválida",
            Self::InvalidTime => "hora inválida",
            Self::InvalidOffset => "desplazamiento horario inválido",
            Self::OutOfRange => "timestamp fuera del rango RFC 3339 admitido",
        })
    }
}

impl std::error::Error for TimestampError {}

/// Error al construir o validar una [`SessionWindow`](crate::SessionWindow).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SessionWindowError {
    /// El inicio no es un timestamp RFC 3339 válido.
    InvalidStart(TimestampError),
    /// El fin no es un timestamp RFC 3339 válido.
    InvalidEnd(TimestampError),
    /// El fin es anterior al inicio.
    EndBeforeStart,
    /// La duración solicitada sale del rango representable.
    DurationOverflow,
}

impl fmt::Display for SessionWindowError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::InvalidStart(error) => write!(f, "inicio de sesión inválido: {error}"),
            Self::InvalidEnd(error) => write!(f, "fin de sesión inválido: {error}"),
            Self::EndBeforeStart => f.write_str("el fin de sesión es anterior al inicio"),
            Self::DurationOverflow => f.write_str("la duración de sesión sale del rango RFC 3339"),
        }
    }
}

impl std::error::Error for SessionWindowError {}

/// Campo de [`LogLimits`](crate::LogLimits) que incumple una regla.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum LimitField {
    /// `max_bytes_per_file`.
    MaxBytesPerFile,
    /// `max_total_bytes`.
    MaxTotalBytes,
    /// `max_line_bytes`.
    MaxLineBytes,
    /// `max_entries`.
    MaxEntries,
    /// `max_sources`.
    MaxSources,
    /// `max_message_chars`.
    MaxMessageChars,
}

impl LimitField {
    /// Nombre estable del campo en JSON.
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::MaxBytesPerFile => "max_bytes_per_file",
            Self::MaxTotalBytes => "max_total_bytes",
            Self::MaxLineBytes => "max_line_bytes",
            Self::MaxEntries => "max_entries",
            Self::MaxSources => "max_sources",
            Self::MaxMessageChars => "max_message_chars",
        }
    }
}

/// Regla de límites incumplida.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum LimitRule {
    /// El valor debe ser mayor que cero.
    MustBePositive,
    /// El valor supera el máximo absoluto permitido.
    ExceedsHardMaximum {
        /// Valor máximo absoluto admitido.
        hard_max: usize,
    },
}

/// Error fatal de configuración de la vista previa.
///
/// Los problemas de una fuente concreta (extensión, lectura, formato) no son
/// errores fatales: se registran como omisiones en [`LogPreview`](crate::LogPreview).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "code", rename_all = "snake_case")]
pub enum PreviewError {
    /// No se seleccionó ningún archivo.
    NoSources,
    /// `session_id` está vacío, no es ASCII seguro o parece sensible.
    InvalidSessionId,
    /// La ventana de sesión es inválida.
    InvalidSessionWindow {
        /// Causa estática.
        reason: SessionWindowError,
    },
    /// Un límite es cero o supera el máximo absoluto.
    InvalidLimits {
        /// Campo afectado.
        field: LimitField,
        /// Regla incumplida.
        rule: LimitRule,
    },
    /// Se seleccionaron más fuentes que el máximo absoluto.
    TooManySources {
        /// Cantidad seleccionada.
        selected: usize,
        /// Máximo absoluto permitido.
        hard_max: usize,
    },
    /// Se suministraron más eventos de evidencia que el máximo absoluto.
    TooManyEvidenceEvents {
        /// Cantidad suministrada.
        supplied: usize,
        /// Máximo absoluto permitido.
        hard_max: usize,
    },
}

impl fmt::Display for PreviewError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::NoSources => f.write_str("no se seleccionó ningún archivo de log"),
            Self::InvalidSessionId => f.write_str("session_id inválido"),
            Self::InvalidSessionWindow { reason } => {
                write!(f, "ventana de sesión inválida: {reason}")
            }
            Self::InvalidLimits { field, rule } => match rule {
                LimitRule::MustBePositive => {
                    write!(f, "{} debe ser mayor que cero", field.as_str())
                }
                LimitRule::ExceedsHardMaximum { hard_max } => write!(
                    f,
                    "{} supera el máximo absoluto {}",
                    field.as_str(),
                    hard_max
                ),
            },
            Self::TooManySources { selected, hard_max } => write!(
                f,
                "se seleccionaron {selected} archivos; el máximo absoluto es {hard_max}"
            ),
            Self::TooManyEvidenceEvents { supplied, hard_max } => write!(
                f,
                "se suministraron {supplied} eventos de evidencia; el máximo absoluto es {hard_max}"
            ),
        }
    }
}

impl std::error::Error for PreviewError {}

/// Error al construir una [`ProximityWindow`](crate::ProximityWindow).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ProximityWindowError {
    /// La ventana debe ser mayor que cero.
    MustBePositive,
    /// La ventana supera el máximo absoluto permitido.
    ExceedsHardMaximum {
        /// Valor máximo absoluto admitido en milisegundos.
        hard_max_ms: u64,
    },
}

impl fmt::Display for ProximityWindowError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::MustBePositive => f.write_str("la ventana de proximidad debe ser mayor que cero"),
            Self::ExceedsHardMaximum { hard_max_ms } => write!(
                f,
                "la ventana de proximidad supera el máximo absoluto {hard_max_ms} ms"
            ),
        }
    }
}

impl std::error::Error for ProximityWindowError {}
