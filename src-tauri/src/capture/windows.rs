//! Captura dirigida de una ventana Windows y selector nativo de carpeta.
//!
//! Los píxeles se obtienen exclusivamente con `PrintWindow` sobre el HWND
//! seleccionado, en un DC en memoria. No se consulta ni se copia el escritorio,
//! por lo que las ventanas superpuestas ajenas no forman parte de la captura.

use std::ffi::c_void;
use std::mem::size_of;
use std::path::Path;
use std::ptr;

use windows::core::{w, PWSTR};
use windows::Wdk::System::SystemServices::RtlGetVersion;
use windows::Win32::Foundation::{CloseHandle, ERROR_CANCELLED, HWND, RECT, SYSTEMTIME};
use windows::Win32::Graphics::Dwm::{
    DwmGetWindowAttribute, DWMWA_CLOAKED, DWMWA_EXTENDED_FRAME_BOUNDS,
};
use windows::Win32::Graphics::Gdi::{
    CreateCompatibleDC, CreateDIBSection, DeleteDC, DeleteObject, GdiFlush, SelectObject,
    BITMAPINFO, BITMAPINFOHEADER, BI_RGB, DIB_RGB_COLORS, HBITMAP, HDC, HGDIOBJ,
};
use windows::Win32::Storage::Xps::{PrintWindow, PRINT_WINDOW_FLAGS};
use windows::Win32::System::Com::{
    CoCreateInstance, CoInitializeEx, CoTaskMemFree, CoUninitialize, CLSCTX_INPROC_SERVER, COINIT,
    COINIT_APARTMENTTHREADED, COINIT_DISABLE_OLE1DDE,
};
use windows::Win32::System::SystemInformation::{GetSystemTime, OSVERSIONINFOW};
use windows::Win32::System::Threading::{
    GetCurrentProcessId, OpenProcess, QueryFullProcessImageNameW, PROCESS_NAME_WIN32,
    PROCESS_QUERY_LIMITED_INFORMATION,
};
use windows::Win32::UI::Shell::{
    FileOpenDialog, IFileOpenDialog, FILEOPENDIALOGOPTIONS, FOS_FORCEFILESYSTEM, FOS_NOCHANGEDIR,
    FOS_PATHMUSTEXIST, FOS_PICKFOLDERS, SIGDN_FILESYSPATH,
};
use windows::Win32::UI::WindowsAndMessaging::{
    GetAncestor, GetClassNameW, GetWindowRect, GetWindowTextLengthW, GetWindowTextW,
    GetWindowThreadProcessId, IsIconic, IsWindow, IsWindowVisible, GA_ROOT, PW_RENDERFULLCONTENT,
};

use super::CapturedWindow;

const MAX_CAPTURE_DIMENSION: i64 = 32_768;

struct TargetInfo {
    hwnd: HWND,
    process_id: u32,
    title: String,
    process_name: Option<String>,
    width: i32,
    height: i32,
}

struct CapturedPixels {
    width: u32,
    height: u32,
    rgb: Vec<u8>,
}

pub(super) fn choose_folder_dialog(owner_hwnd: isize) -> Result<Option<String>, String> {
    // SAFETY: se inicializa COM en el hilo de bloqueo dedicado antes de crear
    // el diálogo y se equilibra con `ComApartmentGuard` al salir.
    unsafe {
        let init = CoInitializeEx(
            None,
            COINIT(COINIT_APARTMENTTHREADED.0 | COINIT_DISABLE_OLE1DDE.0),
        );
        if init.is_err() {
            return Err(
                "No se pudo inicializar el selector de carpeta nativo. Vuelve a intentarlo."
                    .to_owned(),
            );
        }
        let _apartment = ComApartmentGuard;

        let dialog: IFileOpenDialog = CoCreateInstance(&FileOpenDialog, None, CLSCTX_INPROC_SERVER)
            .map_err(|_| {
                "No se pudo abrir el selector de carpeta nativo. Vuelve a intentarlo.".to_owned()
            })?;

        let current_options = dialog.GetOptions().map_err(|_| {
            "No se pudo configurar el selector de carpeta nativo. Vuelve a intentarlo.".to_owned()
        })?;
        let options = FILEOPENDIALOGOPTIONS(
            current_options.0
                | FOS_PICKFOLDERS.0
                | FOS_FORCEFILESYSTEM.0
                | FOS_PATHMUSTEXIST.0
                | FOS_NOCHANGEDIR.0,
        );
        dialog.SetOptions(options).map_err(|_| {
            "No se pudo configurar el selector de carpeta nativo. Vuelve a intentarlo.".to_owned()
        })?;
        let _ = dialog.SetTitle(w!(
            "Selecciona la carpeta de destino para la evidencia de TRACE"
        ));
        let _ = dialog.SetOkButtonLabel(w!("Usar esta carpeta"));

        let owner = if owner_hwnd == 0 {
            None
        } else {
            Some(HWND(owner_hwnd as *mut c_void))
        };

        match dialog.Show(owner) {
            Ok(()) => {}
            Err(error) if error.code() == ERROR_CANCELLED.to_hresult() => return Ok(None),
            Err(_) => {
                return Err(
                    "No se pudo mostrar el selector de carpeta. Vuelve a intentarlo.".to_owned(),
                );
            }
        }

        let item = dialog
            .GetResult()
            .map_err(|_| "No se pudo leer la carpeta elegida. Vuelve a intentarlo.".to_owned())?;
        let raw_path = item.GetDisplayName(SIGDN_FILESYSPATH).map_err(|_| {
            "La carpeta elegida no es una ubicación local válida. Elige otra.".to_owned()
        })?;
        // SAFETY: `GetDisplayName` devuelve una cadena UTF-16 terminada en nulo
        // asignada con CoTaskMemAlloc; se copia antes de liberar la memoria.
        let path_result = raw_path.to_string().map_err(|_| {
            "La ruta elegida no se puede usar como texto Unicode. Elige otra carpeta.".to_owned()
        });
        CoTaskMemFree(Some(raw_path.0 as *const c_void));
        path_result.map(Some)
    }
}

struct ComApartmentGuard;

impl Drop for ComApartmentGuard {
    fn drop(&mut self) {
        // SAFETY: equilibra el `CoInitializeEx` exitoso del mismo hilo.
        unsafe { CoUninitialize() };
    }
}

pub(super) fn inspect_target(
    handle: &str,
    expected_process_id: u32,
) -> Result<(String, Option<String>), String> {
    let target = validate_target(handle, expected_process_id)?;
    Ok((target.title, target.process_name))
}

pub(super) fn capture_window(
    handle: &str,
    expected_process_id: u32,
) -> Result<CapturedWindow, String> {
    let target = validate_target(handle, expected_process_id)?;
    let pixels = capture_window_pixels(target.hwnd, target.width, target.height)?;
    revalidate_after_capture(target.hwnd, target.process_id)?;

    let captured_at = utc_now_rfc3339();
    let (os_version, os_build) = windows_version();

    Ok(CapturedWindow {
        width: pixels.width,
        height: pixels.height,
        rgb: pixels.rgb,
        window_title: target.title,
        process_name: target.process_name,
        captured_at,
        os_version,
        os_build,
    })
}

fn parse_handle(raw: &str) -> Result<HWND, String> {
    let trimmed = raw.trim();
    let hex = trimmed
        .strip_prefix("0x")
        .or_else(|| trimmed.strip_prefix("0X"))
        .unwrap_or(trimmed);
    if hex.is_empty() || hex.len() > 16 || !hex.bytes().all(|byte| byte.is_ascii_hexdigit()) {
        return Err(invalid_handle_message());
    }
    let value = usize::from_str_radix(hex, 16).map_err(|_| invalid_handle_message())?;
    if value == 0 {
        return Err(invalid_handle_message());
    }
    Ok(HWND(value as *mut c_void))
}

fn invalid_handle_message() -> String {
    "El identificador de ventana no es válido. Actualiza la lista y vuelve a seleccionar una ventana."
        .to_owned()
}

fn validate_target(handle: &str, expected_process_id: u32) -> Result<TargetInfo, String> {
    if expected_process_id == 0 {
        return Err(
            "El PID de la ventana no es válido. Actualiza la lista y vuelve a seleccionar una ventana."
                .to_owned(),
        );
    }

    let hwnd = parse_handle(handle)?;

    // SAFETY: todas las consultas son de solo lectura sobre el HWND recibido y
    // se comprueba su validez antes de usarlo como objetivo de captura.
    unsafe {
        if !IsWindow(Some(hwnd)).as_bool() {
            return Err(
                "La ventana seleccionada ya no es válida o se cerró. Actualiza la lista y vuelve a seleccionarla."
                    .to_owned(),
            );
        }
        if GetAncestor(hwnd, GA_ROOT) != hwnd {
            return Err(
                "La ventana seleccionada ya no es una ventana principal válida. Actualiza la lista y vuelve a seleccionarla."
                    .to_owned(),
            );
        }
        if !IsWindowVisible(hwnd).as_bool() {
            return Err(
                "La ventana seleccionada ya no está visible. Actualiza la lista y vuelve a seleccionarla."
                    .to_owned(),
            );
        }
        if is_cloaked(hwnd) {
            return Err(
                "La ventana seleccionada está oculta o ya no está disponible. Actualiza la lista y vuelve a seleccionarla."
                    .to_owned(),
            );
        }
        if is_shell_surface(hwnd) {
            return Err(
                "No se puede capturar el escritorio ni una superficie del sistema. Selecciona una ventana de una aplicación."
                    .to_owned(),
            );
        }
        if IsIconic(hwnd).as_bool() {
            return Err(
                "La ventana seleccionada está minimizada. Restáurala y vuelve a intentarlo."
                    .to_owned(),
            );
        }

        let mut process_id = 0u32;
        let thread_id = GetWindowThreadProcessId(hwnd, Some(&mut process_id));
        if thread_id == 0 || process_id == 0 {
            return Err(
                "No se pudo verificar el proceso de la ventana seleccionada. Actualiza la lista y vuelve a intentarlo."
                    .to_owned(),
            );
        }
        if process_id != expected_process_id {
            return Err(
                "La ventana seleccionada ya no pertenece al proceso indicado. Actualiza la lista y vuelve a seleccionarla."
                    .to_owned(),
            );
        }
        if process_id == GetCurrentProcessId() {
            return Err("No se puede capturar la propia ventana de TRACE.".to_owned());
        }

        let Some(title) = window_title(hwnd) else {
            return Err(
                "La ventana seleccionada ya no tiene un título visible. Actualiza la lista y vuelve a seleccionarla."
                    .to_owned(),
            );
        };

        let mut rect = RECT::default();
        if GetWindowRect(hwnd, &mut rect).is_err() {
            return Err(
                "No se pudo consultar la región de la ventana seleccionada. Actualiza la lista y vuelve a intentarlo."
                    .to_owned(),
            );
        }
        let width_i64 = i64::from(rect.right) - i64::from(rect.left);
        let height_i64 = i64::from(rect.bottom) - i64::from(rect.top);
        if width_i64 <= 0 || height_i64 <= 0 {
            return Err(
                "La ventana seleccionada no tiene una región visible válida. Restáurala o actualiza la lista y vuelve a intentarlo."
                    .to_owned(),
            );
        }
        if width_i64 > MAX_CAPTURE_DIMENSION || height_i64 > MAX_CAPTURE_DIMENSION {
            return Err(
                "La ventana seleccionada supera el tamaño máximo de evidencia (32768 px por lado). No se guardó ningún archivo."
                    .to_owned(),
            );
        }

        Ok(TargetInfo {
            hwnd,
            process_id,
            title,
            process_name: query_process_name(process_id),
            width: width_i64 as i32,
            height: height_i64 as i32,
        })
    }
}

fn revalidate_after_capture(hwnd: HWND, expected_process_id: u32) -> Result<(), String> {
    // SAFETY: se repiten las comprobaciones de identidad sobre el mismo HWND
    // después de capturar, sin usar punteros propios.
    unsafe {
        if !IsWindow(Some(hwnd)).as_bool()
            || IsIconic(hwnd).as_bool()
            || !IsWindowVisible(hwnd).as_bool()
            || is_cloaked(hwnd)
            || GetAncestor(hwnd, GA_ROOT) != hwnd
        {
            return Err(
                "La ventana cambió durante la captura y ya no es un objetivo válido. No se guardó ningún archivo."
                    .to_owned(),
            );
        }
        let mut process_id = 0u32;
        if GetWindowThreadProcessId(hwnd, Some(&mut process_id)) == 0
            || process_id != expected_process_id
        {
            return Err(
                "La identidad de la ventana cambió durante la captura. No se guardó ningún archivo."
                    .to_owned(),
            );
        }
    }
    Ok(())
}

fn capture_window_pixels(hwnd: HWND, width: i32, height: i32) -> Result<CapturedPixels, String> {
    let width_u32 = u32::try_from(width).map_err(|_| capture_failed_message())?;
    let height_u32 = u32::try_from(height).map_err(|_| capture_failed_message())?;
    if width_u32 == 0 || height_u32 == 0 {
        return Err(capture_failed_message());
    }
    let pixel_count = (width_u32 as usize)
        .checked_mul(height_u32 as usize)
        .ok_or_else(capture_failed_message)?;
    let buffer_len = pixel_count
        .checked_mul(4)
        .ok_or_else(capture_failed_message)?;

    // SAFETY: todos los recursos GDI se crean en esta función y se liberan con
    // guardas RAII. `PrintWindow` recibe únicamente el HWND validado y un DC en
    // memoria; nunca se copia el DC del escritorio ni se hace BitBlt de pantalla.
    unsafe {
        let memory_dc = CreateCompatibleDC(None);
        if memory_dc.is_invalid() {
            return Err(capture_failed_message());
        }
        let _dc_guard = DcGuard(memory_dc);

        let bitmap_info = BITMAPINFO {
            bmiHeader: BITMAPINFOHEADER {
                biSize: size_of::<BITMAPINFOHEADER>() as u32,
                biWidth: width,
                biHeight: -height,
                biPlanes: 1,
                biBitCount: 32,
                biCompression: BI_RGB.0,
                ..Default::default()
            },
            ..Default::default()
        };

        let mut bits: *mut c_void = ptr::null_mut();
        let bitmap = CreateDIBSection(
            Some(memory_dc),
            &bitmap_info,
            DIB_RGB_COLORS,
            &mut bits,
            None,
            0,
        )
        .map_err(|_| capture_failed_message())?;
        if bitmap.is_invalid() || bits.is_null() {
            if !bitmap.is_invalid() {
                let _ = DeleteObject(HGDIOBJ(bitmap.0));
            }
            return Err(capture_failed_message());
        }

        let previous = SelectObject(memory_dc, HGDIOBJ(bitmap.0));
        if previous.is_invalid() {
            let _ = DeleteObject(HGDIOBJ(bitmap.0));
            return Err(capture_failed_message());
        }
        let _selection_guard = BitmapSelectionGuard {
            dc: memory_dc,
            bitmap,
            previous,
        };

        // La ventana objetivo se dibuja directamente en el bitmap. Si la
        // primera variante no está soportada o devuelve un lienzo vacío, se
        // prueba la variante clásica de `PrintWindow`; nunca se cae a captura
        // de escritorio.
        ptr::write_bytes(bits.cast::<u8>(), 0, buffer_len);
        let mut rendered =
            PrintWindow(hwnd, memory_dc, PRINT_WINDOW_FLAGS(PW_RENDERFULLCONTENT)).as_bool();
        let _ = GdiFlush();
        let mut empty = rendered && buffer_is_all_zero(bits.cast::<u8>(), buffer_len);

        if !rendered || empty {
            ptr::write_bytes(bits.cast::<u8>(), 0, buffer_len);
            rendered = PrintWindow(hwnd, memory_dc, PRINT_WINDOW_FLAGS(0)).as_bool();
            let _ = GdiFlush();
            empty = rendered && buffer_is_all_zero(bits.cast::<u8>(), buffer_len);
        }

        if !rendered || empty {
            return Err(capture_failed_message());
        }

        let bgra = std::slice::from_raw_parts(bits.cast::<u8>(), buffer_len);
        // PrintWindow rellena también los márgenes invisibles de
        // redimensionado que incluye GetWindowRect. Se recorta únicamente
        // nuestro propio bitmap dirigido a los límites visibles que ya usa
        // el selector de ventanas (nunca se recorta una imagen del escritorio).
        let (crop_x, crop_y, crop_width, crop_height) = visible_crop(hwnd, width_u32, height_u32);
        let full_width = width_u32 as usize;
        let mut rgb = Vec::with_capacity(crop_width * crop_height * 3);
        for row in crop_y..crop_y + crop_height {
            let row_start = (row * full_width + crop_x) * 4;
            let row_end = row_start + crop_width * 4;
            for pixel in bgra[row_start..row_end].as_chunks::<4>().0 {
                rgb.push(pixel[2]);
                rgb.push(pixel[1]);
                rgb.push(pixel[0]);
            }
        }
        Ok(CapturedPixels {
            width: crop_width as u32,
            height: crop_height as u32,
            rgb,
        })
    }
}

/// Calcula el rectángulo visible dentro del bitmap completo de la ventana.
/// Si DWM no ofrece límites coherentes con el bitmap, se conserva completo.
fn visible_crop(hwnd: HWND, full_width: u32, full_height: u32) -> (usize, usize, usize, usize) {
    let full_crop = (0, 0, full_width as usize, full_height as usize);

    let mut window_rect = RECT::default();
    // SAFETY: `window_rect` es un RECT válido para GetWindowRect.
    if unsafe { GetWindowRect(hwnd, &mut window_rect) }.is_err() {
        return full_crop;
    }

    let mut visible_rect = RECT::default();
    // SAFETY: `visible_rect` es un RECT válido para DWMWA_EXTENDED_FRAME_BOUNDS.
    let dwm_result = unsafe {
        DwmGetWindowAttribute(
            hwnd,
            DWMWA_EXTENDED_FRAME_BOUNDS,
            (&mut visible_rect as *mut RECT).cast::<c_void>(),
            size_of::<RECT>() as u32,
        )
    };
    if dwm_result.is_err() {
        return full_crop;
    }

    let window_width = i64::from(window_rect.right) - i64::from(window_rect.left);
    let window_height = i64::from(window_rect.bottom) - i64::from(window_rect.top);
    if window_width != i64::from(full_width) || window_height != i64::from(full_height) {
        return full_crop;
    }

    let max_width = i64::from(full_width);
    let max_height = i64::from(full_height);
    let left = (i64::from(visible_rect.left) - i64::from(window_rect.left)).clamp(0, max_width);
    let top = (i64::from(visible_rect.top) - i64::from(window_rect.top)).clamp(0, max_height);
    let right =
        (i64::from(visible_rect.right) - i64::from(window_rect.left)).clamp(left, max_width);
    let bottom =
        (i64::from(visible_rect.bottom) - i64::from(window_rect.top)).clamp(top, max_height);
    let width = right - left;
    let height = bottom - top;
    if width <= 0 || height <= 0 {
        return full_crop;
    }

    (left as usize, top as usize, width as usize, height as usize)
}

fn capture_failed_message() -> String {
    "No se pudo capturar la ventana seleccionada. Puede estar protegida o no permitir captura dirigida; no se guardó ningún archivo."
        .to_owned()
}

unsafe fn buffer_is_all_zero(pointer: *const u8, len: usize) -> bool {
    // SAFETY: `pointer` apunta a `len` bytes válidos del DIB mientras sigue
    // seleccionado en su DC.
    unsafe { std::slice::from_raw_parts(pointer, len) }
        .iter()
        .all(|byte| *byte == 0)
}

struct DcGuard(HDC);

impl Drop for DcGuard {
    fn drop(&mut self) {
        if !self.0.is_invalid() {
            // SAFETY: el DC fue creado por `CreateCompatibleDC` y solo se libera
            // después de deseleccionar el bitmap.
            unsafe {
                let _ = DeleteDC(self.0);
            }
        }
    }
}

struct BitmapSelectionGuard {
    dc: HDC,
    bitmap: HBITMAP,
    previous: HGDIOBJ,
}

impl Drop for BitmapSelectionGuard {
    fn drop(&mut self) {
        // SAFETY: restaura el objeto previo del DC y libera el bitmap propio.
        unsafe {
            let _ = SelectObject(self.dc, self.previous);
            let _ = DeleteObject(HGDIOBJ(self.bitmap.0));
        }
    }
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
    // SAFETY: consulta de solo lectura sobre un HWND validado.
    let length = unsafe { GetWindowTextLengthW(hwnd) };
    if length <= 0 {
        return None;
    }

    let mut buffer = vec![0u16; length as usize + 1];
    // SAFETY: el búfer tiene capacidad para `length + 1` unidades UTF-16.
    let copied = unsafe { GetWindowTextW(hwnd, &mut buffer) };
    if copied <= 0 {
        return None;
    }
    let title = String::from_utf16_lossy(&buffer[..copied as usize])
        .trim()
        .to_owned();
    if title.is_empty() {
        None
    } else {
        Some(title)
    }
}

fn query_process_name(process_id: u32) -> Option<String> {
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

pub(super) fn utc_now_rfc3339() -> String {
    // SAFETY: `GetSystemTime` no requiere punteros propios y devuelve UTC.
    let now: SYSTEMTIME = unsafe { GetSystemTime() };
    format!(
        "{:04}-{:02}-{:02}T{:02}:{:02}:{:02}.{:03}Z",
        now.wYear, now.wMonth, now.wDay, now.wHour, now.wMinute, now.wSecond, now.wMilliseconds
    )
}

/// Números de versión NT devueltos por el núcleo de Windows.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct WindowsVersion {
    major: u32,
    minor: u32,
    build: u32,
}

/// Convierte los números NT al formato del contrato v0.1. Si no hay una
/// versión válida, degrada a `Windows` sin inventar build ni versión.
fn format_windows_version(version: Option<WindowsVersion>) -> (String, Option<String>) {
    let Some(version) = version else {
        return ("Windows".to_owned(), None);
    };
    if version.major == 0 {
        return ("Windows".to_owned(), None);
    }
    let build = if version.build > 0 {
        Some(version.build.to_string())
    } else {
        None
    };
    (
        format!("Windows {}.{}", version.major, version.minor),
        build,
    )
}

pub(super) fn windows_version() -> (String, Option<String>) {
    let mut info = OSVERSIONINFOW {
        dwOSVersionInfoSize: size_of::<OSVERSIONINFOW>() as u32,
        ..Default::default()
    };
    // SAFETY: `info` es válido, declara su tamaño y `RtlGetVersion` escribe
    // únicamente en esa estructura. A diferencia de `GetVersionExW`, esta
    // consulta nativa de `ntdll` no aplica el manifiesto de compatibilidad y
    // devuelve la versión real del núcleo en Windows 10/11.
    let status = unsafe { RtlGetVersion(&mut info) };
    if status.is_ok() {
        format_windows_version(Some(WindowsVersion {
            major: info.dwMajorVersion,
            minor: info.dwMinorVersion,
            build: info.dwBuildNumber,
        }))
    } else {
        format_windows_version(None)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn handle_parser_accepts_hex_and_rejects_invalid_values() {
        assert!(!parse_handle("0x001A0B2C").unwrap().0.is_null());
        assert!(!parse_handle("1a0b2c").unwrap().0.is_null());
        assert!(parse_handle("").is_err());
        assert!(parse_handle("0x0").is_err());
        assert!(parse_handle("0xZZ").is_err());
        assert!(parse_handle("0x1234567890ABCDEF0").is_err());
    }

    #[test]
    fn windows_version_formats_real_nt_numbers_and_degrades_honestly() {
        let windows_11 = WindowsVersion {
            major: 10,
            minor: 0,
            build: 26300,
        };
        assert_eq!(
            format_windows_version(Some(windows_11)),
            ("Windows 10.0".to_owned(), Some("26300".to_owned()))
        );

        let windows_10 = WindowsVersion {
            major: 10,
            minor: 0,
            build: 19045,
        };
        assert_eq!(
            format_windows_version(Some(windows_10)),
            ("Windows 10.0".to_owned(), Some("19045".to_owned()))
        );

        let without_build = WindowsVersion {
            major: 10,
            minor: 0,
            build: 0,
        };
        assert_eq!(
            format_windows_version(Some(without_build)),
            ("Windows 10.0".to_owned(), None)
        );

        let zero_major = WindowsVersion {
            major: 0,
            minor: 0,
            build: 9200,
        };
        assert_eq!(
            format_windows_version(Some(zero_major)),
            ("Windows".to_owned(), None)
        );
        assert_eq!(format_windows_version(None), ("Windows".to_owned(), None));
    }

    #[test]
    fn native_version_query_matches_current_kernel_version() {
        let mut info = OSVERSIONINFOW {
            dwOSVersionInfoSize: size_of::<OSVERSIONINFOW>() as u32,
            ..Default::default()
        };
        // SAFETY: `info` declara su tamaño y la llamada solo escribe en ella.
        let status = unsafe { RtlGetVersion(&mut info) };
        assert!(status.is_ok(), "RtlGetVersion devolvió {status:?}");
        assert!(info.dwMajorVersion > 0);
        assert!(info.dwBuildNumber > 0);

        let expected = (
            format!("Windows {}.{}", info.dwMajorVersion, info.dwMinorVersion),
            Some(info.dwBuildNumber.to_string()),
        );
        let detected = windows_version();
        assert_eq!(detected, expected);
        assert_eq!(
            detected.1,
            Some(info.dwBuildNumber.to_string()),
            "el build debe ser el real del núcleo"
        );
        assert_ne!(detected.0, "Windows");
        if info.dwMajorVersion >= 10 {
            assert!(
                detected.0.starts_with("Windows 10."),
                "Windows 10/11 no debe degradarse al valor de compatibilidad 6.2"
            );
        }
    }
}
