//! Exportación local, portable y sin sobrescritura del paquete de incidente.

use std::collections::{BTreeMap, HashSet};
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
    AGENT_INSTRUCTIONS_FILE, BUG_REPORT_FILE, MANIFEST_FILE, MAX_SELECTED_SCREENSHOTS,
    MAX_TOTAL_SCREENSHOT_BYTES, REPRODUCTION_FILE, STEPS_FILE,
};
use crate::png::{verify_selected_screenshot, VerifiedScreenshot};
use crate::render::{
    build_uncertainties, render_agent_instructions, render_bug_report, render_manifest,
    render_reproduction, render_steps_json,
};
use crate::source::IncidentSource;
use crate::zip::build_zip;

static UNIQUE_COUNTER: AtomicU64 = AtomicU64::new(0);

/// Solicitud de exportación con selección explícita de capturas.
///
/// La selección vacía es válida y produce un paquete sin PNG. Solo se copian
/// al paquete las capturas cuyos identificadores aparezcan aquí; el resto del
/// catálogo y cualquier otro archivo del origen (logs incluidos) se ignoran.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct IncidentExportRequest {
    /// Identificadores de capturas del catálogo seleccionados explícitamente.
    pub selected_screenshots: Vec<Identifier>,
}

impl IncidentExportRequest {
    /// Crea una solicitud sin capturas seleccionadas.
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
/// - `output_parent` debe ser un directorio local existente y no puede estar
///   dentro del origen. Se crean `<output_parent>/trace-incident-<session_id>/`
///   y `<output_parent>/trace-incident-<session_id>.zip`; si cualquiera existe,
///   la operación falla con [`IncidentError::OutputAlreadyExists`].
/// - El paquete contiene `BUG_REPORT.md`, `REPRODUCTION.md`,
///   `AGENT_INSTRUCTIONS.md`, `steps.json`, `manifest.json` y solo los PNG
///   seleccionados en sus rutas relativas originales.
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

    let uncertainties = build_uncertainties(&facts, normalized_review.as_ref(), &verified);

    let mut files: BTreeMap<String, Vec<u8>> = BTreeMap::new();
    files.insert(
        BUG_REPORT_FILE.to_owned(),
        render_bug_report(
            &facts,
            normalized_review.as_ref(),
            &verified,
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
        render_agent_instructions(&facts).into_bytes(),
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

    Ok(IncidentExport {
        package_dir: plain_path(package_dir),
        package_dir_name,
        zip_path: plain_path(zip_path),
        zip_file_name,
        zip_sha256,
        session_id: facts.session_id,
        contract_version: facts.contract_version,
        selected_screenshots: exported_screenshots,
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
