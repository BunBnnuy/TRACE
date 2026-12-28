//! Validación acotada de cabecera y decodificación completa de PNG.

use std::io::Cursor;

use crate::error::AnalysisError;
use crate::limits::{MAX_DECODED_PNG_BYTES, MAX_IMAGE_DIMENSION};

fn validate_dimensions(width: u32, height: u32) -> Result<(u32, u32), AnalysisError> {
    if width == 0 || height == 0 || width > MAX_IMAGE_DIMENSION || height > MAX_IMAGE_DIMENSION {
        return Err(AnalysisError::InvalidPng);
    }
    Ok((width, height))
}

/// Valida la cabecera y estructura inicial del PNG y devuelve sus dimensiones.
pub(crate) fn validate_png_header(bytes: &[u8]) -> Result<(u32, u32), AnalysisError> {
    let decoder = png::Decoder::new_with_limits(
        Cursor::new(bytes),
        png::Limits {
            bytes: MAX_DECODED_PNG_BYTES,
        },
    );
    let reader = decoder.read_info().map_err(|_| AnalysisError::InvalidPng)?;
    let info = reader.info();
    validate_dimensions(info.width, info.height)
}

/// Decodifica por completo un PNG y comprueba que sus dimensiones coinciden
/// con las metadatas verificadas del paquete.
pub(crate) fn decode_png_checked(
    bytes: &[u8],
    expected_width: u32,
    expected_height: u32,
) -> Result<(), AnalysisError> {
    let decoder = png::Decoder::new_with_limits(
        Cursor::new(bytes),
        png::Limits {
            bytes: MAX_DECODED_PNG_BYTES,
        },
    );
    let mut reader = decoder.read_info().map_err(|_| AnalysisError::InvalidPng)?;
    let (width, height) = {
        let info = reader.info();
        validate_dimensions(info.width, info.height)?
    };
    if width != expected_width || height != expected_height {
        return Err(AnalysisError::PngDimensionsMismatch);
    }
    let buffer_size = reader
        .output_buffer_size()
        .ok_or(AnalysisError::PngDecodeLimitExceeded)?;
    if buffer_size > MAX_DECODED_PNG_BYTES {
        return Err(AnalysisError::PngDecodeLimitExceeded);
    }
    let mut buffer = vec![0u8; buffer_size];
    let frame = reader
        .next_frame(&mut buffer)
        .map_err(|_| AnalysisError::InvalidPng)?;
    if frame.width != width || frame.height != height {
        return Err(AnalysisError::InvalidPng);
    }
    Ok(())
}
