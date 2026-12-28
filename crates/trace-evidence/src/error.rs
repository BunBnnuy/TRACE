//! Errores del contrato de evidencia.
//!
//! Los mensajes de error describen reglas y posiciones, nunca vuelcan el
//! contenido libre de la sesión. Así se evita filtrar secretos a través de
//! registros de error.

use std::fmt;

/// Error de validación, serialización o exportación.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ContractError {
    /// Un identificador no cumple el formato permitido.
    InvalidIdentifier,
    /// La marca temporal no es un instante UTC RFC 3339 canónico.
    InvalidTimestamp,
    /// La referencia PNG no es relativa, es insegura o no termina en `.png`.
    UnsafePngPath {
        /// Regla incumplida, sin incluir la ruta original.
        rule: &'static str,
    },
    /// El resumen SHA-256 no tiene 64 caracteres hexadecimales en minúscula.
    InvalidSha256,
    /// Un texto obligatorio está vacío o contiene caracteres no permitidos.
    InvalidText {
        /// Campo lógico del contrato donde se detectó el problema.
        field: &'static str,
        /// Motivo estático, sin volcar el contenido del texto.
        reason: &'static str,
    },
    /// Un texto supera el límite de caracteres del contrato.
    TextTooLong {
        /// Campo lógico del contrato.
        field: &'static str,
        /// Máximo de caracteres permitido.
        max: usize,
        /// Número de caracteres recibido.
        actual: usize,
    },
    /// La sesión no contiene ningún evento temporal.
    EmptyTimeline,
    /// Una colección supera el máximo permitido.
    TooManyItems {
        /// Nombre de la colección.
        field: &'static str,
        /// Tamaño máximo permitido.
        max: usize,
    },
    /// Los eventos no están ordenados de forma no decreciente por `at_ms`.
    EventsOutOfOrder {
        /// Índice del evento que rompe el orden.
        index: usize,
    },
    /// La escala de pantalla está fuera del rango permitido.
    InvalidDisplayScale,
    /// El ejecutable debe ser un nombre de archivo, no una ruta.
    InvalidExecutable,
    /// La política de captura no cumple el contrato.
    InvalidPolicy {
        /// Motivo estático del rechazo.
        reason: &'static str,
    },
    /// Las dimensiones de una captura son inválidas o están incompletas.
    InvalidDimensions {
        /// Índice de la captura en el catálogo.
        index: usize,
    },
    /// Hay dos capturas con el mismo identificador.
    DuplicateScreenshotId {
        /// Índice de la captura duplicada.
        index: usize,
    },
    /// Un evento de captura referencia un PNG inexistente.
    UnknownScreenshot {
        /// Índice del evento en la línea temporal.
        event_index: usize,
    },
    /// Un evento UIA no contiene nodos.
    EmptyUiaSnapshot {
        /// Índice del evento en la línea temporal.
        event_index: usize,
    },
    /// Un evento UIA supera el máximo de nodos permitido.
    UiaTooManyNodes {
        /// Índice del evento en la línea temporal.
        event_index: usize,
        /// Máximo de nodos aplicable según la política.
        max: usize,
    },
    /// Hay dos nodos UIA con el mismo identificador en una instantánea.
    DuplicateUiaNodeId {
        /// Índice del evento UIA.
        event_index: usize,
        /// Índice del nodo duplicado.
        node_index: usize,
    },
    /// El padre indicado por un nodo UIA no existe en la instantánea.
    UnknownUiaParent {
        /// Índice del evento UIA.
        event_index: usize,
        /// Índice del nodo con padre inexistente.
        node_index: usize,
    },
    /// El nodo enfocado no existe en la instantánea.
    UnknownUiaFocus {
        /// Índice del evento UIA.
        event_index: usize,
    },
    /// La relación padre-hijo de los nodos UIA contiene un ciclo.
    UiaParentCycle {
        /// Índice del evento UIA.
        event_index: usize,
    },
    /// Los límites de un nodo UIA son inválidos.
    InvalidBounds {
        /// Índice del evento UIA.
        event_index: usize,
        /// Índice del nodo con límites inválidos.
        node_index: usize,
    },
    /// Un nodo UIA declara demasiados patrones.
    TooManyPatterns {
        /// Índice del evento UIA.
        event_index: usize,
        /// Índice del nodo afectado.
        node_index: usize,
        /// Máximo de patrones permitido.
        max: usize,
    },
    /// Un log queda por debajo del nivel mínimo de la política de captura.
    LogBelowPolicy {
        /// Índice del evento de log.
        event_index: usize,
    },
    /// Un campo o evento del contrato de interacciones v0.2 incumple una regla.
    InvalidInteraction {
        /// Campo lógico del contrato de interacciones.
        field: &'static str,
        /// Motivo estático, sin volcar contenido libre.
        reason: &'static str,
    },
    /// Error interno al serializar JSON; no incluye el contenido de la sesión.
    Serialization(String),
}

impl fmt::Display for ContractError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::InvalidIdentifier => f.write_str("identificador inválido"),
            Self::InvalidTimestamp => f.write_str("timestamp UTC RFC 3339 inválido"),
            Self::UnsafePngPath { rule } => {
                write!(f, "referencia PNG relativa no permitida ({rule})")
            }
            Self::InvalidSha256 => f.write_str("resumen SHA-256 inválido"),
            Self::InvalidText { field, reason } => {
                write!(f, "texto inválido en '{field}': {reason}")
            }
            Self::TextTooLong {
                field,
                max,
                actual,
            } => write!(
                f,
                "texto demasiado largo en '{field}': {actual} caracteres (máximo {max})"
            ),
            Self::EmptyTimeline => f.write_str("la línea temporal no puede estar vacía"),
            Self::TooManyItems { field, max } => {
                write!(f, "demasiados elementos en '{field}' (máximo {max})")
            }
            Self::EventsOutOfOrder { index } => write!(
                f,
                "el evento {index} rompe el orden no decreciente de at_ms"
            ),
            Self::InvalidDisplayScale => f.write_str("escala de pantalla fuera de rango"),
            Self::InvalidExecutable => {
                f.write_str("el ejecutable debe ser un nombre de archivo sin ruta")
            }
            Self::InvalidPolicy { reason } => {
                write!(f, "política de captura inválida: {reason}")
            }
            Self::InvalidDimensions { index } => {
                write!(f, "dimensiones inválidas o incompletas en la captura {index}")
            }
            Self::DuplicateScreenshotId { index } => {
                write!(f, "identificador de captura duplicado en el índice {index}")
            }
            Self::UnknownScreenshot { event_index } => write!(
                f,
                "el evento {event_index} referencia una captura inexistente"
            ),
            Self::EmptyUiaSnapshot { event_index } => {
                write!(f, "la instantánea UIA del evento {event_index} está vacía")
            }
            Self::UiaTooManyNodes { event_index, max } => write!(
                f,
                "la instantánea UIA del evento {event_index} supera {max} nodos"
            ),
            Self::DuplicateUiaNodeId {
                event_index,
                node_index,
            } => write!(
                f,
                "id de nodo UIA duplicado en el evento {event_index}, nodo {node_index}"
            ),
            Self::UnknownUiaParent {
                event_index,
                node_index,
            } => write!(
                f,
                "padre UIA inexistente en el evento {event_index}, nodo {node_index}"
            ),
            Self::UnknownUiaFocus { event_index } => write!(
                f,
                "nodo enfocado inexistente en la instantánea UIA del evento {event_index}"
            ),
            Self::UiaParentCycle { event_index } => write!(
                f,
                "ciclo de padres en la instantánea UIA del evento {event_index}"
            ),
            Self::InvalidBounds {
                event_index,
                node_index,
            } => write!(
                f,
                "bounds inválidos en el evento {event_index}, nodo {node_index}"
            ),
            Self::TooManyPatterns {
                event_index,
                node_index,
                max,
            } => write!(
                f,
                "demasiados patrones UIA en el evento {event_index}, nodo {node_index} (máximo {max})"
            ),
            Self::LogBelowPolicy { event_index } => write!(
                f,
                "el log del evento {event_index} queda por debajo del nivel mínimo"
            ),
            Self::InvalidInteraction { field, reason } => {
                write!(f, "interacción inválida en '{field}': {reason}")
            }
            Self::Serialization(message) => write!(f, "error de serialización JSON: {message}"),
        }
    }
}

impl std::error::Error for ContractError {}
