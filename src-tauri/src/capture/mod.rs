//! Captura puntual de una ventana seleccionada y exportación local del bundle
//! de evidencia (`session.json`, `session.md` y el PNG referenciado).
//!
//! La captura de píxeles y el selector de carpeta viven en `platform` y solo
//! están disponibles en Windows. Este módulo construye el modelo mediante
//! `trace-evidence`, valida el contrato antes de tocar el disco y reserva una
//! carpeta nueva para no sobrescribir evidencia existente.

use std::fs::{self, OpenOptions};
use std::io::{self, Write};
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use trace_evidence::{
    export_json, export_markdown, filter_text, has_sensitive_content, CapturePolicy,
    ContractVersion, EventKind, Identifier, RelativePngPath, Screenshot, ScreenshotEvent,
    Sha256Digest, TargetApplication, TimelineEvent, Timestamp, TraceSession, WindowsEnvironment,
    MAX_FIELD_CHARS, MAX_IDENTIFIER_CHARS, MAX_TITLE_CHARS,
};

#[cfg(target_os = "windows")]
#[path = "windows.rs"]
mod platform;

#[cfg(not(target_os = "windows"))]
mod platform {
    use super::CapturedWindow;

    pub(super) fn choose_folder_dialog(_owner_hwnd: isize) -> Result<Option<String>, String> {
        Err("La captura puntual solo está disponible en Windows.".to_owned())
    }

    pub(super) fn capture_window(
        _handle: &str,
        _process_id: u32,
    ) -> Result<CapturedWindow, String> {
        Err("La captura puntual solo está disponible en Windows.".to_owned())
    }

    pub(super) fn inspect_target(
        _handle: &str,
        _process_id: u32,
    ) -> Result<(String, Option<String>), String> {
        Err("La sesión manual solo está disponible en Windows.".to_owned())
    }

    pub(super) fn windows_version() -> (String, Option<String>) {
        ("Windows".to_owned(), None)
    }

    pub(super) fn utc_now_rfc3339() -> String {
        String::new()
    }
}

const SCREENSHOT_ID: &str = "captura-01";
const SCREENSHOT_RELATIVE_PATH: &str = "screenshots/01-captura.png";
const SCREENSHOT_FILE_NAME: &str = "01-captura.png";
const SESSION_JSON_FILE_NAME: &str = "session.json";
const SESSION_MARKDOWN_FILE_NAME: &str = "session.md";
const SCREENSHOT_CAPTION: &str = "Captura puntual de la ventana seleccionada";
const DEFAULT_WINDOW_TITLE: &str = "Ventana seleccionada";
const MAX_BUNDLE_ATTEMPTS: u32 = 9_999;

/// Solicitud explícita de captura puntual enviada desde la interfaz.
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CaptureRequest {
    pub handle: String,
    pub process_id: u32,
    pub destination: String,
}

/// Resultado de una captura puntual ya escrita en disco.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CaptureResult {
    pub bundle_directory: String,
    pub session_id: String,
    pub session_json_path: String,
    pub session_markdown_path: String,
    pub screenshot_path: String,
    pub width: u32,
    pub height: u32,
    pub sha256: String,
    pub captured_at: String,
}

/// Píxeles y metadatos de una ventana capturada en memoria, antes de escribir
/// cualquier archivo.
pub(crate) struct CapturedWindow {
    pub width: u32,
    pub height: u32,
    /// RGB de 8 bits, tres bytes por píxel, en orden de filas superiores a
    /// inferiores.
    pub rgb: Vec<u8>,
    pub window_title: String,
    pub process_name: Option<String>,
    pub captured_at: String,
    pub os_version: String,
    pub os_build: Option<String>,
}

pub fn choose_capture_destination(owner_hwnd: isize) -> Result<Option<String>, String> {
    platform::choose_folder_dialog(owner_hwnd)
}

/// Reutilizado por la sesión manual para validar el objetivo sin capturar.
pub(crate) fn inspect_session_target(
    handle: &str,
    process_id: u32,
) -> Result<(String, Option<String>), String> {
    platform::inspect_target(handle, process_id)
}

/// Captura dirigida reutilizable por la sesión manual (misma ventana y
/// mismas garantías que la captura puntual).
pub(crate) fn capture_window_frame_for_session(
    handle: &str,
    process_id: u32,
) -> Result<CapturedWindow, String> {
    platform::capture_window(handle, process_id)
}

pub(crate) fn current_windows_environment() -> (String, Option<String>) {
    platform::windows_version()
}

pub(crate) fn current_utc_timestamp() -> String {
    platform::utc_now_rfc3339()
}

pub fn capture_window_once(request: CaptureRequest) -> Result<CaptureResult, String> {
    let destination = validate_destination(&request.destination)?;
    let captured = platform::capture_window(&request.handle, request.process_id)?;

    if captured.width == 0 || captured.height == 0 {
        return Err(
            "La ventana seleccionada no devolvió una imagen válida. No se guardó ningún archivo."
                .to_owned(),
        );
    }

    let png_bytes = encode_png(captured.width, captured.height, &captured.rgb)?;
    let sha256 = sha256_hex(&png_bytes);

    let captured_at = Timestamp::new(captured.captured_at.clone()).map_err(|_| {
        "No se pudo registrar una hora UTC válida para la captura. No se guardó ningún archivo."
            .to_owned()
    })?;
    let stamp = stamp_from_timestamp(&captured_at)?;

    let (bundle_dir, bundle_name, mut partial) = reserve_bundle_dir(&destination, &stamp)?;

    let write_result = (|| -> Result<CaptureResult, String> {
        let session = build_session(&bundle_name, captured_at, &captured, &sha256)
            .map_err(|error| format!("La evidencia no cumple el contrato v0.1 ({error})."))?;

        let session_json = export_json(&session).map_err(|error| {
            format!("No se pudo exportar session.json según el contrato v0.1 ({error}).")
        })?;
        let session_markdown = export_markdown(&session).map_err(|error| {
            format!("No se pudo exportar session.md según el contrato v0.1 ({error}).")
        })?;

        let screenshots_dir = bundle_dir.join("screenshots");
        let png_path = screenshots_dir.join(SCREENSHOT_FILE_NAME);
        let json_path = bundle_dir.join(SESSION_JSON_FILE_NAME);
        let markdown_path = bundle_dir.join(SESSION_MARKDOWN_FILE_NAME);

        fs::create_dir(&screenshots_dir).map_err(|_| write_failure_message())?;
        write_new_file(&png_path, &png_bytes).map_err(|_| write_failure_message())?;
        write_new_file(&json_path, session_json.as_bytes()).map_err(|_| write_failure_message())?;
        write_new_file(&markdown_path, session_markdown.as_bytes())
            .map_err(|_| write_failure_message())?;

        Ok(CaptureResult {
            bundle_directory: path_to_string(&bundle_dir),
            session_id: bundle_name.clone(),
            session_json_path: path_to_string(&json_path),
            session_markdown_path: path_to_string(&markdown_path),
            screenshot_path: path_to_string(&png_path),
            width: captured.width,
            height: captured.height,
            sha256,
            captured_at: session.captured_at.to_string(),
        })
    })();

    match write_result {
        Ok(result) => {
            partial.disarm();
            Ok(result)
        }
        Err(message) => Err(abort_and_cleanup(&mut partial, message)),
    }
}

pub(crate) fn validate_destination(raw: &str) -> Result<PathBuf, String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() || trimmed.contains('\0') {
        return Err("Elige una carpeta de destino válida antes de capturar.".to_owned());
    }

    let path = PathBuf::from(trimmed);
    match fs::metadata(&path) {
        Ok(metadata) if metadata.is_dir() => Ok(path),
        Ok(_) => {
            Err("La ruta de destino elegida no es una carpeta. Elige otra ubicación.".to_owned())
        }
        Err(_) => {
            Err("La carpeta de destino ya no está disponible. Elige otra ubicación.".to_owned())
        }
    }
}

fn build_session(
    session_id: &str,
    captured_at: Timestamp,
    captured: &CapturedWindow,
    sha256: &str,
) -> Result<TraceSession, trace_evidence::ContractError> {
    let session_identifier = Identifier::new(session_id)?;
    let screenshot_identifier = Identifier::new(SCREENSHOT_ID)?;
    let screenshot_path = RelativePngPath::new(SCREENSHOT_RELATIVE_PATH)?;
    let digest = Sha256Digest::new(sha256)?;

    let title_body = inline_text(
        &captured.window_title,
        MAX_TITLE_CHARS,
        DEFAULT_WINDOW_TITLE,
    );
    let title = filter_text(&format!("Captura puntual · {title_body}"), MAX_TITLE_CHARS);

    let application_name = match captured.process_name.as_deref() {
        Some(name) => inline_text(name, MAX_FIELD_CHARS, DEFAULT_WINDOW_TITLE),
        None => title_body.clone(),
    };
    let executable = executable_file_name(captured.process_name.as_deref());

    let os_version = inline_text(&captured.os_version, MAX_FIELD_CHARS, "Windows");
    let os_build = optional_inline_text(captured.os_build.as_deref(), MAX_FIELD_CHARS);

    let session = TraceSession {
        contract_version: ContractVersion::CURRENT,
        session_id: session_identifier,
        title,
        captured_at,
        environment: WindowsEnvironment {
            os_version,
            os_build,
            locale: None,
            display_scale_percent: None,
        },
        application: TargetApplication {
            name: application_name,
            version: None,
            executable,
        },
        capture_policy: CapturePolicy::default(),
        outcome: None,
        screenshots: vec![Screenshot {
            id: screenshot_identifier.clone(),
            path: screenshot_path,
            caption: Some(SCREENSHOT_CAPTION.to_owned()),
            width: Some(captured.width),
            height: Some(captured.height),
            sha256: Some(digest),
        }],
        events: vec![TimelineEvent {
            at_ms: 0,
            event: EventKind::Screenshot(ScreenshotEvent {
                screenshot_id: screenshot_identifier,
            }),
        }],
    };

    let sanitized = session.sanitized();
    sanitized.validate()?;
    Ok(sanitized)
}

/// Normaliza un texto a una sola línea, redacta posibles secretos y lo acota.
pub(crate) fn inline_text(input: &str, max_chars: usize, fallback: &str) -> String {
    let mut collapsed = String::with_capacity(input.len());
    let mut pending_space = false;

    for character in input.chars() {
        if character.is_whitespace() {
            pending_space = !collapsed.is_empty();
        } else if character.is_control() {
            continue;
        } else {
            if pending_space {
                collapsed.push(' ');
                pending_space = false;
            }
            collapsed.push(character);
        }
    }

    let source = if collapsed.trim().is_empty() {
        fallback
    } else {
        collapsed.as_str()
    };
    let filtered = filter_text(source, max_chars);
    if filtered.trim().is_empty() {
        filter_text(fallback, max_chars)
    } else {
        filtered
    }
}

pub(crate) fn optional_inline_text(input: Option<&str>, max_chars: usize) -> Option<String> {
    let value = input?;
    let normalized = inline_text(value, max_chars, "");
    if normalized.trim().is_empty() {
        None
    } else {
        Some(normalized)
    }
}

/// Solo admite el nombre de archivo del ejecutable si cumple la regla cerrada
/// del contrato; si no, el campo opcional se omite.
pub(crate) fn executable_file_name(process_name: Option<&str>) -> Option<String> {
    let value = process_name?.trim();
    if value.is_empty() || value.len() > MAX_FIELD_CHARS || !value.is_ascii() {
        return None;
    }
    if value.starts_with('.') || value.ends_with('.') || value.contains("..") {
        return None;
    }
    if !value
        .bytes()
        .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'.' | b'_' | b'-'))
    {
        return None;
    }
    if has_sensitive_content(value) {
        return None;
    }
    Some(value.to_owned())
}

pub(crate) fn encode_png(width: u32, height: u32, rgb: &[u8]) -> Result<Vec<u8>, String> {
    let expected_len = (width as usize)
        .checked_mul(height as usize)
        .and_then(|pixels| pixels.checked_mul(3))
        .ok_or_else(|| {
            "La imagen capturada tiene dimensiones no válidas. No se guardó ningún archivo."
                .to_owned()
        })?;
    if expected_len == 0 || rgb.len() != expected_len {
        return Err("La imagen capturada está incompleta. No se guardó ningún archivo.".to_owned());
    }

    let mut bytes = Vec::new();
    {
        let mut encoder = png::Encoder::new(&mut bytes, width, height);
        encoder.set_color(png::ColorType::Rgb);
        encoder.set_depth(png::BitDepth::Eight);
        let mut writer = encoder.write_header().map_err(|_| png_failure_message())?;
        writer
            .write_image_data(rgb)
            .map_err(|_| png_failure_message())?;
        writer.finish().map_err(|_| png_failure_message())?;
    }
    Ok(bytes)
}

fn png_failure_message() -> String {
    "No se pudo codificar la captura como PNG. No se guardó ningún archivo.".to_owned()
}

pub(crate) fn sha256_hex(bytes: &[u8]) -> String {
    let digest = Sha256::digest(bytes);
    let mut output = String::with_capacity(digest.len() * 2);
    for byte in digest {
        use std::fmt::Write as _;
        let _ = write!(&mut output, "{byte:02x}");
    }
    output
}

pub(crate) fn stamp_from_timestamp(timestamp: &Timestamp) -> Result<String, String> {
    let bytes = timestamp.as_str().as_bytes();
    if bytes.len() < 19 || !bytes[..19].is_ascii() {
        return Err(
            "No se pudo generar un nombre de carpeta para la evidencia. No se guardó ningún archivo."
                .to_owned(),
        );
    }
    let digits = |start: usize, end: usize| -> String {
        bytes[start..end]
            .iter()
            .map(|byte| char::from(*byte))
            .collect()
    };
    Ok(format!(
        "{}{}{}-{}{}{}",
        digits(0, 4),
        digits(5, 7),
        digits(8, 10),
        digits(11, 13),
        digits(14, 16),
        digits(17, 19)
    ))
}

pub(crate) fn reserve_bundle_dir(
    destination: &Path,
    stamp: &str,
) -> Result<(PathBuf, String, PartialBundle), String> {
    let base = format!("TRACE-{stamp}");

    for attempt in 1..=MAX_BUNDLE_ATTEMPTS {
        let name = if attempt == 1 {
            base.clone()
        } else {
            format!("{base}-{attempt}")
        };
        if name.len() > MAX_IDENTIFIER_CHARS {
            return Err(
                "No se pudo generar un identificador de sesión válido. No se guardó ningún archivo."
                    .to_owned(),
            );
        }

        let path = destination.join(&name);
        match fs::create_dir(&path) {
            Ok(()) => {
                let guard = PartialBundle::new(path.clone());
                return Ok((path, name, guard));
            }
            Err(error) if error.kind() == io::ErrorKind::AlreadyExists => continue,
            Err(_) => {
                return Err(
                    "No se pudo crear una carpeta nueva en el destino elegido. Comprueba los permisos y el espacio libre; no se guardó ningún archivo."
                        .to_owned(),
                );
            }
        }
    }

    Err(
        "No se encontró un nombre libre para la evidencia en el destino elegido. No se guardó ningún archivo."
            .to_owned(),
    )
}

pub(crate) fn write_new_file(path: &Path, bytes: &[u8]) -> io::Result<()> {
    let mut file = OpenOptions::new().write(true).create_new(true).open(path)?;
    file.write_all(bytes)?;
    file.sync_all()
}

fn write_failure_message() -> String {
    "No se pudieron escribir los archivos de evidencia. Comprueba los permisos y el espacio libre."
        .to_owned()
}

pub(crate) fn path_to_string(path: &Path) -> String {
    path.to_string_lossy().into_owned()
}

pub(crate) fn abort_and_cleanup(partial: &mut PartialBundle, message: String) -> String {
    match partial.cleanup() {
        Ok(()) => format!("{message} No se guardó ningún archivo."),
        Err(cleanup_error) => format!("{message} {cleanup_error}"),
    }
}

/// Directorio de bundle recién creado por esta captura. Si la escritura no se
/// confirma, se elimina por completo para no dejar evidencia parcial propia.
pub(crate) struct PartialBundle {
    root: PathBuf,
    active: bool,
}

impl PartialBundle {
    fn new(root: PathBuf) -> Self {
        Self { root, active: true }
    }

    pub(crate) fn disarm(&mut self) {
        self.active = false;
    }

    pub(crate) fn cleanup(&mut self) -> Result<(), String> {
        if !self.active {
            return Ok(());
        }
        match fs::remove_dir_all(&self.root) {
            Ok(()) => {
                self.active = false;
                Ok(())
            }
            Err(error) if error.kind() == io::ErrorKind::NotFound => {
                self.active = false;
                Ok(())
            }
            Err(_) => Err(
                "Tampoco se pudieron limpiar los archivos parciales; elimina la carpeta más reciente creada en el destino."
                    .to_owned(),
            ),
        }
    }
}

impl Drop for PartialBundle {
    fn drop(&mut self) {
        if self.active {
            let _ = fs::remove_dir_all(&self.root);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn inline_text_collapses_controls_and_redacts_sensitive_patterns() {
        assert_eq!(
            inline_text("  Nota\r\n\tde   prueba\u{0007} ", 200, "Respaldo"),
            "Nota de prueba"
        );
        let redacted = inline_text("password=sintetico-secreto", 200, "Respaldo");
        assert!(!redacted.contains("sintetico-secreto"));
        assert!(redacted.contains("[REDACTADO]"));
    }

    #[test]
    fn synthetic_capture_builds_a_valid_linked_contract_bundle() {
        let captured = CapturedWindow {
            width: 2,
            height: 2,
            rgb: vec![255, 0, 0, 0, 255, 0, 0, 0, 255, 255, 255, 255],
            window_title: "Bloc de notas sintético — password=valor-sintetico".to_owned(),
            process_name: Some("notepad.exe".to_owned()),
            captured_at: "2026-12-24T09:00:00.000Z".to_owned(),
            os_version: "Windows 10.0".to_owned(),
            os_build: Some("26100".to_owned()),
        };
        let png = encode_png(captured.width, captured.height, &captured.rgb).expect("PNG");
        let digest = sha256_hex(&png);
        let captured_at = Timestamp::new(captured.captured_at.clone()).expect("timestamp");

        let session = build_session("TRACE-20261224-090000", captured_at, &captured, &digest)
            .expect("sesión válida");
        let json = export_json(&session).expect("JSON válido");
        let markdown = export_markdown(&session).expect("Markdown válido");

        assert!(json.contains("\"contract_version\": \"0.1\""));
        assert!(json.contains("\"path\": \"screenshots/01-captura.png\""));
        assert!(json.contains(&digest));
        assert!(!json.contains("valor-sintetico"));
        assert!(json.contains("[REDACTADO]"));
        assert!(markdown
            .contains("![Captura puntual de la ventana seleccionada](screenshots/01-captura.png)"));
    }

    #[test]
    fn executable_only_accepts_contract_safe_file_names() {
        assert_eq!(
            executable_file_name(Some("contoso-notes.exe")),
            Some("contoso-notes.exe".to_owned())
        );
        assert_eq!(executable_file_name(Some("C:\\Programas\\notas.exe")), None);
        assert_eq!(executable_file_name(Some("notas con espacios.exe")), None);
        assert_eq!(executable_file_name(Some(".oculto.exe")), None);
    }

    #[test]
    fn png_encoding_computes_consistent_digest_and_dimensions() {
        let rgb = vec![255, 0, 0, 0, 255, 0, 0, 0, 255, 255, 255, 255];
        let png = encode_png(2, 2, &rgb).expect("PNG sintético");
        assert_eq!(&png[..8], b"\x89PNG\r\n\x1a\n");
        let digest = sha256_hex(&png);
        assert_eq!(digest.len(), 64);
        assert!(digest.bytes().all(|byte| byte.is_ascii_hexdigit()));
    }

    #[test]
    fn reserve_bundle_never_reuses_an_existing_directory() {
        let base = std::env::temp_dir().join(format!(
            "trace-capture-unit-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|duration| duration.as_nanos())
                .unwrap_or(0)
        ));
        fs::create_dir(&base).expect("directorio temporal de prueba");
        let first = reserve_bundle_dir(&base, "20261224-101530").expect("primer bundle");
        let mut first_guard = first.2;
        let second = reserve_bundle_dir(&base, "20261224-101530").expect("segundo bundle");
        let mut second_guard = second.2;

        assert_ne!(first.0, second.0);
        assert_eq!(first.1, "TRACE-20261224-101530");
        assert_eq!(second.1, "TRACE-20261224-101530-2");
        assert!(first.0.is_dir());
        assert!(second.0.is_dir());

        first_guard.cleanup().expect("limpiar primer bundle");
        second_guard.cleanup().expect("limpiar segundo bundle");
        assert!(!first.0.exists());
        assert!(!second.0.exists());
        let _ = fs::remove_dir(&base);
    }
}
