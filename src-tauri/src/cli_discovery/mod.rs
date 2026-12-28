//! Integración Tauri de `trace-cli`: detección local de candidatos CLI.
//!
//! Solo consulta metadatos locales al pulsar una acción explícita en la UI.
//! No ejecuta herramientas, no abre shims, no lee credenciales y no consulta
//! modelos ni red. Las rutas elegidas con el selector nativo quedan en memoria
//! del backend y el frontend únicamente recibe `DiscoveryReport` y contadores.

mod logic;
#[cfg(test)]
mod tests;

#[derive(Debug, Clone, Copy)]
enum PickerFailure {
    #[cfg(not(target_os = "windows"))]
    Unavailable,
    Failed,
}

impl From<PickerFailure> for CliIntegrationError {
    fn from(failure: PickerFailure) -> Self {
        match failure {
            #[cfg(not(target_os = "windows"))]
            PickerFailure::Unavailable => Self::NativeLocationPickerUnavailable,
            PickerFailure::Failed => Self::NativeLocationPickerFailed,
        }
    }
}

#[cfg(target_os = "windows")]
#[path = "windows.rs"]
mod platform;

#[cfg(not(target_os = "windows"))]
mod platform {
    use std::path::PathBuf;

    use super::logic::CliLocationPickerMode;
    use super::PickerFailure;

    pub(super) fn choose_locations(
        _owner_hwnd: isize,
        _mode: CliLocationPickerMode,
    ) -> Result<Option<Vec<PathBuf>>, PickerFailure> {
        Err(PickerFailure::Unavailable)
    }
}

use tauri::State;
use trace_cli::DiscoveryReport;

pub(crate) use logic::{
    CliDiscoveryManager, CliIntegrationError, CliLocationCountView, CliLocationPickerMode,
};

/// Abre el selector nativo para añadir archivos o carpetas opcionales.
///
/// Devuelve `None` si se cancela o el total de ubicaciones en memoria. Las
/// rutas elegidas nunca salen del backend.
#[tauri::command]
pub(crate) async fn choose_cli_locations(
    window: tauri::WebviewWindow,
    state: State<'_, CliDiscoveryManager>,
    analysis_state: State<'_, crate::analysis::AnalysisManager>,
    mode: CliLocationPickerMode,
) -> Result<Option<CliLocationCountView>, CliIntegrationError> {
    #[cfg(target_os = "windows")]
    let owner_hwnd = window
        .hwnd()
        .map_err(|_| CliIntegrationError::NativeLocationPickerUnavailable)?
        .0 as isize;
    #[cfg(not(target_os = "windows"))]
    let owner_hwnd = {
        let _ = &window;
        0isize
    };

    let manager = state.inner().clone();
    let analysis = analysis_state.inner().clone();
    tauri::async_runtime::spawn_blocking(move || {
        let Some(locations) = platform::choose_locations(owner_hwnd, mode)? else {
            return Ok(None);
        };
        let view = manager.add_explicit_locations(locations.clone())?;
        // Las ubicaciones elegidas explícitamente también alimentan la
        // resolución del ejecutable de Claude en el análisis aunque el estado
        // de detección se libere al salir de Configuración.
        analysis.remember_provider_locations(&locations);
        Ok(Some(view))
    })
    .await
    .map_err(|_| CliIntegrationError::NativeLocationPickerFailed)?
}

/// Ejecuta la detección local solicitada explícitamente por el usuario.
///
/// Lee `PATH` y `PATHEXT` del proceso en ese instante y suma las ubicaciones
/// explícitas en memoria. Devuelve solo el informe sin rutas.
#[tauri::command]
pub(crate) async fn discover_cli_tools(
    state: State<'_, CliDiscoveryManager>,
) -> Result<DiscoveryReport, CliIntegrationError> {
    let manager = state.inner().clone();
    tauri::async_runtime::spawn_blocking(move || manager.discover_local())
        .await
        .map_err(|_| CliIntegrationError::DiscoveryTaskFailed)?
}

/// Descarta las ubicaciones explícitas y el último resultado privado.
#[tauri::command]
pub(crate) fn clear_cli_locations(state: State<'_, CliDiscoveryManager>) -> CliLocationCountView {
    state.inner().clear()
}
