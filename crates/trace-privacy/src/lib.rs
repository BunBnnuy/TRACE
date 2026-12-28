//! # trace-privacy — ocultación de regiones sensibles en capturas PNG
//!
//! Biblioteca Rust independiente para ocultar regiones sensibles de una
//! captura PNG antes de compartirla. Recibe bytes PNG y una lista de
//! rectángulos en píxeles; devuelve un PNG nuevo en memoria donde cada región
//! queda cubierta por un relleno uniforme y opaco, sin desenfoque ni pixelado
//! reversible.
//!
//! ## Garantías principales
//!
//! - No escribe en disco, no modifica los bytes de entrada, no usa la red, no
//!   accede al escritorio ni ejecuta procesos.
//! - Valida y acota tamaño de entrada, dimensiones, memoria decodificada,
//!   número de regiones y límites de cada rectángulo.
//! - Elimina metadatos y chunks auxiliares del PNG de salida: el resultado es
//!   un PNG estático nuevo con solo `IHDR`, `IDAT` e `IEND`.
//! - La salida es determinista para la misma entrada, regiones y opciones.
//! - Devuelve SHA-256 de origen y destino y un resumen de regiones aplicadas
//!   sin contenido de imagen.
//! - Incluye una utilidad para convertir coordenadas relativas normalizadas de
//!   un control UI Automation a píxeles con margen configurable y recorte a la
//!   imagen, siguiendo la convención de coordenadas del contrato v0.3 de
//!   `trace-evidence`.
//!
//! ## Ejemplo
//!
//! ```
//! use trace_privacy::{redact_png, PixelRect};
//!
//! fn ocultar(png: &[u8]) -> Result<Vec<u8>, trace_privacy::PrivacyError> {
//!     let regiones = [PixelRect::new(10, 10, 80, 24)];
//!     let resultado = redact_png(png, &regiones)?;
//!     let _sha_origen = &resultado.report.source_sha256;
//!     let _sha_destino = &resultado.report.output_sha256;
//!     Ok(resultado.bytes)
//! }
//! ```
//!
//! ## Límites de diseño
//!
//! - La ocultación es destructiva en las regiones indicadas: sustituye los
//!   píxeles por un color sólido opaco. No inspecciona el contenido de la
//!   imagen ni decide qué regiones son sensibles; el llamador debe indicar
//!   todas las regiones necesarias.
//! - La biblioteca trabaja solo en memoria y no puede proteger copias del PNG
//!   original fuera de su control.
//! - El contrato v0.3 de `trace-evidence` expresa `UiaControlRect` en píxeles
//!   relativos al área visible del objetivo; esta biblioteca usa la misma
//!   convención (origen arriba a la izquierda, límites semiabiertos) al
//!   convertir coordenadas normalizadas.
//!
//! Véase `README.md` para la API completa, los límites duros, los códigos de
//! error y las pruebas sintéticas.

#![forbid(unsafe_code)]
#![warn(missing_docs)]

mod digest;
mod error;
mod png;
mod rect;

pub mod limits;

pub use error::PrivacyError;
pub use limits::*;
pub use png::{
    redact_png, redact_png_with_fill, redact_png_with_options, ColorKind, FillColor, RedactedPng,
    RedactionOptions, RedactionReport, RedactionSummary,
};
pub use rect::{
    normalized_rect_to_pixels, normalized_target_rect_to_pixels, NormalizedRect, PixelRect,
};
