//! Lógica del backend para consultar y guardar el plan de reproducción de un
//! paquete de incidente recién exportado.
//!
//! No se aceptan rutas del frontend: el paquete se resuelve exclusivamente con
//! el token opaco que ya usa el análisis (`IncidentManager`). La selección
//! enviada debe coincidir con la registrada al exportar y con el contenido
//! validado del paquete. El plan se reconstruye siempre con `trace-repro` y se
//! publica en una carpeta hermana nueva, sin modificar el paquete original.

use std::collections::{BTreeMap, BTreeSet};

use trace_analysis::{IncidentPackage, ScreenshotCandidate};
use trace_repro::{
    build_reproduction_plan, write_reproduction_plan, ReproductionPlan, PLAN_JSON_FILE,
    PLAN_MARKDOWN_FILE,
};

use crate::incident::logic::{ExportedPackageRef, IncidentManager};

pub(crate) const ERROR_SESSION_MISMATCH: &str = "reproduction_session_mismatch";
pub(crate) const ERROR_SELECTION_STALE: &str = "reproduction_selection_stale";
pub(crate) const ERROR_PACKAGE_CHANGED: &str = "reproduction_package_changed";
pub(crate) const ERROR_OUTPUT_UNEXPECTED: &str = "reproduction_output_unexpected";

const MAX_SELECTION_ID_CHARS: usize = 128;
const MAX_SELECTION_ITEMS: usize = 10_000;

/// Selección vigente que el frontend declara para el paquete exportado.
///
/// Solo contiene IDs de capturas y de entradas guardadas. `deny_unknown_fields`
/// impide colar rutas, destinos u otras opciones arbitrarias.
#[derive(Debug, Clone, PartialEq, Eq, serde::Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub(crate) struct ReproductionSubmission {
    pub(crate) session_id: String,
    pub(crate) selected_screenshots: Vec<String>,
    pub(crate) selected_log_entries: Vec<String>,
}

/// Metadatos de los dos documentos que genera `trace-repro`.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
pub(crate) struct ReproductionDocumentView {
    pub(crate) markdown_file_name: &'static str,
    pub(crate) json_file_name: &'static str,
    pub(crate) markdown_bytes: usize,
    pub(crate) json_bytes: usize,
    pub(crate) markdown_sha256: String,
    pub(crate) json_sha256: String,
}

/// Plan validado y metadatos de sus documentos, sin rutas locales.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
pub(crate) struct ReproductionPlanView {
    pub(crate) plan: ReproductionPlan,
    pub(crate) document: ReproductionDocumentView,
}

/// Resultado de publicar el plan junto al paquete; nunca incluye rutas.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
pub(crate) struct PublishedReproductionPlanView {
    pub(crate) directory_name: String,
    pub(crate) markdown_file_name: &'static str,
    pub(crate) json_file_name: &'static str,
    pub(crate) markdown_sha256: String,
    pub(crate) json_sha256: String,
    pub(crate) markdown_bytes: usize,
    pub(crate) json_bytes: usize,
}

fn validate_selection_shape(submission: &ReproductionSubmission) -> Result<(), String> {
    if submission.session_id.is_empty() || submission.session_id.len() > 64 {
        return Err(ERROR_SESSION_MISMATCH.to_owned());
    }
    for list in [
        &submission.selected_screenshots,
        &submission.selected_log_entries,
    ] {
        if list.len() > MAX_SELECTION_ITEMS {
            return Err(ERROR_SELECTION_STALE.to_owned());
        }
        for item in list {
            if item.is_empty()
                || item.len() > MAX_SELECTION_ID_CHARS
                || item.chars().any(char::is_control)
            {
                return Err(ERROR_SELECTION_STALE.to_owned());
            }
        }
    }
    Ok(())
}

fn validate_package_for_submission(
    incident: &IncidentManager,
    token: &str,
    submission: &ReproductionSubmission,
) -> Result<ExportedPackageRef, String> {
    validate_selection_shape(submission)?;
    let package = incident.exported_package(token)?;
    if submission.session_id != package.session_id {
        return Err(ERROR_SESSION_MISMATCH.to_owned());
    }
    if submission.selected_screenshots != package.selection.selected_screenshots
        || submission.selected_log_entries != package.selection.selected_log_entries
    {
        return Err(ERROR_SELECTION_STALE.to_owned());
    }
    Ok(package)
}

fn validate_package_and_plan_hashes(
    package: &ExportedPackageRef,
    verified: &IncidentPackage,
    plan: &ReproductionPlan,
) -> Result<(), String> {
    let registered_hashes = &package.selection.selected_screenshot_sha256;
    let registered_ids: BTreeSet<&str> = package
        .selection
        .selected_screenshots
        .iter()
        .map(String::as_str)
        .collect();
    if registered_hashes.len() != registered_ids.len()
        || registered_ids
            .iter()
            .any(|screenshot_id| !registered_hashes.contains_key(*screenshot_id))
    {
        return Err(ERROR_PACKAGE_CHANGED.to_owned());
    }

    let candidates: BTreeMap<&str, &ScreenshotCandidate> = verified
        .screenshot_candidates()
        .iter()
        .map(|candidate| (candidate.screenshot_id.as_str(), candidate))
        .collect();
    for candidate in verified.screenshot_candidates() {
        let Some(expected_sha256) = registered_hashes.get(&candidate.screenshot_id) else {
            return Err(ERROR_PACKAGE_CHANGED.to_owned());
        };
        if expected_sha256 != &candidate.sha256 {
            return Err(ERROR_PACKAGE_CHANGED.to_owned());
        }
        let bytes = std::fs::read(package.path.join(&candidate.package_path))
            .map_err(|_| ERROR_PACKAGE_CHANGED.to_owned())?;
        if bytes.len() as u64 != candidate.bytes
            || crate::capture::sha256_hex(&bytes) != candidate.sha256
        {
            return Err(ERROR_PACKAGE_CHANGED.to_owned());
        }
    }

    for image in &plan.reference_images {
        let Some(candidate) = candidates.get(image.screenshot_id.as_str()) else {
            return Err(ERROR_PACKAGE_CHANGED.to_owned());
        };
        if image.package_path != candidate.package_path
            || image.width != candidate.width
            || image.height != candidate.height
            || image.sha256 != candidate.sha256
            || registered_hashes.get(&image.screenshot_id) != Some(&image.sha256)
        {
            return Err(ERROR_PACKAGE_CHANGED.to_owned());
        }
    }

    for uncertainty in &plan.uncertainties {
        if uncertainty.code != "screenshot_redacted" {
            continue;
        }
        let Some(screenshot_id) = uncertainty.screenshot_id.as_deref() else {
            return Err(ERROR_PACKAGE_CHANGED.to_owned());
        };
        if !candidates.contains_key(screenshot_id) || !registered_hashes.contains_key(screenshot_id)
        {
            return Err(ERROR_PACKAGE_CHANGED.to_owned());
        }
    }
    Ok(())
}

fn checked_plan(
    package: &ExportedPackageRef,
    submission: &ReproductionSubmission,
) -> Result<(ReproductionPlan, String, String), String> {
    let plan = build_reproduction_plan(&package.path).map_err(|error| error.code().to_owned())?;
    let verified = IncidentPackage::open(&package.path).map_err(|error| error.code().to_owned())?;

    if plan.session_id != package.session_id
        || verified.session_id() != package.session_id
        || plan.session_id != submission.session_id
    {
        return Err(ERROR_SESSION_MISMATCH.to_owned());
    }
    if plan.manifest_sha256 != verified.manifest_sha256()
        || plan.source_session_sha256 != verified.source_session_sha256()
        || plan.contract_version != verified.contract_version()
    {
        return Err(ERROR_PACKAGE_CHANGED.to_owned());
    }

    let package_screenshots: Vec<&str> = verified
        .screenshot_candidates()
        .iter()
        .map(|candidate| candidate.screenshot_id.as_str())
        .collect();
    let package_logs: Vec<&str> = verified
        .log_entry_candidates()
        .iter()
        .map(|candidate| candidate.entry_id.as_str())
        .collect();
    if package_screenshots
        != submission
            .selected_screenshots
            .iter()
            .map(String::as_str)
            .collect::<Vec<_>>()
        || package_logs
            != submission
                .selected_log_entries
                .iter()
                .map(String::as_str)
                .collect::<Vec<_>>()
    {
        return Err(ERROR_SELECTION_STALE.to_owned());
    }
    validate_package_and_plan_hashes(package, &verified, &plan)?;

    let json = plan.to_json().map_err(|error| error.code().to_owned())?;
    let markdown = plan
        .to_markdown()
        .map_err(|error| error.code().to_owned())?;
    Ok((plan, json, markdown))
}

fn document_view(json: &str, markdown: &str) -> ReproductionDocumentView {
    ReproductionDocumentView {
        markdown_file_name: PLAN_MARKDOWN_FILE,
        json_file_name: PLAN_JSON_FILE,
        markdown_bytes: markdown.len(),
        json_bytes: json.len(),
        markdown_sha256: crate::capture::sha256_hex(markdown.as_bytes()),
        json_sha256: crate::capture::sha256_hex(json.as_bytes()),
    }
}

/// Consulta el plan de reproducción validando token, sesión, integridad y
/// selección vigente.
pub(crate) fn open_reproduction_plan_for_tokens(
    incident: &IncidentManager,
    token: &str,
    submission: &ReproductionSubmission,
) -> Result<ReproductionPlanView, String> {
    let package = validate_package_for_submission(incident, token, submission)?;
    let (plan, json, markdown) = checked_plan(&package, submission)?;
    let document = document_view(&json, &markdown);
    Ok(ReproductionPlanView { plan, document })
}

/// Guarda Markdown y JSON en `<padre-del-paquete>/trace-repro-<sesión>/`
/// después de revalidar integridad y selección, sin tocar el paquete.
pub(crate) fn save_reproduction_plan_for_tokens(
    incident: &IncidentManager,
    token: &str,
    submission: &ReproductionSubmission,
) -> Result<PublishedReproductionPlanView, String> {
    let package = validate_package_for_submission(incident, token, submission)?;
    let (plan, json, markdown) = checked_plan(&package, submission)?;
    let document = document_view(&json, &markdown);

    let output_parent = package
        .path
        .parent()
        .ok_or_else(|| "invalid_output_parent".to_owned())?;
    let written = write_reproduction_plan(&plan, &package.path, output_parent)
        .map_err(|error| error.code().to_owned())?;

    let expected_directory = format!("trace-repro-{}", plan.session_id);
    let directory_name = written
        .output_dir
        .file_name()
        .and_then(|name| name.to_str())
        .map(str::to_owned)
        .filter(|name| name == &expected_directory)
        .ok_or_else(|| ERROR_OUTPUT_UNEXPECTED.to_owned())?;
    if written.json_path.file_name().and_then(|name| name.to_str()) != Some(PLAN_JSON_FILE)
        || written
            .markdown_path
            .file_name()
            .and_then(|name| name.to_str())
            != Some(PLAN_MARKDOWN_FILE)
        || written.json_sha256 != document.json_sha256
        || written.markdown_sha256 != document.markdown_sha256
    {
        return Err(ERROR_OUTPUT_UNEXPECTED.to_owned());
    }

    Ok(PublishedReproductionPlanView {
        directory_name,
        markdown_file_name: PLAN_MARKDOWN_FILE,
        json_file_name: PLAN_JSON_FILE,
        markdown_sha256: written.markdown_sha256,
        json_sha256: written.json_sha256,
        markdown_bytes: document.markdown_bytes,
        json_bytes: document.json_bytes,
    })
}
