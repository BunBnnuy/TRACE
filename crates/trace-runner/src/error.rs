//! Errores estáticos y seguros de `trace-runner`.
//!
//! Ningún error incluye rutas locales, variables de entorno, contenido del
//! contexto, fotografías, respuestas del modelo, salida del proceso ni
//! identificadores de evidencia. Solo contiene códigos, nombres lógicos y
//! contadores.

use std::fmt;

use trace_analysis::AnalysisError;

/// Error producido al seleccionar el ejecutable, aprobar la entrada, ejecutar
/// el proceso acotado o validar su respuesta.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RunnerError {
    /// La ruta del ejecutable no es absoluta o está vacía.
    InvalidExecutablePath,
    /// El ejecutable no es un archivo regular o es un enlace/punto de reanálisis.
    ExecutableNotRegular,
    /// El ejecutable no tiene cabecera nativa PE, ELF o Mach-O.
    ExecutableNotNative,
    /// No se pudo inspeccionar o leer el ejecutable para calcular su huella.
    ExecutableInspectionFailed,
    /// El ejecutable cambió respecto a la huella SHA-256 verificada al seleccionarlo.
    ExecutableChanged,
    /// Un límite de ejecución está fuera del rango permitido.
    InvalidLimits {
        /// Nombre lógico del límite afectado.
        limit: &'static str,
    },
    /// El CLI seleccionado no anuncia una opción requerida para el modo restringido.
    RestrictedOptionsMissing {
        /// Opción estática requerida que falta en la ayuda.
        option: &'static str,
    },
    /// El CLI oficial no permite garantizar un modo restringido sin
    /// herramientas ni acceso a proyecto/secretos; la ejecución real se bloquea.
    RestrictedModeUnavailable,
    /// El identificador de modelo solicitado no supera la validación estática.
    InvalidModel,
    /// El nivel de esfuerzo solicitado no es uno de los valores documentados.
    InvalidEffort,
    /// No se pudo codificar el mensaje de entrada del adaptador.
    RequestEncodingFailed,
    /// La entrada codificada para `stdin` supera el máximo permitido.
    StdinTooLarge {
        /// Máximo en bytes.
        max: usize,
    },
    /// El contexto serializado supera el máximo permitido.
    ContextTooLarge {
        /// Máximo en bytes.
        max: usize,
    },
    /// Se intentó aprobar más imágenes de las permitidas.
    TooManySelectedImages {
        /// Máximo permitido.
        max: usize,
    },
    /// Los bytes agregados de las imágenes seleccionadas superan el máximo.
    SelectedImageBytesExceeded {
        /// Máximo en bytes.
        max: usize,
    },
    /// Una imagen seleccionada no supera la reverificación de bytes/PNG.
    SelectedImageReverificationFailed {
        /// Motivo estático del rechazo.
        reason: &'static str,
    },
    /// Los metadatos de la imagen no coinciden con el contexto aprobado.
    ApprovedInputMismatch,
    /// Una imagen supera el máximo inline admitido por OpenCode.
    OpenCodeImageTooLarge {
        /// Máximo en bytes.
        max: usize,
    },
    /// Los bytes agregados de las imágenes superan el máximo inline de OpenCode.
    OpenCodeImagesTotalTooLarge {
        /// Máximo en bytes.
        max: usize,
    },
    /// El cuerpo JSON de la petición OpenCode supera el máximo permitido.
    OpenCodeRequestTooLarge {
        /// Máximo en bytes.
        max: usize,
    },
    /// Los datos de entrada del contrato OpenCode no son válidos.
    OpenCodeContractInvalid {
        /// Motivo estático del rechazo.
        reason: &'static str,
    },
    /// La respuesta HTTP de OpenCode no cumple el contrato estricto observado.
    OpenCodeResponseInvalid {
        /// Motivo estático del rechazo, sin contenido de la respuesta.
        reason: &'static str,
    },
    /// El flujo HTTP local de OpenCode recibió datos o destinos no válidos.
    OpenCodeFlowInvalid {
        /// Motivo estático del rechazo, sin contenido de la respuesta.
        reason: &'static str,
    },
    /// Falló el transporte HTTP local del flujo OpenCode.
    OpenCodeFlowTransportFailed,
    /// El flujo OpenCode agotó su plazo máximo.
    OpenCodeFlowTimedOut,
    /// La ejecución del flujo OpenCode fue cancelada.
    OpenCodeFlowCancelled,
    /// No se pudo limpiar (borrar) la sesión local de OpenCode.
    OpenCodeFlowCleanupFailed,
    /// El supervisor experimental de OpenCode rechazó el proceso o su identidad.
    OpenCodeSupervisorInvalid {
        /// Motivo estático del rechazo, sin contenido de la salida ni secretos.
        reason: &'static str,
    },
    /// Error seguro procedente de `trace-analysis`.
    Analysis(AnalysisError),
    /// No se pudo crear el entorno temporal mínimo.
    TempWorkspaceFailed,
    /// Falló una operación de archivo dentro del entorno temporal.
    TempIo {
        /// Etapa lógica de la operación.
        operation: &'static str,
    },
    /// No se pudo iniciar el proceso nativo.
    ProcessSpawnFailed,
    /// Falló la espera o finalización del proceso.
    ProcessWaitFailed,
    /// El proceso superó el tiempo máximo y fue terminado.
    ProcessTimedOut,
    /// La ejecución se canceló mediante el token proporcionado.
    ProcessCancelled,
    /// `stdout` o `stderr` superó su límite y el proceso fue terminado.
    ProcessOutputLimitExceeded {
        /// Flujo afectado (`stdout` o `stderr`).
        stream: &'static str,
        /// Máximo permitido en bytes.
        max: usize,
    },
    /// La comprobación previa `--help` terminó con código distinto de cero.
    HelpProcessFailed {
        /// Código de salida numérico, si existe.
        exit_code: Option<i32>,
    },
    /// El proceso de análisis terminó con código distinto de cero.
    ProcessFailed {
        /// Código de salida numérico, si existe.
        exit_code: Option<i32>,
    },
    /// El archivo de respuesta supera el límite permitido.
    ResponseTooLarge {
        /// Máximo permitido en bytes.
        max: usize,
    },
    /// El proceso no generó el archivo de mensaje final.
    ResponseMissing,
    /// El archivo de mensaje final no es un archivo regular.
    ResponseNotRegular,
    /// Falló la lectura del archivo de mensaje final.
    ResponseReadFailed,
    /// El sobre JSON de salida del CLI no cumple el formato estricto esperado.
    ResponseEnvelopeInvalid {
        /// Motivo estático del rechazo, sin contenido de la respuesta.
        reason: &'static str,
    },
}

impl RunnerError {
    /// Código ASCII estable para interfaces, registros y pruebas.
    pub const fn code(&self) -> &'static str {
        match self {
            Self::InvalidExecutablePath => "invalid_executable_path",
            Self::ExecutableNotRegular => "executable_not_regular",
            Self::ExecutableNotNative => "executable_not_native",
            Self::ExecutableInspectionFailed => "executable_inspection_failed",
            Self::ExecutableChanged => "executable_changed",
            Self::InvalidLimits { .. } => "invalid_limits",
            Self::RestrictedOptionsMissing { .. } => "restricted_options_missing",
            Self::RestrictedModeUnavailable => "restricted_mode_unavailable",
            Self::InvalidModel => "invalid_model",
            Self::InvalidEffort => "invalid_effort",
            Self::RequestEncodingFailed => "request_encoding_failed",
            Self::StdinTooLarge { .. } => "stdin_too_large",
            Self::ContextTooLarge { .. } => "context_too_large",
            Self::TooManySelectedImages { .. } => "too_many_selected_images",
            Self::SelectedImageBytesExceeded { .. } => "selected_image_bytes_exceeded",
            Self::SelectedImageReverificationFailed { .. } => {
                "selected_image_reverification_failed"
            }
            Self::ApprovedInputMismatch => "approved_input_mismatch",
            Self::OpenCodeImageTooLarge { .. } => "opencode_image_too_large",
            Self::OpenCodeImagesTotalTooLarge { .. } => "opencode_images_total_too_large",
            Self::OpenCodeRequestTooLarge { .. } => "opencode_request_too_large",
            Self::OpenCodeContractInvalid { .. } => "opencode_contract_invalid",
            Self::OpenCodeResponseInvalid { .. } => "opencode_response_invalid",
            Self::OpenCodeFlowInvalid { .. } => "opencode_flow_invalid",
            Self::OpenCodeFlowTransportFailed => "opencode_flow_transport_failed",
            Self::OpenCodeFlowTimedOut => "opencode_flow_timeout",
            Self::OpenCodeFlowCancelled => "opencode_flow_cancelled",
            Self::OpenCodeFlowCleanupFailed => "opencode_flow_cleanup_failed",
            Self::OpenCodeSupervisorInvalid { .. } => "opencode_supervisor_invalid",
            Self::Analysis(error) => error.code(),
            Self::TempWorkspaceFailed => "temp_workspace_failed",
            Self::TempIo { .. } => "temp_io_error",
            Self::ProcessSpawnFailed => "process_spawn_failed",
            Self::ProcessWaitFailed => "process_wait_failed",
            Self::ProcessTimedOut => "process_timed_out",
            Self::ProcessCancelled => "process_cancelled",
            Self::ProcessOutputLimitExceeded { .. } => "process_output_limit_exceeded",
            Self::HelpProcessFailed { .. } => "help_process_failed",
            Self::ProcessFailed { .. } => "process_failed",
            Self::ResponseTooLarge { .. } => "response_too_large",
            Self::ResponseMissing => "response_missing",
            Self::ResponseNotRegular => "response_not_regular",
            Self::ResponseReadFailed => "response_read_failed",
            Self::ResponseEnvelopeInvalid { .. } => "response_envelope_invalid",
        }
    }
}

impl From<AnalysisError> for RunnerError {
    fn from(error: AnalysisError) -> Self {
        Self::Analysis(error)
    }
}

impl fmt::Display for RunnerError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::InvalidExecutablePath => {
                f.write_str("la ruta del ejecutable debe ser absoluta y explícita")
            }
            Self::ExecutableNotRegular => {
                f.write_str("el ejecutable no es un archivo regular seguro")
            }
            Self::ExecutableNotNative => {
                f.write_str("el ejecutable no tiene formato nativo PE, ELF o Mach-O")
            }
            Self::ExecutableInspectionFailed => {
                f.write_str("no se pudo inspeccionar el ejecutable seleccionado")
            }
            Self::ExecutableChanged => {
                f.write_str("el ejecutable cambió después de la verificación SHA-256")
            }
            Self::InvalidLimits { limit } => write!(f, "límite de ejecución inválido: {limit}"),
            Self::RestrictedOptionsMissing { option } => write!(
                f,
                "ejecución bloqueada: el ejecutable no anuncia la opción restringida requerida {option}"
            ),
            Self::RestrictedModeUnavailable => f.write_str(
                "ejecución real bloqueada: el CLI oficial no permite garantizar un modo restringido sin herramientas ni acceso a proyecto o secretos",
            ),
            Self::InvalidModel => f.write_str("el identificador de modelo no es válido"),
            Self::InvalidEffort => {
                f.write_str("el nivel de esfuerzo no es uno de los valores documentados")
            }
            Self::RequestEncodingFailed => {
                f.write_str("no se pudo codificar el mensaje de entrada del adaptador")
            }
            Self::StdinTooLarge { max } => {
                write!(f, "la entrada por stdin supera el máximo de {max} bytes")
            }
            Self::ContextTooLarge { max } => {
                write!(f, "el contexto aprobado supera el máximo de {max} bytes")
            }
            Self::TooManySelectedImages { max } => {
                write!(f, "se aprobaron más de {max} imágenes seleccionadas")
            }
            Self::SelectedImageBytesExceeded { max } => {
                write!(f, "las imágenes aprobadas superan el máximo de {max} bytes")
            }
            Self::SelectedImageReverificationFailed { reason } => {
                write!(f, "la imagen seleccionada no superó la reverificación: {reason}")
            }
            Self::ApprovedInputMismatch => {
                f.write_str("la imagen seleccionada no coincide con el contexto aprobado")
            }
            Self::OpenCodeImageTooLarge { max } => {
                write!(f, "la imagen supera el máximo inline de OpenCode de {max} bytes")
            }
            Self::OpenCodeImagesTotalTooLarge { max } => {
                write!(f, "las imágenes superan el máximo inline agregado de OpenCode de {max} bytes")
            }
            Self::OpenCodeRequestTooLarge { max } => {
                write!(f, "la petición OpenCode supera el máximo de {max} bytes")
            }
            Self::OpenCodeContractInvalid { reason } => {
                write!(f, "contrato de petición OpenCode inválido: {reason}")
            }
            Self::OpenCodeResponseInvalid { reason } => {
                write!(f, "respuesta OpenCode inválida: {reason}")
            }
            Self::OpenCodeFlowInvalid { reason } => {
                write!(f, "flujo OpenCode inválido: {reason}")
            }
            Self::OpenCodeFlowTransportFailed => {
                f.write_str("falló el transporte HTTP local del flujo OpenCode")
            }
            Self::OpenCodeFlowTimedOut => {
                f.write_str("el flujo OpenCode superó el plazo máximo permitido")
            }
            Self::OpenCodeFlowCancelled => f.write_str("el flujo OpenCode fue cancelado"),
            Self::OpenCodeFlowCleanupFailed => {
                f.write_str("no se pudo limpiar la sesión local de OpenCode")
            }
            Self::OpenCodeSupervisorInvalid { reason } => {
                write!(f, "supervisor experimental de OpenCode inválido: {reason}")
            }
            Self::Analysis(error) => write!(f, "validación de trace-analysis fallida: {error}"),
            Self::TempWorkspaceFailed => {
                f.write_str("no se pudo crear el entorno temporal mínimo")
            }
            Self::TempIo { operation } => {
                write!(f, "error de E/S temporal en la etapa '{operation}'")
            }
            Self::ProcessSpawnFailed => f.write_str("no se pudo iniciar el proceso nativo"),
            Self::ProcessWaitFailed => f.write_str("falló la espera del proceso nativo"),
            Self::ProcessTimedOut => f.write_str("el proceso superó el tiempo máximo permitido"),
            Self::ProcessCancelled => f.write_str("la ejecución fue cancelada"),
            Self::ProcessOutputLimitExceeded { stream, max } => {
                write!(f, "el flujo {stream} superó el máximo de {max} bytes")
            }
            Self::HelpProcessFailed { exit_code } => match exit_code {
                Some(code) => write!(
                    f,
                    "la comprobación previa --help del CLI terminó con código {code}"
                ),
                None => f.write_str(
                    "la comprobación previa --help del CLI terminó sin código de salida",
                ),
            },
            Self::ProcessFailed { exit_code } => match exit_code {
                Some(code) => write!(f, "el proceso terminó con código {code}"),
                None => f.write_str("el proceso terminó sin código de salida"),
            },
            Self::ResponseTooLarge { max } => {
                write!(f, "la respuesta supera el máximo de {max} bytes")
            }
            Self::ResponseMissing => f.write_str("el proceso no generó el mensaje final"),
            Self::ResponseNotRegular => {
                f.write_str("el mensaje final no es un archivo regular seguro")
            }
            Self::ResponseReadFailed => f.write_str("no se pudo leer el mensaje final"),
            Self::ResponseEnvelopeInvalid { reason } => {
                write!(f, "el sobre de salida del CLI no es válido: {reason}")
            }
        }
    }
}

impl std::error::Error for RunnerError {}
