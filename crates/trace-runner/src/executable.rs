//! Selección explícita y verificación de un ejecutable nativo confiable.
//!
//! Nunca se busca en `PATH`, nunca se aceptan scripts ni se invoca un shell.
//! El llamador debe indicar una ruta absoluta concreta; esta biblioteca
//! comprueba que sea un archivo regular sin enlaces/puntos de reanálisis y con
//! cabecera nativa PE, ELF o Mach-O. También permite reverificar el SHA-256
//! justo antes de lanzar cada proceso.

use std::fmt;
use std::fs::{self, File};
use std::io::{Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};

use sha2::{Digest, Sha256};

use crate::error::RunnerError;

const HEADER_PROBE_BYTES: usize = 4096;
const REPARSE_POINT_ATTRIBUTE: u32 = 0x400;

#[derive(Clone)]
struct VerifiedNative {
    path: PathBuf,
    bytes: u64,
    sha256: String,
}

/// Ejecutable nativo verificado y seleccionado explícitamente por el llamador
/// para el adaptador bloqueado de Codex CLI.
///
/// La ruta se canonicaliza y se guarda junto a su tamaño y SHA-256. No se
/// ejecuta nada durante [`CodexExecutable::select`].
pub struct CodexExecutable {
    inner: VerifiedNative,
}

impl fmt::Debug for CodexExecutable {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("CodexExecutable")
            .field("bytes", &self.inner.bytes)
            .field("sha256", &self.inner.sha256)
            .finish()
    }
}

impl CodexExecutable {
    /// Selecciona y verifica un ejecutable nativo mediante una ruta absoluta.
    ///
    /// Rechaza rutas relativas, directorios, enlaces simbólicos, puntos de
    /// reanálisis de Windows y archivos sin cabecera nativa PE/ELF/Mach-O.
    pub fn select(path: &Path) -> Result<Self, RunnerError> {
        Ok(Self {
            inner: select_native(path)?,
        })
    }

    /// Ruta absoluta canonicalizada del ejecutable seleccionado.
    pub fn path(&self) -> &Path {
        &self.inner.path
    }

    /// Tamaño en bytes leído durante la verificación.
    pub fn bytes(&self) -> u64 {
        self.inner.bytes
    }

    /// SHA-256 hexadecimal de los bytes verificados del ejecutable.
    pub fn sha256(&self) -> &str {
        &self.inner.sha256
    }
}

/// Ejecutable nativo verificado para el supervisor experimental de OpenCode.
///
/// La selección no ejecuta nada. El supervisor bloqueado en producción solo
/// puede usar esta referencia en pruebas internas con un proceso sintético;
/// nunca busca `opencode` en `PATH` ni acepta scripts o enlaces.
#[derive(Clone)]
pub struct OpenCodeExecutable {
    inner: VerifiedNative,
}

impl fmt::Debug for OpenCodeExecutable {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("OpenCodeExecutable")
            .field("bytes", &self.inner.bytes)
            .field("sha256", &self.inner.sha256)
            .finish()
    }
}

impl OpenCodeExecutable {
    /// Selecciona y verifica un ejecutable nativo por ruta absoluta explícita.
    ///
    /// Rechaza rutas relativas, directorios, enlaces simbólicos, puntos de
    /// reanálisis y archivos sin cabecera nativa PE/ELF/Mach-O.
    pub fn select(path: &Path) -> Result<Self, RunnerError> {
        Ok(Self {
            inner: select_native(path)?,
        })
    }

    /// Ruta absoluta canonicalizada del ejecutable seleccionado.
    pub fn path(&self) -> &Path {
        &self.inner.path
    }

    /// Tamaño en bytes leído durante la verificación.
    pub fn bytes(&self) -> u64 {
        self.inner.bytes
    }

    /// SHA-256 hexadecimal de los bytes verificados.
    pub fn sha256(&self) -> &str {
        &self.inner.sha256
    }

    #[cfg(test)]
    pub(crate) fn reverify_sha256(&self) -> Result<(), RunnerError> {
        reverify_native(&self.inner)
    }
}

/// Ejecutable nativo verificado y seleccionado explícitamente por el llamador
/// para el adaptador restringido de Claude Code CLI.
///
/// La ruta se canonicaliza y se guarda junto a su tamaño y SHA-256. No se
/// ejecuta nada durante [`ClaudeExecutable::select`]; antes de cada proceso el
/// runner reverifica el SHA-256 completo.
#[derive(Clone)]
pub struct ClaudeExecutable {
    inner: VerifiedNative,
}

impl fmt::Debug for ClaudeExecutable {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("ClaudeExecutable")
            .field("bytes", &self.inner.bytes)
            .field("sha256", &self.inner.sha256)
            .finish()
    }
}

impl ClaudeExecutable {
    /// Selecciona y verifica un ejecutable nativo mediante una ruta absoluta.
    ///
    /// Rechaza rutas relativas, directorios, enlaces simbólicos, puntos de
    /// reanálisis de Windows y archivos sin cabecera nativa PE/ELF/Mach-O.
    pub fn select(path: &Path) -> Result<Self, RunnerError> {
        Ok(Self {
            inner: select_native(path)?,
        })
    }

    /// Ruta absoluta canonicalizada del ejecutable seleccionado.
    pub fn path(&self) -> &Path {
        &self.inner.path
    }

    /// Tamaño en bytes leído durante la verificación.
    pub fn bytes(&self) -> u64 {
        self.inner.bytes
    }

    /// SHA-256 hexadecimal de los bytes verificados del ejecutable.
    pub fn sha256(&self) -> &str {
        &self.inner.sha256
    }

    pub(crate) fn reverify_sha256(&self) -> Result<(), RunnerError> {
        reverify_native(&self.inner)
    }
}

fn select_native(path: &Path) -> Result<VerifiedNative, RunnerError> {
    if path.as_os_str().is_empty() || !path.is_absolute() {
        return Err(RunnerError::InvalidExecutablePath);
    }
    let metadata = fs::symlink_metadata(path).map_err(|_| RunnerError::InvalidExecutablePath)?;
    if is_reparse_or_symlink(&metadata) || !metadata.is_file() {
        return Err(RunnerError::ExecutableNotRegular);
    }
    let canonical = fs::canonicalize(path).map_err(|_| RunnerError::ExecutableInspectionFailed)?;
    let metadata =
        fs::symlink_metadata(&canonical).map_err(|_| RunnerError::ExecutableInspectionFailed)?;
    if is_reparse_or_symlink(&metadata) || !metadata.is_file() {
        return Err(RunnerError::ExecutableNotRegular);
    }

    let mut file = File::open(&canonical).map_err(|_| RunnerError::ExecutableInspectionFailed)?;
    let mut header = [0u8; HEADER_PROBE_BYTES];
    let header_len =
        read_up_to(&mut file, &mut header).map_err(|_| RunnerError::ExecutableInspectionFailed)?;
    let file_len = metadata.len();
    if !has_native_header(&header[..header_len], file_len) {
        return Err(RunnerError::ExecutableNotNative);
    }
    let (total, sha256) =
        hash_file(&mut file).map_err(|_| RunnerError::ExecutableInspectionFailed)?;
    if total == 0 {
        return Err(RunnerError::ExecutableNotNative);
    }
    Ok(VerifiedNative {
        path: canonical,
        bytes: total,
        sha256,
    })
}

fn reverify_native(expected: &VerifiedNative) -> Result<(), RunnerError> {
    let metadata =
        fs::symlink_metadata(&expected.path).map_err(|_| RunnerError::ExecutableChanged)?;
    if is_reparse_or_symlink(&metadata) || !metadata.is_file() {
        return Err(RunnerError::ExecutableChanged);
    }
    if metadata.len() != expected.bytes {
        return Err(RunnerError::ExecutableChanged);
    }
    let mut file = File::open(&expected.path).map_err(|_| RunnerError::ExecutableChanged)?;
    let (total, sha256) = hash_file(&mut file).map_err(|_| RunnerError::ExecutableChanged)?;
    if total != expected.bytes || sha256 != expected.sha256 {
        return Err(RunnerError::ExecutableChanged);
    }
    Ok(())
}

fn hash_file(file: &mut File) -> std::io::Result<(u64, String)> {
    file.seek(SeekFrom::Start(0))?;
    let mut hasher = Sha256::new();
    let mut buffer = [0u8; 64 * 1024];
    let mut total = 0u64;
    loop {
        let read = file.read(&mut buffer)?;
        if read == 0 {
            break;
        }
        total = total
            .checked_add(read as u64)
            .ok_or_else(|| std::io::Error::other("executable size overflow"))?;
        hasher.update(&buffer[..read]);
    }
    Ok((total, hex_digest(hasher.finalize())))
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

fn read_up_to(file: &mut File, buffer: &mut [u8]) -> std::io::Result<usize> {
    let mut filled = 0usize;
    while filled < buffer.len() {
        match file.read(&mut buffer[filled..]) {
            Ok(0) => break,
            Ok(read) => filled += read,
            Err(error) if error.kind() == std::io::ErrorKind::Interrupted => continue,
            Err(error) => return Err(error),
        }
    }
    Ok(filled)
}

fn has_native_header(header: &[u8], file_len: u64) -> bool {
    if header.len() >= 64 && header.starts_with(b"MZ") {
        let offset = u32::from_le_bytes([header[60], header[61], header[62], header[63]]) as u64;
        if offset < 64 || offset.saturating_add(4) > file_len {
            return false;
        }
        if let Ok(start) = usize::try_from(offset) {
            if start + 4 <= header.len() {
                return &header[start..start + 4] == b"PE\0\0";
            }
        }
        return false;
    }
    if header.starts_with(b"\x7fELF") {
        return true;
    }
    matches!(
        header.get(0..4),
        Some([0xfe, 0xed, 0xfa, 0xce])
            | Some([0xfe, 0xed, 0xfa, 0xcf])
            | Some([0xce, 0xfa, 0xed, 0xfe])
            | Some([0xcf, 0xfa, 0xed, 0xfe])
            | Some([0xca, 0xfe, 0xba, 0xbe])
            | Some([0xbe, 0xba, 0xfe, 0xca])
    )
}

fn hex_digest(digest: impl AsRef<[u8]>) -> String {
    let bytes = digest.as_ref();
    let mut out = String::with_capacity(bytes.len() * 2);
    for byte in bytes {
        use std::fmt::Write as _;
        let _ = write!(out, "{byte:02x}");
    }
    out
}

#[cfg(test)]
mod tests {
    use super::has_native_header;

    #[test]
    fn rejects_scripts_and_accepts_native_magic_only() {
        assert!(!has_native_header(b"#!/bin/sh\necho hola\n", 20));
        assert!(!has_native_header(b"@echo off\r\n", 11));
        assert!(!has_native_header(b"MZ", 2));
        assert!(has_native_header(b"\x7fELFrest", 9));
        assert!(has_native_header(&[0xcf, 0xfa, 0xed, 0xfe, 0], 5));
        let mut pe = vec![0u8; 128];
        pe[0] = b'M';
        pe[1] = b'Z';
        pe[60..64].copy_from_slice(&64u32.to_le_bytes());
        pe[64..68].copy_from_slice(b"PE\0\0");
        assert!(has_native_header(&pe, 128));
        pe[64] = b'X';
        assert!(!has_native_header(&pe, 128));
    }
}
