//! Lógica pura de exportación de incidentes desde un paquete de revisión
//! abierto por token y un destino elegido con el diálogo nativo.
//!
//! Ninguna ruta del sistema se acepta desde el frontend ni se devuelve en
//! errores o selecciones opacas. La exportación real la realiza el crate
//! `trace-incident`, que valida la sesión v0.2/v0.3, la revisión persistida,
//! los PNG seleccionados y la ausencia de sobrescrituras.

use std::collections::{BTreeMap, HashMap, VecDeque};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use serde::{Deserialize, Serialize};
use trace_evidence::Identifier;
use trace_incident::{
    export_incident_package, IncidentExportRequest, IncidentSource, PrivacyRegion,
    ReviewAnnotations,
};

use crate::review::{OpenedBundleRef, ReviewDraft, ReviewManager};

const MAX_DESTINATIONS: usize = 16;
const MAX_EXPORTED_PACKAGES: usize = 16;
const MAX_TOKEN_CHARS: usize = 120;
const MAX_DISPLAY_NAME_CHARS: usize = 120;
const ERROR_INVALID_SOURCE_ROOT: &str = "invalid_source_root";
const ERROR_INVALID_OUTPUT_PARENT: &str = "invalid_output_parent";
const ERROR_REVIEW_SESSION_MISMATCH: &str = "review_session_mismatch";
const ERROR_REVIEW_SESSION_DIGEST_MISMATCH: &str = "review_session_digest_mismatch";
const ERROR_UNKNOWN_SELECTED_SCREENSHOT: &str = "unknown_selected_screenshot";

/// Selección opaca de carpeta devuelta al frontend tras el diálogo nativo.
///
/// Solo contiene un identificador de destino en memoria del backend y un
/// nombre visible sin separadores de ruta; nunca expone la ruta elegida.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct DestinationSelection {
    pub(crate) destination_id: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(crate) display_name: Option<String>,
}

/// Región sensible confirmada en píxeles de la captura.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct PrivacyRegionPayload {
    pub(crate) x: u32,
    pub(crate) y: u32,
    pub(crate) width: u32,
    pub(crate) height: u32,
}

/// Regiones sensibles confirmadas para una captura seleccionada.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct ScreenshotPrivacyRegionsPayload {
    pub(crate) screenshot_id: String,
    pub(crate) regions: Vec<PrivacyRegionPayload>,
}

/// Petición de exportación equivalente a `IncidentExportRequest` en snake_case.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct IncidentExportRequestPayload {
    pub(crate) selected_screenshots: Vec<String>,
    /// IDs opacos de entradas guardadas en `logs.json`. Vacío preserva la
    /// exportación sin logs.
    #[serde(default)]
    pub(crate) selected_log_entries: Vec<String>,
    /// Regiones sensibles confirmadas por ID de captura seleccionada. Vacío
    /// conserva los PNG originales validados sin censura.
    #[serde(default)]
    pub(crate) privacy_regions: Vec<ScreenshotPrivacyRegionsPayload>,
}

/// Envío tipado desde `IncidentExport` al backend real.
///
/// Rechaza campos desconocidos para impedir que se cuelen rutas u opciones
/// arbitrarias en la exportación.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub(crate) struct IncidentExportSubmission {
    pub(crate) session_id: String,
    pub(crate) destination_id: String,
    pub(crate) request: IncidentExportRequestPayload,
    pub(crate) review: Option<ReviewDraft>,
}

/// Metadatos serializados de una captura validada incluida en el paquete.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub(crate) struct IncidentExportedScreenshotView {
    pub(crate) screenshot_id: String,
    pub(crate) package_path: String,
    pub(crate) width: u32,
    pub(crate) height: u32,
    pub(crate) sha256: String,
}

/// Metadatos serializados de una entrada guardada incluida en el paquete.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub(crate) struct IncidentExportedLogEntryView {
    pub(crate) entry_id: String,
    pub(crate) at_ms: u64,
    pub(crate) timestamp_utc: String,
    pub(crate) level: String,
    pub(crate) source_id: String,
    pub(crate) correlated_evidence_count: usize,
}

/// Resultado serializado equivalente a `IncidentExport` de `trace-incident`.
///
/// Los campos coinciden exactamente con el contrato TypeScript del frontend.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub(crate) struct IncidentExportView {
    pub(crate) package_dir: String,
    pub(crate) package_dir_name: String,
    pub(crate) zip_path: String,
    pub(crate) zip_file_name: String,
    pub(crate) zip_sha256: String,
    pub(crate) session_id: String,
    pub(crate) contract_version: String,
    /// Token opaco del paquete exportado; el an�lisis solo acepta este token,
    /// nunca rutas del frontend.
    pub(crate) package_token: String,
    pub(crate) selected_screenshots: Vec<IncidentExportedScreenshotView>,
    pub(crate) selected_log_entries: Vec<IncidentExportedLogEntryView>,
}

/// Selección explícita que originó un paquete exportado.
///
/// Se conserva en memoria y ligada al token opaco para comprobar que el plan
/// de reproducción y el análisis siguen correspondiendo a la exportación
/// vigente sin aceptar rutas ni selecciones arbitrarias del frontend.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct ExportedPackageSelection {
    pub(crate) selected_screenshots: Vec<String>,
    /// SHA-256 del PNG efectivamente incluido por captura (original validado o
    /// derivado censurado sin metadatos) para revalidarlo en planes y análisis.
    pub(crate) selected_screenshot_sha256: BTreeMap<String, String>,
    pub(crate) selected_log_entries: Vec<String>,
}

/// Referencia privada al paquete exportado que el an�lisis puede abrir por token.
///
/// La ruta nunca se serializa ni sale del backend.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct ExportedPackageRef {
    pub(crate) token: String,
    pub(crate) path: PathBuf,
    pub(crate) session_id: String,
    pub(crate) bundle_token: String,
    pub(crate) selection: ExportedPackageSelection,
}

#[derive(Default)]
struct DestinationState {
    next_token: u64,
    order: VecDeque<String>,
    paths: HashMap<String, PathBuf>,
    next_package_token: u64,
    package_order: VecDeque<String>,
    packages: HashMap<String, ExportedPackageRef>,
}

/// Estado en memoria de destinos elegidos explícitamente por el usuario.
///
/// Las rutas solo viven aquí y se asocian a tokens opacos; el frontend nunca
/// recibe ni aporta rutas del sistema.
#[derive(Clone, Default)]
pub struct IncidentManager {
    inner: Arc<Mutex<DestinationState>>,
}

impl IncidentManager {
    /// Registra una carpeta ya elegida por el diálogo nativo y devuelve su
    /// selección opaca.
    pub(crate) fn register_destination(&self, path: &Path) -> Result<DestinationSelection, String> {
        validate_output_directory(path)?;
        let display_name = display_name_from_path(path);
        let mut guard = self
            .inner
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        while guard.paths.len() >= MAX_DESTINATIONS {
            if let Some(oldest) = guard.order.pop_front() {
                guard.paths.remove(&oldest);
            } else {
                break;
            }
        }
        guard.next_token = guard.next_token.saturating_add(1);
        let destination_id = format!(
            "incident-destination-{}-{}",
            std::process::id(),
            guard.next_token
        );
        guard.order.push_back(destination_id.clone());
        guard
            .paths
            .insert(destination_id.clone(), path.to_path_buf());
        Ok(DestinationSelection {
            destination_id,
            display_name,
        })
    }

    /// Resuelve un token opaco a la carpeta elegida previamente.
    pub(crate) fn destination_path(&self, token: &str) -> Result<PathBuf, String> {
        if token.is_empty() || token.len() > MAX_TOKEN_CHARS || token.chars().any(char::is_control)
        {
            return Err(ERROR_INVALID_OUTPUT_PARENT.to_owned());
        }
        let guard = self
            .inner
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        guard
            .paths
            .get(token)
            .cloned()
            .ok_or_else(|| ERROR_INVALID_OUTPUT_PARENT.to_owned())
    }

    /// Conserva la ruta del paquete recién exportado bajo un token opaco
    /// ligado a la sesión, al paquete de revisión que lo originó y a la
    /// selección efectivamente exportada.
    ///
    /// Registrar una exportación nueva para el mismo paquete de revisión
    /// invalida los tokens anteriores: solo la exportación vigente puede
    /// consultarse o guardarse.
    pub(crate) fn register_exported_package(
        &self,
        path: &Path,
        session_id: &str,
        bundle_token: &str,
        selection: ExportedPackageSelection,
    ) -> String {
        let mut guard = self
            .inner
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        let stale_tokens: Vec<String> = guard
            .packages
            .iter()
            .filter(|(_, package)| package.bundle_token == bundle_token)
            .map(|(token, _)| token.clone())
            .collect();
        for stale in &stale_tokens {
            guard.packages.remove(stale);
        }
        guard
            .package_order
            .retain(|token| !stale_tokens.iter().any(|stale| stale == token));
        while guard.packages.len() >= MAX_EXPORTED_PACKAGES {
            if let Some(oldest) = guard.package_order.pop_front() {
                guard.packages.remove(&oldest);
            } else {
                break;
            }
        }
        guard.next_package_token = guard.next_package_token.saturating_add(1);
        let token = format!(
            "analysis-package-{}-{}",
            std::process::id(),
            guard.next_package_token
        );
        guard.package_order.push_back(token.clone());
        guard.packages.insert(
            token.clone(),
            ExportedPackageRef {
                token: token.clone(),
                path: path.to_path_buf(),
                session_id: session_id.to_owned(),
                bundle_token: bundle_token.to_owned(),
                selection,
            },
        );
        token
    }

    /// Resuelve un token opaco de paquete exportado para uso exclusivo del backend.
    pub(crate) fn exported_package(&self, token: &str) -> Result<ExportedPackageRef, String> {
        if token.is_empty() || token.len() > MAX_TOKEN_CHARS || token.chars().any(char::is_control)
        {
            return Err("invalid_analysis_token".to_owned());
        }
        let guard = self
            .inner
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        guard
            .packages
            .get(token)
            .cloned()
            .ok_or_else(|| "invalid_analysis_token".to_owned())
    }

    /// Elimina los tokens de paquetes exportados asociados a una sesi�n de
    /// revisi�n cerrada y devuelve sus tokens para invalidar el an�lisis.
    pub(crate) fn invalidate_bundle_exports(&self, bundle_token: &str) -> Vec<String> {
        let mut guard = self
            .inner
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        let removed: Vec<String> = guard
            .packages
            .iter()
            .filter(|(_, package)| package.bundle_token == bundle_token)
            .map(|(token, _)| token.clone())
            .collect();
        for token in &removed {
            guard.packages.remove(token);
        }
        guard
            .package_order
            .retain(|token| !removed.iter().any(|removed_token| removed_token == token));
        removed
    }
}

/// Exporta un incidente usando únicamente tokens opacos y la selección
/// explícita de capturas por ID.
///
/// La revisión persistida en `review.json` se relee con `trace-incident` al
/// exportar; además, si el frontend envía una revisión, debe coincidir
/// exactamente con la persistida para no exportar cambios obsoletos o
/// pendientes. Todos los errores son códigos estáticos sin rutas ni datos.
pub(crate) fn export_incident_for_tokens(
    review_manager: &ReviewManager,
    incident_manager: &IncidentManager,
    bundle_token: &str,
    submission: &IncidentExportSubmission,
) -> Result<IncidentExportView, String> {
    let bundle = review_manager
        .bundle_ref(bundle_token)
        .map_err(|_| ERROR_INVALID_SOURCE_ROOT.to_owned())?;
    if submission.session_id != bundle.session_id {
        return Err(ERROR_REVIEW_SESSION_MISMATCH.to_owned());
    }
    let output_parent = incident_manager.destination_path(&submission.destination_id)?;

    let source = IncidentSource::open(&bundle.root).map_err(|error| error.code().to_owned())?;
    verify_opened_bundle_snapshot(&source, &bundle)?;
    verify_persisted_review(
        submission.review.as_ref(),
        source.review(),
        &bundle.session_id,
    )?;

    let request = build_export_request(
        &submission.request.selected_screenshots,
        &submission.request.selected_log_entries,
        &submission.request.privacy_regions,
    )?;
    let export = export_incident_package(&source, &request, &output_parent)
        .map_err(|error| error.code().to_owned())?;
    let package_selection = ExportedPackageSelection {
        selected_screenshots: export
            .selected_screenshots
            .iter()
            .map(|screenshot| screenshot.screenshot_id.clone())
            .collect(),
        selected_screenshot_sha256: export
            .selected_screenshots
            .iter()
            .map(|screenshot| (screenshot.screenshot_id.clone(), screenshot.sha256.clone()))
            .collect(),
        selected_log_entries: export
            .selected_log_entries
            .iter()
            .map(|entry| entry.entry_id.clone())
            .collect(),
    };
    let package_token = incident_manager.register_exported_package(
        &export.package_dir,
        &export.session_id,
        bundle_token,
        package_selection,
    );

    Ok(IncidentExportView {
        package_dir: export.package_dir.to_string_lossy().into_owned(),
        package_dir_name: export.package_dir_name,
        zip_path: export.zip_path.to_string_lossy().into_owned(),
        zip_file_name: export.zip_file_name,
        zip_sha256: export.zip_sha256,
        session_id: export.session_id,
        contract_version: export.contract_version.to_owned(),
        package_token,
        selected_screenshots: export
            .selected_screenshots
            .into_iter()
            .map(|screenshot| IncidentExportedScreenshotView {
                screenshot_id: screenshot.screenshot_id,
                package_path: screenshot.package_path,
                width: screenshot.width,
                height: screenshot.height,
                sha256: screenshot.sha256,
            })
            .collect(),
        selected_log_entries: export
            .selected_log_entries
            .into_iter()
            .map(|entry| IncidentExportedLogEntryView {
                entry_id: entry.entry_id,
                at_ms: entry.at_ms,
                timestamp_utc: entry.timestamp_utc,
                level: entry.level,
                source_id: entry.source_id,
                correlated_evidence_count: entry.correlated_evidence_count,
            })
            .collect(),
    })
}

fn verify_opened_bundle_snapshot(
    source: &IncidentSource,
    bundle: &OpenedBundleRef,
) -> Result<(), String> {
    if source.session().session_id().as_str() != bundle.session_id
        || source.session().contract_version() != bundle.contract_version
        || source.session_sha256() != bundle.session_sha256
    {
        return Err(ERROR_REVIEW_SESSION_DIGEST_MISMATCH.to_owned());
    }
    Ok(())
}

fn verify_persisted_review(
    submitted: Option<&ReviewDraft>,
    persisted: Option<&ReviewAnnotations>,
    session_id: &str,
) -> Result<(), String> {
    if let Some(draft) = submitted {
        if draft.session_id != session_id {
            return Err(ERROR_REVIEW_SESSION_MISMATCH.to_owned());
        }
    }
    match (submitted, persisted) {
        (None, None) => Ok(()),
        (Some(draft), Some(persisted)) => {
            if draft.session_id != persisted.session_id {
                return Err(ERROR_REVIEW_SESSION_MISMATCH.to_owned());
            }
            if review_matches_persisted(draft, persisted) {
                Ok(())
            } else {
                Err(ERROR_REVIEW_SESSION_DIGEST_MISMATCH.to_owned())
            }
        }
        (Some(_), None) | (None, Some(_)) => Err(ERROR_REVIEW_SESSION_DIGEST_MISMATCH.to_owned()),
    }
}

fn review_matches_persisted(draft: &ReviewDraft, persisted: &ReviewAnnotations) -> bool {
    if draft.session_id != persisted.session_id
        || draft.expected != persisted.expected
        || draft.observed != persisted.observed
        || draft.bug_markers.len() != persisted.bug_markers.len()
    {
        return false;
    }
    draft
        .bug_markers
        .iter()
        .zip(persisted.bug_markers.iter())
        .all(|(left, right)| {
            left.event_index == right.event_index
                && left.at_ms == right.at_ms
                && left.note == right.note
        })
}

fn build_export_request(
    selected_screenshots: &[String],
    selected_log_entries: &[String],
    privacy_regions: &[ScreenshotPrivacyRegionsPayload],
) -> Result<IncidentExportRequest, String> {
    let mut request = IncidentExportRequest::new();
    for raw_id in selected_screenshots {
        let identifier = Identifier::new(raw_id.clone())
            .map_err(|_| ERROR_UNKNOWN_SELECTED_SCREENSHOT.to_owned())?;
        request = request.with_screenshot(identifier);
    }
    for entry in privacy_regions {
        let identifier = Identifier::new(entry.screenshot_id.clone())
            .map_err(|_| ERROR_UNKNOWN_SELECTED_SCREENSHOT.to_owned())?;
        let regions = entry
            .regions
            .iter()
            .map(|region| PrivacyRegion::new(region.x, region.y, region.width, region.height));
        request = request.with_privacy_regions(identifier, regions);
    }
    request = request.with_log_entries(selected_log_entries.iter().cloned());
    Ok(request)
}

fn validate_output_directory(path: &Path) -> Result<(), String> {
    let metadata =
        fs::symlink_metadata(path).map_err(|_| ERROR_INVALID_OUTPUT_PARENT.to_owned())?;
    if is_reparse_or_symlink(&metadata) || !metadata.is_dir() {
        return Err(ERROR_INVALID_OUTPUT_PARENT.to_owned());
    }
    Ok(())
}

fn is_reparse_or_symlink(metadata: &fs::Metadata) -> bool {
    if metadata.file_type().is_symlink() {
        return true;
    }
    #[cfg(target_os = "windows")]
    {
        use std::os::windows::fs::MetadataExt;
        if metadata.file_attributes() & 0x400 != 0 {
            return true;
        }
    }
    false
}

fn display_name_from_path(path: &Path) -> Option<String> {
    let name = path.file_name()?.to_str()?.trim();
    if name.is_empty() || name.chars().count() > MAX_DISPLAY_NAME_CHARS {
        return None;
    }
    if name
        .chars()
        .any(|character| character.is_control() || matches!(character, '/' | '\\' | ':'))
    {
        return None;
    }
    Some(name.to_owned())
}
