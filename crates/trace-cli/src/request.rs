//! Petición de descubrimiento local.
//!
//! La petición solo transporta configuración de búsqueda: el valor de `PATH`,
//! el valor de `PATHEXT` y ubicaciones explícitas. Su `Debug` oculta los
//! valores para no filtrar rutas privadas a registros.

use std::ffi::OsString;
use std::fmt;
use std::path::PathBuf;

/// Configuración de una operación de descubrimiento local de CLIs.
///
/// - `path_env` representa el valor completo de `PATH` (`None` significa que
///   no se dispone de `PATH` y no se buscará en ninguna entrada de `PATH`).
/// - `path_ext_env` representa el valor completo de `PATHEXT` (`None` o vacío
///   usa la lista soportada por defecto).
/// - `explicit_locations` son rutas absolutas locales elegidas explícitamente
///   por el usuario; pueden ser directorios o archivos exactos.
///
/// La petición nunca consulta el directorio actual de forma implícita.
#[derive(Clone)]
pub struct DiscoveryRequest {
    pub(crate) path_env: Option<OsString>,
    pub(crate) path_ext_env: Option<OsString>,
    pub(crate) explicit_locations: Vec<PathBuf>,
}

impl DiscoveryRequest {
    /// Crea una petición con un valor de `PATH` explícito y sin ubicaciones
    /// explícitas adicionales.
    ///
    /// Pasar `None` desactiva la búsqueda en `PATH`; no se sustituye por el
    /// directorio actual ni por ninguna ruta conocida del sistema.
    pub fn new(path_env: Option<OsString>) -> Self {
        Self {
            path_env,
            path_ext_env: None,
            explicit_locations: Vec::new(),
        }
    }

    /// Lee `PATH` y `PATHEXT` del entorno del proceso actual.
    ///
    /// No expande variables, no consulta el directorio actual y no lee otras
    /// variables de entorno. Si `PATH` no está definido, el informe incluirá el
    /// diagnóstico [`PathEnvironmentMissing`](crate::DiscoveryDiagnostic::PathEnvironmentMissing).
    pub fn from_process_env() -> Self {
        Self {
            path_env: std::env::var_os("PATH"),
            path_ext_env: std::env::var_os("PATHEXT"),
            explicit_locations: Vec::new(),
        }
    }

    /// Construye una petición con todos los valores suministrados por el
    /// llamador, útil para pruebas deterministas o para integrar un entorno
    /// controlado desde el backend.
    pub fn with_environment(
        path_env: Option<OsString>,
        path_ext_env: Option<OsString>,
        explicit_locations: Vec<PathBuf>,
    ) -> Self {
        Self {
            path_env,
            path_ext_env,
            explicit_locations,
        }
    }

    /// Sustituye el valor de `PATHEXT` usado para resolver extensiones.
    pub fn with_path_ext_env(mut self, path_ext_env: Option<OsString>) -> Self {
        self.path_ext_env = path_ext_env;
        self
    }

    /// Sustituye la lista completa de ubicaciones explícitas.
    pub fn with_explicit_locations<I, P>(mut self, locations: I) -> Self
    where
        I: IntoIterator<Item = P>,
        P: Into<PathBuf>,
    {
        self.explicit_locations = locations.into_iter().map(Into::into).collect();
        self
    }

    /// Añade una ubicación explícita al final de la lista.
    pub fn with_explicit_location(mut self, location: impl Into<PathBuf>) -> Self {
        self.explicit_locations.push(location.into());
        self
    }

    /// Cantidad de ubicaciones explícitas configuradas.
    pub fn explicit_location_count(&self) -> usize {
        self.explicit_locations.len()
    }
}

impl fmt::Debug for DiscoveryRequest {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("DiscoveryRequest")
            .field("path_env_configured", &self.path_env.is_some())
            .field("path_ext_env_configured", &self.path_ext_env.is_some())
            .field("explicit_location_count", &self.explicit_locations.len())
            .finish()
    }
}
