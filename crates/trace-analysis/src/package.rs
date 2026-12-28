//! Apertura y validación íntegra del paquete de incidente exportado.
//!
//! Solo se lee la raíz canónica del paquete (`manifest.json` y los archivos
//! que este declara). Nunca se resuelven rutas hacia la sesión original ni se
//! leen archivos ajenos al inventario verificado.

use std::collections::{BTreeMap, BTreeSet, HashSet};
use std::fmt;
use std::path::{Path, PathBuf};

use crate::context::{build_preview, AnalysisRequest, ModelInputPreview};
use crate::contract::{valid_contract_version, valid_identifier, valid_sha256};
use crate::digest::sha256_hex;
use crate::error::AnalysisError;
use crate::fs_safe::{
    canonical_real_directory, is_safe_relative, read_with_limit, verify_package_tree,
};
use crate::limits::{
    AGENT_INSTRUCTIONS_FILE, BUG_REPORT_FILE, FILTERED_LOGS_FILE, LOG_REFERENCES_FILE,
    MANIFEST_FILE, MANIFEST_VERSION, MAX_FILTERED_LOGS_BYTES, MAX_IMAGE_FILE_BYTES,
    MAX_MANIFEST_BYTES, MAX_MARKDOWN_BYTES, MAX_PACKAGE_BYTES, MAX_PACKAGE_FILES, MAX_STEPS_BYTES,
    PACKAGE_SCHEMA, REPRODUCTION_FILE, STEPS_FILE,
};
use crate::logs::{validate_logs, ValidatedLogs};
use crate::model::{LogsFileRaw, ManifestEntryRaw, ManifestFileRaw, StepsFileRaw};
use crate::png::{decode_png_checked, validate_png_header};
use crate::steps::{validate_steps, ValidatedSteps};

/// Captura disponible en el paquete exportado para seleccionarla explícitamente.
///
/// Esta lista solo describe opciones para el anfitrión; no implica que la
/// imagen se vaya a incluir en la vista previa. Por defecto no hay ninguna
/// seleccionada.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ScreenshotCandidate {
    /// Identificador de la captura en el catálogo de la sesión.
    pub screenshot_id: String,
    /// Ruta relativa segura dentro del paquete.
    pub package_path: String,
    /// Ancho real validado del PNG.
    pub width: u32,
    /// Alto real validado del PNG.
    pub height: u32,
    /// SHA-256 de los bytes exactos del PNG.
    pub sha256: String,
    /// Tamaño exacto del archivo PNG en bytes.
    pub bytes: u64,
}

/// Entrada de log filtrada disponible en el paquete para selección explícita.
///
/// No expone el mensaje ni etiquetas: solo metadatos no sensibles. La
/// inclusión en la vista previa requiere seleccionarla por `entry_id`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LogEntryCandidate {
    /// Identificador opaco de la entrada en `filtered-logs.json`.
    pub entry_id: String,
    /// Offset en milisegundos desde el inicio de la sesión.
    pub at_ms: u64,
    /// Marca de tiempo UTC normalizada.
    pub timestamp_utc: String,
    /// Nivel canónico de la entrada.
    pub level: String,
    /// Fuente opaca (`source-N`); nunca una ruta.
    pub source_id: String,
    /// Número de eventos correlacionados temporalmente en el paquete.
    pub correlated_evidence_count: usize,
}

#[derive(Debug)]
struct VerifiedManifest {
    session_id: String,
    contract_version: String,
    source_session_sha256: String,
    files: BTreeMap<String, ManifestEntryRaw>,
}

fn invalid_manifest(field: &'static str, reason: &'static str) -> AnalysisError {
    AnalysisError::InvalidManifest { field, reason }
}

fn expected_media_type(path: &str) -> &'static str {
    if path.ends_with(".png") {
        "image/png"
    } else if path.ends_with(".json") {
        "application/json"
    } else if path.ends_with(".md") {
        "text/markdown; charset=utf-8"
    } else {
        "application/octet-stream"
    }
}

fn file_limit(path: &str) -> Result<usize, AnalysisError> {
    match path {
        STEPS_FILE => Ok(MAX_STEPS_BYTES),
        FILTERED_LOGS_FILE => Ok(MAX_FILTERED_LOGS_BYTES),
        BUG_REPORT_FILE | REPRODUCTION_FILE | AGENT_INSTRUCTIONS_FILE | LOG_REFERENCES_FILE => {
            Ok(MAX_MARKDOWN_BYTES)
        }
        _ if path.ends_with(".png") => Ok(MAX_IMAGE_FILE_BYTES),
        _ => Err(invalid_manifest("files.path", "unsupported_file")),
    }
}

fn validate_manifest(raw: ManifestFileRaw) -> Result<VerifiedManifest, AnalysisError> {
    if raw.manifest_version != MANIFEST_VERSION || raw.package_schema != PACKAGE_SCHEMA {
        return Err(AnalysisError::UnsupportedManifestContract);
    }
    if !valid_contract_version(&raw.contract_version) {
        return Err(AnalysisError::UnsupportedManifestContract);
    }
    if !valid_identifier(&raw.session_id) {
        return Err(invalid_manifest("session_id", "invalid_identifier"));
    }
    if !valid_sha256(&raw.source_session_sha256) {
        return Err(invalid_manifest("source_session_sha256", "invalid_digest"));
    }
    if raw.files.is_empty() || raw.files.len() > MAX_PACKAGE_FILES {
        return Err(invalid_manifest("files", "invalid_count"));
    }
    let mut files = BTreeMap::new();
    let mut total_bytes: usize = 0;
    let mut png_paths = 0usize;
    for entry in raw.files {
        if !is_safe_relative(&entry.path) {
            return Err(AnalysisError::UnsafePackagePath);
        }
        if entry.path == MANIFEST_FILE {
            return Err(invalid_manifest("files.path", "manifest_self_listed"));
        }
        let known_root_file = matches!(
            entry.path.as_str(),
            BUG_REPORT_FILE
                | REPRODUCTION_FILE
                | AGENT_INSTRUCTIONS_FILE
                | STEPS_FILE
                | FILTERED_LOGS_FILE
                | LOG_REFERENCES_FILE
        );
        if !known_root_file && !entry.path.ends_with(".png") {
            return Err(invalid_manifest("files.path", "unexpected_file"));
        }
        if !valid_sha256(&entry.sha256) {
            return Err(invalid_manifest("files.sha256", "invalid_digest"));
        }
        if entry.media_type != expected_media_type(&entry.path) {
            return Err(invalid_manifest(
                "files.media_type",
                "unexpected_media_type",
            ));
        }
        let limit = file_limit(&entry.path)?;
        if entry.bytes > limit as u64 {
            return Err(AnalysisError::PackageFileTooLarge { max: limit });
        }
        let bytes = usize::try_from(entry.bytes).map_err(|_| AnalysisError::PackageTooLarge {
            max: MAX_PACKAGE_BYTES,
        })?;
        total_bytes = total_bytes
            .checked_add(bytes)
            .ok_or(AnalysisError::PackageTooLarge {
                max: MAX_PACKAGE_BYTES,
            })?;
        if total_bytes > MAX_PACKAGE_BYTES {
            return Err(AnalysisError::PackageTooLarge {
                max: MAX_PACKAGE_BYTES,
            });
        }
        if entry.path.ends_with(".png") {
            png_paths += 1;
        }
        if files.insert(entry.path.clone(), entry).is_some() {
            return Err(invalid_manifest("files.path", "duplicate_path"));
        }
    }
    for required in [
        BUG_REPORT_FILE,
        REPRODUCTION_FILE,
        AGENT_INSTRUCTIONS_FILE,
        STEPS_FILE,
    ] {
        if !files.contains_key(required) {
            return Err(AnalysisError::MissingRequiredPackageFile);
        }
    }
    let has_filtered_logs = files.contains_key(FILTERED_LOGS_FILE);
    let has_log_references = files.contains_key(LOG_REFERENCES_FILE);
    if has_filtered_logs != has_log_references {
        return Err(AnalysisError::MissingRequiredPackageFile);
    }
    if png_paths > crate::limits::MAX_SELECTED_EXPORT_SCREENSHOTS {
        return Err(invalid_manifest("files", "too_many_png_files"));
    }
    Ok(VerifiedManifest {
        session_id: raw.session_id,
        contract_version: raw.contract_version,
        source_session_sha256: raw.source_session_sha256,
        files,
    })
}

fn validate_steps_manifest(
    steps: &ValidatedSteps,
    manifest: &VerifiedManifest,
    png_dims: &BTreeMap<String, (u32, u32)>,
    manifest_files: &BTreeMap<String, ManifestEntryRaw>,
) -> Result<(), AnalysisError> {
    if steps.session_id != manifest.session_id {
        return Err(AnalysisError::InvalidStepsContract {
            field: "session_id",
            reason: "manifest_mismatch",
        });
    }
    if steps.contract_version != manifest.contract_version {
        return Err(AnalysisError::InvalidStepsContract {
            field: "contract_version",
            reason: "manifest_mismatch",
        });
    }
    if steps.source_session_sha256 != manifest.source_session_sha256 {
        return Err(AnalysisError::InvalidStepsContract {
            field: "source_session_sha256",
            reason: "manifest_mismatch",
        });
    }
    let mut referenced_paths: HashSet<&str> = HashSet::new();
    for selected in &steps.selected_screenshots {
        let Some(entry) = manifest_files.get(&selected.package_path) else {
            return Err(AnalysisError::InvalidStepsContract {
                field: "selected_screenshots.package_path",
                reason: "missing_manifest_file",
            });
        };
        if entry.media_type != "image/png" {
            return Err(AnalysisError::InvalidStepsContract {
                field: "selected_screenshots.package_path",
                reason: "not_png",
            });
        }
        if entry.sha256 != selected.sha256 {
            return Err(AnalysisError::InvalidStepsContract {
                field: "selected_screenshots.sha256",
                reason: "manifest_sha256_mismatch",
            });
        }
        let Some(dims) = png_dims.get(&selected.package_path) else {
            return Err(AnalysisError::InvalidStepsContract {
                field: "selected_screenshots.package_path",
                reason: "missing_png_metadata",
            });
        };
        if *dims != (selected.width, selected.height) {
            return Err(AnalysisError::PngDimensionsMismatch);
        }
        referenced_paths.insert(selected.package_path.as_str());
    }
    for path in manifest_files.keys() {
        if path.ends_with(".png") && !referenced_paths.contains(path.as_str()) {
            return Err(invalid_manifest("files.path", "unreferenced_png"));
        }
    }
    Ok(())
}

/// Paquete de incidente ya exportado y validado en memoria.
///
/// `IncidentPackage::open` verifica manifiesto, tamaños, SHA-256, PNG,
/// contratos de `steps.json`/`filtered-logs.json` y referencias internas. Las
/// decisiones de selección para la vista previa se toman después con
/// [`AnalysisRequest`].
pub struct IncidentPackage {
    root: PathBuf,
    session_id: String,
    contract_version: &'static str,
    source_session_sha256: String,
    manifest_sha256: String,
    manifest_file_count: usize,
    steps: ValidatedSteps,
    logs: Option<ValidatedLogs>,
    screenshot_candidates: Vec<ScreenshotCandidate>,
    log_entry_candidates: Vec<LogEntryCandidate>,
}

impl fmt::Debug for IncidentPackage {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("IncidentPackage")
            .field("session_id", &self.session_id)
            .field("contract_version", &self.contract_version)
            .field("manifest_file_count", &self.manifest_file_count)
            .field("steps", &self.steps.steps.len())
            .field("screenshot_candidates", &self.screenshot_candidates.len())
            .field("log_entry_candidates", &self.log_entry_candidates.len())
            .finish()
    }
}

impl IncidentPackage {
    /// Abre y valida un paquete de incidente exportado por `trace-incident`.
    ///
    /// Rechaza raíces no regulares, enlaces simbólicos o puntos de reanálisis,
    /// rutas no relativas, archivos no listados, tamaños/SHA-256 incorrectos,
    /// contratos inválidos y referencias rotas. No lee ni recorre la sesión
    /// original.
    pub fn open(root: &Path) -> Result<Self, AnalysisError> {
        let canonical_root =
            canonical_real_directory(root).ok_or(AnalysisError::InvalidPackageRoot)?;

        let manifest_bytes = match read_with_limit(
            &canonical_root,
            MANIFEST_FILE,
            MAX_MANIFEST_BYTES,
            "read_manifest",
        ) {
            Ok(bytes) => bytes,
            Err(AnalysisError::PackageFileMissing) => {
                return Err(AnalysisError::MissingRequiredPackageFile);
            }
            Err(error) => return Err(error),
        };
        let manifest_sha256 = sha256_hex(&manifest_bytes);
        let manifest_raw: ManifestFileRaw = serde_json::from_slice(&manifest_bytes)
            .map_err(|_| AnalysisError::InvalidManifestJson)?;
        let manifest = validate_manifest(manifest_raw)?;

        let mut expected_files: BTreeSet<String> = manifest.files.keys().cloned().collect();
        expected_files.insert(MANIFEST_FILE.to_owned());
        verify_package_tree(&canonical_root, &expected_files)?;

        let mut steps_bytes: Option<Vec<u8>> = None;
        let mut logs_bytes: Option<Vec<u8>> = None;
        let mut png_dims: BTreeMap<String, (u32, u32)> = BTreeMap::new();
        for (path, entry) in &manifest.files {
            let limit = file_limit(path)?;
            let bytes = read_with_limit(&canonical_root, path, limit, "read_package_file")
                .map_err(|error| match error {
                    AnalysisError::PackageFileMissing => AnalysisError::PackageFileMissing,
                    other => other,
                })?;
            if bytes.len() as u64 != entry.bytes {
                return Err(AnalysisError::ManifestSizeMismatch);
            }
            if sha256_hex(&bytes) != entry.sha256 {
                return Err(AnalysisError::ManifestSha256Mismatch);
            }
            if path == STEPS_FILE {
                steps_bytes = Some(bytes);
            } else if path == FILTERED_LOGS_FILE {
                logs_bytes = Some(bytes);
            } else if path.ends_with(".png") {
                let dims = validate_png_header(&bytes)?;
                png_dims.insert(path.clone(), dims);
            }
        }

        let steps_bytes = steps_bytes.ok_or(AnalysisError::MissingRequiredPackageFile)?;
        let steps_raw: StepsFileRaw =
            serde_json::from_slice(&steps_bytes).map_err(|_| AnalysisError::InvalidStepsJson)?;
        let steps = validate_steps(steps_raw)?;
        validate_steps_manifest(&steps, &manifest, &png_dims, &manifest.files)?;

        let logs = match logs_bytes {
            Some(bytes) => {
                let logs_raw: LogsFileRaw = serde_json::from_slice(&bytes)
                    .map_err(|_| AnalysisError::InvalidFilteredLogsJson)?;
                Some(validate_logs(logs_raw, &steps)?)
            }
            None => None,
        };

        if let Some(logs) = &logs {
            if logs.session_id != manifest.session_id
                || logs.contract_version != manifest.contract_version
                || logs.source_session_sha256 != manifest.source_session_sha256
            {
                return Err(AnalysisError::InvalidFilteredLogsContract {
                    field: "session_id",
                    reason: "manifest_mismatch",
                });
            }
        }

        for uncertainty in &steps.uncertainty {
            if let Some(entry_id) = &uncertainty.entry_id {
                let exists = logs.as_ref().is_some_and(|logs| {
                    logs.entries.iter().any(|entry| entry.entry_id == *entry_id)
                });
                if !exists {
                    return Err(AnalysisError::InvalidStepsContract {
                        field: "uncertainty.entry_id",
                        reason: "unknown_entry",
                    });
                }
            }
        }

        let screenshot_candidates = steps
            .selected_screenshots
            .iter()
            .filter_map(|selected| {
                manifest
                    .files
                    .get(&selected.package_path)
                    .map(|entry| ScreenshotCandidate {
                        screenshot_id: selected.screenshot_id.clone(),
                        package_path: selected.package_path.clone(),
                        width: selected.width,
                        height: selected.height,
                        sha256: selected.sha256.clone(),
                        bytes: entry.bytes,
                    })
            })
            .collect();
        let log_entry_candidates = logs
            .as_ref()
            .map(|logs| {
                logs.entries
                    .iter()
                    .map(|entry| LogEntryCandidate {
                        entry_id: entry.entry_id.clone(),
                        at_ms: entry.at_ms,
                        timestamp_utc: entry.timestamp_utc.clone(),
                        level: entry.level.clone(),
                        source_id: entry.source_id.clone(),
                        correlated_evidence_count: entry.correlated_evidence.len(),
                    })
                    .collect()
            })
            .unwrap_or_default();

        Ok(Self {
            root: canonical_root,
            session_id: manifest.session_id,
            contract_version: steps.contract_version,
            source_session_sha256: manifest.source_session_sha256,
            manifest_sha256,
            manifest_file_count: manifest.files.len(),
            steps,
            logs,
            screenshot_candidates,
            log_entry_candidates,
        })
    }

    /// Identificador validado de la sesión del paquete.
    pub fn session_id(&self) -> &str {
        &self.session_id
    }

    /// Versión del contrato de evidencia (`"0.2"` o `"0.3"`).
    pub fn contract_version(&self) -> &'static str {
        self.contract_version
    }

    /// SHA-256 de la sesión de origen declarado y coherente en el paquete.
    pub fn source_session_sha256(&self) -> &str {
        &self.source_session_sha256
    }

    /// SHA-256 de los bytes exactos de `manifest.json` verificado.
    pub fn manifest_sha256(&self) -> &str {
        &self.manifest_sha256
    }

    /// Capturas exportadas disponibles para selección explícita.
    pub fn screenshot_candidates(&self) -> &[ScreenshotCandidate] {
        &self.screenshot_candidates
    }

    /// Entradas de log filtradas disponibles para selección explícita.
    pub fn log_entry_candidates(&self) -> &[LogEntryCandidate] {
        &self.log_entry_candidates
    }

    /// Indica si el paquete incluye `filtered-logs.json` y `LOG_REFERENCES.md`.
    pub fn has_filtered_logs(&self) -> bool {
        self.logs.is_some()
    }

    /// Prepara la vista previa de entrada a modelos con selección explícita.
    ///
    /// Una [`AnalysisRequest`] vacía (valor por defecto) no incluye ninguna
    /// imagen ni entrada de log. No se interpretan referencias Markdown ni
    /// campos libres para decidir la selección.
    pub fn prepare_model_input(
        &self,
        request: &AnalysisRequest,
    ) -> Result<ModelInputPreview, AnalysisError> {
        build_preview(self, request)
    }

    pub(crate) fn steps(&self) -> &ValidatedSteps {
        &self.steps
    }

    pub(crate) fn logs(&self) -> Option<&ValidatedLogs> {
        self.logs.as_ref()
    }

    pub(crate) fn manifest_file_count(&self) -> usize {
        self.manifest_file_count
    }

    pub(crate) fn load_image_bytes(
        &self,
        candidate: &ScreenshotCandidate,
    ) -> Result<Vec<u8>, AnalysisError> {
        let bytes = read_with_limit(
            &self.root,
            &candidate.package_path,
            MAX_IMAGE_FILE_BYTES,
            "read_screenshot",
        )?;
        if bytes.len() as u64 != candidate.bytes {
            return Err(AnalysisError::ManifestSizeMismatch);
        }
        if sha256_hex(&bytes) != candidate.sha256 {
            return Err(AnalysisError::ManifestSha256Mismatch);
        }
        decode_png_checked(&bytes, candidate.width, candidate.height)?;
        Ok(bytes)
    }
}
