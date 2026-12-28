//! Exportación local, portable y sin sobrescritura del paquete de incidente.

use std::collections::{BTreeMap, HashMap, HashSet};
use std::fs::{self, OpenOptions};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

use trace_evidence::Identifier;

use crate::digest::sha256_hex;
use crate::error::IncidentError;
use crate::facts::SessionFacts;
use crate::fs_safe::{canonical_real_directory, is_reparse_or_symlink};
use crate::limits::{
    AGENT_INSTRUCTIONS_FILE, BUG_REPORT_FILE, FILTERED_LOGS_FILE, LOG_REFERENCES_FILE,
    MANIFEST_FILE, MAX_SELECTED_SCREENSHOTS, MAX_TOTAL_SCREENSHOT_BYTES, REPRODUCTION_FILE,
    STEPS_FILE,
};
use crate::logs::load_selected_logs;
use crate::png::{redact_verified_screenshot, verify_selected_screenshot, VerifiedScreenshot};
use crate::render::{
    build_log_uncertainties, build_uncertainties, render_agent_instructions, render_bug_report,
    render_filtered_logs_json, render_log_references, render_manifest, render_reproduction,
    render_steps_json,
};
use crate::source::IncidentSource;
use crate::zip::build_zip;

static UNIQUE_COUNTER: AtomicU64 = AtomicU64::new(0);

/// Regiones sensibles confirmadas para una captura seleccionada.
///
/// Cada rectángulo está en píxeles de la imagen con origen arriba a la
/// izquierda y límites semiabiertos `[x, x + width) × [y, y + height)`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ScreenshotPrivacyRegions {
    /// Identificador de la captura seleccionada a la que pertenecen.
    pub screenshot_id: Identifier,
    /// Regiones confirmadas por el usuario en píxeles de la imagen.
    pub regions: Vec<trace_privacy::PixelRect>,
}

impl ScreenshotPrivacyRegions {
    /// Crea una entrada de regiones confirmadas para una captura.
    pub fn new(
        screenshot_id: Identifier,
        regions: impl IntoIterator<Item = trace_privacy::PixelRect>,
    ) -> Self {
        Self {
            screenshot_id,
            regions: regions.into_iter().collect(),
        }
    }
}

/// Solicitud de exportación con selección explícita de capturas y, de forma
/// opcional, de entradas guardadas de `logs.json` y regiones sensibles por PNG.
///
/// La selección vacía de capturas es válida y produce un paquete sin PNG. La
/// selección vacía de entradas de log es válida y mantiene el comportamiento
/// anterior: no lee `logs.json` ni añade archivos de log al paquete. Solo se
/// incorporan las capturas y entradas cuyos identificadores aparezcan aquí; el
/// resto del catálogo, de `logs.json` y cualquier otro archivo del origen se
/// ignoran.
///
/// Cuando una captura seleccionada tiene regiones confirmadas no vacías, el
/// paquete, el manifiesto, el ZIP y la vista previa de análisis usan
/// únicamente el derivado censurado sin metadatos generado por `trace-privacy`;
/// el PNG original nunca se modifica ni se sustituye por el original ante un
/// error.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct IncidentExportRequest {
    /// Identificadores de capturas del catálogo seleccionados explícitamente.
    pub selected_screenshots: Vec<Identifier>,
    /// Identificadores opacos de entradas de `logs.json` seleccionadas
    /// explícitamente. Vacío desactiva la exportación de logs.
    pub selected_log_entries: Vec<String>,
    /// Regiones sensibles confirmadas por ID de captura seleccionada.
    pub privacy_regions: Vec<ScreenshotPrivacyRegions>,
}

impl IncidentExportRequest {
    /// Crea una solicitud sin capturas ni entradas de log seleccionadas.
    pub fn new() -> Self {
        Self::default()
    }

    /// Añade una captura seleccionada por identificador validado.
    pub fn with_screenshot(mut self, screenshot_id: Identifier) -> Self {
        self.selected_screenshots.push(screenshot_id);
        self
    }

    /// Añade varias capturas seleccionadas.
    pub fn with_screenshots(
        mut self,
        screenshot_ids: impl IntoIterator<Item = Identifier>,
    ) -> Self {
        self.selected_screenshots.extend(screenshot_ids);
        self
    }

    /// Añade una entrada de `logs.json` seleccionada por su identificador opaco.
    ///
    /// El identificador se valida al exportar; no se aceptan rutas ni IDs
    /// ajenos a `logs.json`.
    pub fn with_log_entry(mut self, entry_id: impl Into<String>) -> Self {
        self.selected_log_entries.push(entry_id.into());
        self
    }

    /// Añade varias entradas de `logs.json` seleccionadas por identificador.
    pub fn with_log_entries<I, S>(mut self, entry_ids: I) -> Self
    where
        I: IntoIterator<Item = S>,
        S: Into<String>,
    {
        self.selected_log_entries
            .extend(entry_ids.into_iter().map(Into::into));
        self
    }

    /// Añade regiones sensibles confirmadas para una captura seleccionada.
    ///
    /// Las regiones se validan al exportar contra las dimensiones reales del
    /// PNG y deben pertenecer a una captura incluida en `selected_screenshots`.
    pub fn with_privacy_regions<I, R>(mut self, screenshot_id: Identifier, regions: I) -> Self
    where
        I: IntoIterator<Item = R>,
        R: Into<trace_privacy::PixelRect>,
    {
        self.privacy_regions.push(ScreenshotPrivacyRegions {
            screenshot_id,
            regions: regions.into_iter().map(Into::into).collect(),
        });
        self
    }

    /// Alias explícito de [`Self::with_privacy_regions`] para el anfitrión.
    pub fn with_redaction_regions<I, R>(self, screenshot_id: Identifier, regions: I) -> Self
    where
        I: IntoIterator<Item = R>,
        R: Into<trace_privacy::PixelRect>,
    {
        self.with_privacy_regions(screenshot_id, regions)
    }
}

/// Resultado de una exportación correcta.
///
/// Las rutas son valores de retorno para el anfitrión y nunca se escriben
/// dentro del paquete ni del ZIP.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct IncidentExport {
    /// Directorio local creado con el paquete portable.
    pub package_dir: PathBuf,
    /// Nombre relativo del directorio del paquete.
    pub package_dir_name: String,
    /// Ruta del ZIP creado junto al directorio del paquete.
    pub zip_path: PathBuf,
    /// Nombre relativo del archivo ZIP.
    pub zip_file_name: String,
    /// SHA-256 de los bytes exactos del ZIP.
    pub zip_sha256: String,
    /// Identificador de la sesión exportada.
    pub session_id: String,
    /// Contrato de la sesión (`0.2` o `0.3`).
    pub contract_version: &'static str,
    /// Capturas seleccionadas efectivamente incluidas, en orden del catálogo.
    pub selected_screenshots: Vec<ExportedScreenshot>,
    /// Entradas de log seleccionadas efectivamente incluidas, en el orden de
    /// `logs.json`. Vacío cuando la solicitud no seleccionó logs.
    pub selected_log_entries: Vec<ExportedLogEntry>,
}

/// Metadatos de una entrada de log validada incluida en el paquete.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ExportedLogEntry {
    /// Identificador opaco de la entrada en `logs.json`.
    pub entry_id: String,
    /// Offset en milisegundos desde el inicio de la sesión.
    pub at_ms: u64,
    /// Marca de tiempo UTC normalizada.
    pub timestamp_utc: String,
    /// Nivel canónico de la entrada.
    pub level: String,
    /// Fuente opaca (`source-01`, ...); nunca una ruta.
    pub source_id: String,
    /// Número de eventos de evidencia correlacionados temporalmente.
    pub correlated_evidence_count: usize,
}

/// Metadatos de una captura validada incluida en el paquete.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ExportedScreenshot {
    /// Identificador del catálogo.
    pub screenshot_id: String,
    /// Ruta relativa dentro del paquete.
    pub package_path: String,
    /// Ancho real validado del PNG.
    pub width: u32,
    /// Alto real validado del PNG.
    pub height: u32,
    /// SHA-256 calculado sobre los bytes exactos del PNG.
    pub sha256: String,
}

/// Genera un paquete local portable y su ZIP sin sobrescribir nada.
///
/// Requisitos y comportamiento:
/// - `source` debe haberse construido con [`IncidentSource::open`] o
///   [`IncidentSource::from_parts`].
/// - `request.selected_screenshots` es la selección explícita; cada PNG se lee
///   del origen, se decodifica por completo y se valida contra dimensiones y
///   SHA-256 del catálogo.
/// - `request.selected_log_entries` es la selección explícita opcional de
///   `logs.json`. Si está vacía no se lee `logs.json` ni cambia el paquete. Si
///   contiene IDs, se valida `logs.json` contra la sesión/hash actuales,
///   límites, rutas seguras y anonimización, y solo las entradas elegidas se
///   exportan en `filtered-logs.json` y `LOG_REFERENCES.md`.
/// - `output_parent` debe ser un directorio local existente y no puede estar
///   dentro del origen. Se crean `<output_parent>/trace-incident-<session_id>/`
///   y `<output_parent>/trace-incident-<session_id>.zip`; si cualquiera existe,
///   la operación falla con [`IncidentError::OutputAlreadyExists`].
/// - El paquete contiene `BUG_REPORT.md`, `REPRODUCTION.md`,
///   `AGENT_INSTRUCTIONS.md`, `steps.json`, `manifest.json`, los archivos de
///   logs si se seleccionaron entradas y solo los PNG seleccionados en sus
///   rutas relativas originales.
/// - No se ejecutan acciones ni se modifica el origen. Ante un error no se
///   deja un paquete o ZIP parcial publicado.
pub fn export_incident_package(
    source: &IncidentSource,
    request: &IncidentExportRequest,
    output_parent: &Path,
) -> Result<IncidentExport, IncidentError> {
    source.session().validate()?;
    let normalized_review = source
        .review()
        .map(|review| review.normalized_for(source.session()))
        .transpose()?;
    let facts = SessionFacts::from_session(source.session());

    if request.selected_screenshots.len() > MAX_SELECTED_SCREENSHOTS {
        return Err(IncidentError::TooManySelectedScreenshots {
            max: MAX_SELECTED_SCREENSHOTS,
        });
    }
    let mut selected_ids: HashSet<&str> = HashSet::new();
    for selected in &request.selected_screenshots {
        if !selected_ids.insert(selected.as_str()) {
            return Err(IncidentError::DuplicateSelectedScreenshot);
        }
        if !facts
            .screenshots
            .iter()
            .any(|screenshot| screenshot.id.as_str() == selected.as_str())
        {
            return Err(IncidentError::UnknownSelectedScreenshot);
        }
    }
    let mut privacy_by_id: HashMap<&str, &[trace_privacy::PixelRect]> = HashMap::new();
    for entry in &request.privacy_regions {
        if !selected_ids.contains(entry.screenshot_id.as_str()) {
            return Err(IncidentError::UnknownSelectedScreenshot);
        }
        if privacy_by_id
            .insert(entry.screenshot_id.as_str(), entry.regions.as_slice())
            .is_some()
        {
            return Err(IncidentError::DuplicateSelectedScreenshot);
        }
    }

    let selected_logs = if request.selected_log_entries.is_empty() {
        None
    } else {
        let duration_ms = facts.events.iter().map(|event| event.at_ms).max().ok_or(
            IncidentError::InvalidSavedLogs {
                field: "session",
                reason: "no_events",
            },
        )?;
        Some(load_selected_logs(
            source.root(),
            &facts.session_id,
            source.session_sha256(),
            duration_ms,
            &request.selected_log_entries,
        )?)
    };

    let output_canon =
        canonical_real_directory(output_parent).ok_or(IncidentError::InvalidOutputParent)?;
    if output_canon.starts_with(source.root()) {
        return Err(IncidentError::OutputInsideSource);
    }

    let package_dir_name = format!("trace-incident-{}", facts.session_id);
    let zip_file_name = format!("{package_dir_name}.zip");
    let package_dir = output_canon.join(&package_dir_name);
    let zip_path = output_canon.join(&zip_file_name);
    if path_exists(&package_dir)? || path_exists(&zip_path)? {
        return Err(IncidentError::OutputAlreadyExists);
    }

    let mut verified: Vec<VerifiedScreenshot> = Vec::new();
    let mut total_bytes: usize = 0;
    for screenshot in &facts.screenshots {
        if !selected_ids.contains(screenshot.id.as_str()) {
            continue;
        }
        let validated = verify_selected_screenshot(source.root(), screenshot)?;
        let regions = privacy_by_id
            .get(screenshot.id.as_str())
            .copied()
            .unwrap_or(&[]);
        let validated = redact_verified_screenshot(validated, regions)?;
        total_bytes = total_bytes.checked_add(validated.bytes.len()).ok_or(
            IncidentError::TotalScreenshotBytesExceeded {
                max: MAX_TOTAL_SCREENSHOT_BYTES,
            },
        )?;
        if total_bytes > MAX_TOTAL_SCREENSHOT_BYTES {
            return Err(IncidentError::TotalScreenshotBytesExceeded {
                max: MAX_TOTAL_SCREENSHOT_BYTES,
            });
        }
        verified.push(validated);
    }

    let log_uncertainties = selected_logs
        .as_ref()
        .map(build_log_uncertainties)
        .unwrap_or_default();
    let mut uncertainties = build_uncertainties(&facts, normalized_review.as_ref(), &verified);
    uncertainties.extend(log_uncertainties.iter().cloned());

    let mut files: BTreeMap<String, Vec<u8>> = BTreeMap::new();
    files.insert(
        BUG_REPORT_FILE.to_owned(),
        render_bug_report(
            &facts,
            normalized_review.as_ref(),
            &verified,
            selected_logs.as_ref(),
            &uncertainties,
            source.session_sha256(),
        )
        .into_bytes(),
    );
    files.insert(
        REPRODUCTION_FILE.to_owned(),
        render_reproduction(
            &facts,
            normalized_review.as_ref(),
            &verified,
            &uncertainties,
        )
        .into_bytes(),
    );
    files.insert(
        AGENT_INSTRUCTIONS_FILE.to_owned(),
        render_agent_instructions(&facts, selected_logs.is_some()).into_bytes(),
    );
    files.insert(
        STEPS_FILE.to_owned(),
        render_steps_json(
            &facts,
            normalized_review.as_ref(),
            &verified,
            &uncertainties,
            source.session_sha256(),
        )?
        .into_bytes(),
    );
    if let Some(logs) = selected_logs.as_ref() {
        files.insert(
            FILTERED_LOGS_FILE.to_owned(),
            render_filtered_logs_json(&facts, logs, &log_uncertainties, source.session_sha256())?
                .into_bytes(),
        );
        files.insert(
            LOG_REFERENCES_FILE.to_owned(),
            render_log_references(&facts, logs, &log_uncertainties, source.session_sha256())
                .into_bytes(),
        );
    }
    for screenshot in &verified {
        if let Some(existing) = files.get(&screenshot.path) {
            if existing != &screenshot.bytes {
                return Err(IncidentError::InvalidPng);
            }
        } else {
            files.insert(screenshot.path.clone(), screenshot.bytes.clone());
        }
    }
    let manifest = render_manifest(&files, &facts, source.session_sha256())?;
    files.insert(MANIFEST_FILE.to_owned(), manifest.into_bytes());

    let zip_bytes = build_zip(&files)?;
    let zip_sha256 = sha256_hex(&zip_bytes);

    if path_exists(&package_dir)? || path_exists(&zip_path)? {
        return Err(IncidentError::OutputAlreadyExists);
    }

    let staging_dir = create_unique_directory(&output_canon)?;
    if let Err(error) = write_package_tree(&staging_dir, &files) {
        let _ = fs::remove_dir_all(&staging_dir);
        return Err(error);
    }
    if path_exists(&package_dir)? {
        let _ = fs::remove_dir_all(&staging_dir);
        return Err(IncidentError::OutputAlreadyExists);
    }
    if fs::rename(&staging_dir, &package_dir).is_err() {
        let _ = fs::remove_dir_all(&staging_dir);
        if path_exists(&package_dir)? {
            return Err(IncidentError::OutputAlreadyExists);
        }
        return Err(IncidentError::Io {
            operation: "publish_package",
        });
    }

    let (temp_zip, mut temp_zip_file) = match create_unique_file(&output_canon) {
        Ok(created) => created,
        Err(error) => {
            let _ = fs::remove_dir_all(&package_dir);
            return Err(error);
        }
    };
    let zip_write_result = write_to_file(&mut temp_zip_file, &zip_bytes, "write_temp_zip");
    drop(temp_zip_file);
    if let Err(error) = zip_write_result {
        let _ = fs::remove_file(&temp_zip);
        let _ = fs::remove_dir_all(&package_dir);
        return Err(error);
    }
    if path_exists(&zip_path)? {
        let _ = fs::remove_file(&temp_zip);
        let _ = fs::remove_dir_all(&package_dir);
        return Err(IncidentError::OutputAlreadyExists);
    }
    if fs::rename(&temp_zip, &zip_path).is_err() {
        let _ = fs::remove_file(&temp_zip);
        let _ = fs::remove_dir_all(&package_dir);
        if path_exists(&zip_path)? {
            return Err(IncidentError::OutputAlreadyExists);
        }
        return Err(IncidentError::Io {
            operation: "publish_zip",
        });
    }

    let exported_screenshots = verified
        .iter()
        .map(|screenshot| ExportedScreenshot {
            screenshot_id: screenshot.screenshot_id.clone(),
            package_path: screenshot.path.clone(),
            width: screenshot.width,
            height: screenshot.height,
            sha256: screenshot.sha256.clone(),
        })
        .collect();
    let exported_logs = selected_logs
        .as_ref()
        .map(|logs| {
            logs.entries
                .iter()
                .map(|entry| ExportedLogEntry {
                    entry_id: entry.entry_id.clone(),
                    at_ms: entry.at_ms,
                    timestamp_utc: entry.timestamp_utc.clone(),
                    level: entry.level.as_str().to_owned(),
                    source_id: entry.source_id.clone(),
                    correlated_evidence_count: entry.correlated_evidence.len(),
                })
                .collect()
        })
        .unwrap_or_default();

    Ok(IncidentExport {
        package_dir: plain_path(package_dir),
        package_dir_name,
        zip_path: plain_path(zip_path),
        zip_file_name,
        zip_sha256,
        session_id: facts.session_id,
        contract_version: facts.contract_version,
        selected_screenshots: exported_screenshots,
        selected_log_entries: exported_logs,
    })
}

fn plain_path(path: PathBuf) -> PathBuf {
    #[cfg(target_os = "windows")]
    {
        let text = path.to_string_lossy();
        if let Some(rest) = text.strip_prefix(r"\\?\UNC\") {
            return PathBuf::from(format!(r"\\{rest}"));
        }
        if let Some(rest) = text.strip_prefix(r"\\?\") {
            return PathBuf::from(rest);
        }
    }
    path
}

fn path_exists(path: &Path) -> Result<bool, IncidentError> {
    match fs::symlink_metadata(path) {
        Ok(_) => Ok(true),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(false),
        Err(_) => Err(IncidentError::Io {
            operation: "inspect_output",
        }),
    }
}

fn unique_stem(attempt: u32) -> String {
    let sequence = UNIQUE_COUNTER.fetch_add(1, Ordering::Relaxed);
    format!("{}-{sequence}-{attempt}", std::process::id())
}

fn create_unique_directory(parent: &Path) -> Result<PathBuf, IncidentError> {
    for attempt in 1..=128u32 {
        let candidate = parent.join(format!(".trace-incident-staging-{}", unique_stem(attempt)));
        match fs::create_dir(&candidate) {
            Ok(()) => return Ok(candidate),
            Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists => continue,
            Err(_) => {
                return Err(IncidentError::Io {
                    operation: "create_staging_directory",
                });
            }
        }
    }
    Err(IncidentError::Io {
        operation: "create_staging_directory",
    })
}

fn create_unique_file(parent: &Path) -> Result<(PathBuf, fs::File), IncidentError> {
    for attempt in 1..=128u32 {
        let candidate = parent.join(format!(".trace-incident-zip-{}.tmp", unique_stem(attempt)));
        match OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&candidate)
        {
            Ok(file) => return Ok((candidate, file)),
            Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists => continue,
            Err(_) => {
                return Err(IncidentError::Io {
                    operation: "create_temp_zip",
                });
            }
        }
    }
    Err(IncidentError::Io {
        operation: "create_temp_zip",
    })
}

fn write_package_tree(root: &Path, files: &BTreeMap<String, Vec<u8>>) -> Result<(), IncidentError> {
    for (relative, bytes) in files {
        let segments: Vec<&str> = relative.split('/').collect();
        let mut parent = root.to_path_buf();
        if let Some((last, directories)) = segments.split_last() {
            for directory in directories {
                parent.push(directory);
                match fs::create_dir(&parent) {
                    Ok(()) => {}
                    Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists => {
                        let meta =
                            fs::symlink_metadata(&parent).map_err(|_| IncidentError::Io {
                                operation: "write_package",
                            })?;
                        if is_reparse_or_symlink(&meta) || !meta.is_dir() {
                            return Err(IncidentError::Io {
                                operation: "write_package",
                            });
                        }
                    }
                    Err(_) => {
                        return Err(IncidentError::Io {
                            operation: "write_package",
                        });
                    }
                }
            }
            parent.push(last);
        }
        write_new_file(&parent, bytes)?;
    }
    Ok(())
}

fn write_new_file(path: &Path, bytes: &[u8]) -> Result<(), IncidentError> {
    let mut file = OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(path)
        .map_err(|_| IncidentError::Io {
            operation: "write_package",
        })?;
    write_to_file(&mut file, bytes, "write_package")
}

fn write_to_file(
    file: &mut fs::File,
    bytes: &[u8],
    operation: &'static str,
) -> Result<(), IncidentError> {
    file.write_all(bytes)
        .map_err(|_| IncidentError::Io { operation })?;
    file.sync_all().map_err(|_| IncidentError::Io { operation })
}
