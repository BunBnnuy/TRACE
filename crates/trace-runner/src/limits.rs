//! Límites duros, constantes verificadas y valores por defecto del runner.
//!
//! Todos los límites son cotas superiores no negociables: el llamador puede
//! pedir valores más pequeños en [`RunLimits`], pero no superar estos máximos.

use std::time::Duration;

use crate::error::RunnerError;

/// Versión exacta del CLI oficial de Codex verificada localmente con `--version`.
pub const VERIFIED_CODEX_CLI_VERSION: &str = "codex-cli 0.180.0";

/// Versión exacta de Claude Code CLI verificada localmente con `--version`.
pub const VERIFIED_CLAUDE_CLI_VERSION: &str = "2.1.347 (Claude Code)";

/// Tiempo máximo de pared permitido para una ejecución de análisis.
pub const MAX_WALL_TIMEOUT: Duration = Duration::from_secs(600);
/// Tiempo máximo de pared por defecto, adecuado para un análisis con imágenes.
pub const DEFAULT_WALL_TIMEOUT: Duration = Duration::from_secs(180);
/// Tiempo mínimo de pared admitido (permite cancelación y pruebas acotadas).
pub const MIN_WALL_TIMEOUT: Duration = Duration::from_millis(100);

/// Tiempo máximo para comprobar en tiempo de ejecución la ayuda del CLI seleccionado.
pub const CLAUDE_HELP_TIMEOUT: Duration = Duration::from_secs(10);
/// Máximo de bytes leídos de la salida de `--help` durante la comprobación.
pub const MAX_CLAUDE_HELP_BYTES: usize = 256 * 1024;
/// Máximo de bytes contados de `stderr` durante la comprobación de ayuda.
pub const MAX_CLAUDE_HELP_STDERR_BYTES: usize = 64 * 1024;
/// Máximo absoluto de bytes del mensaje `stream-json` enviado por `stdin`
/// a Claude Code (contexto aprobado más imágenes PNG en base64).
pub const MAX_CLAUDE_STDIN_BYTES: usize = 96 * 1024 * 1024;

/// Máximo absoluto de bytes capturados de `stdout`.
///
/// El flujo `stream-json` repite la respuesta estructurada en los eventos
/// `assistant` y `result` (`result` y `structured_output`); una respuesta
/// válida de 64 KiB puede ocupar varias centenas de KiB con escapes JSON.
pub const MAX_STDOUT_BYTES_LIMIT: usize = 2 * 1024 * 1024;
/// Máximo absoluto de bytes capturados de `stderr`.
pub const MAX_STDERR_BYTES_LIMIT: usize = 256 * 1024;
/// Captura por defecto de `stdout` (acotada; nunca se registra).
///
/// 1 MiB deja holgura para una respuesta válida de 64 KiB repetida en el
/// flujo NDJSON de Claude Code sin relajar las cotas duras.
pub const DEFAULT_MAX_STDOUT_BYTES: usize = 1024 * 1024;
/// Captura por defecto de `stderr` (solo se cuenta; nunca se registra).
pub const DEFAULT_MAX_STDERR_BYTES: usize = 128 * 1024;

/// Máximo de bytes del mensaje final JSON del modelo.
///
/// Coincide con el límite de respuesta de `trace-analysis`.
pub const MAX_RESPONSE_BYTES: usize = trace_analysis::MAX_RESPONSE_BYTES;

/// Máximo de bytes del contexto aprobado enviado por `stdin`.
pub const MAX_PROMPT_BYTES: usize = trace_analysis::MAX_CONTEXT_JSON_BYTES;

/// Límites de ejecución configurables dentro de cotas duras.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RunLimits {
    /// Tiempo máximo de pared para el proceso completo.
    pub wall_timeout: Duration,
    /// Máximo de bytes leídos de `stdout` antes de cancelar el proceso.
    pub max_stdout_bytes: usize,
    /// Máximo de bytes leídos de `stderr` antes de cancelar el proceso.
    pub max_stderr_bytes: usize,
    /// Máximo de bytes del archivo de mensaje final JSON.
    pub max_response_bytes: usize,
}

impl Default for RunLimits {
    fn default() -> Self {
        Self {
            wall_timeout: DEFAULT_WALL_TIMEOUT,
            max_stdout_bytes: DEFAULT_MAX_STDOUT_BYTES,
            max_stderr_bytes: DEFAULT_MAX_STDERR_BYTES,
            max_response_bytes: MAX_RESPONSE_BYTES,
        }
    }
}

impl RunLimits {
    /// Crea unos límites con los valores por defecto.
    pub fn new() -> Self {
        Self::default()
    }

    /// Comprueba que todos los límites están dentro de las cotas duras.
    pub fn validate(&self) -> Result<(), RunnerError> {
        if self.wall_timeout < MIN_WALL_TIMEOUT {
            return Err(RunnerError::InvalidLimits {
                limit: "wall_timeout_min",
            });
        }
        if self.wall_timeout > MAX_WALL_TIMEOUT {
            return Err(RunnerError::InvalidLimits {
                limit: "wall_timeout_max",
            });
        }
        if self.max_stdout_bytes == 0 || self.max_stdout_bytes > MAX_STDOUT_BYTES_LIMIT {
            return Err(RunnerError::InvalidLimits {
                limit: "max_stdout_bytes",
            });
        }
        if self.max_stderr_bytes == 0 || self.max_stderr_bytes > MAX_STDERR_BYTES_LIMIT {
            return Err(RunnerError::InvalidLimits {
                limit: "max_stderr_bytes",
            });
        }
        if self.max_response_bytes == 0 || self.max_response_bytes > MAX_RESPONSE_BYTES {
            return Err(RunnerError::InvalidLimits {
                limit: "max_response_bytes",
            });
        }
        Ok(())
    }
}
