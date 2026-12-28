mod common;

#[path = "../../trace-privacy/tests/common/mod.rs"]
mod privacy_common;

use std::collections::BTreeMap;
use std::fs;
use std::path::Path;

use serde_json::Value;
use trace_analysis::{AnalysisRequest, IncidentPackage};
use trace_incident::{
    export_incident_package, IncidentExportRequest, IncidentSource, PrivacyRegion,
};

use common::{base_v02_session, id, make_png, sha256_hex, write_v02_bundle, TempDir};

fn read_tree(root: &Path) -> BTreeMap<String, Vec<u8>> {
    fn visit(root: &Path, current: &Path, out: &mut BTreeMap<String, Vec<u8>>) {
        for entry in fs::read_dir(current).expect("leer directorio sintético") {
            let entry = entry.expect("entrada sintética");
            let path = entry.path();
            if path.is_dir() {
                visit(root, &path, out);
            } else {
                let relative = path
                    .strip_prefix(root)
                    .expect("ruta relativa")
                    .components()
                    .map(|component| component.as_os_str().to_string_lossy().into_owned())
                    .collect::<Vec<_>>()
                    .join("/");
                out.insert(relative, fs::read(&path).expect("leer archivo sintético"));
            }
        }
    }
    let mut out = BTreeMap::new();
    visit(root, root, &mut out);
    out
}

fn parse_zip_store(bytes: &[u8]) -> BTreeMap<String, Vec<u8>> {
    let mut entries = BTreeMap::new();
    let mut offset = 0usize;
    while offset + 30 <= bytes.len() {
        let signature = u32::from_le_bytes(bytes[offset..offset + 4].try_into().unwrap());
        if signature != 0x0403_4b50 {
            break;
        }
        let method = u16::from_le_bytes(bytes[offset + 8..offset + 10].try_into().unwrap());
        assert_eq!(method, 0, "ZIP STORE");
        let compressed =
            u32::from_le_bytes(bytes[offset + 18..offset + 22].try_into().unwrap()) as usize;
        let uncompressed =
            u32::from_le_bytes(bytes[offset + 22..offset + 26].try_into().unwrap()) as usize;
        assert_eq!(compressed, uncompressed);
        let name_len =
            u16::from_le_bytes(bytes[offset + 26..offset + 28].try_into().unwrap()) as usize;
        let extra_len =
            u16::from_le_bytes(bytes[offset + 28..offset + 30].try_into().unwrap()) as usize;
        let name_start = offset + 30;
        let data_start = name_start + name_len + extra_len;
        let data_end = data_start + compressed;
        assert!(data_end <= bytes.len(), "ZIP truncado");
        let name = std::str::from_utf8(&bytes[name_start..name_start + name_len])
            .expect("nombre ZIP UTF-8")
            .to_owned();
        assert!(
            entries
                .insert(name, bytes[data_start..data_end].to_vec())
                .is_none(),
            "entrada ZIP duplicada"
        );
        offset = data_end;
    }
    entries
}

fn pattern_png() -> Vec<u8> {
    let mut pattern = Vec::new();
    for y in 0..6u32 {
        for x in 0..10u32 {
            if (x + y) % 3 == 0 {
                pattern.extend_from_slice(&[230, 20, 140]);
            } else {
                pattern.extend_from_slice(&[20, 210, 90]);
            }
        }
    }
    privacy_common::encode_png_with_metadata(
        10,
        6,
        png::ColorType::Rgb,
        png::BitDepth::Eight,
        &pattern,
    )
}

#[test]
fn privacy_end_to_end_pixels_manifest_zip_and_trace_analysis_context() {
    let temp = TempDir::new("privacy-e2e");
    let source_root = temp.path().join("origen");
    let output_parent = temp.path().join("salida");
    fs::create_dir_all(&output_parent).unwrap();

    let original_png = pattern_png();
    assert!(privacy_common::chunk_types(&original_png).contains(b"tEXt"));
    let other1 = make_png(4, 3, [1, 2, 3]);
    let other2 = make_png(4, 3, [4, 5, 6]);
    let original_sha = sha256_hex(&original_png);
    let sha1 = sha256_hex(&other1);
    let sha2 = sha256_hex(&other2);
    let mut session = base_v02_session(&[&original_sha, &sha1, &sha2]);
    session.screenshots[0].width = Some(10);
    session.screenshots[0].height = Some(6);
    write_v02_bundle(
        &source_root,
        &session,
        &[
            ("screenshots/01-inicial.png", &original_png),
            ("screenshots/02-despues.png", &other1),
            ("screenshots/03-no-seleccionada.png", &other2),
        ],
    );
    let originals_before = read_tree(&source_root);

    let region = PrivacyRegion::new(2, 1, 4, 3);
    let request = IncidentExportRequest::new()
        .with_screenshot(id("shot-inicial"))
        .with_privacy_regions(id("shot-inicial"), [region]);
    let source = IncidentSource::open(&source_root).unwrap();
    let export = export_incident_package(&source, &request, &output_parent).unwrap();

    // Original intacto con sus metadatos; paquete solo con derivado.
    assert_eq!(read_tree(&source_root), originals_before);
    assert_eq!(
        fs::read(source_root.join("screenshots/01-inicial.png")).unwrap(),
        original_png
    );
    let files = read_tree(&export.package_dir);
    let derivative = files
        .get("screenshots/01-inicial.png")
        .expect("derivado en paquete")
        .clone();
    assert_ne!(derivative, original_png);
    let derivative_sha = sha256_hex(&derivative);
    assert_ne!(derivative_sha, original_sha);
    assert_eq!(export.selected_screenshots[0].sha256, derivative_sha);

    // Píxeles censurados exactamente dentro de las regiones y patrón intacto fuera.
    let decoded = privacy_common::decode_rgba8(&derivative);
    assert_eq!((decoded.width, decoded.height), (10, 6));
    for y in 0..6u32 {
        for x in 0..10u32 {
            let index = ((y * 10 + x) * 4) as usize;
            let pixel = [
                decoded.data[index],
                decoded.data[index + 1],
                decoded.data[index + 2],
                decoded.data[index + 3],
            ];
            let inside = (2..6).contains(&x) && (1..4).contains(&y);
            if inside {
                assert_eq!(pixel, [0, 0, 0, 255], "píxel censurado en ({x},{y})");
            } else {
                let expected = if (x + y) % 3 == 0 {
                    [230, 20, 140, 255]
                } else {
                    [20, 210, 90, 255]
                };
                assert_eq!(pixel, expected, "píxel original conservado en ({x},{y})");
            }
        }
    }
    privacy_common::assert_no_auxiliary_chunks(&derivative);
    let metadata_marker = b"metadato-sintetico";
    assert!(!derivative
        .windows(metadata_marker.len())
        .any(|window| window == metadata_marker));

    // Manifiesto, steps y ZIP coherentes con el derivado.
    let manifest: Value =
        serde_json::from_slice(&files["manifest.json"]).expect("manifest.json válido");
    let manifest_entry = manifest["files"]
        .as_array()
        .unwrap()
        .iter()
        .find(|entry| entry["path"] == "screenshots/01-inicial.png")
        .expect("PNG en manifiesto");
    assert_eq!(manifest_entry["sha256"], derivative_sha);
    assert_eq!(
        manifest_entry["bytes"].as_u64(),
        Some(derivative.len() as u64)
    );
    let steps: Value = serde_json::from_slice(&files["steps.json"]).expect("steps.json válido");
    assert_eq!(steps["selected_screenshots"][0]["sha256"], derivative_sha);
    let zip_entries = parse_zip_store(&fs::read(&export.zip_path).unwrap());
    assert_eq!(zip_entries, files);
    assert!(!zip_entries.values().any(|bytes| {
        bytes
            .windows(metadata_marker.len())
            .any(|window| window == metadata_marker)
    }));

    // trace-analysis abre el paquete, verifica el manifiesto y prepara la
    // vista previa usando únicamente el derivado censurado.
    let package = IncidentPackage::open(&export.package_dir).expect("abrir paquete censurado");
    let candidates = package.screenshot_candidates();
    assert_eq!(candidates.len(), 1);
    assert_eq!(candidates[0].sha256, derivative_sha);
    assert_eq!(candidates[0].bytes, derivative.len() as u64);
    let preview = package
        .prepare_model_input(&AnalysisRequest::new().with_screenshot("shot-inicial"))
        .expect("vista previa trace-analysis");
    assert_eq!(preview.selected_images.len(), 1);
    let selected = &preview.selected_images[0];
    assert_eq!(selected.sha256, derivative_sha);
    assert_eq!(selected.bytes, derivative);
    assert_eq!(selected.package_path, "screenshots/01-inicial.png");
    privacy_common::assert_no_auxiliary_chunks(&selected.bytes);

    let context_json = preview.context_json().expect("contexto serializado");
    assert!(context_json.contains(&derivative_sha));
    assert!(!context_json.contains(&original_sha));
    assert!(!context_json.contains("metadato-sintetico"));
    assert!(context_json.contains("\"code\":\"screenshot_redacted\""));
    assert_eq!(
        preview.context.observations.images[0].sha256,
        derivative_sha
    );

    // El resultado de exportación y los documentos referencian el derivado.
    let bug_report = String::from_utf8(files["BUG_REPORT.md"].clone()).unwrap();
    let reproduction = String::from_utf8(files["REPRODUCTION.md"].clone()).unwrap();
    assert!(bug_report.contains(&derivative_sha));
    assert!(reproduction.contains(&derivative_sha));
    assert!(!bug_report.contains(&original_sha));
    assert!(!reproduction.contains(&original_sha));
}

#[test]
fn privacy_export_error_blocks_package_and_zip_without_original_fallback() {
    let temp = TempDir::new("privacy-error");
    let source_root = temp.path().join("origen");
    let output_parent = temp.path().join("salida");
    fs::create_dir_all(&output_parent).unwrap();
    let original_png = pattern_png();
    let other1 = make_png(4, 3, [1, 2, 3]);
    let other2 = make_png(4, 3, [4, 5, 6]);
    let original_sha = sha256_hex(&original_png);
    let sha1 = sha256_hex(&other1);
    let sha2 = sha256_hex(&other2);
    let mut session = base_v02_session(&[&original_sha, &sha1, &sha2]);
    session.screenshots[0].width = Some(10);
    session.screenshots[0].height = Some(6);
    write_v02_bundle(
        &source_root,
        &session,
        &[
            ("screenshots/01-inicial.png", &original_png),
            ("screenshots/02-despues.png", &other1),
            ("screenshots/03-no-seleccionada.png", &other2),
        ],
    );
    let originals_before = read_tree(&source_root);
    let request = IncidentExportRequest::new()
        .with_screenshot(id("shot-inicial"))
        .with_privacy_regions(id("shot-inicial"), [PrivacyRegion::new(9, 1, 4, 2)]);
    let source = IncidentSource::open(&source_root).unwrap();
    let error = export_incident_package(&source, &request, &output_parent)
        .expect_err("región fuera de imagen bloquea");
    assert_eq!(error.code(), "privacy_redaction_failed");
    assert!(fs::read_dir(&output_parent).unwrap().next().is_none());
    assert_eq!(read_tree(&source_root), originals_before);
}
