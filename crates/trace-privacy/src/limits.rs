//! Límites duros y constantes de `trace-privacy`.
//!
//! Ninguno de estos valores es configurable por el llamador: acotan la
//! entrada PNG, las dimensiones, la memoria decodificada, el número de
//! regiones y el tamaño de la salida.

/// Máximo de bytes del PNG de entrada.
pub const MAX_PNG_BYTES: usize = 32 * 1024 * 1024;
/// Lado máximo (ancho o alto) de una imagen PNG.
pub const MAX_IMAGE_DIMENSION: u32 = 32_768;
/// Máximo de bytes decodificados o de trabajo para una imagen.
pub const MAX_DECODED_BYTES: usize = 128 * 1024 * 1024;
/// Máximo de regiones a ocultar en una petición.
pub const MAX_REGIONS: usize = 1024;
/// Máximo de bytes del PNG de salida re-codificado.
pub const MAX_OUTPUT_BYTES: usize = 64 * 1024 * 1024;
