//! Lógica pura de la captura retroactiva: configuración, atajo global,
//! mensajes estáticos y exportación voluntaria compatible con la revisión.

use std::fs;
use std::path::Path;

use serde::Serialize;
use trace_evidence::interaction::InteractionEventKind;
use trace_evidence::uia::UiaEventKind;
use trace_replay_buffer::limits::{
    DEFAULT_MAX_SCREENSHOTS, DEFAULT_MAX_SCREENSHOT_BYTES, MAX_POST_CONTEXT_MS, MAX_SCREENSHOTS,
    MAX_TOTAL_BYTES, MIN_CAPTURE_EVENTS, MIN_DURATION_MS,
};
use trace_replay_buffer::{ReplayConfig, ReplayError, ReplaySnapshot, SnapshotEvidence};

use crate::capture;

pub(crate) const DEFAULT_RETENTION_SECONDS: u64 = 120;
pub(crate) const DEFAULT_MAX_TOTAL_MB: u64 = 64;
pub(crate) const DEFAULT_POST_CONTEXT_MS: u64 = 3_000;
pub(crate) const DEFAULT_HOTKEY: &str = "Ctrl+Alt+B";
pub(crate) const DEFAULT_MARK_LABEL: &str = "Bug marcado";
pub(crate) const CLOSE_RECOVERY_LABEL: &str = "Cierre detectado";
pub(crate) const CLOSE_RECOVERY_NOTICE: &str = "Cierre detectado: se conservó en memoria una instantánea acotada del historial sin marcar. Puedes guardarla o descartarla explícitamente; no se escribió nada automáticamente.";
pub(crate) const CLOSE_RECOVERY_EMPTY_NOTICE: &str =
    "Cierre detectado sin evidencia retenida; no se creó ninguna instantánea.";
pub(crate) const CLOSE_RECOVERY_FAILED_NOTICE: &str =
    "Cierre detectado: no se pudo conservar una instantánea válida del historial sin marcar; se descartó.";
pub(crate) const HOTKEY_MOD_ALT: u32 = 0x0001;
pub(crate) const HOTKEY_MOD_CONTROL: u32 = 0x0002;
pub(crate) const HOTKEY_MOD_SHIFT: u32 = 0x0004;
pub(crate) const HOTKEY_MOD_WIN: u32 = 0x0008;

/// Configuración validada de la sesión retroactiva.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct ReplayConfigInput {
    pub retention_seconds: Option<u64>,
    pub max_total_mb: Option<u64>,
    pub max_screenshots: Option<usize>,
}

/// Construye una configuración estricta para `trace-replay-buffer`.
///
/// La retención por defecto es de 120 s y los límites de memoria son reales:
/// el presupuesto total de PNG, el máximo por captura y el número de capturas
/// se aplican sobre la unión del anillo y la instantánea pendiente.
pub(crate) fn build_replay_config(input: ReplayConfigInput) -> Result<ReplayConfig, String> {
    let retention_seconds = input.retention_seconds.unwrap_or(DEFAULT_RETENTION_SECONDS);
    if !(1..=600).contains(&retention_seconds) {
        return Err("La retención debe estar entre 1 y 600 segundos.".to_owned());
    }
    let max_total_mb = input.max_total_mb.unwrap_or(DEFAULT_MAX_TOTAL_MB);
    if !(1..=256).contains(&max_total_mb) {
        return Err("El límite de memoria debe estar entre 1 y 256 MiB.".to_owned());
    }
    let max_bytes = usize::try_from(max_total_mb)
        .ok()
        .and_then(|mb| mb.checked_mul(1024 * 1024))
        .filter(|bytes| *bytes > 0 && *bytes <= MAX_TOTAL_BYTES)
        .ok_or_else(|| "El límite de memoria está fuera de rango.".to_owned())?;
    let max_screenshots = input.max_screenshots.unwrap_or(DEFAULT_MAX_SCREENSHOTS);
    if max_screenshots == 0 || max_screenshots > MAX_SCREENSHOTS {
        return Err(format!(
            "El máximo de capturas debe estar entre 1 y {MAX_SCREENSHOTS}."
        ));
    }
    let max_screenshot_bytes = DEFAULT_MAX_SCREENSHOT_BYTES.min(max_bytes);
    let config = ReplayConfig {
        duration_ms: retention_seconds.saturating_mul(1_000),
        max_bytes,
        max_screenshot_bytes,
        max_screenshots,
        max_events: trace_replay_buffer::limits::DEFAULT_MAX_EVENTS.max(MIN_CAPTURE_EVENTS),
        max_post_context_ms: MAX_POST_CONTEXT_MS,
    };
    if config.duration_ms < MIN_DURATION_MS {
        return Err("La retención no es válida.".to_owned());
    }
    config
        .validate()
        .map_err(|_| "La configuración de retención no es válida.".to_owned())?;
    Ok(config)
}

/// Valida la etiqueta y el contexto posterior configurables.
pub(crate) fn validate_mark_options(
    label: &str,
    post_context_ms: u64,
) -> Result<(String, u64), String> {
    let normalized = label.trim();
    if normalized.is_empty() {
        return Err("La etiqueta del marcador no puede estar vacía.".to_owned());
    }
    if normalized.chars().count() > 120 {
        return Err("La etiqueta del marcador es demasiado larga.".to_owned());
    }
    if post_context_ms > MAX_POST_CONTEXT_MS {
        return Err(format!(
            "El contexto posterior debe estar entre 0 y {MAX_POST_CONTEXT_MS} ms."
        ));
    }
    Ok((normalized.to_owned(), post_context_ms))
}

/// Atajo global validado, listo para `RegisterHotKey`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct HotkeySpec {
    pub modifiers: u32,
    pub virtual_key: u32,
    pub canonical: String,
}

/// Analiza un atajo con modificadores y una única tecla.
///
/// No se admiten cadenas vacías, teclas sueltas sin modificador, modificadores
/// duplicados ni combinaciones con más de una tecla. Así el usuario no puede
/// registrar por error una tecla que interfiera con otras aplicaciones.
pub(crate) fn parse_hotkey(raw: &str) -> Result<HotkeySpec, String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Err("El atajo no puede estar vacío.".to_owned());
    }
    let mut modifiers = 0u32;
    let mut key: Option<(u32, String)> = None;
    let mut seen_mods = [false; 4];

    for token in trimmed.split('+') {
        let part = token.trim();
        if part.is_empty() {
            return Err("El atajo contiene un separador vacío.".to_owned());
        }
        let lower = part.to_ascii_lowercase();
        let modifier_index = match lower.as_str() {
            "ctrl" | "control" => Some((0usize, HOTKEY_MOD_CONTROL, "Ctrl")),
            "alt" => Some((1usize, HOTKEY_MOD_ALT, "Alt")),
            "shift" => Some((2usize, HOTKEY_MOD_SHIFT, "Shift")),
            "win" | "windows" | "meta" => Some((3usize, HOTKEY_MOD_WIN, "Win")),
            _ => None,
        };
        if let Some((index, bit, _)) = modifier_index {
            if seen_mods[index] {
                return Err("El atajo repite un modificador.".to_owned());
            }
            seen_mods[index] = true;
            modifiers |= bit;
            continue;
        }
        if key.is_some() {
            return Err("El atajo debe incluir una sola tecla principal.".to_owned());
        }
        let (virtual_key, canonical) = parse_hotkey_key(part)?;
        key = Some((virtual_key, canonical));
    }

    if modifiers == 0 {
        return Err("El atajo debe incluir Ctrl, Alt, Shift o Win.".to_owned());
    }
    let Some((virtual_key, key_name)) = key else {
        return Err("El atajo debe incluir una tecla principal.".to_owned());
    };
    let mut canonical_parts = Vec::with_capacity(5);
    if modifiers & HOTKEY_MOD_CONTROL != 0 {
        canonical_parts.push("Ctrl");
    }
    if modifiers & HOTKEY_MOD_ALT != 0 {
        canonical_parts.push("Alt");
    }
    if modifiers & HOTKEY_MOD_SHIFT != 0 {
        canonical_parts.push("Shift");
    }
    if modifiers & HOTKEY_MOD_WIN != 0 {
        canonical_parts.push("Win");
    }
    canonical_parts.push(&key_name);
    Ok(HotkeySpec {
        modifiers,
        virtual_key,
        canonical: canonical_parts.join("+"),
    })
}

fn parse_hotkey_key(part: &str) -> Result<(u32, String), String> {
    let upper = part.to_ascii_uppercase();
    if upper.len() == 1 {
        let byte = upper.as_bytes()[0];
        if byte.is_ascii_uppercase() || byte.is_ascii_digit() {
            return Ok((u32::from(byte), upper));
        }
    }
    if let Some(number) = upper.strip_prefix('F') {
        if let Ok(index) = number.parse::<u32>() {
            if (1..=24).contains(&index) && number == index.to_string() {
                return Ok((0x70 + index - 1, format!("F{index}")));
            }
        }
    }
    let named = match upper.as_str() {
        "SPACE" | "ESPACIO" => Some((0x20, "Space")),
        "INSERT" | "INS" => Some((0x2D, "Insert")),
        "DELETE" | "DEL" => Some((0x2E, "Delete")),
        "HOME" | "INICIO" => Some((0x24, "Home")),
        "END" | "FIN" => Some((0x23, "End")),
        "PAGEUP" | "PGUP" | "REPAG" => Some((0x21, "PageUp")),
        "PAGEDOWN" | "PGDN" | "AVPAG" => Some((0x22, "PageDown")),
        "PRINTSCREEN" | "PRTSC" | "IMPRPANT" => Some((0x2C, "PrintScreen")),
        "PAUSE" | "PAUSA" => Some((0x13, "Pause")),
        _ => None,
    };
    named
        .map(|(vk, name)| (vk, name.to_owned()))
        .ok_or_else(|| {
            format!(
                "La tecla «{}» no es compatible con el atajo global.",
                part.trim()
            )
        })
}

/// Mensaje estable para la interfaz sin exponer contenido de entradas.
pub(crate) fn replay_error_message(error: &ReplayError) -> String {
    match error {
        ReplayError::InvalidConfig { .. } => {
            "La configuración de retención o memoria no es válida.".to_owned()
        }
        ReplayError::AlreadyEnabled => "La captura retroactiva ya está activa.".to_owned(),
        ReplayError::NotEnabled => "La captura retroactiva no está activa.".to_owned(),
        ReplayError::Paused => "La captura retroactiva está en pausa.".to_owned(),
        ReplayError::MarkerAlreadyPending => {
            "Ya hay un bug marcado pendiente de guardar o descartar.".to_owned()
        }
        ReplayError::NoPendingMarker => {
            "No hay ninguna instantánea pendiente de guardar.".to_owned()
        }
        ReplayError::InvalidState { .. } => {
            "La operación no es válida en el estado actual de la captura retroactiva.".to_owned()
        }
        ReplayError::ClockRegressed { .. } => {
            "El reloj monotónico retrocedió; no se modificó la retención.".to_owned()
        }
        ReplayError::InvalidMarker { .. } => "La etiqueta del marcador no es válida.".to_owned(),
        ReplayError::InvalidPostContext { .. } => {
            "El contexto posterior supera el máximo configurado.".to_owned()
        }
        ReplayError::InvalidTarget { .. } => {
            "La ventana seleccionada no tiene metadatos válidos para la captura.".to_owned()
        }
        ReplayError::InvalidPng => {
            "La captura de la ventana no produjo un PNG válido; se omitió.".to_owned()
        }
        ReplayError::ScreenshotTooLarge { .. } => {
            "La captura supera el tamaño máximo configurado; se omitió.".to_owned()
        }
        ReplayError::InvalidClick { .. } => {
            "El clic no pertenece al objetivo o quedó fuera de sus límites.".to_owned()
        }
        ReplayError::CapacityExceeded { .. } => {
            "Se alcanzó el límite de memoria o de elementos de la retención.".to_owned()
        }
        ReplayError::Evidence(_) | ReplayError::InvalidSnapshot { .. } => {
            "La instantánea no cumple el contrato de evidencia v0.2/v0.3.".to_owned()
        }
        ReplayError::Serialization => "No se pudo serializar la instantánea.".to_owned(),
        _ => "No se pudo completar la operación de captura retroactiva.".to_owned(),
    }
}

/// Resultado de una exportación voluntaria ya escrita en disco.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ReplayExportResult {
    pub bundle_directory: String,
    pub session_id: String,
    pub snapshot_id: String,
    pub contract_version: String,
    pub session_json_path: String,
    pub session_markdown_path: String,
    pub screenshot_count: usize,
    pub click_count: usize,
    pub event_count: usize,
    pub marked_at_ms: u64,
    pub ended_at_ms: u64,
    pub post_context_requested_ms: u64,
    pub post_context_captured_ms: u64,
    pub captured_at: String,
}

/// Escribe un bundle de revisión nuevo (`session.json`, `session.md` y PNG)
/// a partir de una instantánea ya validada. Nunca sobrescribe carpetas.
pub(crate) fn write_replay_bundle(
    destination: &Path,
    snapshot: &ReplaySnapshot,
) -> Result<ReplayExportResult, String> {
    let evidence_json = snapshot.evidence_json().map_err(|_| {
        "La instantánea no cumple el contrato de evidencia; no se guardó nada.".to_owned()
    })?;
    let evidence_markdown = snapshot.evidence_markdown().map_err(|_| {
        "La instantánea no se pudo exportar como Markdown; no se guardó nada.".to_owned()
    })?;
    let stamp = capture::stamp_from_timestamp(&snapshot.captured_at)
        .map_err(|_| "No se pudo generar un nombre de bundle para la instantánea.".to_owned())?;
    let (bundle_dir, _bundle_name, mut partial) = capture::reserve_bundle_dir(destination, &stamp)?;

    let write_result = (|| -> Result<ReplayExportResult, String> {
        let screenshots_dir = bundle_dir.join("screenshots");
        fs::create_dir(&screenshots_dir).map_err(|_| bundle_write_failure())?;
        let mut screenshot_paths = Vec::with_capacity(snapshot.screenshots.len());
        for image in &snapshot.screenshots {
            let relative = image.path.as_str();
            let relative_inside = relative.strip_prefix("screenshots/").unwrap_or(relative);
            let target = screenshots_dir.join(relative_inside);
            capture::write_new_file(&target, &image.png).map_err(|_| bundle_write_failure())?;
            screenshot_paths.push(capture::path_to_string(&target));
        }
        let session_json_path = bundle_dir.join("session.json");
        let session_markdown_path = bundle_dir.join("session.md");
        capture::write_new_file(&session_json_path, evidence_json.as_bytes())
            .map_err(|_| bundle_write_failure())?;
        capture::write_new_file(&session_markdown_path, evidence_markdown.as_bytes())
            .map_err(|_| bundle_write_failure())?;

        let click_count = count_clicks(snapshot);
        let event_count = match &snapshot.evidence {
            SnapshotEvidence::V0_2(session) => session.events.len(),
            SnapshotEvidence::V0_3(session) => session.events.len(),
        };
        Ok(ReplayExportResult {
            bundle_directory: capture::path_to_string(&bundle_dir),
            session_id: snapshot.session_id.as_str().to_owned(),
            snapshot_id: snapshot.snapshot_id.as_str().to_owned(),
            contract_version: snapshot.contract_version().to_owned(),
            session_json_path: capture::path_to_string(&session_json_path),
            session_markdown_path: capture::path_to_string(&session_markdown_path),
            screenshot_count: snapshot.screenshots.len(),
            click_count,
            event_count,
            marked_at_ms: snapshot.range.marked_at_ms,
            ended_at_ms: snapshot.range.ended_at_ms,
            post_context_requested_ms: snapshot.marker.post_context_requested_ms,
            post_context_captured_ms: snapshot.marker.post_context_captured_ms,
            captured_at: snapshot.captured_at.as_str().to_owned(),
        })
    })();

    match write_result {
        Ok(result) => {
            partial.disarm();
            Ok(result)
        }
        Err(message) => Err(capture::abort_and_cleanup(&mut partial, message)),
    }
}

fn bundle_write_failure() -> String {
    "No se pudieron escribir los archivos de la instantánea. Comprueba los permisos y el espacio libre."
        .to_owned()
}

fn count_clicks(snapshot: &ReplaySnapshot) -> usize {
    match &snapshot.evidence {
        SnapshotEvidence::V0_2(session) => session
            .events
            .iter()
            .filter(|event| matches!(event.event, InteractionEventKind::Click(_)))
            .count(),
        SnapshotEvidence::V0_3(session) => session
            .events
            .iter()
            .filter(|event| matches!(event.event, UiaEventKind::Click(_)))
            .count(),
    }
}
