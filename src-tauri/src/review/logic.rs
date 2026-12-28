//! Lógica pura de apertura, lectura, guardado y verificación de paquetes de
//! revisión TRACE v0.2/v0.3.
//!
//! El frontend nunca aporta rutas de archivo: el anfitrión abre el paquete con
//! el selector nativo (o a partir del último export propio), guarda una copia
//! canónica de la raíz y expone un token opaco. Las capturas se resuelven por
//! ID contra el catálogo ya validado por `trace-evidence` y se comprueban
//! límites, componentes sin enlaces/reparse, dimensiones PNG y SHA-256.
//! `review.json` se escribe de forma atómica y separado de los originales.

use std::collections::{HashMap, HashSet};
use std::fs;
use std::io::{Cursor, Read};
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use trace_evidence::interaction::InteractionSession;
use trace_evidence::uia::UiaInteractionSession;
use trace_evidence::{filter_text, MAX_IMAGE_DIMENSION, MAX_LONG_TEXT_CHARS};

use crate::capture::sha256_hex;

pub(crate) const REVIEW_FILE_NAME: &str = "review.json";
pub(crate) const SESSION_FILE_NAME: &str = "session.json";
pub(crate) const REVIEW_VERSION: &str = "1";
pub(crate) const REVIEW_BUG_NOTE_MAX_CHARS: usize = 280;
pub(crate) const MAX_SESSION_JSON_BYTES: usize = 32 * 1024 * 1024;
pub(crate) const MAX_REVIEW_JSON_BYTES: usize = 8 * 1024 * 1024;
pub(crate) const MAX_SCREENSHOT_BYTES: usize = 32 * 1024 * 1024;
const MAX_REVIEW_MARKERS: usize = 10_000;
const REPARSE_POINT_ATTRIBUTE: u32 = 0x400;

/// Borrador de revisión intercambiado con el frontend (camelCase).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub(crate) struct ReviewDraft {
    pub(crate) session_id: String,
    pub(crate) expected: String,
    pub(crate) observed: String,
    pub(crate) bug_markers: Vec<ReviewBugMarkerDraft>,
}

/// Marca de bug de un evento de la línea temporal.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub(crate) struct ReviewBugMarkerDraft {
    pub(crate) event_index: usize,
    pub(crate) at_ms: u64,
    pub(crate) note: String,
}

/// Formato persistido en `review.json` (separado de `session.json`).
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct ReviewFile {
    review_version: String,
    session_id: String,
    session_sha256: String,
    expected: String,
    observed: String,
    bug_markers: Vec<ReviewBugMarkerFile>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct ReviewBugMarkerFile {
    event_index: usize,
    at_ms: u64,
    note: String,
}

/// Vista inicial del paquete para el frontend. No expone rutas del sistema.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct ReviewBundleView {
    pub(crate) token: String,
    pub(crate) bundle_name: String,
    pub(crate) contract_version: String,
    pub(crate) session_id: String,
    pub(crate) session: serde_json::Value,
    pub(crate) review: Option<ReviewDraft>,
}

/// Captura verificada lista para mostrar como data URL PNG.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct ReviewScreenshotView {
    pub(crate) data_url: String,
    pub(crate) width: u32,
    pub(crate) height: u32,
    pub(crate) sha256: String,
    pub(crate) integrity: String,
}

#[derive(Debug, Clone)]
struct CatalogScreenshot {
    path: String,
    sha256: Option<String>,
    width: Option<u32>,
    height: Option<u32>,
}

/// Referencia de solo lectura para exportar un paquete abierto por token.
///
/// Conserva la raíz canónica y la identidad de la sesión cargada al abrir;
/// la ruta nunca se serializa ni se envía al frontend.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct OpenedBundleRef {
    pub(crate) root: PathBuf,
    pub(crate) session_id: String,
    pub(crate) session_sha256: String,
    pub(crate) contract_version: String,
}

/// Paquete abierto y validado, retenido solo en memoria del backend.
#[derive(Debug, Clone)]
pub(crate) struct OpenedBundle {
    root: PathBuf,
    bundle_name: String,
    contract_version: String,
    session_id: String,
    session_sha256: String,
    session_value: serde_json::Value,
    initial_review: Option<ReviewDraft>,
    screenshots: HashMap<String, CatalogScreenshot>,
    event_at_ms: Vec<u64>,
}

impl OpenedBundle {
    pub(crate) fn export_ref(&self) -> OpenedBundleRef {
        OpenedBundleRef {
            root: self.root.clone(),
            session_id: self.session_id.clone(),
            session_sha256: self.session_sha256.clone(),
            contract_version: self.contract_version.clone(),
        }
    }

    pub(crate) fn view(&self, token: String) -> ReviewBundleView {
        ReviewBundleView {
            token,
            bundle_name: self.bundle_name.clone(),
            contract_version: self.contract_version.clone(),
            session_id: self.session_id.clone(),
            session: self.session_value.clone(),
            review: self.initial_review.clone(),
        }
    }

    pub(crate) fn root(&self) -> &Path {
        &self.root
    }

    pub(crate) fn session_id(&self) -> &str {
        &self.session_id
    }

    pub(crate) fn session_sha256(&self) -> &str {
        &self.session_sha256
    }

    pub(crate) fn contract_version(&self) -> &str {
        &self.contract_version
    }

    pub(crate) fn session_value(&self) -> &serde_json::Value {
        &self.session_value
    }

    /// Comprueba que `session.json` sigue siendo el mismo que se validó al abrir.
    pub(crate) fn verify_session_unchanged(&self) -> Result<(), String> {
        let (session_path, _) =
            resolve_regular_file(&self.root, SESSION_FILE_NAME, MAX_SESSION_JSON_BYTES)?;
        let session_bytes = read_capped(&session_path, MAX_SESSION_JSON_BYTES)?;
        if sha256_hex(&session_bytes) != self.session_sha256 {
            return Err(
                "La sesión original cambió desde que se abrió el paquete. Vuelve a abrirla para revisar."
                    .to_owned(),
            );
        }
        Ok(())
    }

    /// Carga una captura únicamente a partir de un ID del catálogo validado.
    pub(crate) fn load_screenshot(
        &self,
        screenshot_id: &str,
    ) -> Result<ReviewScreenshotView, String> {
        let entry = self.screenshots.get(screenshot_id).ok_or_else(|| {
            "La captura solicitada no pertenece al catálogo validado del paquete.".to_owned()
        })?;
        let (path, _) = resolve_regular_file(&self.root, &entry.path, MAX_SCREENSHOT_BYTES)?;
        let bytes = read_capped(&path, MAX_SCREENSHOT_BYTES)?;

        let decoder = png::Decoder::new(Cursor::new(&bytes));
        let reader = decoder
            .read_info()
            .map_err(|_| "La captura no es un PNG válido.".to_owned())?;
        let info = reader.info();
        let (width, height) = (info.width, info.height);
        if width == 0 || height == 0 || width > MAX_IMAGE_DIMENSION || height > MAX_IMAGE_DIMENSION
        {
            return Err(
                "Las dimensiones de la captura están fuera del límite permitido.".to_owned(),
            );
        }
        if let (Some(expected_width), Some(expected_height)) = (entry.width, entry.height) {
            if width != expected_width || height != expected_height {
                return Err(
                    "Las dimensiones de la captura no coinciden con el catálogo del paquete."
                        .to_owned(),
                );
            }
        }

        let digest = sha256_hex(&bytes);
        if let Some(expected) = &entry.sha256 {
            if expected != &digest {
                return Err(
                    "La captura no supera la verificación de integridad SHA-256.".to_owned(),
                );
            }
        }
        let integrity = if entry.sha256.is_some() {
            "verified"
        } else {
            "unverified"
        };

        Ok(ReviewScreenshotView {
            data_url: format!("data:image/png;base64,{}", base64_encode(&bytes)),
            width,
            height,
            sha256: digest,
            integrity: integrity.to_owned(),
        })
    }

    /// Valida y guarda la revisión en `review.json` sin tocar los originales.
    pub(crate) fn save_review(&self, draft: &ReviewDraft) -> Result<ReviewDraft, String> {
        self.verify_session_unchanged()?;

        let normalized =
            validate_and_normalize_draft(draft.clone(), &self.session_id, &self.event_at_ms)?;
        let file = ReviewFile {
            review_version: REVIEW_VERSION.to_owned(),
            session_id: normalized.session_id.clone(),
            session_sha256: self.session_sha256.clone(),
            expected: normalized.expected.clone(),
            observed: normalized.observed.clone(),
            bug_markers: normalized
                .bug_markers
                .iter()
                .map(|marker| ReviewBugMarkerFile {
                    event_index: marker.event_index,
                    at_ms: marker.at_ms,
                    note: marker.note.clone(),
                })
                .collect(),
        };
        let mut serialized = serde_json::to_string_pretty(&file)
            .map_err(|_| "No se pudo preparar review.json para guardar la revisión.".to_owned())?;
        serialized.push('\n');
        write_review_atomic(&self.root, serialized.as_bytes())?;
        Ok(normalized)
    }
}

/// Abre y valida un paquete local ya elegido por el anfitrión.
pub(crate) fn open_bundle_at(input: &Path) -> Result<OpenedBundle, String> {
    let input_meta = fs::symlink_metadata(input)
        .map_err(|_| "No se pudo abrir la carpeta del paquete local.".to_owned())?;
    if is_reparse_or_symlink(&input_meta) {
        return Err(
            "La carpeta del paquete no puede ser un enlace simbólico o punto de reanálisis."
                .to_owned(),
        );
    }
    if !input_meta.is_dir() {
        return Err("El elemento elegido no es una carpeta de paquete TRACE.".to_owned());
    }
    let root = fs::canonicalize(input)
        .map_err(|_| "No se pudo resolver la carpeta del paquete local.".to_owned())?;
    let root_meta = fs::symlink_metadata(&root)
        .map_err(|_| "No se pudo inspeccionar la carpeta del paquete local.".to_owned())?;
    if is_reparse_or_symlink(&root_meta) || !root_meta.is_dir() {
        return Err("La carpeta del paquete no es un directorio local regular.".to_owned());
    }
    let bundle_name = root
        .file_name()
        .map(|name| name.to_string_lossy().into_owned())
        .filter(|name| !name.trim().is_empty())
        .unwrap_or_else(|| "Paquete local".to_owned());

    let (session_path, _) = resolve_regular_file(&root, SESSION_FILE_NAME, MAX_SESSION_JSON_BYTES)?;
    let session_bytes = read_capped(&session_path, MAX_SESSION_JSON_BYTES)?;
    let session_sha256 = sha256_hex(&session_bytes);
    let session_text = std::str::from_utf8(&session_bytes)
        .map_err(|_| "session.json no es texto UTF-8 válido.".to_owned())?;
    let session_value: serde_json::Value = serde_json::from_str(session_text)
        .map_err(|_| "session.json no es un JSON válido.".to_owned())?;
    let version = session_value
        .get("contract_version")
        .and_then(serde_json::Value::as_str)
        .unwrap_or_default();

    let (contract_version, session_id, screenshots, event_at_ms) = match version {
        "0.2" => {
            let parsed: InteractionSession = serde_json::from_value(session_value.clone())
                .map_err(|_| "session.json no cumple el contrato v0.2.".to_owned())?;
            parsed
                .validate()
                .map_err(|_| "session.json no cumple el contrato v0.2.".to_owned())?;
            let screenshots = parsed
                .screenshots
                .iter()
                .map(|screenshot| {
                    (
                        screenshot.id.as_str().to_owned(),
                        CatalogScreenshot {
                            path: screenshot.path.as_str().to_owned(),
                            sha256: screenshot
                                .sha256
                                .as_ref()
                                .map(|digest| digest.as_str().to_owned()),
                            width: screenshot.width,
                            height: screenshot.height,
                        },
                    )
                })
                .collect();
            let event_at_ms: Vec<u64> = parsed.events.iter().map(|event| event.at_ms).collect();
            (
                "0.2".to_owned(),
                parsed.session_id.as_str().to_owned(),
                screenshots,
                event_at_ms,
            )
        }
        "0.3" => {
            let parsed: UiaInteractionSession = serde_json::from_value(session_value.clone())
                .map_err(|_| "session.json no cumple el contrato v0.3.".to_owned())?;
            parsed
                .validate()
                .map_err(|_| "session.json no cumple el contrato v0.3.".to_owned())?;
            let screenshots = parsed
                .screenshots
                .iter()
                .map(|screenshot| {
                    (
                        screenshot.id.as_str().to_owned(),
                        CatalogScreenshot {
                            path: screenshot.path.as_str().to_owned(),
                            sha256: screenshot
                                .sha256
                                .as_ref()
                                .map(|digest| digest.as_str().to_owned()),
                            width: screenshot.width,
                            height: screenshot.height,
                        },
                    )
                })
                .collect();
            let event_at_ms: Vec<u64> = parsed.events.iter().map(|event| event.at_ms).collect();
            (
                "0.3".to_owned(),
                parsed.session_id.as_str().to_owned(),
                screenshots,
                event_at_ms,
            )
        }
        "0.1" => {
            return Err(
                "La captura puntual v0.1 no se puede abrir en la revisión. Selecciona un paquete de sesión manual v0.2 o v0.3."
                    .to_owned(),
            );
        }
        _ => {
            return Err(
                "session.json no declara un contrato admitido. Solo se admiten las versiones v0.2 y v0.3."
                    .to_owned(),
            );
        }
    };

    let initial_review =
        match read_optional_regular(&root, REVIEW_FILE_NAME, MAX_REVIEW_JSON_BYTES)? {
            Some(bytes) => {
                let text = std::str::from_utf8(&bytes)
                    .map_err(|_| "review.json no es texto UTF-8 válido.".to_owned())?;
                let file: ReviewFile = serde_json::from_str(text)
                    .map_err(|_| "review.json no tiene el formato esperado.".to_owned())?;
                if file.review_version != REVIEW_VERSION {
                    return Err("review.json usa una versión de revisión no admitida.".to_owned());
                }
                if file.session_id != session_id {
                    return Err(
                        "review.json pertenece a otra sesión y no se aplicará a este paquete."
                            .to_owned(),
                    );
                }
                if file.session_sha256 != session_sha256 {
                    return Err(
                        "review.json no coincide con la sesión original del paquete.".to_owned(),
                    );
                }
                if file.bug_markers.len() > MAX_REVIEW_MARKERS {
                    return Err(
                        "review.json contiene demasiadas marcas para esta sesión.".to_owned()
                    );
                }
                let draft = ReviewDraft {
                    session_id: file.session_id,
                    expected: file.expected,
                    observed: file.observed,
                    bug_markers: file
                        .bug_markers
                        .into_iter()
                        .map(|marker| ReviewBugMarkerDraft {
                            event_index: marker.event_index,
                            at_ms: marker.at_ms,
                            note: marker.note,
                        })
                        .collect(),
                };
                Some(validate_and_normalize_draft(
                    draft,
                    &session_id,
                    &event_at_ms,
                )?)
            }
            None => None,
        };

    Ok(OpenedBundle {
        root,
        bundle_name,
        contract_version,
        session_id,
        session_sha256,
        session_value,
        initial_review,
        screenshots,
        event_at_ms,
    })
}

fn validate_and_normalize_draft(
    draft: ReviewDraft,
    session_id: &str,
    event_at_ms: &[u64],
) -> Result<ReviewDraft, String> {
    if draft.session_id != session_id {
        return Err("La revisión no pertenece a la sesión abierta.".to_owned());
    }
    let expected = normalize_multiline_text(
        &draft.expected,
        MAX_LONG_TEXT_CHARS,
        "El resultado esperado",
    )?;
    let observed = normalize_multiline_text(
        &draft.observed,
        MAX_LONG_TEXT_CHARS,
        "El resultado observado",
    )?;

    if draft.bug_markers.len() > MAX_REVIEW_MARKERS {
        return Err("La revisión contiene demasiadas marcas de bug.".to_owned());
    }
    let mut seen = HashSet::with_capacity(draft.bug_markers.len());
    let mut markers = Vec::with_capacity(draft.bug_markers.len());
    for marker in draft.bug_markers {
        if !seen.insert(marker.event_index) {
            return Err(
                "La revisión contiene marcas de bug duplicadas para un mismo evento.".to_owned(),
            );
        }
        let expected_at_ms = event_at_ms.get(marker.event_index).ok_or_else(|| {
            "Una marca de bug referencia un evento que no existe en la sesión.".to_owned()
        })?;
        if marker.at_ms != *expected_at_ms {
            return Err(
                "Una marca de bug no coincide con el tiempo del evento de la sesión.".to_owned(),
            );
        }
        let note = normalize_note(&marker.note)?;
        markers.push(ReviewBugMarkerDraft {
            event_index: marker.event_index,
            at_ms: marker.at_ms,
            note,
        });
    }
    markers.sort_by_key(|marker| marker.event_index);

    Ok(ReviewDraft {
        session_id: session_id.to_owned(),
        expected,
        observed,
        bug_markers: markers,
    })
}

fn normalize_multiline_text(value: &str, max_chars: usize, label: &str) -> Result<String, String> {
    if value.chars().count() > max_chars {
        return Err(format!(
            "{label} supera el máximo de {max_chars} caracteres permitido."
        ));
    }
    for ch in value.chars() {
        if matches!(ch, '\n' | '\r' | '\t') {
            continue;
        }
        if ch.is_control() {
            return Err(format!(
                "{label} contiene un carácter de control no permitido."
            ));
        }
    }
    if value.trim().is_empty() {
        return Ok(String::new());
    }
    Ok(filter_text(value, max_chars))
}

fn normalize_note(value: &str) -> Result<String, String> {
    if value.chars().count() > REVIEW_BUG_NOTE_MAX_CHARS {
        return Err(format!(
            "Una nota de bug supera el máximo de {REVIEW_BUG_NOTE_MAX_CHARS} caracteres permitido."
        ));
    }
    if value.chars().any(char::is_control) {
        return Err("Una nota de bug contiene caracteres de control no permitidos.".to_owned());
    }
    let trimmed = value.trim();
    if trimmed.is_empty() {
        return Ok(String::new());
    }
    Ok(filter_text(trimmed, REVIEW_BUG_NOTE_MAX_CHARS))
}

fn write_review_atomic(root: &Path, bytes: &[u8]) -> Result<(), String> {
    let root_meta = fs::symlink_metadata(root)
        .map_err(|_| "La carpeta del paquete ya no está disponible.".to_owned())?;
    if is_reparse_or_symlink(&root_meta) || !root_meta.is_dir() {
        return Err("La carpeta del paquete no es un directorio local regular.".to_owned());
    }

    let target = root.join(REVIEW_FILE_NAME);
    match fs::symlink_metadata(&target) {
        Ok(meta) => {
            if is_reparse_or_symlink(&meta) || !meta.is_file() {
                return Err("review.json no es un archivo regular; no se sobrescribió.".to_owned());
            }
        }
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
        Err(_) => {
            return Err("No se pudo inspeccionar review.json antes de guardar.".to_owned());
        }
    }

    let pid = std::process::id();
    let mut temp_path: Option<PathBuf> = None;
    for attempt in 1..=64u32 {
        let candidate = root.join(format!("review.json.tmp-{pid}-{attempt}"));
        match fs::symlink_metadata(&candidate) {
            Ok(_) => continue,
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
            Err(_) => {
                return Err("No se pudo preparar el guardado seguro de la revisión.".to_owned());
            }
        }
        let write_result = (|| -> std::io::Result<()> {
            let mut file = fs::OpenOptions::new()
                .write(true)
                .create_new(true)
                .open(&candidate)?;
            std::io::Write::write_all(&mut file, bytes)?;
            file.sync_all()
        })();
        match write_result {
            Ok(()) => {
                temp_path = Some(candidate);
                break;
            }
            Err(_) => {
                let _ = fs::remove_file(&candidate);
                return Err(
                    "No se pudo escribir la revisión temporal. Comprueba los permisos y el espacio libre."
                        .to_owned(),
                );
            }
        }
    }
    let Some(temp_path) = temp_path else {
        return Err("No se encontró un nombre temporal libre para guardar la revisión.".to_owned());
    };
    if fs::rename(&temp_path, &target).is_err() {
        let _ = fs::remove_file(&temp_path);
        return Err(
            "No se pudo reemplazar review.json de forma segura. La revisión anterior se conserva."
                .to_owned(),
        );
    }
    Ok(())
}

pub(super) fn resolve_regular_file(
    root: &Path,
    relative: &str,
    max_bytes: usize,
) -> Result<(PathBuf, fs::Metadata), String> {
    ensure_safe_relative(relative)?;
    let mut current = root.to_path_buf();
    let segments: Vec<&str> = relative.split('/').collect();
    for (index, segment) in segments.iter().enumerate() {
        current.push(segment);
        let meta = fs::symlink_metadata(&current).map_err(|_| {
            "No se encontró el archivo requerido dentro del paquete local.".to_owned()
        })?;
        if is_reparse_or_symlink(&meta) {
            return Err(
                "El paquete contiene un enlace simbólico o punto de reanálisis no permitido."
                    .to_owned(),
            );
        }
        let is_last = index + 1 == segments.len();
        if is_last {
            if !meta.is_file() {
                return Err(
                    "El paquete contiene un elemento que no es un archivo regular.".to_owned(),
                );
            }
        } else if !meta.is_dir() {
            return Err("La ruta interna del paquete no es válida.".to_owned());
        }
    }
    let canonical = fs::canonicalize(&current)
        .map_err(|_| "No se pudo resolver un archivo del paquete local.".to_owned())?;
    if !canonical.starts_with(root) {
        return Err("La ruta del archivo queda fuera del paquete local.".to_owned());
    }
    let meta = fs::metadata(&canonical)
        .map_err(|_| "No se pudo inspeccionar un archivo del paquete local.".to_owned())?;
    if !meta.is_file() {
        return Err("El paquete contiene un elemento que no es un archivo regular.".to_owned());
    }
    if meta.len() > max_bytes as u64 {
        return Err("El archivo del paquete supera el límite de tamaño permitido.".to_owned());
    }
    Ok((canonical, meta))
}

fn read_optional_regular(
    root: &Path,
    relative: &str,
    max_bytes: usize,
) -> Result<Option<Vec<u8>>, String> {
    ensure_safe_relative(relative)?;
    let direct = root.join(relative);
    match fs::symlink_metadata(&direct) {
        Ok(meta) => {
            if is_reparse_or_symlink(&meta) {
                return Err(
                    "El paquete contiene un enlace simbólico o punto de reanálisis no permitido."
                        .to_owned(),
                );
            }
        }
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(_) => {
            return Err("No se pudo inspeccionar un archivo del paquete local.".to_owned());
        }
    }
    let (path, _) = resolve_regular_file(root, relative, max_bytes)?;
    let bytes = read_capped(&path, max_bytes)?;
    Ok(Some(bytes))
}

pub(super) fn read_capped(path: &Path, max_bytes: usize) -> Result<Vec<u8>, String> {
    let file = fs::File::open(path)
        .map_err(|_| "No se pudo leer un archivo del paquete local.".to_owned())?;
    let mut bytes = Vec::new();
    file.take((max_bytes as u64).saturating_add(1))
        .read_to_end(&mut bytes)
        .map_err(|_| "No se pudo leer un archivo del paquete local.".to_owned())?;
    if bytes.len() > max_bytes {
        return Err("El archivo del paquete supera el límite de tamaño permitido.".to_owned());
    }
    Ok(bytes)
}

pub(super) fn ensure_safe_relative(relative: &str) -> Result<(), String> {
    if relative.is_empty()
        || relative.len() > 240
        || relative.starts_with('/')
        || relative.ends_with('/')
        || relative.contains('\\')
        || relative.contains(':')
        || relative.contains('\0')
    {
        return Err("La ruta interna del paquete no es segura.".to_owned());
    }
    for segment in relative.split('/') {
        if segment.is_empty()
            || segment == "."
            || segment == ".."
            || segment.starts_with('.')
            || segment.ends_with('.')
            || segment.len() > 80
        {
            return Err("La ruta interna del paquete no es segura.".to_owned());
        }
        if !segment
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'.' | b'_' | b'-'))
        {
            return Err("La ruta interna del paquete no es segura.".to_owned());
        }
    }
    Ok(())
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

pub(super) fn base64_encode(input: &[u8]) -> String {
    const TABLE: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut output = String::with_capacity(input.len().div_ceil(3) * 4);
    for chunk in input.chunks(3) {
        let first = chunk[0];
        let second = chunk.get(1).copied().unwrap_or(0);
        let third = chunk.get(2).copied().unwrap_or(0);
        output.push(TABLE[(first >> 2) as usize] as char);
        output.push(TABLE[(((first & 0b0000_0011) << 4) | (second >> 4)) as usize] as char);
        if chunk.len() > 1 {
            output.push(TABLE[(((second & 0b0000_1111) << 2) | (third >> 6)) as usize] as char);
        } else {
            output.push('=');
        }
        if chunk.len() > 2 {
            output.push(TABLE[(third & 0b0011_1111) as usize] as char);
        } else {
            output.push('=');
        }
    }
    output
}
