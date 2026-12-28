mod common;

use std::ffi::OsString;
use std::fs;
use std::time::Duration;

use common::{
    first_text, run_cli, tool_error_code, tool_structured, StdioClient, SyntheticFixture, SHOT_A,
};
use serde_json::json;

#[test]
fn stdio_handshake_lists_tools_and_answers_queries() {
    let fixture = SyntheticFixture::new();
    let mut client = StdioClient::spawn(&fixture.authorized_args());

    let init = client.initialize();
    let result = &init["result"];
    assert_eq!(result["protocolVersion"], json!("2025-11-25"));
    assert_eq!(result["serverInfo"]["name"], json!("trace-mcp"));
    assert!(result["capabilities"].get("tools").is_some());
    let instructions = result["instructions"].as_str().expect("instructions");
    assert!(instructions.contains("solo lectura"));
    assert!(!instructions.contains(&fixture.temp_root_text()));

    let listed = client.list_tools();
    let tools = listed["result"]["tools"].as_array().expect("tools");
    let names: Vec<&str> = tools
        .iter()
        .map(|tool| tool["name"].as_str().expect("nombre"))
        .collect();
    assert_eq!(
        names,
        vec![
            "trace_summary",
            "trace_steps",
            "trace_evidence",
            "trace_reproduction_plan"
        ]
    );
    for tool in tools {
        assert_eq!(tool["annotations"]["readOnlyHint"], json!(true));
        assert_eq!(tool["annotations"]["destructiveHint"], json!(false));
        assert_eq!(tool["annotations"]["idempotentHint"], json!(true));
        assert_eq!(tool["annotations"]["openWorldHint"], json!(false));
        assert_eq!(tool["inputSchema"]["type"], json!("object"));
        assert_eq!(tool["inputSchema"]["additionalProperties"], json!(false));
        let properties = tool["inputSchema"]["properties"]
            .as_object()
            .expect("properties");
        for forbidden in ["path", "package", "package_path", "root", "cwd", "command"] {
            assert!(!properties.contains_key(forbidden), "{}", tool["name"]);
        }
    }

    let summary = client.call_tool("trace_summary", json!({}));
    let summary_value = tool_structured(&summary);
    assert_eq!(summary_value["schema"], json!("trace-mcp-summary"));
    assert_eq!(summary_value["images"]["authorized"], json!(1));
    assert_eq!(summary_value["logs"]["authorized"], json!(1));
    assert!(!summary.to_string().contains("package_path"));

    let steps = client.call_tool("trace_steps", json!({}));
    let steps_value = tool_structured(&steps);
    assert_eq!(steps_value["schema"], json!("trace-mcp-steps"));
    assert_eq!(steps_value["returned"], json!(6));
    assert_eq!(steps_value["steps"].as_array().map(Vec::len), Some(6));

    let evidence = client.call_tool(
        "trace_evidence",
        json!({"evidence_id": "event:step-000003"}),
    );
    let evidence_value = tool_structured(&evidence);
    assert_eq!(evidence_value["schema"], json!("trace-mcp-evidence"));
    assert_eq!(evidence_value["evidence_id"], json!("event:step-000003"));
    assert_eq!(evidence_value["step"]["source"]["kind"], json!("click"));

    let plan = client.call_tool("trace_reproduction_plan", json!({}));
    let plan_value = tool_structured(&plan);
    assert_eq!(plan_value["schema"], json!("trace-repro-plan"));
    assert_eq!(plan_value["execution"]["auto_execute"], json!(false));
    assert_eq!(
        plan_value["execution"]["requires_human_authorization"],
        json!(true)
    );
    assert_eq!(plan_value["steps"].as_array().map(Vec::len), Some(6));
    assert!(!plan.to_string().contains("package_path"));

    let finished = client.finish();
    assert!(finished.status.success(), "stderr: {}", finished.stderr);
    assert!(finished.stderr.is_empty(), "stderr: {}", finished.stderr);
    assert!(!finished
        .stdout_lines
        .iter()
        .any(|line| line.trim().is_empty()));
}

#[test]
fn stdio_errors_are_bounded_and_do_not_echo_inputs() {
    let fixture = SyntheticFixture::new();
    let mut client = StdioClient::spawn(&fixture.run_args());
    client.initialize();

    let unknown = client.call_tool("trace_rm_rf_SECRETO", json!({}));
    assert_eq!(unknown["error"]["code"], json!(-32602));
    assert_eq!(unknown["error"]["message"], json!("unknown_tool"));
    assert!(!unknown.to_string().contains("trace_rm_rf_SECRETO"));

    client.send_value(&json!({
        "jsonrpc": "2.0",
        "id": 700,
        "method": "tools/call",
        "params": {
            "name": "trace_steps",
            "arguments": ["SECRETO_ARGUMENTO"]
        }
    }));
    let malformed = client.recv_json(Duration::from_secs(15));
    assert_eq!(malformed["id"], json!(700));
    assert!(malformed.get("error").is_some(), "respuesta: {malformed}");
    assert!(!malformed.to_string().contains("SECRETO_ARGUMENTO"));
    assert!(malformed.to_string().len() < 1024);

    let invalid_args = client.call_tool(
        "trace_summary",
        json!({"path": "C:\\SECRETO\\paquete", "package": "C:\\SECRETO\\otro"}),
    );
    assert_eq!(tool_error_code(&invalid_args), "invalid_arguments");
    assert!(!invalid_args.to_string().contains("SECRETO"));
    assert!(first_text(&invalid_args).len() < 512);

    let invalid_selector = client.call_tool(
        "trace_evidence",
        json!({"evidence_id": "image:..\\..\\SECRETO.txt"}),
    );
    assert_eq!(tool_error_code(&invalid_selector), "invalid_selector");
    assert!(!invalid_selector.to_string().contains("SECRETO"));

    for (arguments, expected) in [
        (json!({"limit": 0}), "invalid_limit"),
        (json!({"limit": 26}), "invalid_limit"),
        (json!({"offset": 7}), "offset_out_of_range"),
        (json!({"offset": -1}), "invalid_arguments"),
        (json!({"kind": "SECRETO"}), "invalid_arguments"),
        (json!({"bug_marked_only": "sí"}), "invalid_arguments"),
        (json!({"unknown": true}), "invalid_arguments"),
    ] {
        let response = client.call_tool("trace_steps", arguments);
        assert_eq!(tool_error_code(&response), expected);
        assert!(!response.to_string().contains("SECRETO"));
        assert!(first_text(&response).len() < 512);
    }

    let bad_plan = client.call_tool(
        "trace_reproduction_plan",
        json!({"section": "overview", "offset": 0}),
    );
    assert_eq!(tool_error_code(&bad_plan), "invalid_arguments");

    let bad_section = client.call_tool("trace_reproduction_plan", json!({"section": "SECRETO"}));
    assert_eq!(tool_error_code(&bad_section), "invalid_arguments");
    assert!(!bad_section.to_string().contains("SECRETO"));

    let finished = client.finish();
    assert!(finished.status.success(), "stderr: {}", finished.stderr);
    assert!(finished.stderr.is_empty());
}

#[test]
fn stdio_rejects_oversized_request_lines_and_keeps_serving() {
    let fixture = SyntheticFixture::new();
    let mut client = StdioClient::spawn(&fixture.run_args());
    client.initialize();

    let padding = "a".repeat(trace_mcp::MAX_REQUEST_LINE_BYTES + 1024);
    let oversized = json!({
        "jsonrpc": "2.0",
        "id": 900,
        "method": "ping",
        "params": {"pad": padding}
    });
    client.send_raw(&oversized.to_string());
    let error = client.recv_json(Duration::from_secs(15));
    assert_eq!(error["id"], json!(900));
    assert_eq!(error["error"]["code"], json!(-32600));
    assert!(error["error"]["message"].as_str().map_or(0, str::len) < 128);

    let listed = client.list_tools();
    assert_eq!(listed["result"]["tools"].as_array().map(Vec::len), Some(4));
    let finished = client.finish();
    assert!(finished.status.success(), "stderr: {}", finished.stderr);
    assert!(finished.stderr.is_empty());
}

#[test]
fn startup_validates_package_and_reports_static_errors_without_paths_or_ids() {
    let fixture = SyntheticFixture::new();
    let root = fixture.temp_root_text();

    let missing_package = run_cli(&[OsString::from("--help")]);
    assert!(missing_package.status.success());
    let help = String::from_utf8_lossy(&missing_package.stdout);
    assert!(help.contains("--package"));
    assert!(help.contains("--allow-image"));
    assert!(help.contains("--allow-log"));
    assert!(missing_package.stderr.is_empty());

    let version = run_cli(&[OsString::from("--version")]);
    assert!(version.status.success());
    assert!(String::from_utf8_lossy(&version.stdout).contains("trace-mcp 0.1.0"));

    let no_args = run_cli(&[]);
    assert_eq!(no_args.status.code(), Some(2));
    assert!(no_args.stdout.is_empty());
    let stderr = String::from_utf8_lossy(&no_args.stderr);
    assert!(stderr.contains("missing_package"));
    assert!(stderr.len() < 512);

    let missing = fixture.temp_root().join("NO_EXISTE_SECRETO");
    let missing_text = missing.to_string_lossy().into_owned();
    let output = run_cli(&[OsString::from("--package"), missing.into_os_string()]);
    assert_eq!(output.status.code(), Some(1));
    assert!(output.stdout.is_empty());
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(stderr.contains("invalid_package_root"));
    assert!(!stderr.contains(&root));
    assert!(!stderr.contains(&missing_text));
    assert!(!stderr.contains("NO_EXISTE_SECRETO"));
    assert!(stderr.len() < 512);

    let unknown_id = "ID_INVENTADO_SECRETO";
    let output = run_cli(&[
        OsString::from("--package"),
        fixture.package_arg(),
        OsString::from("--allow-image"),
        OsString::from(unknown_id),
    ]);
    assert_eq!(output.status.code(), Some(1));
    assert!(output.stdout.is_empty());
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(stderr.contains("unknown_selected_image"));
    assert!(!stderr.contains(unknown_id));
    assert!(!stderr.contains(&root));
    assert!(stderr.len() < 512);

    let duplicate = run_cli(&[
        OsString::from("--package"),
        fixture.package_arg(),
        OsString::from("--allow-image"),
        OsString::from(SHOT_A),
        OsString::from("--allow-image"),
        OsString::from(SHOT_A),
    ]);
    assert_eq!(duplicate.status.code(), Some(1));
    let stderr = String::from_utf8_lossy(&duplicate.stderr);
    assert!(stderr.contains("duplicate_selected_image"));
    assert!(!stderr.contains(SHOT_A));
    assert!(!stderr.contains(&root));

    let output = run_cli(&[
        OsString::from("--package"),
        fixture.package_arg(),
        OsString::from("--allow-log"),
        OsString::from("log-que-no-existe"),
    ]);
    assert_eq!(output.status.code(), Some(1));
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(stderr.contains("unknown_selected_log"));
    assert!(!stderr.contains("log-que-no-existe"));
    assert!(!stderr.contains(&root));

    let invalid_utf8_value = OsString::from("--allow-log=");
    let output = run_cli(&[
        OsString::from("--package"),
        fixture.package_arg(),
        invalid_utf8_value,
    ]);
    assert_eq!(output.status.code(), Some(2));
    assert!(String::from_utf8_lossy(&output.stderr).contains("empty_option_value"));
}

#[test]
fn startup_reuses_trace_analysis_integrity_validation() {
    let fixture = SyntheticFixture::new();
    let steps_path = fixture.package_dir.join("steps.json");
    let mut bytes = fs::read(&steps_path).expect("leer steps.json sintético");
    bytes.push(b'\n');
    fs::write(&steps_path, bytes).expect("alterar steps.json sintético");

    let output = run_cli(&[
        OsString::from("--package"),
        fixture.package_arg(),
        OsString::from("--allow-image"),
        OsString::from(SHOT_A),
    ]);
    assert_eq!(output.status.code(), Some(1));
    assert!(output.stdout.is_empty());
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(
        stderr.contains("manifest_size_mismatch"),
        "stderr: {stderr}"
    );
    assert!(!stderr.contains(&fixture.temp_root_text()));
    assert!(!stderr.contains("steps.json"));
    assert!(stderr.len() < 512);
}
