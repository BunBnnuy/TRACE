//! Límites duros, nombres fijos y esquemas del análisis de paquetes.
//!
//! Ninguno de estos valores es configurable por el llamador: acotan la
//! lectura del paquete, las selecciones explícitas, el contexto generado y
//! la respuesta del modelo.

/// Nombre del manifiesto de integridad dentro del paquete.
pub const MANIFEST_FILE: &str = "manifest.json";
/// Nombre de los pasos declarativos dentro del paquete.
pub const STEPS_FILE: &str = "steps.json";
/// Nombre del JSON filtrado de logs dentro del paquete.
pub const FILTERED_LOGS_FILE: &str = "filtered-logs.json";
/// Nombre de las referencias Markdown de logs dentro del paquete.
pub const LOG_REFERENCES_FILE: &str = "LOG_REFERENCES.md";
/// Nombre del informe de incidente dentro del paquete.
pub const BUG_REPORT_FILE: &str = "BUG_REPORT.md";
/// Nombre de la guía de reproducción dentro del paquete.
pub const REPRODUCTION_FILE: &str = "REPRODUCTION.md";
/// Nombre de las instrucciones fijas del paquete.
pub const AGENT_INSTRUCTIONS_FILE: &str = "AGENT_INSTRUCTIONS.md";

/// Esquema del manifiesto de integridad del paquete.
pub const MANIFEST_SCHEMA: &str = "trace-incident-manifest";
/// Versión única del manifiesto admitida.
pub const MANIFEST_VERSION: &str = "1";
/// Esquema del paquete local.
pub const PACKAGE_SCHEMA: &str = "trace-incident-package";
/// Esquema de los pasos declarativos del paquete.
pub const STEPS_SCHEMA: &str = "trace-incident-steps";
/// Versión única de `steps.json` admitida.
pub const STEPS_SCHEMA_VERSION: &str = "1";
/// Esquema del JSON filtrado de logs del paquete.
pub const LOGS_SCHEMA: &str = "trace-incident-logs";
/// Versión única de `filtered-logs.json` admitida.
pub const LOGS_SCHEMA_VERSION: &str = "1";
/// Versión única de la selección guardada de logs admitida.
pub const SAVED_LOGS_VERSION: &str = "1";

/// Esquema del contexto estructurado generado para modelos.
pub const ANALYSIS_INPUT_SCHEMA: &str = "trace-analysis-model-input";
/// Versión del contexto estructurado generado para modelos.
pub const ANALYSIS_INPUT_SCHEMA_VERSION: &str = "1";
/// Esquema de la respuesta JSON esperada del modelo.
pub const RESPONSE_SCHEMA: &str = "trace-analysis-response";
/// Versión de la respuesta JSON esperada del modelo.
pub const RESPONSE_SCHEMA_VERSION: &str = "1";

/// Máximo de bytes de `manifest.json`.
pub const MAX_MANIFEST_BYTES: usize = 4 * 1024 * 1024;
/// Máximo de bytes de `steps.json`.
pub const MAX_STEPS_BYTES: usize = 16 * 1024 * 1024;
/// Máximo de bytes de `filtered-logs.json`.
pub const MAX_FILTERED_LOGS_BYTES: usize = 32 * 1024 * 1024;
/// Máximo de bytes de cada documento Markdown del paquete.
pub const MAX_MARKDOWN_BYTES: usize = 4 * 1024 * 1024;
/// Máximo de bytes de cada PNG del paquete.
pub const MAX_IMAGE_FILE_BYTES: usize = 32 * 1024 * 1024;
/// Máximo de bytes agregados de todos los archivos del paquete.
pub const MAX_PACKAGE_BYTES: usize = 192 * 1024 * 1024;
/// Máximo de archivos listados en el manifiesto.
pub const MAX_PACKAGE_FILES: usize = 1024;
/// Máximo de entradas (archivos y directorios) inventariadas en el paquete.
pub const MAX_PACKAGE_ENTRIES: usize = 2048;
/// Máximo de eventos de la línea temporal en `steps.json`.
pub const MAX_TIMELINE_EVENTS: usize = 10_000;
/// Máximo de capturas seleccionadas en la exportación reflejadas en `steps.json`.
pub const MAX_SELECTED_EXPORT_SCREENSHOTS: usize = 500;
/// Máximo de entradas de log en `filtered-logs.json`.
pub const MAX_LOG_ENTRIES: usize = 10_000;
/// Máximo de correlaciones por entrada de log en `filtered-logs.json`.
pub const MAX_LOG_CORRELATIONS_PER_ENTRY: usize = 10_000;
/// Máximo de caracteres de identificadores del contrato de evidencia.
pub const MAX_IDENTIFIER_CHARS: usize = 64;
/// Máximo de caracteres de rutas relativas del paquete.
pub const MAX_RELATIVE_PATH_CHARS: usize = 240;
/// Máximo de segmentos de una ruta relativa del paquete.
pub const MAX_PATH_SEGMENTS: usize = 16;
/// Máximo de caracteres de un segmento de ruta relativa.
pub const MAX_PATH_SEGMENT_CHARS: usize = 80;
/// Máximo de caracteres de un identificador opaco de entrada de log.
pub const MAX_LOG_ENTRY_ID_CHARS: usize = 128;
/// Máximo de caracteres de un mensaje de log admitido por la política guardada.
pub const HARD_MAX_LOG_MESSAGE_CHARS: usize = 2_000;
/// Máximo de caracteres de una etiqueta correlacionada admitida.
pub const MAX_EVIDENCE_LABEL_CHARS: usize = 200;
/// Máximo de caracteres de los textos libres de review (`expected`/`observed`).
pub const MAX_REVIEW_LONG_TEXT_CHARS: usize = 4_000;
/// Máximo de caracteres de una nota de marca de bug.
pub const MAX_REVIEW_BUG_NOTE_CHARS: usize = 280;
/// Máximo de eventos marcados como bug admitidos en `steps.json`.
pub const MAX_REVIEW_MARKERS: usize = 10_000;
/// Máximo de caracteres de etiquetas y leyendas admitido por `trace-evidence`.
pub const MAX_LABEL_CHARS: usize = 400;
/// Máximo de caracteres de campos cortos UIA.
pub const MAX_FIELD_CHARS: usize = 240;
/// Máximo de extensión de geometría UIA.
pub const MAX_UIA_EXTENT: u32 = 100_000;
/// Lado máximo de una imagen PNG.
pub const MAX_IMAGE_DIMENSION: u32 = 32_768;
/// Máximo de bytes decodificados de un PNG.
pub const MAX_DECODED_PNG_BYTES: usize = 128 * 1024 * 1024;

/// Máximo de imágenes seleccionables explícitamente para la vista previa.
pub const MAX_SELECTED_IMAGES: usize = 16;
/// Máximo de entradas de log seleccionables explícitamente para la vista previa.
pub const MAX_SELECTED_LOG_ENTRIES: usize = 32;
/// Máximo de bytes agregados de las imágenes seleccionadas para la vista previa.
pub const MAX_SELECTED_IMAGE_BYTES_TOTAL: usize = 64 * 1024 * 1024;
/// Máximo de eventos de la línea temporal incluidos en el contexto.
pub const MAX_CONTEXT_TIMELINE_EVENTS: usize = 96;
/// Máximo de caracteres de cada texto no confiable incluido en el contexto.
pub const MAX_UNTRUSTED_TEXT_CHARS: usize = 384;
/// Máximo de correlaciones incluidas por entrada de log en el contexto.
pub const MAX_CONTEXT_CORRELATIONS_PER_LOG: usize = 8;
/// Máximo de bytes del JSON compacto del contexto generado.
pub const MAX_CONTEXT_JSON_BYTES: usize = 1024 * 1024;

/// Máximo de bytes de la respuesta JSON del modelo.
pub const MAX_RESPONSE_BYTES: usize = 64 * 1024;
/// Máximo de caracteres del resumen de la respuesta.
pub const MAX_RESPONSE_SUMMARY_CHARS: usize = 4_000;
/// Máximo de hallazgos en la respuesta.
pub const MAX_RESPONSE_FINDINGS: usize = 32;
/// Máximo de caracteres del enunciado de un hallazgo.
pub const MAX_RESPONSE_STATEMENT_CHARS: usize = 1_000;
/// Máximo de citas por hallazgo.
pub const MAX_RESPONSE_CITATIONS: usize = 8;
/// Máximo de limitaciones declaradas en la respuesta.
pub const MAX_RESPONSE_LIMITATIONS: usize = 16;
/// Máximo de caracteres de cada limitación.
pub const MAX_RESPONSE_LIMITATION_CHARS: usize = 500;
