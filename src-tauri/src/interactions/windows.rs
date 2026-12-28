//! Origen de la observación en Windows: filtro de clics con `WH_MOUSE_LL`,
//! comprobación de objetivo/proceso, captura dirigida posterior e indicador
//! visible siempre encima y click-through.

use std::ffi::c_void;
use std::mem::size_of;
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU8, AtomicUsize, Ordering};
use std::sync::mpsc::{self, SyncSender};
use std::sync::Mutex;
use std::thread::{self, JoinHandle};
use std::time::Duration;

use windows::core::{w, PCWSTR};
use windows::Win32::Foundation::{
    CloseHandle, COLORREF, HINSTANCE, HWND, LPARAM, LRESULT, POINT, RECT, WAIT_OBJECT_0, WPARAM,
};
use windows::Win32::Graphics::Dwm::{DwmGetWindowAttribute, DWMWA_EXTENDED_FRAME_BOUNDS};
use windows::Win32::Graphics::Gdi::{
    BeginPaint, CreateSolidBrush, DeleteObject, DrawTextW, Ellipse, EndPaint, FillRect,
    GetStockObject, InvalidateRect, SelectObject, SetBkMode, SetTextColor, DEFAULT_GUI_FONT,
    DT_LEFT, DT_NOPREFIX, DT_SINGLELINE, DT_VCENTER, HGDIOBJ, PAINTSTRUCT, TRANSPARENT,
};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::Threading::{
    GetCurrentThreadId, OpenProcess, WaitForSingleObject, PROCESS_QUERY_LIMITED_INFORMATION,
    PROCESS_SYNCHRONIZE,
};
use windows::Win32::UI::WindowsAndMessaging::{
    CallNextHookEx, CreateWindowExW, DefWindowProcW, DestroyWindow, DispatchMessageW, GetAncestor,
    GetClientRect, GetForegroundWindow, GetMessageW, GetWindowRect, GetWindowThreadProcessId,
    IsIconic, IsWindow, IsWindowVisible, PeekMessageW, PostMessageW, PostThreadMessageW,
    RegisterClassW, SetLayeredWindowAttributes, SetWindowPos, SetWindowTextW, SetWindowsHookExW,
    ShowWindow, SystemParametersInfoW, TranslateMessage, UnhookWindowsHookEx, WindowFromPoint,
    GA_ROOT, HC_ACTION, HWND_TOPMOST, LWA_ALPHA, MSG, MSLLHOOKSTRUCT, PM_NOREMOVE, SPI_GETWORKAREA,
    SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOSIZE, SW_HIDE, SW_SHOWNOACTIVATE,
    SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS, WH_MOUSE_LL, WM_APP, WM_LBUTTONDOWN, WM_LBUTTONUP,
    WM_PAINT, WM_QUIT, WM_RBUTTONDOWN, WM_RBUTTONUP, WNDCLASSW, WNDCLASS_STYLES, WS_EX_LAYERED,
    WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW, WS_EX_TOPMOST, WS_EX_TRANSPARENT, WS_POPUP,
};

use trace_evidence::interaction::{ClickHit, PointerButton};
use trace_evidence::MAX_IMAGE_DIMENSION;

use super::logic::{encode_frame, AcceptedClick, AfterAttempt, ScreenRect};
use super::{MouseHookBinding, STATE_ACTIVE};
use crate::capture;

const INDICATOR_WIDTH: i32 = 232;
const INDICATOR_HEIGHT: i32 = 38;
const INDICATOR_MESSAGE_STATE: u32 = WM_APP + 1;
const JITTER_TOLERANCE_PX: i32 = 4;

/// Parsea un HWND hexadecimal recibido de la interfaz.
pub(crate) fn parse_hwnd(handle: &str) -> Result<usize, String> {
    let trimmed = handle.trim();
    let hex = trimmed
        .strip_prefix("0x")
        .or_else(|| trimmed.strip_prefix("0X"))
        .unwrap_or(trimmed);
    if hex.is_empty() || hex.len() > 16 || !hex.bytes().all(|byte| byte.is_ascii_hexdigit()) {
        return Err(
            "El identificador de ventana no es válido. Actualiza la lista y vuelve a seleccionar una ventana."
                .to_owned(),
        );
    }
    let value = usize::from_str_radix(hex, 16).map_err(|_| {
        "El identificador de ventana no es válido. Actualiza la lista y vuelve a seleccionar una ventana."
            .to_owned()
    })?;
    if value == 0 {
        return Err(
            "El identificador de ventana no es válido. Actualiza la lista y vuelve a seleccionar una ventana."
                .to_owned(),
        );
    }
    Ok(value)
}

/// Vigilancia del proceso objetivo sin conservar rutas ni datos ajenos.
pub(crate) struct ProcessWatch {
    handle: windows::Win32::Foundation::HANDLE,
}

impl ProcessWatch {
    pub(crate) fn open(process_id: u32) -> Option<Self> {
        if process_id == 0 {
            return None;
        }
        // SAFETY: abre el proceso con permisos mínimos de sincronización y consulta.
        let handle = unsafe {
            OpenProcess(
                PROCESS_SYNCHRONIZE | PROCESS_QUERY_LIMITED_INFORMATION,
                false,
                process_id,
            )
        }
        .ok()?;
        Some(Self { handle })
    }
}

impl Drop for ProcessWatch {
    fn drop(&mut self) {
        // SAFETY: el handle fue abierto por esta estructura y no se comparte.
        unsafe {
            let _ = CloseHandle(self.handle);
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum TargetLiveness {
    Alive,
    WindowClosed,
    AppClosed,
}

pub(crate) fn target_liveness(
    hwnd_usize: usize,
    process_id: u32,
    process: &mut Option<ProcessWatch>,
) -> TargetLiveness {
    if let Some(watch) = process.as_ref() {
        // SAFETY: espera no bloqueante sobre un handle de proceso válido.
        if unsafe { WaitForSingleObject(watch.handle, 0) } == WAIT_OBJECT_0 {
            return TargetLiveness::AppClosed;
        }
    }
    let hwnd = HWND(hwnd_usize as *mut c_void);
    // SAFETY: consultas de solo lectura sobre el HWND objetivo guardado.
    unsafe {
        if !IsWindow(Some(hwnd)).as_bool() {
            return TargetLiveness::WindowClosed;
        }
        let mut current_pid = 0u32;
        if GetWindowThreadProcessId(hwnd, Some(&mut current_pid)) == 0 || current_pid != process_id
        {
            return TargetLiveness::WindowClosed;
        }
    }
    TargetLiveness::Alive
}

pub(super) fn window_identity_alive(hwnd: HWND, process_id: u32) -> bool {
    // SAFETY: consultas de solo lectura sobre el HWND del objetivo.
    unsafe {
        if !IsWindow(Some(hwnd)).as_bool() {
            return false;
        }
        let mut current_pid = 0u32;
        GetWindowThreadProcessId(hwnd, Some(&mut current_pid)) != 0 && current_pid == process_id
    }
}

pub(super) fn foreground_is_target(hwnd: HWND) -> bool {
    // SAFETY: consulta de solo lectura del primer plano actual.
    unsafe {
        let foreground = GetForegroundWindow();
        !foreground.0.is_null() && GetAncestor(foreground, GA_ROOT) == hwnd
    }
}

/// Rectángulo visible del objetivo, alineado con el recorte de `PrintWindow`.
pub(super) fn visible_rect_for_hwnd(hwnd: HWND) -> Option<ScreenRect> {
    // SAFETY: consultas de solo lectura sobre un HWND validado.
    unsafe {
        let mut window = RECT::default();
        if GetWindowRect(hwnd, &mut window).is_err() {
            return None;
        }
        let window_width = i64::from(window.right) - i64::from(window.left);
        let window_height = i64::from(window.bottom) - i64::from(window.top);
        if window_width <= 0 || window_height <= 0 {
            return None;
        }
        let full = ScreenRect {
            left: window.left,
            top: window.top,
            width: u32::try_from(window_width).ok()?,
            height: u32::try_from(window_height).ok()?,
        };
        let mut visible = RECT::default();
        let dwm_result = DwmGetWindowAttribute(
            hwnd,
            DWMWA_EXTENDED_FRAME_BOUNDS,
            (&mut visible as *mut RECT).cast::<c_void>(),
            size_of::<RECT>() as u32,
        );
        if dwm_result.is_ok() {
            let left = (i64::from(visible.left) - i64::from(window.left)).clamp(0, window_width);
            let top = (i64::from(visible.top) - i64::from(window.top)).clamp(0, window_height);
            let right =
                (i64::from(visible.right) - i64::from(window.left)).clamp(left, window_width);
            let bottom =
                (i64::from(visible.bottom) - i64::from(window.top)).clamp(top, window_height);
            let width = right - left;
            let height = bottom - top;
            if width > 0 && height > 0 {
                return Some(ScreenRect {
                    left: window.left + left as i32,
                    top: window.top + top as i32,
                    width: width as u32,
                    height: height as u32,
                });
            }
        }
        Some(full)
    }
}

/// Comprueba foco, HWND/PID y ventana bajo el puntero; devuelve coordenadas
/// relativas al rectángulo visible del objetivo.
fn filter_pointer(
    binding: &MouseHookBinding,
    point: POINT,
) -> Option<(ScreenRect, u32, u32, ClickHit)> {
    let target = binding.target_hwnd.load(Ordering::Acquire);
    let process_id = binding.target_pid.load(Ordering::Acquire);
    if target == 0 || process_id == 0 {
        return None;
    }
    let target_hwnd = HWND(target as *mut c_void);
    let hit_scope;
    // SAFETY: solo consultas de ventana; no se escribe ni se guarda nada de
    // ventanas ajenas al objetivo.
    unsafe {
        if !IsWindow(Some(target_hwnd)).as_bool()
            || !IsWindowVisible(target_hwnd).as_bool()
            || IsIconic(target_hwnd).as_bool()
        {
            return None;
        }
        let mut current_pid = 0u32;
        if GetWindowThreadProcessId(target_hwnd, Some(&mut current_pid)) == 0
            || current_pid != process_id
        {
            return None;
        }
        if !foreground_is_target(target_hwnd) {
            return None;
        }
        let hit = WindowFromPoint(point);
        if hit.0.is_null() || GetAncestor(hit, GA_ROOT) != target_hwnd {
            return None;
        }
        let mut hit_pid = 0u32;
        if GetWindowThreadProcessId(hit, Some(&mut hit_pid)) == 0 || hit_pid != process_id {
            return None;
        }
        hit_scope = if hit == target_hwnd {
            ClickHit::Target
        } else {
            ClickHit::Child
        };
    }
    let geometry = visible_rect_for_hwnd(target_hwnd)?;
    if geometry.width == 0
        || geometry.height == 0
        || geometry.width > MAX_IMAGE_DIMENSION
        || geometry.height > MAX_IMAGE_DIMENSION
    {
        return None;
    }
    let (x, y) = geometry.relative_point(point.x, point.y)?;
    Some((geometry, x, y, hit_scope))
}

struct PendingDown {
    button: PointerButton,
    down_point: POINT,
    geometry: ScreenRect,
    x: u32,
    y: u32,
    width: u32,
    height: u32,
    hit: ClickHit,
    epoch: u64,
    at_ms: u64,
}

struct HookContext {
    binding: MouseHookBinding,
    sender: SyncSender<AcceptedClick>,
    pending_down: Option<PendingDown>,
}

static HOOK_CONTEXT: Mutex<Option<HookContext>> = Mutex::new(None);

fn hook_context() -> std::sync::MutexGuard<'static, Option<HookContext>> {
    HOOK_CONTEXT
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
}

unsafe extern "system" fn mouse_hook_proc(code: i32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    if code == HC_ACTION as i32 {
        let message = wparam.0 as u32;
        if matches!(
            message,
            WM_LBUTTONDOWN | WM_LBUTTONUP | WM_RBUTTONDOWN | WM_RBUTTONUP
        ) {
            // SAFETY: para WH_MOUSE_LL con HC_ACTION, lparam apunta a un
            // MSLLHOOKSTRUCT válido durante la llamada.
            let info = unsafe { *(lparam.0 as *const MSLLHOOKSTRUCT) };
            handle_mouse_button(message, info.pt);
        }
        // Cualquier otro evento (movimiento, rueda, botones extra) se ignora
        // sin leer sus coordenadas ni almacenarlo.
    }
    // SAFETY: siempre se delega el evento al siguiente hook sin bloquearlo.
    unsafe { CallNextHookEx(None, code, wparam, lparam) }
}

fn handle_mouse_button(message: u32, point: POINT) {
    let mut guard = hook_context();
    let Some(context) = guard.as_mut() else {
        return;
    };
    let binding = context.binding.clone();
    if binding.state.load(Ordering::Acquire) != STATE_ACTIVE {
        context.pending_down = None;
        return;
    }
    match message {
        WM_LBUTTONDOWN | WM_RBUTTONDOWN => {
            let button = if message == WM_LBUTTONDOWN {
                PointerButton::Left
            } else {
                PointerButton::Right
            };
            let Some((geometry, x, y, hit)) = filter_pointer(&binding, point) else {
                context.pending_down = None;
                return;
            };
            let at_ms = elapsed_ms(&binding);
            context.pending_down = Some(PendingDown {
                button,
                down_point: point,
                geometry,
                x,
                y,
                width: geometry.width,
                height: geometry.height,
                hit,
                epoch: binding.epoch.load(Ordering::Acquire),
                at_ms,
            });
        }
        WM_LBUTTONUP | WM_RBUTTONUP => {
            let button = if message == WM_LBUTTONUP {
                PointerButton::Left
            } else {
                PointerButton::Right
            };
            let Some(pending) = context.pending_down.take() else {
                return;
            };
            if pending.button != button
                || pending.epoch != binding.epoch.load(Ordering::Acquire)
                || binding.state.load(Ordering::Acquire) != STATE_ACTIVE
            {
                return;
            }
            if (point.x - pending.down_point.x).abs() > JITTER_TOLERANCE_PX
                || (point.y - pending.down_point.y).abs() > JITTER_TOLERANCE_PX
            {
                return;
            }
            let Some((_, _, _, _)) = filter_pointer(&binding, point) else {
                return;
            };
            let seq = binding.next_click_seq.fetch_add(1, Ordering::AcqRel);
            let click = AcceptedClick {
                at_ms: pending.at_ms,
                epoch: pending.epoch,
                seq,
                button: pending.button,
                x: pending.x,
                y: pending.y,
                width: pending.width,
                height: pending.height,
                hit: pending.hit,
                geometry: pending.geometry,
            };
            if context.sender.try_send(click).is_ok() {
                binding.latest_click_seq.fetch_max(seq, Ordering::AcqRel);
            }
        }
        _ => {}
    }
}

fn elapsed_ms(binding: &MouseHookBinding) -> u64 {
    binding.base.elapsed().as_millis().min(u128::from(u64::MAX)) as u64
}

/// Instala el hook de ratón en un hilo con bucle de mensajes propio.
pub(crate) fn spawn_mouse_hook(
    binding: MouseHookBinding,
    sender: SyncSender<AcceptedClick>,
) -> Result<JoinHandle<()>, String> {
    let (result_tx, result_rx) = mpsc::channel::<Result<(), String>>();
    let thread_binding = binding.clone();
    let join = thread::Builder::new()
        .name("trace-mouse-hook".to_owned())
        .spawn(move || {
            // SAFETY: el hilo posee su propio bucle de mensajes; el hook se
            // desinstala antes de salir y el contexto estático se limpia.
            unsafe {
                let thread_id = GetCurrentThreadId();
                let mut message = MSG::default();
                let _ = PeekMessageW(&mut message, None, 0, 0, PM_NOREMOVE);
                *hook_context() = Some(HookContext {
                    binding: thread_binding.clone(),
                    sender,
                    pending_down: None,
                });
                let module = GetModuleHandleW(None).ok();
                let hook = SetWindowsHookExW(
                    WH_MOUSE_LL,
                    Some(mouse_hook_proc),
                    module.map(|module| HINSTANCE(module.0)),
                    0,
                );
                match hook {
                    Ok(hook) => {
                        thread_binding
                            .hook_thread_id
                            .store(thread_id, Ordering::Release);
                        let _ = result_tx.send(Ok(()));
                        loop {
                            let result = GetMessageW(&mut message, None, 0, 0);
                            if result.0 <= 0 {
                                break;
                            }
                        }
                        let _ = UnhookWindowsHookEx(hook);
                    }
                    Err(_) => {
                        thread_binding.hook_thread_id.store(0, Ordering::Release);
                        let _ = result_tx.send(Err(
                            "No se pudo iniciar la observación de clics del ratón. Vuelve a intentarlo."
                                .to_owned(),
                        ));
                    }
                }
                *hook_context() = None;
                thread_binding.hook_thread_id.store(0, Ordering::Release);
            }
        })
        .map_err(|_| {
            "No se pudo iniciar la observación de clics del ratón. Vuelve a intentarlo.".to_owned()
        })?;

    match result_rx.recv_timeout(Duration::from_secs(3)) {
        Ok(Ok(())) => Ok(join),
        Ok(Err(message)) => {
            let _ = join.join();
            Err(message)
        }
        Err(_) => {
            stop_hook_thread(&binding.hook_thread_id);
            Err(
                "No se pudo iniciar la observación de clics del ratón a tiempo. Vuelve a intentarlo."
                    .to_owned(),
            )
        }
    }
}

/// Pide al hilo del hook que termine su bucle y se desinstale.
pub(crate) fn stop_hook_thread(thread_id: &AtomicU32) {
    let thread_id = thread_id.swap(0, Ordering::AcqRel);
    if thread_id != 0 {
        // SAFETY: `thread_id` pertenece al hilo del hook, que ya creó su cola.
        unsafe {
            let _ = PostThreadMessageW(thread_id, WM_QUIT, WPARAM(0), LPARAM(0));
        }
    }
}

fn current_foreground_matches(hwnd: HWND) -> bool {
    foreground_is_target(hwnd)
}

/// Captura dirigida posterior a un clic, solo si el objetivo sigue siendo el
/// mismo, está en primer plano y conserva la geometría observada.
pub(crate) fn capture_after_target(
    hwnd_usize: usize,
    process_id: u32,
    expected: ScreenRect,
) -> AfterAttempt {
    let hwnd = HWND(hwnd_usize as *mut c_void);
    if !window_identity_alive(hwnd, process_id) {
        return AfterAttempt::TargetClosed;
    }
    if !current_foreground_matches(hwnd) {
        return AfterAttempt::WindowChanged;
    }
    // SAFETY: consulta de solo lectura para comprobar estado visible.
    unsafe {
        if IsIconic(hwnd).as_bool() || !IsWindowVisible(hwnd).as_bool() {
            return AfterAttempt::WindowChanged;
        }
    }
    if visible_rect_for_hwnd(hwnd) != Some(expected) {
        return AfterAttempt::WindowChanged;
    }

    let handle = format!("0x{:X}", hwnd_usize);
    let captured = match capture::capture_window_frame_for_session(&handle, process_id) {
        Ok(captured) => captured,
        Err(_) => {
            if !window_identity_alive(hwnd, process_id) {
                return AfterAttempt::TargetClosed;
            }
            if !current_foreground_matches(hwnd)
                || !unsafe { !IsIconic(hwnd).as_bool() && IsWindowVisible(hwnd).as_bool() }
                || visible_rect_for_hwnd(hwnd) != Some(expected)
            {
                return AfterAttempt::WindowChanged;
            }
            return AfterAttempt::CaptureFailed;
        }
    };

    if !window_identity_alive(hwnd, process_id) {
        return AfterAttempt::TargetClosed;
    }
    if !current_foreground_matches(hwnd)
        || visible_rect_for_hwnd(hwnd) != Some(expected)
        || captured.width != expected.width
        || captured.height != expected.height
    {
        return AfterAttempt::WindowChanged;
    }
    match encode_frame(captured.width, captured.height, &captured.rgb) {
        Ok(frame) => AfterAttempt::Captured {
            frame,
            geometry: expected,
        },
        Err(_) => AfterAttempt::CaptureFailed,
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum IndicatorState {
    Hidden = 0,
    Recording = 1,
    Paused = 2,
    ReplayRecording = 3,
    ReplayPaused = 4,
}

fn indicator_is_paused(state: u8) -> bool {
    matches!(
        state,
        value if value == IndicatorState::Paused as u8
            || value == IndicatorState::ReplayPaused as u8
    )
}

fn indicator_window_title(state: u8) -> PCWSTR {
    if state == IndicatorState::ReplayRecording as u8 {
        w!("TRACE - Retroactivo grabando")
    } else if state == IndicatorState::ReplayPaused as u8 {
        w!("TRACE - Retroactivo en pausa")
    } else if state == IndicatorState::Paused as u8 {
        w!("TRACE - Sesion en pausa")
    } else {
        w!("TRACE - Grabando")
    }
}

fn indicator_label(state: u8) -> &'static str {
    if state == IndicatorState::ReplayRecording as u8 {
        "TRACE · Retroactivo grabando"
    } else if state == IndicatorState::ReplayPaused as u8 {
        "TRACE · Retroactivo en pausa"
    } else if state == IndicatorState::Paused as u8 {
        "TRACE · Sesión en pausa"
    } else {
        "TRACE · Grabando"
    }
}

static INDICATOR_HWND: AtomicUsize = AtomicUsize::new(0);
static INDICATOR_DESIRED: AtomicU8 = AtomicU8::new(0);
static INDICATOR_STARTED: AtomicBool = AtomicBool::new(false);

/// Muestra u oculta el indicador nativo siempre encima y click-through.
pub(crate) fn indicator_set(state: IndicatorState) {
    INDICATOR_DESIRED.store(state as u8, Ordering::Release);
    if state != IndicatorState::Hidden && !INDICATOR_STARTED.swap(true, Ordering::AcqRel) {
        let spawned = thread::Builder::new()
            .name("trace-indicator".to_owned())
            .spawn(run_indicator_thread);
        if spawned.is_err() {
            INDICATOR_STARTED.store(false, Ordering::Release);
        }
    }
    let hwnd = INDICATOR_HWND.load(Ordering::Acquire);
    if hwnd != 0 {
        // SAFETY: el HWND pertenece a la ventana indicadora de este proceso.
        unsafe {
            let _ = PostMessageW(
                Some(HWND(hwnd as *mut c_void)),
                INDICATOR_MESSAGE_STATE,
                WPARAM(state as usize),
                LPARAM(0),
            );
        }
    }
}

fn run_indicator_thread() {
    // SAFETY: hilo dedicado con ventana propia y bucle de mensajes; los
    // recursos GDI se crean y liberan dentro de cada pintado.
    unsafe {
        let Ok(module) = GetModuleHandleW(None) else {
            INDICATOR_STARTED.store(false, Ordering::Release);
            return;
        };
        let class_name = w!("TraceSessionIndicatorClass");
        let window_name = w!("TRACE - Indicador de sesion");
        let class = WNDCLASSW {
            style: WNDCLASS_STYLES(0),
            lpfnWndProc: Some(indicator_wndproc),
            cbClsExtra: 0,
            cbWndExtra: 0,
            hInstance: HINSTANCE(module.0),
            hIcon: Default::default(),
            hCursor: Default::default(),
            hbrBackground: Default::default(),
            lpszMenuName: PCWSTR::null(),
            lpszClassName: class_name,
        };
        if RegisterClassW(&class) == 0 {
            INDICATOR_STARTED.store(false, Ordering::Release);
            return;
        }
        let mut work_area = RECT::default();
        let _ = SystemParametersInfoW(
            SPI_GETWORKAREA,
            0,
            Some((&mut work_area as *mut RECT).cast::<c_void>()),
            SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS(0),
        );
        let x = (work_area.right - INDICATOR_WIDTH - 16).max(work_area.left);
        let y = work_area.top + 16;
        let created = CreateWindowExW(
            WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE | WS_EX_LAYERED | WS_EX_TRANSPARENT,
            class_name,
            window_name,
            WS_POPUP,
            x,
            y,
            INDICATOR_WIDTH,
            INDICATOR_HEIGHT,
            None,
            None,
            Some(HINSTANCE(module.0)),
            None,
        );
        let Ok(hwnd) = created else {
            INDICATOR_STARTED.store(false, Ordering::Release);
            return;
        };
        let _ = SetLayeredWindowAttributes(hwnd, COLORREF(0), 236, LWA_ALPHA);
        INDICATOR_HWND.store(hwnd.0 as usize, Ordering::Release);
        let desired = INDICATOR_DESIRED.load(Ordering::Acquire);
        let _ = SetWindowTextW(hwnd, indicator_window_title(desired));
        if desired != IndicatorState::Hidden as u8 {
            let _ = ShowWindow(hwnd, SW_SHOWNOACTIVATE);
            let _ = SetWindowPos(
                hwnd,
                Some(HWND_TOPMOST),
                0,
                0,
                0,
                0,
                SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE,
            );
        }
        let _ = InvalidateRect(Some(hwnd), None, true);

        let mut message = MSG::default();
        loop {
            let result = GetMessageW(&mut message, None, 0, 0);
            if result.0 <= 0 {
                break;
            }
            let _ = TranslateMessage(&message);
            DispatchMessageW(&message);
        }
        let _ = DestroyWindow(hwnd);
        INDICATOR_HWND.store(0, Ordering::Release);
        INDICATOR_STARTED.store(false, Ordering::Release);
    }
}

unsafe extern "system" fn indicator_wndproc(
    hwnd: HWND,
    message: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    match message {
        WM_PAINT => {
            // SAFETY: pintado GDI sobre la ventana propia del indicador.
            unsafe {
                let mut paint = PAINTSTRUCT::default();
                let hdc = BeginPaint(hwnd, &mut paint);
                let mut client = RECT::default();
                let _ = GetClientRect(hwnd, &mut client);

                let background = CreateSolidBrush(COLORREF(0x001E170B));
                let _ = FillRect(hdc, &client, background);
                let _ = DeleteObject(HGDIOBJ(background.0));

                let desired = INDICATOR_DESIRED.load(Ordering::Acquire);
                let paused = indicator_is_paused(desired);
                let dot = CreateSolidBrush(COLORREF(if paused { 0x00FFC857 } else { 0x00FF6B5E }));
                let previous_brush = SelectObject(hdc, HGDIOBJ(dot.0));
                let _ = Ellipse(hdc, 14, 11, 30, 27);
                let _ = SelectObject(hdc, previous_brush);
                let _ = DeleteObject(HGDIOBJ(dot.0));

                let font = GetStockObject(DEFAULT_GUI_FONT);
                let previous_font = SelectObject(hdc, font);
                let _ = SetBkMode(hdc, TRANSPARENT);
                let _ = SetTextColor(hdc, COLORREF(0x00FFFFFF));
                let label = indicator_label(desired);
                let mut text: Vec<u16> = label.encode_utf16().collect();
                let mut text_rect = RECT {
                    left: 40,
                    top: 0,
                    right: client.right - 8,
                    bottom: client.bottom,
                };
                let _ = DrawTextW(
                    hdc,
                    &mut text,
                    &mut text_rect,
                    DT_SINGLELINE | DT_VCENTER | DT_LEFT | DT_NOPREFIX,
                );
                let _ = SelectObject(hdc, previous_font);
                let _ = EndPaint(hwnd, &paint);
            }
            LRESULT(0)
        }
        INDICATOR_MESSAGE_STATE => {
            let state = wparam.0 as u8;
            // SAFETY: mostraos u ocultamos nuestra propia ventana sin activarla.
            unsafe {
                if state == IndicatorState::Hidden as u8 {
                    let _ = ShowWindow(hwnd, SW_HIDE);
                } else {
                    let _ = SetWindowTextW(hwnd, indicator_window_title(state));
                    let _ = ShowWindow(hwnd, SW_SHOWNOACTIVATE);
                    let _ = SetWindowPos(
                        hwnd,
                        Some(HWND_TOPMOST),
                        0,
                        0,
                        0,
                        0,
                        SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE,
                    );
                }
                let _ = InvalidateRect(Some(hwnd), None, true);
            }
            LRESULT(0)
        }
        _ => {
            // SAFETY: delegación estándar para el resto de mensajes.
            unsafe { DefWindowProcW(hwnd, message, wparam, lparam) }
        }
    }
}
