//! Errores estáticos y seguros de `trace-incident`.
//!
//! Ningún error incluye rutas del sistema, textos de la sesión, notas de
//! review ni contenido de archivos. Solo contiene códigos, nombres lógicos de
//! campo, índices y contadores.

use std::fmt;

/// Error producido al validar, preparar o escribir un paquete de incidente.
///
/// Los mensajes son deterministas y no vuelcan datos libres ni rutas, por lo
/// que pueden registrarse sin riesgo de filtrar secretos o ubicaciones locales.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum IncidentError {
    /// Falló una operación de archivo o directorio (`operation` es estático).
    Io {
        /// Etapa lógica de la operación, sin rutas.
        operation: &'static str,
    },
    /// La raíz de origen no es un directorio local regular.
    InvalidSourceRoot,
    /// Una ruta interna del origen no cumple las reglas de ruta relativa segura.
    UnsafeSourcePath,
    /// Falta un archivo requerido del bundle de origen.
    SourceFileMissing,
    /// Un archivo del origen no es un archivo regular o atraviesa un enlace.
    SourceFileNotRegular,
    /// Un archivo del origen supera el límite duro de bytes.
    SourceFileTooLarge {
        /// Máximo permitido en bytes.
        max: usize,
    },
    /// `session.json` no es UTF-8 válido o no es JSON válido.
    InvalidSessionJson,
    /// El contrato declarado no es `0.2` ni `0.3`.
    UnsupportedSessionContract,
    /// La sesión no cumple el contrato `trace-evidence` indicado.
    InvalidSessionContract {
        /// Contrato afectado (`0.2` o `0.3`).
        contract: &'static str,
    },
    /// `logs.json` no es UTF-8 válido o no tiene el formato persistido esperado.
    InvalidSavedLogsJson,
    /// `logs.json` declara una versión de selección distinta de `1`.
    UnsupportedSavedLogsVersion,
    /// `logs.json` pertenece a otra sesión.
    SavedLogsSessionMismatch,
    /// El resumen de la sesión no coincide con `session_sha256` de `logs.json`.
    SavedLogsSessionDigestMismatch,
    /// Una entrada, política o metadato de `logs.json` incumple el contrato.
    InvalidSavedLogs {
        /// Campo lógico afectado.
        field: &'static str,
        /// Motivo estático del rechazo.
        reason: &'static str,
    },
    /// Se seleccionaron más entradas de log que el máximo permitido.
    TooManySelectedLogEntries {
        /// Máximo permitido.
        max: usize,
    },
    /// La selección contiene un identificador de entrada de log duplicado.
    DuplicateSelectedLogEntry,
    /// La selección contiene un identificador de entrada de log con formato inválido.
    InvalidSelectedLogEntry,
    /// La selección referencia una entrada inexistente en `logs.json`.
    UnknownSelectedLogEntry,
    /// `review.json` no es UTF-8 válido o no tiene el formato persistido esperado.
    InvalidReviewJson,
    /// `review.json` declara una versión de revisión distinta de `1`.
    UnsupportedReviewVersion,
    /// Un campo de las anotaciones de review incumple el contrato.
    InvalidReview {
        /// Campo lógico afectado.
        field: &'static str,
        /// Motivo estático del rechazo.
        reason: &'static str,
    },
    /// Las anotaciones pertenecen a otra sesión.
    ReviewSessionMismatch,
    /// El resumen de la sesión no coincide con `session_sha256` de `review.json`.
    ReviewSessionDigestMismatch,
    /// Se seleccionaron más capturas que el máximo permitido.
    TooManySelectedScreenshots {
        /// Máximo permitido.
        max: usize,
    },
    /// La selección contiene un identificador de captura duplicado.
    DuplicateSelectedScreenshot,
    /// La selección referencia una captura inexistente en el catálogo.
    UnknownSelectedScreenshot,
    /// Se superó el límite agregado de bytes de capturas seleccionadas.
    TotalScreenshotBytesExceeded {
        /// Máximo permitido en bytes.
        max: usize,
    },
    /// El archivo seleccionado no es un PNG decodificable y válido.
    InvalidPng,
    /// Las dimensiones reales del PNG no coinciden con el catálogo de la sesión.
    PngDimensionsMismatch,
    /// El SHA-256 real del PNG no coincide con el declarado en la sesión.
    PngSha256Mismatch,
    /// El PNG requiere más memoria de decodificación que el límite duro.
    PngDecodeLimitExceeded,
    /// No se pudo generar el derivado censurado de una captura seleccionada.
    ///
    /// La exportación se bloquea de forma cerrada: nunca se sustituye por el
    /// PNG original ni se publica un paquete parcial.
    PrivacyRedactionFailed {
        /// Código estático de `trace-privacy` que motivó el bloqueo.
        reason: &'static str,
    },
    /// El directorio de salida no existe o no es un directorio local regular.
    InvalidOutputParent,
    /// El directorio o ZIP de salida ya existe; no se sobrescribe nada.
    OutputAlreadyExists,
    /// El directorio de salida está dentro del bundle de origen.
    OutputInsideSource,
    /// Falló la serialización JSON del paquete.
    Serialization,
    /// El paquete o ZIP exceden los límites del formato ZIP clásico.
    ZipLimitExceeded,
}

impl IncidentError {
    /// Código ASCII estable para interfaces, registros y pruebas.
    pub const fn code(&self) -> &'static str {
        match self {
            Self::Io { .. } => "io_error",
            Self::InvalidSourceRoot => "invalid_source_root",
            Self::UnsafeSourcePath => "unsafe_source_path",
            Self::SourceFileMissing => "source_file_missing",
            Self::SourceFileNotRegular => "source_file_not_regular",
            Self::SourceFileTooLarge { .. } => "source_file_too_large",
            Self::InvalidSessionJson => "invalid_session_json",
            Self::UnsupportedSessionContract => "unsupported_session_contract",
            Self::InvalidSessionContract { .. } => "invalid_session_contract",
            Self::InvalidSavedLogsJson => "invalid_saved_logs_json",
            Self::UnsupportedSavedLogsVersion => "unsupported_saved_logs_version",
            Self::SavedLogsSessionMismatch => "saved_logs_session_mismatch",
            Self::SavedLogsSessionDigestMismatch => "saved_logs_session_digest_mismatch",
            Self::InvalidSavedLogs { .. } => "invalid_saved_logs",
            Self::TooManySelectedLogEntries { .. } => "too_many_selected_log_entries",
            Self::DuplicateSelectedLogEntry => "duplicate_selected_log_entry",
            Self::InvalidSelectedLogEntry => "invalid_selected_log_entry",
            Self::UnknownSelectedLogEntry => "unknown_selected_log_entry",
            Self::InvalidReviewJson => "invalid_review_json",
            Self::UnsupportedReviewVersion => "unsupported_review_version",
            Self::InvalidReview { .. } => "invalid_review",
            Self::ReviewSessionMismatch => "review_session_mismatch",
            Self::ReviewSessionDigestMismatch => "review_session_digest_mismatch",
            Self::TooManySelectedScreenshots { .. } => "too_many_selected_screenshots",
            Self::DuplicateSelectedScreenshot => "duplicate_selected_screenshot",
            Self::UnknownSelectedScreenshot => "unknown_selected_screenshot",
            Self::TotalScreenshotBytesExceeded { .. } => "total_screenshot_bytes_exceeded",
            Self::InvalidPng => "invalid_png",
            Self::PngDimensionsMismatch => "png_dimensions_mismatch",
            Self::PngSha256Mismatch => "png_sha256_mismatch",
            Self::PngDecodeLimitExceeded => "png_decode_limit_exceeded",
            Self::PrivacyRedactionFailed { .. } => "privacy_redaction_failed",
            Self::InvalidOutputParent => "invalid_output_parent",
            Self::OutputAlreadyExists => "output_already_exists",
            Self::OutputInsideSource => "output_inside_source",
            Self::Serialization => "serialization_error",
            Self::ZipLimitExceeded => "zip_limit_exceeded",
        }
    }
}

impl fmt::Display for IncidentError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Io { operation } => write!(f, "error de E/S en la etapa '{operation}'"),
            Self::InvalidSourceRoot => {
                f.write_str("la raíz de origen no es un directorio local regular")
            }
            Self::UnsafeSourcePath => {
                f.write_str("ruta interna del origen no permitida por la política de rutas")
            }
            Self::SourceFileMissing => f.write_str("falta un archivo requerido del origen"),
            Self::SourceFileNotRegular => {
                f.write_str("el origen contiene un elemento que no es un archivo regular")
            }
            Self::SourceFileTooLarge { max } => {
                write!(f, "un archivo del origen supera el máximo de {max} bytes")
            }
            Self::InvalidSessionJson => {
                f.write_str("session.json no es UTF-8 válido o no es JSON válido")
            }
            Self::UnsupportedSessionContract => {
                f.write_str("solo se admiten sesiones trace-evidence v0.2 y v0.3")
            }
            Self::InvalidSessionContract { contract } => {
                write!(
                    f,
                    "la sesión no cumple el contrato trace-evidence v{contract}"
                )
            }
            Self::InvalidSavedLogsJson => {
                f.write_str("logs.json no es UTF-8 válido o no tiene el formato esperado")
            }
            Self::UnsupportedSavedLogsVersion => {
                f.write_str("logs.json usa una versión de selección no admitida")
            }
            Self::SavedLogsSessionMismatch => {
                f.write_str("las entradas guardadas de logs.json pertenecen a otra sesión")
            }
            Self::SavedLogsSessionDigestMismatch => {
                f.write_str("el resumen de la sesión no coincide con logs.json")
            }
            Self::InvalidSavedLogs { field, reason } => {
                write!(f, "contenido inválido en logs.json en '{field}': {reason}")
            }
            Self::TooManySelectedLogEntries { max } => {
                write!(
                    f,
                    "se seleccionaron demasiadas entradas de log (máximo {max})"
                )
            }
            Self::DuplicateSelectedLogEntry => {
                f.write_str("la selección contiene una entrada de log duplicada")
            }
            Self::InvalidSelectedLogEntry => {
                f.write_str("la selección contiene un identificador de log con formato inválido")
            }
            Self::UnknownSelectedLogEntry => {
                f.write_str("la selección referencia una entrada de log inexistente en logs.json")
            }
            Self::InvalidReviewJson => {
                f.write_str("review.json no es UTF-8 válido o no tiene el formato esperado")
            }
            Self::UnsupportedReviewVersion => {
                f.write_str("review.json usa una versión de revisión no admitida")
            }
            Self::InvalidReview { field, reason } => {
                write!(f, "anotación de review inválida en '{field}': {reason}")
            }
            Self::ReviewSessionMismatch => {
                f.write_str("las anotaciones de review pertenecen a otra sesión")
            }
            Self::ReviewSessionDigestMismatch => {
                f.write_str("el resumen de la sesión no coincide con review.json")
            }
            Self::TooManySelectedScreenshots { max } => {
                write!(f, "se seleccionaron demasiadas capturas (máximo {max})")
            }
            Self::DuplicateSelectedScreenshot => {
                f.write_str("la selección contiene una captura duplicada")
            }
            Self::UnknownSelectedScreenshot => {
                f.write_str("la selección referencia una captura inexistente en el catálogo")
            }
            Self::TotalScreenshotBytesExceeded { max } => {
                write!(
                    f,
                    "las capturas seleccionadas superan el máximo agregado de {max} bytes"
                )
            }
            Self::InvalidPng => f.write_str("el archivo seleccionado no es un PNG válido"),
            Self::PngDimensionsMismatch => {
                f.write_str("las dimensiones del PNG no coinciden con el catálogo")
            }
            Self::PngSha256Mismatch => {
                f.write_str("el SHA-256 del PNG no coincide con el catálogo")
            }
            Self::PngDecodeLimitExceeded => {
                f.write_str("el PNG supera el límite de decodificación permitido")
            }
            Self::PrivacyRedactionFailed { reason } => {
                write!(
                    f,
                    "no se pudo censurar una captura seleccionada (motivo: {reason}); la exportación se bloqueó sin sustituirla por el original"
                )
            }
            Self::InvalidOutputParent => {
                f.write_str("el directorio de salida no es un directorio local regular")
            }
            Self::OutputAlreadyExists => {
                f.write_str("el paquete o ZIP de salida ya existe; no se sobrescribe")
            }
            Self::OutputInsideSource => {
                f.write_str("el directorio de salida no puede estar dentro del origen")
            }
            Self::Serialization => f.write_str("no se pudo serializar el paquete"),
            Self::ZipLimitExceeded => f.write_str("el paquete excede los límites del ZIP clásico"),
        }
    }
}

impl std::error::Error for IncidentError {}

impl From<std::io::Error> for IncidentError {
    fn from(_: std::io::Error) -> Self {
        Self::Io {
            operation: "archivo",
        }
    }
}
