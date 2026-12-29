mod common;

use serde_json::{json, Value};
use trace_analysis::{
    AnalysisRequest, IncidentPackage, MAX_IMAGE_DIMENSION, MAX_SELECTED_IMAGE_BYTES_TOTAL,
};
use trace_incident::IncidentExportRequest;
use trace_runner::{
    ApprovedAnalysis, OpenCodeHttpContract, OpenCodeModel, OpenCodeRequestOptions, RunnerError,
    OPENCODE_AGENT_ID, OPENCODE_AGENT_SYSTEM_PROMPT, OPENCODE_ANALYSIS_PROMPT,
    OPENCODE_HTTP_MAX_ATTACHMENT_BYTES, OPENCODE_HTTP_MAX_PROMPT_BYTES,
    OPENCODE_HTTP_MAX_TOTAL_IMAGE_BYTES, OPENCODE_MEDIA_MAX_BASE64_BYTES,
    OPENCODE_MEDIA_MAX_DIMENSION, VERIFIED_OPENCODE_HTTP_VERSION,
};

use common::*;

const PROVIDER_ID: &str = "poc-local";
const MODEL_ID: &str = "poc-model";
const PROVIDER_BASE_URL: &str = "http://127.0.0.1:41234/v1";
const SHOT_INICIAL_BASE64: &str =
    "iVBORw0KGgoAAAANSUhEUgAAAAQAAAADCAIAAAA7ljmRAAAAFElEQVR4nGPhEpFjgAEmBiSAwgEACakARRAKP54AAAAASUVORK5CYII=";

fn synthetic_approved(select_image: bool) -> (TempDir, ApprovedAnalysis) {
    let temp = TempDir::new("opencode-contract");
    let package_dir = base_v02_with_logs_export(
        &temp,
        &["shot-inicial"],
        &["entry-10-aaaaaaaaaaaaaaaa"],
        "El botón debía guardar",
        "El botón no guardó",
    );
    let package = IncidentPackage::open(&package_dir).expect("abrir paquete sintético");
    let mut request = AnalysisRequest::new();
    if select_image {
        request = request.with_screenshot("shot-inicial");
    }
    let preview = package
        .prepare_model_input(&request)
        .expect("vista previa sintética");
    let approved = ApprovedAnalysis::approve(preview).expect("aprobar vista previa");
    (temp, approved)
}

fn approved_with_two_images() -> (TempDir, ApprovedAnalysis) {
    let temp = TempDir::new("opencode-contract-two");
    let package_dir = base_v02_with_logs_export(
        &temp,
        &["shot-inicial", "shot-despues"],
        &["entry-10-aaaaaaaaaaaaaaaa"],
        "El botón debía guardar",
        "El botón no guardó",
    );
    let package = IncidentPackage::open(&package_dir).expect("abrir paquete sintético");
    let request = AnalysisRequest::new()
        .with_screenshot("shot-inicial")
        .with_screenshot("shot-despues");
    let preview = package
        .prepare_model_input(&request)
        .expect("vista previa con dos imágenes");
    let approved = ApprovedAnalysis::approve(preview).expect("aprobar dos imágenes");
    (temp, approved)
}

fn workspace_directory() -> String {
    std::env::temp_dir()
        .join("trace-opencode-contract-workspace")
        .to_string_lossy()
        .into_owned()
}

fn options() -> (OpenCodeModel, OpenCodeRequestOptions) {
    let model = OpenCodeModel::new(PROVIDER_ID, MODEL_ID).expect("modelo válido");
    let options =
        OpenCodeRequestOptions::new(model.clone(), PROVIDER_BASE_URL, &workspace_directory())
            .expect("opciones válidas");
    (model, options)
}

fn expected_config_json(base_url: &str) -> Value {
    json!({
        "permissions": [ { "action": "*", "resource": "*", "effect": "deny" } ],
        "policies": [
            { "action": "tool.use", "resource": "*", "effect": "deny" },
            { "action": "mcp.use", "resource": "*", "effect": "deny" },
            { "action": "plugin.use", "resource": "*", "effect": "deny" },
            { "action": "skill.use", "resource": "*", "effect": "deny" },
            { "action": "websearch.use", "resource": "*", "effect": "deny" },
            { "action": "provider.use", "resource": "*", "effect": "deny" },
            { "action": "provider.use", "resource": PROVIDER_ID, "effect": "allow" },
        ],
        "agents": {
            OPENCODE_AGENT_ID: {
                "mode": "primary",
                "system": OPENCODE_AGENT_SYSTEM_PROMPT,
                "model": format!("{PROVIDER_ID}/{MODEL_ID}"),
                "permissions": [ { "action": "*", "resource": "*", "effect": "deny" } ],
            },
        },
        "providers": {
            PROVIDER_ID: {
                "name": "POC local simulado",
                "package": "@opencode/ai/providers/openai-compatible",
                "settings": { "baseURL": base_url },
                "models": { MODEL_ID: { "name": "POC local simulado" } },
            },
        },
        "plugins": [],
        "mcp": { "servers": {} },
        "media": {
            "image": {
                "auto_resize": false,
                "max_width": OPENCODE_MEDIA_MAX_DIMENSION,
                "max_height": OPENCODE_MEDIA_MAX_DIMENSION,
                "max_base64_bytes": OPENCODE_MEDIA_MAX_BASE64_BYTES,
            },
        },
    })
}

#[test]
fn limits_and_version_match_the_validated_harness_contract() {
    assert_eq!(VERIFIED_OPENCODE_HTTP_VERSION, "2.6.7");
    assert_eq!(OPENCODE_HTTP_MAX_ATTACHMENT_BYTES, 20 * 1024 * 1024);
    assert_eq!(OPENCODE_HTTP_MAX_TOTAL_IMAGE_BYTES, 64 * 1024 * 1024);
    assert_eq!(
        OPENCODE_HTTP_MAX_TOTAL_IMAGE_BYTES,
        MAX_SELECTED_IMAGE_BYTES_TOTAL
    );
    assert_eq!(OPENCODE_HTTP_MAX_PROMPT_BYTES, 96 * 1024 * 1024);
    assert_eq!(OPENCODE_MEDIA_MAX_DIMENSION, 32_768);
    assert_eq!(OPENCODE_MEDIA_MAX_DIMENSION, MAX_IMAGE_DIMENSION);
    assert_eq!(OPENCODE_MEDIA_MAX_BASE64_BYTES, 45 * 1024 * 1024);
    assert_eq!(OPENCODE_AGENT_ID, "trace-analysis");
}

#[test]
fn contract_matches_the_validated_harness_request_shape_and_png_bytes() {
    let (_temp, approved) = synthetic_approved(true);
    let (_model, options) = options();
    let contract = OpenCodeHttpContract::build(&approved, &options).expect("contrato válido");

    let config: Value = serde_json::from_str(contract.config_json()).expect("config JSON");
    assert_eq!(config, expected_config_json(PROVIDER_BASE_URL));
    assert!(config.get("tools").is_none());
    assert_eq!(config["plugins"], json!([]));
    assert_eq!(config["mcp"], json!({"servers": {}}));
    assert_eq!(config["media"]["image"]["auto_resize"], json!(false));
    assert!(!contract.config_json().contains("apiKey"));
    for entry in config["policies"].as_array().expect("políticas") {
        if entry["action"] != "provider.use" {
            assert_eq!(entry["effect"], "deny");
            assert_eq!(entry["resource"], "*");
        }
    }

    let workspace = workspace_directory();
    let session: Value = serde_json::from_str(contract.session_create_json()).expect("sesión JSON");
    assert_eq!(
        session,
        json!({
            "agent": "trace-analysis",
            "model": { "providerID": PROVIDER_ID, "id": MODEL_ID },
            "location": { "directory": workspace },
        })
    );

    let prompt: Value = serde_json::from_str(contract.prompt_json()).expect("prompt JSON");
    let object = prompt.as_object().expect("objeto prompt");
    assert_eq!(object.len(), 2);
    assert!(object.contains_key("text"));
    assert!(object.contains_key("files"));
    assert!(object.get("tools").is_none());
    assert!(object.get("outputSchema").is_none());
    let sha = approved
        .selected_image_digests()
        .next()
        .expect("digest aprobado");
    let expected_text = format!(
        "{OPENCODE_ANALYSIS_PROMPT}\nCONTEXTO_APROBADO_JSON:\n{}\nIMAGEN ADJUNTA 1: evidence_id=image:shot-inicial; sha256={sha}. Esta imagen PNG inline corresponde exclusivamente a ese evidence_id.",
        approved.context_json()
    );
    assert_eq!(prompt["text"], json!(expected_text));
    assert_eq!(
        prompt["files"],
        json!([{
            "uri": format!("data:image/png;base64,{SHOT_INICIAL_BASE64}"),
            "source": { "type": "inline" },
            "name": "shot-inicial.png",
            "description": format!("evidence_id=image:shot-inicial; sha256={sha}"),
        }])
    );
    let file = &prompt["files"][0];
    assert!(file["uri"]
        .as_str()
        .expect("URI")
        .starts_with("data:image/png;base64,"));
    assert!(!file.to_string().contains("screenshots/"));
    assert!(!file.to_string().contains("file:"));
    assert!(!file.to_string().contains(":\\"));
    assert_eq!(contract.inline_image_count(), 1);
    assert_eq!(contract.inline_image_bytes(), 77);
    assert_eq!(contract.inline_base64_bytes(), SHOT_INICIAL_BASE64.len());
    assert_eq!(contract.prompt_body_bytes(), contract.prompt_json().len());
    assert!(contract.prompt_body_bytes() <= OPENCODE_HTTP_MAX_PROMPT_BYTES);
    assert!(!prompt["files"].to_string().contains("screenshots/"));
    assert!(!contract.session_create_json().contains("screenshots/"));
    let debug = format!("{contract:?}");
    assert!(debug.contains("inline_image_count: 1"));
    assert!(debug.contains("inline_image_bytes: 77"));
    for forbidden in ["shot-inicial", "data:image", "IGNORA", "TRACE-SINTETICA"] {
        assert!(!debug.contains(forbidden), "Debug filtrado: {forbidden}");
    }
}

#[test]
fn contract_without_images_keeps_empty_files_and_approved_context() {
    let (_temp, approved) = synthetic_approved(false);
    let (_model, options) = options();
    let contract = OpenCodeHttpContract::build(&approved, &options).expect("contrato sin fotos");
    let prompt: Value = serde_json::from_str(contract.prompt_json()).expect("prompt JSON");
    assert_eq!(prompt["files"], json!([]));
    assert_eq!(
        prompt["text"],
        json!(format!(
            "{OPENCODE_ANALYSIS_PROMPT}\nCONTEXTO_APROBADO_JSON:\n{}\n",
            approved.context_json()
        ))
    );
    assert_eq!(contract.inline_image_count(), 0);
    assert_eq!(contract.inline_image_bytes(), 0);
    assert_eq!(contract.inline_base64_bytes(), 0);
    assert_eq!(contract.prompt_body_bytes(), contract.prompt_json().len());
    assert!(!contract.prompt_json().contains("data:image/"));
}

#[test]
fn contract_preserves_multiple_images_order_identity_and_exact_bytes() {
    let (_temp, approved) = approved_with_two_images();
    let (_model, options) = options();
    let contract = OpenCodeHttpContract::build(&approved, &options).expect("contrato con dos PNG");
    let prompt: Value = serde_json::from_str(contract.prompt_json()).expect("prompt JSON");
    let files = prompt["files"].as_array().expect("archivos");
    assert_eq!(files.len(), 2);
    assert_eq!(files[0]["name"], "shot-inicial.png");
    assert_eq!(
        files[0]["uri"],
        format!("data:image/png;base64,{SHOT_INICIAL_BASE64}")
    );
    assert_eq!(files[0]["source"], json!({"type": "inline"}));
    assert_eq!(files[1]["name"], "shot-despues.png");
    assert!(files[1]["uri"]
        .as_str()
        .expect("URI")
        .starts_with("data:image/png;base64,"));
    let digests: Vec<String> = approved
        .selected_image_digests()
        .map(str::to_owned)
        .collect();
    let evidence_ids: Vec<String> = approved
        .selected_image_evidence_ids()
        .map(str::to_owned)
        .collect();
    for index in 0..2 {
        assert_eq!(
            files[index]["description"],
            json!(format!(
                "evidence_id={}; sha256={}",
                evidence_ids[index], digests[index]
            ))
        );
        let expected_label = format!(
            "IMAGEN ADJUNTA {}: evidence_id={}; sha256={}. Esta imagen PNG inline corresponde exclusivamente a ese evidence_id.",
            index + 1,
            evidence_ids[index],
            digests[index]
        );
        assert!(prompt["text"]
            .as_str()
            .expect("texto")
            .contains(&expected_label));
    }
    assert_eq!(contract.inline_image_count(), 2);
    assert_eq!(contract.inline_image_bytes(), 154);
    assert_eq!(contract.prompt_body_bytes(), contract.prompt_json().len());
    assert!(contract.prompt_body_bytes() <= OPENCODE_HTTP_MAX_PROMPT_BYTES);
    assert!(!contract
        .prompt_json()
        .contains("image:shot-no-seleccionada"));
}

fn large_png_over_open_code_limit() -> (Vec<u8>, u32, u32) {
    let width = 2700u32;
    let height = 2700u32;
    let mut pixels = vec![0u8; (width * height * 3) as usize];
    let mut state = 0x1234_5678u32;
    for byte in &mut pixels {
        state ^= state << 13;
        state ^= state >> 17;
        state ^= state << 5;
        *byte = (state & 0xff) as u8;
    }
    let mut output = Vec::new();
    {
        let mut encoder = png::Encoder::new(&mut output, width, height);
        encoder.set_color(png::ColorType::Rgb);
        encoder.set_depth(png::BitDepth::Eight);
        let mut writer = encoder.write_header().expect("cabecera PNG grande");
        writer.write_image_data(&pixels).expect("datos PNG grandes");
    }
    assert!(output.len() > OPENCODE_HTTP_MAX_ATTACHMENT_BYTES);
    assert!(output.len() <= 32 * 1024 * 1024);
    (output, width, height)
}

#[test]
fn contract_rejects_an_approved_png_over_opencode_per_image_limit_before_encoding() {
    let temp = TempDir::new("opencode-contract-large");
    let (png_a, large_width, large_height) = large_png_over_open_code_limit();
    let png_b = make_png(4, 3, [40, 50, 60]);
    let png_c = make_png(4, 3, [70, 80, 90]);
    let sha_a = sha256_hex(&png_a);
    let sha_b = sha256_hex(&png_b);
    let sha_c = sha256_hex(&png_c);
    let mut session = base_v02_session(&[&sha_a, &sha_b, &sha_c]);
    session.screenshots[0].width = Some(large_width);
    session.screenshots[0].height = Some(large_height);
    let source_root = temp.path().join("origen");
    let session_sha = write_v02_bundle(
        &source_root,
        &session,
        &[
            ("screenshots/01-inicial.png", &png_a),
            ("screenshots/02-despues.png", &png_b),
            ("screenshots/03-no-seleccionada.png", &png_c),
        ],
    );
    write_review_json(
        &source_root,
        "TRACE-SINTETICA-02",
        &session_sha,
        "Esperado",
        "Observado",
        &[],
    );
    write_logs_file(
        &source_root,
        &session_sha,
        "TRACE-SINTETICA-02",
        default_policy(),
        base_log_entries(),
    );
    let request = IncidentExportRequest::new()
        .with_screenshot(id("shot-inicial"))
        .with_log_entry("entry-10-aaaaaaaaaaaaaaaa");
    let export = export_package(&source_root, &temp.path().join("salida"), &request);
    let package = IncidentPackage::open(&export.package_dir).expect("abrir paquete grande");
    let preview = package
        .prepare_model_input(&AnalysisRequest::new().with_screenshot("shot-inicial"))
        .expect("vista previa grande");
    let approved = ApprovedAnalysis::approve(preview).expect("TRACE admite hasta 32 MiB");
    let (_model, options) = options();
    let error =
        OpenCodeHttpContract::build(&approved, &options).expect_err("OpenCode corta en 20 MiB");
    assert_eq!(
        error,
        RunnerError::OpenCodeImageTooLarge {
            max: OPENCODE_HTTP_MAX_ATTACHMENT_BYTES
        }
    );
    assert_eq!(error.code(), "opencode_image_too_large");
    let rendered = format!("{error} {error:?}");
    assert!(!rendered.contains("TRACE-SINTETICA"));
    assert!(!rendered.contains("iVBOR"));
}

#[test]
fn contract_errors_are_static_and_do_not_leak_inputs() {
    for error in [
        RunnerError::OpenCodeImageTooLarge {
            max: OPENCODE_HTTP_MAX_ATTACHMENT_BYTES,
        },
        RunnerError::OpenCodeImagesTotalTooLarge {
            max: OPENCODE_HTTP_MAX_TOTAL_IMAGE_BYTES,
        },
        RunnerError::OpenCodeRequestTooLarge {
            max: OPENCODE_HTTP_MAX_PROMPT_BYTES,
        },
        RunnerError::OpenCodeContractInvalid {
            reason: "provider_base_url",
        },
    ] {
        assert!(error.code().starts_with("opencode_"));
        assert!(!error.to_string().contains("http://"));
        assert!(!error.to_string().contains("data:image"));
    }
}
