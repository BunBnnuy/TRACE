//! Integración Tauri de `trace-logs` con paquetes de revisión v0.2/v0.3.
//!
//! El frontend nunca aporta rutas: el selector nativo multiarchivo es la única
//! entrada de rutas, que quedan en memoria del backend asociadas a tokens
//! opacos de sesión, selección y vista previa. Cada operación revalida el token
//! de sesión, el identificador de sesión, el hash de `session.json` y la
//! vigencia de selecciones/vistas previas. Guardar y reabrir usan únicamente
//! `logs.json` (separado de los originales) mediante escritura atómica.

mod logic;

#[cfg(test)]
mod tests;

#[cfg(target_os = "windows")]
#[path = "windows.rs"]
mod platform;

#[cfg(not(target_os = "windows"))]
mod platform {
    use std::path::PathBuf;

    use super::logic::LogsError;

    pub(super) fn choose_log_files(_owner_hwnd: isize) -> Result<Option<Vec<PathBuf>>, LogsError> {
        Err(LogsError::LogDialogUnavailable)
    }
}

use std::path::PathBuf;
use std::sync::{Arc, Mutex, MutexGuard};

use tauri::State;
use trace_logs::{LogPreview, HARD_MAX_SOURCES};

use crate::review::{OpenedBundle, ReviewManager};
use logic::{CachedLogPreview, LogSelection, LogsStore, SessionLogContext};
pub(crate) use logic::{
    LogSourceSelectionView, LogsError, PreviewApplicationLogsRequest, PreviewApplicationLogsView,
    SaveApplicationLogsRequest, SavedApplicationLogsView,
};

/// Estado en memoria del backend de logs; las rutas nunca salen de él.
#[derive(Clone)]
pub struct LogsManager {
    inner: Arc<Mutex<LogsStore>>,
}

impl Default for LogsManager {
    fn default() -> Self {
        Self {
            inner: Arc::new(Mutex::new(LogsStore::default())),
        }
    }
}

impl LogsManager {
    fn store(&self) -> MutexGuard<'_, LogsStore> {
        self.inner
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
    }

    /// Invalida todas las selecciones y vistas previas de una sesión.
    pub(crate) fn invalidate_session_token(&self, token: &str) {
        self.store().invalidate_token(token);
    }

    fn insert_selection(
        &self,
        token: &str,
        session_id: &str,
        session_sha256: &str,
        paths: Vec<PathBuf>,
    ) -> LogSourceSelectionView {
        self.store()
            .insert_selection(token, session_id, session_sha256, paths)
    }

    fn get_selection(
        &self,
        token: &str,
        session_id: &str,
        session_sha256: &str,
        selection_id: &str,
    ) -> Result<LogSelection, LogsError> {
        self.store()
            .get_selection(token, session_id, session_sha256, selection_id)
    }

    fn insert_preview(
        &self,
        token: &str,
        session_id: &str,
        session_sha256: &str,
        selection_id: &str,
        preview: LogPreview,
    ) -> Result<PreviewApplicationLogsView, LogsError> {
        self.store()
            .insert_preview(token, session_id, session_sha256, selection_id, preview)
    }

    fn get_preview(
        &self,
        token: &str,
        session_id: &str,
        session_sha256: &str,
        preview_id: &str,
    ) -> Result<CachedLogPreview, LogsError> {
        self.store()
            .get_preview(token, session_id, session_sha256, preview_id)
    }

    fn remove_preview(&self, token: &str, preview_id: &str) {
        self.store().remove_preview(token, preview_id);
    }

    fn remove_selection(&self, token: &str, selection_id: &str) {
        self.store().remove_selection(token, selection_id);
    }
}

fn resolve_session(
    review: &ReviewManager,
    logs: &LogsManager,
    token: &str,
    session_id: &str,
) -> Result<(OpenedBundle, SessionLogContext), LogsError> {
    let bundle = match review.get(token) {
        Ok(bundle) => bundle,
        Err(_) => {
            logs.invalidate_session_token(token);
            return Err(LogsError::SessionNotFound);
        }
    };
    if bundle.session_id() != session_id {
        return Err(LogsError::SessionMismatch);
    }
    match logic::session_log_context(&bundle) {
        Ok(context) => Ok((bundle, context)),
        Err(error) => {
            logs.invalidate_session_token(token);
            Err(error)
        }
    }
}

/// Inserta una selección ya obtenida del selector nativo (o de una prueba
/// sintética) tras validar token, sesión y hash.
#[cfg(test)]
pub(crate) fn install_selection_blocking(
    review: &ReviewManager,
    logs: &LogsManager,
    token: &str,
    session_id: &str,
    paths: Vec<PathBuf>,
) -> Result<LogSourceSelectionView, LogsError> {
    let (_bundle, context) = resolve_session(review, logs, token, session_id)?;
    Ok(logs.insert_selection(token, &context.session_id, &context.session_sha256, paths))
}

fn choose_log_sources_blocking(
    review: &ReviewManager,
    logs: &LogsManager,
    token: &str,
    session_id: &str,
    owner_hwnd: isize,
) -> Result<Option<LogSourceSelectionView>, LogsError> {
    let (_bundle_before, context_before) = resolve_session(review, logs, token, session_id)?;
    let Some(paths) = platform::choose_log_files(owner_hwnd)? else {
        return Ok(None);
    };
    if paths.is_empty() {
        return Ok(None);
    }
    if paths.len() > HARD_MAX_SOURCES {
        return Err(LogsError::TooManySources {
            selected: paths.len(),
            hard_max: HARD_MAX_SOURCES,
        });
    }
    let (_bundle_after, context_after) = resolve_session(review, logs, token, session_id)?;
    if context_after.session_sha256 != context_before.session_sha256 {
        logs.invalidate_session_token(token);
        return Err(LogsError::SessionChanged);
    }
    let view = logs.insert_selection(
        token,
        &context_after.session_id,
        &context_after.session_sha256,
        paths,
    );
    Ok(Some(view))
}

pub(crate) fn preview_application_logs_blocking(
    review: &ReviewManager,
    logs: &LogsManager,
    token: &str,
    request: PreviewApplicationLogsRequest,
) -> Result<PreviewApplicationLogsView, LogsError> {
    let (_bundle, context) = resolve_session(review, logs, token, &request.session_id)?;
    let selection = logs.get_selection(
        token,
        &context.session_id,
        &context.session_sha256,
        &request.selection_id,
    )?;
    let log_request = logic::build_preview_request(&context, &selection, &request)?;
    let preview = trace_logs::preview_logs(&log_request).map_err(LogsError::from)?;

    let (_bundle_after, context_after) = resolve_session(review, logs, token, &request.session_id)?;
    if context_after.session_sha256 != context.session_sha256 {
        logs.invalidate_session_token(token);
        return Err(LogsError::SessionChanged);
    }
    logs.insert_preview(
        token,
        &context.session_id,
        &context.session_sha256,
        &selection.selection_id,
        preview,
    )
}

pub(crate) fn discard_application_log_preview_blocking(
    review: &ReviewManager,
    logs: &LogsManager,
    token: &str,
    session_id: &str,
    preview_id: &str,
) -> Result<(), LogsError> {
    let (_bundle, _context) = resolve_session(review, logs, token, session_id)?;
    logs.remove_preview(token, preview_id);
    Ok(())
}

pub(crate) fn discard_log_source_selection_blocking(
    review: &ReviewManager,
    logs: &LogsManager,
    token: &str,
    session_id: &str,
    selection_id: &str,
) -> Result<(), LogsError> {
    let (_bundle, _context) = resolve_session(review, logs, token, session_id)?;
    logs.remove_selection(token, selection_id);
    Ok(())
}

pub(crate) fn save_application_log_entries_blocking(
    review: &ReviewManager,
    logs: &LogsManager,
    token: &str,
    request: SaveApplicationLogsRequest,
) -> Result<SavedApplicationLogsView, LogsError> {
    let (bundle, context) = resolve_session(review, logs, token, &request.session_id)?;
    let cached = logs.get_preview(
        token,
        &context.session_id,
        &context.session_sha256,
        &request.preview_id,
    )?;
    logic::save_selected_entries(&bundle, &cached, &request.entry_ids)
}

pub(crate) fn open_saved_application_logs_blocking(
    review: &ReviewManager,
    logs: &LogsManager,
    token: &str,
    session_id: &str,
) -> Result<Option<SavedApplicationLogsView>, LogsError> {
    let (bundle, context) = resolve_session(review, logs, token, session_id)?;
    let Some(bytes) = logic::read_saved_logs_file(bundle.root())? else {
        return Ok(None);
    };
    logic::load_saved_view(&bundle, &context, &bytes).map(Some)
}

/// Abre el selector nativo multiarchivo de logs locales y devuelve una
/// selección opaca ligada a la sesión revisada.
#[tauri::command]
pub(crate) async fn choose_log_sources(
    window: tauri::WebviewWindow,
    token: String,
    session_id: String,
    review: State<'_, ReviewManager>,
    logs: State<'_, LogsManager>,
) -> Result<Option<LogSourceSelectionView>, LogsError> {
    #[cfg(target_os = "windows")]
    let owner_hwnd = window
        .hwnd()
        .map_err(|_| LogsError::LogDialogUnavailable)?
        .0 as isize;
    #[cfg(not(target_os = "windows"))]
    let owner_hwnd = {
        let _ = window;
        0isize
    };
    let review = review.inner().clone();
    let logs = logs.inner().clone();
    tauri::async_runtime::spawn_blocking(move || {
        choose_log_sources_blocking(&review, &logs, &token, &session_id, owner_hwnd)
    })
    .await
    .map_err(|_| LogsError::SessionTaskFailed)?
}

/// Genera una vista previa saneada y acotada con `trace-logs` y la conserva
/// bajo IDs opacos de vista y entradas.
#[tauri::command]
pub(crate) async fn preview_application_logs(
    token: String,
    request: PreviewApplicationLogsRequest,
    review: State<'_, ReviewManager>,
    logs: State<'_, LogsManager>,
) -> Result<PreviewApplicationLogsView, LogsError> {
    let review = review.inner().clone();
    let logs = logs.inner().clone();
    tauri::async_runtime::spawn_blocking(move || {
        preview_application_logs_blocking(&review, &logs, &token, request)
    })
    .await
    .map_err(|_| LogsError::SessionTaskFailed)?
}

/// Descarta una vista previa en caché sin escribir archivos.
#[tauri::command]
pub(crate) async fn discard_application_log_preview(
    token: String,
    session_id: String,
    preview_id: String,
    review: State<'_, ReviewManager>,
    logs: State<'_, LogsManager>,
) -> Result<(), LogsError> {
    let review = review.inner().clone();
    let logs = logs.inner().clone();
    tauri::async_runtime::spawn_blocking(move || {
        discard_application_log_preview_blocking(&review, &logs, &token, &session_id, &preview_id)
    })
    .await
    .map_err(|_| LogsError::SessionTaskFailed)?
}

/// Descarta una selección de fuentes y las vistas previas derivadas de ella.
#[tauri::command]
pub(crate) async fn discard_log_source_selection(
    token: String,
    session_id: String,
    selection_id: String,
    review: State<'_, ReviewManager>,
    logs: State<'_, LogsManager>,
) -> Result<(), LogsError> {
    let review = review.inner().clone();
    let logs = logs.inner().clone();
    tauri::async_runtime::spawn_blocking(move || {
        discard_log_source_selection_blocking(&review, &logs, &token, &session_id, &selection_id)
    })
    .await
    .map_err(|_| LogsError::SessionTaskFailed)?
}

/// Guarda de forma atómica en `logs.json` solo las entradas elegidas por ID
/// opaco de la vista previa vigente.
#[tauri::command]
pub(crate) async fn save_application_log_entries(
    token: String,
    request: SaveApplicationLogsRequest,
    review: State<'_, ReviewManager>,
    logs: State<'_, LogsManager>,
) -> Result<SavedApplicationLogsView, LogsError> {
    let review = review.inner().clone();
    let logs = logs.inner().clone();
    tauri::async_runtime::spawn_blocking(move || {
        save_application_log_entries_blocking(&review, &logs, &token, request)
    })
    .await
    .map_err(|_| LogsError::SessionTaskFailed)?
}

/// Reabre `logs.json` si pertenece a la sesión y hash vigentes; devuelve
/// `None` si aún no hay selección guardada.
#[tauri::command]
pub(crate) async fn open_saved_application_logs(
    token: String,
    session_id: String,
    review: State<'_, ReviewManager>,
    logs: State<'_, LogsManager>,
) -> Result<Option<SavedApplicationLogsView>, LogsError> {
    let review = review.inner().clone();
    let logs = logs.inner().clone();
    tauri::async_runtime::spawn_blocking(move || {
        open_saved_application_logs_blocking(&review, &logs, &token, &session_id)
    })
    .await
    .map_err(|_| LogsError::SessionTaskFailed)?
}
