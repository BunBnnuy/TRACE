//! Decodificación acotada, ocultación opaca y recodificación determinista de PNG.

use std::fmt;
use std::io::Cursor;

use crate::digest::sha256_hex;
use crate::error::PrivacyError;
use crate::limits::{
    MAX_DECODED_BYTES, MAX_IMAGE_DIMENSION, MAX_OUTPUT_BYTES, MAX_PNG_BYTES, MAX_REGIONS,
};
use crate::rect::{validate_region_shape, validate_regions_in_image, PixelRect};

/// Color RGB de relleno opaco. El canal alfa siempre es opaco en la salida.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FillColor {
    /// Canal rojo.
    pub r: u8,
    /// Canal verde.
    pub g: u8,
    /// Canal azul.
    pub b: u8,
}

impl FillColor {
    /// Relleno negro opaco.
    pub const BLACK: Self = Self::new(0, 0, 0);

    /// Crea un color de relleno RGB; el alfa aplicado es siempre opaco.
    pub const fn new(r: u8, g: u8, b: u8) -> Self {
        Self { r, g, b }
    }
}

impl Default for FillColor {
    fn default() -> Self {
        Self::BLACK
    }
}

/// Opciones de ocultación.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct RedactionOptions {
    /// Color uniforme y opaco aplicado dentro de cada región.
    pub fill: FillColor,
}

impl RedactionOptions {
    /// Opciones por defecto: relleno negro opaco.
    pub const fn new() -> Self {
        Self {
            fill: FillColor::BLACK,
        }
    }

    /// Cambia el color de relleno.
    pub const fn with_fill(mut self, fill: FillColor) -> Self {
        self.fill = fill;
        self
    }
}

/// Tipo de color PNG lógico.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ColorKind {
    /// Escala de grises sin alfa.
    Grayscale,
    /// RGB sin alfa.
    Rgb,
    /// Imagen indexada por paleta.
    Indexed,
    /// Escala de grises con alfa.
    GrayscaleAlpha,
    /// RGBA con alfa.
    Rgba,
}

impl ColorKind {
    /// Nombre ASCII estable.
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Grayscale => "grayscale",
            Self::Rgb => "rgb",
            Self::Indexed => "indexed",
            Self::GrayscaleAlpha => "grayscale_alpha",
            Self::Rgba => "rgba",
        }
    }

    fn from_png(color_type: png::ColorType) -> Self {
        match color_type {
            png::ColorType::Grayscale => Self::Grayscale,
            png::ColorType::Rgb => Self::Rgb,
            png::ColorType::Indexed => Self::Indexed,
            png::ColorType::GrayscaleAlpha => Self::GrayscaleAlpha,
            png::ColorType::Rgba => Self::Rgba,
        }
    }
}

/// Resumen de las regiones aplicadas, sin contenido de imagen.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RedactionSummary {
    /// Regiones aplicadas en el mismo orden de la petición.
    pub regions: Vec<PixelRect>,
    /// Cantidad de píxeles distintos cubiertos por la unión de las regiones.
    pub covered_pixels: u64,
}

/// Informe de la operación: hashes, formato y resumen de regiones.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RedactionReport {
    /// SHA-256 en hexadecimal minúscula de los bytes PNG de origen.
    pub source_sha256: String,
    /// SHA-256 en hexadecimal minúscula de los bytes PNG de destino.
    pub output_sha256: String,
    /// Tamaño en bytes del PNG de origen.
    pub input_bytes: usize,
    /// Tamaño en bytes del PNG de destino.
    pub output_bytes: usize,
    /// Ancho de la imagen en píxeles.
    pub width: u32,
    /// Alto de la imagen en píxeles.
    pub height: u32,
    /// Tipo de color del PNG de origen.
    pub source_color: ColorKind,
    /// Profundidad de bits por muestra del PNG de origen.
    pub source_bit_depth: u8,
    /// Tipo de color del PNG de destino (`rgb` o `rgba`).
    pub output_color: ColorKind,
    /// Profundidad de bits por muestra del PNG de destino (8 o 16).
    pub output_bit_depth: u8,
    /// Color de relleno opaco aplicado.
    pub fill: FillColor,
    /// Resumen de regiones aplicadas y píxeles cubiertos.
    pub summary: RedactionSummary,
}

/// PNG redactado en memoria junto con su informe.
#[derive(Clone, PartialEq, Eq)]
pub struct RedactedPng {
    /// Bytes del PNG nuevo, sin metadatos ni chunks auxiliares.
    pub bytes: Vec<u8>,
    /// Informe con SHA-256 de origen y destino y resumen de regiones.
    pub report: RedactionReport,
}

impl fmt::Debug for RedactedPng {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("RedactedPng")
            .field("bytes_len", &self.bytes.len())
            .field("report", &self.report)
            .finish()
    }
}

/// Oculta las regiones indicadas en un PNG con relleno negro opaco uniforme.
///
/// No escribe en disco, no modifica los bytes de entrada y devuelve un PNG
/// nuevo y determinista. Los metadatos y chunks auxiliares se eliminan.
pub fn redact_png(input: &[u8], regions: &[PixelRect]) -> Result<RedactedPng, PrivacyError> {
    redact_png_with_options(input, regions, &RedactionOptions::default())
}

/// Oculta las regiones indicadas con el color de relleno dado.
pub fn redact_png_with_fill(
    input: &[u8],
    regions: &[PixelRect],
    fill: FillColor,
) -> Result<RedactedPng, PrivacyError> {
    redact_png_with_options(input, regions, &RedactionOptions::new().with_fill(fill))
}

/// Oculta las regiones indicadas en un PNG con las opciones dadas.
///
/// Valida tamaño de entrada, dimensiones, memoria decodificada, número de
/// regiones y límites de cada rectángulo. Cada región se rellena con un color
/// RGB uniforme y opaco (sin desenfoque ni pixelado reversible) y el resultado
/// se recodifica como PNG estático sin metadatos ni chunks auxiliares.
pub fn redact_png_with_options(
    input: &[u8],
    regions: &[PixelRect],
    options: &RedactionOptions,
) -> Result<RedactedPng, PrivacyError> {
    if input.len() > MAX_PNG_BYTES {
        return Err(PrivacyError::InputTooLarge { max: MAX_PNG_BYTES });
    }
    if regions.len() > MAX_REGIONS {
        return Err(PrivacyError::TooManyRegions { max: MAX_REGIONS });
    }
    for (index, rect) in regions.iter().enumerate() {
        validate_region_shape(*rect, index)?;
    }

    let source_sha256 = sha256_hex(input);
    precheck_ihdr(input)?;

    let mut decoder = png::Decoder::new_with_limits(
        Cursor::new(input),
        png::Limits {
            bytes: MAX_DECODED_BYTES,
        },
    );
    decoder.set_transformations(png::Transformations::EXPAND);
    decoder.set_ignore_text_chunk(true);
    decoder.set_ignore_iccp_chunk(true);
    let mut reader = decoder.read_info().map_err(map_decode_error)?;
    let (width, height, source_color, source_bit_depth) = {
        let info = reader.info();
        (
            info.width,
            info.height,
            ColorKind::from_png(info.color_type),
            info.bit_depth as u8,
        )
    };
    if width == 0 || height == 0 || width > MAX_IMAGE_DIMENSION || height > MAX_IMAGE_DIMENSION {
        return Err(PrivacyError::InvalidDimensions {
            max: MAX_IMAGE_DIMENSION,
        });
    }
    validate_regions_in_image(regions, width, height)?;

    let buffer_size = reader
        .output_buffer_size()
        .ok_or(PrivacyError::PngDecodeLimitExceeded {
            max: MAX_DECODED_BYTES,
        })?;
    if buffer_size > MAX_DECODED_BYTES {
        return Err(PrivacyError::PngDecodeLimitExceeded {
            max: MAX_DECODED_BYTES,
        });
    }
    let mut buffer = vec![0u8; buffer_size];
    let frame = reader.next_frame(&mut buffer).map_err(map_decode_error)?;
    if frame.width != width || frame.height != height {
        return Err(PrivacyError::InvalidPng);
    }
    let frame_len = frame.buffer_size();
    if frame_len > buffer.len() {
        return Err(PrivacyError::InvalidPng);
    }
    buffer.truncate(frame_len);
    reader.finish().map_err(map_decode_error)?;

    let mut image = normalize_frame(buffer, width, height, frame.color_type, frame.bit_depth)?;
    let covered_pixels = apply_regions(&mut image, regions, options.fill)?;
    let output = encode_png(&image)?;
    let output_sha256 = sha256_hex(&output);

    let output_color = ColorKind::from_png(image.color_type);
    let output_bit_depth = image.bit_depth as u8;
    let report = RedactionReport {
        source_sha256,
        output_sha256,
        input_bytes: input.len(),
        output_bytes: output.len(),
        width,
        height,
        source_color,
        source_bit_depth,
        output_color,
        output_bit_depth,
        fill: options.fill,
        summary: RedactionSummary {
            regions: regions.to_vec(),
            covered_pixels,
        },
    };

    Ok(RedactedPng {
        bytes: output,
        report,
    })
}

fn precheck_ihdr(input: &[u8]) -> Result<(), PrivacyError> {
    const SIGNATURE: [u8; 8] = [137, 80, 78, 71, 13, 10, 26, 10];
    if input.len() < 33 || input[..8] != SIGNATURE {
        return Err(PrivacyError::InvalidPng);
    }
    let length = u32::from_be_bytes([input[8], input[9], input[10], input[11]]);
    if length != 13 || &input[12..16] != b"IHDR" {
        return Err(PrivacyError::InvalidPng);
    }
    let width = u32::from_be_bytes([input[16], input[17], input[18], input[19]]);
    let height = u32::from_be_bytes([input[20], input[21], input[22], input[23]]);
    if width == 0 || height == 0 || width > MAX_IMAGE_DIMENSION || height > MAX_IMAGE_DIMENSION {
        return Err(PrivacyError::InvalidDimensions {
            max: MAX_IMAGE_DIMENSION,
        });
    }
    Ok(())
}

fn map_decode_error(error: png::DecodingError) -> PrivacyError {
    match error {
        png::DecodingError::LimitsExceeded => PrivacyError::PngDecodeLimitExceeded {
            max: MAX_DECODED_BYTES,
        },
        _ => PrivacyError::InvalidPng,
    }
}

fn map_encode_error(_error: png::EncodingError) -> PrivacyError {
    PrivacyError::EncodingFailed
}

struct ImageBuffer {
    data: Vec<u8>,
    width: usize,
    height: usize,
    color_type: png::ColorType,
    bit_depth: png::BitDepth,
    channels: usize,
    bytes_per_sample: usize,
}

impl ImageBuffer {
    fn bytes_per_pixel(&self) -> usize {
        self.channels * self.bytes_per_sample
    }
}

fn normalize_frame(
    raw: Vec<u8>,
    width: u32,
    height: u32,
    color_type: png::ColorType,
    bit_depth: png::BitDepth,
) -> Result<ImageBuffer, PrivacyError> {
    let pixels = (width as usize).checked_mul(height as usize).ok_or(
        PrivacyError::PngDecodeLimitExceeded {
            max: MAX_DECODED_BYTES,
        },
    )?;
    let bytes_per_sample = match bit_depth {
        png::BitDepth::Eight => 1usize,
        png::BitDepth::Sixteen => 2usize,
        _ => return Err(PrivacyError::InvalidPng),
    };
    let (output_color, source_channels, output_channels) = match color_type {
        png::ColorType::Grayscale => (png::ColorType::Rgb, 1usize, 3usize),
        png::ColorType::GrayscaleAlpha => (png::ColorType::Rgba, 2usize, 4usize),
        png::ColorType::Rgb => (png::ColorType::Rgb, 3usize, 3usize),
        png::ColorType::Rgba => (png::ColorType::Rgba, 4usize, 4usize),
        png::ColorType::Indexed => return Err(PrivacyError::InvalidPng),
    };
    let source_bpp = source_channels * bytes_per_sample;
    let expected_source_len =
        pixels
            .checked_mul(source_bpp)
            .ok_or(PrivacyError::PngDecodeLimitExceeded {
                max: MAX_DECODED_BYTES,
            })?;
    if raw.len() != expected_source_len {
        return Err(PrivacyError::InvalidPng);
    }
    let output_bpp = output_channels * bytes_per_sample;
    let expected_output_len =
        pixels
            .checked_mul(output_bpp)
            .ok_or(PrivacyError::PngDecodeLimitExceeded {
                max: MAX_DECODED_BYTES,
            })?;
    if expected_output_len > MAX_DECODED_BYTES {
        return Err(PrivacyError::PngDecodeLimitExceeded {
            max: MAX_DECODED_BYTES,
        });
    }

    let data = if source_channels == output_channels {
        raw
    } else {
        let mut expanded = vec![0u8; expected_output_len];
        match (color_type, bit_depth) {
            (png::ColorType::Grayscale, png::BitDepth::Eight) => {
                let (sources, _) = raw.as_chunks::<1>();
                let (targets, _) = expanded.as_chunks_mut::<3>();
                for (source, target) in sources.iter().zip(targets.iter_mut()) {
                    *target = [source[0]; 3];
                }
            }
            (png::ColorType::GrayscaleAlpha, png::BitDepth::Eight) => {
                let (sources, _) = raw.as_chunks::<2>();
                let (targets, _) = expanded.as_chunks_mut::<4>();
                for (source, target) in sources.iter().zip(targets.iter_mut()) {
                    *target = [source[0], source[0], source[0], source[1]];
                }
            }
            (png::ColorType::Grayscale, png::BitDepth::Sixteen) => {
                let (sources, _) = raw.as_chunks::<2>();
                let (targets, _) = expanded.as_chunks_mut::<6>();
                for (source, target) in sources.iter().zip(targets.iter_mut()) {
                    *target = [
                        source[0], source[1], source[0], source[1], source[0], source[1],
                    ];
                }
            }
            (png::ColorType::GrayscaleAlpha, png::BitDepth::Sixteen) => {
                let (sources, _) = raw.as_chunks::<4>();
                let (targets, _) = expanded.as_chunks_mut::<8>();
                for (source, target) in sources.iter().zip(targets.iter_mut()) {
                    *target = [
                        source[0], source[1], source[0], source[1], source[0], source[1],
                        source[2], source[3],
                    ];
                }
            }
            _ => return Err(PrivacyError::InvalidPng),
        }
        expanded
    };

    Ok(ImageBuffer {
        data,
        width: width as usize,
        height: height as usize,
        color_type: output_color,
        bit_depth,
        channels: output_channels,
        bytes_per_sample,
    })
}

fn fill_pattern(image: &ImageBuffer, fill: FillColor) -> Vec<u8> {
    let mut pattern = Vec::with_capacity(image.bytes_per_pixel());
    if image.bit_depth == png::BitDepth::Eight {
        match image.color_type {
            png::ColorType::Rgb => pattern.extend_from_slice(&[fill.r, fill.g, fill.b]),
            png::ColorType::Rgba => {
                pattern.extend_from_slice(&[fill.r, fill.g, fill.b, u8::MAX]);
            }
            _ => {}
        }
    } else if image.bit_depth == png::BitDepth::Sixteen {
        match image.color_type {
            png::ColorType::Rgb => {
                pattern.extend_from_slice(&[fill.r, fill.r, fill.g, fill.g, fill.b, fill.b]);
            }
            png::ColorType::Rgba => {
                pattern.extend_from_slice(&[
                    fill.r,
                    fill.r,
                    fill.g,
                    fill.g,
                    fill.b,
                    fill.b,
                    u8::MAX,
                    u8::MAX,
                ]);
            }
            _ => {}
        }
    }
    pattern
}

fn apply_regions(
    image: &mut ImageBuffer,
    regions: &[PixelRect],
    fill: FillColor,
) -> Result<u64, PrivacyError> {
    if regions.is_empty() {
        return Ok(0);
    }
    let pattern = fill_pattern(image, fill);
    let bpp = image.bytes_per_pixel();
    if pattern.len() != bpp {
        return Err(PrivacyError::EncodingFailed);
    }

    let mut y_boundaries = Vec::with_capacity(regions.len() * 2);
    for rect in regions {
        let bottom = rect
            .bottom()
            .ok_or(PrivacyError::RegionOverflow { index: 0 })?;
        y_boundaries.push(rect.y);
        y_boundaries.push(bottom);
    }
    y_boundaries.sort_unstable();
    y_boundaries.dedup();

    let mut intervals: Vec<(u32, u32)> = Vec::with_capacity(regions.len());
    let mut merged: Vec<(u32, u32)> = Vec::with_capacity(regions.len());
    let mut covered_pixels = 0u64;

    for band in y_boundaries.windows(2) {
        let y_start = band[0];
        let y_end = band[1];
        if y_start >= y_end {
            continue;
        }
        if y_end as usize > image.height {
            return Err(PrivacyError::EncodingFailed);
        }
        intervals.clear();
        for rect in regions {
            let bottom = rect.y + rect.height;
            if rect.y <= y_start && bottom >= y_end {
                let right = rect.x + rect.width;
                intervals.push((rect.x, right));
            }
        }
        if intervals.is_empty() {
            continue;
        }
        intervals.sort_unstable();
        merged.clear();
        for (start, end) in intervals.iter().copied() {
            if let Some(last) = merged.last_mut() {
                if start <= last.1 {
                    if end > last.1 {
                        last.1 = end;
                    }
                    continue;
                }
            }
            merged.push((start, end));
        }

        for (x_start, x_end) in merged.iter().copied() {
            let span_pixels = (x_end - x_start) as usize;
            covered_pixels = covered_pixels
                .checked_add(u64::from(y_end - y_start) * span_pixels as u64)
                .ok_or(PrivacyError::EncodingFailed)?;
            for y in y_start..y_end {
                let row_start = (y as usize * image.width + x_start as usize) * bpp;
                let row_len = span_pixels * bpp;
                let row_end = row_start
                    .checked_add(row_len)
                    .ok_or(PrivacyError::EncodingFailed)?;
                let span = image
                    .data
                    .get_mut(row_start..row_end)
                    .ok_or(PrivacyError::EncodingFailed)?;
                for pixel in span.chunks_exact_mut(bpp) {
                    pixel.copy_from_slice(&pattern);
                }
            }
        }
    }
    Ok(covered_pixels)
}

fn encode_png(image: &ImageBuffer) -> Result<Vec<u8>, PrivacyError> {
    let mut output = Vec::new();
    {
        let mut encoder = png::Encoder::new(&mut output, image.width as u32, image.height as u32);
        encoder.set_color(image.color_type);
        encoder.set_depth(image.bit_depth);
        encoder.set_compression(png::Compression::Balanced);
        encoder.set_filter(png::Filter::Adaptive);
        let mut writer = encoder.write_header().map_err(map_encode_error)?;
        writer
            .write_image_data(&image.data)
            .map_err(map_encode_error)?;
        writer.finish().map_err(map_encode_error)?;
    }
    if output.len() > MAX_OUTPUT_BYTES {
        return Err(PrivacyError::OutputTooLarge {
            max: MAX_OUTPUT_BYTES,
        });
    }
    Ok(output)
}
