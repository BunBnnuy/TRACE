//! Errores estáticos y acotados de `trace-mcp`.
//!
//! Ningún error incluye la ruta del paquete, rutas internas, el selector
//! recibido, textos capturados, mensajes de log ni detalles crudos de
//! serialización o de E/S. Las interfaces MCP reciben códigos ASCII estables
//! y mensajes breves definidos por la biblioteca.

use std::fmt;

use trace_analysis::AnalysisError;
use trace_repro::ReproError;

/// Error de sintaxis de la línea de comandos de inicio.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CliError {
    /// Falta la opción obligatoria `--package`.
    MissingPackage,
    /// `--package` se indicó más de una vez.
    DuplicatePackage,
    /// Se recibió una opción desconocida.
    UnknownOption,
    /// Una opción que requiere valor no lo recibió.
    MissingOptionValue,
    /// Una opción recibió un valor vacío.
    EmptyOptionValue,
    /// Un valor de opción de identificación no es UTF-8 válido.
    InvalidOptionValue,
    /// Se recibió un argumento posicional no admitido.
    UnexpectedPositional,
}

impl CliError {
    /// Código ASCII estable.
    pub const fn code(self) -> &'static str {
        match self {
            Self::MissingPackage => "missing_package",
            Self::DuplicatePackage => "duplicate_package",
            Self::UnknownOption => "unknown_option",
            Self::MissingOptionValue => "missing_option_value",
            Self::EmptyOptionValue => "empty_option_value",
            Self::InvalidOptionValue => "invalid_option_value",
            Self::UnexpectedPositional => "unexpected_positional_argument",
        }
    }

    /// Mensaje fijo en español.
    pub const fn message(self) -> &'static str {
        match self {
            Self::MissingPackage => "falta la opción obligatoria --package <ruta>",
            Self::DuplicatePackage => "la opción --package solo puede indicarse una vez",
            Self::UnknownOption => "opción no reconocida; use --help para ver el uso",
            Self::MissingOptionValue => "una opción requiere un valor",
            Self::EmptyOptionValue => "una opción recibió un valor vacío",
            Self::InvalidOptionValue => {
                "el valor de una opción de identificación no es UTF-8 válido"
            }
            Self::UnexpectedPositional => "no se admiten argumentos posicionales",
        }
    }
}

impl fmt::Display for CliError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.message())
    }
}

impl std::error::Error for CliError {}

/// Error de arranque al interpretar opciones o cargar la instantánea del
/// paquete seleccionado.
#[derive(Debug)]
pub enum StartupError {
    /// La línea de comandos no es válida.
    Cli(CliError),
    /// La validación de `trace-analysis`, la selección explícita o la carga de
    /// una imagen autorizada fue rechazada.
    Analysis(AnalysisError),
    /// La construcción validada del plan de reproducción fue rechazada.
    Repro(ReproError),
    /// El paquete cambió entre la validación de `trace-analysis` y la del plan.
    PackageChanged,
    /// No se pudo serializar la instantánea saneada.
    Serialization,
    /// La instantánea del plan no tiene la forma esperada.
    InvalidPlanSnapshot,
}

impl StartupError {
    /// Código ASCII estable.
    pub fn code(&self) -> &'static str {
        match self {
            Self::Cli(error) => error.code(),
            Self::Analysis(error) => error.code(),
            Self::Repro(error) => error.code(),
            Self::PackageChanged => "package_changed",
            Self::Serialization => "serialization_error",
            Self::InvalidPlanSnapshot => "invalid_plan_snapshot",
        }
    }
}

impl fmt::Display for StartupError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Cli(error) => error.fmt(f),
            Self::Analysis(error) => error.fmt(f),
            Self::Repro(error) => error.fmt(f),
            Self::PackageChanged => {
                f.write_str("el paquete cambió entre las validaciones de arranque")
            }
            Self::Serialization => f.write_str("no se pudo preparar la instantánea del servidor"),
            Self::InvalidPlanSnapshot => {
                f.write_str("la instantánea del plan no tiene la forma esperada")
            }
        }
    }
}

impl std::error::Error for StartupError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::Cli(error) => Some(error),
            Self::Analysis(error) => Some(error),
            Self::Repro(error) => Some(error),
            _ => None,
        }
    }
}

impl From<CliError> for StartupError {
    fn from(error: CliError) -> Self {
        Self::Cli(error)
    }
}

impl From<AnalysisError> for StartupError {
    fn from(error: AnalysisError) -> Self {
        Self::Analysis(error)
    }
}

impl From<ReproError> for StartupError {
    fn from(error: ReproError) -> Self {
        Self::Repro(error)
    }
}

/// Error de una herramienta MCP. Se devuelve como resultado de herramienta
/// con `isError: true` y un objeto `error` de código y mensaje estáticos.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum QueryError {
    /// Argumentos ausentes, desconocidos, con tipo incorrecto o combinación no
    /// permitida.
    InvalidArguments,
    /// `limit` está fuera del rango permitido.
    InvalidLimit,
    /// `offset` supera el total disponible.
    OffsetOutOfRange,
    /// El selector de evidencia tiene formato inválido o un prefijo no admitido.
    InvalidSelector,
    /// La evidencia solicitada no existe en la instantánea.
    EvidenceNotFound,
    /// El evento existe en el paquete, pero quedó fuera del plan acotado.
    EvidenceNotInPlan,
    /// La imagen o entrada de log no fue autorizada explícitamente por ID al
    /// iniciar, o el ID no está entre los autorizados.
    AuthorizationRequired,
    /// La respuesta JSON supera el límite duro del servidor.
    ResponseTooLarge,
    /// Fallo interno sin detalles hacia el cliente.
    Internal,
}

impl QueryError {
    /// Código ASCII estable para el cliente MCP.
    pub const fn code(self) -> &'static str {
        match self {
            Self::InvalidArguments => "invalid_arguments",
            Self::InvalidLimit => "invalid_limit",
            Self::OffsetOutOfRange => "offset_out_of_range",
            Self::InvalidSelector => "invalid_selector",
            Self::EvidenceNotFound => "evidence_not_found",
            Self::EvidenceNotInPlan => "evidence_not_in_plan",
            Self::AuthorizationRequired => "authorization_required",
            Self::ResponseTooLarge => "response_too_large",
            Self::Internal => "internal_error",
        }
    }

    /// Mensaje fijo en español, sin datos de la petición.
    pub const fn message(self) -> &'static str {
        match self {
            Self::InvalidArguments => "los argumentos no cumplen el esquema de la herramienta",
            Self::InvalidLimit => "limit está fuera del rango permitido para esta herramienta",
            Self::OffsetOutOfRange => "offset supera el total de elementos disponibles",
            Self::InvalidSelector => "el selector de evidencia no tiene un formato admitido",
            Self::EvidenceNotFound => "la evidencia solicitada no existe en la instantánea",
            Self::EvidenceNotInPlan => {
                "el evento existe en el paquete pero no está incluido en el plan acotado"
            }
            Self::AuthorizationRequired => {
                "la imagen o entrada de log requiere autorización explícita por ID al iniciar"
            }
            Self::ResponseTooLarge => {
                "la respuesta supera el límite de tamaño; use paginación o una sección del plan"
            }
            Self::Internal => "no se pudo preparar la respuesta",
        }
    }
}

impl fmt::Display for QueryError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}: {}", self.code(), self.message())
    }
}

impl std::error::Error for QueryError {}

/// Error del bucle MCP stdio, sin detalles del transporte.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ServeError {
    /// El cliente no completó la inicialización MCP o la conexión se cerró
    /// antes de hacerlo.
    Initialize,
    /// El servicio MCP terminó por un fallo interno o del transporte.
    Runtime,
}

impl ServeError {
    /// Código ASCII estable.
    pub const fn code(self) -> &'static str {
        match self {
            Self::Initialize => "mcp_initialize_failed",
            Self::Runtime => "mcp_runtime_failed",
        }
    }

    /// Mensaje fijo en español.
    pub const fn message(self) -> &'static str {
        match self {
            Self::Initialize => "no se completó la inicialización MCP por stdio",
            Self::Runtime => "el servidor MCP por stdio terminó con un error",
        }
    }
}

impl fmt::Display for ServeError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.message())
    }
}

impl std::error::Error for ServeError {}
