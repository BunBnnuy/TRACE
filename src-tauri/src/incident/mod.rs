//! Exportación de incidentes TRACE desde la revisión local.
//!
//! El frontend solo maneja tokens opacos: el paquete abierto proviene de
//! `review::ReviewManager` y el destino lo elige el diálogo nativo y se guarda
//! en `IncidentManager`. La generación de archivos y ZIP la realiza
//! `trace-incident` sin aceptar rutas arbitrarias ni sobrescribir salidas.

pub(crate) mod logic;
#[cfg(test)]
mod tests;

#[cfg(target_os = "windows")]
#[path = "windows.rs"]
mod platform;

#[cfg(not(target_os = "windows"))]
mod platform {
    pub(super) fn choose_incident_destination_folder(
        _owner_hwnd: isize,
    ) -> Result<Option<String>, String> {
        Err("La exportación de incidentes solo está disponible en Windows.".to_owned())
    }
}

pub(crate) use logic::{
    DestinationSelection, IncidentExportSubmission, IncidentExportView, IncidentManager,
};

use std::path::Path;
use tauri::State;

use crate::review::ReviewManager;

/// Abre el selector nativo de carpeta para el destino del incidente.
///
/// Devuelve una selección opaca (`destinationId` y nombre visible opcional) o
/// `None` si se cancela. La ruta elegida se conserva solo en el backend.
#[tauri::command]
pub(crate) async fn choose_incident_destination(
    window: tauri::WebviewWindow,
    state: State<'_, IncidentManager>,
) -> Result<Option<DestinationSelection>, String> {
    #[cfg(target_os = "windows")]
    let owner_hwnd = window
        .hwnd()
        .map_err(|_| {
            "No se pudo identificar la ventana de TRACE para abrir el selector de destino."
                .to_owned()
        })?
        .0 as isize;
    #[cfg(not(target_os = "windows"))]
    let owner_hwnd = {
        let _ = window;
        0isize
    };
    let manager = state.inner().clone();
    tauri::async_runtime::spawn_blocking(move || {
        let Some(selected) = platform::choose_incident_destination_folder(owner_hwnd)? else {
            return Ok(None);
        };
        manager.register_destination(Path::new(&selected)).map(Some)
    })
    .await
    .map_err(|_| {
        "No se pudo abrir el selector de carpeta nativo. Vuelve a intentarlo.".to_owned()
    })?
}

/// Exporta el incidente para un paquete abierto por token y un destino opaco.
///
/// Devuelve los metadatos del paquete y del ZIP; los errores son códigos
/// estáticos que el frontend traduce sin mostrar rutas ni datos crudos.
#[tauri::command]
pub(crate) async fn export_incident(
    review_state: State<'_, ReviewManager>,
    incident_state: State<'_, IncidentManager>,
    token: String,
    submission: IncidentExportSubmission,
) -> Result<IncidentExportView, String> {
    let review_manager = review_state.inner().clone();
    let incident_manager = incident_state.inner().clone();
    tauri::async_runtime::spawn_blocking(move || {
        logic::export_incident_for_tokens(&review_manager, &incident_manager, &token, &submission)
    })
    .await
    .map_err(|_| "io_error".to_owned())?
}
