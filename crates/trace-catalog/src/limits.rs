//! Límites duros y constantes del catálogo.
//!
//! Los límites de validación se aplican en la biblioteca y no dependen del
//! anfitrión. Los límites de lectura de paquetes se reutilizan de los
//! contratos existentes (`trace-incident` y `trace-analysis`).

/// Versión de esquema SQLite soportada y aplicada por las migraciones.
pub const SCHEMA_VERSION: u32 = 2;

/// Máximo de caracteres Unicode del nombre de un proyecto.
pub const MAX_PROJECT_NAME_CHARS: usize = 200;
/// Máximo de caracteres Unicode de la descripción de un proyecto.
pub const MAX_PROJECT_DESCRIPTION_CHARS: usize = 1_000;
/// Máximo de caracteres Unicode del entorno de un proyecto.
pub const MAX_PROJECT_ENVIRONMENT_CHARS: usize = 120;
/// Máximo de caracteres Unicode de la versión de un proyecto.
pub const MAX_PROJECT_VERSION_CHARS: usize = 80;
/// Máximo de caracteres Unicode del texto de búsqueda.
pub const MAX_SEARCH_TEXT_CHARS: usize = 200;
/// Tamaño de página por defecto en búsquedas y listados.
pub const DEFAULT_PAGE_SIZE: u32 = 20;
/// Tamaño máximo de página admitido.
pub const MAX_PAGE_SIZE: u32 = 100;
/// Primera página válida (base 1).
pub const FIRST_PAGE: u32 = 1;

/// Nombre fijo del archivo de sesión de un paquete validado.
pub const SESSION_FILE: &str = "session.json";
/// Nombre fijo del manifiesto de un paquete de incidente exportado.
pub const INCIDENT_MANIFEST_FILE: &str = "manifest.json";
