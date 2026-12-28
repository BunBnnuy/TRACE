mod common;

use common::{
    assert_no_auxiliary_chunks, chunk_list, chunk_types, crc32, decode_raw, decode_rgba8,
    encode_png, encode_png_with_metadata, insert_chunk_after_ihdr, rewrite_ihdr, rgb8_gradient,
    rgba8_gradient, rgba_at, sha256_hex,
};
use trace_privacy::{
    normalized_rect_to_pixels, normalized_target_rect_to_pixels, redact_png, redact_png_with_fill,
    redact_png_with_options, FillColor, NormalizedRect, PixelRect, PrivacyError, RedactionOptions,
    MAX_DECODED_BYTES, MAX_IMAGE_DIMENSION, MAX_PNG_BYTES, MAX_REGIONS,
};

fn rgba8_png(width: u32, height: u32) -> (Vec<u8>, Vec<u8>) {
    let pixels = rgba8_gradient(width, height);
    let png = encode_png(
        width,
        height,
        png::ColorType::Rgba,
        png::BitDepth::Eight,
        &pixels,
        None,
        None,
    );
    (png, pixels)
}

#[test]
fn covers_inside_with_opaque_fill_and_preserves_outside() {
    let width = 12;
    let height = 10;
    let (png, original) = rgba8_png(width, height);
    let region = PixelRect::new(2, 3, 5, 4);
    let fill = FillColor::new(10, 20, 30);
    let input_copy = png.clone();

    let result = redact_png_with_fill(&png, &[region], fill).expect("redacción válida");
    let decoded = decode_rgba8(&result.bytes);

    assert_eq!((decoded.width, decoded.height), (width, height));
    assert_eq!(decoded.data.len(), original.len());
    for y in 0..height {
        for x in 0..width {
            let inside = x >= region.x
                && x < region.x + region.width
                && y >= region.y
                && y < region.y + region.height;
            let expected = if inside {
                [fill.r, fill.g, fill.b, 255]
            } else {
                rgba_at(&original, width, x, y)
            };
            assert_eq!(
                rgba_at(&decoded.data, width, x, y),
                expected,
                "píxel ({x},{y})"
            );
        }
    }

    assert_eq!(png, input_copy, "la entrada no debe modificarse");
    assert_eq!(result.report.width, width);
    assert_eq!(result.report.height, height);
    assert_eq!(result.report.source_sha256, sha256_hex(&png));
    assert_eq!(result.report.output_sha256, sha256_hex(&result.bytes));
    assert_eq!(result.report.source_sha256.len(), 64);
    assert_eq!(result.report.output_sha256.len(), 64);
    assert_eq!(result.report.input_bytes, png.len());
    assert_eq!(result.report.output_bytes, result.bytes.len());
    assert_eq!(result.report.fill, fill);
    assert_eq!(result.report.summary.regions, vec![region]);
    assert_eq!(result.report.summary.covered_pixels, 20);
    assert_eq!(result.report.source_color.as_str(), "rgba");
    assert_eq!(result.report.output_color.as_str(), "rgba");
    assert_eq!(result.report.source_bit_depth, 8);
    assert_eq!(result.report.output_bit_depth, 8);
    assert_no_auxiliary_chunks(&result.bytes);
}

#[test]
fn default_fill_is_opaque_black() {
    let (png, original) = rgba8_png(5, 4);
    let result = redact_png(&png, &[PixelRect::new(1, 1, 2, 2)]).expect("redacción por defecto");
    let decoded = decode_rgba8(&result.bytes);
    assert_eq!(result.report.fill, FillColor::BLACK);
    for y in 0..4 {
        for x in 0..5 {
            let inside = (1..3).contains(&x) && (1..3).contains(&y);
            let expected = if inside {
                [0, 0, 0, 255]
            } else {
                rgba_at(&original, 5, x, y)
            };
            assert_eq!(rgba_at(&decoded.data, 5, x, y), expected);
        }
    }
}

#[test]
fn overlapping_regions_cover_union_and_report_exact_area() {
    let width = 10;
    let height = 8;
    let (png, original) = rgba8_png(width, height);
    let regions = [
        PixelRect::new(1, 1, 4, 3),
        PixelRect::new(3, 2, 3, 4),
        PixelRect::new(0, 0, 1, 1),
    ];
    let fill = FillColor::new(200, 100, 50);
    let result = redact_png_with_fill(&png, &regions, fill).expect("solapes válidos");
    let decoded = decode_rgba8(&result.bytes);

    let mut covered = 0u64;
    for y in 0..height {
        for x in 0..width {
            let inside = regions
                .iter()
                .any(|r| x >= r.x && x < r.x + r.width && y >= r.y && y < r.y + r.height);
            let expected = if inside {
                covered += 1;
                [fill.r, fill.g, fill.b, 255]
            } else {
                rgba_at(&original, width, x, y)
            };
            assert_eq!(rgba_at(&decoded.data, width, x, y), expected);
        }
    }
    assert_eq!(result.report.summary.covered_pixels, covered);
    assert_eq!(result.report.summary.regions, regions.to_vec());
}

#[test]
fn edge_regions_and_full_image_are_applied_exactly() {
    let width = 6;
    let height = 5;
    let (png, original) = rgba8_png(width, height);
    let fill = FillColor::new(255, 0, 128);
    let regions = [
        PixelRect::new(0, 0, 1, 1),
        PixelRect::new(width - 1, height - 1, 1, 1),
        PixelRect::new(width - 2, 0, 2, 1),
        PixelRect::new(0, height - 1, 1, 1),
    ];
    let result = redact_png_with_fill(&png, &regions, fill).expect("bordes válidos");
    let decoded = decode_rgba8(&result.bytes);
    for y in 0..height {
        for x in 0..width {
            let inside = regions
                .iter()
                .any(|r| x >= r.x && x < r.x + r.width && y >= r.y && y < r.y + r.height);
            let expected = if inside {
                [fill.r, fill.g, fill.b, 255]
            } else {
                rgba_at(&original, width, x, y)
            };
            assert_eq!(rgba_at(&decoded.data, width, x, y), expected);
        }
    }

    let whole = PixelRect::new(0, 0, width, height);
    let result = redact_png_with_fill(&png, &[whole], fill).expect("imagen completa");
    let decoded = decode_rgba8(&result.bytes);
    let (pixels, _) = decoded.data.as_chunks::<4>();
    assert!(pixels
        .iter()
        .all(|pixel| *pixel == [fill.r, fill.g, fill.b, 255]));
    assert_eq!(
        result.report.summary.covered_pixels,
        u64::from(width) * u64::from(height)
    );
}

#[test]
fn common_color_formats_preserve_outside_and_redact_inside() {
    // RGB8
    let (w, h) = (7, 5);
    let rgb = rgb8_gradient(w, h);
    let png = encode_png(
        w,
        h,
        png::ColorType::Rgb,
        png::BitDepth::Eight,
        &rgb,
        None,
        None,
    );
    let fill = FillColor::new(9, 8, 7);
    let region = PixelRect::new(2, 1, 3, 2);
    let result = redact_png_with_fill(&png, &[region], fill).expect("RGB8");
    assert_eq!(result.report.output_color.as_str(), "rgb");
    let decoded = decode_rgba8(&result.bytes);
    for y in 0..h {
        for x in 0..w {
            let inside = x >= region.x
                && x < region.x + region.width
                && y >= region.y
                && y < region.y + region.height;
            let index = ((y * w + x) * 3) as usize;
            let original = [rgb[index], rgb[index + 1], rgb[index + 2], 255];
            let expected = if inside {
                [fill.r, fill.g, fill.b, 255]
            } else {
                original
            };
            assert_eq!(rgba_at(&decoded.data, w, x, y), expected);
        }
    }

    // Grayscale8
    let mut gray = Vec::new();
    for y in 0..h {
        for x in 0..w {
            gray.push((x * 17 + y * 29 + 3) as u8);
        }
    }
    let png = encode_png(
        w,
        h,
        png::ColorType::Grayscale,
        png::BitDepth::Eight,
        &gray,
        None,
        None,
    );
    let result = redact_png_with_fill(&png, &[region], fill).expect("Grayscale8");
    assert_eq!(result.report.source_color.as_str(), "grayscale");
    assert_eq!(result.report.output_color.as_str(), "rgb");
    let decoded = decode_rgba8(&result.bytes);
    for y in 0..h {
        for x in 0..w {
            let inside = x >= region.x
                && x < region.x + region.width
                && y >= region.y
                && y < region.y + region.height;
            let gray_value = gray[(y * w + x) as usize];
            let expected = if inside {
                [fill.r, fill.g, fill.b, 255]
            } else {
                [gray_value, gray_value, gray_value, 255]
            };
            assert_eq!(rgba_at(&decoded.data, w, x, y), expected);
        }
    }

    // GrayscaleAlpha8
    let mut gray_alpha = Vec::new();
    for y in 0..h {
        for x in 0..w {
            gray_alpha.push((x * 11 + y * 13) as u8);
            gray_alpha.push((x * 7 + y * 3 + 40) as u8);
        }
    }
    let png = encode_png(
        w,
        h,
        png::ColorType::GrayscaleAlpha,
        png::BitDepth::Eight,
        &gray_alpha,
        None,
        None,
    );
    let result = redact_png_with_fill(&png, &[region], fill).expect("GrayscaleAlpha8");
    assert_eq!(result.report.source_color.as_str(), "grayscale_alpha");
    assert_eq!(result.report.output_color.as_str(), "rgba");
    let decoded = decode_rgba8(&result.bytes);
    for y in 0..h {
        for x in 0..w {
            let inside = x >= region.x
                && x < region.x + region.width
                && y >= region.y
                && y < region.y + region.height;
            let index = ((y * w + x) * 2) as usize;
            let g = gray_alpha[index];
            let a = gray_alpha[index + 1];
            let expected = if inside {
                [fill.r, fill.g, fill.b, 255]
            } else {
                [g, g, g, a]
            };
            assert_eq!(rgba_at(&decoded.data, w, x, y), expected);
        }
    }

    // Grayscale1
    let (w1, h1) = (9, 3);
    let mut packed = vec![0u8; 6];
    for y in 0..h1 {
        for x in 0..w1 {
            if (x + y) % 2 == 1 {
                packed[y as usize * 2 + (x / 8) as usize] |= 1 << (7 - (x % 8));
            }
        }
    }
    let png = encode_png(
        w1,
        h1,
        png::ColorType::Grayscale,
        png::BitDepth::One,
        &packed,
        None,
        None,
    );
    let result =
        redact_png_with_fill(&png, &[PixelRect::new(1, 1, 3, 1)], fill).expect("Grayscale1");
    let decoded = decode_rgba8(&result.bytes);
    let bit_at = |x: u32, y: u32| -> u8 {
        let row_bytes = (w1 as usize).div_ceil(8);
        let byte = packed[y as usize * row_bytes + (x as usize) / 8];
        let shift = 7 - (x % 8);
        if (byte >> shift) & 1 == 1 {
            255
        } else {
            0
        }
    };
    for y in 0..h1 {
        for x in 0..w1 {
            let inside = y == 1 && (1..4).contains(&x);
            let expected = if inside {
                [fill.r, fill.g, fill.b, 255]
            } else {
                let value = bit_at(x, y);
                [value, value, value, 255]
            };
            assert_eq!(rgba_at(&decoded.data, w1, x, y), expected);
        }
    }

    // Indexed8 con paleta y tRNS
    let palette = vec![
        255, 0, 0, // 0 rojo opaco
        0, 255, 0, // 1 verde opaco
        0, 0, 255, // 2 azul transparente
        255, 255, 0, // 3 amarillo semitransparente
    ];
    let trns = vec![255, 255, 0, 128];
    let mut indices = Vec::new();
    for y in 0..h {
        for x in 0..w {
            indices.push(((x + y) % 4) as u8);
        }
    }
    let png = encode_png(
        w,
        h,
        png::ColorType::Indexed,
        png::BitDepth::Eight,
        &indices,
        Some(&palette),
        Some(&trns),
    );
    let result = redact_png_with_fill(&png, &[region], fill).expect("Indexed8");
    assert_eq!(result.report.source_color.as_str(), "indexed");
    assert_eq!(result.report.output_color.as_str(), "rgba");
    let decoded = decode_rgba8(&result.bytes);
    for y in 0..h {
        for x in 0..w {
            let inside = x >= region.x
                && x < region.x + region.width
                && y >= region.y
                && y < region.y + region.height;
            let index = indices[(y * w + x) as usize] as usize;
            let expected = if inside {
                [fill.r, fill.g, fill.b, 255]
            } else {
                [
                    palette[index * 3],
                    palette[index * 3 + 1],
                    palette[index * 3 + 2],
                    trns[index],
                ]
            };
            assert_eq!(rgba_at(&decoded.data, w, x, y), expected);
        }
    }
}

#[test]
fn sixteen_bit_formats_keep_precision_outside_and_fill_opaque() {
    let (w, h) = (5, 4);
    let region = PixelRect::new(1, 1, 2, 2);
    let fill = FillColor::new(0x12, 0x34, 0xAB);

    // RGBA16
    let mut rgba16 = Vec::with_capacity((w * h * 8) as usize);
    for y in 0..h {
        for x in 0..w {
            let base = (x * 1000 + y * 3000) as u16;
            rgba16.extend_from_slice(&(base + 1).to_be_bytes());
            rgba16.extend_from_slice(&(base + 2).to_be_bytes());
            rgba16.extend_from_slice(&(base + 3).to_be_bytes());
            rgba16.extend_from_slice(&(base + 4).to_be_bytes());
        }
    }
    let png = encode_png(
        w,
        h,
        png::ColorType::Rgba,
        png::BitDepth::Sixteen,
        &rgba16,
        None,
        None,
    );
    let result = redact_png_with_fill(&png, &[region], fill).expect("RGBA16");
    assert_eq!(result.report.output_bit_depth, 16);
    assert_eq!(result.report.output_color.as_str(), "rgba");
    let decoded = decode_raw(&result.bytes);
    assert_eq!(decoded.color_type, png::ColorType::Rgba);
    assert_eq!(decoded.bit_depth, png::BitDepth::Sixteen);
    let fill_row = [fill.r, fill.r, fill.g, fill.g, fill.b, fill.b, 0xFF, 0xFF];
    for y in 0..h {
        for x in 0..w {
            let index = ((y * w + x) * 8) as usize;
            let inside = x >= region.x
                && x < region.x + region.width
                && y >= region.y
                && y < region.y + region.height;
            let actual = &decoded.data[index..index + 8];
            if inside {
                assert_eq!(actual, fill_row);
            } else {
                assert_eq!(actual, &rgba16[index..index + 8]);
            }
        }
    }

    // RGB16
    let mut rgb16 = Vec::new();
    let (rgba16_pixels, _) = rgba16.as_chunks::<8>();
    for pixel in rgba16_pixels {
        rgb16.extend_from_slice(&pixel[..6]);
    }
    let png = encode_png(
        w,
        h,
        png::ColorType::Rgb,
        png::BitDepth::Sixteen,
        &rgb16,
        None,
        None,
    );
    let result = redact_png_with_fill(&png, &[region], fill).expect("RGB16");
    let decoded = decode_raw(&result.bytes);
    assert_eq!(decoded.color_type, png::ColorType::Rgb);
    assert_eq!(decoded.bit_depth, png::BitDepth::Sixteen);
    let fill_row = [fill.r, fill.r, fill.g, fill.g, fill.b, fill.b];
    for y in 0..h {
        for x in 0..w {
            let index = ((y * w + x) * 6) as usize;
            let inside = x >= region.x
                && x < region.x + region.width
                && y >= region.y
                && y < region.y + region.height;
            let actual = &decoded.data[index..index + 6];
            if inside {
                assert_eq!(actual, fill_row);
            } else {
                assert_eq!(actual, &rgb16[index..index + 6]);
            }
        }
    }
}

#[test]
fn indexed_opaque_and_grayscale_sixteen_bit_are_supported() {
    let (w, h) = (4, 3);
    let palette = vec![10, 20, 30, 40, 50, 60];
    let indices = [0u8, 1, 0, 1, 1, 0, 1, 0, 0, 0, 1, 1];
    let png = encode_png(
        w,
        h,
        png::ColorType::Indexed,
        png::BitDepth::Eight,
        &indices,
        Some(&palette),
        None,
    );
    let fill = FillColor::new(1, 2, 3);
    let region = PixelRect::new(1, 1, 2, 1);
    let result = redact_png_with_fill(&png, &[region], fill).expect("paleta opaca");
    assert_eq!(result.report.output_color.as_str(), "rgb");
    let decoded = decode_rgba8(&result.bytes);
    for y in 0..h {
        for x in 0..w {
            let inside = y == 1 && (1..3).contains(&x);
            let index = indices[(y * w + x) as usize] as usize;
            let expected = if inside {
                [fill.r, fill.g, fill.b, 255]
            } else {
                [
                    palette[index * 3],
                    palette[index * 3 + 1],
                    palette[index * 3 + 2],
                    255,
                ]
            };
            assert_eq!(rgba_at(&decoded.data, w, x, y), expected);
        }
    }

    // Grayscale16 se expande a RGB16 manteniendo las muestras.
    let mut gray16 = Vec::new();
    for y in 0..h {
        for x in 0..w {
            gray16.extend_from_slice(&((x * 5000 + y * 1000 + 7) as u16).to_be_bytes());
        }
    }
    let png = encode_png(
        w,
        h,
        png::ColorType::Grayscale,
        png::BitDepth::Sixteen,
        &gray16,
        None,
        None,
    );
    let result = redact_png_with_fill(&png, &[region], fill).expect("gris 16");
    assert_eq!(result.report.output_color.as_str(), "rgb");
    assert_eq!(result.report.output_bit_depth, 16);
    let decoded = decode_raw(&result.bytes);
    assert_eq!(decoded.color_type, png::ColorType::Rgb);
    assert_eq!(decoded.bit_depth, png::BitDepth::Sixteen);
    let fill_row = [fill.r, fill.r, fill.g, fill.g, fill.b, fill.b];
    for y in 0..h {
        for x in 0..w {
            let inside = y == 1 && (1..3).contains(&x);
            let source_index = ((y * w + x) * 2) as usize;
            let output_index = ((y * w + x) * 6) as usize;
            let actual = &decoded.data[output_index..output_index + 6];
            if inside {
                assert_eq!(actual, fill_row);
            } else {
                let g = &gray16[source_index..source_index + 2];
                assert_eq!(actual, [g[0], g[1], g[0], g[1], g[0], g[1]]);
            }
        }
    }
}

#[test]
fn corrupt_pngs_are_rejected_with_stable_code() {
    let (valid, _) = rgba8_png(8, 8);

    let mut corrupted = valid.clone();
    let chunks = chunk_list(&valid);
    let idat_start = {
        let mut offset = 8usize;
        let mut found = None;
        for (kind, data) in &chunks {
            if kind == b"IDAT" {
                found = Some(offset + 8 + data.len() / 2);
                break;
            }
            offset += 12 + data.len();
        }
        found.expect("IDAT")
    };
    corrupted[idat_start] ^= 0xFF;

    let mut bad_signature = valid.clone();
    bad_signature[0] ^= 0xFF;

    let truncated = valid[..valid.len() - 12].to_vec();

    let cases: Vec<Vec<u8>> = vec![
        Vec::new(),
        b"no es un png".to_vec(),
        valid[..20].to_vec(),
        truncated,
        corrupted,
        bad_signature,
    ];
    for (index, png) in cases.iter().enumerate() {
        let error = redact_png(png, &[]).expect_err("PNG corrupto rechazado");
        assert_eq!(error.code(), "invalid_png", "caso {index}");
        assert_eq!(error, PrivacyError::InvalidPng);
        assert!(error.to_string().contains("PNG"));
    }
}

#[test]
fn rectangle_validation_rejects_empty_overflow_and_out_of_bounds() {
    let (png, _) = rgba8_png(8, 6);
    let valid = PixelRect::new(0, 0, 1, 1);

    let error = redact_png(&png, &[valid, PixelRect::new(0, 0, 0, 1)]).unwrap_err();
    assert_eq!(error, PrivacyError::EmptyRegion { index: 1 });
    assert_eq!(error.code(), "empty_region");

    let error = redact_png(&png, &[PixelRect::new(0, 0, 1, 0)]).unwrap_err();
    assert_eq!(error, PrivacyError::EmptyRegion { index: 0 });
    assert_eq!(error.code(), "empty_region");

    let error = redact_png(&png, &[PixelRect::new(u32::MAX, 0, 2, 1)]).unwrap_err();
    assert_eq!(error, PrivacyError::RegionOverflow { index: 0 });
    assert_eq!(error.code(), "region_overflow");

    let error = redact_png(&png, &[PixelRect::new(0, u32::MAX, 1, 2)]).unwrap_err();
    assert_eq!(error, PrivacyError::RegionOverflow { index: 0 });
    assert_eq!(error.code(), "region_overflow");

    for rect in [
        PixelRect::new(7, 0, 2, 1),
        PixelRect::new(8, 0, 1, 1),
        PixelRect::new(0, 5, 1, 2),
        PixelRect::new(0, 6, 1, 1),
    ] {
        let error = redact_png(&png, &[valid, rect]).unwrap_err();
        assert_eq!(error, PrivacyError::RegionOutOfBounds { index: 1 });
        assert_eq!(error.code(), "region_out_of_bounds");
    }

    let exact = [PixelRect::new(7, 5, 1, 1), PixelRect::new(0, 0, 8, 6)];
    redact_png(&png, &exact).expect("rectángulos exactamente dentro de la imagen");
}

#[test]
fn limits_on_input_dimensions_regions_and_decoded_memory_are_enforced() {
    let (png, _) = rgba8_png(4, 4);

    let error = redact_png(&vec![0u8; MAX_PNG_BYTES + 1], &[]).unwrap_err();
    assert_eq!(error, PrivacyError::InputTooLarge { max: MAX_PNG_BYTES });
    assert_eq!(error.code(), "input_too_large");

    let too_many = vec![PixelRect::new(0, 0, 1, 1); MAX_REGIONS + 1];
    let error = redact_png(&png, &too_many).unwrap_err();
    assert_eq!(error, PrivacyError::TooManyRegions { max: MAX_REGIONS });
    assert_eq!(error.code(), "too_many_regions");

    let exactly_max = vec![PixelRect::new(0, 0, 1, 1); MAX_REGIONS];
    redact_png(&png, &exactly_max).expect("máximo exacto de regiones permitido");

    let zero_width = rewrite_ihdr(&png, 0, 4);
    let error = redact_png(&zero_width, &[]).unwrap_err();
    assert_eq!(
        error,
        PrivacyError::InvalidDimensions {
            max: MAX_IMAGE_DIMENSION
        }
    );
    assert_eq!(error.code(), "invalid_dimensions");

    let too_wide = rewrite_ihdr(&png, MAX_IMAGE_DIMENSION + 1, 4);
    let error = redact_png(&too_wide, &[]).unwrap_err();
    assert_eq!(error.code(), "invalid_dimensions");

    // 8192×8192 RGBA8 = 256 MiB decodificados > 128 MiB.
    let huge = rewrite_ihdr(&png, 8192, 8192);
    let error = redact_png(&huge, &[]).unwrap_err();
    assert_eq!(
        error,
        PrivacyError::PngDecodeLimitExceeded {
            max: MAX_DECODED_BYTES
        }
    );
    assert_eq!(error.code(), "png_decode_limit_exceeded");
}

#[test]
fn output_is_deterministic_and_strips_all_metadata_and_auxiliary_chunks() {
    let (w, h) = (9, 7);
    let pixels = rgba8_gradient(w, h);
    let clean = encode_png(
        w,
        h,
        png::ColorType::Rgba,
        png::BitDepth::Eight,
        &pixels,
        None,
        None,
    );
    let mut with_metadata =
        encode_png_with_metadata(w, h, png::ColorType::Rgba, png::BitDepth::Eight, &pixels);
    with_metadata =
        insert_chunk_after_ihdr(&with_metadata, *b"tIME", &[0x07, 0xEA, 12, 28, 0, 0, 0]);

    let types = chunk_types(&with_metadata);
    assert!(types.contains(b"tEXt"));
    assert!(types.contains(b"gAMA"));
    assert!(types.contains(b"pHYs"));
    assert!(types.contains(b"prVt"));
    assert!(types.contains(b"tIME"));

    let regions = [PixelRect::new(2, 2, 3, 2), PixelRect::new(6, 1, 2, 4)];
    let options = RedactionOptions::new().with_fill(FillColor::new(1, 2, 3));
    let first = redact_png_with_options(&with_metadata, &regions, &options).expect("primera");
    let second = redact_png_with_options(&with_metadata, &regions, &options).expect("segunda");
    assert_eq!(first, second);
    assert_eq!(first.bytes, second.bytes);
    assert_eq!(first.report, second.report);
    assert_no_auxiliary_chunks(&first.bytes);
    assert_no_auxiliary_chunks(&second.bytes);

    // Mismos píxeles sin metadatos: el PNG de salida también es idéntico.
    let clean_result = redact_png_with_options(&clean, &regions, &options).expect("limpia");
    assert_eq!(first.bytes, clean_result.bytes);

    let raw_text = String::from_utf8_lossy(&first.bytes);
    for leaked in ["metadato-sintetico", "Comment", "Software", "prVt", "tIME"] {
        assert!(!raw_text.contains(leaked), "metadato filtrado: {leaked}");
    }
    assert_eq!(first.report.output_sha256, sha256_hex(&first.bytes));
    assert_eq!(first.report.source_sha256, sha256_hex(&with_metadata));
    assert_ne!(first.report.source_sha256, first.report.output_sha256);
    assert_eq!(first.report.width, w);
    assert_eq!(first.report.height, h);
    assert_eq!(first.report.summary.regions, regions.to_vec());
    assert_eq!(first.report.summary.covered_pixels, 14);
}

#[test]
fn zero_regions_is_valid_and_rewrites_clean_png() {
    let (png, original) = rgba8_png(6, 5);
    let with_metadata =
        encode_png_with_metadata(6, 5, png::ColorType::Rgba, png::BitDepth::Eight, &original);
    let result = redact_png(&with_metadata, &[]).expect("sin regiones");
    let decoded = decode_rgba8(&result.bytes);
    assert_eq!(decoded.data, original);
    assert_eq!(result.report.summary.regions, Vec::new());
    assert_eq!(result.report.summary.covered_pixels, 0);
    assert_no_auxiliary_chunks(&result.bytes);

    let result_clean = redact_png(&png, &[]).expect("sin regiones sin metadatos");
    assert_eq!(result.bytes, result_clean.bytes);
}

#[test]
fn uia_normalized_coordinates_use_v03_pixels_margin_and_clipping() {
    let rect = NormalizedRect::new(0.1, 0.2, 0.3, 0.4);
    assert_eq!(
        normalized_rect_to_pixels(rect, 1000, 500, 0).expect("conversión"),
        PixelRect::new(100, 100, 300, 200)
    );
    assert_eq!(
        normalized_rect_to_pixels(rect, 1000, 500, 8).expect("margen"),
        PixelRect::new(92, 92, 316, 216)
    );

    // Redondeo conservador: floor izquierda/arriba, ceil derecha/abajo.
    let fractional = NormalizedRect::new(0.333, 0.333, 0.333, 0.333);
    assert_eq!(
        fractional.to_relative_pixels(10, 10).expect("relativo"),
        PixelRect::new(3, 3, 4, 4)
    );
    assert_eq!(
        fractional.to_relative_pixels(100, 100).expect("relativo"),
        PixelRect::new(33, 33, 34, 34)
    );

    // Recorte en borde superior izquierdo e inferior derecho.
    assert_eq!(
        normalized_rect_to_pixels(NormalizedRect::new(0.0, 0.0, 0.01, 0.01), 100, 100, 50)
            .expect("recorte superior izquierdo"),
        PixelRect::new(0, 0, 51, 51)
    );
    assert_eq!(
        normalized_rect_to_pixels(NormalizedRect::new(0.9, 0.9, 0.1, 0.1), 100, 100, 20)
            .expect("recorte inferior derecho"),
        PixelRect::new(70, 70, 30, 30)
    );
    assert_eq!(
        normalized_rect_to_pixels(NormalizedRect::new(0.0, 0.0, 1.0, 1.0), 80, 60, 25)
            .expect("imagen completa"),
        PixelRect::new(0, 0, 80, 60)
    );

    // El rectángulo relativo al objetivo cumple la convención v0.3 y luego se
    // recorta a la imagen.
    let clipped = normalized_target_rect_to_pixels(
        NormalizedRect::new(0.5, 0.5, 0.5, 0.5),
        1000,
        1000,
        800,
        800,
        10,
    )
    .expect("objetivo mayor que imagen");
    assert_eq!(clipped, PixelRect::new(490, 490, 310, 310));
    assert!(clipped.x + clipped.width <= 800);
    assert!(clipped.y + clipped.height <= 800);

    // Un rectángulo normalizado muy estrecho no desaparece por redondeo.
    let tiny = NormalizedRect::new(0.5, 0.5, 1e-300, 1e-300);
    assert_eq!(
        tiny.to_relative_pixels(10, 10).expect("mínimo un píxel"),
        PixelRect::new(5, 5, 1, 1)
    );

    for invalid in [
        NormalizedRect::new(f64::NAN, 0.0, 0.5, 0.5),
        NormalizedRect::new(0.0, f64::INFINITY, 0.5, 0.5),
        NormalizedRect::new(-0.1, 0.0, 0.5, 0.5),
        NormalizedRect::new(0.0, -0.1, 0.5, 0.5),
        NormalizedRect::new(0.0, 0.0, 0.0, 0.5),
        NormalizedRect::new(0.0, 0.0, 0.5, 0.0),
        NormalizedRect::new(0.7, 0.0, 0.4, 0.5),
        NormalizedRect::new(0.0, 0.7, 0.5, 0.4),
        NormalizedRect::new(1.0, 0.0, 0.0001, 0.5),
    ] {
        let error = normalized_rect_to_pixels(invalid, 100, 100, 0).unwrap_err();
        assert_eq!(error, PrivacyError::InvalidNormalizedRect);
        assert_eq!(error.code(), "invalid_normalized_rect");
    }

    for (width, height) in [(0, 10), (10, 0), (MAX_IMAGE_DIMENSION + 1, 10)] {
        let error = normalized_rect_to_pixels(rect, width, height, 0).unwrap_err();
        assert_eq!(
            error,
            PrivacyError::InvalidImageDimensions {
                max: MAX_IMAGE_DIMENSION
            }
        );
        assert_eq!(error.code(), "invalid_image_dimensions");
    }

    let error = normalized_target_rect_to_pixels(rect, 100, 100, 10, 10, 0).unwrap_err();
    assert_eq!(error, PrivacyError::RegionClippedAway);
    assert_eq!(error.code(), "region_clipped_away");

    let pixel_rect = PixelRect::new(90, 90, 20, 20);
    let expanded = pixel_rect.expand_and_clip(15, 100, 100).expect("recorte");
    assert_eq!(expanded, PixelRect::new(75, 75, 25, 25));
    assert_eq!(
        pixel_rect
            .expand_and_clip(0, 100, 100)
            .expect("recorte sin margen"),
        PixelRect::new(90, 90, 10, 10)
    );
    let empty = PixelRect::new(120, 120, 5, 5);
    assert_eq!(
        empty.expand_and_clip(0, 100, 100).unwrap_err(),
        PrivacyError::RegionClippedAway
    );
    let overflow = PixelRect::new(u32::MAX, 0, 2, 1);
    assert_eq!(
        overflow.expand_and_clip(0, 100, 100).unwrap_err(),
        PrivacyError::RegionOverflow { index: 0 }
    );
}

#[test]
fn errors_expose_only_static_safe_messages() {
    let error = PrivacyError::EmptyRegion { index: 3 };
    assert_eq!(error.code(), "empty_region");
    let message = error.to_string();
    assert!(message.contains('3'));
    assert!(!message.contains('\u{0}'));

    // El CRC auxiliar de prueba es válido para el chunk inyectado.
    let payload = b"abc";
    let mut check = Vec::from(*b"prVt");
    check.extend_from_slice(payload);
    let _ = crc32(&check);
}
