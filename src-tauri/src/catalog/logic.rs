//! Lógica del catálogo local independiente de Tauri y del escritorio.
//!
//! Mantiene una única conexión SQLite protegida por un `Mutex`, traduce los
//! errores del crate a DTO estáticos seguros y resuelve las rutas privadas
//! únicamente dentro del backend.

use std::fs;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, MutexGuard};

use serde::Serialize;
use trace_catalog::{
    Catalog, CatalogError, CatalogReference, Page, Project, ProjectInput, ProjectSearch,
    ProjectStatus, ReferenceKind, ReferenceSearch, ReferenceState, Registration, UnlinkReceipt,
};

use crate::review::{ReviewBundleView, ReviewManager};

/// Nombre fijo de la base SQLite dentro del directorio de datos de la app.
pub(crate) const DATABASE_FILE_NAME: &str = "trace-catalog.sqlite3";

/// Resultado de un comando del catálogo.
pub(crate) type ApiResult<T> = Result<T, CatalogErrorDto>;

/// Error seguro para la API Tauri: código estable y mensaje estático en español.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub(crate) struct CatalogErrorDto {
    pub(crate) code: &'static str,
    pub(crate) message: String,
}

impl CatalogErrorDto {
    pub(crate) fn new(code: &'static str, message: impl Into<String>) -> Self {
        Self {
            code,
            message: message.into(),
        }
    }

    pub(crate) fn task_failed() -> Self {
        Self::new(
            "catalog_task_failed",
            "No se pudo completar la operación del catálogo. Vuelve a intentarlo.",
        )
    }

    fn lock_failed() -> Self {
        CatalogError::Database {
            operation: "lock_catalog",
        }
        .into()
    }
}

impl From<CatalogError> for CatalogErrorDto {
    fn from(error: CatalogError) -> Self {
        Self {
            code: error.code(),
            message: error.to_string(),
        }
    }
}

/// Estado gestionado del catálogo.
///
/// No deriva `Debug` ni serializa la ruta de la base. Si la apertura falla, el
/// error estático queda retenido y se devuelve en cada comando sin exponer
/// detalles del sistema de archivos ni de SQLite.
#[derive(Clone)]
pub(crate) struct CatalogManager {
    catalog: Result<Arc<Mutex<Catalog>>, CatalogError>,
}

impl CatalogManager {
    /// Crea el directorio padre si falta y abre la base SQLite indicada.
    pub(crate) fn open_at(database_path: PathBuf) -> Self {
        let opened = (|| -> Result<Catalog, CatalogError> {
            if let Some(parent) = database_path.parent() {
                if !parent.as_os_str().is_empty() {
                    fs::create_dir_all(parent).map_err(|_| CatalogError::DatabaseOpen)?;
                }
            }
            Catalog::open(&database_path)
        })();
        match opened {
            Ok(catalog) => Self {
                catalog: Ok(Arc::new(Mutex::new(catalog))),
            },
            Err(error) => Self {
                catalog: Err(error),
            },
        }
    }

    /// Estado seguro cuando el backend no pudo resolver el directorio de datos.
    pub(crate) fn unavailable() -> Self {
        Self {
            catalog: Err(CatalogError::DatabaseOpen),
        }
    }

    fn handle(&self) -> ApiResult<Arc<Mutex<Catalog>>> {
        self.catalog.clone().map_err(Into::into)
    }
}

fn lock_catalog(catalog: &Arc<Mutex<Catalog>>) -> ApiResult<MutexGuard<'_, Catalog>> {
    catalog.lock().map_err(|_| CatalogErrorDto::lock_failed())
}

// --- Proyectos -------------------------------------------------------------

pub(crate) fn create_project(manager: &CatalogManager, input: ProjectInput) -> ApiResult<Project> {
    let handle = manager.handle()?;
    let mut catalog = lock_catalog(&handle)?;
    Ok(catalog.create_project(input)?)
}

pub(crate) fn update_project(
    manager: &CatalogManager,
    project_id: i64,
    input: ProjectInput,
) -> ApiResult<Project> {
    let handle = manager.handle()?;
    let mut catalog = lock_catalog(&handle)?;
    Ok(catalog.update_project(project_id, input)?)
}

pub(crate) fn archive_project(manager: &CatalogManager, project_id: i64) -> ApiResult<Project> {
    let handle = manager.handle()?;
    let mut catalog = lock_catalog(&handle)?;
    Ok(catalog.archive_project(project_id)?)
}

pub(crate) fn unarchive_project(manager: &CatalogManager, project_id: i64) -> ApiResult<Project> {
    let handle = manager.handle()?;
    let mut catalog = lock_catalog(&handle)?;
    Ok(catalog.unarchive_project(project_id)?)
}

pub(crate) fn get_project(manager: &CatalogManager, project_id: i64) -> ApiResult<Project> {
    let handle = manager.handle()?;
    let catalog = lock_catalog(&handle)?;
    Ok(catalog.get_project(project_id)?)
}

pub(crate) fn search_projects(
    manager: &CatalogManager,
    search: ProjectSearch,
) -> ApiResult<Page<Project>> {
    let handle = manager.handle()?;
    let catalog = lock_catalog(&handle)?;
    Ok(catalog.search_projects(&search)?)
}

// --- Referencias -----------------------------------------------------------

pub(crate) fn list_references(
    manager: &CatalogManager,
    search: ReferenceSearch,
) -> ApiResult<Page<CatalogReference>> {
    let handle = manager.handle()?;
    let catalog = lock_catalog(&handle)?;
    Ok(catalog.list_references(&search)?)
}

pub(crate) fn get_reference(
    manager: &CatalogManager,
    reference_id: i64,
) -> ApiResult<CatalogReference> {
    let handle = manager.handle()?;
    let catalog = lock_catalog(&handle)?;
    Ok(catalog.get_reference(reference_id)?)
}

pub(crate) fn verify_reference(
    manager: &CatalogManager,
    reference_id: i64,
) -> ApiResult<CatalogReference> {
    let handle = manager.handle()?;
    let mut catalog = lock_catalog(&handle)?;
    Ok(catalog.verify_reference(reference_id)?)
}

pub(crate) fn verify_project_references(
    manager: &CatalogManager,
    project_id: i64,
) -> ApiResult<Vec<CatalogReference>> {
    let handle = manager.handle()?;
    let mut catalog = lock_catalog(&handle)?;
    Ok(catalog.verify_project_references(project_id)?)
}

pub(crate) fn verify_all_references(manager: &CatalogManager) -> ApiResult<Vec<CatalogReference>> {
    let handle = manager.handle()?;
    let mut catalog = lock_catalog(&handle)?;
    Ok(catalog.verify_all_references()?)
}

pub(crate) fn unlink_reference(
    manager: &CatalogManager,
    reference_id: i64,
) -> ApiResult<UnlinkReceipt> {
    let handle = manager.handle()?;
    let mut catalog = lock_catalog(&handle)?;
    Ok(catalog.unlink_reference(reference_id)?)
}

// --- Registro explícito ----------------------------------------------------

fn ensure_project_active(manager: &CatalogManager, project_id: i64) -> ApiResult<()> {
    let handle = manager.handle()?;
    let catalog = lock_catalog(&handle)?;
    let project = catalog.get_project(project_id)?;
    if project.status == ProjectStatus::Archived {
        return Err(CatalogError::ProjectArchived.into());
    }
    Ok(())
}

/// Registra una raíz concreta ya elegida por el selector nativo.
///
/// Es la única entrada del registro y permanece en el backend: la ruta nunca
/// se serializa ni se devuelve a la interfaz.
pub(crate) fn register_selected_root(
    manager: &CatalogManager,
    project_id: i64,
    kind: ReferenceKind,
    root: &Path,
) -> ApiResult<Registration> {
    let handle = manager.handle()?;
    let mut catalog = lock_catalog(&handle)?;
    match kind {
        ReferenceKind::ValidatedSessionPackage => {
            Ok(catalog.register_validated_session_package(project_id, root)?)
        }
        ReferenceKind::ExportedIncidentPackage => {
            Ok(catalog.register_exported_incident_package(project_id, root)?)
        }
    }
}

/// Flujo completo de selección nativa + registro explícito.
///
/// El selector se inyecta para poder probar cancelación, errores y selección
/// sin abrir diálogos reales ni tocar el escritorio.
pub(crate) fn choose_and_register_with<F>(
    manager: &CatalogManager,
    project_id: i64,
    kind: ReferenceKind,
    owner_hwnd: isize,
    picker: F,
) -> ApiResult<Option<Registration>>
where
    F: FnOnce(isize, ReferenceKind) -> ApiResult<Option<String>>,
{
    ensure_project_active(manager, project_id)?;
    let Some(selected) = picker(owner_hwnd, kind)? else {
        return Ok(None);
    };
    register_selected_root(manager, project_id, kind, Path::new(&selected)).map(Some)
}

// --- Apertura en revisión --------------------------------------------------

/// Fases de la sesión manual que impiden abrir otra sesión en revisión.
pub(crate) fn interaction_blocks_review(phase: &str) -> bool {
    matches!(phase, "active" | "paused" | "stopping")
}

/// Fases de la captura retroactiva que impiden abrir otra sesión en revisión.
pub(crate) fn replay_blocks_review(phase: &str) -> bool {
    matches!(phase, "active" | "paused" | "stopping")
}

/// Verifica de nuevo la referencia y abre su sesión validada en revisión.
///
/// Solo acepta referencias `validated_session_package` cuyo estado sea
/// `verified`. La raíz privada se resuelve dentro del backend y se entrega
/// únicamente a `ReviewManager`, que devuelve un token opaco. La apertura se
/// rechaza mientras haya una sesión manual o una captura retroactiva en curso.
pub(crate) fn open_verified_session_in_review(
    manager: &CatalogManager,
    review: &ReviewManager,
    reference_id: i64,
    interaction_phase: &str,
    replay_phase: &str,
) -> ApiResult<ReviewBundleView> {
    if interaction_blocks_review(interaction_phase) {
        return Err(CatalogErrorDto::new(
            "interaction_active",
            "Hay una sesión manual grabando o en pausa. Detenla antes de abrir otra sesión en revisión.",
        ));
    }
    if replay_blocks_review(replay_phase) {
        return Err(CatalogErrorDto::new(
            "replay_active",
            "Hay una captura retroactiva en curso. Detenla antes de abrir otra sesión en revisión.",
        ));
    }

    let root = {
        let handle = manager.handle()?;
        let mut catalog = lock_catalog(&handle)?;
        let reference = catalog.get_reference(reference_id)?;
        if reference.kind != ReferenceKind::ValidatedSessionPackage {
            return Err(CatalogErrorDto::new(
                "reference_not_reviewable",
                "Solo las sesiones validadas se pueden abrir en revisión.",
            ));
        }
        let checked = catalog.verify_reference(reference_id)?;
        if checked.state != ReferenceState::Verified {
            return Err(CatalogErrorDto::new(
                "reference_not_verified",
                "La referencia no supera la verificación de integridad y no se puede abrir en revisión.",
            ));
        }
        catalog.resolve_reference_root(reference_id)?
    };

    crate::review::open_bundle_from_host(review, &root).map_err(|_| {
        CatalogErrorDto::new(
            "review_open_failed",
            "No se pudo abrir la sesión verificada en revisión. Comprueba que el paquete sigue disponible.",
        )
    })
}
