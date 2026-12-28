//! Selector nativo de carpeta para registrar paquetes en el catálogo.
//!
//! Solo devuelve la ruta elegida por el usuario al backend; el frontend nunca
//! aporta rutas ni recibe el valor seleccionado.

use std::ffi::c_void;

use trace_catalog::ReferenceKind;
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

use super::{ApiResult, CatalogErrorDto};

fn picker_failed(message: &'static str) -> CatalogErrorDto {
    CatalogErrorDto::new("native_picker_failed", message)
}

pub(super) fn choose_catalog_folder(
    owner_hwnd: isize,
    kind: ReferenceKind,
) -> ApiResult<Option<String>> {
    // SAFETY: se inicializa COM en el hilo de bloqueo dedicado antes de crear
    // el diálogo y se equilibra con `ComApartmentGuard` al salir.
    unsafe {
        let init = CoInitializeEx(
            None,
            COINIT(COINIT_APARTMENTTHREADED.0 | COINIT_DISABLE_OLE1DDE.0),
        );
        if init.is_err() {
            return Err(picker_failed(
                "No se pudo inicializar el selector de paquetes nativo. Vuelve a intentarlo.",
            ));
        }
        let _apartment = ComApartmentGuard;

        let dialog: IFileOpenDialog = CoCreateInstance(&FileOpenDialog, None, CLSCTX_INPROC_SERVER)
            .map_err(|_| {
                picker_failed(
                    "No se pudo abrir el selector de paquetes nativo. Vuelve a intentarlo.",
                )
            })?;
        let current_options = dialog.GetOptions().map_err(|_| {
            picker_failed(
                "No se pudo configurar el selector de paquetes nativo. Vuelve a intentarlo.",
            )
        })?;
        let options = FILEOPENDIALOGOPTIONS(
            current_options.0
                | FOS_PICKFOLDERS.0
                | FOS_FORCEFILESYSTEM.0
                | FOS_PATHMUSTEXIST.0
                | FOS_NOCHANGEDIR.0,
        );
        dialog.SetOptions(options).map_err(|_| {
            picker_failed(
                "No se pudo configurar el selector de paquetes nativo. Vuelve a intentarlo.",
            )
        })?;
        match kind {
            ReferenceKind::ValidatedSessionPackage => {
                let _ = dialog.SetTitle(w!(
                    "Selecciona un paquete de sesión TRACE v0.2/v0.3 (carpeta con session.json)"
                ));
            }
            ReferenceKind::ExportedIncidentPackage => {
                let _ = dialog.SetTitle(w!(
                    "Selecciona un paquete de incidente exportado (carpeta con manifest.json)"
                ));
            }
        }
        let _ = dialog.SetOkButtonLabel(w!("Seleccionar paquete"));

        let owner = if owner_hwnd == 0 {
            None
        } else {
            Some(HWND(owner_hwnd as *mut c_void))
        };
        match dialog.Show(owner) {
            Ok(()) => {}
            Err(error) if error.code() == ERROR_CANCELLED.to_hresult() => return Ok(None),
            Err(_) => {
                return Err(picker_failed(
                    "No se pudo mostrar el selector de paquetes nativo. Vuelve a intentarlo.",
                ));
            }
        }

        let item = dialog.GetResult().map_err(|_| {
            picker_failed("No se pudo leer la carpeta elegida. Vuelve a intentarlo.")
        })?;
        let raw_path = item.GetDisplayName(SIGDN_FILESYSPATH).map_err(|_| {
            picker_failed("La carpeta elegida no es una ubicación local válida. Elige otra.")
        })?;
        // SAFETY: `GetDisplayName` devuelve una cadena UTF-16 terminada en nulo
        // asignada con CoTaskMemAlloc; se copia antes de liberar la memoria.
        let path_result = raw_path.to_string().map_err(|_| {
            picker_failed(
                "La ruta elegida no se puede usar como texto Unicode. Elige otra carpeta.",
            )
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
