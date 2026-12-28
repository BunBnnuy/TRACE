//! Modelos y DTO públicos del catálogo.
//!
//! Ningún DTO incluye rutas locales. Las rutas de los paquetes registrados
//! permanecen como estado privado del backend y solo se usan para comprobar
//! integridad cuando el anfitrión lo solicita explícitamente.

use std::fmt;

use serde::{Deserialize, Serialize};

use crate::limits::{DEFAULT_PAGE_SIZE, FIRST_PAGE};

fn default_page() -> u32 {
    FIRST_PAGE
}

fn default_page_size() -> u32 {
    DEFAULT_PAGE_SIZE
}

/// Datos editables de un proyecto QA.
///
/// Se usa tanto para el alta como para la edición completa de un proyecto.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ProjectInput {
    /// Nombre breve de una línea.
    pub name: String,
    /// Descripción opcional de una línea; `None` o vacío significa ausencia.
    #[serde(default)]
    pub description: Option<String>,
    /// Entorno QA de una línea (por ejemplo, sistema o despliegue de pruebas).
    pub environment: String,
    /// Versión del producto o de la aplicación bajo pruebas.
    pub version: String,
}

impl ProjectInput {
    /// Construye una entrada con nombre, entorno y versión; sin descripción.
    pub fn new(
        name: impl Into<String>,
        environment: impl Into<String>,
        version: impl Into<String>,
    ) -> Self {
        Self {
            name: name.into(),
            description: None,
            environment: environment.into(),
            version: version.into(),
        }
    }

    /// Añade o sustituye la descripción opcional.
    pub fn with_description(mut self, description: impl Into<String>) -> Self {
        self.description = Some(description.into());
        self
    }
}

/// Estado de un proyecto en el catálogo.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ProjectStatus {
    /// Proyecto activo, editable y visible por defecto.
    Active,
    /// Proyecto archivado: solo lectura hasta que se desarchive.
    Archived,
}

impl ProjectStatus {
    pub(crate) fn from_db(value: &str) -> Option<Self> {
        match value {
            "active" => Some(Self::Active),
            "archived" => Some(Self::Archived),
            _ => None,
        }
    }
}

/// Filtro de estado para búsquedas de proyectos.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ProjectStatusFilter {
    /// Solo proyectos activos (valor por defecto).
    #[default]
    Active,
    /// Solo proyectos archivados.
    Archived,
    /// Activos y archivados.
    All,
}

/// Proyecto QA devuelto por el catálogo.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Project {
    /// Identificador estable asignado por SQLite.
    pub id: i64,
    /// Nombre normalizado.
    pub name: String,
    /// Descripción normalizada, si existe.
    pub description: Option<String>,
    /// Entorno QA normalizado.
    pub environment: String,
    /// Versión normalizada.
    pub version: String,
    /// Estado actual del proyecto.
    pub status: ProjectStatus,
    /// Número de referencias vinculadas actualmente al proyecto.
    pub reference_count: u32,
    /// Instante UTC de alta en RFC 3339.
    pub created_at: String,
    /// Instante UTC de la última modificación en RFC 3339.
    pub updated_at: String,
    /// Instante UTC de archivo en RFC 3339, si está archivado.
    pub archived_at: Option<String>,
}

/// Búsqueda paginada de proyectos.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct ProjectSearch {
    /// Texto libre opcional; busca en nombre, descripción, entorno, versión e
    /// identificadores de sesión de las referencias vinculadas.
    pub text: Option<String>,
    /// Estado de proyecto que se desea listar.
    pub status: ProjectStatusFilter,
    /// Página solicitada, base 1.
    pub page: u32,
    /// Tamaño de página entre 1 y [`crate::limits::MAX_PAGE_SIZE`].
    pub page_size: u32,
}

impl Default for ProjectSearch {
    fn default() -> Self {
        Self {
            text: None,
            status: ProjectStatusFilter::Active,
            page: FIRST_PAGE,
            page_size: DEFAULT_PAGE_SIZE,
        }
    }
}

/// Página de resultados con metadatos de paginación.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Page<T> {
    /// Elementos de la página solicitada.
    pub items: Vec<T>,
    /// Página devuelta, base 1.
    pub page: u32,
    /// Tamaño de página aplicado.
    pub page_size: u32,
    /// Total de elementos que cumplen el filtro.
    pub total_items: u64,
    /// Total de páginas; `0` cuando no hay elementos.
    pub total_pages: u32,
}

impl<T> Page<T> {
    pub(crate) fn new(items: Vec<T>, page: u32, page_size: u32, total_items: u64) -> Self {
        let size = u64::from(page_size.max(1));
        let total_pages = if total_items == 0 {
            0
        } else {
            total_items.div_ceil(size).min(u64::from(u32::MAX)) as u32
        };
        Self {
            items,
            page,
            page_size,
            total_items,
            total_pages,
        }
    }
}

/// Tipo de paquete registrado explícitamente en el catálogo.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ReferenceKind {
    /// Bundle con `session.json` validado por los contratos `trace-evidence` v0.2/v0.3.
    ValidatedSessionPackage,
    /// Paquete de incidente exportado y validado con el contrato de `trace-analysis`.
    ExportedIncidentPackage,
}

impl ReferenceKind {
    pub(crate) const fn as_db(self) -> &'static str {
        match self {
            Self::ValidatedSessionPackage => "validated_session_package",
            Self::ExportedIncidentPackage => "exported_incident_package",
        }
    }

    pub(crate) fn from_db(value: &str) -> Option<Self> {
        match value {
            "validated_session_package" => Some(Self::ValidatedSessionPackage),
            "exported_incident_package" => Some(Self::ExportedIncidentPackage),
            _ => None,
        }
    }
}

/// Contrato de evidencia admitido por el catálogo.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum PackageContract {
    /// Contrato de interacciones manuales v0.2.
    #[serde(rename = "0.2")]
    V0_2,
    /// Contrato de interacciones manuales con UIA v0.3.
    #[serde(rename = "0.3")]
    V0_3,
}

impl PackageContract {
    /// Devuelve la versión como texto canónico (`"0.2"` o `"0.3"`).
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::V0_2 => "0.2",
            Self::V0_3 => "0.3",
        }
    }

    /// Analiza una versión canónica; cualquier otro valor devuelve `None`.
    pub fn parse(value: &str) -> Option<Self> {
        match value {
            "0.2" => Some(Self::V0_2),
            "0.3" => Some(Self::V0_3),
            _ => None,
        }
    }
}

impl fmt::Display for PackageContract {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

/// Estado de integridad observado en la última comprobación explícita.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ReferenceState {
    /// El paquete existe y coincide con los resúmenes registrados.
    Verified,
    /// La raíz o el archivo principal del paquete ya no existe.
    Missing,
    /// El paquete existe, pero ya no valida o su contenido cambió.
    Modified,
}

impl ReferenceState {
    pub(crate) const fn as_db(self) -> &'static str {
        match self {
            Self::Verified => "verified",
            Self::Missing => "missing",
            Self::Modified => "modified",
        }
    }

    pub(crate) fn from_db(value: &str) -> Option<Self> {
        match value {
            "verified" => Some(Self::Verified),
            "missing" => Some(Self::Missing),
            "modified" => Some(Self::Modified),
            _ => None,
        }
    }
}

/// Filtro de estado para listar referencias.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ReferenceStateFilter {
    /// Cualquier estado (valor por defecto).
    #[default]
    All,
    /// Solo referencias verificadas.
    Verified,
    /// Solo referencias ausentes.
    Missing,
    /// Solo referencias modificadas o inválidas.
    Modified,
}

/// Referencia local registrada a un paquete TRACE.
///
/// Solo contiene metadatos estructurales y resúmenes; nunca incluye la ruta
/// privada, fotos, logs ni textos de evidencia.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CatalogReference {
    /// Identificador estable de la referencia en el catálogo.
    pub id: i64,
    /// Proyecto QA al que pertenece.
    pub project_id: i64,
    /// Tipo de paquete registrado.
    pub kind: ReferenceKind,
    /// Contrato de evidencia validado.
    pub contract_version: PackageContract,
    /// Identificador de sesión declarado y validado.
    pub session_id: String,
    /// SHA-256 de la sesión de origen (`session.json` exacto en sesiones;
    /// `source_session_sha256` validado en paquetes exportados).
    pub source_session_sha256: String,
    /// SHA-256 del artefacto registrado (`session.json` exacto o `manifest.json`).
    pub package_sha256: String,
    /// SHA-256 de `manifest.json` en paquetes exportados; `None` en sesiones.
    pub manifest_sha256: Option<String>,
    /// Instante UTC de captura declarado en la sesión, si consta.
    pub captured_at: Option<String>,
    /// Número de capturas declaradas en la sesión o exportadas en el paquete.
    pub screenshot_count: u32,
    /// Número de eventos de la sesión validada; `None` en paquetes exportados.
    pub event_count: Option<u32>,
    /// Número de entradas de log filtradas exportadas; `0` si no hay logs.
    pub log_entry_count: u32,
    /// Indica si el paquete exportado incluye logs filtrados.
    pub has_filtered_logs: bool,
    /// Estado de la última comprobación explícita.
    pub state: ReferenceState,
    /// Código estático del motivo de `Missing`/`Modified`; `None` si está verificado.
    pub state_reason: Option<String>,
    /// Instante UTC de registro en RFC 3339.
    pub registered_at: String,
    /// Instante UTC de la última comprobación explícita en RFC 3339.
    pub checked_at: Option<String>,
}

/// Resultado de registrar un paquete.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Registration {
    /// Referencia creada o ya existente.
    pub reference: CatalogReference,
    /// `true` si se devolvió una referencia equivalente ya registrada sin duplicarla.
    pub deduplicated: bool,
}

/// Búsqueda paginada de referencias de un proyecto.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ReferenceSearch {
    /// Proyecto cuyas referencias se listan.
    pub project_id: i64,
    /// Texto opcional; busca en identificador de sesión y versión de contrato.
    #[serde(default)]
    pub text: Option<String>,
    /// Filtro de estado de integridad.
    #[serde(default)]
    pub state: ReferenceStateFilter,
    /// Página solicitada, base 1.
    #[serde(default = "default_page")]
    pub page: u32,
    /// Tamaño de página entre 1 y [`crate::limits::MAX_PAGE_SIZE`].
    #[serde(default = "default_page_size")]
    pub page_size: u32,
}

impl ReferenceSearch {
    /// Crea una búsqueda por defecto para un proyecto.
    pub fn for_project(project_id: i64) -> Self {
        Self {
            project_id,
            text: None,
            state: ReferenceStateFilter::All,
            page: FIRST_PAGE,
            page_size: DEFAULT_PAGE_SIZE,
        }
    }
}

/// Recibo de desvinculación de una referencia.
///
/// La desvinculación solo elimina la fila del catálogo; nunca borra ni
/// modifica los paquetes originales.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct UnlinkReceipt {
    /// Identificador de la referencia eliminada del catálogo.
    pub reference_id: i64,
    /// Proyecto del que se desvinculó.
    pub project_id: i64,
    /// Tipo de paquete desvinculado.
    pub kind: ReferenceKind,
    /// Sesión asociada a la referencia desvinculada.
    pub session_id: String,
    /// Siempre `true`: el catálogo no toca los archivos originales.
    pub originals_preserved: bool,
}
