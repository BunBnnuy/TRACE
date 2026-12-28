//! Publicación atómica y sin sobrescritura de los artefactos del informe.

use std::fs::{self, OpenOptions};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

use crate::digest::sha256_hex;
use crate::error::ReportError;
use crate::fs_safe::{canonical_real_directory, is_reparse_or_symlink, is_safe_directory_segment};
use crate::limits::{
    JSON_FILE, MARKDOWN_FILE, MAX_REPORT_JSON_BYTES, MAX_REPORT_MARKDOWN_BYTES,
    REPORT_DIRECTORY_PREFIX,
};
use crate::report::AiReport;

static UNIQUE_COUNTER: AtomicU64 = AtomicU64::new(0);

/// Resultado de publicar un informe en un directorio nuevo junto al paquete.
///
/// Las rutas son valores del anfitrión y nunca se insertan en
/// `AI_ANALYSIS.md` ni en `ai-analysis.json`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PublishedReport {
    /// Nombre del directorio nuevo creado (`trace-report-<sesión>`).
    pub directory_name: String,
    /// Ruta del directorio nuevo publicado.
    pub directory: PathBuf,
    /// Ruta del archivo `AI_ANALYSIS.md` publicado.
    pub markdown_path: PathBuf,
    /// Ruta del archivo `ai-analysis.json` publicado.
    pub json_path: PathBuf,
    /// SHA-256 de los bytes escritos de `AI_ANALYSIS.md`.
    pub markdown_sha256: String,
    /// SHA-256 de los bytes escritos de `ai-analysis.json`.
    pub json_sha256: String,
    /// Tamaño en bytes de `AI_ANALYSIS.md`.
    pub markdown_bytes: usize,
    /// Tamaño en bytes de `ai-analysis.json`.
    pub json_bytes: usize,
}

/// Publica el informe en un directorio nuevo hermano del paquete.
///
/// Requisitos y garantías:
/// - `package_dir` debe ser un directorio real con `manifest.json` regular; no
///   se sigue ningún enlace simbólico ni punto de reanálisis.
/// - El destino es `<padre-del-paquete>/trace-report-<session_id>/` con
///   `AI_ANALYSIS.md` y `ai-analysis.json`.
/// - Si el destino ya existe (archivo, directorio o enlace) la operación falla
///   sin sobrescribir nada; los enlaces simbólicos y puntos de reanálisis se
///   rechazan explícitamente con [`ReportError::UnsafeDestination`].
/// - Los dos archivos se escriben y sincronizan en un directorio de staging
///   oculto dentro del mismo padre y se publican con un único `rename`; ante
///   cualquier error se elimina el staging y no queda un informe parcial.
/// - El paquete original solo se inspecciona; nunca se modifica.
pub fn write_report_beside_package(
    package_dir: &Path,
    report: &AiReport,
) -> Result<PublishedReport, ReportError> {
    let markdown = report.markdown().as_bytes();
    let json = report.json().as_bytes();
    if markdown.len() > MAX_REPORT_MARKDOWN_BYTES {
        return Err(ReportError::ReportTooLarge {
            artifact: MARKDOWN_FILE,
            max: MAX_REPORT_MARKDOWN_BYTES,
        });
    }
    if json.len() > MAX_REPORT_JSON_BYTES {
        return Err(ReportError::ReportTooLarge {
            artifact: JSON_FILE,
            max: MAX_REPORT_JSON_BYTES,
        });
    }

    let package_canon =
        canonical_real_directory(package_dir).ok_or(ReportError::InvalidPackageDirectory)?;
    let manifest_meta = fs::symlink_metadata(package_canon.join(trace_analysis::MANIFEST_FILE))
        .map_err(|_| ReportError::InvalidPackageDirectory)?;
    if is_reparse_or_symlink(&manifest_meta) || !manifest_meta.is_file() {
        return Err(ReportError::InvalidPackageDirectory);
    }

    let parent = package_canon
        .parent()
        .ok_or(ReportError::InvalidPackageDirectory)?;
    let output_parent =
        canonical_real_directory(parent).ok_or(ReportError::InvalidPackageDirectory)?;

    let session_id = report.session_id();
    if !is_safe_directory_segment(session_id) {
        return Err(ReportError::InvalidPreview {
            reason: "unsafe_session_id",
        });
    }
    let directory_name = format!("{REPORT_DIRECTORY_PREFIX}{session_id}");
    let target = output_parent.join(&directory_name);
    ensure_destination_free(&target)?;

    let staging = create_unique_directory(&output_parent)?;
    let staging_meta = match fs::symlink_metadata(&staging) {
        Ok(meta) => meta,
        Err(_) => {
            let _ = fs::remove_dir_all(&staging);
            return Err(ReportError::Io {
                operation: "inspect_staging_directory",
            });
        }
    };
    if is_reparse_or_symlink(&staging_meta) || !staging_meta.is_dir() {
        let _ = fs::remove_dir_all(&staging);
        return Err(ReportError::UnsafeDestination);
    }

    let write_result = (|| -> Result<(), ReportError> {
        write_new_file(&staging.join(MARKDOWN_FILE), markdown, "write_markdown")?;
        write_new_file(&staging.join(JSON_FILE), json, "write_json")?;
        Ok(())
    })();
    if let Err(error) = write_result {
        let _ = fs::remove_dir_all(&staging);
        return Err(error);
    }

    // Última comprobación antes de la publicación atómica.
    if let Err(error) = ensure_destination_free(&target) {
        let _ = fs::remove_dir_all(&staging);
        return Err(error);
    }
    if fs::rename(&staging, &target).is_err() {
        let _ = fs::remove_dir_all(&staging);
        return match ensure_destination_free(&target) {
            Err(error @ ReportError::DestinationAlreadyExists) => Err(error),
            Err(error @ ReportError::UnsafeDestination) => Err(error),
            _ => Err(ReportError::Io {
                operation: "publish_report",
            }),
        };
    }

    let directory = plain_path(target.clone());
    Ok(PublishedReport {
        directory_name,
        markdown_path: plain_path(target.join(MARKDOWN_FILE)),
        json_path: plain_path(target.join(JSON_FILE)),
        directory,
        markdown_sha256: sha256_hex(markdown),
        json_sha256: sha256_hex(json),
        markdown_bytes: markdown.len(),
        json_bytes: json.len(),
    })
}

fn ensure_destination_free(target: &Path) -> Result<(), ReportError> {
    match fs::symlink_metadata(target) {
        Ok(meta) => {
            if is_reparse_or_symlink(&meta) {
                Err(ReportError::UnsafeDestination)
            } else {
                Err(ReportError::DestinationAlreadyExists)
            }
        }
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(()),
        Err(_) => Err(ReportError::Io {
            operation: "inspect_destination",
        }),
    }
}

fn unique_stem(attempt: u32) -> String {
    let sequence = UNIQUE_COUNTER.fetch_add(1, Ordering::Relaxed);
    format!("{}-{sequence}-{attempt}", std::process::id())
}

fn create_unique_directory(parent: &Path) -> Result<PathBuf, ReportError> {
    for attempt in 1..=128u32 {
        let candidate = parent.join(format!(".trace-report-staging-{}", unique_stem(attempt)));
        match fs::create_dir(&candidate) {
            Ok(()) => return Ok(candidate),
            Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists => continue,
            Err(_) => {
                return Err(ReportError::Io {
                    operation: "create_staging_directory",
                });
            }
        }
    }
    Err(ReportError::Io {
        operation: "create_staging_directory",
    })
}

fn write_new_file(path: &Path, bytes: &[u8], operation: &'static str) -> Result<(), ReportError> {
    let mut file = OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(path)
        .map_err(|_| ReportError::Io { operation })?;
    file.write_all(bytes)
        .map_err(|_| ReportError::Io { operation })?;
    file.sync_all().map_err(|_| ReportError::Io { operation })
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
