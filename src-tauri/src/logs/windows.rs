//! Selector nativo de archivos locales de log para Windows.
//!
//! Solo devuelve las rutas elegidas explícitamente por el usuario mediante el
//! diálogo del sistema; el frontend nunca aporta rutas. Se admiten selección
//! múltiple y filtros `*.log`, `*.txt` y `*.jsonl`, sin carpetas.

use std::ffi::c_void;
use std::path::PathBuf;

use windows::core::w;
use windows::Win32::Foundation::{ERROR_CANCELLED, HWND};
use windows::Win32::System::Com::{
    CoCreateInstance, CoInitializeEx, CoTaskMemFree, CoUninitialize, CLSCTX_INPROC_SERVER, COINIT,
    COINIT_APARTMENTTHREADED, COINIT_DISABLE_OLE1DDE,
};
use windows::Win32::UI::Shell::Common::COMDLG_FILTERSPEC;
use windows::Win32::UI::Shell::{
    FileOpenDialog, IFileOpenDialog, FILEOPENDIALOGOPTIONS, FOS_ALLOWMULTISELECT,
    FOS_FILEMUSTEXIST, FOS_FORCEFILESYSTEM, FOS_NOCHANGEDIR, FOS_PATHMUSTEXIST, SIGDN_FILESYSPATH,
};

use super::logic::LogsError;
use trace_logs::HARD_MAX_SOURCES;

pub(super) fn choose_log_files(owner_hwnd: isize) -> Result<Option<Vec<PathBuf>>, LogsError> {
    // SAFETY: COM se inicializa en el hilo de bloqueo dedicado antes de crear
    // el diálogo y se equilibra con `ComApartmentGuard` al salir.
    unsafe {
        let init = CoInitializeEx(
            None,
            COINIT(COINIT_APARTMENTTHREADED.0 | COINIT_DISABLE_OLE1DDE.0),
        );
        if init.is_err() {
            return Err(LogsError::LogDialogUnavailable);
        }
        let _apartment = ComApartmentGuard;

        let dialog: IFileOpenDialog = CoCreateInstance(&FileOpenDialog, None, CLSCTX_INPROC_SERVER)
            .map_err(|_| LogsError::LogDialogUnavailable)?;
        let current_options = dialog
            .GetOptions()
            .map_err(|_| LogsError::LogDialogUnavailable)?;
        let options = FILEOPENDIALOGOPTIONS(
            current_options.0
                | FOS_ALLOWMULTISELECT.0
                | FOS_FORCEFILESYSTEM.0
                | FOS_FILEMUSTEXIST.0
                | FOS_PATHMUSTEXIST.0
                | FOS_NOCHANGEDIR.0,
        );
        dialog
            .SetOptions(options)
            .map_err(|_| LogsError::LogDialogUnavailable)?;
        let filters = [COMDLG_FILTERSPEC {
            pszName: w!("Archivos de log (*.log, *.txt, *.jsonl)"),
            pszSpec: w!("*.log;*.txt;*.jsonl"),
        }];
        dialog
            .SetFileTypes(&filters)
            .map_err(|_| LogsError::LogDialogUnavailable)?;
        let _ = dialog.SetTitle(w!("Selecciona archivos de log locales"));
        let _ = dialog.SetOkButtonLabel(w!("Usar archivos"));

        let owner = if owner_hwnd == 0 {
            None
        } else {
            Some(HWND(owner_hwnd as *mut c_void))
        };
        match dialog.Show(owner) {
            Ok(()) => {}
            Err(error) if error.code() == ERROR_CANCELLED.to_hresult() => return Ok(None),
            Err(_) => return Err(LogsError::LogDialogFailed),
        }

        let results = dialog
            .GetResults()
            .map_err(|_| LogsError::LogDialogFailed)?;
        let count = results.GetCount().map_err(|_| LogsError::LogDialogFailed)? as usize;
        if count == 0 {
            return Ok(None);
        }
        if count > HARD_MAX_SOURCES {
            return Err(LogsError::TooManySources {
                selected: count,
                hard_max: HARD_MAX_SOURCES,
            });
        }
        let mut paths = Vec::with_capacity(count);
        for index in 0..count as u32 {
            let item = results
                .GetItemAt(index)
                .map_err(|_| LogsError::LogDialogFailed)?;
            let raw_path = item
                .GetDisplayName(SIGDN_FILESYSPATH)
                .map_err(|_| LogsError::LogDialogFailed)?;
            // SAFETY: `GetDisplayName` devuelve una cadena UTF-16 terminada en
            // nulo asignada con CoTaskMemAlloc; se copia antes de liberarla.
            let converted = raw_path.to_string();
            CoTaskMemFree(Some(raw_path.0 as *const c_void));
            let path = converted.map_err(|_| LogsError::LogDialogFailed)?;
            paths.push(PathBuf::from(path));
        }
        Ok(Some(paths))
    }
}

struct ComApartmentGuard;

impl Drop for ComApartmentGuard {
    fn drop(&mut self) {
        // SAFETY: equilibra el `CoInitializeEx` exitoso del mismo hilo.
        unsafe { CoUninitialize() };
    }
}
