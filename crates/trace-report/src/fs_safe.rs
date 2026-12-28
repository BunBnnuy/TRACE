//! Utilidades internas de rutas seguras y detección de enlaces/reparse points.

use std::fs;
use std::path::{Path, PathBuf};

const REPARSE_POINT_ATTRIBUTE: u32 = 0x400;

/// Detecta enlaces simbólicos y puntos de reanálisis de Windows sin seguir el
/// enlace.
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

/// Devuelve la ruta canónica solo si `path` es un directorio real, sin enlaces
/// simbólicos ni puntos de reanálisis en el propio directorio.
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

/// Comprueba una ruta relativa ASCII simple con `/`, sin navegación, unidades,
/// rutas absolutas, controles ni nombres reservados de Windows.
pub(crate) fn is_safe_relative(relative: &str) -> bool {
    if relative.is_empty()
        || relative.len() > trace_analysis::MAX_RELATIVE_PATH_CHARS
        || !relative.is_ascii()
        || relative.starts_with('/')
        || relative.ends_with('/')
        || relative.contains('\\')
        || relative.contains(':')
        || relative.chars().any(|ch| ch.is_control())
    {
        return false;
    }
    let segments: Vec<&str> = relative.split('/').collect();
    if segments.is_empty() || segments.len() > trace_analysis::MAX_PATH_SEGMENTS {
        return false;
    }
    for segment in segments {
        if segment.is_empty()
            || segment == "."
            || segment == ".."
            || segment.len() > trace_analysis::MAX_PATH_SEGMENT_CHARS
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

/// Comprueba que un identificador de sesión sea un único segmento de nombre
/// seguro para crear un directorio hermano del paquete.
pub(crate) fn is_safe_directory_segment(segment: &str) -> bool {
    if segment.is_empty()
        || segment.len() > trace_analysis::MAX_IDENTIFIER_CHARS
        || !segment.is_ascii()
        || segment == "."
        || segment == ".."
        || segment.starts_with('.')
        || segment.ends_with('.')
        || !segment
            .as_bytes()
            .first()
            .is_some_and(u8::is_ascii_alphanumeric)
        || !segment
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'.' | b'_' | b'-'))
    {
        return false;
    }
    let stem = segment.split('.').next().unwrap_or(segment);
    !is_reserved_windows_name(stem)
}

#[cfg(test)]
mod tests {
    use super::{is_safe_directory_segment, is_safe_relative};

    #[test]
    fn rejects_unsafe_relative_paths_and_segments() {
        for path in [
            "",
            "/abs/file.png",
            "../file.png",
            "a/../b.png",
            "a\\b.png",
            "C:/file.png",
            "a//b.png",
            "CON.png",
            "carpeta/COM1.png",
            ".oculto/file.png",
            "file./x.png",
            "caf\u{e9}.png",
            "a:b.png",
        ] {
            assert!(!is_safe_relative(path), "{path}");
        }
        assert!(is_safe_relative("screenshots/01-inicial.png"));
        for segment in [
            "", ".", "..", "a/b", "a\\b", "CON", "NUL.txt", ".hidden", "x.", "ñ",
        ] {
            assert!(!is_safe_directory_segment(segment), "{segment}");
        }
        assert!(is_safe_directory_segment("TRACE-SINTETICA-02"));
    }
}
