//! Errores de configuración del descubrimiento.
//!
//! Ningún error contiene rutas, nombres de archivo ni mensajes del sistema
//! operativo: solo códigos y contadores estáticos.

use std::fmt;

use serde::{Deserialize, Serialize};

/// Error fatal al validar la configuración de una petición de descubrimiento.
///
/// Los problemas de una entrada concreta (relativa, remota, ausente, etc.) no
/// son errores fatales: se registran como diagnósticos estructurados en el
/// informe.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "code", rename_all = "snake_case")]
pub enum DiscoveryError {
    /// La variable `PATH` contiene más segmentos que el máximo absoluto.
    TooManyPathEntries {
        /// Cantidad de segmentos recibidos.
        supplied: usize,
        /// Máximo absoluto admitido.
        max: usize,
    },
    /// Se suministraron más ubicaciones explícitas que el máximo absoluto.
    TooManyExplicitLocations {
        /// Cantidad de ubicaciones recibidas.
        supplied: usize,
        /// Máximo absoluto admitido.
        max: usize,
    },
    /// `PATHEXT` contiene más segmentos que el máximo absoluto.
    TooManyPathExtEntries {
        /// Cantidad de segmentos recibidos.
        supplied: usize,
        /// Máximo absoluto admitido.
        max: usize,
    },
}

impl DiscoveryError {
    /// Código estable en ASCII para interfaces y pruebas.
    pub const fn code(&self) -> &'static str {
        match self {
            Self::TooManyPathEntries { .. } => "too_many_path_entries",
            Self::TooManyExplicitLocations { .. } => "too_many_explicit_locations",
            Self::TooManyPathExtEntries { .. } => "too_many_path_ext_entries",
        }
    }
}

impl fmt::Display for DiscoveryError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::TooManyPathEntries { supplied, max } => write!(
                f,
                "PATH contiene {supplied} segmentos; el máximo absoluto es {max}"
            ),
            Self::TooManyExplicitLocations { supplied, max } => write!(
                f,
                "se suministraron {supplied} ubicaciones explícitas; el máximo absoluto es {max}"
            ),
            Self::TooManyPathExtEntries { supplied, max } => write!(
                f,
                "PATHEXT contiene {supplied} segmentos; el máximo absoluto es {max}"
            ),
        }
    }
}

impl std::error::Error for DiscoveryError {}
