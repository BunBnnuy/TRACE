//! Errores estáticos y seguros de `trace-privacy`.
//!
//! Ningún error incluye bytes de la imagen, contenido de píxeles, rutas
//! locales ni datos del llamador. Solo contiene códigos estables, índices y
//! límites numéricos.

use std::fmt;

/// Error producido al validar la entrada, las regiones o al recodificar el PNG.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PrivacyError {
    /// El PNG de entrada supera el máximo de bytes permitido.
    InputTooLarge {
        /// Máximo permitido en bytes.
        max: usize,
    },
    /// El PNG no es válido, está truncado o tiene una estructura corrupta.
    InvalidPng,
    /// Las dimensiones del PNG son cero o superan el máximo permitido.
    InvalidDimensions {
        /// Máximo permitido para ancho y alto.
        max: u32,
    },
    /// El PNG requiere más memoria decodificada que la permitida.
    PngDecodeLimitExceeded {
        /// Máximo de bytes decodificados permitido.
        max: usize,
    },
    /// La petición contiene más regiones que el máximo permitido.
    TooManyRegions {
        /// Máximo de regiones permitido.
        max: usize,
    },
    /// Una región tiene ancho o alto cero.
    EmptyRegion {
        /// Índice basado en cero de la región en la petición.
        index: usize,
    },
    /// La suma de coordenada y tamaño de una región desborda `u32`.
    RegionOverflow {
        /// Índice basado en cero de la región en la petición.
        index: usize,
    },
    /// Una región queda fuera de los límites de la imagen.
    RegionOutOfBounds {
        /// Índice basado en cero de la región en la petición.
        index: usize,
    },
    /// Un rectángulo normalizado contiene valores no finitos, negativos, fuera
    /// de `[0, 1]`, vacíos o que exceden el objetivo.
    InvalidNormalizedRect,
    /// Las dimensiones de imagen u objetivo son cero o superan el máximo.
    InvalidImageDimensions {
        /// Máximo permitido para ancho y alto.
        max: u32,
    },
    /// Tras aplicar margen y recorte, la región no cubre ningún píxel de la
    /// imagen.
    RegionClippedAway,
    /// El PNG de salida supera el máximo de bytes permitido.
    OutputTooLarge {
        /// Máximo permitido en bytes.
        max: usize,
    },
    /// Falló la codificación interna del PNG de salida.
    EncodingFailed,
}

impl PrivacyError {
    /// Código ASCII estable para interfaces, registros y pruebas.
    pub const fn code(&self) -> &'static str {
        match self {
            Self::InputTooLarge { .. } => "input_too_large",
            Self::InvalidPng => "invalid_png",
            Self::InvalidDimensions { .. } => "invalid_dimensions",
            Self::PngDecodeLimitExceeded { .. } => "png_decode_limit_exceeded",
            Self::TooManyRegions { .. } => "too_many_regions",
            Self::EmptyRegion { .. } => "empty_region",
            Self::RegionOverflow { .. } => "region_overflow",
            Self::RegionOutOfBounds { .. } => "region_out_of_bounds",
            Self::InvalidNormalizedRect => "invalid_normalized_rect",
            Self::InvalidImageDimensions { .. } => "invalid_image_dimensions",
            Self::RegionClippedAway => "region_clipped_away",
            Self::OutputTooLarge { .. } => "output_too_large",
            Self::EncodingFailed => "encoding_failed",
        }
    }
}

impl fmt::Display for PrivacyError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::InputTooLarge { max } => {
                write!(f, "el PNG de entrada supera el máximo de {max} bytes")
            }
            Self::InvalidPng => f.write_str("el PNG de entrada no es válido o está corrupto"),
            Self::InvalidDimensions { max } => {
                write!(
                    f,
                    "las dimensiones del PNG deben estar entre 1 y {max} píxeles"
                )
            }
            Self::PngDecodeLimitExceeded { max } => {
                write!(
                    f,
                    "el PNG requiere más de {max} bytes de memoria decodificada"
                )
            }
            Self::TooManyRegions { max } => {
                write!(f, "la petición supera el máximo de {max} regiones")
            }
            Self::EmptyRegion { index } => {
                write!(f, "la región {index} tiene ancho o alto cero")
            }
            Self::RegionOverflow { index } => {
                write!(f, "la región {index} desborda sus coordenadas")
            }
            Self::RegionOutOfBounds { index } => {
                write!(f, "la región {index} queda fuera de la imagen")
            }
            Self::InvalidNormalizedRect => f.write_str("el rectángulo normalizado no es válido"),
            Self::InvalidImageDimensions { max } => {
                write!(
                    f,
                    "las dimensiones de imagen u objetivo deben estar entre 1 y {max} píxeles"
                )
            }
            Self::RegionClippedAway => {
                f.write_str("la región queda completamente fuera de la imagen tras el recorte")
            }
            Self::OutputTooLarge { max } => {
                write!(f, "el PNG de salida supera el máximo de {max} bytes")
            }
            Self::EncodingFailed => f.write_str("no se pudo codificar el PNG de salida"),
        }
    }
}

impl std::error::Error for PrivacyError {}
