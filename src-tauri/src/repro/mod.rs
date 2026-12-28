//! Integración Tauri del plan de reproducción declarativo (`trace-repro`).
//!
//! El frontend solo aporta el token opaco del paquete exportado y la selección
//! vigente por IDs; el backend resuelve la ruta en `IncidentManager`, valida
//! integridad y correspondencia con el paquete, y publica Markdown y JSON en
//! una carpeta hermana nueva. Ningún comando ejecuta JUMP ni acciones del
//! escritorio.

pub(crate) mod logic;
#[cfg(test)]
mod tests;

pub(crate) use logic::{
    PublishedReproductionPlanView, ReproductionPlanView, ReproductionSubmission,
};

use tauri::State;

use crate::incident::IncidentManager;

const ERROR_TASK_FAILED: &str = "reproduction_task_failed";

/// Consulta el plan de reproducción declarativo del paquete exportado por
/// token, comprobando sesión, integridad y selección vigente.
#[tauri::command]
pub(crate) async fn open_reproduction_plan(
    incident_state: State<'_, IncidentManager>,
    token: String,
    submission: ReproductionSubmission,
) -> Result<ReproductionPlanView, String> {
    let incident = incident_state.inner().clone();
    tauri::async_runtime::spawn_blocking(move || {
        logic::open_reproduction_plan_for_tokens(&incident, &token, &submission)
    })
    .await
    .map_err(|_| ERROR_TASK_FAILED.to_owned())?
}

/// Guarda `reproduction-plan.md` y `reproduction-plan.json` junto al paquete
/// exportado, en un directorio nuevo y sin modificarlo ni sobrescribir nada.
#[tauri::command]
pub(crate) async fn save_reproduction_plan(
    incident_state: State<'_, IncidentManager>,
    token: String,
    submission: ReproductionSubmission,
) -> Result<PublishedReproductionPlanView, String> {
    let incident = incident_state.inner().clone();
    tauri::async_runtime::spawn_blocking(move || {
        logic::save_reproduction_plan_for_tokens(&incident, &token, &submission)
    })
    .await
    .map_err(|_| ERROR_TASK_FAILED.to_owned())?
}
