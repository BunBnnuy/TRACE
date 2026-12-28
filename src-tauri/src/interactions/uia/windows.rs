//! Implementación Windows de las consultas UIA acotadas a un HWND/PID.

use std::ffi::c_void;
use std::sync::mpsc::{Receiver, Sender};
use std::time::Instant;

use windows::core::Interface;
use windows::Win32::Foundation::{HWND, POINT};
use windows::Win32::System::Com::{
    CoCreateInstance, CoInitializeEx, CoUninitialize, CLSCTX_INPROC_SERVER, COINIT_MULTITHREADED,
};
use windows::Win32::UI::Accessibility::{
    CUIAutomation, ExpandCollapseState_Collapsed, ExpandCollapseState_Expanded, IUIAutomation,
    IUIAutomation2, IUIAutomationElement, IUIAutomationExpandCollapsePattern,
    IUIAutomationSelectionItemPattern, IUIAutomationTogglePattern, ToggleState_Off, ToggleState_On,
    UIA_ExpandCollapsePatternId, UIA_SelectionItemPatternId, UIA_TogglePatternId,
};
use windows::Win32::UI::WindowsAndMessaging::{
    GetAncestor, GetWindowThreadProcessId, IsIconic, IsWindowVisible, GA_ROOT,
};

use trace_evidence::uia::UiaCaptureStatus;
use trace_evidence::UiaState;

use crate::interactions::logic::ScreenRect;
use crate::interactions::platform::{
    foreground_is_target, visible_rect_for_hwnd, window_identity_alive,
};

use super::logic::{may_read_name, RawUiaControl, UiaAttempt, UiaAttemptOutcome, UiaRequest};

const UIA_CONNECTION_TIMEOUT_MS: u32 = 500;
const UIA_TRANSACTION_TIMEOUT_MS: u32 = 500;

struct ComApartmentGuard;

impl Drop for ComApartmentGuard {
    fn drop(&mut self) {
        // SAFETY: equilibra el `CoInitializeEx` correcto del mismo hilo.
        unsafe { CoUninitialize() };
    }
}

fn init_uia() -> Result<(IUIAutomation, ComApartmentGuard), ()> {
    // SAFETY: el hilo UIA es dedicado y usa COM multihilo.
    let init = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) };
    if init.is_err() {
        return Err(());
    }
    let guard = ComApartmentGuard;
    // SAFETY: crea una instancia local de UI Automation en el hilo dedicado.
    let automation: IUIAutomation =
        unsafe { CoCreateInstance(&CUIAutomation, None, CLSCTX_INPROC_SERVER) }.map_err(|_| ())?;
    if let Ok(automation2) = automation.cast::<IUIAutomation2>() {
        // SAFETY: límites cooperativos para evitar esperas indefinidas en proveedores.
        let _ = unsafe { automation2.SetConnectionTimeout(UIA_CONNECTION_TIMEOUT_MS) };
        let _ = unsafe { automation2.SetTransactionTimeout(UIA_TRANSACTION_TIMEOUT_MS) };
    }
    Ok((automation, guard))
}

/// Bucle del hilo UIA: procesa peticiones en serie y responde siempre, aunque
/// COM/UIA no esté disponible, con un estado degradado explícito.
pub(super) fn worker_loop(
    base: Instant,
    requests: Receiver<UiaRequest>,
    results: Sender<UiaAttempt>,
) {
    match init_uia() {
        Ok((automation, _guard)) => {
            while let Ok(request) = requests.recv() {
                let outcome = query_control(&automation, &request);
                let observed_at_ms = base.elapsed().as_millis().min(u128::from(u64::MAX)) as u64;
                let attempt = UiaAttempt {
                    click_seq: request.click_seq,
                    observed_at_ms,
                    target_geometry: request.target_geometry,
                    outcome,
                };
                if results.send(attempt).is_err() {
                    break;
                }
            }
        }
        Err(()) => {
            for request in requests.iter() {
                let observed_at_ms = base.elapsed().as_millis().min(u128::from(u64::MAX)) as u64;
                let attempt = UiaAttempt {
                    click_seq: request.click_seq,
                    observed_at_ms,
                    target_geometry: request.target_geometry,
                    outcome: UiaAttemptOutcome::Degraded(UiaCaptureStatus::Unsupported),
                };
                if results.send(attempt).is_err() {
                    break;
                }
            }
        }
    }
}

fn target_still_valid(request: &UiaRequest) -> bool {
    let hwnd = HWND(request.target_hwnd as *mut c_void);
    if request.target_hwnd == 0
        || request.target_pid == 0
        || request
            .target_geometry
            .relative_point(request.point_x, request.point_y)
            .is_none()
        || !window_identity_alive(hwnd, request.target_pid)
        || !foreground_is_target(hwnd)
    {
        return false;
    }
    // SAFETY: consultas de solo lectura sobre el HWND objetivo ya validado.
    unsafe {
        if IsIconic(hwnd).as_bool() || !IsWindowVisible(hwnd).as_bool() {
            return false;
        }
    }
    visible_rect_for_hwnd(hwnd) == Some(request.target_geometry)
}

fn element_belongs_to_target(
    element: &IUIAutomationElement,
    target_hwnd: HWND,
    target_pid: u32,
) -> bool {
    // SAFETY: propiedades UIA de solo lectura del elemento devuelto por ElementFromPoint.
    let process_id = match unsafe { element.CurrentProcessId() } {
        Ok(process_id) if process_id > 0 => process_id as u32,
        _ => return false,
    };
    if process_id != target_pid {
        return false;
    }
    // SAFETY: propiedad UIA de solo lectura; el HWND nativo puede ser 0 en proveedores virtuales.
    match unsafe { element.CurrentNativeWindowHandle() } {
        Ok(hwnd) if !hwnd.0.is_null() => {
            let mut hwnd_pid = 0u32;
            // SAFETY: consulta de solo lectura del PID del HWND propiedad del elemento.
            let thread_id = unsafe { GetWindowThreadProcessId(hwnd, Some(&mut hwnd_pid)) };
            if thread_id == 0 || hwnd_pid != target_pid {
                return false;
            }
            // SAFETY: compara la raíz de la ventana del elemento con el objetivo.
            unsafe { GetAncestor(hwnd, GA_ROOT) == target_hwnd }
        }
        Ok(_) => true,
        Err(_) => false,
    }
}

fn query_control(automation: &IUIAutomation, request: &UiaRequest) -> UiaAttemptOutcome {
    if !target_still_valid(request) {
        return UiaAttemptOutcome::Degraded(UiaCaptureStatus::TargetChanged);
    }
    let point = POINT {
        x: request.point_x,
        y: request.point_y,
    };
    // SAFETY: consulta UIA acotada al punto del clic dentro del objetivo validado.
    let element = match unsafe { automation.ElementFromPoint(point) } {
        Ok(element) => element,
        Err(_) => return UiaAttemptOutcome::Degraded(UiaCaptureStatus::ProviderError),
    };
    let target_hwnd = HWND(request.target_hwnd as *mut c_void);
    if !element_belongs_to_target(&element, target_hwnd, request.target_pid) {
        return UiaAttemptOutcome::Degraded(UiaCaptureStatus::TargetChanged);
    }

    // Solo se leen propiedades estructurales/estado; nunca Value ni patrones de texto.
    // SAFETY: llamadas UIA de solo lectura sobre el elemento validado.
    let control_type_id = match unsafe { element.CurrentControlType() } {
        Ok(control_type) => control_type.0,
        Err(_) => return UiaAttemptOutcome::Degraded(UiaCaptureStatus::ProviderError),
    };
    // SAFETY: propiedad booleana de solo lectura; no accede al valor.
    let is_password = match unsafe { element.CurrentIsPassword() } {
        Ok(value) => value.as_bool(),
        Err(_) => return UiaAttemptOutcome::Degraded(UiaCaptureStatus::ProviderError),
    };
    // SAFETY: nombre de clase estructural; nunca se serializa.
    let class_name = unsafe { element.CurrentClassName() }
        .ok()
        .map(|class| class.to_string())
        .filter(|class| !class.trim().is_empty());

    // El nombre solo se consulta si el tipo no es contraseña, editable ni contenido.
    let name = if may_read_name(control_type_id, is_password, class_name.as_deref()) {
        // SAFETY: lectura del nombre accesible de un control de etiqueta seguro.
        match unsafe { element.CurrentName() } {
            Ok(name) => {
                let value = name.to_string();
                if value.trim().is_empty() {
                    None
                } else {
                    Some(value)
                }
            }
            Err(_) => return UiaAttemptOutcome::Degraded(UiaCaptureStatus::ProviderError),
        }
    } else {
        None
    };
    // SAFETY: AutomationId estructural de solo lectura; no es el valor del control.
    let automation_id = unsafe { element.CurrentAutomationId() }
        .ok()
        .map(|id| id.to_string())
        .filter(|id| !id.trim().is_empty());

    // SAFETY: propiedades de estado de solo lectura.
    let enabled = unsafe { element.CurrentIsEnabled() }
        .map(|value| value.as_bool())
        .unwrap_or(false);
    // SAFETY: propiedad de foco de solo lectura.
    let focused = unsafe { element.CurrentHasKeyboardFocus() }
        .map(|value| value.as_bool())
        .unwrap_or(false);
    // SAFETY: propiedad de visibilidad de solo lectura.
    let offscreen = unsafe { element.CurrentIsOffscreen() }
        .map(|value| value.as_bool())
        .unwrap_or(false);

    let selected = unsafe {
        element.GetCurrentPatternAs::<IUIAutomationSelectionItemPattern>(UIA_SelectionItemPatternId)
    }
    .ok()
    .and_then(|pattern| unsafe { pattern.CurrentIsSelected() }.ok())
    .map(|value| value.as_bool())
    .unwrap_or(false);

    // SAFETY: patrón de estado expandido/colapsado; no lee valores.
    let expanded = unsafe {
        element
            .GetCurrentPatternAs::<IUIAutomationExpandCollapsePattern>(UIA_ExpandCollapsePatternId)
    }
    .ok()
    .and_then(|pattern| unsafe { pattern.CurrentExpandCollapseState() }.ok())
    .and_then(|state| {
        if state == ExpandCollapseState_Expanded {
            Some(true)
        } else if state == ExpandCollapseState_Collapsed {
            Some(false)
        } else {
            None
        }
    });

    // SAFETY: patrón de estado marcado/desmarcado; no lee valores.
    let checked =
        unsafe { element.GetCurrentPatternAs::<IUIAutomationTogglePattern>(UIA_TogglePatternId) }
            .ok()
            .and_then(|pattern| unsafe { pattern.CurrentToggleState() }.ok())
            .and_then(|state| {
                if state == ToggleState_On {
                    Some(true)
                } else if state == ToggleState_Off {
                    Some(false)
                } else {
                    None
                }
            });

    // SAFETY: rectángulo de pantalla de solo lectura; se recorta en lógica pura.
    let rect = match unsafe { element.CurrentBoundingRectangle() } {
        Ok(rect) => rect,
        Err(_) => return UiaAttemptOutcome::Degraded(UiaCaptureStatus::ProviderError),
    };
    let width = i64::from(rect.right) - i64::from(rect.left);
    let height = i64::from(rect.bottom) - i64::from(rect.top);
    if width <= 0 || height <= 0 {
        return UiaAttemptOutcome::Degraded(UiaCaptureStatus::ProviderError);
    }
    let Ok(width) = u32::try_from(width) else {
        return UiaAttemptOutcome::Degraded(UiaCaptureStatus::ProviderError);
    };
    let Ok(height) = u32::try_from(height) else {
        return UiaAttemptOutcome::Degraded(UiaCaptureStatus::ProviderError);
    };

    if !target_still_valid(request) {
        return UiaAttemptOutcome::Degraded(UiaCaptureStatus::TargetChanged);
    }

    UiaAttemptOutcome::Captured(RawUiaControl {
        automation_id,
        control_type_id,
        name,
        is_password,
        class_name,
        state: UiaState {
            enabled,
            focused,
            selected,
            expanded,
            checked,
            offscreen,
            read_only: false,
        },
        bounds: ScreenRect {
            left: rect.left,
            top: rect.top,
            width,
            height,
        },
    })
}
