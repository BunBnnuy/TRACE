mod common;

use common::{
    first_text, tool_error_code, tool_structured, StdioClient, SyntheticFixture, BUG_NOTE,
    EXPECTED_TEXT, LOG_B, MARKER_START_LABEL, OBSERVED_TEXT, SHOT_A,
};
use serde_json::{json, Value};

fn step_ids(value: &Value) -> Vec<&str> {
    value["steps"]
        .as_array()
        .expect("steps")
        .iter()
        .map(|step| step["source"]["step_id"].as_str().expect("step_id"))
        .collect()
}

#[test]
fn steps_tool_paginates_filters_and_rejects_bad_ranges() {
    let fixture = SyntheticFixture::new();
    let mut client = StdioClient::spawn(&fixture.run_args());
    client.initialize();

    let all = tool_structured(&client.call_tool("trace_steps", json!({})));
    assert_eq!(all["schema"], json!("trace-mcp-steps"));
    assert_eq!(all["plan_complete"], json!(true));
    assert_eq!(all["source_steps_total"], json!(6));
    assert_eq!(all["filtered_total"], json!(6));
    assert_eq!(all["returned"], json!(6));
    assert_eq!(all["offset"], json!(0));
    assert_eq!(all["limit"], json!(10));
    assert_eq!(all["has_more"], json!(false));
    assert_eq!(all["next_offset"], Value::Null);
    assert_eq!(
        step_ids(&all),
        vec![
            "step-000001",
            "step-000002",
            "step-000003",
            "step-000004",
            "step-000005",
            "step-000006"
        ]
    );

    let page = tool_structured(&client.call_tool("trace_steps", json!({"offset": 2, "limit": 2})));
    assert_eq!(page["returned"], json!(2));
    assert_eq!(page["has_more"], json!(true));
    assert_eq!(page["next_offset"], json!(4));
    assert_eq!(step_ids(&page), vec!["step-000003", "step-000004"]);

    let tail = tool_structured(&client.call_tool("trace_steps", json!({"offset": 4, "limit": 25})));
    assert_eq!(tail["returned"], json!(2));
    assert_eq!(tail["has_more"], json!(false));
    assert_eq!(step_ids(&tail), vec!["step-000005", "step-000006"]);

    let empty_page = tool_structured(&client.call_tool("trace_steps", json!({"offset": 6})));
    assert_eq!(empty_page["returned"], json!(0));
    assert_eq!(empty_page["steps"], json!([]));
    assert_eq!(empty_page["has_more"], json!(false));

    let clicks = tool_structured(&client.call_tool("trace_steps", json!({"kind": "click"})));
    assert_eq!(clicks["filtered_total"], json!(2));
    assert_eq!(step_ids(&clicks), vec!["step-000003", "step-000005"]);

    let bugs = tool_structured(&client.call_tool("trace_steps", json!({"bug_marked_only": true})));
    assert_eq!(bugs["filtered_total"], json!(1));
    assert_eq!(step_ids(&bugs), vec!["step-000003"]);
    assert_eq!(bugs["steps"][0]["source"]["bug_marked"], json!(true));
    assert_eq!(bugs["steps"][0]["tester_note"]["text"], json!(BUG_NOTE));
    assert_eq!(
        bugs["steps"][0]["tester_note"]["trust"],
        json!("untrusted_data")
    );

    let none = tool_structured(&client.call_tool(
        "trace_steps",
        json!({"kind": "screenshot", "bug_marked_only": true}),
    ));
    assert_eq!(none["filtered_total"], json!(0));
    assert_eq!(none["returned"], json!(0));

    for (arguments, code) in [
        (json!({"offset": 7}), "offset_out_of_range"),
        (json!({"kind": "click", "offset": 3}), "offset_out_of_range"),
        (json!({"limit": 0}), "invalid_limit"),
        (json!({"limit": 26}), "invalid_limit"),
        (json!({"offset": "1"}), "invalid_arguments"),
        (json!({"limit": -1}), "invalid_arguments"),
        (json!({"kind": "bogus"}), "invalid_arguments"),
        (json!({"bug_marked_only": 1}), "invalid_arguments"),
        (json!({"root": "C:\\SECRETO"}), "invalid_arguments"),
    ] {
        let response = client.call_tool("trace_steps", arguments);
        assert_eq!(tool_error_code(&response), code);
        assert!(!response.to_string().contains("SECRETO"));
        assert!(first_text(&response).len() < 512);
    }

    let finished = client.finish();
    assert!(finished.status.success(), "stderr: {}", finished.stderr);
    assert!(finished.stderr.is_empty());
}

#[test]
fn evidence_resolves_exact_selectors_and_rejects_others() {
    let fixture = SyntheticFixture::new();
    let mut client = StdioClient::spawn(&fixture.authorized_args());
    client.initialize();

    let marker = tool_structured(&client.call_tool(
        "trace_evidence",
        json!({"evidence_id": "event:step-000001"}),
    ));
    assert_eq!(marker["kind"], json!("timeline_event"));
    assert_eq!(marker["selector_kind"], json!("event"));
    assert_eq!(marker["authorization"], json!("not_required"));
    assert_eq!(
        marker["step"]["data"]["label"]["text"],
        json!(MARKER_START_LABEL)
    );
    assert_eq!(
        marker["step"]["data"]["label"]["trust"],
        json!("untrusted_data")
    );

    let click = tool_structured(&client.call_tool(
        "trace_evidence",
        json!({"evidence_id": "event:step-000003"}),
    ));
    assert_eq!(click["step"]["data"]["kind"], json!("click"));
    assert_eq!(click["step"]["tester_note"]["text"], json!(BUG_NOTE));

    let expected = tool_structured(&client.call_tool(
        "trace_evidence",
        json!({"evidence_id": "annotation:expected"}),
    ));
    assert_eq!(expected["kind"], json!("tester_annotation"));
    assert_eq!(expected["trust"], json!("untrusted_data"));
    assert_eq!(expected["untrusted_data"].as_array().map(Vec::len), Some(1));
    assert_eq!(expected["untrusted_data"][0]["text"], json!(EXPECTED_TEXT));

    let observed = tool_structured(&client.call_tool(
        "trace_evidence",
        json!({"evidence_id": "annotation:observed"}),
    ));
    assert_eq!(observed["untrusted_data"][0]["text"], json!(OBSERVED_TEXT));

    let image = tool_structured(&client.call_tool(
        "trace_evidence",
        json!({"evidence_id": format!("image:{SHOT_A}")}),
    ));
    assert_eq!(image["evidence_id"], json!(format!("image:{SHOT_A}")));
    assert_eq!(image["image"]["media_type"], json!("image/png"));
    assert_eq!(image["image"]["width"], json!(4));
    assert_eq!(image["image"]["height"], json!(3));

    let log = tool_structured(&client.call_tool(
        "trace_evidence",
        json!({"evidence_id": format!("log:{LOG_B}")}),
    ));
    assert_eq!(log["evidence_id"], json!(format!("log:{LOG_B}")));
    assert_eq!(log["log"]["level"], json!("warning"));
    assert_eq!(log["log"]["source_id"], json!("source-01"));

    for (selector, expected_code) in [
        ("event:step-999999", "evidence_not_found"),
        ("event:step-000000", "evidence_not_found"),
        ("event:not-a-step", "evidence_not_found"),
        ("image:shot-despues", "authorization_required"),
        ("image:no-existe", "authorization_required"),
        ("log:entry-10-aaaaaaaaaaaaaaaa", "authorization_required"),
        ("log:no-existe", "authorization_required"),
        ("annotation:otra", "evidence_not_found"),
    ] {
        let response = client.call_tool("trace_evidence", json!({"evidence_id": selector}));
        assert_eq!(
            tool_error_code(&response),
            expected_code,
            "selector {selector}"
        );
        let suffix = selector
            .split_once(':')
            .map(|(_, suffix)| suffix)
            .unwrap_or(selector);
        assert!(!response.to_string().contains(suffix));
        assert!(first_text(&response).len() < 512);
    }

    for selector in [
        "",
        "event",
        "event:",
        "event:../secreto",
        "event:step-000001:extra",
        "image:C:\\SECRETO\\foto.png",
        "image:shot-inicial/../x",
        "file:shot-inicial",
        "annotation:../expected",
    ] {
        let response = client.call_tool("trace_evidence", json!({"evidence_id": selector}));
        assert_eq!(
            tool_error_code(&response),
            "invalid_selector",
            "selector {selector}"
        );
        assert!(!response.to_string().contains("SECRETO"));
        assert!(first_text(&response).len() < 512);
    }

    let missing = client.call_tool("trace_evidence", json!({}));
    assert_eq!(tool_error_code(&missing), "invalid_arguments");
    let wrong_type = client.call_tool("trace_evidence", json!({"evidence_id": 7}));
    assert_eq!(tool_error_code(&wrong_type), "invalid_arguments");
    let extra = client.call_tool(
        "trace_evidence",
        json!({"evidence_id": "event:step-000001", "path": "C:\\SECRETO"}),
    );
    assert_eq!(tool_error_code(&extra), "invalid_arguments");
    assert!(!extra.to_string().contains("SECRETO"));

    let finished = client.finish();
    assert!(finished.status.success(), "stderr: {}", finished.stderr);
    assert!(finished.stderr.is_empty());
}

#[test]
fn reproduction_plan_sections_are_bounded_and_consistent() {
    let fixture = SyntheticFixture::new();
    let mut client = StdioClient::spawn(&fixture.authorized_args());
    client.initialize();

    let full = tool_structured(&client.call_tool("trace_reproduction_plan", json!({})));
    assert_eq!(full["schema"], json!("trace-repro-plan"));
    assert_eq!(full["schema_version"], json!("1"));
    assert_eq!(full["execution"]["mode"], json!("declarative_only"));
    assert_eq!(full["execution"]["auto_execute"], json!(false));
    assert_eq!(
        full["execution"]["requires_human_authorization"],
        json!(true)
    );
    assert_eq!(full["execution"]["generates_executable_code"], json!(false));
    assert_eq!(full["steps"].as_array().map(Vec::len), Some(6));
    assert_eq!(full["reference_images"].as_array().map(Vec::len), Some(1));

    let overview = tool_structured(
        &client.call_tool("trace_reproduction_plan", json!({"section": "overview"})),
    );
    assert_eq!(overview["schema"], json!("trace-repro-plan-view"));
    assert_eq!(overview["section"], json!("overview"));
    assert_eq!(overview["plan"]["schema"], json!("trace-repro-plan"));
    assert!(overview["plan"].get("steps").is_none());
    assert!(overview["plan"].get("reference_images").is_none());
    assert_eq!(overview["plan"]["execution"]["auto_execute"], json!(false));

    let page = tool_structured(&client.call_tool(
        "trace_reproduction_plan",
        json!({"section": "steps", "offset": 1, "limit": 2}),
    ));
    assert_eq!(page["schema"], json!("trace-repro-plan-view"));
    assert_eq!(page["section"], json!("steps"));
    assert_eq!(step_ids(&page), vec!["step-000002", "step-000003"]);
    assert_eq!(page["pagination"]["offset"], json!(1));
    assert_eq!(page["pagination"]["limit"], json!(2));
    assert_eq!(page["pagination"]["total"], json!(6));
    assert_eq!(page["pagination"]["returned"], json!(2));
    assert_eq!(page["pagination"]["has_more"], json!(true));
    assert_eq!(page["pagination"]["next_offset"], json!(3));
    assert_eq!(page["plan"]["schema"], json!("trace-repro-plan"));

    let references = tool_structured(
        &client.call_tool("trace_reproduction_plan", json!({"section": "references"})),
    );
    assert_eq!(references["section"], json!("references"));
    assert_eq!(
        references["reference_images"].as_array().map(Vec::len),
        Some(1)
    );
    assert_eq!(
        references["reference_images"][0]["screenshot_id"],
        json!(SHOT_A)
    );
    assert!(references["reference_images"][0]
        .get("package_path")
        .is_none());
    assert!(references["omissions"].as_array().is_some_and(|items| items
        .iter()
        .any(|item| { item["code"] == "reference_images_withheld_by_mcp" && item["count"] == 1 })));

    let final_check = tool_structured(
        &client.call_tool("trace_reproduction_plan", json!({"section": "final_check"})),
    );
    assert_eq!(final_check["section"], json!("final_check"));
    assert_eq!(
        final_check["final_check"]["execution_status"],
        json!("not_executed")
    );
    assert_eq!(
        final_check["final_check"]["comparison_required"],
        json!(true)
    );
    assert_eq!(
        final_check["final_check"]["expected_result"]["text"],
        json!(EXPECTED_TEXT)
    );
    assert_eq!(
        final_check["final_check"]["observed_result"]["text"],
        json!(OBSERVED_TEXT)
    );
    assert!(final_check["uncertainties"].is_array());
    assert!(final_check["omissions"].is_array());

    for (arguments, code) in [
        (
            json!({"section": "overview", "offset": 0}),
            "invalid_arguments",
        ),
        (
            json!({"section": "references", "limit": 5}),
            "invalid_arguments",
        ),
        (
            json!({"section": "final_check", "limit": 1}),
            "invalid_arguments",
        ),
        (json!({"section": "full", "offset": 0}), "invalid_arguments"),
        (json!({"section": "steps", "limit": 0}), "invalid_limit"),
        (json!({"section": "steps", "limit": 26}), "invalid_limit"),
        (
            json!({"section": "steps", "offset": 7}),
            "offset_out_of_range",
        ),
        (json!({"section": "everything"}), "invalid_arguments"),
        (
            json!({"section": "steps", "offset": -1}),
            "invalid_arguments",
        ),
        (json!({"unknown": true}), "invalid_arguments"),
    ] {
        let response = client.call_tool("trace_reproduction_plan", arguments);
        assert_eq!(tool_error_code(&response), code);
        assert!(first_text(&response).len() < 512);
    }

    let finished = client.finish();
    assert!(finished.status.success(), "stderr: {}", finished.stderr);
    assert!(finished.stderr.is_empty());
}
