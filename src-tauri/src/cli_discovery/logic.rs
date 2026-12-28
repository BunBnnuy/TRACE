//! Lógica del backend para la detección local de CLIs de IA.
//!
//! Las ubicaciones explícitas elegidas con el selector nativo y el último
//! resultado privado de `trace-cli` viven solo aquí, en memoria. El frontend
//! recibe exclusivamente el `DiscoveryReport` serializable y un contador de
//! ubicaciones; nunca rutas, contenidos ni mensajes crudos del sistema.

use std::path::PathBuf;
use std::sync::{Arc, Mutex, MutexGuard};

use serde::{Deserialize, Serialize};
use trace_cli::{
    discover, Discovery, DiscoveryError, DiscoveryReport, DiscoveryRequest, MAX_EXPLICIT_LOCATIONS,
};

/// Modo del selector nativo de ubicaciones opcionales.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum CliLocationPickerMode {
    /// Archivos ejecutables o shims concretos.
    Files,
    /// Carpetas en las que buscar los nombres de las cuatro herramientas.
    Folders,
}

/// Cantidad de ubicaciones explícitas en memoria, sin revelar cuáles son.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub(crate) struct CliLocationCountView {
    pub(crate) count: usize,
}

/// Errores estáticos de la integración Tauri con `trace-cli`.
///
/// Se serializan con etiqueta `code`; nunca incluyen rutas, nombres de archivo
/// del sistema ni textos de error del sistema operativo.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(tag = "code", rename_all = "snake_case")]
pub(crate) enum CliIntegrationError {
    /// `PATH` contiene más segmentos que el máximo admitido.
    TooManyPathEntries { supplied: usize, max: usize },
    /// El estado contiene más ubicaciones explícitas que el máximo admitido.
    TooManyExplicitLocations { supplied: usize, max: usize },
    /// `PATHEXT` contiene más segmentos que el máximo admitido.
    TooManyPathExtEntries { supplied: usize, max: usize },
    /// La selección nativa haría superar el máximo de ubicaciones explícitas.
    ExplicitLocationLimitReached { supplied: usize, max: usize },
    /// El entorno no ofrece el selector nativo de ubicaciones.
    NativeLocationPickerUnavailable,
    /// El selector nativo falló o devolvió una selección ilegible.
    NativeLocationPickerFailed,
    /// La tarea de descubrimiento en segundo plano no pudo completarse.
    DiscoveryTaskFailed,
}

impl From<DiscoveryError> for CliIntegrationError {
    fn from(error: DiscoveryError) -> Self {
        match error {
            DiscoveryError::TooManyPathEntries { supplied, max } => {
                Self::TooManyPathEntries { supplied, max }
            }
            DiscoveryError::TooManyExplicitLocations { supplied, max } => {
                Self::TooManyExplicitLocations { supplied, max }
            }
            DiscoveryError::TooManyPathExtEntries { supplied, max } => {
                Self::TooManyPathExtEntries { supplied, max }
            }
        }
    }
}

#[derive(Default)]
struct BackendState {
    explicit_locations: Vec<PathBuf>,
    /// Se conserva para una fase posterior del backend que necesite resolver
    /// una ruta seleccionada sin exponerla; se borra al limpiar o cambiar la
    /// configuración y nunca se serializa ni registra.
    #[allow(dead_code)]
    last_discovery: Option<Discovery>,
}

/// Estado en memoria compartido por los comandos de detección local.
#[derive(Clone, Default)]
pub(crate) struct CliDiscoveryManager {
    inner: Arc<Mutex<BackendState>>,
}

impl CliDiscoveryManager {
    fn lock(&self) -> MutexGuard<'_, BackendState> {
        self.inner
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
    }

    /// Añade ubicaciones ya elegidas por el usuario mediante el selector
    /// nativo. No acepta rutas del frontend. Devuelve solo el total.
    pub(crate) fn add_explicit_locations(
        &self,
        locations: Vec<PathBuf>,
    ) -> Result<CliLocationCountView, CliIntegrationError> {
        let mut guard = self.lock();
        let supplied = guard
            .explicit_locations
            .len()
            .saturating_add(locations.len());
        if supplied > MAX_EXPLICIT_LOCATIONS {
            return Err(CliIntegrationError::ExplicitLocationLimitReached {
                supplied,
                max: MAX_EXPLICIT_LOCATIONS,
            });
        }
        guard.explicit_locations.extend(locations);
        guard.last_discovery = None;
        Ok(CliLocationCountView {
            count: guard.explicit_locations.len(),
        })
    }

    /// Elimina las ubicaciones explícitas y el último resultado privado.
    pub(crate) fn clear(&self) -> CliLocationCountView {
        let mut guard = self.lock();
        guard.explicit_locations.clear();
        guard.last_discovery = None;
        CliLocationCountView { count: 0 }
    }

    /// Detecta candidatos con el `PATH`/`PATHEXT` del proceso en el momento
    /// de la acción explícita y las ubicaciones opcionales ya aprobadas.
    pub(crate) fn discover_local(&self) -> Result<DiscoveryReport, CliIntegrationError> {
        self.discover_with(DiscoveryRequest::from_process_env())
    }

    /// Variante determinista para pruebas: inyecta el entorno base y conserva
    /// las ubicaciones explícitas del estado, sin tocar el entorno global.
    pub(crate) fn discover_with(
        &self,
        base_request: DiscoveryRequest,
    ) -> Result<DiscoveryReport, CliIntegrationError> {
        let mut guard = self.lock();
        let request =
            base_request.with_explicit_locations(guard.explicit_locations.iter().cloned());
        let discovery = discover(&request).map_err(CliIntegrationError::from)?;
        let report = discovery.report().clone();
        guard.last_discovery = Some(discovery);
        Ok(report)
    }

    /// Copia en memoria de las ubicaciones explícitas para el resolvedor de
    /// proveedores del backend; nunca se serializa ni se registra.
    pub(crate) fn explicit_locations_snapshot(&self) -> Vec<PathBuf> {
        self.lock().explicit_locations.clone()
    }

    #[cfg(test)]
    pub(crate) fn explicit_location_count(&self) -> usize {
        self.lock().explicit_locations.len()
    }

    #[cfg(test)]
    pub(crate) fn has_last_discovery(&self) -> bool {
        self.lock().last_discovery.is_some()
    }
}
