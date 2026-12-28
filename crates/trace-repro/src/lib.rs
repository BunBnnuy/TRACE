//! # trace-repro - plan de reproducción declarativo desde un paquete de incidente
//!
//! Biblioteca Rust independiente que convierte un paquete de incidente
//! exportado por `trace-incident` en un plan de reproducción declarativo
//! versionado (`trace-repro-plan` v1) y su versión Markdown, pensado para un
//! agente externo que use el vocabulario público de JUMP (ventanas, controles
//! UIA, clics, esperas y capturas).
//!
//! ## Garantías principales
//!
//! - Abre y valida el paquete con
//!   [`trace_analysis::IncidentPackage`] para reutilizar la validación de
//!   integridad, contratos, PNG y referencias internas.
//! - Relee `manifest.json` y `steps.json` con límites duros y verifica tamaño
//!   y SHA-256 de `steps.json` contra el manifiesto antes de usar sus datos.
//! - Produce un plan JSON determinista y acotado con objetivo de ventana,
//!   precondiciones, pasos ordenados, acción declarativa, localizador
//!   preferente UIA, alternativa por coordenadas relativas, espera sugerida
//!   acotada, evidencia `event:`/`image:` y comprobación final con el esperado
//!   y el observado del tester.
//! - Marca como `ambiguous` o `not_automatable` los pasos sin datos
//!   suficientes o que no son acciones, sin inventar acciones ni localizadores.
//! - Trata todo texto capturado como dato no confiable: se conserva en
//!   objetos [`UntrustedText`] con `trust: "untrusted_data"` y se escapa en
//!   Markdown dentro de code spans o bloques cercados con valla adaptativa.
//! - No depende del código de JUMP, no ejecuta JUMP, no genera código
//!   ejecutable, no usa `unsafe`, no accede al escritorio, a la red ni a
//!   procesos.
//!
//! ## Flujo de uso
//!
//! ```no_run
//! use std::path::Path;
//! use trace_repro::{build_reproduction_plan, export_reproduction_plan};
//!
//! fn construir() -> Result<(), trace_repro::ReproError> {
//!     let plan = build_reproduction_plan(Path::new("trace-incident-S"))?;
//!     let json = plan.to_json()?;
//!     let markdown = plan.to_markdown()?;
//!     let _ = (json, markdown);
//!
//!     // Salida en un directorio nuevo, fuera del paquete original.
//!     let exportado = export_reproduction_plan(
//!         Path::new("trace-incident-S"),
//!         Path::new("salida"),
//!     )?;
//!     let _ = exportado.written.output_dir;
//!     Ok(())
//! }
//! ```
//!
//! Véase `README.md` para el esquema del plan, los límites, los errores y las
//! limitaciones detalladas.

#![forbid(unsafe_code)]
#![warn(missing_docs)]

mod digest;
mod error;
mod fs_safe;
mod plan;
mod render;
mod source;
mod write;

pub mod limits;

pub use error::ReproError;
pub use limits::*;
pub use plan::{
    build_reproduction_plan, AfterCapture, CoordinateFallback, FinalCheck, LinkedUiaObservation,
    ObservedWindowSize, PlanAction, PlanExecution, PlanOmission, PlanStep, PlanTrust,
    PlanUncertainty, Precondition, ReferenceImage, ReproductionPlan, StepData, StepSource,
    StepStatus, UiaLocator, UiaObservedState, UiaRect, UntrustedText, WaitPolicy, WaitSuggestion,
    WindowSize, WindowTarget,
};
pub use write::{
    export_reproduction_plan, write_reproduction_plan, ExportedReproductionPlan,
    WrittenReproductionPlan,
};
