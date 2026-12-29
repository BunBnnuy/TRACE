//! Integración Tauri del análisis con IA sobre paquetes de incidente exportados.
//!
//! El frontend solo aporta tokens opacos, selecciones por ID, el texto exacto
//! confirmado y metadatos opcionales de modelo/esfuerzo. El backend abre el
//! paquete con `IncidentPackage::open`, guarda la vista previa preparada,
//! ejecuta `ClaudeRunner` en un hilo bloqueante con cancelación cooperativa y
//! genera el informe con `trace-report` para publicarlo solo por acción
//! explícita. Los errores son siempre códigos estáticos.

pub(crate) mod logic;
#[cfg(test)]
mod opencode_tests;
#[cfg(test)]
mod tests;

pub(crate) use logic::{
    AnalysisManager, AnalysisPackageView, AnalysisPreviewView, AnalysisProviderView,
    AnalysisRunView, PrepareAnalysisSubmission, PublishedReportView, RunAnalysisSubmission,
};

use tauri::State;

use crate::cli_discovery::CliDiscoveryManager;
use crate::incident::IncidentManager;

const ERROR_TASK_FAILED: &str = "analysis_task_failed";

/// Abre el paquete exportado por token y devuelve catálogos sin rutas.
#[tauri::command]
pub(crate) async fn open_analysis_package(
    incident_state: State<'_, IncidentManager>,
    token: String,
) -> Result<AnalysisPackageView, String> {
    let incident = incident_state.inner().clone();
    tauri::async_runtime::spawn_blocking(move || {
        let package = incident.exported_package(&token)?;
        logic::open_package_view(&package)
    })
    .await
    .map_err(|_| ERROR_TASK_FAILED.to_owned())?
}

/// Lista proveedores y disponibilidad; solo Claude puede habilitarse.
#[tauri::command]
pub(crate) async fn get_analysis_providers(
    analysis_state: State<'_, AnalysisManager>,
    cli_state: State<'_, CliDiscoveryManager>,
) -> Result<Vec<AnalysisProviderView>, String> {
    let analysis = analysis_state.inner().clone();
    let cli = cli_state.inner().clone();
    tauri::async_runtime::spawn_blocking(move || {
        let availability = logic::claude_availability(&analysis, &cli);
        Ok(logic::provider_views_with_availability(availability))
    })
    .await
    .map_err(|_| ERROR_TASK_FAILED.to_owned())?
}

/// Prepara y guarda en memoria la vista previa exacta para el token.
#[tauri::command]
pub(crate) async fn prepare_analysis_preview(
    incident_state: State<'_, IncidentManager>,
    analysis_state: State<'_, AnalysisManager>,
    token: String,
    submission: PrepareAnalysisSubmission,
) -> Result<AnalysisPreviewView, String> {
    let incident = incident_state.inner().clone();
    let analysis = analysis_state.inner().clone();
    tauri::async_runtime::spawn_blocking(move || {
        let package = incident.exported_package(&token)?;
        logic::prepare_preview(&analysis, &package, &submission)
    })
    .await
    .map_err(|_| ERROR_TASK_FAILED.to_owned())?
}

/// Ejecuta el análisis confirmado en un hilo bloqueante con un solo trabajo
/// activo a la vez y cancelación mediante `CancellationToken`.
#[tauri::command]
pub(crate) async fn run_analysis(
    incident_state: State<'_, IncidentManager>,
    analysis_state: State<'_, AnalysisManager>,
    cli_state: State<'_, CliDiscoveryManager>,
    token: String,
    submission: RunAnalysisSubmission,
) -> Result<AnalysisRunView, String> {
    let incident = incident_state.inner().clone();
    let analysis = analysis_state.inner().clone();
    let cli = cli_state.inner().clone();
    tauri::async_runtime::spawn_blocking(move || {
        let package = incident.exported_package(&token)?;
        // La confirmación y el proveedor se comprueban antes de resolver el
        // binario (potencialmente grande) o lanzar nada.
        logic::validate_confirmed_submission(&analysis, &package, &submission)?;
        let executable = logic::resolve_claude_executable(&analysis, &cli)
            .map_err(|reason| reason.to_owned())?;
        let executor = logic::ClaudeProcessExecutor::new(executable);
        logic::run_analysis_core(&analysis, &package, &submission, &executor)
    })
    .await
    .map_err(|_| ERROR_TASK_FAILED.to_owned())?
}

/// Activa el `CancellationToken` del análisis activo del token indicado.
#[tauri::command]
pub(crate) fn cancel_analysis(state: State<'_, AnalysisManager>, token: String) {
    state.inner().cancel_active(&token);
}

/// Publica explícitamente el informe junto al paquete exportado.
#[tauri::command]
pub(crate) async fn save_analysis_report(
    incident_state: State<'_, IncidentManager>,
    analysis_state: State<'_, AnalysisManager>,
    token: String,
) -> Result<PublishedReportView, String> {
    let incident = incident_state.inner().clone();
    let analysis = analysis_state.inner().clone();
    tauri::async_runtime::spawn_blocking(move || {
        let package = incident.exported_package(&token)?;
        logic::save_report(&analysis, &package)
    })
    .await
    .map_err(|_| ERROR_TASK_FAILED.to_owned())?
}
