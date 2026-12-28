//! Acceso seguro y acotado al directorio del paquete exportado.
//!
//! Solo se aceptan rutas relativas ASCII simples, sin enlaces simbólicos,
//! puntos de reanálisis ni escapes fuera de la raíz canónica del paquete.

use std::collections::BTreeSet;
use std::fs;
use std::io::Read;
use std::path::{Path, PathBuf};

use crate::error::AnalysisError;
use crate::limits::{
    MAX_PACKAGE_ENTRIES, MAX_PATH_SEGMENTS, MAX_PATH_SEGMENT_CHARS, MAX_RELATIVE_PATH_CHARS,
};

/// Error interno al resolver o leer un archivo relativo a una raíz.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum SafeReadError {
    UnsafePath,
    Missing,
    NotRegular,
    TooLarge,
    Io,
}

const REPARSE_POINT_ATTRIBUTE: u32 = 0x400;

pub(crate) fn is_reparse_or_symlink(metadata: &fs::Metadata) -> bool {
    if metadata.file_type().is_symlink() {
        return true;
    }
    #[cfg(target_os = "windows")]
    {
        use std::os::windows::fs::MetadataExt;
        if metadata.file_attributes() & REPARSE_POINT_ATTRIBUTE != 0 {
            return true;
        }
    }
    false
}

pub(crate) fn canonical_real_directory(path: &Path) -> Option<PathBuf> {
    let meta = fs::symlink_metadata(path).ok()?;
    if is_reparse_or_symlink(&meta) || !meta.is_dir() {
        return None;
    }
    let canonical = fs::canonicalize(path).ok()?;
    let meta = fs::symlink_metadata(&canonical).ok()?;
    if is_reparse_or_symlink(&meta) || !meta.is_dir() {
        return None;
    }
    Some(canonical)
}

fn is_reserved_windows_name(stem: &str) -> bool {
    let upper = stem.to_ascii_uppercase();
    if matches!(upper.as_str(), "CON" | "PRN" | "AUX" | "NUL") {
        return true;
    }
    let bytes = upper.as_bytes();
    bytes.len() == 4
        && (upper.starts_with("COM") || upper.starts_with("LPT"))
        && matches!(bytes[3], b'1'..=b'9')
}

/// Comprueba que `relative` sea una ruta relativa ASCII segura, con `/` como
/// separador, sin segmentos ocultos, navegación, unidades, UNC ni controles.
pub(crate) fn is_safe_relative(relative: &str) -> bool {
    if relative.is_empty()
        || relative.len() > MAX_RELATIVE_PATH_CHARS
        || !relative.is_ascii()
        || relative.starts_with('/')
        || relative.ends_with('/')
        || relative.contains('\\')
        || relative.contains(':')
        || relative.contains('\0')
        || relative.chars().any(|ch| ch.is_control())
    {
        return false;
    }
    let segments: Vec<&str> = relative.split('/').collect();
    if segments.is_empty() || segments.len() > MAX_PATH_SEGMENTS {
        return false;
    }
    for segment in segments {
        if segment.is_empty()
            || segment == "."
            || segment == ".."
            || segment.len() > MAX_PATH_SEGMENT_CHARS
            || segment.starts_with('.')
            || segment.ends_with('.')
        {
            return false;
        }
        if !segment
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'.' | b'_' | b'-'))
        {
            return false;
        }
        if !segment
            .as_bytes()
            .first()
            .is_some_and(u8::is_ascii_alphanumeric)
        {
            return false;
        }
        let stem = segment.split('.').next().unwrap_or(segment);
        if is_reserved_windows_name(stem) {
            return false;
        }
    }
    true
}

/// Lee un archivo regular relativo a `root` con límite duro de bytes.
///
/// `root` debe ser ya una ruta canónica de directorio real. Se inspecciona
/// cada segmento con `symlink_metadata` para rechazar enlaces simbólicos y
/// puntos de reanálisis antes de abrir el archivo.
pub(crate) fn read_regular_file_within(
    root: &Path,
    relative: &str,
    max_bytes: usize,
) -> Result<Vec<u8>, SafeReadError> {
    if !is_safe_relative(relative) {
        return Err(SafeReadError::UnsafePath);
    }

    let mut current = root.to_path_buf();
    let segments: Vec<&str> = relative.split('/').collect();
    for (index, segment) in segments.iter().enumerate() {
        current.push(segment);
        let meta = match fs::symlink_metadata(&current) {
            Ok(meta) => meta,
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
                return Err(SafeReadError::Missing);
            }
            Err(_) => return Err(SafeReadError::Io),
        };
        if is_reparse_or_symlink(&meta) {
            return Err(SafeReadError::UnsafePath);
        }
        let is_last = index + 1 == segments.len();
        if is_last {
            if !meta.is_file() {
                return Err(SafeReadError::NotRegular);
            }
        } else if !meta.is_dir() {
            return Err(SafeReadError::NotRegular);
        }
    }

    let canonical = fs::canonicalize(&current).map_err(|_| SafeReadError::Io)?;
    if !canonical.starts_with(root) {
        return Err(SafeReadError::UnsafePath);
    }
    let meta = fs::metadata(&canonical).map_err(|_| SafeReadError::Io)?;
    if !meta.is_file() {
        return Err(SafeReadError::NotRegular);
    }
    if meta.len() > max_bytes as u64 {
        return Err(SafeReadError::TooLarge);
    }

    let file = fs::File::open(&canonical).map_err(|_| SafeReadError::Io)?;
    let mut bytes = Vec::new();
    let limit = u64::try_from(max_bytes)
        .unwrap_or(u64::MAX)
        .saturating_add(1);
    file.take(limit)
        .read_to_end(&mut bytes)
        .map_err(|_| SafeReadError::Io)?;
    if bytes.len() > max_bytes {
        return Err(SafeReadError::TooLarge);
    }
    Ok(bytes)
}

/// Recorre la raíz del paquete sin seguir enlaces y exige que el árbol real
/// contenga exactamente los archivos esperados y sus directorios ancestros.
pub(crate) fn verify_package_tree(
    root: &Path,
    expected_files: &BTreeSet<String>,
) -> Result<(), AnalysisError> {
    fn visit(
        current: &Path,
        prefix: &str,
        files: &mut BTreeSet<String>,
        dirs: &mut BTreeSet<String>,
        counted: &mut usize,
    ) -> Result<(), AnalysisError> {
        let entries = fs::read_dir(current).map_err(|_| AnalysisError::Io {
            operation: "read_package_directory",
        })?;
        for entry in entries {
            let entry = entry.map_err(|_| AnalysisError::Io {
                operation: "read_package_directory",
            })?;
            *counted = counted.saturating_add(1);
            if *counted > MAX_PACKAGE_ENTRIES {
                return Err(AnalysisError::TooManyPackageEntries {
                    max: MAX_PACKAGE_ENTRIES,
                });
            }
            let name = entry
                .file_name()
                .into_string()
                .map_err(|_| AnalysisError::UnsafePackagePath)?;
            let relative = if prefix.is_empty() {
                name
            } else {
                format!("{prefix}/{name}")
            };
            if !is_safe_relative(&relative) {
                return Err(AnalysisError::UnsafePackagePath);
            }
            let path = entry.path();
            let meta = fs::symlink_metadata(&path).map_err(|_| AnalysisError::Io {
                operation: "inspect_package_entry",
            })?;
            if is_reparse_or_symlink(&meta) {
                return Err(AnalysisError::UnsafePackagePath);
            }
            if meta.is_dir() {
                if relative.split('/').count() > MAX_PATH_SEGMENTS {
                    return Err(AnalysisError::UnsafePackagePath);
                }
                dirs.insert(relative.clone());
                visit(&path, &relative, files, dirs, counted)?;
            } else if meta.is_file() {
                files.insert(relative);
            } else {
                return Err(AnalysisError::PackageFileNotRegular);
            }
        }
        Ok(())
    }

    let mut files = BTreeSet::new();
    let mut dirs = BTreeSet::new();
    let mut counted = 0usize;
    visit(root, "", &mut files, &mut dirs, &mut counted)?;

    for file in &files {
        if !expected_files.contains(file) {
            return Err(AnalysisError::UnlistedPackageFile);
        }
    }
    for file in expected_files {
        if !files.contains(file) {
            return Err(AnalysisError::PackageFileMissing);
        }
    }

    let mut expected_dirs = BTreeSet::new();
    for file in expected_files {
        let segments: Vec<&str> = file.split('/').collect();
        for end in 1..segments.len() {
            expected_dirs.insert(segments[..end].join("/"));
        }
    }
    for dir in &dirs {
        if !expected_dirs.contains(dir) {
            return Err(AnalysisError::UnlistedPackageFile);
        }
    }
    Ok(())
}

pub(crate) fn read_with_limit(
    root: &Path,
    relative: &str,
    max_bytes: usize,
    operation: &'static str,
) -> Result<Vec<u8>, AnalysisError> {
    read_regular_file_within(root, relative, max_bytes).map_err(|error| match error {
        SafeReadError::UnsafePath => AnalysisError::UnsafePackagePath,
        SafeReadError::Missing => AnalysisError::PackageFileMissing,
        SafeReadError::NotRegular => AnalysisError::PackageFileNotRegular,
        SafeReadError::TooLarge => AnalysisError::PackageFileTooLarge { max: max_bytes },
        SafeReadError::Io => AnalysisError::Io { operation },
    })
}

#[cfg(test)]
mod tests {
    use super::is_safe_relative;

    #[test]
    fn rejects_unsafe_relative_paths() {
        for path in [
            "",
            "/abs/file",
            "../file",
            "a/../b",
            "a\\b",
            "C:/file",
            "a//b",
            "CON.png",
            "folder/COM1.png",
            ".hidden/file.png",
            "file.",
            "caf\u{e9}.png",
            "a:b",
        ] {
            assert!(!is_safe_relative(path), "{path}");
        }
        assert!(is_safe_relative("capturas/01-antes.png"));
        assert!(is_safe_relative("BUG_REPORT.md"));
    }
}
