//! Acceso local acotado a las raíces explícitas de los paquetes.
//!
//! Solo se inspeccionan las rutas registradas o proporcionadas explícitamente
//! por el anfitrión. No se recorren directorios padres ni se buscan paquetes.

use std::fs;
use std::io::Read;
use std::path::{Path, PathBuf};

const REPARSE_POINT_ATTRIBUTE: u32 = 0x400;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum RootError {
    Missing,
    Invalid,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum LocalReadError {
    Missing,
    UnsafePath,
    NotRegular,
    TooLarge,
    Io,
}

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

/// Canoniza una raíz solo si es un directorio local regular, sin enlaces ni
/// puntos de reanálisis.
pub(crate) fn canonical_real_directory(path: &Path) -> Result<PathBuf, RootError> {
    let metadata = match fs::symlink_metadata(path) {
        Ok(metadata) => metadata,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
            return Err(RootError::Missing);
        }
        Err(_) => return Err(RootError::Invalid),
    };
    if is_reparse_or_symlink(&metadata) || !metadata.is_dir() {
        return Err(RootError::Invalid);
    }
    let canonical = match fs::canonicalize(path) {
        Ok(canonical) => canonical,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
            return Err(RootError::Missing);
        }
        Err(_) => return Err(RootError::Invalid),
    };
    let metadata = fs::symlink_metadata(&canonical).map_err(|_| RootError::Invalid)?;
    if is_reparse_or_symlink(&metadata) || !metadata.is_dir() {
        return Err(RootError::Invalid);
    }
    Ok(canonical)
}

fn is_safe_file_name(name: &str) -> bool {
    !name.is_empty()
        && name.len() <= 80
        && !name.starts_with('.')
        && !name.ends_with('.')
        && name
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'.' | b'_' | b'-'))
}

/// Lee un archivo regular de nombre fijo bajo una raíz canónica, con límite
/// duro de bytes, rechazando enlaces simbólicos, puntos de reanálisis y
/// escapes de la raíz.
pub(crate) fn read_regular_file(
    canonical_root: &Path,
    relative: &str,
    max_bytes: usize,
) -> Result<Vec<u8>, LocalReadError> {
    if !is_safe_file_name(relative) {
        return Err(LocalReadError::UnsafePath);
    }
    let path = canonical_root.join(relative);
    let metadata = match fs::symlink_metadata(&path) {
        Ok(metadata) => metadata,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
            return Err(LocalReadError::Missing);
        }
        Err(_) => return Err(LocalReadError::Io),
    };
    if is_reparse_or_symlink(&metadata) {
        return Err(LocalReadError::UnsafePath);
    }
    if !metadata.is_file() {
        return Err(LocalReadError::NotRegular);
    }
    let canonical = fs::canonicalize(&path).map_err(|_| LocalReadError::Io)?;
    if !canonical.starts_with(canonical_root) {
        return Err(LocalReadError::UnsafePath);
    }
    let metadata = fs::metadata(&canonical).map_err(|_| LocalReadError::Io)?;
    if !metadata.is_file() {
        return Err(LocalReadError::NotRegular);
    }
    if metadata.len() > max_bytes as u64 {
        return Err(LocalReadError::TooLarge);
    }
    let file = fs::File::open(&canonical).map_err(|_| LocalReadError::Io)?;
    let mut bytes = Vec::new();
    let limit = u64::try_from(max_bytes)
        .unwrap_or(u64::MAX)
        .saturating_add(1);
    file.take(limit)
        .read_to_end(&mut bytes)
        .map_err(|_| LocalReadError::Io)?;
    if bytes.len() > max_bytes {
        return Err(LocalReadError::TooLarge);
    }
    Ok(bytes)
}
