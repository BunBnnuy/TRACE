//! Aprobación explícita de la entrada preparada por `trace-analysis` y
//! reverificación de las fotografías seleccionadas justo antes de ejecutar.

use std::collections::HashSet;
use std::fmt;
use std::io::Cursor;

use sha2::{Digest, Sha256};
use trace_analysis::{
    ModelInputPreview, ModelResponse, ANALYSIS_INPUT_SCHEMA, ANALYSIS_INPUT_SCHEMA_VERSION,
    MAX_DECODED_PNG_BYTES, MAX_IMAGE_DIMENSION, MAX_IMAGE_FILE_BYTES, MAX_SELECTED_IMAGES,
    MAX_SELECTED_IMAGE_BYTES_TOTAL,
};

use crate::error::RunnerError;
use crate::limits::MAX_PROMPT_BYTES;

const PNG_SIGNATURE: [u8; 8] = [137, 80, 78, 71, 13, 10, 26, 10];

#[derive(Debug, Clone)]
pub(crate) struct ApprovedImageMeta {
    pub(crate) evidence_id: String,
    pub(crate) sha256: String,
}

/// Entrada aprobada explícitamente para un análisis local.
///
/// Encapsula la vista previa de `trace-analysis` después de:
///
/// - serializar y acotar el contexto aprobado;
/// - comprobar que cada imagen seleccionada tiene SHA-256, cabecera PNG y
///   dimensiones coherentes con los bytes reales;
/// - comprobar que cada imagen coincide exactamente con
///   `observations.images` y `evidence_index` del contexto aprobado;
/// - rechazar imágenes duplicadas o no aprobadas.
///
/// Solo se construye mediante [`ApprovedAnalysis::approve`]; no expone
/// mutabilidad sobre la vista previa ni sobre los bytes de las imágenes.
pub struct ApprovedAnalysis {
    preview: ModelInputPreview,
    context_json: String,
    context_sha256: String,
    image_meta: Vec<ApprovedImageMeta>,
}

impl fmt::Debug for ApprovedAnalysis {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("ApprovedAnalysis")
            .field("context_bytes", &self.context_json.len())
            .field("context_sha256", &self.context_sha256)
            .field("selected_images", &self.image_meta.len())
            .field(
                "image_digests",
                &self
                    .image_meta
                    .iter()
                    .map(|image| image.sha256.as_str())
                    .collect::<Vec<_>>(),
            )
            .finish()
    }
}

impl ApprovedAnalysis {
    /// Aprueba explícitamente una vista previa y reverifica todas sus imágenes.
    ///
    /// No modifica el paquete de origen ni escribe archivos. Devuelve errores
    /// con códigos estáticos sin incluir contenido de evidencia.
    pub fn approve(preview: ModelInputPreview) -> Result<Self, RunnerError> {
        if preview.context.schema != ANALYSIS_INPUT_SCHEMA
            || preview.context.schema_version != ANALYSIS_INPUT_SCHEMA_VERSION
        {
            return Err(RunnerError::ApprovedInputMismatch);
        }

        let image_meta = verify_selected_images(&preview)?;
        let context_json = preview.context_json().map_err(RunnerError::from)?;
        if context_json.is_empty() || context_json.len() > MAX_PROMPT_BYTES {
            return Err(RunnerError::ContextTooLarge {
                max: MAX_PROMPT_BYTES,
            });
        }
        let context_sha256 = sha256_hex(context_json.as_bytes());
        Ok(Self {
            preview,
            context_json,
            context_sha256,
            image_meta,
        })
    }

    /// Contexto JSON compacto y exacto aprobado para enviar al modelo.
    pub fn context_json(&self) -> &str {
        &self.context_json
    }

    /// SHA-256 del contexto JSON aprobado.
    pub fn context_sha256(&self) -> &str {
        &self.context_sha256
    }

    /// Número de imágenes seleccionadas y reverificadas.
    pub fn selected_image_count(&self) -> usize {
        self.image_meta.len()
    }

    /// SHA-256 de cada imagen seleccionada, en el orden aprobado.
    pub fn selected_image_digests(&self) -> impl Iterator<Item = &str> {
        self.image_meta.iter().map(|image| image.sha256.as_str())
    }

    /// Identificadores de evidencia de las imágenes seleccionadas.
    pub fn selected_image_evidence_ids(&self) -> impl Iterator<Item = &str> {
        self.image_meta
            .iter()
            .map(|image| image.evidence_id.as_str())
    }

    /// Valida una respuesta JSON y sus citas contra el contexto aprobado.
    ///
    /// Delega en `trace-analysis`; rechaza campos desconocidos, excesos,
    /// citas duplicadas, IDs inventados y observaciones basadas solo en
    /// anotaciones del tester. Los errores no repiten contenido ni IDs.
    pub fn validate_response_json(
        &self,
        response_json: &str,
    ) -> Result<ModelResponse, RunnerError> {
        self.preview
            .validate_response_json(response_json)
            .map_err(RunnerError::from)
    }

    /// Valida una respuesta ya tipada y sus citas contra el contexto aprobado.
    pub fn validate_response(&self, response: &ModelResponse) -> Result<(), RunnerError> {
        self.preview
            .validate_response(response)
            .map_err(RunnerError::from)
    }

    #[cfg(test)]
    pub(crate) fn preview(&self) -> &ModelInputPreview {
        &self.preview
    }

    pub(crate) fn selected_images(&self) -> &[trace_analysis::SelectedImage] {
        &self.preview.selected_images
    }
}

fn verify_selected_images(
    preview: &ModelInputPreview,
) -> Result<Vec<ApprovedImageMeta>, RunnerError> {
    let images = &preview.selected_images;
    let context_images = &preview.context.observations.images;
    if images.len() > MAX_SELECTED_IMAGES {
        return Err(RunnerError::TooManySelectedImages {
            max: MAX_SELECTED_IMAGES,
        });
    }
    let image_index_count = preview
        .context
        .evidence_index
        .iter()
        .filter(|entry| entry.kind == "image")
        .count();
    if context_images.len() != images.len()
        || image_index_count != images.len()
        || preview.context.facts.selected_images != images.len()
    {
        return Err(RunnerError::ApprovedInputMismatch);
    }

    let mut total_bytes = 0usize;
    let mut seen_evidence_ids = HashSet::with_capacity(images.len());
    let mut metas = Vec::with_capacity(images.len());
    for image in images {
        if image.media_type != "image/png" {
            return Err(RunnerError::SelectedImageReverificationFailed {
                reason: "media_type",
            });
        }
        if image.bytes.len() > MAX_IMAGE_FILE_BYTES {
            return Err(RunnerError::SelectedImageReverificationFailed {
                reason: "image_bytes_limit",
            });
        }
        total_bytes = total_bytes.checked_add(image.bytes.len()).ok_or(
            RunnerError::SelectedImageBytesExceeded {
                max: MAX_SELECTED_IMAGE_BYTES_TOTAL,
            },
        )?;
        if total_bytes > MAX_SELECTED_IMAGE_BYTES_TOTAL {
            return Err(RunnerError::SelectedImageBytesExceeded {
                max: MAX_SELECTED_IMAGE_BYTES_TOTAL,
            });
        }
        if !valid_sha256(&image.sha256) {
            return Err(RunnerError::SelectedImageReverificationFailed {
                reason: "invalid_sha256",
            });
        }
        if sha256_hex(&image.bytes) != image.sha256 {
            return Err(RunnerError::SelectedImageReverificationFailed {
                reason: "sha256_mismatch",
            });
        }
        let (width, height) = parse_png_dimensions(&image.bytes).ok_or(
            RunnerError::SelectedImageReverificationFailed {
                reason: "invalid_png_header",
            },
        )?;
        if width != image.width || height != image.height {
            return Err(RunnerError::SelectedImageReverificationFailed {
                reason: "png_dimensions_mismatch",
            });
        }
        verify_png_decodes(&image.bytes, width, height)?;
        if image.evidence_id != format!("image:{}", image.screenshot_id)
            || image.screenshot_id.is_empty()
            || !seen_evidence_ids.insert(image.evidence_id.clone())
        {
            return Err(RunnerError::SelectedImageReverificationFailed {
                reason: "evidence_id",
            });
        }
        if !valid_public_identifier(&image.screenshot_id) {
            return Err(RunnerError::SelectedImageReverificationFailed {
                reason: "screenshot_id",
            });
        }

        let matching_observations = context_images
            .iter()
            .filter(|observation| {
                observation.evidence_id == image.evidence_id
                    && observation.screenshot_id == image.screenshot_id
                    && observation.package_path == image.package_path
                    && observation.media_type == image.media_type
                    && observation.width == image.width
                    && observation.height == image.height
                    && observation.sha256 == image.sha256
            })
            .count();
        if matching_observations != 1 {
            return Err(RunnerError::ApprovedInputMismatch);
        }
        let matching_index_entries = preview
            .context
            .evidence_index
            .iter()
            .filter(|entry| {
                entry.evidence_id == image.evidence_id
                    && entry.kind == "image"
                    && entry.source_ref == image.screenshot_id
                    && entry.trust == "structured_observation"
            })
            .count();
        if matching_index_entries != 1 {
            return Err(RunnerError::ApprovedInputMismatch);
        }
        metas.push(ApprovedImageMeta {
            evidence_id: image.evidence_id.clone(),
            sha256: image.sha256.clone(),
        });
    }

    for observation in context_images {
        if !seen_evidence_ids.contains(&observation.evidence_id) {
            return Err(RunnerError::ApprovedInputMismatch);
        }
    }

    Ok(metas)
}

fn verify_png_decodes(bytes: &[u8], width: u32, height: u32) -> Result<(), RunnerError> {
    let invalid = || RunnerError::SelectedImageReverificationFailed {
        reason: "invalid_png",
    };
    let decoder = png::Decoder::new_with_limits(
        Cursor::new(bytes),
        png::Limits {
            bytes: MAX_DECODED_PNG_BYTES,
        },
    );
    let mut reader = decoder.read_info().map_err(|_| invalid())?;
    let (decoded_width, decoded_height) = {
        let info = reader.info();
        (info.width, info.height)
    };
    if decoded_width != width || decoded_height != height {
        return Err(RunnerError::SelectedImageReverificationFailed {
            reason: "png_dimensions_mismatch",
        });
    }
    let buffer_size =
        reader
            .output_buffer_size()
            .ok_or(RunnerError::SelectedImageReverificationFailed {
                reason: "png_decode_limit",
            })?;
    if buffer_size > MAX_DECODED_PNG_BYTES {
        return Err(RunnerError::SelectedImageReverificationFailed {
            reason: "png_decode_limit",
        });
    }
    let mut buffer = vec![0u8; buffer_size];
    let frame = reader.next_frame(&mut buffer).map_err(|_| invalid())?;
    if frame.width != width || frame.height != height {
        return Err(RunnerError::SelectedImageReverificationFailed {
            reason: "invalid_png",
        });
    }
    Ok(())
}

pub(crate) fn parse_png_dimensions(bytes: &[u8]) -> Option<(u32, u32)> {
    if bytes.len() < 24 || bytes[..8] != PNG_SIGNATURE {
        return None;
    }
    if u32::from_be_bytes([bytes[8], bytes[9], bytes[10], bytes[11]]) != 13
        || &bytes[12..16] != b"IHDR"
    {
        return None;
    }
    let width = u32::from_be_bytes([bytes[16], bytes[17], bytes[18], bytes[19]]);
    let height = u32::from_be_bytes([bytes[20], bytes[21], bytes[22], bytes[23]]);
    if width == 0 || height == 0 || width > MAX_IMAGE_DIMENSION || height > MAX_IMAGE_DIMENSION {
        return None;
    }
    Some((width, height))
}

pub(crate) fn valid_sha256(value: &str) -> bool {
    value.len() == 64
        && value
            .bytes()
            .all(|byte| byte.is_ascii_digit() || (b'a'..=b'f').contains(&byte))
}

fn valid_public_identifier(value: &str) -> bool {
    if value.is_empty() || value.len() > trace_analysis::MAX_IDENTIFIER_CHARS || !value.is_ascii() {
        return false;
    }
    let bytes = value.as_bytes();
    bytes[0].is_ascii_alphanumeric()
        && bytes
            .iter()
            .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'.' | b'_' | b'-'))
}

pub(crate) fn sha256_hex(bytes: &[u8]) -> String {
    let digest = Sha256::digest(bytes);
    let mut out = String::with_capacity(digest.len() * 2);
    for byte in digest {
        use std::fmt::Write as _;
        let _ = write!(out, "{byte:02x}");
    }
    out
}
