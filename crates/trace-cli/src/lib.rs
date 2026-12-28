//! # trace-cli · v0.1
//!
//! Biblioteca Rust independiente para **descubrir localmente** candidatos de
//! Codex, OpenCode, Claude Code y Gemini CLI en Windows a partir de `PATH` y de
//! ubicaciones explícitas del usuario.
//!
//! ## Garantías de diseño
//!
//! - Solo se consultan metadatos de archivos y directorios locales. No se abre
//!   ni lee el contenido de los candidatos, no se ejecutan comandos, no se leen
//!   credenciales, no se invocan modelos y no se realiza ninguna petición de
//!   red.
//! - Solo se admiten rutas absolutas con unidad local (`X:\...`). Se rechazan
//!   las rutas relativas (nunca se busca implícitamente en el directorio
//!   actual), UNC, dispositivos, verbatim, URL, unidades de red mapeadas y
//!   enlaces simbólicos o puntos de unión en cualquier componente.
//! - El orden de precedencia es: entradas de `PATH` en orden, extensiones
//!   según `PATHEXT` dentro de cada directorio y, después, ubicaciones
//!   explícitas en el orden recibido. El primer candidato único de cada
//!   herramienta es el seleccionado.
//! - Se distinguen ejecutables (`.exe`/`.com`) y shims (`.cmd`/`.bat`/`.ps1`)
//!   únicamente por extensión; no se interpreta el contenido de un shim.
//! - Los duplicados léxicos del mismo archivo se consolidan en un candidato con
//!   origen principal y orígenes duplicados. Los duplicados de ubicación se
//!   reportan como diagnósticos.
//! - El informe [`DiscoveryReport`] es `serde` y **no contiene rutas ni
//!   mensajes crudos del sistema operativo**: usa índices de configuración,
//!   identificadores opacos de candidato y códigos estáticos. [`Discovery`]
//!   conserva las rutas solo para acceso del backend mediante
//!   [`Discovery::candidate_path`] y [`Discovery::selected_path`], con `Debug`
//!   redactado.
//! - La presencia de un archivo candidato no infiere autenticación, visión,
//!   disponibilidad de modelos, salud ni capacidad de ejecución. `Detected`
//!   solo significa que existe un archivo local con el nombre y extensión
//!   esperados.
//!
//! El crate no depende de Tauri, JUMP ni de otros crates de TRACE. La
//! integración prevista se describe en `docs/TAURI-INTEGRATION.md` y el
//! contrato en `docs/CONTRACT-v0.1.md`.

#![deny(unsafe_code)]
#![warn(missing_docs)]

pub mod discover;
pub mod error;
pub mod model;
pub mod request;
mod windows_path;

pub use discover::{discover, discover_report, Discovery};
pub use error::DiscoveryError;
pub use model::{
    CandidateKind, CliCandidate, CliTool, DiscoveryContractVersion, DiscoveryDiagnostic,
    DiscoveryReport, DiscoverySummary, ExtensionDescriptor, LocationRef, ToolDiscovery, ToolStatus,
    DEFAULT_PATH_EXT, MAX_EXPLICIT_LOCATIONS, MAX_PATH_ENTRIES, MAX_PATH_EXT_ENTRIES,
};
pub use request::DiscoveryRequest;
