//! Errores estáticos y seguros de `trace-catalog`.
//!
//! Ningún error incluye rutas locales, nombres de archivo del sistema, textos
//! de proyectos, contenido de paquetes, mensajes SQLite ni secretos. Solo
//! contiene códigos y motivos estáticos.

use std::fmt;

use serde::Serialize;

/// Error producido por una operación del catálogo.
///
/// Todos los mensajes son deterministas y pueden mostrarse en la interfaz o
/// registrarse sin filtrar rutas ni datos del usuario. La representación
/// serializable solo contiene códigos, campos lógicos y motivos estáticos.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub enum CatalogError {
    /// No se pudo abrir o crear la base de datos SQLite.
    DatabaseOpen,
    /// Falló una operación SQLite concreta (`operation` es estático).
    Database {
        /// Etapa lógica de la operación, sin rutas ni SQL.
        operation: &'static str,
    },
    /// La base de datos declara una versión de esquema más nueva que la soportada.
    UnsupportedSchemaVersion {
        /// Versión encontrada en la base de datos.
        found: u32,
        /// Versión máxima soportada por esta compilación.
        supported: u32,
    },
    /// Una migración concreta falló y se revirtió.
    MigrationFailed {
        /// Versión de la migración que no pudo aplicarse.
        version: u32,
    },
    /// Un campo de proyecto no cumple las reglas de validación.
    InvalidProjectField {
        /// Campo lógico afectado (`name`, `description`, `environment` o `version`).
        field: &'static str,
        /// Motivo estático del rechazo.
        reason: &'static str,
    },
    /// Un parámetro de búsqueda no cumple las reglas.
    InvalidSearch {
        /// Campo lógico afectado.
        field: &'static str,
        /// Motivo estático del rechazo.
        reason: &'static str,
    },
    /// Un parámetro de paginación no cumple las reglas.
    InvalidPage {
        /// Campo lógico afectado (`page` o `page_size`).
        field: &'static str,
        /// Motivo estático del rechazo.
        reason: &'static str,
    },
    /// El proyecto solicitado no existe en el catálogo.
    ProjectNotFound,
    /// La referencia solicitada no existe en el catálogo.
    ReferenceNotFound,
    /// El proyecto está archivado y no admite esa modificación.
    ProjectArchived,
    /// La raíz indicada no es un directorio local regular y seguro.
    InvalidPackageRoot,
    /// El paquete no es una sesión `trace-evidence` v0.2/v0.3 válida.
    InvalidSessionPackage {
        /// Motivo estático del rechazo, procedente del contrato o de la lectura segura.
        reason: &'static str,
    },
    /// El paquete no es un incidente exportado válido según `trace-analysis`.
    InvalidIncidentPackage {
        /// Motivo estático del rechazo, procedente del contrato o de la lectura segura.
        reason: &'static str,
    },
    /// Ya existe una referencia distinta vinculada a esa misma ruta y tipo.
    PathAlreadyLinked,
    /// No se pudo obtener la hora UTC del sistema.
    ClockUnavailable,
}

impl CatalogError {
    /// Código ASCII estable para interfaces, registros y pruebas.
    pub const fn code(&self) -> &'static str {
        match self {
            Self::DatabaseOpen => "database_open",
            Self::Database { .. } => "database_error",
            Self::UnsupportedSchemaVersion { .. } => "unsupported_schema_version",
            Self::MigrationFailed { .. } => "migration_failed",
            Self::InvalidProjectField { .. } => "invalid_project_field",
            Self::InvalidSearch { .. } => "invalid_search",
            Self::InvalidPage { .. } => "invalid_page",
            Self::ProjectNotFound => "project_not_found",
            Self::ReferenceNotFound => "reference_not_found",
            Self::ProjectArchived => "project_archived",
            Self::InvalidPackageRoot => "invalid_package_root",
            Self::InvalidSessionPackage { .. } => "invalid_session_package",
            Self::InvalidIncidentPackage { .. } => "invalid_incident_package",
            Self::PathAlreadyLinked => "path_already_linked",
            Self::ClockUnavailable => "clock_unavailable",
        }
    }
}

impl fmt::Display for CatalogError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::DatabaseOpen => f.write_str("no se pudo abrir la base de datos del catálogo"),
            Self::Database { operation } => {
                write!(f, "error de base de datos en la etapa '{operation}'")
            }
            Self::UnsupportedSchemaVersion { found, supported } => write!(
                f,
                "el esquema de la base de datos es la versión {found} y el máximo soportado es {supported}"
            ),
            Self::MigrationFailed { version } => {
                write!(f, "falló la migración {version} del catálogo")
            }
            Self::InvalidProjectField { field, reason } => {
                write!(f, "campo de proyecto inválido en '{field}': {reason}")
            }
            Self::InvalidSearch { field, reason } => {
                write!(f, "parámetro de búsqueda inválido en '{field}': {reason}")
            }
            Self::InvalidPage { field, reason } => {
                write!(f, "parámetro de paginación inválido en '{field}': {reason}")
            }
            Self::ProjectNotFound => f.write_str("el proyecto no existe en el catálogo"),
            Self::ReferenceNotFound => f.write_str("la referencia no existe en el catálogo"),
            Self::ProjectArchived => {
                f.write_str("el proyecto está archivado y no admite esa modificación")
            }
            Self::InvalidPackageRoot => {
                f.write_str("la raíz del paquete no es un directorio local regular y seguro")
            }
            Self::InvalidSessionPackage { reason } => {
                write!(f, "el paquete de sesión v0.2/v0.3 no es válido: {reason}")
            }
            Self::InvalidIncidentPackage { reason } => {
                write!(f, "el paquete de incidente exportado no es válido: {reason}")
            }
            Self::PathAlreadyLinked => {
                f.write_str("la ruta ya está vinculada a otra referencia del mismo proyecto")
            }
            Self::ClockUnavailable => f.write_str("no se pudo obtener la hora UTC del sistema"),
        }
    }
}

impl std::error::Error for CatalogError {}
