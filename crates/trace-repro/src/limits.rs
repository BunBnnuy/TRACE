//! Límites duros, nombres fijos y umbrales del plan de reproducción.
//!
//! Ninguno de estos valores es configurable por el llamador: acotan la
//! lectura verificada de `steps.json`, el tamaño de los pasos, las imágenes
//! referenciadas, los textos capturados, las esperas sugeridas y la salida
//! JSON/Markdown.

/// Esquema del plan de reproducción declarativo.
pub const PLAN_SCHEMA: &str = "trace-repro-plan";
/// Versión única del esquema del plan de reproducción.
pub const PLAN_SCHEMA_VERSION: &str = "1";
/// Nombre fijo del archivo JSON de plan escrito por [`crate::write_reproduction_plan`].
pub const PLAN_JSON_FILE: &str = "reproduction-plan.json";
/// Nombre fijo del archivo Markdown de plan escrito por [`crate::write_reproduction_plan`].
pub const PLAN_MARKDOWN_FILE: &str = "reproduction-plan.md";

/// Máximo de bytes de `manifest.json` releído para verificar `steps.json`.
pub const MAX_MANIFEST_BYTES: usize = trace_analysis::MAX_MANIFEST_BYTES;
/// Máximo de bytes de `steps.json` releído con verificación de integridad.
pub const MAX_STEPS_BYTES: usize = trace_analysis::MAX_STEPS_BYTES;

/// Máximo de pasos de la línea temporal incluidos en el plan.
pub const MAX_PLAN_STEPS: usize = 256;
/// Máximo de imágenes de referencia incluidas en el catálogo del plan.
pub const MAX_PLAN_REFERENCE_IMAGES: usize = 256;
/// Máximo de incertidumbres incluidas en el plan.
pub const MAX_PLAN_UNCERTAINTIES: usize = 64;
/// Máximo de tamaños de ventana observados distintos incluidos en el plan.
pub const MAX_OBSERVED_TARGET_SIZES: usize = 16;
/// Máximo de caracteres conservados por cada texto capturado breve
/// (etiquetas, leyendas, nombres UIA, AutomationId y notas).
pub const MAX_UNTRUSTED_TEXT_CHARS: usize = 384;
/// Máximo de caracteres conservados para el esperado y el observado del tester.
pub const MAX_TESTER_TEXT_CHARS: usize = 4_000;
/// Espera máxima sugerida tras un paso, en milisegundos.
pub const MAX_SUGGESTED_WAIT_MS: u64 = 2_000;
/// Presupuesto total máximo de esperas sugeridas por plan, en milisegundos.
pub const MAX_TOTAL_SUGGESTED_WAIT_MS: u64 = 30_000;
/// Máximo de bytes del JSON compacto/pretty del plan.
pub const MAX_PLAN_JSON_BYTES: usize = 2 * 1024 * 1024;
/// Máximo de bytes de la versión Markdown del plan.
pub const MAX_PLAN_MARKDOWN_BYTES: usize = 2 * 1024 * 1024;
