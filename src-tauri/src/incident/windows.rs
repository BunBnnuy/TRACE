//! Selector nativo de carpeta para el destino de un incidente TRACE.
//!
//! Solo devuelve la ruta elegida por el usuario al backend; el frontend recibe
//! después un token opaco y nunca esta ruta.

use std::ffi::c_void;

use windows::core::w;
use windows::Win32::Foundation::{ERROR_CANCELLED, HWND};
use windows::Win32::System::Com::{
    CoCreateInstance, CoInitializeEx, CoTaskMemFree, CoUninitialize, CLSCTX_INPROC_SERVER, COINIT,
    COINIT_APARTMENTTHREADED, COINIT_DISABLE_OLE1DDE,
};
use windows::Win32::UI::Shell::{
    FileOpenDialog, IFileOpenDialog, FILEOPENDIALOGOPTIONS, FOS_FORCEFILESYSTEM, FOS_NOCHANGEDIR,
    FOS_PATHMUSTEXIST, FOS_PICKFOLDERS, SIGDN_FILESYSPATH,
};

pub(super) fn choose_incident_destination_folder(
    owner_hwnd: isize,
) -> Result<Option<String>, String> {
    // SAFETY: se inicializa COM en el hilo de bloqueo dedicado antes de crear
    // el diálogo y se equilibra con `ComApartmentGuard` al salir.
    unsafe {
        let init = CoInitializeEx(
            None,
            COINIT(COINIT_APARTMENTTHREADED.0 | COINIT_DISABLE_OLE1DDE.0),
        );
        if init.is_err() {
            return Err(
                "No se pudo inicializar el selector de destino nativo. Vuelve a intentarlo."
                    .to_owned(),
            );
        }
        let _apartment = ComApartmentGuard;

        let dialog: IFileOpenDialog = CoCreateInstance(&FileOpenDialog, None, CLSCTX_INPROC_SERVER)
            .map_err(|_| {
                "No se pudo abrir el selector de destino nativo. Vuelve a intentarlo.".to_owned()
            })?;
        let current_options = dialog.GetOptions().map_err(|_| {
            "No se pudo configurar el selector de destino nativo. Vuelve a intentarlo.".to_owned()
        })?;
        let options = FILEOPENDIALOGOPTIONS(
            current_options.0
                | FOS_PICKFOLDERS.0
                | FOS_FORCEFILESYSTEM.0
                | FOS_PATHMUSTEXIST.0
                | FOS_NOCHANGEDIR.0,
        );
        dialog.SetOptions(options).map_err(|_| {
            "No se pudo configurar el selector de destino nativo. Vuelve a intentarlo.".to_owned()
        })?;
        let _ = dialog.SetTitle(w!(
            "Selecciona la carpeta de destino para el incidente TRACE"
        ));
        let _ = dialog.SetOkButtonLabel(w!("Exportar aquí"));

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
                    "No se pudo mostrar el selector de destino nativo. Vuelve a intentarlo."
                        .to_owned(),
                );
            }
        }

        let item = dialog.GetResult().map_err(|_| {
            "No se pudo leer la carpeta de destino elegida. Vuelve a intentarlo.".to_owned()
        })?;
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
