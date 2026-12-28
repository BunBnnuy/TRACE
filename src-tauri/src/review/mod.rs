//! Revisión local de paquetes TRACE v0.2 y v0.3.
//!
//! El backend abre el paquete mediante el selector nativo o el último export
//! propio, valida `session.json` con los contratos reales de `trace-evidence`,
//! registra una raíz canónica bajo un token opaco y atiende capturas por ID y
//! guardado separado en `review.json`. El frontend no puede pasar rutas.

mod logic;
#[cfg(test)]
mod tests;

#[cfg(target_os = "windows")]
#[path = "windows.rs"]
mod platform;

#[cfg(not(target_os = "windows"))]
mod platform {
    pub(super) fn choose_review_folder(_owner_hwnd: isize) -> Result<Option<String>, String> {
        Err("La revisión local solo está disponible en Windows.".to_owned())
    }
}

use std::collections::{HashMap, VecDeque};
use std::path::Path;
use std::sync::{Arc, Mutex};

#[cfg(test)]
pub(crate) use logic::open_bundle_at;
pub(crate) use logic::OpenedBundle;
pub(crate) use logic::{OpenedBundleRef, ReviewBundleView, ReviewDraft, ReviewScreenshotView};
use tauri::State;

const MAX_OPEN_BUNDLES: usize = 8;

#[derive(Default)]
struct ManagerState {
    next_token: u64,
    order: VecDeque<String>,
    bundles: HashMap<String, OpenedBundle>,
}

/// Estado compartido de paquetes abiertos; solo contiene tokens opacos.
#[derive(Clone, Default)]
pub struct ReviewManager {
    inner: Arc<Mutex<ManagerState>>,
}

impl ReviewManager {
    pub(crate) fn insert(&self, bundle: OpenedBundle) -> ReviewBundleView {
        let mut guard = self
            .inner
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        while guard.bundles.len() >= MAX_OPEN_BUNDLES {
            if let Some(oldest) = guard.order.pop_front() {
                guard.bundles.remove(&oldest);
            } else {
                break;
            }
        }
        guard.next_token = guard.next_token.saturating_add(1);
        let token = format!("review-{}-{}", std::process::id(), guard.next_token);
        guard.order.push_back(token.clone());
        let view = bundle.view(token.clone());
        guard.bundles.insert(token, bundle);
        view
    }

    pub(crate) fn get(&self, token: &str) -> Result<OpenedBundle, String> {
        if token.is_empty() || token.len() > 120 {
            return Err(
                "El paquete abierto ya no está disponible. Ábrelo de nuevo con el selector local."
                    .to_owned(),
            );
        }
        let guard = self
            .inner
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        guard.bundles.get(token).cloned().ok_or_else(|| {
            "El paquete abierto ya no está disponible. Ábrelo de nuevo con el selector local."
                .to_owned()
        })
    }

    pub(crate) fn remove(&self, token: &str) {
        let mut guard = self
            .inner
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        guard.bundles.remove(token);
        guard.order.retain(|candidate| candidate != token);
    }

    /// Resuelve un paquete abierto por su token para exportarlo como incidente.
    pub(crate) fn bundle_ref(&self, token: &str) -> Result<OpenedBundleRef, String> {
        Ok(self.get(token)?.export_ref())
    }
}

#[cfg(test)]
pub(crate) fn insert_bundle_for_test(
    manager: &ReviewManager,
    path: &Path,
) -> Result<ReviewBundleView, String> {
    let bundle = logic::open_bundle_at(path)?;
    Ok(manager.insert(bundle))
}

/// Abre una raíz ya resuelta por otro módulo backend (por ejemplo, el catálogo)
/// y la registra bajo un token opaco. La ruta nunca se devuelve al frontend.
pub(crate) fn open_bundle_from_host(
    manager: &ReviewManager,
    root: &Path,
) -> Result<ReviewBundleView, String> {
    let bundle = logic::open_bundle_at(root)?;
    Ok(manager.insert(bundle))
}

fn choose_and_open(
    manager: &ReviewManager,
    owner_hwnd: isize,
) -> Result<Option<ReviewBundleView>, String> {
    let Some(selected) = platform::choose_review_folder(owner_hwnd)? else {
        return Ok(None);
    };
    let bundle = logic::open_bundle_at(Path::new(&selected))?;
    Ok(Some(manager.insert(bundle)))
}

fn open_last_exported(manager: &ReviewManager) -> Result<ReviewBundleView, String> {
    let path = crate::interactions::last_exported_bundle().ok_or_else(|| {
        "No hay ningún paquete exportado disponible para revisar en esta ejecución.".to_owned()
    })?;
    let bundle = logic::open_bundle_at(&path)?;
    Ok(manager.insert(bundle))
}

fn load_screenshot(
    manager: &ReviewManager,
    token: &str,
    screenshot_id: &str,
) -> Result<ReviewScreenshotView, String> {
    let bundle = manager.get(token)?;
    bundle.load_screenshot(screenshot_id)
}

fn persist_review(
    manager: &ReviewManager,
    token: &str,
    draft: &ReviewDraft,
) -> Result<ReviewDraft, String> {
    let bundle = manager.get(token)?;
    bundle.save_review(draft)
}

/// Abre el selector nativo de carpeta y valida el paquete elegido.
#[tauri::command]
pub(crate) async fn choose_review_bundle(
    window: tauri::WebviewWindow,
    state: State<'_, ReviewManager>,
) -> Result<Option<ReviewBundleView>, String> {
    #[cfg(target_os = "windows")]
    let owner_hwnd = window
        .hwnd()
        .map_err(|_| {
            "No se pudo identificar la ventana de TRACE para abrir el selector de paquete."
                .to_owned()
        })?
        .0 as isize;
    #[cfg(not(target_os = "windows"))]
    let owner_hwnd = {
        let _ = window;
        0isize
    };
    let manager = state.inner().clone();
    tauri::async_runtime::spawn_blocking(move || choose_and_open(&manager, owner_hwnd))
        .await
        .map_err(|_| {
            "No se pudo abrir el selector de paquete nativo. Vuelve a intentarlo.".to_owned()
        })?
}

/// Abre el último paquete exportado por este backend, sin aceptar rutas del frontend.
#[tauri::command]
pub(crate) async fn open_review_exported(
    state: State<'_, ReviewManager>,
) -> Result<ReviewBundleView, String> {
    let manager = state.inner().clone();
    tauri::async_runtime::spawn_blocking(move || open_last_exported(&manager))
        .await
        .map_err(|_| "No se pudo abrir el paquete exportado para revisar.".to_owned())?
}

/// Carga una captura por ID validado del catálogo del paquete abierto.
#[tauri::command]
pub(crate) async fn load_review_screenshot(
    state: State<'_, ReviewManager>,
    token: String,
    screenshot: String,
) -> Result<ReviewScreenshotView, String> {
    let manager = state.inner().clone();
    tauri::async_runtime::spawn_blocking(move || load_screenshot(&manager, &token, &screenshot))
        .await
        .map_err(|_| "No se pudo cargar la captura del paquete local.".to_owned())?
}

/// Guarda el borrador de revisión en `review.json` separado del paquete original.
#[tauri::command]
pub(crate) async fn save_review(
    state: State<'_, ReviewManager>,
    token: String,
    review: ReviewDraft,
) -> Result<ReviewDraft, String> {
    let manager = state.inner().clone();
    tauri::async_runtime::spawn_blocking(move || persist_review(&manager, &token, &review))
        .await
        .map_err(|_| "No se pudo guardar la revisión del paquete local.".to_owned())?
}

/// Libera la referencia en memoria del paquete abierto y sus artefactos de logs.
#[tauri::command]
pub(crate) fn close_review_bundle(
    state: State<'_, ReviewManager>,
    logs: State<'_, crate::logs::LogsManager>,
    incident: State<'_, crate::incident::IncidentManager>,
    analysis: State<'_, crate::analysis::AnalysisManager>,
    token: String,
) {
    // Cambiar de sesión o cerrar el paquete cancela el trabajo activo y
    // descarta vistas previas, informes y tokens de paquetes exportados.
    analysis.inner().cancel_for_bundle(&token);
    let removed_tokens = incident.inner().invalidate_bundle_exports(&token);
    analysis.inner().invalidate_tokens(&removed_tokens);
    state.inner().remove(&token);
    logs.invalidate_session_token(&token);
}
