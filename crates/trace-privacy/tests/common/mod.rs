#![allow(dead_code)]

use std::io::Cursor;

use sha2::{Digest, Sha256};

pub struct DecodedPng {
    pub width: u32,
    pub height: u32,
    pub color_type: png::ColorType,
    pub bit_depth: png::BitDepth,
    pub data: Vec<u8>,
}

pub struct PngSpec<'a> {
    pub width: u32,
    pub height: u32,
    pub color: png::ColorType,
    pub depth: png::BitDepth,
    pub data: &'a [u8],
    pub palette: Option<&'a [u8]>,
    pub trns: Option<&'a [u8]>,
    pub with_metadata: bool,
}

pub fn encode_png(
    width: u32,
    height: u32,
    color: png::ColorType,
    depth: png::BitDepth,
    data: &[u8],
    palette: Option<&[u8]>,
    trns: Option<&[u8]>,
) -> Vec<u8> {
    encode_png_options(&PngSpec {
        width,
        height,
        color,
        depth,
        data,
        palette,
        trns,
        with_metadata: false,
    })
}

pub fn encode_png_with_metadata(
    width: u32,
    height: u32,
    color: png::ColorType,
    depth: png::BitDepth,
    data: &[u8],
) -> Vec<u8> {
    encode_png_options(&PngSpec {
        width,
        height,
        color,
        depth,
        data,
        palette: None,
        trns: None,
        with_metadata: true,
    })
}

fn encode_png_options(spec: &PngSpec<'_>) -> Vec<u8> {
    let mut bytes = Vec::new();
    {
        let mut encoder = png::Encoder::new(&mut bytes, spec.width, spec.height);
        encoder.set_color(spec.color);
        encoder.set_depth(spec.depth);
        encoder.set_compression(png::Compression::Balanced);
        encoder.set_filter(png::Filter::NoFilter);
        if let Some(palette) = spec.palette {
            encoder.set_palette(palette.to_vec());
        }
        if let Some(trns) = spec.trns {
            encoder.set_trns(trns.to_vec());
        }
        if spec.with_metadata {
            encoder.set_source_gamma(png::ScaledFloat::from_scaled(45455));
            encoder.set_pixel_dims(Some(png::PixelDimensions {
                xppu: 2835,
                yppu: 2835,
                unit: png::Unit::Meter,
            }));
            encoder
                .add_text_chunk("Comment".to_owned(), "metadato-sintetico".to_owned())
                .expect("tEXt sintético");
            encoder
                .add_text_chunk("Software".to_owned(), "trace-privacy-test".to_owned())
                .expect("tEXt sintético");
        }
        let mut writer = encoder.write_header().expect("cabecera PNG sintética");
        writer
            .write_image_data(spec.data)
            .expect("píxeles PNG sintéticos");
        writer.finish().expect("fin PNG sintético");
    }
    if spec.with_metadata {
        insert_chunk_after_ihdr(&bytes, *b"prVt", b"datos-sinteticos")
    } else {
        bytes
    }
}

pub fn crc32(data: &[u8]) -> u32 {
    let mut crc = 0xFFFF_FFFFu32;
    for &byte in data {
        crc ^= u32::from(byte);
        for _ in 0..8 {
            let mask = (crc & 1).wrapping_neg();
            crc = (crc >> 1) ^ (0xEDB8_8320 & mask);
        }
    }
    !crc
}

pub fn insert_chunk_after_ihdr(png_bytes: &[u8], kind: [u8; 4], data: &[u8]) -> Vec<u8> {
    assert!(png_bytes.len() >= 33);
    let mut chunk = Vec::with_capacity(12 + data.len());
    chunk.extend_from_slice(&(data.len() as u32).to_be_bytes());
    chunk.extend_from_slice(&kind);
    chunk.extend_from_slice(data);
    let mut crc_input = Vec::with_capacity(4 + data.len());
    crc_input.extend_from_slice(&kind);
    crc_input.extend_from_slice(data);
    chunk.extend_from_slice(&crc32(&crc_input).to_be_bytes());
    let mut output = Vec::with_capacity(png_bytes.len() + chunk.len());
    output.extend_from_slice(&png_bytes[..33]);
    output.extend_from_slice(&chunk);
    output.extend_from_slice(&png_bytes[33..]);
    output
}

pub fn rewrite_ihdr(png_bytes: &[u8], width: u32, height: u32) -> Vec<u8> {
    let mut output = png_bytes.to_vec();
    assert!(output.len() >= 33);
    output[16..20].copy_from_slice(&width.to_be_bytes());
    output[20..24].copy_from_slice(&height.to_be_bytes());
    let crc = crc32(&output[12..29]);
    output[29..33].copy_from_slice(&crc.to_be_bytes());
    output
}

pub fn chunk_list(png_bytes: &[u8]) -> Vec<([u8; 4], Vec<u8>)> {
    let mut chunks = Vec::new();
    let mut offset = 8usize;
    while offset + 12 <= png_bytes.len() {
        let length = u32::from_be_bytes([
            png_bytes[offset],
            png_bytes[offset + 1],
            png_bytes[offset + 2],
            png_bytes[offset + 3],
        ]) as usize;
        let mut kind = [0u8; 4];
        kind.copy_from_slice(&png_bytes[offset + 4..offset + 8]);
        let data_start = offset + 8;
        let data_end = data_start + length;
        let crc_end = data_end + 4;
        assert!(crc_end <= png_bytes.len(), "chunk truncado");
        chunks.push((kind, png_bytes[data_start..data_end].to_vec()));
        offset = crc_end;
        if &kind == b"IEND" {
            break;
        }
    }
    chunks
}

pub fn chunk_types(png_bytes: &[u8]) -> Vec<[u8; 4]> {
    chunk_list(png_bytes)
        .into_iter()
        .map(|(kind, _)| kind)
        .collect()
}

pub fn assert_no_auxiliary_chunks(png_bytes: &[u8]) {
    let types = chunk_types(png_bytes);
    assert_eq!(types.first(), Some(b"IHDR"));
    assert_eq!(types.last(), Some(b"IEND"));
    assert!(types.iter().any(|kind| kind == b"IDAT"));
    for kind in types {
        assert!(
            &kind == b"IHDR" || &kind == b"IDAT" || &kind == b"IEND",
            "chunk auxiliar inesperado: {:?}",
            String::from_utf8_lossy(&kind)
        );
    }
}

pub fn decode_with(png_bytes: &[u8], transform: png::Transformations) -> DecodedPng {
    let mut decoder = png::Decoder::new(Cursor::new(png_bytes));
    decoder.set_transformations(transform);
    let mut reader = decoder.read_info().expect("PNG de prueba válido");
    let (width, height) = {
        let info = reader.info();
        (info.width, info.height)
    };
    let mut buffer = vec![0u8; reader.output_buffer_size().expect("tamaño de salida")];
    let frame = reader.next_frame(&mut buffer).expect("decodificar PNG");
    buffer.truncate(frame.buffer_size());
    DecodedPng {
        width,
        height,
        color_type: frame.color_type,
        bit_depth: frame.bit_depth,
        data: buffer,
    }
}

pub fn decode_raw(png_bytes: &[u8]) -> DecodedPng {
    decode_with(png_bytes, png::Transformations::EXPAND)
}

pub fn decode_rgba8(png_bytes: &[u8]) -> DecodedPng {
    let decoded = decode_with(
        png_bytes,
        png::Transformations::EXPAND | png::Transformations::ALPHA,
    );
    assert_eq!(decoded.bit_depth, png::BitDepth::Eight);
    let data = match decoded.color_type {
        png::ColorType::Rgba => decoded.data,
        png::ColorType::Rgb => {
            let (pixels, _) = decoded.data.as_chunks::<3>();
            pixels
                .iter()
                .flat_map(|pixel| [pixel[0], pixel[1], pixel[2], 255])
                .collect()
        }
        png::ColorType::GrayscaleAlpha => {
            let (pixels, _) = decoded.data.as_chunks::<2>();
            pixels
                .iter()
                .flat_map(|pixel| [pixel[0], pixel[0], pixel[0], pixel[1]])
                .collect()
        }
        png::ColorType::Grayscale => decoded
            .data
            .iter()
            .flat_map(|&gray| [gray, gray, gray, 255])
            .collect(),
        png::ColorType::Indexed => panic!("la transformación debe expandir la paleta"),
    };
    DecodedPng {
        color_type: png::ColorType::Rgba,
        data,
        ..decoded
    }
}

pub fn rgba8_gradient(width: u32, height: u32) -> Vec<u8> {
    let mut data = Vec::with_capacity((width * height * 4) as usize);
    for y in 0..height {
        for x in 0..width {
            let r = ((x * 17 + y * 5) % 251) as u8;
            let g = ((x * 3 + y * 19 + 7) % 251) as u8;
            let b = ((x * 11 + y * 13 + 41) % 251) as u8;
            let a = (if (x + y) % 3 == 0 {
                0
            } else {
                80 + (x * 7 + y) % 171
            }) as u8;
            data.extend_from_slice(&[r, g, b, a]);
        }
    }
    data
}

pub fn rgb8_gradient(width: u32, height: u32) -> Vec<u8> {
    let mut data = Vec::with_capacity((width * height * 3) as usize);
    for y in 0..height {
        for x in 0..width {
            let r = ((x * 17 + y * 5) % 251) as u8;
            let g = ((x * 3 + y * 19 + 7) % 251) as u8;
            let b = ((x * 11 + y * 13 + 41) % 251) as u8;
            data.extend_from_slice(&[r, g, b]);
        }
    }
    data
}

pub fn sha256_hex(bytes: &[u8]) -> String {
    let digest = Sha256::digest(bytes);
    let mut output = String::with_capacity(digest.len() * 2);
    for byte in digest {
        use std::fmt::Write as _;
        let _ = write!(output, "{byte:02x}");
    }
    output
}

pub fn rgba_at(pixels: &[u8], width: u32, x: u32, y: u32) -> [u8; 4] {
    let index = ((y * width + x) * 4) as usize;
    [
        pixels[index],
        pixels[index + 1],
        pixels[index + 2],
        pixels[index + 3],
    ]
}
