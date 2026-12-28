mod analysis;
mod capture;
mod catalog;
mod cli_discovery;
mod incident;
mod interactions;
mod logs;
mod replay;
mod repro;
mod review;
mod windows;

use tauri::Manager;
use windows::WindowInfo;

/// Devuelve las ventanas de nivel superior visibles en el escritorio de Windows.
///
/// La enumeración es una consulta de solo lectura; no captura imágenes.
#[tauri::command]
fn list_windows() -> Result<Vec<WindowInfo>, String> {
    windows::list_visible_windows()
}

/// Abre el selector nativo de carpeta para elegir el destino local de la
/// evidencia. Devuelve `None` si el usuario cancela.
#[tauri::command]
async fn choose_capture_destination(
    window: tauri::WebviewWindow,
) -> Result<Option<String>, String> {
    #[cfg(target_os = "windows")]
    let owner_hwnd = {
        let hwnd = window.hwnd().map_err(|_| {
            "No se pudo identificar la ventana de TRACE para abrir el selector de carpeta."
                .to_owned()
        })?;
        hwnd.0 as isize
    };
    #[cfg(not(target_os = "windows"))]
    let owner_hwnd = {
        let _ = window;
        0isize
    };

    tauri::async_runtime::spawn_blocking(move || capture::choose_capture_destination(owner_hwnd))
        .await
        .map_err(|_| {
            "No se pudo abrir el selector de carpeta nativo. Vuelve a intentarlo.".to_owned()
        })?
}

/// Realiza una captura puntual explícita de la ventana seleccionada y escribe
/// un bundle local con el PNG, `session.json` y `session.md`.
#[tauri::command]
async fn capture_window_once(
    request: capture::CaptureRequest,
) -> Result<capture::CaptureResult, String> {
    tauri::async_runtime::spawn_blocking(move || capture::capture_window_once(request))
        .await
        .map_err(|_| {
            "La captura se interrumpió de forma inesperada. No se guardó ningún archivo.".to_owned()
        })?
}

/// Inicia una sesión manual explícita de observación de clics sobre la ventana
/// seleccionada, con destino local obligatorio.
#[tauri::command]
async fn start_interaction_session(
    request: interactions::StartInteractionRequest,
) -> Result<interactions::InteractionStateView, String> {
    tauri::async_runtime::spawn_blocking(move || interactions::start_session(request))
        .await
        .map_err(|_| "La sesión manual se interrumpió de forma inesperada.".to_owned())?
}

/// Pausa la observación sin recolectar clics ni capturas posteriores.
#[tauri::command]
async fn pause_interaction_session() -> Result<interactions::InteractionStateView, String> {
    tauri::async_runtime::spawn_blocking(interactions::pause_session)
        .await
        .map_err(|_| "No se pudo pausar la sesión manual.".to_owned())?
}

/// Reanuda la observación tras una pausa.
#[tauri::command]
async fn resume_interaction_session() -> Result<interactions::InteractionStateView, String> {
    tauri::async_runtime::spawn_blocking(interactions::resume_session)
        .await
        .map_err(|_| "No se pudo reanudar la sesión manual.".to_owned())?
}

/// Detiene la observación y conserva la sesión en memoria para exportarla.
#[tauri::command]
async fn stop_interaction_session() -> Result<interactions::InteractionStateView, String> {
    tauri::async_runtime::spawn_blocking(interactions::stop_session)
        .await
        .map_err(|_| "No se pudo detener la sesión manual.".to_owned())?
}

/// Exporta la sesión detenida como bundle local v0.2.
#[tauri::command]
async fn export_interaction_session() -> Result<interactions::InteractionStateView, String> {
    tauri::async_runtime::spawn_blocking(interactions::export_session)
        .await
        .map_err(|_| "No se pudo exportar la sesión manual.".to_owned())?
}

/// Descarta la sesión detenida o exportada sin escribir archivos.
#[tauri::command]
async fn discard_interaction_session() -> Result<interactions::InteractionStateView, String> {
    tauri::async_runtime::spawn_blocking(interactions::discard_session)
        .await
        .map_err(|_| "No se pudo descartar la sesión manual.".to_owned())?
}

/// Devuelve el estado observable de la sesión manual.
#[tauri::command]
fn get_interaction_session_state() -> interactions::InteractionStateView {
    interactions::get_state()
}

/// Devuelve el estado observable de la captura retroactiva.
#[tauri::command]
fn get_replay_state() -> replay::ReplayStateView {
    replay::get_state()
}

/// Activa explícitamente la captura retroactiva sobre la ventana elegida.
#[tauri::command]
async fn start_replay_session(
    request: replay::StartReplayRequest,
) -> Result<replay::ReplayStateView, String> {
    tauri::async_runtime::spawn_blocking(move || replay::start_session(request))
        .await
        .map_err(|_| "La activación retroactiva se interrumpió de forma inesperada.".to_owned())?
}

/// Pausa la captura retroactiva y libera el anillo activo.
#[tauri::command]
async fn pause_replay_session() -> Result<replay::ReplayStateView, String> {
    tauri::async_runtime::spawn_blocking(replay::pause_session)
        .await
        .map_err(|_| "No se pudo pausar la captura retroactiva.".to_owned())?
}

/// Reanuda la captura retroactiva en una época nueva.
#[tauri::command]
async fn resume_replay_session() -> Result<replay::ReplayStateView, String> {
    tauri::async_runtime::spawn_blocking(replay::resume_session)
        .await
        .map_err(|_| "No se pudo reanudar la captura retroactiva.".to_owned())?
}

/// Detiene la captura sin escribir archivos y conserva la instantánea pendiente.
#[tauri::command]
async fn stop_replay_session() -> Result<replay::ReplayStateView, String> {
    tauri::async_runtime::spawn_blocking(replay::stop_session)
        .await
        .map_err(|_| "No se pudo detener la captura retroactiva.".to_owned())?
}

/// Descarta toda la captura retroactiva y libera la memoria retenida.
#[tauri::command]
async fn discard_replay_session() -> Result<replay::ReplayStateView, String> {
    tauri::async_runtime::spawn_blocking(replay::discard_session)
        .await
        .map_err(|_| "No se pudo descartar la captura retroactiva.".to_owned())?
}

/// Descarta solo la instantánea pendiente y permite seguir grabando.
#[tauri::command]
async fn discard_replay_pending() -> Result<replay::ReplayStateView, String> {
    tauri::async_runtime::spawn_blocking(replay::discard_pending_snapshot)
        .await
        .map_err(|_| "No se pudo descartar la instantánea pendiente.".to_owned())?
}

/// Marca un bug en la captura retroactiva sin exportar ni cambiar el foco.
#[tauri::command]
async fn mark_replay_bug(
    request: replay::MarkReplayRequest,
) -> Result<replay::ReplayStateView, String> {
    tauri::async_runtime::spawn_blocking(move || replay::mark_bug(request))
        .await
        .map_err(|_| "No se pudo marcar el bug en la captura retroactiva.".to_owned())?
}

/// Actualiza etiqueta, contexto posterior o atajo global mientras la captura sigue activa.
#[tauri::command]
async fn update_replay_options(
    request: replay::UpdateReplayOptionsRequest,
) -> Result<replay::ReplayStateView, String> {
    tauri::async_runtime::spawn_blocking(move || replay::update_options(request))
        .await
        .map_err(|_| {
            "No se pudo actualizar la configuración de la captura retroactiva.".to_owned()
        })?
}

/// Guarda voluntariamente la instantánea pendiente como bundle v0.2/v0.3.
#[tauri::command]
async fn save_replay_snapshot(
    request: replay::SaveReplaySnapshotRequest,
) -> Result<replay::ReplayStateView, String> {
    tauri::async_runtime::spawn_blocking(move || replay::save_snapshot(request))
        .await
        .map_err(|_| "No se pudo guardar la instantánea retroactiva.".to_owned())?
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .setup(|app| {
            let manager = match app.path().app_data_dir() {
                Ok(directory) => {
                    catalog::CatalogManager::open_at(directory.join(catalog::DATABASE_FILE_NAME))
                }
                Err(_) => catalog::CatalogManager::unavailable(),
            };
            app.manage(manager);
            Ok(())
        })
        .manage(review::ReviewManager::default())
        .manage(logs::LogsManager::default())
        .manage(incident::IncidentManager::default())
        .manage(cli_discovery::CliDiscoveryManager::default())
        .manage(analysis::AnalysisManager::default())
        .on_window_event(|window, event| {
            if matches!(
                event,
                tauri::WindowEvent::CloseRequested { .. } | tauri::WindowEvent::Destroyed
            ) {
                let manager = window.state::<analysis::AnalysisManager>();
                manager.cancel_all();
                replay::shutdown();
            }
        })
        .invoke_handler(tauri::generate_handler![
            list_windows,
            choose_capture_destination,
            capture_window_once,
            start_interaction_session,
            pause_interaction_session,
            resume_interaction_session,
            stop_interaction_session,
            export_interaction_session,
            discard_interaction_session,
            get_interaction_session_state,
            get_replay_state,
            start_replay_session,
            pause_replay_session,
            resume_replay_session,
            stop_replay_session,
            discard_replay_session,
            discard_replay_pending,
            mark_replay_bug,
            update_replay_options,
            save_replay_snapshot,
            review::choose_review_bundle,
            review::open_review_exported,
            review::load_review_screenshot,
            review::save_review,
            review::close_review_bundle,
            logs::choose_log_sources,
            logs::preview_application_logs,
            logs::discard_application_log_preview,
            logs::discard_log_source_selection,
            logs::save_application_log_entries,
            logs::open_saved_application_logs,
            incident::choose_incident_destination,
            incident::export_incident,
            cli_discovery::choose_cli_locations,
            cli_discovery::discover_cli_tools,
            cli_discovery::clear_cli_locations,
            analysis::open_analysis_package,
            analysis::get_analysis_providers,
            analysis::prepare_analysis_preview,
            analysis::run_analysis,
            analysis::cancel_analysis,
            analysis::save_analysis_report,
            repro::open_reproduction_plan,
            repro::save_reproduction_plan,
            catalog::create_catalog_project,
            catalog::update_catalog_project,
            catalog::archive_catalog_project,
            catalog::unarchive_catalog_project,
            catalog::get_catalog_project,
            catalog::search_catalog_projects,
            catalog::list_catalog_references,
            catalog::get_catalog_reference,
            catalog::verify_catalog_reference,
            catalog::verify_catalog_project_references,
            catalog::verify_all_catalog_references,
            catalog::unlink_catalog_reference,
            catalog::choose_and_register_catalog_session,
            catalog::choose_and_register_catalog_incident,
            catalog::open_catalog_reference_in_review
        ])
        .run(tauri::generate_context!())
        .expect("no se pudo iniciar la aplicación TRACE");
}
