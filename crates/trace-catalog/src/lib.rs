//! # trace-catalog — catálogo local SQLite de proyectos QA y referencias TRACE
//!
//! Biblioteca Rust autónoma para organizar proyectos QA y registrar de forma
//! **explícita** referencias locales a sesiones TRACE validadas (contratos
//! `trace-evidence` v0.2/v0.3) y a paquetes de incidente ya exportados
//! (validados con `trace-analysis`). No depende de Tauri, del escritorio, de
//! la red ni de APIs de UI.
//!
//! ## Principios
//!
//! - **Sin escaneo automático**: solo se inspecciona la raíz concreta que el
//!   anfitrión entrega en una llamada de registro o verificación explícita.
//! - **Solo metadatos**: la base SQLite guarda proyectos, entorno, versión,
//!   identificadores, contratos, recuentos y resúmenes SHA-256. Nunca guarda
//!   fotos PNG, logs, credenciales ni textos de evidencia (títulos, captions,
//!   etiquetas UIA, esperado/observado o notas).
//! - **Rutas privadas solo backend**: la ruta canónica de cada paquete se
//!   conserva en una columna interna para poder comprobar integridad, pero no
//!   aparece en ningún DTO serializable, resultado ni error.
//! - **Deduplicación**: repetir el registro del mismo artefacto en un proyecto
//!   devuelve la referencia existente (`deduplicated = true`); el mismo
//!   paquete puede vincularse a proyectos distintos.
//! - **Integridad explícita**: `verify_reference` detecta paquetes ausentes o
//!   modificados sin alterar los originales ni los resúmenes esperados.
//! - **Desvincular sin borrar**: `unlink_reference` solo elimina la fila del
//!   catálogo; nunca toca archivos ni directorios.
//!
//! ## Ejemplo
//!
//! ```
//! use trace_catalog::{Catalog, ProjectInput, ProjectSearch};
//!
//! fn main() -> Result<(), trace_catalog::CatalogError> {
//!     let mut catalog = Catalog::open_in_memory()?;
//!     let project = catalog.create_project(ProjectInput::new(
//!         "Checkout QA",
//!         "Windows 11 Pro 23H2",
//!         "2.4.0",
//!     ))?;
//!     let page = catalog.search_projects(&ProjectSearch {
//!         text: Some("checkout".to_owned()),
//!         ..ProjectSearch::default()
//!     })?;
//!     assert_eq!(page.total_items, 1);
//!     assert_eq!(page.items[0].id, project.id);
//!     Ok(())
//! }
//! ```
//!
//! Véase `README.md` para el flujo completo y `docs/TAURI-INTEGRATION.md` para
//! recomendaciones de integración en el backend Tauri.

#![forbid(unsafe_code)]
#![warn(missing_docs)]

mod digest;
mod error;
mod fs_safe;
mod inspect;
pub mod limits;
mod migrations;
mod model;
mod store;
mod validation;

pub use error::CatalogError;
pub use limits::*;
pub use model::{
    CatalogReference, PackageContract, Page, Project, ProjectInput, ProjectSearch, ProjectStatus,
    ProjectStatusFilter, ReferenceKind, ReferenceSearch, ReferenceState, ReferenceStateFilter,
    Registration, UnlinkReceipt,
};
pub use store::Catalog;
