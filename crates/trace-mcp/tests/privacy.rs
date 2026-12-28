mod common;

use base64::engine::general_purpose::STANDARD;
use base64::Engine as _;
use common::{
    tool_error_code, tool_structured, StdioClient, SyntheticFixture, CAPTION_A, CAPTION_B, LOG_A,
    LOG_A_MESSAGE, LOG_B, LOG_B_MESSAGE, LOG_UNSELECTED_SENTINEL, SHOT_A, SHOT_B,
};
use serde_json::{json, Value};

fn has_omission(value: &Value, code: &str, count: u64) -> bool {
    value["omissions"].as_array().is_some_and(|items| {
        items
            .iter()
            .any(|item| item["code"] == code && item["count"] == count)
    })
}

#[test]
fn default_server_excludes_images_logs_captions_and_paths() {
    let fixture = SyntheticFixture::new();
    let mut client = StdioClient::spawn(&fixture.run_args());
    let init = client.initialize();

    let mut observed = Vec::new();
    observed.push(init.to_string());
    let listed = client.list_tools();
    observed.push(listed.to_string());

    let summary_response = client.call_tool("trace_summary", json!({}));
    let summary = tool_structured(&summary_response);
    observed.push(summary_response.to_string());
    assert_eq!(summary["images"]["available"], json!(2));
    assert_eq!(summary["images"]["authorized"], json!(0));
    assert_eq!(summary["images"]["items"], json!([]));
    assert_eq!(summary["logs"]["available"], json!(2));
    assert_eq!(summary["logs"]["authorized"], json!(0));
    assert_eq!(summary["logs"]["items"], json!([]));

    let steps_response = client.call_tool("trace_steps", json!({}));
    let steps = tool_structured(&steps_response);
    observed.push(steps_response.to_string());
    assert_eq!(steps["returned"], json!(6));
    for step in steps["steps"].as_array().expect("steps") {
        if step["data"]["kind"] == "screenshot" {
            assert_eq!(step["data"]["caption"], Value::Null);
            assert!(step["data"].get("package_path").is_none());
        }
        if step["data"]["kind"] == "click" {
            assert!(step["data"].get("package_path").is_none());
        }
    }

    let plan_response = client.call_tool("trace_reproduction_plan", json!({}));
    let plan = tool_structured(&plan_response);
    observed.push(plan_response.to_string());
    assert_eq!(plan["reference_images"], json!([]));
    assert!(has_omission(&plan, "reference_images_withheld_by_mcp", 2));
    for step in plan["steps"].as_array().expect("steps") {
        if step["data"]["kind"] == "screenshot" {
            assert_eq!(step["data"]["caption"], Value::Null);
        }
    }

    for (section, arguments) in [
        ("overview", json!({"section": "overview"})),
        ("steps", json!({"section": "steps", "limit": 25})),
        ("references", json!({"section": "references"})),
        ("final_check", json!({"section": "final_check"})),
    ] {
        let response = client.call_tool("trace_reproduction_plan", arguments);
        let value = tool_structured(&response);
        assert_eq!(value["section"], json!(section));
        observed.push(response.to_string());
    }

    for step_id in [
        "event:step-000001",
        "event:step-000002",
        "event:step-000004",
    ] {
        let response = client.call_tool("trace_evidence", json!({"evidence_id": step_id}));
        let value = tool_structured(&response);
        observed.push(response.to_string());
        if step_id != "event:step-000001" {
            assert_eq!(value["step"]["data"]["caption"], Value::Null);
        }
        assert!(value["step"]["data"].get("package_path").is_none());
    }

    let selectors = [
        ("image:shot-inicial", "shot-inicial"),
        ("image:shot-despues", "shot-despues"),
        ("image:inventada", "inventada"),
        ("log:entry-10-aaaaaaaaaaaaaaaa", LOG_A),
        ("log:entry-12-cccccccccccccccc", LOG_B),
        ("log:inventado", "inventado"),
    ];
    for (selector, suffix) in selectors {
        let response = client.call_tool("trace_evidence", json!({"evidence_id": selector}));
        assert_eq!(tool_error_code(&response), "authorization_required");
        assert!(!response.to_string().contains(suffix));
        observed.push(response.to_string());
    }

    let joined = observed.join("\n");
    assert!(!joined.contains("package_path"));
    assert!(!joined.contains(&fixture.temp_root_text()));
    assert!(!joined.contains(&fixture.package_path_text()));
    for relative in [
        "screenshots/01-inicial.png",
        "screenshots/02-despues.png",
        "screenshots/03-no-seleccionada.png",
    ] {
        assert!(
            !joined.contains(relative),
            "ruta relativa expuesta: {relative}"
        );
    }
    for forbidden in [
        CAPTION_A,
        CAPTION_B,
        LOG_A_MESSAGE,
        LOG_B_MESSAGE,
        LOG_UNSELECTED_SENTINEL,
        "shot-no-seleccionada",
        "image:shot-inicial",
        "log:entry-",
    ] {
        assert!(
            !joined.contains(forbidden),
            "contenido no autorizado expuesto: {forbidden}"
        );
    }

    let finished = client.finish();
    assert!(finished.status.success(), "stderr: {}", finished.stderr);
    assert!(finished.stderr.is_empty());
}

#[test]
fn explicit_startup_authorization_exposes_only_the_selected_ids() {
    let fixture = SyntheticFixture::new();
    let mut client = StdioClient::spawn(&fixture.authorized_args());
    client.initialize();

    let mut non_log_evidence = Vec::new();

    let summary_response = client.call_tool("trace_summary", json!({}));
    let summary = tool_structured(&summary_response);
    non_log_evidence.push(summary_response.to_string());
    let image_items = summary["images"]["items"].as_array().expect("image items");
    assert_eq!(image_items.len(), 1);
    assert_eq!(image_items[0]["screenshot_id"], json!(SHOT_A));
    assert_eq!(summary["images"]["authorized"], json!(1));
    assert_eq!(summary["logs"]["authorized"], json!(1));
    let log_items = summary["logs"]["items"].as_array().expect("log items");
    assert_eq!(log_items.len(), 1);
    assert_eq!(log_items[0]["entry_id"], json!(LOG_B));
    let summary_text = summary_response.to_string();
    assert!(!summary_text.contains(LOG_A_MESSAGE));
    assert!(!summary_text.contains(LOG_B_MESSAGE));
    assert!(!summary_text.contains(CAPTION_A));

    let steps_response = client.call_tool("trace_steps", json!({}));
    let steps = tool_structured(&steps_response);
    non_log_evidence.push(steps_response.to_string());
    let step_a = steps["steps"]
        .as_array()
        .and_then(|items| {
            items
                .iter()
                .find(|step| step["source"]["step_id"] == "step-000002")
        })
        .expect("paso de captura A");
    assert_eq!(step_a["data"]["caption"]["text"], json!(CAPTION_A));
    assert_eq!(step_a["data"]["caption"]["trust"], json!("untrusted_data"));
    let step_b = steps["steps"]
        .as_array()
        .and_then(|items| {
            items
                .iter()
                .find(|step| step["source"]["step_id"] == "step-000004")
        })
        .expect("paso de captura B");
    assert_eq!(step_b["data"]["caption"], Value::Null);

    let plan_response = client.call_tool("trace_reproduction_plan", json!({}));
    let plan = tool_structured(&plan_response);
    non_log_evidence.push(plan_response.to_string());
    let references = plan["reference_images"].as_array().expect("referencias");
    assert_eq!(references.len(), 1);
    assert_eq!(references[0]["screenshot_id"], json!(SHOT_A));
    assert_eq!(references[0]["caption"]["text"], json!(CAPTION_A));
    assert!(has_omission(&plan, "reference_images_withheld_by_mcp", 1));
    let plan_b = plan["steps"]
        .as_array()
        .and_then(|items| {
            items
                .iter()
                .find(|step| step["source"]["step_id"] == "step-000004")
        })
        .expect("paso B en plan");
    assert_eq!(plan_b["data"]["caption"], Value::Null);

    for arguments in [
        json!({"section": "overview"}),
        json!({"section": "steps", "limit": 25}),
        json!({"section": "references"}),
        json!({"section": "final_check"}),
    ] {
        let response = client.call_tool("trace_reproduction_plan", arguments);
        non_log_evidence.push(response.to_string());
    }

    let image_response = client.call_tool(
        "trace_evidence",
        json!({"evidence_id": format!("image:{SHOT_A}")}),
    );
    let image_result = &image_response["result"];
    assert_eq!(image_result["isError"], json!(false));
    let image_value = &image_result["structuredContent"];
    assert_eq!(image_value["kind"], json!("image"));
    assert_eq!(image_value["image"]["screenshot_id"], json!(SHOT_A));
    assert_eq!(image_value["image"]["inline_payload_included"], json!(true));
    assert_eq!(image_value["image"]["caption"]["text"], json!(CAPTION_A));
    assert_eq!(
        image_value["authorization"],
        json!("explicit_id_at_startup")
    );
    let content = image_result["content"].as_array().expect("content");
    assert_eq!(content.len(), 2);
    assert_eq!(content[0]["type"], json!("text"));
    let parsed_text: Value =
        serde_json::from_str(content[0]["text"].as_str().expect("texto")).expect("JSON en texto");
    assert_eq!(&parsed_text, image_value);
    assert_eq!(content[1]["type"], json!("image"));
    assert_eq!(content[1]["mimeType"], json!("image/png"));
    let decoded = STANDARD
        .decode(content[1]["data"].as_str().expect("base64"))
        .expect("base64 válido");
    assert_eq!(decoded, fixture.png_a);
    assert!(image_response.to_string().contains(CAPTION_A));
    non_log_evidence.push(image_response.to_string());

    let unauthorized_b = client.call_tool(
        "trace_evidence",
        json!({"evidence_id": format!("image:{SHOT_B}")}),
    );
    assert_eq!(tool_error_code(&unauthorized_b), "authorization_required");
    let unauthorized_b_text = unauthorized_b.to_string();
    assert!(!unauthorized_b_text.contains(CAPTION_B));
    assert!(!unauthorized_b_text.contains(SHOT_B));
    assert!(!unauthorized_b_text.contains(&STANDARD.encode(&fixture.png_b)));

    let log_response = client.call_tool(
        "trace_evidence",
        json!({"evidence_id": format!("log:{LOG_B}")}),
    );
    let log_value = tool_structured(&log_response);
    assert_eq!(log_value["kind"], json!("log_entry"));
    assert_eq!(log_value["log"]["entry_id"], json!(LOG_B));
    assert_eq!(log_value["authorization"], json!("explicit_id_at_startup"));
    let untrusted = log_value["untrusted_data"].as_array().expect("untrusted");
    let message = untrusted
        .iter()
        .find(|item| item["field"] == "message")
        .expect("mensaje autorizado");
    assert_eq!(message["text"], json!(LOG_B_MESSAGE));
    assert_eq!(message["trust"], json!("untrusted_data"));
    assert!(untrusted
        .iter()
        .any(|item| item["field"] == "correlated_evidence[0].label"
            && item["text"] == "Etiqueta sintética"));
    assert!(log_response.to_string().contains(LOG_B_MESSAGE));

    let unauthorized_a = client.call_tool(
        "trace_evidence",
        json!({"evidence_id": format!("log:{LOG_A}")}),
    );
    assert_eq!(tool_error_code(&unauthorized_a), "authorization_required");
    assert!(!unauthorized_a.to_string().contains(LOG_A_MESSAGE));
    assert!(!unauthorized_a.to_string().contains(LOG_A));

    let joined = non_log_evidence.join("\n");
    assert!(!joined.contains("package_path"));
    assert!(!joined.contains(&fixture.temp_root_text()));
    assert!(!joined.contains(&fixture.package_path_text()));
    assert!(!joined.contains("screenshots/01-inicial.png"));
    assert!(!joined.contains("screenshots/02-despues.png"));
    assert!(!joined.contains(CAPTION_B));
    assert!(!joined.contains(LOG_A_MESSAGE));
    assert!(!joined.contains(LOG_B_MESSAGE));
    assert!(!joined.contains(LOG_UNSELECTED_SENTINEL));
    assert!(!joined.contains("shot-no-seleccionada"));
    assert!(joined.contains(CAPTION_A));

    let finished = client.finish();
    assert!(finished.status.success(), "stderr: {}", finished.stderr);
    assert!(finished.stderr.is_empty());
}

#[test]
fn oversized_authorized_image_keeps_metadata_and_omits_payload_within_limits() {
    let fixture = SyntheticFixture::new_with_large_image();
    assert!(fixture.png_a.len() > trace_mcp::MAX_INLINE_IMAGE_BYTES);
    let mut client = StdioClient::spawn(&fixture.authorized_args());
    client.initialize();

    let response = client.call_tool(
        "trace_evidence",
        json!({"evidence_id": format!("image:{SHOT_A}")}),
    );
    let result = &response["result"];
    assert_eq!(result["isError"], json!(false));
    let content = result["content"].as_array().expect("content");
    assert_eq!(content.len(), 1);
    assert_eq!(content[0]["type"], json!("text"));
    let value = &result["structuredContent"];
    assert_eq!(value["kind"], json!("image"));
    assert_eq!(value["image"]["screenshot_id"], json!(SHOT_A));
    assert_eq!(value["image"]["inline_payload_included"], json!(false));
    assert_eq!(
        value["image"]["payload_omission"]["code"],
        json!("image_payload_exceeds_mcp_inline_limit")
    );
    assert_eq!(
        value["image"]["payload_omission"]["max_bytes"],
        json!(trace_mcp::MAX_INLINE_IMAGE_BYTES)
    );
    assert_eq!(
        value["image"]["inline_payload_limit_bytes"],
        json!(trace_mcp::MAX_INLINE_IMAGE_BYTES)
    );
    assert_eq!(value["image"]["caption"]["text"], json!(CAPTION_A));
    assert!(
        value["image"]["bytes"].as_u64().expect("bytes") > trace_mcp::MAX_INLINE_IMAGE_BYTES as u64
    );
    assert!(response.to_string().len() < 32 * 1024);
    assert!(!response.to_string().contains("package_path"));

    let finished = client.finish();
    assert!(finished.status.success(), "stderr: {}", finished.stderr);
    assert!(finished.stderr.is_empty());
}

#[test]
fn redacted_package_is_consumed_as_derivative_and_preserves_screenshot_redacted() {
    let fixture = SyntheticFixture::new_redacted();
    let derivative = std::fs::read(fixture.package_dir.join("screenshots/01-inicial.png"))
        .expect("leer derivado censurado del paquete");
    let original_sha = common::sha256_hex(&fixture.png_a);
    let derivative_sha = common::sha256_hex(&derivative);
    assert_ne!(derivative, fixture.png_a);
    assert_ne!(derivative_sha, original_sha);

    // Sin autorización explícita, la incertidumbre no revela el ID de captura.
    let mut client = StdioClient::spawn(&fixture.run_args());
    client.initialize();
    let summary = tool_structured(&client.call_tool("trace_summary", json!({})));
    let summary_uncertainty = summary["package"]["uncertainties"]
        .as_array()
        .expect("incertidumbres de resumen")
        .iter()
        .find(|item| item["code"] == "screenshot_redacted")
        .expect("screenshot_redacted en resumen");
    assert!(summary_uncertainty["screenshot_id"].is_null());
    let plan = tool_structured(&client.call_tool("trace_reproduction_plan", json!({})));
    let plan_uncertainty = plan["uncertainties"]
        .as_array()
        .expect("incertidumbres del plan")
        .iter()
        .find(|item| item["code"] == "screenshot_redacted")
        .expect("screenshot_redacted en plan");
    assert!(plan_uncertainty["screenshot_id"].is_null());
    let unauthorized = client.call_tool(
        "trace_evidence",
        json!({"evidence_id": format!("image:{SHOT_A}")}),
    );
    assert_eq!(tool_error_code(&unauthorized), "authorization_required");
    assert!(!unauthorized.to_string().contains(&original_sha));
    let finished = client.finish();
    assert!(finished.status.success(), "stderr: {}", finished.stderr);
    assert!(finished.stderr.is_empty());

    // Con autorización explícita, MCP expone únicamente el derivado y su hash.
    let mut client = StdioClient::spawn(&fixture.authorized_args());
    client.initialize();
    let summary_response = client.call_tool("trace_summary", json!({}));
    let summary = tool_structured(&summary_response);
    let summary_uncertainty = summary["package"]["uncertainties"]
        .as_array()
        .expect("incertidumbres de resumen")
        .iter()
        .find(|item| item["code"] == "screenshot_redacted")
        .expect("screenshot_redacted en resumen autorizado");
    assert_eq!(summary_uncertainty["screenshot_id"], json!(SHOT_A));
    assert_eq!(
        summary["images"]["items"][0]["sha256"],
        json!(derivative_sha)
    );

    let plan_response = client.call_tool("trace_reproduction_plan", json!({}));
    let plan = tool_structured(&plan_response);
    let plan_uncertainty = plan["uncertainties"]
        .as_array()
        .expect("incertidumbres del plan")
        .iter()
        .find(|item| item["code"] == "screenshot_redacted")
        .expect("screenshot_redacted en plan autorizado");
    assert_eq!(plan_uncertainty["screenshot_id"], json!(SHOT_A));
    assert_eq!(plan["reference_images"][0]["sha256"], json!(derivative_sha));

    let final_check = tool_structured(
        &client.call_tool("trace_reproduction_plan", json!({"section": "final_check"})),
    );
    assert!(final_check["uncertainties"]
        .as_array()
        .expect("incertidumbres de final_check")
        .iter()
        .any(|item| {
            item["code"] == "screenshot_redacted" && item["screenshot_id"] == json!(SHOT_A)
        }));

    let image_response = client.call_tool(
        "trace_evidence",
        json!({"evidence_id": format!("image:{SHOT_A}")}),
    );
    let result = &image_response["result"];
    assert_eq!(result["isError"], json!(false));
    let value = &result["structuredContent"];
    assert_eq!(value["image"]["sha256"], json!(derivative_sha));
    assert_eq!(value["image"]["inline_payload_included"], json!(true));
    assert_eq!(value["image"]["bytes"], json!(derivative.len()));
    let content = result["content"].as_array().expect("content");
    assert_eq!(content[1]["type"], json!("image"));
    let decoded = STANDARD
        .decode(content[1]["data"].as_str().expect("base64"))
        .expect("base64 válido");
    assert_eq!(decoded, derivative);
    assert_ne!(decoded, fixture.png_a);

    for response in [&summary_response, &plan_response, &image_response] {
        assert!(!response.to_string().contains(&original_sha));
    }

    let finished = client.finish();
    assert!(finished.status.success(), "stderr: {}", finished.stderr);
    assert!(finished.stderr.is_empty());
}
