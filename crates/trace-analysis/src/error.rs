//! Errores estáticos y seguros de `trace-analysis`.
//!
//! Ningún error incluye rutas locales, textos de la sesión, contenido de logs,
//! respuestas del modelo ni identificadores inventados. Solo contiene códigos,
//! nombres lógicos de campo, índices y contadores.

use std::fmt;

/// Error producido al validar un paquete, preparar la vista previa o validar
/// una respuesta del modelo.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AnalysisError {
    /// Falló una operación de archivo o directorio (`operation` es estático).
    Io {
        /// Etapa lógica de la operación, sin rutas.
        operation: &'static str,
    },
    /// La raíz del paquete no es un directorio local regular.
    InvalidPackageRoot,
    /// Una ruta del paquete o de su manifiesto no es relativa y segura.
    UnsafePackagePath,
    /// Falta un archivo del paquete.
    PackageFileMissing,
    /// Un elemento del paquete no es un archivo o directorio regular.
    PackageFileNotRegular,
    /// Un archivo del paquete supera el límite duro de bytes.
    PackageFileTooLarge {
        /// Máximo permitido en bytes.
        max: usize,
    },
    /// Los archivos del paquete superan el límite agregado de bytes.
    PackageTooLarge {
        /// Máximo permitido en bytes.
        max: usize,
    },
    /// El paquete contiene demasiadas entradas.
    TooManyPackageEntries {
        /// Máximo permitido.
        max: usize,
    },
    /// El paquete contiene un archivo o directorio no listado en el manifiesto.
    UnlistedPackageFile,
    /// `manifest.json` no es UTF-8 válido o no es JSON válido.
    InvalidManifestJson,
    /// El manifiesto declara una versión, esquema o contrato no admitido.
    UnsupportedManifestContract,
    /// Un campo del manifiesto incumple el contrato.
    InvalidManifest {
        /// Campo lógico afectado.
        field: &'static str,
        /// Motivo estático del rechazo.
        reason: &'static str,
    },
    /// El tamaño real de un archivo no coincide con el manifiesto.
    ManifestSizeMismatch,
    /// El SHA-256 real de un archivo no coincide con el manifiesto.
    ManifestSha256Mismatch,
    /// Falta un archivo obligatorio del paquete o su pareja opcional.
    MissingRequiredPackageFile,
    /// `steps.json` no es UTF-8 válido o no es JSON válido.
    InvalidStepsJson,
    /// `steps.json` incumple el contrato o contiene referencias inválidas.
    InvalidStepsContract {
        /// Campo lógico afectado.
        field: &'static str,
        /// Motivo estático del rechazo.
        reason: &'static str,
    },
    /// `filtered-logs.json` no es UTF-8 válido o no es JSON válido.
    InvalidFilteredLogsJson,
    /// `filtered-logs.json` incumple el contrato o contiene referencias inválidas.
    InvalidFilteredLogsContract {
        /// Campo lógico afectado.
        field: &'static str,
        /// Motivo estático del rechazo.
        reason: &'static str,
    },
    /// Un PNG del paquete no tiene cabecera o contenido válidos.
    InvalidPng,
    /// Las dimensiones reales del PNG no coinciden con las declaradas.
    PngDimensionsMismatch,
    /// El PNG supera el límite de decodificación permitido.
    PngDecodeLimitExceeded,
    /// Se seleccionaron más imágenes que el máximo permitido para la vista previa.
    TooManySelectedImages {
        /// Máximo permitido.
        max: usize,
    },
    /// La selección contiene una imagen duplicada.
    DuplicateSelectedImage,
    /// La selección contiene un identificador de imagen con formato inválido.
    InvalidSelectedImage,
    /// La selección referencia una imagen inexistente en el paquete.
    UnknownSelectedImage,
    /// Se seleccionaron más entradas de log que el máximo permitido.
    TooManySelectedLogs {
        /// Máximo permitido.
        max: usize,
    },
    /// La selección contiene una entrada de log duplicada.
    DuplicateSelectedLog,
    /// La selección contiene un identificador de log con formato inválido.
    InvalidSelectedLog,
    /// La selección referencia una entrada de log inexistente en el paquete.
    UnknownSelectedLog,
    /// Las imágenes seleccionadas superan el límite agregado de bytes.
    SelectedImageBytesExceeded {
        /// Máximo permitido en bytes.
        max: usize,
    },
    /// El contexto generado supera el límite duro de bytes.
    ContextLimitExceeded,
    /// La respuesta del modelo no es JSON válido o no cumple el esquema.
    InvalidResponseJson,
    /// Un campo de la respuesta del modelo incumple el esquema.
    InvalidResponse {
        /// Campo lógico afectado.
        field: &'static str,
        /// Motivo estático del rechazo.
        reason: &'static str,
    },
    /// La respuesta del modelo cita un ID que no existe en el contexto.
    UnknownEvidenceId {
        /// Índice basado en cero del hallazgo afectado.
        finding_index: usize,
    },
    /// Falló la serialización del contexto.
    Serialization,
}

impl AnalysisError {
    /// Código ASCII estable para interfaces, registros y pruebas.
    pub const fn code(&self) -> &'static str {
        match self {
            Self::Io { .. } => "io_error",
            Self::InvalidPackageRoot => "invalid_package_root",
            Self::UnsafePackagePath => "unsafe_package_path",
            Self::PackageFileMissing => "package_file_missing",
            Self::PackageFileNotRegular => "package_file_not_regular",
            Self::PackageFileTooLarge { .. } => "package_file_too_large",
            Self::PackageTooLarge { .. } => "package_too_large",
            Self::TooManyPackageEntries { .. } => "too_many_package_entries",
            Self::UnlistedPackageFile => "unlisted_package_file",
            Self::InvalidManifestJson => "invalid_manifest_json",
            Self::UnsupportedManifestContract => "unsupported_manifest_contract",
            Self::InvalidManifest { .. } => "invalid_manifest",
            Self::ManifestSizeMismatch => "manifest_size_mismatch",
            Self::ManifestSha256Mismatch => "manifest_sha256_mismatch",
            Self::MissingRequiredPackageFile => "missing_required_package_file",
            Self::InvalidStepsJson => "invalid_steps_json",
            Self::InvalidStepsContract { .. } => "invalid_steps_contract",
            Self::InvalidFilteredLogsJson => "invalid_filtered_logs_json",
            Self::InvalidFilteredLogsContract { .. } => "invalid_filtered_logs_contract",
            Self::InvalidPng => "invalid_png",
            Self::PngDimensionsMismatch => "png_dimensions_mismatch",
            Self::PngDecodeLimitExceeded => "png_decode_limit_exceeded",
            Self::TooManySelectedImages { .. } => "too_many_selected_images",
            Self::DuplicateSelectedImage => "duplicate_selected_image",
            Self::InvalidSelectedImage => "invalid_selected_image",
            Self::UnknownSelectedImage => "unknown_selected_image",
            Self::TooManySelectedLogs { .. } => "too_many_selected_logs",
            Self::DuplicateSelectedLog => "duplicate_selected_log",
            Self::InvalidSelectedLog => "invalid_selected_log",
            Self::UnknownSelectedLog => "unknown_selected_log",
            Self::SelectedImageBytesExceeded { .. } => "selected_image_bytes_exceeded",
            Self::ContextLimitExceeded => "context_limit_exceeded",
            Self::InvalidResponseJson => "invalid_response_json",
            Self::InvalidResponse { .. } => "invalid_response",
            Self::UnknownEvidenceId { .. } => "unknown_evidence_id",
            Self::Serialization => "serialization_error",
        }
    }
}

impl fmt::Display for AnalysisError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Io { operation } => write!(f, "error de E/S en la etapa '{operation}'"),
            Self::InvalidPackageRoot => {
                f.write_str("la raíz del paquete no es un directorio local regular")
            }
            Self::UnsafePackagePath => {
                f.write_str("ruta del paquete no permitida por la política de rutas seguras")
            }
            Self::PackageFileMissing => f.write_str("falta un archivo listado en el manifiesto"),
            Self::PackageFileNotRegular => {
                f.write_str("el paquete contiene un elemento que no es regular")
            }
            Self::PackageFileTooLarge { max } => {
                write!(f, "un archivo del paquete supera el máximo de {max} bytes")
            }
            Self::PackageTooLarge { max } => {
                write!(f, "el paquete supera el máximo agregado de {max} bytes")
            }
            Self::TooManyPackageEntries { max } => {
                write!(f, "el paquete supera el máximo de {max} entradas")
            }
            Self::UnlistedPackageFile => {
                f.write_str("el paquete contiene un archivo o directorio no listado")
            }
            Self::InvalidManifestJson => {
                f.write_str("manifest.json no es UTF-8 válido o no es JSON válido")
            }
            Self::UnsupportedManifestContract => {
                f.write_str("el manifiesto usa una versión, esquema o contrato no admitido")
            }
            Self::InvalidManifest { field, reason } => {
                write!(f, "manifiesto inválido en '{field}': {reason}")
            }
            Self::ManifestSizeMismatch => {
                f.write_str("el tamaño de un archivo no coincide con el manifiesto")
            }
            Self::ManifestSha256Mismatch => {
                f.write_str("el SHA-256 de un archivo no coincide con el manifiesto")
            }
            Self::MissingRequiredPackageFile => {
                f.write_str("falta un archivo obligatorio o la pareja de logs del paquete")
            }
            Self::InvalidStepsJson => {
                f.write_str("steps.json no es UTF-8 válido o no es JSON válido")
            }
            Self::InvalidStepsContract { field, reason } => {
                write!(f, "steps.json inválido en '{field}': {reason}")
            }
            Self::InvalidFilteredLogsJson => {
                f.write_str("filtered-logs.json no es UTF-8 válido o no es JSON válido")
            }
            Self::InvalidFilteredLogsContract { field, reason } => {
                write!(f, "filtered-logs.json inválido en '{field}': {reason}")
            }
            Self::InvalidPng => f.write_str("el paquete contiene un PNG inválido"),
            Self::PngDimensionsMismatch => {
                f.write_str("las dimensiones del PNG no coinciden con las declaradas")
            }
            Self::PngDecodeLimitExceeded => {
                f.write_str("el PNG supera el límite de decodificación permitido")
            }
            Self::TooManySelectedImages { max } => {
                write!(f, "se seleccionaron demasiadas imágenes (máximo {max})")
            }
            Self::DuplicateSelectedImage => {
                f.write_str("la selección contiene una imagen duplicada")
            }
            Self::InvalidSelectedImage => {
                f.write_str("la selección contiene un identificador de imagen inválido")
            }
            Self::UnknownSelectedImage => {
                f.write_str("la selección referencia una imagen inexistente en el paquete")
            }
            Self::TooManySelectedLogs { max } => {
                write!(
                    f,
                    "se seleccionaron demasiadas entradas de log (máximo {max})"
                )
            }
            Self::DuplicateSelectedLog => {
                f.write_str("la selección contiene una entrada de log duplicada")
            }
            Self::InvalidSelectedLog => {
                f.write_str("la selección contiene un identificador de log inválido")
            }
            Self::UnknownSelectedLog => {
                f.write_str("la selección referencia una entrada de log inexistente en el paquete")
            }
            Self::SelectedImageBytesExceeded { max } => {
                write!(
                    f,
                    "las imágenes seleccionadas superan el máximo agregado de {max} bytes"
                )
            }
            Self::ContextLimitExceeded => {
                f.write_str("el contexto generado supera el límite duro de bytes")
            }
            Self::InvalidResponseJson => {
                f.write_str("la respuesta no es UTF-8/JSON válido o incumple el esquema")
            }
            Self::InvalidResponse { field, reason } => {
                write!(f, "respuesta inválida en '{field}': {reason}")
            }
            Self::UnknownEvidenceId { finding_index } => write!(
                f,
                "el hallazgo {finding_index} cita un ID de evidencia inexistente en el contexto"
            ),
            Self::Serialization => f.write_str("no se pudo serializar el contexto"),
        }
    }
}

impl std::error::Error for AnalysisError {}
