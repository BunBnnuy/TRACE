//! # trace-mcp - servidor MCP stdio local de consulta sobre paquetes de incidente
//!
//! Biblioteca y binario Rust que exponen por el Protocolo de Contexto de
//! Modelos (MCP) una vista **local, de solo lectura y acotada** de un paquete
//! de incidente ya exportado. El paquete se selecciona explícitamente al
//! iniciar el proceso y las herramientas nunca aceptan rutas, comandos ni
//! acciones.
//!
//! ## Garantías principales
//!
//! - Usa el SDK oficial de Rust `rmcp` (versión estable fijada en
//!   `Cargo.toml`) para el protocolo MCP y el transporte stdio.
//! - Al iniciar reutiliza `trace_analysis::IncidentPackage::open` y
//!   `prepare_model_input` para validar integridad, contratos, PNG y la
//!   selección explícita, y `trace_repro::build_reproduction_plan` para
//!   obtener el plan declarativo. Las herramientas solo consultan la
//!   instantánea en memoria ya validada y saneada.
//! - **Imágenes y logs excluidos por defecto**: solo se incorporan si su ID
//!   exacto se autoriza al iniciar con `--allow-image` o `--allow-log`. Una
//!   consulta de evidencia sobre una imagen o log no autorizado devuelve
//!   `authorization_required` sin revelar si existe.
//! - **Sin rutas expuestas**: la instantánea elimina las claves
//!   `package_path`, no conserva la raíz del paquete y los errores de
//!   arranque, herramienta y protocolo son códigos y mensajes estáticos que no
//!   repiten rutas ni selectores.
//! - **Límites duros**: línea de entrada de 64 KiB, respuesta JSON de 256 KiB,
//!   páginas de hasta 25 pasos, payload de imagen en línea de hasta 2 MiB y
//!   textos no confiables tratados como datos.
//! - **Sin ejecución**: no escribe archivos, no invoca procesos, no usa la red
//!   ni el escritorio y no ejecuta el plan (`auto_execute=false`).
//!
//! ## Herramientas
//!
//! - `trace_summary`: resumen, conteos, plan y elementos autorizados.
//! - `trace_steps`: pasos declarativos paginados y filtrables.
//! - `trace_evidence`: evidencia por selector exacto `event:`, `image:`, `log:`
//!   o `annotation:`.
//! - `trace_reproduction_plan`: plan `trace-repro-plan` v1 saneado, completo o
//!   por secciones paginadas.
//!
//! ## Ejemplo
//!
//! ```no_run
//! use std::ffi::OsString;
//! use trace_mcp::{parse_args, CliAction, TraceMcpServer};
//!
//! fn preparar() -> Result<(), Box<dyn std::error::Error>> {
//!     let args = [
//!         OsString::from("--package"),
//!         OsString::from("trace-incident-S"),
//!         OsString::from("--allow-image"),
//!         OsString::from("captura-01"),
//!     ];
//!     if let CliAction::Run(config) = parse_args(args)? {
//!         let _server = TraceMcpServer::open(config)?;
//!     }
//!     Ok(())
//! }
//! ```
//!
//! V�ase `README.md` para el uso por línea de comandos, el contrato de las
//! herramientas, los límites, los errores y las pruebas.

#![forbid(unsafe_code)]
#![warn(missing_docs)]

mod cli;
mod error;
mod sanitize;
mod server;
mod state;

pub mod limits;

pub use cli::{parse_args, version_line, CliAction, StartupConfig, HELP_TEXT};
pub use error::{CliError, QueryError, ServeError, StartupError};
pub use limits::*;
pub use server::TraceMcpServer;
