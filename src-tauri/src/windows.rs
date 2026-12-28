use serde::Serialize;

/// Datos de una ventana real de nivel superior en Windows.
///
/// Los nombres de campo se serializan en camelCase para el frontend.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct WindowInfo {
    /// Identificador HWND en hexadecimal, por ejemplo `0x001A0B2C`.
    pub handle: String,
    pub title: String,
    pub process_id: u32,
    /// Nombre del ejecutable; es `None` si Windows no permite consultarlo.
    pub process_name: Option<String>,
    pub is_minimized: bool,
    pub is_foreground: bool,
    /// Región visible en píxeles físicos; 0 si la ventana está minimizada.
    pub width: i32,
    pub height: i32,
}

#[cfg(target_os = "windows")]
mod platform {
    use super::WindowInfo;
    use std::ffi::c_void;
    use std::mem::size_of;
    use std::path::Path;
    use windows::core::{BOOL, PWSTR};
    use windows::Win32::Foundation::{CloseHandle, HWND, LPARAM, RECT, TRUE};
    use windows::Win32::Graphics::Dwm::{
        DwmGetWindowAttribute, DWMWA_CLOAKED, DWMWA_EXTENDED_FRAME_BOUNDS,
    };
    use windows::Win32::System::Threading::{
        OpenProcess, QueryFullProcessImageNameW, PROCESS_NAME_WIN32,
        PROCESS_QUERY_LIMITED_INFORMATION,
    };
    use windows::Win32::UI::WindowsAndMessaging::{
        EnumWindows, GetClassNameW, GetForegroundWindow, GetWindowRect, GetWindowTextLengthW,
        GetWindowTextW, GetWindowThreadProcessId, IsIconic, IsWindowVisible,
    };

    unsafe extern "system" fn collect_visible_window(hwnd: HWND, lparam: LPARAM) -> BOOL {
        // SAFETY: `lparam` es el puntero a `Vec<HWND>` creado en
        // `list_visible_windows` y EnumWindows es síncrono.
        let handles = unsafe { &mut *(lparam.0 as *mut Vec<HWND>) };
        // SAFETY: hwnd lo entrega EnumWindows y solo se consulta su estado.
        if unsafe { IsWindowVisible(hwnd) }.as_bool() {
            handles.push(hwnd);
        }
        TRUE
    }

    fn format_handle(hwnd: HWND) -> String {
        format!("0x{:08X}", hwnd.0 as usize)
    }

    fn is_cloaked(hwnd: HWND) -> bool {
        let mut cloaked: u32 = 0;
        // SAFETY: el búfer y su tamaño corresponden a DWMWA_CLOAKED (UINT).
        let result = unsafe {
            DwmGetWindowAttribute(
                hwnd,
                DWMWA_CLOAKED,
                (&mut cloaked as *mut u32).cast::<c_void>(),
                size_of::<u32>() as u32,
            )
        };
        result.is_ok() && cloaked != 0
    }

    fn is_shell_surface(hwnd: HWND) -> bool {
        let mut buffer = [0u16; 256];
        // SAFETY: el búfer es válido y tiene capacidad para el nombre de clase.
        let copied = unsafe { GetClassNameW(hwnd, &mut buffer) };
        if copied <= 0 {
            return false;
        }

        let class_name = String::from_utf16_lossy(&buffer[..copied as usize]);
        matches!(
            class_name.as_str(),
            "Progman" | "WorkerW" | "Shell_TrayWnd" | "Shell_SecondaryTrayWnd"
        )
    }

    fn window_title(hwnd: HWND) -> Option<String> {
        // SAFETY: consulta de solo lectura sobre un HWND enumerado.
        let length = unsafe { GetWindowTextLengthW(hwnd) };
        if length <= 0 {
            return None;
        }

        // Se reserva un elemento adicional para el terminador nulo.
        let mut buffer = vec![0u16; length as usize + 1];
        // SAFETY: el búfer tiene capacidad suficiente para `length + 1` UTF-16.
        let copied = unsafe { GetWindowTextW(hwnd, &mut buffer) };
        if copied <= 0 {
            return None;
        }

        let title = String::from_utf16_lossy(&buffer[..copied as usize])
            .trim()
            .to_string();
        if title.is_empty() {
            None
        } else {
            Some(title)
        }
    }

    fn process_name(process_id: u32) -> Option<String> {
        // SAFETY: abre el proceso con el mínimo acceso necesario para leer su ruta.
        let process =
            unsafe { OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, process_id) }.ok()?;

        let mut buffer = vec![0u16; 4096];
        let mut length = buffer.len() as u32;
        // SAFETY: el búfer es válido y `length` refleja su capacidad en UTF-16.
        let result = unsafe {
            QueryFullProcessImageNameW(
                process,
                PROCESS_NAME_WIN32,
                PWSTR(buffer.as_mut_ptr()),
                &mut length,
            )
        };
        // SAFETY: el identificador se abrió en esta función y ya no se usa.
        let _ = unsafe { CloseHandle(process) };

        result.ok()?;
        if length == 0 {
            return None;
        }

        let full_path = String::from_utf16_lossy(&buffer[..length as usize]);
        Path::new(&full_path)
            .file_name()
            .map(|name| name.to_string_lossy().into_owned())
    }

    fn window_dimensions(hwnd: HWND, minimized: bool) -> (i32, i32) {
        if minimized {
            return (0, 0);
        }

        let mut bounds = RECT::default();
        // SAFETY: `bounds` es un RECT válido para DWMWA_EXTENDED_FRAME_BOUNDS.
        let dwm_result = unsafe {
            DwmGetWindowAttribute(
                hwnd,
                DWMWA_EXTENDED_FRAME_BOUNDS,
                (&mut bounds as *mut RECT).cast::<c_void>(),
                size_of::<RECT>() as u32,
            )
        };

        let rect = if dwm_result.is_ok() {
            bounds
        } else {
            let mut fallback = RECT::default();
            // SAFETY: `fallback` es un RECT válido y la ventana proviene de EnumWindows.
            if unsafe { GetWindowRect(hwnd, &mut fallback) }.is_err() {
                return (0, 0);
            }
            fallback
        };

        (
            (rect.right - rect.left).max(0),
            (rect.bottom - rect.top).max(0),
        )
    }

    pub fn list_visible_windows() -> Result<Vec<WindowInfo>, String> {
        let mut handles: Vec<HWND> = Vec::new();
        let lparam = LPARAM((&mut handles as *mut Vec<HWND>) as isize);

        // SAFETY: el callback solo vive durante esta llamada y el puntero a
        // `handles` permanece válido hasta que EnumWindows retorna.
        unsafe { EnumWindows(Some(collect_visible_window), lparam) }.map_err(|error| {
            format!("No se pudieron enumerar las ventanas de Windows ({error}).")
        })?;

        let current_process_id = std::process::id();
        // SAFETY: consulta de solo lectura; puede devolver NULL si no hay primer plano.
        let foreground_window = unsafe { GetForegroundWindow() };
        let mut windows = Vec::with_capacity(handles.len());

        for hwnd in handles {
            // Se omiten ventanas fantasma de UWP, superficies del escritorio
            // y ventanas sin título visible.
            if is_cloaked(hwnd) || is_shell_surface(hwnd) {
                continue;
            }
            let Some(title) = window_title(hwnd) else {
                continue;
            };

            let mut process_id: u32 = 0;
            // SAFETY: `process_id` apunta a un u32 válido.
            unsafe { GetWindowThreadProcessId(hwnd, Some(&mut process_id)) };
            if process_id == 0 || process_id == current_process_id {
                continue;
            }

            // SAFETY: consultas de solo lectura sobre un HWND enumerado.
            let is_minimized = unsafe { IsIconic(hwnd) }.as_bool();
            let (width, height) = window_dimensions(hwnd, is_minimized);

            windows.push(WindowInfo {
                handle: format_handle(hwnd),
                title,
                process_id,
                process_name: process_name(process_id),
                is_minimized,
                is_foreground: hwnd == foreground_window,
                width,
                height,
            });
        }

        windows.sort_by(|left, right| {
            left.title
                .to_lowercase()
                .cmp(&right.title.to_lowercase())
                .then_with(|| left.process_id.cmp(&right.process_id))
                .then_with(|| left.handle.cmp(&right.handle))
        });

        Ok(windows)
    }
}

#[cfg(not(target_os = "windows"))]
mod platform {
    use super::WindowInfo;

    pub fn list_visible_windows() -> Result<Vec<WindowInfo>, String> {
        Err("La detección de ventanas solo está disponible en Windows.".to_string())
    }
}

pub fn list_visible_windows() -> Result<Vec<WindowInfo>, String> {
    platform::list_visible_windows()
}
