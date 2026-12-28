//! Límites duros, nombres de herramientas y esquemas del servidor MCP.
//!
//! Ninguno de estos valores es configurable por el cliente MCP. Las
//! herramientas solo consultan la instantánea validada al iniciar y rechazan
//! argumentos o resultados que superen estos límites.

/// Nombre del servidor MCP.
pub const SERVER_NAME: &str = "trace-mcp";
/// Versión del servidor MCP.
pub const SERVER_VERSION: &str = env!("CARGO_PKG_VERSION");

/// Esquema de la respuesta de `trace_summary`.
pub const SUMMARY_SCHEMA: &str = "trace-mcp-summary";
/// Esquema de la respuesta de `trace_steps`.
pub const STEPS_SCHEMA: &str = "trace-mcp-steps";
/// Esquema de la respuesta de `trace_evidence`.
pub const EVIDENCE_SCHEMA: &str = "trace-mcp-evidence";
/// Esquema de las vistas parciales del plan de reproducción.
pub const PLAN_VIEW_SCHEMA: &str = "trace-repro-plan-view";
/// Versión de los esquemas de respuesta propios de `trace-mcp`.
pub const OUTPUT_SCHEMA_VERSION: &str = "1";

/// Nombre de la herramienta de resumen del paquete.
pub const TOOL_SUMMARY: &str = "trace_summary";
/// Nombre de la herramienta de pasos paginados.
pub const TOOL_STEPS: &str = "trace_steps";
/// Nombre de la herramienta de evidencia por selector.
pub const TOOL_EVIDENCE: &str = "trace_evidence";
/// Nombre de la herramienta del plan de reproducción declarativo.
pub const TOOL_REPRODUCTION_PLAN: &str = "trace_reproduction_plan";

/// Máximo de bytes de una línea JSON-RPC de entrada (una petición o
/// notificación MCP completa).
pub const MAX_REQUEST_LINE_BYTES: usize = 64 * 1024;
/// Máximo de bytes del JSON serializado de una respuesta estructurada.
///
/// El resultado MCP incluye el JSON como texto y como `structuredContent`, por
/// lo que el frame de salida puede duplicar aproximadamente este tamaño.
pub const MAX_JSON_RESPONSE_BYTES: usize = 256 * 1024;
/// Máximo de pasos devueltos por página en `trace_steps`.
pub const MAX_STEPS_PAGE_SIZE: usize = 25;
/// Máximo de pasos devueltos por página en la sección `steps` del plan.
pub const MAX_PLAN_STEPS_PAGE_SIZE: usize = 25;
/// Tamaño de página por defecto de `trace_steps`.
pub const DEFAULT_STEPS_PAGE_SIZE: usize = 10;
/// Tamaño de página por defecto de la sección `steps` del plan.
pub const DEFAULT_PLAN_STEPS_PAGE_SIZE: usize = 10;
/// Máximo de bytes PNG en bruto que `trace_evidence` incluye como contenido
/// de imagen MCP. Las imágenes autorizadas más grandes solo devuelven sus
/// metadatos verificados y una omisión explícita del payload.
pub const MAX_INLINE_IMAGE_BYTES: usize = 2 * 1024 * 1024;
/// Máximo de bytes UTF-8 de un selector de evidencia.
pub const MAX_SELECTOR_BYTES: usize = 160;
/// Máximo de caracteres de la parte del identificador de un selector después
/// de `event:`, `image:`, `log:` o `annotation:`.
pub const MAX_SELECTOR_ID_CHARS: usize = 140;
/// Máximo de incertidumbres estructuradas incluidas en `trace_summary`.
pub const MAX_SUMMARY_UNCERTAINTIES: usize = 32;
