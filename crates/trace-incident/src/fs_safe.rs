//! Utilidades internas de acceso seguro a archivos y directorios locales.
//!
//! Solo se aceptan rutas relativas internas con segmentos ASCII simples, sin
//! enlaces simbólicos ni puntos de reanálisis, y siempre contenidas en la raíz
//! canónica indicada por el llamador.

use std::fs;
use std::io::Read;
use std::path::{Path, PathBuf};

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

fn is_safe_relative(relative: &str) -> bool {
    if relative.is_empty()
        || relative.len() > 240
        || relative.starts_with('/')
        || relative.ends_with('/')
        || relative.contains('\\')
        || relative.contains(':')
        || relative.contains('\0')
    {
        return false;
    }
    for segment in relative.split('/') {
        if segment.is_empty()
            || segment == "."
            || segment == ".."
            || segment.starts_with('.')
            || segment.ends_with('.')
            || segment.len() > 80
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
