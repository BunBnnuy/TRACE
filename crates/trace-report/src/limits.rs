//! Límites duros, nombres fijos y constantes de esquema de `trace-report`.
//!
//! Ninguno de estos valores es configurable por el llamador: acotan los
//! metadatos del proveedor, el tamaño de los artefactos generados y la
//! publicación junto al paquete.

/// Esquema del documento JSON de análisis de IA.
pub const REPORT_SCHEMA: &str = "trace-ai-analysis";
/// Versión única del esquema del documento JSON de análisis de IA.
pub const REPORT_SCHEMA_VERSION: &str = "1";

/// Nombre fijo del informe Markdown generado.
pub const MARKDOWN_FILE: &str = "AI_ANALYSIS.md";
/// Nombre fijo del documento JSON versionado generado.
pub const JSON_FILE: &str = "ai-analysis.json";

/// Prefijo del directorio nuevo que se publica junto al paquete.
pub const REPORT_DIRECTORY_PREFIX: &str = "trace-report-";

/// Máximo de caracteres del identificador declarado del proveedor.
pub const MAX_PROVIDER_ID_CHARS: usize = 64;
/// Máximo de caracteres del nombre o identificador declarado del modelo.
pub const MAX_MODEL_ID_CHARS: usize = 128;

/// Máximo de bytes UTF-8 del informe Markdown `AI_ANALYSIS.md`.
pub const MAX_REPORT_MARKDOWN_BYTES: usize = 2 * 1024 * 1024;
/// Máximo de bytes UTF-8 del documento JSON `ai-analysis.json`.
pub const MAX_REPORT_JSON_BYTES: usize = 2 * 1024 * 1024;
