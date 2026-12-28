//! Lectura acotada y validación completa de los PNG seleccionados.

use std::io::Cursor;

use trace_evidence::{Screenshot, MAX_IMAGE_DIMENSION};

use crate::digest::sha256_hex;
use crate::error::IncidentError;
use crate::fs_safe::{read_regular_file_within, SafeReadError};
use crate::limits::{MAX_DECODED_PNG_BYTES, MAX_SCREENSHOT_BYTES};

#[derive(Debug, Clone)]
pub(crate) struct VerifiedScreenshot {
    pub(crate) screenshot_id: String,
    pub(crate) path: String,
    pub(crate) width: u32,
    pub(crate) height: u32,
    pub(crate) sha256: String,
    pub(crate) caption: Option<String>,
    pub(crate) catalog_dimensions_declared: bool,
    pub(crate) catalog_sha256_declared: bool,
    pub(crate) bytes: Vec<u8>,
}

/// Lee un PNG seleccionado dentro de `root`, lo decodifica por completo y
/// comprueba dimensiones y SHA-256 contra el catálogo validado de la sesión.
pub(crate) fn verify_selected_screenshot(
    root: &std::path::Path,
    screenshot: &Screenshot,
) -> Result<VerifiedScreenshot, IncidentError> {
    let bytes = read_regular_file_within(root, screenshot.path.as_str(), MAX_SCREENSHOT_BYTES)
        .map_err(|error| match error {
            SafeReadError::UnsafePath => IncidentError::UnsafeSourcePath,
            SafeReadError::Missing => IncidentError::SourceFileMissing,
            SafeReadError::NotRegular => IncidentError::SourceFileNotRegular,
            SafeReadError::TooLarge => IncidentError::SourceFileTooLarge {
                max: MAX_SCREENSHOT_BYTES,
            },
            SafeReadError::Io => IncidentError::Io {
                operation: "read_screenshot",
            },
        })?;

    let decoder = png::Decoder::new_with_limits(
        Cursor::new(bytes.as_slice()),
        png::Limits {
            bytes: MAX_DECODED_PNG_BYTES,
        },
    );
    let mut reader = decoder.read_info().map_err(|_| IncidentError::InvalidPng)?;
    let (width, height) = {
        let info = reader.info();
        (info.width, info.height)
    };
    if width == 0 || height == 0 || width > MAX_IMAGE_DIMENSION || height > MAX_IMAGE_DIMENSION {
        return Err(IncidentError::InvalidPng);
    }

    let catalog_dimensions_declared = match (screenshot.width, screenshot.height) {
        (Some(expected_width), Some(expected_height)) => {
            if expected_width != width || expected_height != height {
                return Err(IncidentError::PngDimensionsMismatch);
            }
            true
        }
        (None, None) => false,
        _ => return Err(IncidentError::InvalidPng),
    };

    let buffer_size = reader
        .output_buffer_size()
        .ok_or(IncidentError::PngDecodeLimitExceeded)?;
    if buffer_size > MAX_DECODED_PNG_BYTES {
        return Err(IncidentError::PngDecodeLimitExceeded);
    }
    let mut buffer = vec![0u8; buffer_size];
    let frame = reader
        .next_frame(&mut buffer)
        .map_err(|_| IncidentError::InvalidPng)?;
    if frame.width != width || frame.height != height {
        return Err(IncidentError::InvalidPng);
    }

    let sha256 = sha256_hex(&bytes);
    let catalog_sha256_declared = match &screenshot.sha256 {
        Some(expected) => {
            if expected.as_str() != sha256 {
                return Err(IncidentError::PngSha256Mismatch);
            }
            true
        }
        None => false,
    };

    Ok(VerifiedScreenshot {
        screenshot_id: screenshot.id.as_str().to_owned(),
        path: screenshot.path.as_str().to_owned(),
        width,
        height,
        sha256,
        caption: screenshot.caption.clone(),
        catalog_dimensions_declared,
        catalog_sha256_declared,
        bytes,
    })
}
