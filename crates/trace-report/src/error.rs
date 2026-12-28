//! Errores estáticos y seguros de `trace-report`.
//!
//! Ningún error incluye rutas locales, texto del modelo, contenido no
//! confiable, identificadores inventados ni bytes de imágenes. Solo contiene
//! códigos, nombres lógicos de campo y límites.

use std::fmt;

use trace_analysis::AnalysisError;

/// Error producido al validar entradas, generar el informe o publicarlo.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ReportError {
    /// La respuesta del modelo no superó la revalidación de `trace-analysis`.
    Analysis(AnalysisError),
    /// Los metadatos acotados del proveedor no son válidos.
    InvalidProviderMetadata {
        /// Campo lógico afectado (`provider_id` o `model`).
        field: &'static str,
        /// Motivo estático del rechazo.
        reason: &'static str,
    },
    /// La vista previa no contiene datos coherentes para una cita válida.
    InvalidPreview {
        /// Motivo estático del rechazo.
        reason: &'static str,
    },
    /// Un artefacto generado supera el límite duro de bytes.
    ReportTooLarge {
        /// Nombre lógico del artefacto (`context_json`, `markdown` o `json`).
        artifact: &'static str,
        /// Máximo permitido en bytes.
        max: usize,
    },
    /// Falló la serialización JSON del documento de análisis.
    Serialization,
    /// El directorio del paquete no es un directorio local regular con manifiesto.
    InvalidPackageDirectory,
    /// El destino o alguno de sus componentes es un enlace simbólico o punto de reanálisis.
    UnsafeDestination,
    /// Ya existe una entrada en el directorio de destino.
    DestinationAlreadyExists,
    /// Falló una operación de archivo o directorio (`operation` es estático).
    Io {
        /// Etapa lógica de la operación, sin rutas.
        operation: &'static str,
    },
}

impl ReportError {
    /// Código ASCII estable para interfaces, registros y pruebas.
    pub const fn code(&self) -> &'static str {
        match self {
            Self::Analysis(error) => error.code(),
            Self::InvalidProviderMetadata { .. } => "invalid_provider_metadata",
            Self::InvalidPreview { .. } => "invalid_preview",
            Self::ReportTooLarge { .. } => "report_too_large",
            Self::Serialization => "serialization_error",
            Self::InvalidPackageDirectory => "invalid_package_directory",
            Self::UnsafeDestination => "unsafe_destination",
            Self::DestinationAlreadyExists => "destination_already_exists",
            Self::Io { .. } => "io_error",
        }
    }
}

impl fmt::Display for ReportError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Analysis(error) => write!(f, "respuesta de análisis inválida: {error}"),
            Self::InvalidProviderMetadata { field, reason } => {
                write!(
                    f,
                    "metadatos del proveedor inválidos en '{field}': {reason}"
                )
            }
            Self::InvalidPreview { reason } => {
                write!(f, "vista previa de análisis incoherente: {reason}")
            }
            Self::ReportTooLarge { artifact, max } => {
                write!(
                    f,
                    "el artefacto '{artifact}' supera el máximo de {max} bytes"
                )
            }
            Self::Serialization => f.write_str("no se pudo serializar el informe JSON"),
            Self::InvalidPackageDirectory => {
                f.write_str("el paquete no es un directorio local regular con manifiesto")
            }
            Self::UnsafeDestination => {
                f.write_str("el destino contiene un enlace simbólico o punto de reanálisis")
            }
            Self::DestinationAlreadyExists => {
                f.write_str("ya existe una entrada en el directorio de destino")
            }
            Self::Io { operation } => write!(f, "error de E/S en la etapa '{operation}'"),
        }
    }
}

impl std::error::Error for ReportError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::Analysis(error) => Some(error),
            _ => None,
        }
    }
}

impl From<AnalysisError> for ReportError {
    fn from(value: AnalysisError) -> Self {
        Self::Analysis(value)
    }
}
