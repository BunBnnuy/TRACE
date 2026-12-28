//! Lógica pura de selección, vista previa, guardado y reapertura de logs.
//!
//! Solo el backend conoce las rutas devueltas por el selector nativo. Las
//! respuestas y errores usan tokens opacos y contenido ya saneado por
//! `trace-logs`; nunca rutas, nombres de archivo ni líneas crudas.

use std::collections::{HashMap, HashSet};
use std::fmt;
use std::fs;
use std::hash::{BuildHasher, Hash, Hasher};
use std::io::{Read, Write};
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use trace_evidence::interaction::{InteractionEventKind, InteractionSession};
use trace_evidence::uia::{UiaEventKind, UiaInteractionSession};
use trace_logs::{
    sanitize_message, AppliedLogPolicy, EvidenceEvent, EvidenceEventKind, ExplicitTimestamp,
    LogFilters, LogLevel, LogLimits, LogPreview, LogPreviewEntry, LogPreviewRequest, PreviewError,
    ProximityWindow, ProximityWindowError, SessionWindow, HARD_MAX_ENTRIES,
    HARD_MAX_EVIDENCE_EVENTS, MAX_EVIDENCE_LABEL_CHARS,
};

use crate::review::OpenedBundle;

pub(crate) const LOGS_FILE_NAME: &str = "logs.json";
pub(crate) const SAVED_LOGS_VERSION: &str = "1";
pub(crate) const MAX_SAVED_LOGS_BYTES: usize = 32 * 1024 * 1024;
const MAX_STORED_SELECTIONS: usize = 16;
const MAX_STORED_PREVIEWS: usize = 16;
const MAX_OPAQUE_ID_CHARS: usize = 128;
const REPARSE_POINT_ATTRIBUTE: u32 = 0x400;
const MAX_SAVED_CORRELATIONS_PER_ENTRY: usize = 10_000;

/// Error estático de la API de logs. Serializa como `{ "code": "..." }`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(tag = "code", rename_all = "snake_case")]
pub(crate) enum LogsError {
    SessionNotFound,
    SessionMismatch,
    SessionChanged,
    SessionInvalid,
    SessionTaskFailed,
    SelectionNotFound,
    PreviewNotFound,
    InvalidEntrySelection,
    DuplicateEntrySelection,
    EmptyEntrySelection,
    TooManySelectedEntries { hard_max: usize },
    NoSources,
    InvalidSessionId,
    InvalidSessionWindow,
    InvalidLimits { field: &'static str },
    TooManySources { selected: usize, hard_max: usize },
    TooManyEvidenceEvents { supplied: usize, hard_max: usize },
    MustBePositive,
    ExceedsHardMaximum { hard_max_ms: u64 },
    SavedLogsInvalid,
    SavedLogsSessionMismatch,
    SavedLogsPathUnsafe,
    SavedLogsTooLarge { max_bytes: usize },
    SavedLogsWriteFailed,
    LogDialogUnavailable,
    LogDialogFailed,
}

impl fmt::Display for LogsError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let message = match self {
            Self::SessionNotFound => {
                "La sesión abierta ya no está disponible. Vuelve a abrir el paquete local."
            }
            Self::SessionMismatch => {
                "La petición de logs no corresponde a la sesión abierta."
            }
            Self::SessionChanged => {
                "La sesión original cambió desde que se abrió el paquete. Vuelve a abrirlo."
            }
            Self::SessionInvalid => {
                "La sesión abierta no permite obtener tiempos y eventos válidos para logs."
            }
            Self::SessionTaskFailed => "La operación de logs se interrumpió de forma inesperada.",
            Self::SelectionNotFound => {
                "La selección de fuentes ya no es válida. Vuelve a elegir los archivos."
            }
            Self::PreviewNotFound => {
                "La vista previa ya no es válida. Genera una nueva antes de continuar."
            }
            Self::InvalidEntrySelection => {
                "La selección contiene una entrada que no pertenece a la vista previa vigente."
            }
            Self::DuplicateEntrySelection => {
                "La selección contiene entradas duplicadas."
            }
            Self::EmptyEntrySelection => {
                "Selecciona explícitamente al menos una entrada para guardar."
            }
            Self::TooManySelectedEntries { .. } => {
                "La selección contiene más entradas que el máximo permitido."
            }
            Self::NoSources => "No hay fuentes seleccionadas para generar la vista previa.",
            Self::InvalidSessionId => "El identificador de sesión no es válido para trace-logs.",
            Self::InvalidSessionWindow => "La ventana temporal de la sesión no es válida.",
            Self::InvalidLimits { .. } => "Los límites solicitados para la vista previa no son válidos.",
            Self::TooManySources { .. } => "Se seleccionaron más archivos que el máximo permitido.",
            Self::TooManyEvidenceEvents { .. } => {
                "La sesión contiene más eventos de evidencia que el máximo permitido."
            }
            Self::MustBePositive => "La ventana de proximidad debe ser mayor que 0 ms.",
            Self::ExceedsHardMaximum { .. } => {
                "La ventana de proximidad no puede superar 2000 ms."
            }
            Self::SavedLogsInvalid => {
                "El archivo logs.json no tiene un formato válido para reabrir entradas."
            }
            Self::SavedLogsSessionMismatch => {
                "El archivo logs.json pertenece a otra sesión o a una versión distinta de la sesión."
            }
            Self::SavedLogsPathUnsafe => {
                "El archivo logs.json no es un archivo regular seguro dentro del paquete local."
            }
            Self::SavedLogsTooLarge { .. } => "El archivo logs.json supera el límite de tamaño permitido.",
            Self::SavedLogsWriteFailed => {
                "No se pudo guardar logs.json de forma segura. El archivo anterior se conserva."
            }
            Self::LogDialogUnavailable => {
                "No se pudo abrir el selector nativo de archivos de log."
            }
            Self::LogDialogFailed => "No se pudieron leer los archivos elegidos en el selector nativo.",
        };
        f.write_str(message)
    }
}

impl std::error::Error for LogsError {}

impl From<PreviewError> for LogsError {
    fn from(error: PreviewError) -> Self {
        match error {
            PreviewError::NoSources => Self::NoSources,
            PreviewError::InvalidSessionId => Self::InvalidSessionId,
            PreviewError::InvalidSessionWindow { .. } => Self::InvalidSessionWindow,
            PreviewError::InvalidLimits { field, .. } => Self::InvalidLimits {
                field: field.as_str(),
            },
            PreviewError::TooManySources { selected, hard_max } => {
                Self::TooManySources { selected, hard_max }
            }
            PreviewError::TooManyEvidenceEvents { supplied, hard_max } => {
                Self::TooManyEvidenceEvents { supplied, hard_max }
            }
        }
    }
}

impl From<ProximityWindowError> for LogsError {
    fn from(error: ProximityWindowError) -> Self {
        match error {
            ProximityWindowError::MustBePositive => Self::MustBePositive,
            ProximityWindowError::ExceedsHardMaximum { hard_max_ms } => {
                Self::ExceedsHardMaximum { hard_max_ms }
            }
        }
    }
}

/// Selección opaca devuelta al frontend; nunca contiene rutas.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct LogSourceSelectionView {
    pub(crate) selection_id: String,
    pub(crate) count: usize,
}

/// Entrada de `preview_application_logs`.
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub(crate) struct PreviewApplicationLogsRequest {
    pub(crate) session_id: String,
    pub(crate) selection_id: String,
    #[serde(default = "default_minimum_level")]
    pub(crate) minimum_level: LogLevel,
    #[serde(default)]
    pub(crate) proximity_window_ms: Option<u64>,
    #[serde(default)]
    pub(crate) limits: Option<LogLimits>,
}

fn default_minimum_level() -> LogLevel {
    LogLevel::Info
}

/// Resultado de una vista previa con IDs opacos de vista y entradas.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct PreviewApplicationLogsView {
    pub(crate) preview_id: String,
    pub(crate) preview: LogPreview,
}

/// Entrada de `save_application_log_entries`; solo IDs opacos, nunca entradas
/// ni rutas suministradas por el frontend.
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub(crate) struct SaveApplicationLogsRequest {
    pub(crate) session_id: String,
    pub(crate) preview_id: String,
    pub(crate) entry_ids: Vec<String>,
}

/// Selección guardada y reabierta; solo contiene las entradas elegidas.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct SavedApplicationLogsView {
    pub(crate) saved_version: String,
    pub(crate) session_id: String,
    pub(crate) policy: AppliedLogPolicy,
    pub(crate) entries: Vec<LogPreviewEntry>,
}

/// Formato persistido en `logs.json` (separado de `session.json` y `review.json`).
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct SavedLogsFile {
    log_selection_version: String,
    session_id: String,
    session_sha256: String,
    policy: AppliedLogPolicy,
    entries: Vec<LogPreviewEntry>,
}

/// Ventana, evidencia y vínculo de sesión derivados de `session.json` ya validado.
#[derive(Debug, Clone)]
pub(crate) struct SessionLogContext {
    pub(crate) session_id: String,
    pub(crate) session_sha256: String,
    pub(crate) duration_ms: u64,
    pub(crate) window: SessionWindow,
    pub(crate) evidence: Vec<EvidenceEvent>,
}

/// Deriva el reloj real de la sesión desde `captured_at` (UTC explícito) y el
/// mayor `at_ms` de sus eventos validados. No usa reloj local, zona inventada ni
/// `SystemTime::now`.
pub(crate) fn session_log_context(bundle: &OpenedBundle) -> Result<SessionLogContext, LogsError> {
    bundle
        .verify_session_unchanged()
        .map_err(|_| LogsError::SessionChanged)?;

    let (captured_at, max_at_ms, evidence) = match bundle.contract_version() {
        "0.2" => {
            let parsed: InteractionSession = serde_json::from_value(bundle.session_value().clone())
                .map_err(|_| LogsError::SessionInvalid)?;
            parsed.validate().map_err(|_| LogsError::SessionInvalid)?;
            if parsed.session_id.as_str() != bundle.session_id() {
                return Err(LogsError::SessionInvalid);
            }
            let max_at_ms = parsed
                .events
                .iter()
                .map(|event| event.at_ms)
                .max()
                .ok_or(LogsError::SessionInvalid)?;
            let evidence: Vec<EvidenceEvent> = parsed
                .events
                .iter()
                .map(|event| EvidenceEvent {
                    at_ms: event.at_ms,
                    kind: match &event.event {
                        InteractionEventKind::Marker(_) => EvidenceEventKind::Marker,
                        InteractionEventKind::Click(_) => EvidenceEventKind::Action,
                        InteractionEventKind::Screenshot(_) => EvidenceEventKind::Screenshot,
                    },
                    label: None,
                })
                .collect();
            (parsed.captured_at.as_str().to_owned(), max_at_ms, evidence)
        }
        "0.3" => {
            let parsed: UiaInteractionSession =
                serde_json::from_value(bundle.session_value().clone())
                    .map_err(|_| LogsError::SessionInvalid)?;
            parsed.validate().map_err(|_| LogsError::SessionInvalid)?;
            if parsed.session_id.as_str() != bundle.session_id() {
                return Err(LogsError::SessionInvalid);
            }
            let max_at_ms = parsed
                .events
                .iter()
                .map(|event| event.at_ms)
                .max()
                .ok_or(LogsError::SessionInvalid)?;
            let evidence: Vec<EvidenceEvent> = parsed
                .events
                .iter()
                .map(|event| EvidenceEvent {
                    at_ms: event.at_ms,
                    kind: match &event.event {
                        UiaEventKind::Marker(_) => EvidenceEventKind::Marker,
                        UiaEventKind::Click(_) => EvidenceEventKind::Action,
                        UiaEventKind::Screenshot(_) => EvidenceEventKind::Screenshot,
                        UiaEventKind::UiaObservation(_) => EvidenceEventKind::Uia,
                    },
                    label: None,
                })
                .collect();
            (parsed.captured_at.as_str().to_owned(), max_at_ms, evidence)
        }
        _ => return Err(LogsError::SessionInvalid),
    };

    if evidence.len() > HARD_MAX_EVIDENCE_EVENTS {
        return Err(LogsError::TooManyEvidenceEvents {
            supplied: evidence.len(),
            hard_max: HARD_MAX_EVIDENCE_EVENTS,
        });
    }
    let window = SessionWindow::from_start_and_duration(&captured_at, max_at_ms)
        .map_err(|_| LogsError::InvalidSessionWindow)?;
    Ok(SessionLogContext {
        session_id: bundle.session_id().to_owned(),
        session_sha256: bundle.session_sha256().to_owned(),
        duration_ms: max_at_ms,
        window,
        evidence,
    })
}

/// Construye la petición de `trace-logs` sin aceptar rutas del frontend.
pub(crate) fn build_preview_request(
    context: &SessionLogContext,
    selection: &LogSelection,
    request: &PreviewApplicationLogsRequest,
) -> Result<LogPreviewRequest, LogsError> {
    let proximity = request
        .proximity_window_ms
        .map(ProximityWindow::new)
        .transpose()?;
    let limits = request.limits.clone().unwrap_or_default();
    let mut request = LogPreviewRequest::new(
        context.session_id.clone(),
        context.window.clone(),
        selection.paths.clone(),
    )
    .with_filters(LogFilters {
        minimum_level: request.minimum_level,
    })
    .with_limits(limits)
    .with_evidence_events(context.evidence.clone());
    if let Some(proximity) = proximity {
        request = request.with_proximity_window(proximity);
    }
    Ok(request)
}

#[derive(Debug, Clone)]
pub(crate) struct LogSelection {
    pub(crate) token: String,
    pub(crate) session_id: String,
    pub(crate) session_sha256: String,
    pub(crate) selection_id: String,
    pub(crate) paths: Vec<PathBuf>,
    order: u64,
}

#[derive(Debug, Clone)]
pub(crate) struct CachedLogPreview {
    pub(crate) token: String,
    pub(crate) session_id: String,
    pub(crate) session_sha256: String,
    pub(crate) selection_id: String,
    pub(crate) preview_id: String,
    pub(crate) preview: LogPreview,
    entry_index: HashMap<String, usize>,
    order: u64,
}

/// Estado en memoria del backend de logs; las rutas solo viven aquí.
pub(crate) struct LogsStore {
    next_id: u64,
    next_order: u64,
    hasher: std::collections::hash_map::RandomState,
    selections: HashMap<String, LogSelection>,
    previews: HashMap<String, CachedLogPreview>,
}

impl Default for LogsStore {
    fn default() -> Self {
        Self {
            next_id: 0,
            next_order: 0,
            hasher: std::collections::hash_map::RandomState::new(),
            selections: HashMap::new(),
            previews: HashMap::new(),
        }
    }
}

impl LogsStore {
    fn next_opaque(&mut self, prefix: &str) -> String {
        self.next_id = self.next_id.saturating_add(1);
        let mut hasher = self.hasher.build_hasher();
        self.next_id.hash(&mut hasher);
        prefix.hash(&mut hasher);
        std::process::id().hash(&mut hasher);
        format!("{prefix}-{:x}-{:016x}", self.next_id, hasher.finish())
    }

    fn next_order(&mut self) -> u64 {
        self.next_order = self.next_order.saturating_add(1);
        self.next_order
    }

    /// Registra una selección nueva e invalida selecciones/vistas previas de la
    /// misma sesión.
    pub(crate) fn insert_selection(
        &mut self,
        token: &str,
        session_id: &str,
        session_sha256: &str,
        paths: Vec<PathBuf>,
    ) -> LogSourceSelectionView {
        self.invalidate_token(token);
        while self.selections.len() >= MAX_STORED_SELECTIONS {
            let Some(oldest) = self
                .selections
                .values()
                .min_by_key(|selection| selection.order)
                .cloned()
            else {
                break;
            };
            self.selections.remove(&oldest.selection_id);
            self.previews.retain(|_, cached| {
                !(cached.token == oldest.token && cached.selection_id == oldest.selection_id)
            });
        }
        let selection_id = self.next_opaque("selection");
        let count = paths.len();
        let order = self.next_order();
        self.selections.insert(
            selection_id.clone(),
            LogSelection {
                token: token.to_owned(),
                session_id: session_id.to_owned(),
                session_sha256: session_sha256.to_owned(),
                selection_id: selection_id.clone(),
                paths,
                order,
            },
        );
        LogSourceSelectionView {
            selection_id,
            count,
        }
    }

    pub(crate) fn get_selection(
        &self,
        token: &str,
        session_id: &str,
        session_sha256: &str,
        selection_id: &str,
    ) -> Result<LogSelection, LogsError> {
        let selection = self
            .selections
            .get(selection_id)
            .ok_or(LogsError::SelectionNotFound)?;
        if selection.token != token
            || selection.session_id != session_id
            || selection.session_sha256 != session_sha256
        {
            return Err(LogsError::SelectionNotFound);
        }
        Ok(selection.clone())
    }

    /// Guarda una vista previa con IDs opacos de entrada, reemplaza cualquier
    /// vista previa anterior de la sesión y conserva la selección vigente.
    pub(crate) fn insert_preview(
        &mut self,
        token: &str,
        session_id: &str,
        session_sha256: &str,
        selection_id: &str,
        mut preview: LogPreview,
    ) -> Result<PreviewApplicationLogsView, LogsError> {
        self.get_selection(token, session_id, session_sha256, selection_id)?;

        let mut replacement = HashMap::with_capacity(preview.entries.len());
        let mut entry_index = HashMap::with_capacity(preview.entries.len());
        for (index, entry) in preview.entries.iter_mut().enumerate() {
            let opaque_id = self.next_opaque("entry");
            let old_id = std::mem::replace(&mut entry.entry_id, opaque_id.clone());
            replacement.insert(old_id, opaque_id.clone());
            entry_index.insert(opaque_id, index);
        }
        for uncertainty in &mut preview.uncertainties {
            if let Some(entry_id) = &mut uncertainty.entry_id {
                if let Some(opaque_id) = replacement.get(entry_id) {
                    *entry_id = opaque_id.clone();
                }
            }
        }

        self.previews.retain(|_, cached| cached.token != token);
        let preview_id = self.next_opaque("preview");
        let order = self.next_order();
        self.previews.insert(
            preview_id.clone(),
            CachedLogPreview {
                token: token.to_owned(),
                session_id: session_id.to_owned(),
                session_sha256: session_sha256.to_owned(),
                selection_id: selection_id.to_owned(),
                preview_id: preview_id.clone(),
                preview: preview.clone(),
                entry_index,
                order,
            },
        );
        while self.previews.len() > MAX_STORED_PREVIEWS {
            let Some(oldest_id) = self
                .previews
                .values()
                .min_by_key(|cached| cached.order)
                .map(|cached| cached.preview_id.clone())
            else {
                break;
            };
            self.previews.remove(&oldest_id);
        }
        Ok(PreviewApplicationLogsView {
            preview_id,
            preview,
        })
    }

    pub(crate) fn get_preview(
        &self,
        token: &str,
        session_id: &str,
        session_sha256: &str,
        preview_id: &str,
    ) -> Result<CachedLogPreview, LogsError> {
        let cached = self
            .previews
            .get(preview_id)
            .ok_or(LogsError::PreviewNotFound)?;
        if cached.token != token
            || cached.session_id != session_id
            || cached.session_sha256 != session_sha256
        {
            return Err(LogsError::PreviewNotFound);
        }
        Ok(cached.clone())
    }

    pub(crate) fn remove_preview(&mut self, token: &str, preview_id: &str) {
        if self
            .previews
            .get(preview_id)
            .is_some_and(|cached| cached.token == token)
        {
            self.previews.remove(preview_id);
        }
    }

    pub(crate) fn remove_selection(&mut self, token: &str, selection_id: &str) {
        if self
            .selections
            .get(selection_id)
            .is_some_and(|selection| selection.token == token)
        {
            self.remove_selection_from_token(token, selection_id);
        }
    }

    fn remove_selection_from_token(&mut self, token: &str, selection_id: &str) {
        self.selections.remove(selection_id);
        self.previews
            .retain(|_, cached| !(cached.token == token && cached.selection_id == selection_id));
    }

    pub(crate) fn invalidate_token(&mut self, token: &str) {
        self.selections
            .retain(|_, selection| selection.token != token);
        self.previews.retain(|_, cached| cached.token != token);
    }
}

/// Extrae solo las entradas elegidas explícitamente y en el orden de la vista
/// previa. Rechaza vacíos, duplicados, IDs ajenos y lotes desmesurados.
pub(crate) fn select_entries(
    cached: &CachedLogPreview,
    entry_ids: &[String],
) -> Result<Vec<LogPreviewEntry>, LogsError> {
    if entry_ids.is_empty() {
        return Err(LogsError::EmptyEntrySelection);
    }
    if entry_ids.len() > HARD_MAX_ENTRIES {
        return Err(LogsError::TooManySelectedEntries {
            hard_max: HARD_MAX_ENTRIES,
        });
    }
    let mut chosen = HashSet::with_capacity(entry_ids.len());
    for entry_id in entry_ids {
        if !chosen.insert(entry_id.as_str()) {
            return Err(LogsError::DuplicateEntrySelection);
        }
        if !cached.entry_index.contains_key(entry_id) {
            return Err(LogsError::InvalidEntrySelection);
        }
    }
    Ok(cached
        .preview
        .entries
        .iter()
        .filter(|entry| chosen.contains(entry.entry_id.as_str()))
        .cloned()
        .collect())
}

fn valid_opaque_entry_id(value: &str) -> bool {
    if value.is_empty()
        || value.len() > MAX_OPAQUE_ID_CHARS
        || !value.is_ascii()
        || !value.as_bytes()[0].is_ascii_alphanumeric()
        || value.contains("..")
    {
        return false;
    }
    value
        .bytes()
        .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_' | b'.'))
}

fn valid_source_id(value: &str) -> bool {
    let Some(number) = value.strip_prefix("source-") else {
        return false;
    };
    !number.is_empty() && number.len() <= 4 && number.bytes().all(|byte| byte.is_ascii_digit())
}

fn validate_saved_content(
    policy: &AppliedLogPolicy,
    entries: &mut [LogPreviewEntry],
    duration_ms: u64,
) -> Result<(), LogsError> {
    policy
        .limits
        .validate()
        .map_err(|_| LogsError::SavedLogsInvalid)?;
    if let Some(window_ms) = policy.proximity_window_ms {
        ProximityWindow::new(window_ms).map_err(|_| LogsError::SavedLogsInvalid)?;
    }
    if entries.is_empty()
        || entries.len() > HARD_MAX_ENTRIES
        || entries.len() > policy.limits.max_entries
    {
        return Err(LogsError::SavedLogsInvalid);
    }
    let mut seen = HashSet::with_capacity(entries.len());
    for entry in entries {
        if !valid_opaque_entry_id(&entry.entry_id) || !seen.insert(entry.entry_id.clone()) {
            return Err(LogsError::SavedLogsInvalid);
        }
        if !valid_source_id(&entry.source_id)
            || entry.at_ms > duration_ms
            || entry.timestamp_offset_minutes.unsigned_abs() > 23 * 60 + 59
            || entry.original_level.is_empty()
            || entry.original_level.len() > 32
            || !entry
                .original_level
                .bytes()
                .all(|byte| byte.is_ascii_alphanumeric())
        {
            return Err(LogsError::SavedLogsInvalid);
        }
        if !entry.timestamp_utc.ends_with('Z')
            || ExplicitTimestamp::parse(entry.timestamp_utc.clone()).is_err()
        {
            return Err(LogsError::SavedLogsInvalid);
        }
        let sanitized = sanitize_message(&entry.message, policy.limits.max_message_chars);
        entry.message = sanitized.text;
        entry.anonymized |= sanitized.anonymized;
        entry.message_truncated |= sanitized.truncated;
        if entry.message.is_empty() {
            return Err(LogsError::SavedLogsInvalid);
        }
        if entry.correlated_evidence.len() > MAX_SAVED_CORRELATIONS_PER_ENTRY {
            return Err(LogsError::SavedLogsInvalid);
        }
        for correlated in &mut entry.correlated_evidence {
            if correlated.at_ms > duration_ms {
                return Err(LogsError::SavedLogsInvalid);
            }
            if let Some(label) = correlated.label.take() {
                let sanitized = sanitize_message(&label, MAX_EVIDENCE_LABEL_CHARS);
                correlated.label_truncated |= sanitized.truncated;
                correlated.label = if sanitized.text.is_empty() {
                    None
                } else {
                    Some(sanitized.text)
                };
            }
        }
    }
    Ok(())
}

/// Serializa la selección explícita y la escribe de forma atómica en
/// `logs.json`, sin tocar los originales del paquete ni releer los logs fuente.
pub(crate) fn save_selected_entries(
    bundle: &OpenedBundle,
    cached: &CachedLogPreview,
    entry_ids: &[String],
) -> Result<SavedApplicationLogsView, LogsError> {
    if cached.session_id != bundle.session_id() || cached.session_sha256 != bundle.session_sha256()
    {
        return Err(LogsError::SessionMismatch);
    }
    let mut entries = select_entries(cached, entry_ids)?;
    let policy = cached.preview.policy.clone();
    validate_saved_content(&policy, &mut entries, cached.preview.session.duration_ms)?;
    let file = SavedLogsFile {
        log_selection_version: SAVED_LOGS_VERSION.to_owned(),
        session_id: bundle.session_id().to_owned(),
        session_sha256: bundle.session_sha256().to_owned(),
        policy: policy.clone(),
        entries: entries.clone(),
    };
    let mut serialized =
        serde_json::to_string_pretty(&file).map_err(|_| LogsError::SavedLogsWriteFailed)?;
    serialized.push('\n');
    if serialized.len() > MAX_SAVED_LOGS_BYTES {
        return Err(LogsError::SavedLogsTooLarge {
            max_bytes: MAX_SAVED_LOGS_BYTES,
        });
    }
    write_saved_logs_file(bundle.root(), serialized.as_bytes())?;
    Ok(SavedApplicationLogsView {
        saved_version: SAVED_LOGS_VERSION.to_owned(),
        session_id: bundle.session_id().to_owned(),
        policy,
        entries,
    })
}

/// Valida `logs.json` contra la sesión y el hash vigentes; re-sanea mensajes y
/// etiquetas antes de devolver únicamente las entradas guardadas.
pub(crate) fn load_saved_view(
    bundle: &OpenedBundle,
    context: &SessionLogContext,
    bytes: &[u8],
) -> Result<SavedApplicationLogsView, LogsError> {
    if bytes.len() > MAX_SAVED_LOGS_BYTES {
        return Err(LogsError::SavedLogsTooLarge {
            max_bytes: MAX_SAVED_LOGS_BYTES,
        });
    }
    let text = std::str::from_utf8(bytes).map_err(|_| LogsError::SavedLogsInvalid)?;
    let mut file: SavedLogsFile =
        serde_json::from_str(text).map_err(|_| LogsError::SavedLogsInvalid)?;
    if file.log_selection_version != SAVED_LOGS_VERSION {
        return Err(LogsError::SavedLogsInvalid);
    }
    if file.session_id != bundle.session_id() || file.session_sha256 != bundle.session_sha256() {
        return Err(LogsError::SavedLogsSessionMismatch);
    }
    validate_saved_content(&file.policy, &mut file.entries, context.duration_ms)?;
    Ok(SavedApplicationLogsView {
        saved_version: file.log_selection_version,
        session_id: file.session_id,
        policy: file.policy,
        entries: file.entries,
    })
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

fn canonical_safe_root(root: &Path) -> Result<PathBuf, LogsError> {
    let meta = fs::symlink_metadata(root).map_err(|_| LogsError::SavedLogsPathUnsafe)?;
    if is_reparse_or_symlink(&meta) || !meta.is_dir() {
        return Err(LogsError::SavedLogsPathUnsafe);
    }
    let canonical = fs::canonicalize(root).map_err(|_| LogsError::SavedLogsPathUnsafe)?;
    let canonical_meta =
        fs::symlink_metadata(&canonical).map_err(|_| LogsError::SavedLogsPathUnsafe)?;
    if is_reparse_or_symlink(&canonical_meta) || !canonical_meta.is_dir() {
        return Err(LogsError::SavedLogsPathUnsafe);
    }
    Ok(canonical)
}

fn read_capped(path: &Path, max_bytes: usize) -> Result<Vec<u8>, LogsError> {
    let file = fs::File::open(path).map_err(|_| LogsError::SavedLogsInvalid)?;
    let mut bytes = Vec::new();
    file.take((max_bytes as u64).saturating_add(1))
        .read_to_end(&mut bytes)
        .map_err(|_| LogsError::SavedLogsInvalid)?;
    if bytes.len() > max_bytes {
        return Err(LogsError::SavedLogsTooLarge {
            max_bytes: MAX_SAVED_LOGS_BYTES,
        });
    }
    Ok(bytes)
}

pub(crate) fn read_saved_logs_file(root: &Path) -> Result<Option<Vec<u8>>, LogsError> {
    let root = canonical_safe_root(root)?;
    let target = root.join(LOGS_FILE_NAME);
    let meta = match fs::symlink_metadata(&target) {
        Ok(meta) => meta,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(_) => return Err(LogsError::SavedLogsInvalid),
    };
    if is_reparse_or_symlink(&meta) || !meta.is_file() {
        return Err(LogsError::SavedLogsPathUnsafe);
    }
    if meta.len() > MAX_SAVED_LOGS_BYTES as u64 {
        return Err(LogsError::SavedLogsTooLarge {
            max_bytes: MAX_SAVED_LOGS_BYTES,
        });
    }
    let canonical = fs::canonicalize(&target).map_err(|_| LogsError::SavedLogsPathUnsafe)?;
    if !canonical.starts_with(&root) {
        return Err(LogsError::SavedLogsPathUnsafe);
    }
    let final_meta = fs::symlink_metadata(&canonical).map_err(|_| LogsError::SavedLogsInvalid)?;
    if is_reparse_or_symlink(&final_meta) || !final_meta.is_file() {
        return Err(LogsError::SavedLogsPathUnsafe);
    }
    if final_meta.len() > MAX_SAVED_LOGS_BYTES as u64 {
        return Err(LogsError::SavedLogsTooLarge {
            max_bytes: MAX_SAVED_LOGS_BYTES,
        });
    }
    read_capped(&canonical, MAX_SAVED_LOGS_BYTES).map(Some)
}

pub(crate) fn write_saved_logs_file(root: &Path, bytes: &[u8]) -> Result<(), LogsError> {
    let root = canonical_safe_root(root)?;
    if bytes.len() > MAX_SAVED_LOGS_BYTES {
        return Err(LogsError::SavedLogsTooLarge {
            max_bytes: MAX_SAVED_LOGS_BYTES,
        });
    }
    let target = root.join(LOGS_FILE_NAME);
    match fs::symlink_metadata(&target) {
        Ok(meta) => {
            if is_reparse_or_symlink(&meta) || !meta.is_file() {
                return Err(LogsError::SavedLogsPathUnsafe);
            }
        }
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
        Err(_) => return Err(LogsError::SavedLogsPathUnsafe),
    }

    let pid = std::process::id();
    let mut temp_path: Option<PathBuf> = None;
    for attempt in 1..=64u32 {
        let candidate = root.join(format!("logs.json.tmp-{pid}-{attempt}"));
        match fs::symlink_metadata(&candidate) {
            Ok(_) => continue,
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
            Err(_) => return Err(LogsError::SavedLogsWriteFailed),
        }
        let write_result = (|| -> std::io::Result<()> {
            let mut file = fs::OpenOptions::new()
                .write(true)
                .create_new(true)
                .open(&candidate)?;
            file.write_all(bytes)?;
            file.sync_all()
        })();
        match write_result {
            Ok(()) => {
                temp_path = Some(candidate);
                break;
            }
            Err(_) => {
                let _ = fs::remove_file(&candidate);
                return Err(LogsError::SavedLogsWriteFailed);
            }
        }
    }
    let Some(temp_path) = temp_path else {
        return Err(LogsError::SavedLogsWriteFailed);
    };
    if fs::rename(&temp_path, &target).is_err() {
        let _ = fs::remove_file(&temp_path);
        return Err(LogsError::SavedLogsWriteFailed);
    }
    Ok(())
}
