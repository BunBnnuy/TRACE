//! Validación léxica de rutas locales de Windows y comprobaciones de prefijos.
//!
//! Las rutas se interpretan siempre con sintaxis de Windows,
//! independientemente de la plataforma de compilación. Solo se admiten rutas
//! absolutas con unidad local (`X:\...`); se rechazan rutas relativas, UNC,
//! dispositivos, verbatim y URL antes de consultar metadatos. En Windows se
//! consulta además el tipo de unidad para rechazar unidades de red mapeadas.

use std::ffi::{OsStr, OsString};
use std::path::PathBuf;

/// Error sintáctico de una ruta de entrada.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum PathSyntaxError {
    /// Ruta relativa, dependiente de la unidad o del directorio actual.
    Relative,
    /// UNC, dispositivo, verbatim, URL o unidad remota.
    NonLocal,
    /// Sintaxis inválida, componente reservado, ADS o longitud excesiva.
    Invalid,
}

/// Ruta absoluta local de Windows ya normalizada léxicamente.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct LocalWindowsPath {
    text: String,
    key: String,
    components: Vec<String>,
    drive: char,
}

impl LocalWindowsPath {
    /// Valida y normaliza una ruta con sintaxis Windows.
    pub(crate) fn parse(raw: &str) -> Result<Self, PathSyntaxError> {
        if raw.is_empty() {
            return Err(PathSyntaxError::Relative);
        }
        if raw.chars().count() > 32_767 {
            return Err(PathSyntaxError::Invalid);
        }
        if raw.chars().any(|character| {
            character == '\0' || (character as u32) < 0x20 || character == '\u{7f}'
        }) {
            return Err(PathSyntaxError::Invalid);
        }
        if raw.contains('"') {
            return Err(PathSyntaxError::Invalid);
        }
        if raw.starts_with("\\\\") || raw.starts_with("//") {
            return Err(PathSyntaxError::NonLocal);
        }
        if looks_like_url(raw) {
            return Err(PathSyntaxError::NonLocal);
        }
        if raw.starts_with('\\') || raw.starts_with('/') {
            return Err(PathSyntaxError::Relative);
        }

        let mut characters = raw.chars();
        let Some(drive) = characters.next() else {
            return Err(PathSyntaxError::Relative);
        };
        let Some(colon) = characters.next() else {
            return Err(PathSyntaxError::Relative);
        };
        if !drive.is_ascii_alphabetic() || colon != ':' {
            return Err(PathSyntaxError::Relative);
        }
        let Some(separator) = characters.next() else {
            return Err(PathSyntaxError::Relative);
        };
        if separator != '\\' && separator != '/' {
            return Err(PathSyntaxError::Relative);
        }

        let remainder: String = characters.collect();
        let mut components: Vec<String> = Vec::new();
        for component in remainder.split(['\\', '/']) {
            if component.is_empty() || component == "." {
                continue;
            }
            if component == ".." {
                if components.pop().is_none() {
                    return Err(PathSyntaxError::Invalid);
                }
                continue;
            }
            validate_component(component)?;
            components.push(component.to_owned());
        }

        let drive = drive.to_ascii_uppercase();
        let text = if components.is_empty() {
            format!("{drive}:\\")
        } else {
            format!("{drive}:\\{}", components.join("\\"))
        };
        let key = text.to_lowercase();
        Ok(Self {
            text,
            key,
            components,
            drive,
        })
    }

    /// Letra de unidad normalizada en mayúsculas.
    pub(crate) fn drive(&self) -> char {
        self.drive
    }

    /// Clave léxica sin distinguir mayúsculas para detectar duplicados.
    pub(crate) fn key(&self) -> &str {
        &self.key
    }

    /// Ruta normalizada para consultar metadatos.
    pub(crate) fn path(&self) -> PathBuf {
        PathBuf::from(&self.text)
    }

    /// Último componente de la ruta, si existe.
    pub(crate) fn file_name(&self) -> Option<&str> {
        self.components.last().map(String::as_str)
    }

    /// Construye la ruta y la clave de un archivo hijo dentro de un directorio.
    pub(crate) fn child_file(&self, file_name: &str) -> (PathBuf, String) {
        let base = self.text.trim_end_matches('\\');
        let joined = format!("{base}\\{file_name}");
        let key = joined.to_lowercase();
        (PathBuf::from(joined), key)
    }

    /// Prefijos desde la raíz de unidad hasta la ruta completa.
    pub(crate) fn prefixes(&self) -> Vec<PathBuf> {
        let mut result = Vec::with_capacity(self.components.len() + 1);
        let mut current = format!("{}:\\", self.drive);
        result.push(PathBuf::from(&current));
        for component in &self.components {
            if !current.ends_with('\\') {
                current.push('\\');
            }
            current.push_str(component);
            result.push(PathBuf::from(&current));
        }
        result
    }
}

/// Resultado de inspeccionar una ruta local sin seguir enlaces simbólicos ni
/// puntos de unión en ningún componente.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum LocalPathKind {
    Directory,
    File,
    Other,
}

/// Fallo al inspeccionar una ruta local.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum PathInspectionError {
    NotFound,
    Unreadable,
    ReparsePoint,
}

/// Inspecciona todos los prefijos de una ruta local.
pub(crate) fn inspect_local_path(
    local: &LocalWindowsPath,
) -> Result<LocalPathKind, PathInspectionError> {
    let prefixes = local.prefixes();
    let last_index = prefixes.len().saturating_sub(1);
    for (index, prefix) in prefixes.iter().enumerate() {
        let metadata = match std::fs::symlink_metadata(prefix) {
            Ok(metadata) => metadata,
            Err(error) => {
                return Err(match error.kind() {
                    std::io::ErrorKind::NotFound | std::io::ErrorKind::NotADirectory => {
                        PathInspectionError::NotFound
                    }
                    _ => PathInspectionError::Unreadable,
                });
            }
        };
        let file_type = metadata.file_type();
        if file_type.is_symlink() {
            return Err(PathInspectionError::ReparsePoint);
        }
        if index < last_index {
            if !file_type.is_dir() {
                return Err(PathInspectionError::NotFound);
            }
        } else {
            return Ok(if file_type.is_dir() {
                LocalPathKind::Directory
            } else if file_type.is_file() {
                LocalPathKind::File
            } else {
                LocalPathKind::Other
            });
        }
    }
    Err(PathInspectionError::NotFound)
}

/// Quita espacios exteriores y comillas dobles envolventes de un segmento de
/// `PATH` o `PATHEXT`.
pub(crate) fn normalize_env_segment(raw: &str) -> String {
    let trimmed = raw.trim();
    if trimmed.len() >= 2 && trimmed.starts_with('"') && trimmed.ends_with('"') {
        trimmed[1..trimmed.len() - 1].trim().to_owned()
    } else {
        trimmed.to_owned()
    }
}

/// Divide una variable de entorno Windows por `;` conservando unidades UTF-16
/// nativas en Windows.
#[cfg(windows)]
pub(crate) fn split_env_list(raw: &OsStr, separator: char) -> Vec<OsString> {
    use std::os::windows::ffi::{OsStrExt, OsStringExt};

    let separator = separator as u16;
    let wide: Vec<u16> = raw.encode_wide().collect();
    wide.split(|unit| *unit == separator)
        .map(OsString::from_wide)
        .collect()
}

/// Divide una variable de entorno por `;` fuera de Windows (compatibilidad de
/// compilación).
#[cfg(not(windows))]
pub(crate) fn split_env_list(raw: &OsStr, separator: char) -> Vec<OsString> {
    raw.to_string_lossy()
        .split(separator)
        .map(OsString::from)
        .collect()
}

fn looks_like_url(raw: &str) -> bool {
    let Some(position) = raw.find("://") else {
        return false;
    };
    if position < 2 {
        // Una letra y `://` es una ruta de unidad como `C://...`, no una URL.
        return false;
    }
    let scheme = &raw[..position];
    let mut characters = scheme.chars();
    let Some(first) = characters.next() else {
        return false;
    };
    first.is_ascii_alphabetic()
        && characters.all(|character| {
            character.is_ascii_alphanumeric() || matches!(character, '+' | '-' | '.')
        })
}

fn validate_component(component: &str) -> Result<(), PathSyntaxError> {
    if component.ends_with(' ') || component.ends_with('.') {
        return Err(PathSyntaxError::Invalid);
    }
    if component.chars().any(|character| {
        matches!(character, '<' | '>' | ':' | '"' | '|' | '?' | '*')
            || (character as u32) < 0x20
            || character == '\u{7f}'
    }) {
        return Err(PathSyntaxError::Invalid);
    }
    let stem = component
        .split('.')
        .next()
        .unwrap_or("")
        .trim_end_matches(' ')
        .to_ascii_uppercase();
    if is_reserved_device_name(&stem) {
        return Err(PathSyntaxError::Invalid);
    }
    Ok(())
}

fn is_reserved_device_name(upper: &str) -> bool {
    matches!(upper, "CON" | "PRN" | "AUX" | "NUL" | "CONIN$" | "CONOUT$")
        || (upper.len() == 4
            && (upper.starts_with("COM") || upper.starts_with("LPT"))
            && matches!(upper.as_bytes().get(3), Some(b'1'..=b'9')))
}

/// Tipo de unidad para evitar cualquier acceso a unidades de red mapeadas.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum DriveKind {
    Local,
    Remote,
    Unavailable,
}

#[cfg(windows)]
mod drive_impl {
    #![allow(unsafe_code)]

    use super::DriveKind;
    use windows_sys::Win32::Storage::FileSystem::GetDriveTypeW;

    const DRIVE_REMOVABLE: u32 = 2;
    const DRIVE_FIXED: u32 = 3;
    const DRIVE_REMOTE: u32 = 4;
    const DRIVE_CDROM: u32 = 5;
    const DRIVE_RAMDISK: u32 = 6;

    pub(crate) fn drive_kind(letter: char) -> DriveKind {
        let root = [letter as u16, b':' as u16, b'\\' as u16, 0];
        // SAFETY: `root` es un búfer UTF-16 vivo y terminado en NUL que
        // representa la raíz `X:\`; `GetDriveTypeW` solo lee ese búfer.
        let kind = unsafe { GetDriveTypeW(root.as_ptr()) };
        match kind {
            DRIVE_REMOVABLE | DRIVE_FIXED | DRIVE_CDROM | DRIVE_RAMDISK => DriveKind::Local,
            DRIVE_REMOTE => DriveKind::Remote,
            _ => DriveKind::Unavailable,
        }
    }
}

#[cfg(not(windows))]
mod drive_impl {
    use super::DriveKind;

    pub(crate) fn drive_kind(_letter: char) -> DriveKind {
        DriveKind::Local
    }
}

pub(crate) use drive_impl::drive_kind;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_absolute_drive_paths_and_normalizes_lexically() {
        let path = LocalWindowsPath::parse(r"c:/Program Files/Codex/../Codex CLI/./bin/").unwrap();
        assert_eq!(
            path.path(),
            PathBuf::from(r"C:\Program Files\Codex CLI\bin")
        );
        assert_eq!(path.key(), r"c:\program files\codex cli\bin");
        assert_eq!(path.drive(), 'C');
        assert_eq!(path.file_name(), Some("bin"));
        assert_eq!(
            path.prefixes(),
            vec![
                PathBuf::from(r"C:\"),
                PathBuf::from(r"C:\Program Files"),
                PathBuf::from(r"C:\Program Files\Codex CLI"),
                PathBuf::from(r"C:\Program Files\Codex CLI\bin"),
            ]
        );
    }

    #[test]
    fn parses_drive_root_and_collapses_separators() {
        let root = LocalWindowsPath::parse(r"C:\").unwrap();
        assert_eq!(root.path(), PathBuf::from(r"C:\"));
        assert_eq!(
            root.child_file("codex.exe").0,
            PathBuf::from(r"C:\codex.exe")
        );

        let collapsed = LocalWindowsPath::parse(r"C:\\tools//bin").unwrap();
        assert_eq!(collapsed.path(), PathBuf::from(r"C:\tools\bin"));
    }

    #[test]
    fn rejects_relative_and_current_drive_forms() {
        for raw in [
            "",
            ".",
            r".\bin",
            r"bin\tools",
            r"\root-relative",
            "/root-relative",
            "C:relative",
            "C:",
            r"C:relative\bin",
            r"%LOCALAPPDATA%\bin",
        ] {
            assert_eq!(
                LocalWindowsPath::parse(raw),
                Err(PathSyntaxError::Relative),
                "entrada: {raw}"
            );
        }
    }

    #[test]
    fn rejects_non_local_forms() {
        for raw in [
            r"\\server\share\bin",
            r"\\?\C:\tools",
            r"\\.\pipe\trace",
            r"//server/share",
            "https://example.invalid/tools",
            "file:///C:/tools",
        ] {
            assert_eq!(
                LocalWindowsPath::parse(raw),
                Err(PathSyntaxError::NonLocal),
                "entrada: {raw}"
            );
        }
    }

    #[test]
    fn rejects_invalid_components_and_ads() {
        for raw in [
            r"C:\tools\bad<name",
            r"C:\tools\bad|name",
            r"C:\tools\bad?name",
            r"C:\tools\bad*name",
            r"C:\tools\file.exe:stream",
            r"C:\tools\trailing-space ",
            r"C:\tools\trailing-dot.",
            r"C:\tools\CON",
            r"C:\tools\con.txt",
            r"C:\tools\LPT1.log",
            r"C:\tools\..\..\escape",
            "C:\\tools\\control\u{0001}",
            "C:\\tools\\unterminated\"quote",
        ] {
            assert_eq!(
                LocalWindowsPath::parse(raw),
                Err(PathSyntaxError::Invalid),
                "entrada: {raw}"
            );
        }
    }

    #[test]
    fn permits_forward_slashes_and_named_regular_components() {
        assert!(LocalWindowsPath::parse("C://tools//codex.exe").is_ok());
        assert!(LocalWindowsPath::parse(r"C:\tools\console.exe").is_ok());
        assert!(LocalWindowsPath::parse(r"C:\tools\com0").is_ok());
        assert!(LocalWindowsPath::parse(r"C:\tools\a..b").is_ok());
        assert!(LocalWindowsPath::parse(r"C:\tools\nombre con espacios").is_ok());
    }

    #[test]
    fn normalizes_quoted_path_segments_with_spaces() {
        assert_eq!(
            normalize_env_segment(r#"  "C:\Program Files\Codex CLI"  "#),
            r"C:\Program Files\Codex CLI"
        );
        assert_eq!(
            normalize_env_segment(r"  C:\Program Files\Codex CLI  "),
            r"C:\Program Files\Codex CLI"
        );
        assert_eq!(normalize_env_segment(r#""""#), "");
        assert_eq!(normalize_env_segment(r#""C:\tools"#), r#""C:\tools"#);
    }

    #[test]
    fn url_detection_does_not_confuse_windows_drive_paths() {
        assert!(looks_like_url("https://example.invalid"));
        assert!(looks_like_url("git+ssh://host/path"));
        assert!(!looks_like_url(r"C:\tools"));
        assert!(!looks_like_url("C://tools"));
        assert!(!looks_like_url(r"\\server\share"));
    }
}
