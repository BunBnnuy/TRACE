//! Selector nativo de archivos o carpetas opcionales para detectar CLIs.
//!
//! Solo devuelve al backend las rutas que el usuario elige explícitamente en
//! el diálogo del sistema. No se abre ningún diálogo automáticamente ni se
//! aceptan rutas aportadas por el frontend.

use std::ffi::c_void;
use std::path::PathBuf;

use windows::core::w;
use windows::Win32::Foundation::{ERROR_CANCELLED, HWND};
use windows::Win32::System::Com::{
    CoCreateInstance, CoInitializeEx, CoTaskMemFree, CoUninitialize, CLSCTX_INPROC_SERVER, COINIT,
    COINIT_APARTMENTTHREADED, COINIT_DISABLE_OLE1DDE,
};
use windows::Win32::UI::Shell::{
    FileOpenDialog, IFileOpenDialog, FILEOPENDIALOGOPTIONS, FOS_ALLOWMULTISELECT,
    FOS_FILEMUSTEXIST, FOS_FORCEFILESYSTEM, FOS_NOCHANGEDIR, FOS_PATHMUSTEXIST, FOS_PICKFOLDERS,
    SIGDN_FILESYSPATH,
};

use super::logic::CliLocationPickerMode;
use super::PickerFailure;

pub(super) fn choose_locations(
    owner_hwnd: isize,
    mode: CliLocationPickerMode,
) -> Result<Option<Vec<PathBuf>>, PickerFailure> {
    // SAFETY: se inicializa COM en el hilo de bloqueo dedicado antes de crear
    // el diálogo y se equilibra con `ComApartmentGuard` al salir.
    unsafe {
        let init = CoInitializeEx(
            None,
            COINIT(COINIT_APARTMENTTHREADED.0 | COINIT_DISABLE_OLE1DDE.0),
        );
        if init.is_err() {
            return Err(PickerFailure::Failed);
        }
        let _apartment = ComApartmentGuard;

        let dialog: IFileOpenDialog = CoCreateInstance(&FileOpenDialog, None, CLSCTX_INPROC_SERVER)
            .map_err(|_| PickerFailure::Failed)?;
        let current_options = dialog.GetOptions().map_err(|_| PickerFailure::Failed)?;
        let mut options = current_options.0
            | FOS_FORCEFILESYSTEM.0
            | FOS_PATHMUSTEXIST.0
            | FOS_NOCHANGEDIR.0
            | FOS_ALLOWMULTISELECT.0;
        match mode {
            CliLocationPickerMode::Folders => {
                options |= FOS_PICKFOLDERS.0;
                let _ = dialog.SetTitle(w!(
                    "Selecciona una o varias carpetas locales para buscar CLIs"
                ));
                let _ = dialog.SetOkButtonLabel(w!("Anadir carpetas"));
            }
            CliLocationPickerMode::Files => {
                options |= FOS_FILEMUSTEXIST.0;
                let _ = dialog.SetTitle(w!("Selecciona uno o varios archivos locales de CLIs"));
                let _ = dialog.SetOkButtonLabel(w!("Anadir archivos"));
            }
        }
        dialog
            .SetOptions(FILEOPENDIALOGOPTIONS(options))
            .map_err(|_| PickerFailure::Failed)?;

        let owner = if owner_hwnd == 0 {
            None
        } else {
            Some(HWND(owner_hwnd as *mut c_void))
        };
        match dialog.Show(owner) {
            Ok(()) => {}
            Err(error) if error.code() == ERROR_CANCELLED.to_hresult() => return Ok(None),
            Err(_) => return Err(PickerFailure::Failed),
        }

        let results = dialog.GetResults().map_err(|_| PickerFailure::Failed)?;
        let count = results.GetCount().map_err(|_| PickerFailure::Failed)?;
        if count == 0 {
            return Ok(None);
        }

        let mut locations = Vec::with_capacity(count as usize);
        for index in 0..count {
            let item = results
                .GetItemAt(index)
                .map_err(|_| PickerFailure::Failed)?;
            let raw_path = item
                .GetDisplayName(SIGDN_FILESYSPATH)
                .map_err(|_| PickerFailure::Failed)?;
            // SAFETY: `GetDisplayName` devuelve una cadena UTF-16 terminada en
            // nulo asignada con CoTaskMemAlloc; se copia antes de liberarla.
            let converted = raw_path.to_string();
            CoTaskMemFree(Some(raw_path.0 as *const c_void));
            let text = converted.map_err(|_| PickerFailure::Failed)?;
            locations.push(PathBuf::from(text));
        }
        Ok(Some(locations))
    }
}

struct ComApartmentGuard;

impl Drop for ComApartmentGuard {
    fn drop(&mut self) {
        // SAFETY: equilibra el `CoInitializeEx` exitoso del mismo hilo.
        unsafe { CoUninitialize() };
    }
}
