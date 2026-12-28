//! Escritura atómica de un plan en un destino nuevo, fuera del paquete.
//!
//! Nunca se sobrescribe un directorio ni archivo existente y nunca se escribe
//! dentro de la raíz del paquete original.

use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

use crate::digest::sha256_hex;
use crate::error::ReproError;
use crate::fs_safe::{canonical_real_directory, is_safe_relative};
use crate::limits::{PLAN_JSON_FILE, PLAN_MARKDOWN_FILE};
use crate::plan::{build_reproduction_plan, ReproductionPlan};

static TEMP_COUNTER: AtomicU64 = AtomicU64::new(0);

/// Resultado de escribir los archivos del plan en un directorio nuevo.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WrittenReproductionPlan {
    /// Directorio nuevo creado para el plan.
    pub output_dir: PathBuf,
    /// Ruta del archivo JSON escrito.
    pub json_path: PathBuf,
    /// Ruta del archivo Markdown escrito.
    pub markdown_path: PathBuf,
    /// SHA-256 de los bytes exactos del JSON.
    pub json_sha256: String,
    /// SHA-256 de los bytes exactos del Markdown.
    pub markdown_sha256: String,
}

/// Plan construido junto con los archivos que se escribieron para él.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ExportedReproductionPlan {
    /// Plan declarativo construido desde el paquete.
    pub plan: ReproductionPlan,
    /// Rutas e integridad de los archivos escritos.
    pub written: WrittenReproductionPlan,
}

fn plan_session_id_is_safe(value: &str) -> bool {
    value.len() <= 64 && !value.contains('/') && is_safe_relative(value)
}

/// Escribe el plan en un directorio nuevo dentro de `output_parent`.
///
/// Exige que `output_parent` exista, sea un directorio local regular y quede
/// fuera de `package_root` (la raíz del paquete original). Crea el directorio
/// `trace-repro-<session_id>` sin sobrescribir: si ya existe, devuelve
/// [`ReproError::OutputAlreadyExists`]. Los archivos se publican de forma
/// atómica tras escribir y verificar ambos contenidos.
pub fn write_reproduction_plan(
    plan: &ReproductionPlan,
    package_root: &Path,
    output_parent: &Path,
) -> Result<WrittenReproductionPlan, ReproError> {
    if !plan.has_supported_schema() {
        return Err(ReproError::InvalidPlanSchema);
    }
    if !plan_session_id_is_safe(&plan.session_id) {
        return Err(ReproError::InvalidPlanSessionId);
    }
    let canonical_package =
        canonical_real_directory(package_root).ok_or(ReproError::InvalidPackageRoot)?;
    let canonical_output =
        canonical_real_directory(output_parent).ok_or(ReproError::InvalidOutputParent)?;
    if canonical_output.starts_with(&canonical_package) {
        return Err(ReproError::OutputInsidePackage);
    }

    let json = plan.to_json()?;
    let markdown = plan.to_markdown()?;
    let json_sha256 = sha256_hex(json.as_bytes());
    let markdown_sha256 = sha256_hex(markdown.as_bytes());

    let dir_name = format!("trace-repro-{}", plan.session_id);
    let final_dir = canonical_output.join(&dir_name);
    match fs::symlink_metadata(&final_dir) {
        Ok(_) => return Err(ReproError::OutputAlreadyExists),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
        Err(_) => {
            return Err(ReproError::Io {
                operation: "inspect_output_destination",
            })
        }
    }

    let mut temp_dir = None;
    for _ in 0..100 {
        let sequence = TEMP_COUNTER.fetch_add(1, Ordering::Relaxed);
        let candidate = canonical_output.join(format!(
            ".trace-repro-tmp-{}-{sequence}",
            std::process::id()
        ));
        match fs::create_dir(&candidate) {
            Ok(()) => {
                temp_dir = Some(candidate);
                break;
            }
            Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists => continue,
            Err(_) => {
                return Err(ReproError::Io {
                    operation: "create_temporary_output",
                })
            }
        }
    }
    let temp_dir = temp_dir.ok_or(ReproError::Io {
        operation: "create_temporary_output",
    })?;

    let json_relative = temp_dir.join(PLAN_JSON_FILE);
    let markdown_relative = temp_dir.join(PLAN_MARKDOWN_FILE);
    if fs::write(&json_relative, json.as_bytes()).is_err()
        || fs::write(&markdown_relative, markdown.as_bytes()).is_err()
    {
        let _ = fs::remove_dir_all(&temp_dir);
        return Err(ReproError::Io {
            operation: "write_plan_files",
        });
    }
    if fs::rename(&temp_dir, &final_dir).is_err() {
        let _ = fs::remove_dir_all(&temp_dir);
        return match fs::symlink_metadata(&final_dir) {
            Ok(_) => Err(ReproError::OutputAlreadyExists),
            Err(_) => Err(ReproError::Io {
                operation: "publish_plan_directory",
            }),
        };
    }

    Ok(WrittenReproductionPlan {
        json_path: final_dir.join(PLAN_JSON_FILE),
        markdown_path: final_dir.join(PLAN_MARKDOWN_FILE),
        output_dir: final_dir,
        json_sha256,
        markdown_sha256,
    })
}

/// Construye el plan desde `package_root` y lo escribe en un destino nuevo
/// dentro de `output_parent`, fuera del paquete original.
pub fn export_reproduction_plan(
    package_root: &Path,
    output_parent: &Path,
) -> Result<ExportedReproductionPlan, ReproError> {
    let plan = build_reproduction_plan(package_root)?;
    let written = write_reproduction_plan(&plan, package_root, output_parent)?;
    Ok(ExportedReproductionPlan { plan, written })
}
