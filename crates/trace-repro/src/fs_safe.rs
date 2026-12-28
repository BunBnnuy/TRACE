//! Acceso acotado y seguro al paquete y validación de directorios locales.

use std::fs;
use std::io::Read;
use std::path::{Path, PathBuf};

use crate::error::ReproError;
use crate::limits::{MAX_MANIFEST_BYTES, MAX_STEPS_BYTES};

const REPARSE_POINT_ATTRIBUTE: u32 = 0x400;

/// Error interno al resolver o leer un archivo relativo a una raíz.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum SafeReadError {
    UnsafePath,
    Missing,
    NotRegular,
    TooLarge,
    Io,
}

fn is_reparse_or_symlink(metadata: &fs::Metadata) -> bool {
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

/// Devuelve la ruta canónica de un directorio real sin enlaces ni puntos de
/// reanálisis en la raíz indicada.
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

/// Comprueba que `relative` sea una ruta relativa ASCII simple con `/`.
pub(crate) fn is_safe_relative(relative: &str) -> bool {
    if relative.is_empty()
        || relative.len() > 240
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
    if segments.is_empty() || segments.len() > 16 {
        return false;
    }
    for segment in segments {
        if segment.is_empty()
            || segment == "."
            || segment == ".."
            || segment.len() > 80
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

/// Lee un archivo regular relativo a `root` con límite duro de bytes, sin
/// seguir enlaces simbólicos ni puntos de reanálisis.
pub(crate) fn read_regular_within(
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

/// Relee `manifest.json` con límite duro y lo mapea a errores estáticos.
pub(crate) fn read_manifest_bytes(root: &Path) -> Result<Vec<u8>, ReproError> {
    read_regular_within(root, "manifest.json", MAX_MANIFEST_BYTES).map_err(|error| match error {
        SafeReadError::UnsafePath => ReproError::UnsafePackagePath,
        SafeReadError::TooLarge => ReproError::ManifestTooLarge {
            max: MAX_MANIFEST_BYTES,
        },
        SafeReadError::Missing => ReproError::ManifestMissing,
        SafeReadError::NotRegular | SafeReadError::Io => ReproError::Io {
            operation: "read_manifest",
        },
    })
}

/// Relee `steps.json` con límite duro y lo mapea a errores estáticos.
pub(crate) fn read_steps_bytes(root: &Path) -> Result<Vec<u8>, ReproError> {
    read_regular_within(root, "steps.json", MAX_STEPS_BYTES).map_err(|error| match error {
        SafeReadError::UnsafePath => ReproError::UnsafePackagePath,
        SafeReadError::TooLarge => ReproError::StepsTooLarge {
            max: MAX_STEPS_BYTES,
        },
        SafeReadError::Missing => ReproError::StepsMissing,
        SafeReadError::NotRegular | SafeReadError::Io => ReproError::Io {
            operation: "read_steps",
        },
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
        assert!(is_safe_relative("steps.json"));
        assert!(is_safe_relative("TRACE-SINTETICA-02"));
    }
}
