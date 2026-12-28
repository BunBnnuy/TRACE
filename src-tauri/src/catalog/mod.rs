//! Integración Tauri del catálogo local de proyectos y referencias TRACE.
//!
//! La base SQLite vive en el directorio de datos de la aplicación y su ruta
//! nunca se serializa. El frontend solo maneja identificadores, metadatos sin
//! rutas y tokens opacos; las rutas de los paquetes las elige el selector
//! nativo en el backend y permanecen en memoria o en la columna privada.

pub(crate) mod logic;
#[cfg(test)]
mod tests;

#[cfg(target_os = "windows")]
#[path = "windows.rs"]
mod platform;

#[cfg(not(target_os = "windows"))]
mod platform {
    use trace_catalog::ReferenceKind;

    use super::{ApiResult, CatalogErrorDto};

    pub(super) fn choose_catalog_folder(
        _owner_hwnd: isize,
        _kind: ReferenceKind,
    ) -> ApiResult<Option<String>> {
        Err(CatalogErrorDto::new(
            "native_picker_unavailable",
            "El selector nativo de paquetes solo está disponible en Windows.",
        ))
    }
}

pub(crate) use logic::{ApiResult, CatalogErrorDto, CatalogManager, DATABASE_FILE_NAME};

use tauri::State;
use trace_catalog::{
    CatalogReference, Page, Project, ProjectInput, ProjectSearch, ReferenceKind, ReferenceSearch,
    Registration, UnlinkReceipt,
};

use crate::review::{ReviewBundleView, ReviewManager};

async fn run_blocking<T, F>(operation: F) -> ApiResult<T>
where
    T: Send + 'static,
    F: FnOnce() -> ApiResult<T> + Send + 'static,
{
    tauri::async_runtime::spawn_blocking(operation)
        .await
        .map_err(|_| CatalogErrorDto::task_failed())?
}

#[cfg(target_os = "windows")]
fn window_owner_hwnd(window: &tauri::WebviewWindow) -> ApiResult<isize> {
    window.hwnd().map(|handle| handle.0 as isize).map_err(|_| {
        CatalogErrorDto::new(
            "native_picker_failed",
            "No se pudo identificar la ventana de TRACE para abrir el selector de paquetes.",
        )
    })
}

#[cfg(not(target_os = "windows"))]
fn window_owner_hwnd(_window: &tauri::WebviewWindow) -> ApiResult<isize> {
    Ok(0)
}

/// Da de alta un proyecto QA activo.
#[tauri::command]
pub(crate) async fn create_catalog_project(
    state: State<'_, CatalogManager>,
    input: ProjectInput,
) -> ApiResult<Project> {
    let manager = state.inner().clone();
    run_blocking(move || logic::create_project(&manager, input)).await
}

/// Edita nombre, descripción, entorno y versión de un proyecto activo.
#[tauri::command]
pub(crate) async fn update_catalog_project(
    state: State<'_, CatalogManager>,
    project_id: i64,
    input: ProjectInput,
) -> ApiResult<Project> {
    let manager = state.inner().clone();
    run_blocking(move || logic::update_project(&manager, project_id, input)).await
}

/// Archiva un proyecto sin eliminar sus referencias.
#[tauri::command]
pub(crate) async fn archive_catalog_project(
    state: State<'_, CatalogManager>,
    project_id: i64,
) -> ApiResult<Project> {
    let manager = state.inner().clone();
    run_blocking(move || logic::archive_project(&manager, project_id)).await
}

/// Restaura un proyecto archivado.
#[tauri::command]
pub(crate) async fn unarchive_catalog_project(
    state: State<'_, CatalogManager>,
    project_id: i64,
) -> ApiResult<Project> {
    let manager = state.inner().clone();
    run_blocking(move || logic::unarchive_project(&manager, project_id)).await
}

/// Devuelve un proyecto por identificador.
#[tauri::command]
pub(crate) async fn get_catalog_project(
    state: State<'_, CatalogManager>,
    project_id: i64,
) -> ApiResult<Project> {
    let manager = state.inner().clone();
    run_blocking(move || logic::get_project(&manager, project_id)).await
}

/// Busca proyectos con texto, estado y paginación.
#[tauri::command]
pub(crate) async fn search_catalog_projects(
    state: State<'_, CatalogManager>,
    search: ProjectSearch,
) -> ApiResult<Page<Project>> {
    let manager = state.inner().clone();
    run_blocking(move || logic::search_projects(&manager, search)).await
}

/// Lista o busca referencias de un proyecto sin verificar archivos.
#[tauri::command]
pub(crate) async fn list_catalog_references(
    state: State<'_, CatalogManager>,
    search: ReferenceSearch,
) -> ApiResult<Page<CatalogReference>> {
    let manager = state.inner().clone();
    run_blocking(move || logic::list_references(&manager, search)).await
}

/// Devuelve una referencia por identificador, sin tocar el sistema de archivos.
#[tauri::command]
pub(crate) async fn get_catalog_reference(
    state: State<'_, CatalogManager>,
    reference_id: i64,
) -> ApiResult<CatalogReference> {
    let manager = state.inner().clone();
    run_blocking(move || logic::get_reference(&manager, reference_id)).await
}

/// Comprueba explícitamente una referencia contra su paquete original.
#[tauri::command]
pub(crate) async fn verify_catalog_reference(
    state: State<'_, CatalogManager>,
    reference_id: i64,
) -> ApiResult<CatalogReference> {
    let manager = state.inner().clone();
    run_blocking(move || logic::verify_reference(&manager, reference_id)).await
}

/// Comprueba explícitamente todas las referencias de un proyecto.
#[tauri::command]
pub(crate) async fn verify_catalog_project_references(
    state: State<'_, CatalogManager>,
    project_id: i64,
) -> ApiResult<Vec<CatalogReference>> {
    let manager = state.inner().clone();
    run_blocking(move || logic::verify_project_references(&manager, project_id)).await
}

/// Comprueba explícitamente todas las referencias registradas.
#[tauri::command]
pub(crate) async fn verify_all_catalog_references(
    state: State<'_, CatalogManager>,
) -> ApiResult<Vec<CatalogReference>> {
    let manager = state.inner().clone();
    run_blocking(move || logic::verify_all_references(&manager)).await
}

/// Desvincula una referencia del catálogo sin borrar ni modificar originales.
#[tauri::command]
pub(crate) async fn unlink_catalog_reference(
    state: State<'_, CatalogManager>,
    reference_id: i64,
) -> ApiResult<UnlinkReceipt> {
    let manager = state.inner().clone();
    run_blocking(move || logic::unlink_reference(&manager, reference_id)).await
}

/// Abre el selector nativo y registra una sesión validada v0.2/v0.3.
#[tauri::command]
pub(crate) async fn choose_and_register_catalog_session(
    window: tauri::WebviewWindow,
    state: State<'_, CatalogManager>,
    project_id: i64,
) -> ApiResult<Option<Registration>> {
    let owner_hwnd = window_owner_hwnd(&window)?;
    let manager = state.inner().clone();
    run_blocking(move || {
        logic::choose_and_register_with(
            &manager,
            project_id,
            ReferenceKind::ValidatedSessionPackage,
            owner_hwnd,
            platform::choose_catalog_folder,
        )
    })
    .await
}

/// Abre el selector nativo y registra un paquete de incidente exportado.
#[tauri::command]
pub(crate) async fn choose_and_register_catalog_incident(
    window: tauri::WebviewWindow,
    state: State<'_, CatalogManager>,
    project_id: i64,
) -> ApiResult<Option<Registration>> {
    let owner_hwnd = window_owner_hwnd(&window)?;
    let manager = state.inner().clone();
    run_blocking(move || {
        logic::choose_and_register_with(
            &manager,
            project_id,
            ReferenceKind::ExportedIncidentPackage,
            owner_hwnd,
            platform::choose_catalog_folder,
        )
    })
    .await
}

/// Verifica la referencia y abre en revisión una sesión validada.
#[tauri::command]
pub(crate) async fn open_catalog_reference_in_review(
    state: State<'_, CatalogManager>,
    review_state: State<'_, ReviewManager>,
    reference_id: i64,
) -> ApiResult<ReviewBundleView> {
    let manager = state.inner().clone();
    let review = review_state.inner().clone();
    let interaction_phase = crate::interactions::get_state().phase;
    let replay_phase = crate::replay::get_state().phase;
    run_blocking(move || {
        logic::open_verified_session_in_review(
            &manager,
            &review,
            reference_id,
            &interaction_phase,
            &replay_phase,
        )
    })
    .await
}
