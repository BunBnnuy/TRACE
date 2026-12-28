//! Límites duros y nombres fijos del paquete de incidente.
//!
//! Estos valores acotan la lectura de origen, la selección de capturas y el
//! contenido generado. No son configurables por el llamador.

/// Máximo de capturas PNG que pueden seleccionarse explícitamente.
pub const MAX_SELECTED_SCREENSHOTS: usize = 500;
/// Máximo de bytes de `session.json` en el bundle de origen.
pub const MAX_SESSION_JSON_BYTES: usize = 32 * 1024 * 1024;
/// Máximo de bytes de `review.json` en el bundle de origen.
pub const MAX_REVIEW_JSON_BYTES: usize = 8 * 1024 * 1024;
/// Máximo de bytes de cada PNG seleccionado.
pub const MAX_SCREENSHOT_BYTES: usize = 32 * 1024 * 1024;
/// Máximo de bytes agregados de los PNG seleccionados.
pub const MAX_TOTAL_SCREENSHOT_BYTES: usize = 128 * 1024 * 1024;
/// Máximo de bytes decodificados al validar un PNG.
pub const MAX_DECODED_PNG_BYTES: usize = 128 * 1024 * 1024;
/// Máximo de bytes de `logs.json` en el bundle de origen.
pub const MAX_SAVED_LOGS_BYTES: usize = 32 * 1024 * 1024;
/// Máximo de entradas de log que pueden seleccionarse explícitamente.
pub const MAX_SELECTED_LOG_ENTRIES: usize = 10_000;
/// Máximo de caracteres de un identificador opaco de entrada de log.
pub const MAX_LOG_ENTRY_ID_CHARS: usize = 128;
/// Máximo de eventos correlacionados admitidos por entrada guardada.
pub const MAX_SAVED_CORRELATIONS_PER_ENTRY: usize = 10_000;
/// Versión única del formato persistido `logs.json` admitido.
pub const SAVED_LOGS_VERSION: &str = "1";
/// Máximo de marcas de bug admitidas en las anotaciones de review.
pub const MAX_REVIEW_MARKERS: usize = 10_000;
/// Máximo de caracteres de la nota breve de una marca de bug.
pub const REVIEW_BUG_NOTE_MAX_CHARS: usize = 280;
/// Versión única del formato persistido `review.json` admitido.
pub const REVIEW_VERSION: &str = "1";

/// Nombre del informe de incidente dentro del paquete.
pub const BUG_REPORT_FILE: &str = "BUG_REPORT.md";
/// Nombre de la guía de reproducción dentro del paquete.
pub const REPRODUCTION_FILE: &str = "REPRODUCTION.md";
/// Nombre de las instrucciones para agentes dentro del paquete.
pub const AGENT_INSTRUCTIONS_FILE: &str = "AGENT_INSTRUCTIONS.md";
/// Nombre de los pasos declarativos dentro del paquete.
pub const STEPS_FILE: &str = "steps.json";
/// Nombre del manifiesto de integridad dentro del paquete.
pub const MANIFEST_FILE: &str = "manifest.json";
/// Nombre del JSON filtrado con las entradas de log seleccionadas.
pub const FILTERED_LOGS_FILE: &str = "filtered-logs.json";
/// Nombre de las referencias Markdown de las entradas de log seleccionadas.
pub const LOG_REFERENCES_FILE: &str = "LOG_REFERENCES.md";

/// Esquema propio del JSON filtrado de logs del paquete.
pub const LOGS_SCHEMA: &str = "trace-incident-logs";
/// Versión del esquema propio del JSON filtrado de logs.
pub const LOGS_SCHEMA_VERSION: &str = "1";
/// Esquema propio de los pasos declarativos; no es un esquema de JUMP.
pub const STEPS_SCHEMA: &str = "trace-incident-steps";
/// Versión del esquema propio de pasos declarativos.
pub const STEPS_SCHEMA_VERSION: &str = "1";
/// Esquema del manifiesto de integridad del paquete.
pub const MANIFEST_SCHEMA: &str = "trace-incident-manifest";
/// Versión del manifiesto de integridad del paquete.
pub const MANIFEST_VERSION: &str = "1";
/// Esquema del paquete local.
pub const PACKAGE_SCHEMA: &str = "trace-incident-package";
