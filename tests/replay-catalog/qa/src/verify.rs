//! Verificador offline de artefactos reales de captura retroactiva y catalogo.
//!
//! Usa los validadores reales de `trace-evidence`/`trace-incident` para la
//! sesion, valida los PNG y su SHA-256, comprueba la coherencia retroactiva y
//! audita en solo lectura la base SQLite persistida por `trace-catalog`.

use std::collections::{BTreeSet, HashMap, HashSet};
use std::fs;
use std::io::Cursor;
use std::path::{Path, PathBuf};

use rusqlite::{Connection, OpenFlags};
use serde_json::Value;
use sha2::{Digest, Sha256};
use trace_catalog::SCHEMA_VERSION;
use trace_evidence::uia::UiaEventKind;
use trace_evidence::{
    export_interaction_json, export_interaction_markdown, export_uia_json, export_uia_markdown,
    Timestamp, MAX_EVENTS, MAX_SCREENSHOTS,
};
use trace_incident::{IncidentSession, MAX_SESSION_JSON_BYTES};
use trace_replay_buffer::limits::{
    MAX_DECODED_PNG_BYTES, MAX_SCREENSHOT_BYTES as REPLAY_MAX_SCREENSHOT_BYTES,
    MAX_TOTAL_BYTES as REPLAY_MAX_TOTAL_BYTES,
};

use crate::fixture::{SYNTHETIC_EXECUTABLE, SYNTHETIC_WINDOW_TITLE};

#[derive(Debug, Clone)]
pub(crate) struct VerifyOptions {
    pub bundle: PathBuf,
    pub database: PathBuf,
    pub project_name: String,
    pub require_contract: Option<String>,
    pub require_synthetic_flow: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum VerifyStatus {
    Pass,
    Fail,
    Inconclusive,
}

#[derive(Debug, Clone)]
pub(crate) struct Verification {
    pub status: VerifyStatus,
    pub passed: usize,
    pub failed: usize,
    pub lines: Vec<String>,
}

struct Checks {
    passed: usize,
    failed: usize,
    lines: Vec<String>,
}

impl Checks {
    fn new() -> Self {
        Self {
            passed: 0,
            failed: 0,
            lines: Vec::new(),
        }
    }

    fn add(&mut self, ok: bool, name: &str, detail: impl AsRef<str>) {
        if ok {
            self.passed += 1;
            self.lines.push(format!("[PASS] {name}"));
        } else {
            self.failed += 1;
            let detail = detail.as_ref();
            if detail.is_empty() {
                self.lines.push(format!("[FAIL] {name}"));
            } else {
                self.lines.push(format!("[FAIL] {name} :: {detail}"));
            }
        }
    }

    fn finish(self) -> Verification {
        Verification {
            status: if self.failed == 0 {
                VerifyStatus::Pass
            } else {
                VerifyStatus::Fail
            },
            passed: self.passed,
            failed: self.failed,
            lines: self.lines,
        }
    }
}

fn inconclusive(message: impl Into<String>) -> Verification {
    Verification {
        status: VerifyStatus::Inconclusive,
        passed: 0,
        failed: 0,
        lines: vec![format!("[INCONCLUSO] {}", message.into())],
    }
}

fn sha256_hex(bytes: &[u8]) -> String {
    use std::fmt::Write as _;
    let digest = Sha256::digest(bytes);
    let mut output = String::with_capacity(64);
    for byte in digest {
        let _ = write!(output, "{byte:02x}");
    }
    output
}

fn is_reparse_or_symlink(metadata: &fs::Metadata) -> bool {
    if metadata.file_type().is_symlink() {
        return true;
    }
    #[cfg(target_os = "windows")]
    {
        use std::os::windows::fs::MetadataExt;
        if metadata.file_attributes() & 0x400 != 0 {
            return true;
        }
    }
    false
}

fn safe_regular_file(path: &Path) -> Result<Vec<u8>, String> {
    let metadata = fs::symlink_metadata(path)
        .map_err(|error| format!("no existe o no se puede leer: {error}"))?;
    if is_reparse_or_symlink(&metadata) {
        return Err("es enlace simbolico o punto de reanalisis".to_owned());
    }
    if !metadata.is_file() {
        return Err("no es archivo regular".to_owned());
    }
    fs::read(path).map_err(|error| format!("lectura fallida: {error}"))
}

fn valid_shot_id(id: &str) -> bool {
    let Some(suffix) = id.strip_prefix("shot-") else {
        return false;
    };
    suffix.len() == 6 && suffix.bytes().all(|byte| byte.is_ascii_digit())
}

fn decode_png(bytes: &[u8]) -> Result<(u32, u32), String> {
    if bytes.is_empty() {
        return Err("PNG vacio".to_owned());
    }
    let decoder = png::Decoder::new_with_limits(
        Cursor::new(bytes),
        png::Limits {
            bytes: MAX_DECODED_PNG_BYTES,
        },
    );
    let mut reader = decoder
        .read_info()
        .map_err(|error| format!("cabecera PNG invalida: {error}"))?;
    let (width, height) = {
        let info = reader.info();
        (info.width, info.height)
    };
    if width == 0
        || height == 0
        || width > trace_evidence::MAX_IMAGE_DIMENSION
        || height > trace_evidence::MAX_IMAGE_DIMENSION
    {
        return Err(format!("dimensiones PNG fuera de rango: {width}x{height}"));
    }
    let buffer_size = reader
        .output_buffer_size()
        .ok_or_else(|| "tamano de salida PNG desconocido".to_owned())?;
    if buffer_size > MAX_DECODED_PNG_BYTES {
        return Err("PNG excede el limite de decodificacion".to_owned());
    }
    let mut buffer = vec![0u8; buffer_size];
    let frame = reader
        .next_frame(&mut buffer)
        .map_err(|error| format!("PNG corrupto o truncado: {error}"))?;
    if frame.width != width || frame.height != height {
        return Err("dimensiones de frame PNG incoherentes".to_owned());
    }
    Ok((width, height))
}

fn stamp_from_timestamp(timestamp: &str) -> Option<String> {
    let bytes = timestamp.as_bytes();
    if bytes.len() < 19 || !bytes[..19].is_ascii() {
        return None;
    }
    let digits = |start: usize, end: usize| {
        bytes[start..end]
            .iter()
            .map(|byte| char::from(*byte))
            .collect::<String>()
    };
    Some(format!(
        "{}{}{}-{}{}{}",
        digits(0, 4),
        digits(5, 7),
        digits(8, 10),
        digits(11, 13),
        digits(14, 16),
        digits(17, 19)
    ))
}

fn valid_bundle_folder(name: &str, stamp: &str) -> bool {
    let base = format!("TRACE-{stamp}");
    if name == base {
        return true;
    }
    name.strip_prefix(&format!("{base}-"))
        .is_some_and(|suffix| {
            !suffix.is_empty() && suffix.bytes().all(|byte| byte.is_ascii_digit())
        })
}

fn check_bundle_folder(checks: &mut Checks, bundle: &Path, captured_at: &str) {
    let Some(stamp) = stamp_from_timestamp(captured_at) else {
        checks.add(
            false,
            "bundle nombrado TRACE-<captured_at>",
            "captured_at invalido",
        );
        return;
    };
    let Some(name) = bundle.file_name().and_then(|value| value.to_str()) else {
        checks.add(
            false,
            "bundle nombrado TRACE-<captured_at>",
            "sin nombre de carpeta",
        );
        return;
    };
    checks.add(
        valid_bundle_folder(name, &stamp),
        "bundle nombrado TRACE-<captured_at>",
        format!("esperado TRACE-{stamp} o TRACE-{stamp}-N; recibido {name}"),
    );
}

fn check_bundle_structure(checks: &mut Checks, root: &Path) -> (Option<Vec<u8>>, Option<Vec<u8>>) {
    let metadata = match fs::symlink_metadata(root) {
        Ok(metadata) => metadata,
        Err(error) => {
            checks.add(
                false,
                "bundle existe y es carpeta regular",
                error.to_string(),
            );
            return (None, None);
        }
    };
    let regular_dir = !is_reparse_or_symlink(&metadata) && metadata.is_dir();
    checks.add(
        regular_dir,
        "bundle existe y es carpeta regular",
        "es enlace, punto de reanalisis o no es directorio",
    );
    if !regular_dir {
        return (None, None);
    }

    let entries = match fs::read_dir(root) {
        Ok(entries) => entries,
        Err(error) => {
            checks.add(false, "inventario raiz del bundle", error.to_string());
            return (None, None);
        }
    };
    let mut names = BTreeSet::new();
    let mut entries_ok = true;
    for entry in entries {
        match entry {
            Ok(entry) => {
                names.insert(entry.file_name().to_string_lossy().into_owned());
            }
            Err(error) => {
                entries_ok = false;
                checks.add(false, "inventario raiz del bundle", error.to_string());
            }
        }
    }
    if entries_ok {
        let expected: BTreeSet<String> = ["screenshots", "session.json", "session.md"]
            .into_iter()
            .map(str::to_owned)
            .collect();
        checks.add(
            names == expected,
            "inventario raiz del bundle exacto",
            format!(
                "esperado {:?}; recibido {:?}",
                expected.into_iter().collect::<Vec<_>>(),
                names.into_iter().collect::<Vec<_>>()
            ),
        );
    }

    let session_json_path = root.join("session.json");
    let session_md_path = root.join("session.md");
    let screenshots_dir = root.join("screenshots");
    let md_meta = fs::symlink_metadata(&screenshots_dir);
    let screenshots_ok = md_meta
        .as_ref()
        .is_ok_and(|meta| !is_reparse_or_symlink(meta) && meta.is_dir());
    checks.add(
        screenshots_ok,
        "carpeta screenshots regular presente",
        "no existe o es enlace/no regular",
    );

    let session_bytes = match safe_regular_file(&session_json_path) {
        Ok(bytes) => {
            checks.add(
                bytes.len() <= MAX_SESSION_JSON_BYTES,
                "session.json regular y acotado",
                format!("{} bytes; maximo {}", bytes.len(), MAX_SESSION_JSON_BYTES),
            );
            Some(bytes)
        }
        Err(detail) => {
            checks.add(false, "session.json regular y acotado", detail);
            None
        }
    };
    let markdown_bytes = match safe_regular_file(&session_md_path) {
        Ok(bytes) => {
            checks.add(true, "session.md regular y legible", "");
            Some(bytes)
        }
        Err(detail) => {
            checks.add(false, "session.md regular y legible", detail);
            None
        }
    };
    (session_bytes, markdown_bytes)
}

fn check_canonical_exports(
    checks: &mut Checks,
    session: &IncidentSession,
    session_bytes: &[u8],
    markdown_bytes: Option<&[u8]>,
) {
    let (json, markdown) = match session {
        IncidentSession::V0_2(parsed) => (
            export_interaction_json(parsed).map_err(|error| format!("{error:?}")),
            export_interaction_markdown(parsed).map_err(|error| format!("{error:?}")),
        ),
        IncidentSession::V0_3(parsed) => (
            export_uia_json(parsed).map_err(|error| format!("{error:?}")),
            export_uia_markdown(parsed).map_err(|error| format!("{error:?}")),
        ),
    };
    match json {
        Ok(canonical_json) => checks.add(
            session_bytes == canonical_json.as_bytes(),
            "session.json coincide con exportacion canonica",
            "el archivo difiere del JSON canonico del contrato",
        ),
        Err(code) => checks.add(
            false,
            "session.json coincide con exportacion canonica",
            format!("exportador rechazo la sesion: {code}"),
        ),
    }
    match markdown {
        Ok(canonical_md) => {
            if let Some(actual) = markdown_bytes {
                checks.add(
                    actual == canonical_md.as_bytes(),
                    "session.md coincide con exportacion canonica",
                    "el Markdown difiere del exportador real",
                );
            }
        }
        Err(code) => checks.add(
            false,
            "session.md coincide con exportacion canonica",
            format!("exportador rechazo la sesion: {code}"),
        ),
    }
}

fn replay_timeline_info(checks: &mut Checks, session: &IncidentSession, session_value: &Value) {
    let events = session_value
        .get("events")
        .and_then(Value::as_array)
        .cloned()
        .unwrap_or_default();
    let mut marker_kinds: Vec<String> = Vec::new();
    let mut anomaly_labels: Vec<String> = Vec::new();
    let mut marker_positions: Vec<(String, usize, u64)> = Vec::new();
    let mut screenshot_event_ids: HashMap<String, u64> = HashMap::new();
    let mut duplicate_screenshot_events = Vec::new();

    for (index, item) in events.iter().enumerate() {
        let at_ms = item.get("at_ms").and_then(Value::as_u64).unwrap_or(0);
        let Some(event) = item.get("event").and_then(Value::as_object) else {
            continue;
        };
        let event_type = event.get("type").and_then(Value::as_str).unwrap_or("");
        match event_type {
            "marker" => {
                let kind = event
                    .get("kind")
                    .and_then(Value::as_str)
                    .unwrap_or("")
                    .to_owned();
                let label = event
                    .get("label")
                    .and_then(Value::as_str)
                    .unwrap_or("")
                    .to_owned();
                if kind == "anomaly" {
                    anomaly_labels.push(label);
                }
                marker_kinds.push(kind.clone());
                marker_positions.push((kind, index, at_ms));
            }
            "screenshot" => {
                if let Some(id) = event.get("screenshot_id").and_then(Value::as_str) {
                    if screenshot_event_ids.insert(id.to_owned(), at_ms).is_some() {
                        duplicate_screenshot_events.push(id.to_owned());
                    }
                }
            }
            _ => {}
        }
    }

    let first_is_start = events
        .first()
        .and_then(|item| item.get("at_ms"))
        .and_then(Value::as_u64)
        == Some(0)
        && marker_positions
            .iter()
            .find(|(_, index, _)| *index == 0)
            .is_some_and(|(kind, _, _)| kind == "start");
    let last_index = events.len().saturating_sub(1);
    let last_is_end = !events.is_empty()
        && marker_positions
            .iter()
            .find(|(_, index, _)| *index == last_index)
            .is_some_and(|(kind, _, _)| kind == "end");
    checks.add(
        first_is_start && last_is_end,
        "linea temporal retroactiva empieza en start(0) y termina en end",
        format!("marcadores={marker_kinds:?}"),
    );
    checks.add(
        marker_kinds == ["start", "anomaly", "end"],
        "marcadores retroactivos exactos start/anomaly/end",
        format!("recibidos={marker_kinds:?}"),
    );
    checks.add(
        anomaly_labels.len() == 1 && !anomaly_labels[0].trim().is_empty(),
        "marcador anomaly unico con etiqueta no vacia",
        format!("anomalias={anomaly_labels:?}"),
    );
    let anomaly_at = marker_positions
        .iter()
        .find(|(kind, _, _)| kind == "anomaly")
        .map(|(_, _, at)| *at);
    let end_at = marker_positions
        .iter()
        .find(|(kind, _, _)| kind == "end")
        .map(|(_, _, at)| *at);
    checks.add(
        anomaly_at.is_some() && end_at.is_some() && anomaly_at <= end_at,
        "anomaly no posterior al fin del rango",
        format!("anomaly_at={anomaly_at:?} end_at={end_at:?}"),
    );

    let catalog_ids: BTreeSet<&str> = session
        .screenshots()
        .iter()
        .map(|shot| shot.id.as_str())
        .collect();
    let event_ids: BTreeSet<&str> = screenshot_event_ids.keys().map(String::as_str).collect();
    let missing_events: Vec<&str> = catalog_ids.difference(&event_ids).copied().collect();
    let extra_events: Vec<&str> = event_ids.difference(&catalog_ids).copied().collect();
    checks.add(
        duplicate_screenshot_events.is_empty()
            && missing_events.is_empty()
            && extra_events.is_empty(),
        "cada captura del catalogo tiene un unico evento screenshot",
        format!(
            "duplicados={duplicate_screenshot_events:?} sin_evento={missing_events:?} sobrantes={extra_events:?}"
        ),
    );
}

fn check_catalog_shape(checks: &mut Checks, session: &IncidentSession) {
    let shots = session.screenshots();
    checks.add(
        shots.len() <= MAX_SCREENSHOTS,
        "cantidad de capturas dentro del contrato",
        format!("{} capturas; maximo {MAX_SCREENSHOTS}", shots.len()),
    );
    checks.add(
        session.event_count() <= MAX_EVENTS,
        "cantidad de eventos dentro del contrato",
        format!("{} eventos; maximo {MAX_EVENTS}", session.event_count()),
    );

    let mut ids = HashSet::new();
    let mut paths = HashSet::new();
    let mut shape_errors = Vec::new();
    for shot in shots {
        let id = shot.id.as_str();
        let path = shot.path.as_str();
        if !valid_shot_id(id) {
            shape_errors.push(format!("id fuera de shot-NNNNNN: {id}"));
        }
        if path != format!("screenshots/{id}.png") {
            shape_errors.push(format!("ruta no coincide con id: {id} -> {path}"));
        }
        if !ids.insert(id.to_owned()) || !paths.insert(path.to_owned()) {
            shape_errors.push(format!("id o ruta duplicados: {id}"));
        }
        if shot.width.is_none() || shot.height.is_none() || shot.sha256.is_none() {
            shape_errors.push(format!("captura sin width/height/sha256: {id}"));
        }
        if let Some(caption) = &shot.caption {
            if caption.trim().is_empty() {
                shape_errors.push(format!("caption vacia: {id}"));
            }
        }
    }
    checks.add(
        shape_errors.is_empty(),
        "catalogo de capturas usa id/ruta shot-NNNNNN y metadatos completos",
        shape_errors.join("; "),
    );
}

fn check_capture_files(root: &Path, session: &IncidentSession) -> Result<(), String> {
    let screenshots_dir = root.join("screenshots");
    let dir_meta =
        fs::symlink_metadata(&screenshots_dir).map_err(|error| format!("screenshots: {error}"))?;
    if is_reparse_or_symlink(&dir_meta) || !dir_meta.is_dir() {
        return Err("screenshots no es directorio regular".to_owned());
    }

    let catalog_basenames: BTreeSet<String> = session
        .screenshots()
        .iter()
        .map(|shot| {
            Path::new(shot.path.as_str())
                .file_name()
                .map(|name| name.to_string_lossy().into_owned())
                .unwrap_or_default()
        })
        .collect();
    let mut actual_basenames = BTreeSet::new();
    let mut inventory_errors = Vec::new();
    for entry in fs::read_dir(&screenshots_dir).map_err(|error| error.to_string())? {
        let entry = entry.map_err(|error| error.to_string())?;
        let file_name = entry.file_name().to_string_lossy().into_owned();
        let meta = fs::symlink_metadata(entry.path()).map_err(|error| error.to_string())?;
        if is_reparse_or_symlink(&meta) || !meta.is_file() {
            inventory_errors.push(format!("entrada no regular: {file_name}"));
        }
        actual_basenames.insert(file_name);
    }
    let missing: Vec<&String> = catalog_basenames.difference(&actual_basenames).collect();
    let extra: Vec<&String> = actual_basenames.difference(&catalog_basenames).collect();
    if !missing.is_empty() || !extra.is_empty() || !inventory_errors.is_empty() {
        return Err(format!(
            "faltan={missing:?} sobran={extra:?} errores={inventory_errors:?}"
        ));
    }

    let mut total_bytes: usize = 0;
    let mut errors = Vec::new();
    for shot in session.screenshots() {
        let id = shot.id.as_str();
        let path = root.join(shot.path.as_str());
        let meta = match fs::symlink_metadata(&path) {
            Ok(meta) => meta,
            Err(error) => {
                errors.push(format!("{id}: metadatos: {error}"));
                continue;
            }
        };
        if is_reparse_or_symlink(&meta) || !meta.is_file() {
            errors.push(format!("{id}: no es archivo regular"));
            continue;
        }
        let bytes = match fs::read(&path) {
            Ok(bytes) => bytes,
            Err(error) => {
                errors.push(format!("{id}: lectura: {error}"));
                continue;
            }
        };
        if bytes.len() > REPLAY_MAX_SCREENSHOT_BYTES {
            errors.push(format!(
                "{id}: PNG {} bytes excede {}",
                bytes.len(),
                REPLAY_MAX_SCREENSHOT_BYTES
            ));
        }
        total_bytes = total_bytes.saturating_add(bytes.len());
        let actual_sha = sha256_hex(&bytes);
        match shot.sha256.as_ref().map(|digest| digest.as_str()) {
            Some(expected) if expected == actual_sha => {}
            Some(expected) => errors.push(format!(
                "{id}: SHA-256 no coincide (catalogo {expected}, archivo {actual_sha})"
            )),
            None => errors.push(format!("{id}: catalogo sin SHA-256")),
        }
        match decode_png(&bytes) {
            Ok((width, height)) => {
                if shot.width != Some(width) || shot.height != Some(height) {
                    errors.push(format!(
                        "{id}: dimensiones reales {width}x{height} != catalogo {:?}x{:?}",
                        shot.width, shot.height
                    ));
                }
            }
            Err(detail) => errors.push(format!("{id}: {detail}")),
        }
    }
    if total_bytes > REPLAY_MAX_TOTAL_BYTES {
        errors.push(format!(
            "PNG totales {total_bytes} bytes exceden {}",
            REPLAY_MAX_TOTAL_BYTES
        ));
    }
    if errors.is_empty() {
        Ok(())
    } else {
        Err(errors.join("; "))
    }
}

fn check_synthetic_flow(
    checks: &mut Checks,
    options: &VerifyOptions,
    session: &IncidentSession,
    session_value: &Value,
) {
    if !options.require_synthetic_flow {
        return;
    }
    if session.contract_version() != "0.3" {
        checks.add(
            false,
            "flujo sintetico: contrato 0.3 con UIA",
            format!("contrato recibido {}", session.contract_version()),
        );
        return;
    }
    match session {
        IncidentSession::V0_3(parsed) => {
            let application = &parsed.application;
            let app_ok = application.name == SYNTHETIC_EXECUTABLE
                || application.executable.as_deref() == Some(SYNTHETIC_EXECUTABLE);
            let title_ok = parsed.title.contains(SYNTHETIC_WINDOW_TITLE)
                || parsed.title.contains("Confirmar envio")
                || parsed.title.contains("Captura retroactiva");
            checks.add(
                app_ok,
                "flujo sintetico: aplicacion objetivo TraceJumpReproSynthetic.exe",
                format!(
                    "name={:?} executable={:?}",
                    application.name, application.executable
                ),
            );
            checks.add(
                title_ok,
                "flujo sintetico: sesion de captura retroactiva reconocible",
                format!("title={:?}", parsed.title),
            );

            let mut clicks = Vec::new();
            let mut observations: HashMap<&str, &trace_evidence::uia::UiaObservationEvent> =
                HashMap::new();
            for event in &parsed.events {
                match &event.event {
                    UiaEventKind::Click(click) => {
                        clicks.push((event.event_id.as_str(), click));
                    }
                    UiaEventKind::UiaObservation(observation) => {
                        observations.insert(event.event_id.as_str(), observation);
                    }
                    UiaEventKind::Marker(_) | UiaEventKind::Screenshot(_) => {}
                }
            }
            let mut click_errors = Vec::new();
            if clicks.len() != 4 {
                click_errors.push(format!("se esperaban 4 clics; hay {}", clicks.len()));
            }
            let expected_ids = [
                "TraceJump.AttachReceipt",
                "TraceJump.ReviewAddress",
                "TraceJump.AcceptTerms",
                "TraceJump.RecordCheck",
            ];
            for (index, (event_id, click)) in clicks.iter().enumerate() {
                if click.button != trace_evidence::interaction::PointerButton::Left {
                    click_errors.push(format!("clic {} no es izquierdo", index + 1));
                }
                if click.after_capture.status
                    != trace_evidence::interaction::AfterCaptureStatus::Linked
                {
                    click_errors.push(format!(
                        "clic {} sin captura posterior linked ({:?})",
                        index + 1,
                        click.after_capture.status
                    ));
                }
                let Some(observation_id) = click.uia_observation_id.as_ref() else {
                    click_errors.push(format!("clic {} sin observacion UIA", index + 1));
                    continue;
                };
                let Some(observation) = observations.get(observation_id.as_str()) else {
                    click_errors.push(format!(
                        "clic {} referencia observacion inexistente {}",
                        index + 1,
                        observation_id.as_str()
                    ));
                    continue;
                };
                if observation.click_event_id.as_str() != *event_id {
                    click_errors.push(format!("observacion no reciproca en clic {}", index + 1));
                }
                if observation.status != trace_evidence::uia::UiaCaptureStatus::Captured {
                    click_errors.push(format!(
                        "UIA degradada en clic {}: {:?}",
                        index + 1,
                        observation.status
                    ));
                }
                let automation_id = observation
                    .control
                    .as_ref()
                    .and_then(|control| control.automation_id.as_deref())
                    .unwrap_or("");
                if expected_ids.get(index).copied() != Some(automation_id) {
                    click_errors.push(format!(
                        "clic {} control UIA {automation_id:?}; esperado {:?}",
                        index + 1,
                        expected_ids.get(index).copied()
                    ));
                }
            }
            checks.add(
                click_errors.is_empty(),
                "flujo sintetico: 4 clics izquierdos enlazados y 4 controles UIA capturados en orden",
                click_errors.join("; "),
            );
        }
        IncidentSession::V0_2(_) => unreachable!("contrato 0.3 comprobado"),
    }
    let _ = session_value;
}

fn check_session_and_captures(
    checks: &mut Checks,
    options: &VerifyOptions,
    root: &Path,
    session_bytes: &[u8],
    markdown_bytes: Option<&[u8]>,
) -> Option<IncidentSession> {
    let session = match IncidentSession::parse_json_bytes(session_bytes) {
        Ok(session) => {
            checks.add(
                true,
                "session.json cumple contrato real trace-evidence v0.2/v0.3",
                "",
            );
            session
        }
        Err(error) => {
            checks.add(
                false,
                "session.json cumple contrato real trace-evidence v0.2/v0.3",
                format!("codigo {}", error.code()),
            );
            return None;
        }
    };

    checks.add(
        session.contract_version() == "0.2" || session.contract_version() == "0.3",
        "contrato de sesion admitido",
        format!("version {}", session.contract_version()),
    );
    if let Some(required) = &options.require_contract {
        checks.add(
            session.contract_version() == required,
            &format!("contrato requerido {required}"),
            format!("recibido {}", session.contract_version()),
        );
    }
    check_bundle_folder(checks, root, session.captured_at().as_str());
    check_canonical_exports(checks, &session, session_bytes, markdown_bytes);

    let session_value: Value = match serde_json::from_slice(session_bytes) {
        Ok(value) => value,
        Err(error) => {
            checks.add(false, "session.json parseable como JSON", error.to_string());
            return Some(session);
        }
    };
    replay_timeline_info(checks, &session, &session_value);
    check_catalog_shape(checks, &session);
    match check_capture_files(root, &session) {
        Ok(()) => checks.add(
            true,
            "capturas PNG: inventario exacto, SHA-256, PNG valido y dimensiones",
            "",
        ),
        Err(detail) => checks.add(
            false,
            "capturas PNG: inventario exacto, SHA-256, PNG valido y dimensiones",
            detail,
        ),
    }
    check_synthetic_flow(checks, options, &session, &session_value);
    Some(session)
}

#[derive(Debug, Clone)]
struct ProjectRow {
    id: i64,
    name: String,
    environment: String,
    version: String,
    status: String,
    created_at: String,
    updated_at: String,
    archived_at: Option<String>,
}

#[derive(Debug, Clone)]
struct ReferenceRow {
    _id: i64,
    project_id: i64,
    kind: String,
    contract_version: String,
    session_id: String,
    source_session_sha256: String,
    package_sha256: String,
    manifest_sha256: Option<String>,
    captured_at: Option<String>,
    screenshot_count: i64,
    event_count: Option<i64>,
    log_entry_count: i64,
    has_filtered_logs: i64,
    private_root: String,
    state: String,
    state_reason: Option<String>,
    registered_at: String,
    checked_at: Option<String>,
}

fn check_catalog_schema(checks: &mut Checks, connection: &Connection) {
    let integrity: Result<String, _> =
        connection.query_row("PRAGMA integrity_check", [], |row| row.get(0));
    checks.add(
        integrity.as_deref() == Ok("ok"),
        "catalogo: PRAGMA integrity_check = ok",
        format!("{integrity:?}"),
    );

    let version: Result<i64, _> = connection.query_row("PRAGMA user_version", [], |row| row.get(0));
    checks.add(
        version == Ok(i64::from(SCHEMA_VERSION)),
        &format!("catalogo: user_version = {SCHEMA_VERSION}"),
        format!("{version:?}"),
    );

    let migrations: Result<Vec<(i64, String)>, _> = (|| {
        let mut stmt = connection
            .prepare("SELECT version, name FROM schema_migrations ORDER BY version ASC")?;
        let rows = stmt.query_map([], |row| Ok((row.get(0)?, row.get(1)?)))?;
        rows.collect()
    })();
    let migrations_ok = migrations.as_ref().is_ok_and(|rows| {
        rows == &vec![
            (1, "initial_catalog".to_owned()),
            (2, "search_and_check_indexes".to_owned()),
        ]
    });
    checks.add(
        migrations_ok,
        "catalogo: migraciones 1 y 2 aplicadas",
        format!("{migrations:?}"),
    );

    let tables: Result<Vec<String>, _> = (|| {
        let mut stmt = connection.prepare(
            "SELECT name FROM sqlite_master WHERE type='table' AND name NOT LIKE 'sqlite_%' ORDER BY name ASC",
        )?;
        let rows = stmt.query_map([], |row| row.get(0))?;
        rows.collect()
    })();
    checks.add(
        tables.as_ref().is_ok_and(|items| {
            items
                == &vec![
                    "project_references".to_owned(),
                    "projects".to_owned(),
                    "schema_migrations".to_owned(),
                ]
        }),
        "catalogo: tablas esperadas sin tablas ajenas",
        format!("{tables:?}"),
    );

    let expected_projects = [
        "id",
        "name",
        "description",
        "environment",
        "version",
        "status",
        "created_at",
        "updated_at",
        "archived_at",
    ];
    let expected_refs = [
        "id",
        "project_id",
        "kind",
        "contract_version",
        "session_id",
        "source_session_sha256",
        "package_sha256",
        "manifest_sha256",
        "captured_at",
        "screenshot_count",
        "event_count",
        "log_entry_count",
        "has_filtered_logs",
        "private_root",
        "state",
        "state_reason",
        "registered_at",
        "checked_at",
    ];
    for (table, expected) in [
        ("projects", &expected_projects[..]),
        ("project_references", &expected_refs[..]),
    ] {
        let columns: Result<Vec<(String, String)>, _> = (|| {
            let mut stmt = connection.prepare(&format!("PRAGMA table_info({table})"))?;
            let rows = stmt.query_map([], |row| {
                Ok((row.get::<_, String>(1)?, row.get::<_, String>(2)?))
            })?;
            rows.collect()
        })();
        let columns_ok = columns.as_ref().is_ok_and(|rows| {
            rows.len() == expected.len()
                && rows
                    .iter()
                    .zip(expected.iter())
                    .all(|((name, kind), expected_name)| {
                        name == expected_name && !kind.to_ascii_uppercase().contains("BLOB")
                    })
        });
        checks.add(
            columns_ok,
            &format!("catalogo: columnas exactas y sin BLOB en {table}"),
            format!("{columns:?}"),
        );
    }

    let fk_violations: Result<i64, rusqlite::Error> = (|| {
        let mut stmt = connection.prepare("PRAGMA foreign_key_check")?;
        let mut rows = stmt.query([])?;
        let mut count = 0i64;
        while rows.next()?.is_some() {
            count += 1;
        }
        Ok(count)
    })();
    checks.add(
        fk_violations == Ok(0),
        "catalogo: sin violaciones de clave foranea",
        format!("{fk_violations:?}"),
    );
}

fn load_catalog_rows(
    checks: &mut Checks,
    connection: &Connection,
) -> (Option<ProjectRow>, Option<ReferenceRow>) {
    let projects: Result<Vec<ProjectRow>, _> = (|| {
        let mut stmt = connection.prepare(
            "SELECT id, name, environment, version, status, created_at, updated_at, archived_at \
             FROM projects ORDER BY id ASC",
        )?;
        let rows = stmt.query_map([], |row| {
            Ok(ProjectRow {
                id: row.get(0)?,
                name: row.get(1)?,
                environment: row.get(2)?,
                version: row.get(3)?,
                status: row.get(4)?,
                created_at: row.get(5)?,
                updated_at: row.get(6)?,
                archived_at: row.get(7)?,
            })
        })?;
        rows.collect()
    })();
    let project = match projects {
        Ok(rows) => {
            checks.add(
                rows.len() == 1,
                "catalogo: base aislada con un unico proyecto",
                format!("hay {} proyectos", rows.len()),
            );
            rows.into_iter().next()
        }
        Err(error) => {
            checks.add(
                false,
                "catalogo: base aislada con un unico proyecto",
                error.to_string(),
            );
            None
        }
    };

    let references: Result<Vec<ReferenceRow>, _> = (|| {
        let mut stmt = connection.prepare(
            "SELECT id, project_id, kind, contract_version, session_id, source_session_sha256, \
                    package_sha256, manifest_sha256, captured_at, screenshot_count, event_count, \
                    log_entry_count, has_filtered_logs, private_root, state, state_reason, \
                    registered_at, checked_at \
             FROM project_references ORDER BY id ASC",
        )?;
        let rows = stmt.query_map([], |row| {
            Ok(ReferenceRow {
                _id: row.get(0)?,
                project_id: row.get(1)?,
                kind: row.get(2)?,
                contract_version: row.get(3)?,
                session_id: row.get(4)?,
                source_session_sha256: row.get(5)?,
                package_sha256: row.get(6)?,
                manifest_sha256: row.get(7)?,
                captured_at: row.get(8)?,
                screenshot_count: row.get(9)?,
                event_count: row.get(10)?,
                log_entry_count: row.get(11)?,
                has_filtered_logs: row.get(12)?,
                private_root: row.get(13)?,
                state: row.get(14)?,
                state_reason: row.get(15)?,
                registered_at: row.get(16)?,
                checked_at: row.get(17)?,
            })
        })?;
        rows.collect()
    })();
    let reference = match references {
        Ok(rows) => {
            checks.add(
                rows.len() == 1,
                "catalogo: base aislada con una unica referencia",
                format!("hay {} referencias", rows.len()),
            );
            rows.into_iter().next()
        }
        Err(error) => {
            checks.add(
                false,
                "catalogo: base aislada con una unica referencia",
                error.to_string(),
            );
            None
        }
    };
    (project, reference)
}

fn check_catalog_rows(
    checks: &mut Checks,
    options: &VerifyOptions,
    connection: &Connection,
    canonical_root: &Path,
    session_bytes: Option<&[u8]>,
    session: Option<&IncidentSession>,
) -> Result<(), String> {
    check_catalog_schema(checks, connection);
    let (project, reference) = load_catalog_rows(checks, connection);
    let Some(project) = project else {
        return Ok(());
    };
    let Some(reference) = reference else {
        return Ok(());
    };

    checks.add(
        project.name == options.project_name,
        "catalogo: proyecto con el nombre esperado",
        format!(
            "esperado {:?}; recibido {:?}",
            options.project_name, project.name
        ),
    );
    checks.add(
        project.status == "active" && project.archived_at.is_none(),
        "catalogo: proyecto activo y no archivado",
        format!(
            "status={} archived_at={:?}",
            project.status, project.archived_at
        ),
    );
    let project_ts_ok = Timestamp::new(project.created_at.clone()).is_ok()
        && Timestamp::new(project.updated_at.clone()).is_ok();
    checks.add(
        project_ts_ok
            && !project.environment.trim().is_empty()
            && !project.version.trim().is_empty(),
        "catalogo: metadatos de proyecto completos con timestamps UTC validos",
        format!(
            "created_at={} updated_at={} environment_len={} version_len={}",
            project.created_at,
            project.updated_at,
            project.environment.len(),
            project.version.len()
        ),
    );

    checks.add(
        reference.project_id == project.id,
        "catalogo: referencia vinculada al proyecto",
        format!(
            "project_id={} proyecto={}",
            reference.project_id, project.id
        ),
    );
    checks.add(
        reference.kind == "validated_session_package"
            && reference.manifest_sha256.is_none()
            && reference.log_entry_count == 0
            && reference.has_filtered_logs == 0,
        "catalogo: referencia validated_session_package sin manifiesto ni logs",
        format!(
            "kind={} manifest={:?} logs={} filtered={}",
            reference.kind,
            reference.manifest_sha256,
            reference.log_entry_count,
            reference.has_filtered_logs
        ),
    );
    checks.add(
        reference.state == "verified"
            && reference.state_reason.is_none()
            && reference.checked_at.is_some(),
        "catalogo: integridad verificada explicitamente",
        format!(
            "state={} reason={:?} checked_at={:?}",
            reference.state, reference.state_reason, reference.checked_at
        ),
    );
    let reference_ts_ok = Timestamp::new(reference.registered_at.clone()).is_ok()
        && reference
            .checked_at
            .as_ref()
            .is_some_and(|value| Timestamp::new(value.clone()).is_ok());
    checks.add(
        reference_ts_ok,
        "catalogo: registered_at y checked_at UTC validos",
        format!(
            "registered_at={} checked_at={:?}",
            reference.registered_at, reference.checked_at
        ),
    );

    let canonical_string = canonical_root.to_string_lossy();
    checks.add(
        reference.private_root == canonical_string,
        "catalogo: private_root coincide con la raiz canonica del bundle",
        format!(
            "esperado {:?}; recibido {:?}",
            canonical_string, reference.private_root
        ),
    );

    match (session_bytes, session) {
        (Some(bytes), Some(session)) => {
            let session_sha = sha256_hex(bytes);
            let expected_screenshots =
                i64::try_from(session.screenshots().len()).unwrap_or(i64::MAX);
            let expected_events = i64::try_from(session.event_count()).unwrap_or(i64::MAX);
            checks.add(
                reference.contract_version == session.contract_version()
                    && reference.session_id == session.session_id().as_str()
                    && reference.captured_at.as_deref() == Some(session.captured_at().as_str()),
                "catalogo: identidad, contrato y captured_at coinciden con session.json",
                format!(
                    "ref=({}, {}, {:?}) sesion=({}, {}, {})",
                    reference.contract_version,
                    reference.session_id,
                    reference.captured_at,
                    session.contract_version(),
                    session.session_id().as_str(),
                    session.captured_at().as_str()
                ),
            );
            checks.add(
                reference.source_session_sha256 == session_sha
                    && reference.package_sha256 == session_sha,
                "catalogo: source_session_sha256 y package_sha256 coinciden con session.json",
                format!(
                    "esperado {session_sha}; source={} package={}",
                    reference.source_session_sha256, reference.package_sha256
                ),
            );
            checks.add(
                reference.screenshot_count == expected_screenshots
                    && reference.event_count == Some(expected_events),
                "catalogo: recuentos de capturas y eventos coinciden con la sesion",
                format!(
                    "esperado capturas={expected_screenshots} eventos={expected_events}; recibido capturas={} eventos={:?}",
                    reference.screenshot_count, reference.event_count
                ),
            );

            // El catalogo solo persiste metadatos: no debe incrustar PNG ni textos de evidencia.
            let db_bytes = fs::read(&options.database).map_err(|error| error.to_string())?;
            let png_signature = b"\x89PNG\r\n\x1a\n";
            let mut privacy_failures = Vec::new();
            if db_bytes
                .windows(png_signature.len())
                .any(|window| window == png_signature)
            {
                privacy_failures.push("contiene firma PNG".to_owned());
            }
            let title = session.title();
            if title.len() >= 8
                && db_bytes
                    .windows(title.len())
                    .any(|window| window == title.as_bytes())
            {
                privacy_failures.push("contiene title de sesion".to_owned());
            }
            for shot in session.screenshots() {
                if let Some(caption) = &shot.caption {
                    if caption.len() >= 8
                        && db_bytes
                            .windows(caption.len())
                            .any(|window| window == caption.as_bytes())
                    {
                        privacy_failures.push(format!("contiene caption {}", shot.id.as_str()));
                    }
                }
            }
            checks.add(
                privacy_failures.is_empty(),
                "catalogo: SQLite sin PNG ni textos de evidencia incrustados",
                privacy_failures.join("; "),
            );
        }
        _ => checks.add(
            false,
            "catalogo: metadatos comparables con una sesion valida",
            "session.json no supero la validacion; no se pueden confirmar resumenes",
        ),
    }
    Ok(())
}

pub(crate) fn verify_artifacts(options: &VerifyOptions) -> Verification {
    let bundle_meta = match fs::symlink_metadata(&options.bundle) {
        Ok(meta) => meta,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
            return inconclusive(format!("no existe el bundle: {}", options.bundle.display()));
        }
        Err(error) => {
            return inconclusive(format!(
                "no se puede leer el bundle {}: {error}",
                options.bundle.display()
            ));
        }
    };
    if is_reparse_or_symlink(&bundle_meta) || !bundle_meta.is_dir() {
        let mut checks = Checks::new();
        checks.add(
            false,
            "bundle es directorio regular",
            "enlace o no directorio",
        );
        return checks.finish();
    }
    let canonical_root = match fs::canonicalize(&options.bundle) {
        Ok(path) => path,
        Err(error) => {
            return inconclusive(format!(
                "no se puede canonicalizar el bundle {}: {error}",
                options.bundle.display()
            ));
        }
    };

    let db_meta = match fs::symlink_metadata(&options.database) {
        Ok(meta) => meta,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
            return inconclusive(format!(
                "no existe la base del catalogo: {}",
                options.database.display()
            ));
        }
        Err(error) => {
            return inconclusive(format!(
                "no se puede leer la base del catalogo {}: {error}",
                options.database.display()
            ));
        }
    };
    if is_reparse_or_symlink(&db_meta) || !db_meta.is_file() {
        let mut checks = Checks::new();
        checks.add(
            false,
            "base del catalogo es archivo regular",
            "enlace o no archivo",
        );
        return checks.finish();
    }

    let mut checks = Checks::new();
    let (session_bytes, markdown_bytes) = check_bundle_structure(&mut checks, &canonical_root);
    let session = session_bytes.as_deref().and_then(|bytes| {
        check_session_and_captures(
            &mut checks,
            options,
            &canonical_root,
            bytes,
            markdown_bytes.as_deref(),
        )
    });

    let opened = Connection::open_with_flags(
        &options.database,
        OpenFlags::SQLITE_OPEN_READ_ONLY | OpenFlags::SQLITE_OPEN_NO_MUTEX,
    );
    match opened {
        Ok(connection) => {
            checks.add(true, "catalogo: SQLite abierto en solo lectura", "");
            if let Err(error) = check_catalog_rows(
                &mut checks,
                options,
                &connection,
                &canonical_root,
                session_bytes.as_deref(),
                session.as_ref(),
            ) {
                checks.add(false, "catalogo: auditoria SQLite", error);
            }
        }
        Err(error) => {
            checks.add(
                false,
                "catalogo: SQLite abierto en solo lectura",
                error.to_string(),
            );
        }
    }
    checks.finish()
}
