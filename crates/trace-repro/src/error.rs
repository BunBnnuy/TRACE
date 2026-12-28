//! Errores estáticos y seguros de `trace-repro`.
//!
//! Ningún error incluye rutas locales, textos capturados, nombres UIA,
//! etiquetas, notas ni contenido de `steps.json`.

use std::fmt;

use trace_analysis::AnalysisError;

/// Error producido al validar el paquete, releer `steps.json`, construir el
/// plan o escribir sus archivos.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ReproError {
    /// La validación de integridad de `trace-analysis` rechazó el paquete.
    Package(AnalysisError),
    /// La raíz del paquete no es un directorio local regular.
    InvalidPackageRoot,
    /// Una ruta relativa del paquete no es segura.
    UnsafePackagePath,
    /// Faltó `manifest.json` al releerlo tras la validación inicial.
    ManifestMissing,
    /// `manifest.json` supera el máximo duro al releerlo.
    ManifestTooLarge {
        /// Máximo permitido en bytes.
        max: usize,
    },
    /// `manifest.json` cambió entre la validación inicial y la relectura.
    ManifestChanged,
    /// `manifest.json` no es JSON válido para la relectura acotada.
    InvalidManifestJson,
    /// `steps.json` no aparece en el manifiesto releído.
    StepsEntryMissing,
    /// `steps.json` falta al releerlo tras la validación inicial.
    StepsMissing,
    /// `steps.json` supera el máximo duro al releerlo.
    StepsTooLarge {
        /// Máximo permitido en bytes.
        max: usize,
    },
    /// El tamaño real de `steps.json` no coincide con el manifiesto.
    StepsSizeMismatch,
    /// El SHA-256 real de `steps.json` no coincide con el manifiesto.
    StepsSha256Mismatch,
    /// `steps.json` no es UTF-8/JSON válido o no cumple la forma esperada.
    InvalidStepsJson,
    /// `steps.json` incumple una comprobación defensiva del contrato.
    InvalidStepsContract {
        /// Campo lógico afectado.
        field: &'static str,
        /// Motivo estático.
        reason: &'static str,
    },
    /// Falló una operación de archivo o directorio en una etapa estática.
    Io {
        /// Etapa lógica, sin rutas.
        operation: &'static str,
    },
    /// El JSON del plan supera el límite duro.
    PlanJsonTooLarge {
        /// Máximo permitido en bytes.
        max: usize,
    },
    /// El Markdown del plan supera el límite duro.
    PlanMarkdownTooLarge {
        /// Máximo permitido en bytes.
        max: usize,
    },
    /// Falló la serialización del plan.
    Serialization,
    /// El directorio de salida no existe o no es un directorio local regular.
    InvalidOutputParent,
    /// El destino de salida está dentro del paquete original o es el paquete.
    OutputInsidePackage,
    /// El directorio o archivo de salida ya existe; no se sobrescribe.
    OutputAlreadyExists,
    /// El plan no declara el esquema/versión esperados.
    InvalidPlanSchema,
    /// El identificador de sesión del plan no es seguro para nombrar salida.
    InvalidPlanSessionId,
}

impl ReproError {
    /// Código ASCII estable para interfaces, registros y pruebas.
    pub const fn code(&self) -> &'static str {
        match self {
            Self::Package(error) => error.code(),
            Self::InvalidPackageRoot => "invalid_package_root",
            Self::UnsafePackagePath => "unsafe_package_path",
            Self::ManifestMissing => "manifest_missing",
            Self::ManifestTooLarge { .. } => "manifest_too_large",
            Self::ManifestChanged => "manifest_changed",
            Self::InvalidManifestJson => "invalid_manifest_json",
            Self::StepsEntryMissing => "steps_entry_missing",
            Self::StepsMissing => "steps_missing",
            Self::StepsTooLarge { .. } => "steps_too_large",
            Self::StepsSizeMismatch => "steps_size_mismatch",
            Self::StepsSha256Mismatch => "steps_sha256_mismatch",
            Self::InvalidStepsJson => "invalid_steps_json",
            Self::InvalidStepsContract { .. } => "invalid_steps_contract",
            Self::Io { .. } => "io_error",
            Self::PlanJsonTooLarge { .. } => "plan_json_too_large",
            Self::PlanMarkdownTooLarge { .. } => "plan_markdown_too_large",
            Self::Serialization => "serialization_error",
            Self::InvalidOutputParent => "invalid_output_parent",
            Self::OutputInsidePackage => "output_inside_package",
            Self::OutputAlreadyExists => "output_already_exists",
            Self::InvalidPlanSchema => "invalid_plan_schema",
            Self::InvalidPlanSessionId => "invalid_plan_session_id",
        }
    }
}

impl fmt::Display for ReproError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Package(error) => write!(f, "el paquete de incidente no es válido: {error}"),
            Self::InvalidPackageRoot => {
                f.write_str("la raíz del paquete no es un directorio local regular")
            }
            Self::UnsafePackagePath => {
                f.write_str("ruta del paquete no permitida por la política de rutas seguras")
            }
            Self::ManifestMissing => {
                f.write_str("falta manifest.json al releer la integridad del paquete")
            }
            Self::ManifestTooLarge { max } => {
                write!(f, "manifest.json supera el máximo de {max} bytes")
            }
            Self::ManifestChanged => {
                f.write_str("manifest.json cambió durante la generación del plan")
            }
            Self::InvalidManifestJson => {
                f.write_str("manifest.json no es JSON válido para la verificación acotada")
            }
            Self::StepsEntryMissing => f.write_str("steps.json no está listado en el manifiesto"),
            Self::StepsMissing => f.write_str("falta steps.json en el paquete"),
            Self::StepsTooLarge { max } => {
                write!(f, "steps.json supera el máximo de {max} bytes")
            }
            Self::StepsSizeMismatch => {
                f.write_str("el tamaño de steps.json no coincide con el manifiesto")
            }
            Self::StepsSha256Mismatch => {
                f.write_str("el SHA-256 de steps.json no coincide con el manifiesto")
            }
            Self::InvalidStepsJson => {
                f.write_str("steps.json no es UTF-8/JSON válido o no cumple la forma esperada")
            }
            Self::InvalidStepsContract { field, reason } => {
                write!(f, "steps.json inválido en '{field}': {reason}")
            }
            Self::Io { operation } => write!(f, "error de E/S en la etapa '{operation}'"),
            Self::PlanJsonTooLarge { max } => {
                write!(f, "el JSON del plan supera el máximo de {max} bytes")
            }
            Self::PlanMarkdownTooLarge { max } => {
                write!(f, "el Markdown del plan supera el máximo de {max} bytes")
            }
            Self::Serialization => f.write_str("no se pudo serializar el plan"),
            Self::InvalidOutputParent => {
                f.write_str("el destino de salida no es un directorio local regular existente")
            }
            Self::OutputInsidePackage => {
                f.write_str("el destino de salida está dentro del paquete original")
            }
            Self::OutputAlreadyExists => {
                f.write_str("el destino de salida ya existe y no se sobrescribe")
            }
            Self::InvalidPlanSchema => {
                f.write_str("el plan no declara el esquema o la versión esperados")
            }
            Self::InvalidPlanSessionId => {
                f.write_str("el identificador de sesión del plan no es seguro para la salida")
            }
        }
    }
}

impl std::error::Error for ReproError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::Package(error) => Some(error),
            _ => None,
        }
    }
}

impl From<AnalysisError> for ReproError {
    fn from(error: AnalysisError) -> Self {
        Self::Package(error)
    }
}
