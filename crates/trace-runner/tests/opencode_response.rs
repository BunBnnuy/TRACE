mod common;

use serde_json::{json, Value};
use trace_analysis::{AnalysisRequest, IncidentPackage};
use trace_runner::{
    interpret_messages_response, parse_prompt_response, parse_session_response, ApprovedAnalysis,
    OpenCodeTurn, RunnerError, OPENCODE_HTTP_MAX_ASSISTANT_PARTS,
    OPENCODE_HTTP_MAX_ASSISTANT_TEXT_BYTES, OPENCODE_HTTP_MAX_MESSAGES_RESPONSE_BYTES,
    OPENCODE_HTTP_MAX_PROMPT_RESPONSE_BYTES, OPENCODE_HTTP_MAX_SESSION_RESPONSE_BYTES,
};

use common::*;

const SESSION_ID: &str = "ses_sintetica01";
const TURN_ID: &str = "msg_usuario_sintetico01";
const IDLE_ID: &str = "msg_idle_sintetico01";
const ASSISTANT_ID: &str = "msg_asistente_sintetico01";
const EVIDENCE_IMAGE: &str = "image:shot-inicial";
const EVIDENCE_LOG: &str = "log:entry-10-aaaaaaaaaaaaaaaa";
const SECRET_MARKER: &str = "SECRET_SENTINEL_NO_DEBE_FILTRARSE";
const PROVIDER_ID: &str = "poc-local";
const MODEL_ID: &str = "poc-model";

const FORBIDDEN: &[&str] = &[
    SESSION_ID,
    TURN_ID,
    IDLE_ID,
    ASSISTANT_ID,
    SECRET_MARKER,
    EVIDENCE_IMAGE,
    EVIDENCE_LOG,
    "Resumen sintético válido",
    "La captura muestra",
    "iVBOR",
    PROVIDER_ID,
    MODEL_ID,
];

fn synthetic_approved() -> (TempDir, ApprovedAnalysis) {
    let temp = TempDir::new("opencode-response");
    let package_dir = base_v02_with_logs_export(
        &temp,
        &["shot-inicial"],
        &["entry-10-aaaaaaaaaaaaaaaa"],
        "El botón debía guardar",
        "El botón no guardó",
    );
    let package = IncidentPackage::open(&package_dir).expect("abrir paquete sintético");
    let request = AnalysisRequest::new()
        .with_screenshot("shot-inicial")
        .with_log_entry("entry-10-aaaaaaaaaaaaaaaa");
    let preview = package
        .prepare_model_input(&request)
        .expect("vista previa sintética");
    let approved = ApprovedAnalysis::approve(preview).expect("aprobar vista previa");
    (temp, approved)
}

fn valid_response_json() -> String {
    json!({
        "summary": "Resumen sintético válido",
        "findings": [
            {
                "statement": "La captura muestra el estado inicial",
                "kind": "observation",
                "evidence_ids": [EVIDENCE_IMAGE]
            },
            {
                "statement": "El registro confirma el inicio",
                "kind": "observation",
                "evidence_ids": [EVIDENCE_LOG]
            }
        ],
        "limitations": ["Prueba sintética"]
    })
    .to_string()
}

fn session_body() -> Vec<u8> {
    serde_json::to_vec(&json!({
        "data": {
            "id": SESSION_ID,
            "agent": "trace-analysis",
            "model": {"providerID": PROVIDER_ID, "id": MODEL_ID}
        }
    }))
    .expect("sesión JSON")
}

fn prompt_body(session_id: &str, turn_id: &str) -> Vec<u8> {
    serde_json::to_vec(&json!({
        "data": {
            "id": turn_id,
            "sessionID": session_id,
            "type": "user",
            "role": "user",
            "delivery": "steer",
            "time": {"created": 1},
            "text": "Prompt sintético con contenido no libre",
            "files": [{
                "uri": "data:image/png;base64,iVBORw0KGgo=",
                "name": "shot-inicial.png",
                "description": "evidence_id=image:shot-inicial"
            }]
        }
    }))
    .expect("prompt JSON")
}

fn idle_item() -> Value {
    json!({
        "id": IDLE_ID,
        "time": {"created": 5},
        "type": "idle",
        "outcome": "succeeded"
    })
}

fn assistant_item(text: &str) -> Value {
    json!({
        "id": ASSISTANT_ID,
        "time": {"created": 2, "completed": 4},
        "type": "assistant",
        "agent": "trace-analysis",
        "model": {
            "providerID": PROVIDER_ID,
            "id": MODEL_ID,
            "variant": "default"
        },
        "content": [{"type": "text", "text": text}],
        "finish": "stop"
    })
}

fn user_item() -> Value {
    json!({
        "id": TURN_ID,
        "time": {"created": 1},
        "type": "user",
        "text": "Prompt sintético con contenido no libre",
        "files": [{
            "uri": "data:image/png;base64,iVBORw0KGgo=",
            "name": "shot-inicial.png",
            "description": "evidence_id=image:shot-inicial"
        }]
    })
}

fn messages_envelope_without_data() -> Value {
    json!({"cursor": {"previous": null, "next": null}})
}

fn messages_body(idle: Value, assistant: Value, user: Value) -> Vec<u8> {
    let mut envelope = messages_envelope_without_data();
    envelope["data"] = json!([idle, assistant, user]);
    serde_json::to_vec(&envelope).expect("mensajes JSON")
}

fn valid_messages_body(text: &str) -> Vec<u8> {
    messages_body(idle_item(), assistant_item(text), user_item())
}

fn valid_turn() -> OpenCodeTurn {
    let session = parse_session_response(&session_body()).expect("sesión válida");
    parse_prompt_response(&prompt_body(session.id(), TURN_ID), &session).expect("prompt válido")
}

fn expect_reason<T: std::fmt::Debug>(
    result: Result<T, RunnerError>,
    expected_reason: &'static str,
) {
    let error = result.expect_err("la respuesta debía rechazarse");
    assert_eq!(
        error,
        RunnerError::OpenCodeResponseInvalid {
            reason: expected_reason
        },
        "motivo estático inesperado"
    );
    assert_eq!(error.code(), "opencode_response_invalid");
    assert_static_error(&error);
}

fn expect_code<T: std::fmt::Debug>(result: Result<T, RunnerError>, expected_code: &'static str) {
    let error = result.expect_err("la respuesta debía rechazarse");
    assert_eq!(error.code(), expected_code);
    assert_static_error(&error);
}

fn assert_static_error(error: &RunnerError) {
    let rendered = format!("{error} {error:?} {}", error.code());
    for forbidden in FORBIDDEN {
        assert!(
            !rendered.contains(forbidden),
            "el error filtró marcador {forbidden}: {rendered}"
        );
    }
}

fn set_assistant_array(assistant: &mut Value, key: &str, value: Value) {
    assistant[key] = value;
}

#[test]
fn session_and_prompt_responses_link_ids_and_never_expose_them_in_debug() {
    assert_eq!(OPENCODE_HTTP_MAX_SESSION_RESPONSE_BYTES, 64 * 1024);
    assert_eq!(OPENCODE_HTTP_MAX_PROMPT_RESPONSE_BYTES, 128 * 1024 * 1024);
    assert_eq!(OPENCODE_HTTP_MAX_MESSAGES_RESPONSE_BYTES, 128 * 1024 * 1024);
    assert_eq!(OPENCODE_HTTP_MAX_ASSISTANT_PARTS, 64);
    assert_eq!(OPENCODE_HTTP_MAX_ASSISTANT_TEXT_BYTES, 64 * 1024);

    let session = parse_session_response(&session_body()).expect("sesión válida");
    assert_eq!(session.id(), SESSION_ID);
    let session_debug = format!("{session:?}");
    assert!(!session_debug.contains(SESSION_ID));
    assert!(session_debug.contains("id_chars"));

    let minimal_body = serde_json::to_vec(&json!({
        "data": {"id": TURN_ID, "type": "user", "sessionID": SESSION_ID}
    }))
    .expect("prompt mínimo");
    let minimal = parse_prompt_response(&minimal_body, &session)
        .expect("prompt mínimo válido sin role opcional");
    assert_eq!(minimal.session_id(), SESSION_ID);
    assert_eq!(minimal.id(), TURN_ID);

    let turn = parse_prompt_response(&prompt_body(session.id(), TURN_ID), &session)
        .expect("prompt con campos extra válidos");
    assert_eq!(turn.session_id(), SESSION_ID);
    assert_eq!(turn.id(), TURN_ID);
    let turn_debug = format!("{turn:?}");
    assert!(!turn_debug.contains(SESSION_ID));
    assert!(!turn_debug.contains(TURN_ID));
    assert!(turn_debug.contains("session_id_chars"));
    assert!(turn_debug.contains("turn_id_chars"));
    assert_eq!(turn.clone(), minimal);
}

#[test]
fn prompt_inbox_receipt_links_the_single_user_message_and_returns_its_id() {
    let (_temp, approved) = synthetic_approved();
    let session = parse_session_response(&session_body()).expect("sesión válida");
    let receipt_body = serde_json::to_vec(&json!({
        "data": {
            "id": "inb_sintetico01",
            "sessionID": SESSION_ID,
            "type": "user",
            "delivery": "steer"
        }
    }))
    .expect("recibo JSON");
    let turn = parse_prompt_response(&receipt_body, &session).expect("recibo de admisión válido");
    assert_eq!(turn.id(), "inb_sintetico01");
    assert_eq!(turn.session_id(), SESSION_ID);
    let turn_debug = format!("{turn:?}");
    assert!(!turn_debug.contains("inb_sintetico01"));
    assert!(!turn_debug.contains(SESSION_ID));

    let response_json = valid_response_json();
    let body = valid_messages_body(&response_json);
    let validated = interpret_messages_response(&body, &turn, &approved)
        .expect("recibo inb_ vinculado al único mensaje user de la página fresca");
    assert_eq!(validated.turn_id(), TURN_ID);
    assert_eq!(validated.session_id(), SESSION_ID);
    assert_eq!(validated.assistant_message_id(), ASSISTANT_ID);
    assert_eq!(validated.citations(), 2);
}

#[test]
fn messages_response_accepts_observed_success_shape_and_validates_response_and_citations() {
    let (_temp, approved) = synthetic_approved();
    let turn = valid_turn();
    let response_json = valid_response_json();
    let body = valid_messages_body(&response_json);
    let validated = interpret_messages_response(&body, &turn, &approved)
        .expect("flujo OpenCode sintético válido");

    assert_eq!(validated.session_id(), SESSION_ID);
    assert_eq!(validated.turn_id(), TURN_ID);
    assert_eq!(validated.assistant_message_id(), ASSISTANT_ID);
    assert_eq!(validated.provider_id(), PROVIDER_ID);
    assert_eq!(validated.model_id(), MODEL_ID);
    assert_eq!(validated.citations(), 2);
    assert_eq!(validated.response_bytes(), response_json.len());
    assert_eq!(validated.response().summary, "Resumen sintético válido");
    assert_eq!(validated.response().findings.len(), 2);
    assert_eq!(
        validated.response().findings[0].evidence_ids,
        [EVIDENCE_IMAGE]
    );
    assert_eq!(
        validated.response().findings[1].evidence_ids,
        [EVIDENCE_LOG]
    );
    assert_eq!(validated.response().limitations, ["Prueba sintética"]);

    let debug = format!("{validated:?}");
    for forbidden in FORBIDDEN {
        assert!(
            !debug.contains(forbidden),
            "Debug filtró {forbidden}: {debug}"
        );
    }
    for expected in [
        "session_id_chars",
        "turn_id_chars",
        "assistant_message_id_chars",
        "provider_id_chars",
        "model_id_chars",
        "citations",
        "response_bytes",
    ] {
        assert!(debug.contains(expected), "Debug sin {expected}: {debug}");
    }
}

#[test]
fn messages_response_accepts_optional_matching_fields_null_errors_and_string_cursor() {
    let (_temp, approved) = synthetic_approved();
    let turn = valid_turn();
    let response_json = valid_response_json();

    let mut idle = idle_item();
    idle["role"] = json!("idle");
    idle["sessionID"] = json!(SESSION_ID);
    idle["error"] = Value::Null;
    let mut assistant = assistant_item(&response_json);
    assistant["role"] = json!("assistant");
    assistant["sessionID"] = json!(SESSION_ID);
    assistant["error"] = Value::Null;
    let mut user = user_item();
    user["role"] = json!("user");
    user["sessionID"] = json!(SESSION_ID);
    // Los mensajes reales observados no incluían `sessionID`; si aparece debe
    // coincidir con la sesión vinculada. `role` ausente también es aceptado.
    let body = messages_body(idle, assistant, user);

    let validated = interpret_messages_response(&body, &turn, &approved)
        .expect("campos opcionales coherentes aceptados");
    assert_eq!(validated.citations(), 2);

    let mut envelope: Value = serde_json::from_slice(&body).expect("sobre JSON");
    envelope["cursor"] = json!({
        "previous": "cursor_secret_sintetico_anterior",
        "next": "cursor_secret_sintetico_siguiente"
    });
    let with_cursors = serde_json::to_vec(&envelope).expect("sobre con cursores");
    assert!(interpret_messages_response(&with_cursors, &turn, &approved).is_ok());
}

#[test]
fn messages_response_accepts_each_documented_idle_success_outcome() {
    let (_temp, approved) = synthetic_approved();
    let turn = valid_turn();
    let response_json = valid_response_json();
    for outcome in ["succeeded", "completed", "success"] {
        let mut idle = idle_item();
        idle["outcome"] = json!(outcome);
        let body = messages_body(idle, assistant_item(&response_json), user_item());
        let validated = interpret_messages_response(&body, &turn, &approved)
            .unwrap_or_else(|error| panic!("outcome {outcome} rechazado: {error}"));
        assert_eq!(validated.citations(), 2);
    }
}

#[test]
fn messages_response_concatenates_text_parts_and_accepts_exact_text_limit() {
    let (_temp, approved) = synthetic_approved();
    let turn = valid_turn();
    let response_json = valid_response_json();
    let split_a = response_json.len() / 3;
    let split_b = response_json.len() * 2 / 3;
    let parts = [
        response_json[..split_a].to_owned(),
        String::new(),
        response_json[split_a..split_b].to_owned(),
        response_json[split_b..].to_owned(),
    ];
    let content: Vec<Value> = parts
        .iter()
        .map(|part| json!({"type": "text", "text": part}))
        .collect();
    let mut assistant = assistant_item("");
    set_assistant_array(&mut assistant, "content", Value::Array(content));
    let body = messages_body(idle_item(), assistant, user_item());
    let validated =
        interpret_messages_response(&body, &turn, &approved).expect("partes de texto concatenadas");
    assert_eq!(validated.response_bytes(), response_json.len());
    assert_eq!(validated.citations(), 2);

    let mut padded = response_json.clone();
    padded.push_str(&" ".repeat(OPENCODE_HTTP_MAX_ASSISTANT_TEXT_BYTES - padded.len()));
    assert_eq!(padded.len(), OPENCODE_HTTP_MAX_ASSISTANT_TEXT_BYTES);
    let exact_body = valid_messages_body(&padded);
    let exact = interpret_messages_response(&exact_body, &turn, &approved)
        .expect("texto de asistente en el límite exacto");
    assert_eq!(
        exact.response_bytes(),
        OPENCODE_HTTP_MAX_ASSISTANT_TEXT_BYTES
    );
}

#[test]
fn session_response_rejects_invalid_shape_ids_duplicates_and_excess() {
    expect_reason(parse_session_response(b""), "invalid_json");
    expect_reason(parse_session_response(b"not json"), "invalid_json");
    expect_reason(
        parse_session_response(br#"{"data":{"id":"ses_a"}} trailing"#),
        "invalid_json",
    );
    expect_reason(
        parse_session_response(br#"{"data":{"id":"ses_uno"},"data":{"id":"ses_dos"}}"#),
        "invalid_json",
    );
    expect_reason(
        parse_session_response(br#"{"data":{"id":"ses_uno","id":"ses_dos"}}"#),
        "invalid_json",
    );
    expect_reason(parse_session_response(b"[]"), "invalid_session_response");
    expect_reason(parse_session_response(b"{}"), "invalid_session_response");
    expect_reason(
        parse_session_response(br#"{"data":{"id":"ses_a"},"error":{"message":"SECRET"}}"#),
        "invalid_session_response",
    );
    expect_reason(
        parse_session_response(b"{\"data\":null}"),
        "invalid_session_response",
    );
    expect_reason(
        parse_session_response(b"{\"data\":[]}"),
        "invalid_session_response",
    );

    for data in [
        json!({}),
        json!({"id": 7}),
        json!({"id": null}),
        json!({"id": ""}),
        json!({"id": "ses_"}),
        json!({"id": "msg_sintetico"}),
        json!({"id": "ses_a b"}),
        json!({"id": "ses_ñ"}),
        json!({"id": "ses_a/b"}),
        json!({"id": format!("ses_{}", "a".repeat(125))}),
    ] {
        let body = serde_json::to_vec(&json!({"data": data})).expect("sesión negativa JSON");
        expect_reason(parse_session_response(&body), "invalid_session_id");
    }

    let oversized = vec![b' '; OPENCODE_HTTP_MAX_SESSION_RESPONSE_BYTES + 1];
    let error = parse_session_response(&oversized).expect_err("sesión sobredimensionada");
    assert_eq!(
        error,
        RunnerError::ResponseTooLarge {
            max: OPENCODE_HTTP_MAX_SESSION_RESPONSE_BYTES
        }
    );
    assert_eq!(error.code(), "response_too_large");
    assert_static_error(&error);

    let secret_body = serde_json::to_vec(&json!({
        "data": {"id": SESSION_ID, "extra": SECRET_MARKER}
    }))
    .expect("sesión con centinela");
    assert!(parse_session_response(&secret_body).is_ok());
}

#[test]
fn prompt_response_rejects_invalid_shape_ids_role_and_session_mismatch() {
    let session = parse_session_response(&session_body()).expect("sesión válida");

    for raw in [
        &b""[..],
        &b"no-json"[..],
        br#"{"data":{"id":"msg_uno","type":"user","sessionID":"ses_a"},"data":{}}"#,
        br#"{"data":{"id":"msg_uno","id":"msg_dos","type":"user","sessionID":"ses_a"}}"#,
        br#"{"data":{"id":"msg_uno","type":"user","sessionID":"ses_a"}} tail"#,
    ] {
        expect_reason(parse_prompt_response(raw, &session), "invalid_json");
    }
    for raw in [
        &b"[]"[..],
        &b"{}"[..],
        br#"{"data":{"id":"msg_uno","type":"user","sessionID":"ses_a"},"extra":true}"#,
        br#"{"data":null}"#,
        br#"{"data":[]}"#,
    ] {
        expect_reason(
            parse_prompt_response(raw, &session),
            "invalid_prompt_response",
        );
    }

    for id_value in [
        json!(null),
        json!(7),
        json!(""),
        json!("msg_"),
        json!("inb_"),
        json!("ses_sintetica"),
        json!("part_sintetica"),
        json!("msg_con espacio"),
        json!("inb_con espacio"),
        json!("msg_ñ"),
        json!("inb_ñ"),
        json!(format!("msg_{}", "a".repeat(125))),
        json!(format!("inb_{}", "a".repeat(125))),
    ] {
        let body = serde_json::to_vec(&json!({
            "data": {"id": id_value, "type": "user", "sessionID": SESSION_ID}
        }))
        .expect("prompt id inválido");
        expect_reason(parse_prompt_response(&body, &session), "invalid_turn_id");
    }

    for type_value in [
        json!(null),
        json!(7),
        json!("assistant"),
        json!("idle"),
        json!("user "),
    ] {
        let body = serde_json::to_vec(&json!({
            "data": {"id": TURN_ID, "type": type_value, "sessionID": SESSION_ID}
        }))
        .expect("prompt type inválido");
        expect_reason(
            parse_prompt_response(&body, &session),
            "prompt_role_mismatch",
        );
    }
    let body = serde_json::to_vec(&json!({
        "data": {"id": TURN_ID, "sessionID": SESSION_ID}
    }))
    .expect("prompt sin type");
    expect_reason(
        parse_prompt_response(&body, &session),
        "prompt_role_mismatch",
    );

    for role_value in [
        json!(null),
        json!(7),
        json!("assistant"),
        json!("idle"),
        json!("USER"),
    ] {
        let body = serde_json::to_vec(&json!({
            "data": {"id": TURN_ID, "type": "user", "role": role_value, "sessionID": SESSION_ID}
        }))
        .expect("prompt role inválido");
        expect_reason(
            parse_prompt_response(&body, &session),
            "prompt_role_mismatch",
        );
    }

    for data in [
        json!({"id": TURN_ID, "type": "user"}),
        json!({"id": TURN_ID, "type": "user", "sessionID": null}),
        json!({"id": TURN_ID, "type": "user", "sessionID": 7}),
        json!({"id": TURN_ID, "type": "user", "sessionID": "ses_otra_sesion"}),
        json!({"id": TURN_ID, "type": "user", "sessionID": SECRET_MARKER}),
    ] {
        let body = serde_json::to_vec(&json!({"data": data})).expect("prompt sesión inválida");
        expect_reason(parse_prompt_response(&body, &session), "session_mismatch");
    }
}

#[test]
fn messages_response_rejects_malformed_envelopes_and_cursors() {
    let (_temp, approved) = synthetic_approved();
    let turn = valid_turn();
    let response_json = valid_response_json();

    for raw in [
        &b""[..],
        &b"not-json"[..],
        br#"{"data":[],"cursor":{"previous":null,"next":null}} trailing"#,
        br#"{"data":[],"data":[],"cursor":{"previous":null,"next":null}}"#,
        br#"{"data":[],"cursor":{"previous":null,"previous":null,"next":null}}"#,
    ] {
        expect_reason(
            interpret_messages_response(raw, &turn, &approved),
            "invalid_json",
        );
    }

    let base: Value =
        serde_json::from_slice(&valid_messages_body(&response_json)).expect("sobre válido");
    let array_body = serde_json::to_vec(&json!([base.clone()])).expect("raíz array");
    expect_reason(
        interpret_messages_response(&array_body, &turn, &approved),
        "invalid_messages_envelope",
    );

    let missing_data = serde_json::to_vec(&messages_envelope_without_data()).expect("sin data");
    expect_reason(
        interpret_messages_response(&missing_data, &turn, &approved),
        "invalid_messages_envelope",
    );

    let mut extra_root = base.clone();
    extra_root["extra"] = json!(SECRET_MARKER);
    expect_reason(
        interpret_messages_response(
            &serde_json::to_vec(&extra_root).expect("raíz extra"),
            &turn,
            &approved,
        ),
        "invalid_messages_envelope",
    );

    let mut data_not_array = base.clone();
    data_not_array["data"] = json!({"items": []});
    expect_reason(
        interpret_messages_response(
            &serde_json::to_vec(&data_not_array).expect("data no array"),
            &turn,
            &approved,
        ),
        "invalid_messages_envelope",
    );

    let mut without_cursor = base.clone();
    without_cursor
        .as_object_mut()
        .expect("objeto raíz")
        .remove("cursor");
    expect_reason(
        interpret_messages_response(
            &serde_json::to_vec(&without_cursor).expect("sin cursor"),
            &turn,
            &approved,
        ),
        "invalid_cursor",
    );

    for cursor in [
        Value::Null,
        json!([]),
        json!({}),
        json!({"previous": null}),
        json!({"next": null}),
        json!({"previous": null, "next": null, "extra": true}),
        json!({"previous": 1, "next": null}),
        json!({"previous": null, "next": []}),
        json!({"previous": "a".repeat(4097), "next": null}),
        json!({"previous": null, "next": "a".repeat(4097)}),
    ] {
        let mut payload = base.clone();
        payload["cursor"] = cursor;
        expect_reason(
            interpret_messages_response(
                &serde_json::to_vec(&payload).expect("cursor inválido"),
                &turn,
                &approved,
            ),
            "invalid_cursor",
        );
    }

    let mut missing_cursor_field = base.clone();
    missing_cursor_field["cursor"] = json!({"previous": null});
    expect_reason(
        interpret_messages_response(
            &serde_json::to_vec(&missing_cursor_field).expect("cursor incompleto"),
            &turn,
            &approved,
        ),
        "invalid_cursor",
    );

    let mut nested_duplicate = base;
    nested_duplicate["cursor"] = json!({"previous": null, "next": null});
    let text = serde_json::to_string(&nested_duplicate)
        .expect("serializar")
        .replacen(
            "\"next\":null",
            "\"next\":null,\"next\":\"SECRET_SENTINEL_NO_DEBE_FILTRARSE\"",
            1,
        );
    expect_reason(
        interpret_messages_response(text.as_bytes(), &turn, &approved),
        "invalid_json",
    );
}

#[test]
fn messages_response_rejects_missing_extra_duplicate_and_ambiguous_messages() {
    let (_temp, approved) = synthetic_approved();
    let turn = valid_turn();
    let response_json = valid_response_json();
    let idle = idle_item();
    let assistant = assistant_item(&response_json);
    let user = user_item();

    for data in [
        json!([]),
        json!([idle.clone()]),
        json!([idle.clone(), assistant.clone()]),
        json!([assistant.clone(), user.clone()]),
        json!([idle.clone(), user.clone()]),
    ] {
        let mut envelope = messages_envelope_without_data();
        envelope["data"] = data;
        expect_reason(
            interpret_messages_response(
                &serde_json::to_vec(&envelope).expect("página incompleta"),
                &turn,
                &approved,
            ),
            "incomplete_messages",
        );
    }

    for data in [
        json!([idle.clone(), assistant.clone(), user.clone(), user.clone()]),
        json!([idle.clone(), idle.clone(), assistant.clone(), user.clone()]),
        json!([
            idle.clone(),
            assistant.clone(),
            assistant.clone(),
            user.clone()
        ]),
    ] {
        let mut envelope = messages_envelope_without_data();
        envelope["data"] = data;
        expect_reason(
            interpret_messages_response(
                &serde_json::to_vec(&envelope).expect("página con extra"),
                &turn,
                &approved,
            ),
            "extra_messages",
        );
    }

    let with_id = |mut item: Value, id: &str| {
        item["id"] = json!(id);
        item
    };
    for data in [
        json!([
            assistant.clone(),
            with_id(assistant.clone(), "msg_otro_asistente_1"),
            user.clone()
        ]),
        json!([
            idle.clone(),
            assistant.clone(),
            with_id(assistant.clone(), "msg_otro_asistente_2")
        ]),
        json!([
            idle.clone(),
            user.clone(),
            with_id(user.clone(), "msg_otro_usuario_1")
        ]),
        json!([
            idle.clone(),
            with_id(idle.clone(), "msg_otro_idle_1"),
            user.clone()
        ]),
    ] {
        let mut envelope = messages_envelope_without_data();
        envelope["data"] = data;
        expect_reason(
            interpret_messages_response(
                &serde_json::to_vec(&envelope).expect("mensaje duplicado"),
                &turn,
                &approved,
            ),
            "duplicate_message",
        );
    }

    let mut duplicate_id = assistant.clone();
    duplicate_id["id"] = json!(IDLE_ID);
    expect_reason(
        interpret_messages_response(
            &messages_body(idle.clone(), duplicate_id, user.clone()),
            &turn,
            &approved,
        ),
        "duplicate_message_id",
    );

    for data in [
        json!([assistant.clone(), idle.clone(), user.clone()]),
        json!([idle.clone(), user.clone(), assistant.clone()]),
        json!([user.clone(), idle.clone(), assistant.clone()]),
        json!([user.clone(), assistant.clone(), idle.clone()]),
        json!([assistant.clone(), user.clone(), idle.clone()]),
    ] {
        let mut envelope = messages_envelope_without_data();
        envelope["data"] = data;
        expect_reason(
            interpret_messages_response(
                &serde_json::to_vec(&envelope).expect("orden ambiguo"),
                &turn,
                &approved,
            ),
            "ambiguous_message_order",
        );
    }

    let mut unknown_type = user.clone();
    unknown_type["type"] = json!("system");
    expect_reason(
        interpret_messages_response(
            &messages_body(idle.clone(), assistant.clone(), unknown_type),
            &turn,
            &approved,
        ),
        "invalid_message_role",
    );

    for item in [idle.clone(), assistant.clone(), user.clone()] {
        let mut missing_type = item.clone();
        missing_type
            .as_object_mut()
            .expect("mensaje objeto")
            .remove("type");
        let data_item = match item["type"].as_str() {
            Some("idle") => messages_body(missing_type, assistant.clone(), user.clone()),
            Some("assistant") => messages_body(idle.clone(), missing_type, user.clone()),
            Some("user") => messages_body(idle.clone(), assistant.clone(), missing_type),
            _ => unreachable!(),
        };
        expect_reason(
            interpret_messages_response(&data_item, &turn, &approved),
            "invalid_message_role",
        );
    }

    let non_object = {
        let mut envelope = messages_envelope_without_data();
        envelope["data"] = json!([idle.clone(), 7, user.clone()]);
        envelope
    };
    expect_reason(
        interpret_messages_response(
            &serde_json::to_vec(&non_object).expect("mensaje no objeto"),
            &turn,
            &approved,
        ),
        "invalid_message",
    );

    for id_value in [
        json!(null),
        json!(7),
        json!(""),
        json!("msg_"),
        json!("inb_asistente"),
        json!("ses_sintetica01"),
        json!("msg_con espacio"),
        json!("msg_ñ"),
        json!(format!("msg_{}", "a".repeat(125))),
    ] {
        let mut bad_idle = idle.clone();
        bad_idle["id"] = id_value;
        expect_reason(
            interpret_messages_response(
                &messages_body(bad_idle, assistant.clone(), user.clone()),
                &turn,
                &approved,
            ),
            "invalid_message_id",
        );
    }
}

#[test]
fn messages_response_rejects_wrong_roles_unknown_fields_and_session_mismatches() {
    let (_temp, approved) = synthetic_approved();
    let turn = valid_turn();
    let response_json = valid_response_json();
    let idle = idle_item();
    let assistant = assistant_item(&response_json);
    let user = user_item();

    // `role` es opcional, pero si existe debe ser el rol coherente con `type`.
    for role in [
        json!("assistant"),
        json!("user"),
        json!("idle"),
        json!("idle "),
        json!(null),
        json!(7),
    ] {
        let mut bad_idle = idle.clone();
        bad_idle["role"] = role.clone();
        if bad_idle["role"] != json!("idle") {
            expect_reason(
                interpret_messages_response(
                    &messages_body(bad_idle, assistant.clone(), user.clone()),
                    &turn,
                    &approved,
                ),
                "wrong_message_role",
            );
        }

        let mut bad_assistant = assistant.clone();
        bad_assistant["role"] = role.clone();
        if bad_assistant["role"] != json!("assistant") {
            expect_reason(
                interpret_messages_response(
                    &messages_body(idle.clone(), bad_assistant, user.clone()),
                    &turn,
                    &approved,
                ),
                "wrong_message_role",
            );
        }

        let mut bad_user = user.clone();
        bad_user["role"] = role;
        if bad_user["role"] != json!("user") {
            expect_reason(
                interpret_messages_response(
                    &messages_body(idle.clone(), assistant.clone(), bad_user),
                    &turn,
                    &approved,
                ),
                "wrong_message_role",
            );
        }
    }

    for session_value in [
        json!("ses_otra"),
        json!(null),
        json!(7),
        json!(SECRET_MARKER),
    ] {
        let mut bad_idle = idle.clone();
        bad_idle["sessionID"] = session_value.clone();
        expect_reason(
            interpret_messages_response(
                &messages_body(bad_idle, assistant.clone(), user.clone()),
                &turn,
                &approved,
            ),
            "session_mismatch",
        );

        let mut bad_assistant = assistant.clone();
        bad_assistant["sessionID"] = session_value.clone();
        expect_reason(
            interpret_messages_response(
                &messages_body(idle.clone(), bad_assistant, user.clone()),
                &turn,
                &approved,
            ),
            "session_mismatch",
        );

        let mut bad_user = user.clone();
        bad_user["sessionID"] = session_value;
        expect_reason(
            interpret_messages_response(
                &messages_body(idle.clone(), assistant.clone(), bad_user),
                &turn,
                &approved,
            ),
            "session_mismatch",
        );
    }

    for extra_key in ["tool", "toolCalls", "parts", "provider"] {
        let mut extra_idle = idle.clone();
        extra_idle[extra_key] = json!(SECRET_MARKER);
        expect_reason(
            interpret_messages_response(
                &messages_body(extra_idle, assistant.clone(), user.clone()),
                &turn,
                &approved,
            ),
            "unexpected_message_field",
        );

        let mut extra_assistant = assistant.clone();
        extra_assistant[extra_key] = json!(SECRET_MARKER);
        expect_reason(
            interpret_messages_response(
                &messages_body(idle.clone(), extra_assistant, user.clone()),
                &turn,
                &approved,
            ),
            "unexpected_message_field",
        );

        let mut extra_user = user.clone();
        extra_user[extra_key] = json!(SECRET_MARKER);
        expect_reason(
            interpret_messages_response(
                &messages_body(idle.clone(), assistant.clone(), extra_user),
                &turn,
                &approved,
            ),
            "unexpected_message_field",
        );
    }

    let mut wrong_user_id = user;
    wrong_user_id["id"] = json!("msg_usuario_ajeno");
    expect_reason(
        interpret_messages_response(
            &messages_body(idle.clone(), assistant.clone(), wrong_user_id),
            &turn,
            &approved,
        ),
        // `FORBIDDEN` no contiene este ID ajeno, pero el motivo es estático.
        "turn_mismatch",
    );

    let mut invalid_user_text = user_item();
    invalid_user_text["text"] = json!("");
    expect_reason(
        interpret_messages_response(
            &messages_body(idle.clone(), assistant.clone(), invalid_user_text),
            &turn,
            &approved,
        ),
        "invalid_user_message",
    );

    for files in [
        json!(null),
        json!("no-array"),
        json!([1, 2]),
        json!(vec![json!({}); 17]),
    ] {
        let mut invalid_user = user_item();
        invalid_user["files"] = files;
        expect_reason(
            interpret_messages_response(
                &messages_body(idle.clone(), assistant.clone(), invalid_user),
                &turn,
                &approved,
            ),
            "invalid_user_message",
        );
    }

    for time in [
        json!(null),
        json!({}),
        json!({"created": -1}),
        json!({"created": 1.5}),
        json!({"created": "1"}),
        json!({"created": 1, "completed": 2}),
    ] {
        let mut timed_user = user_item();
        timed_user["time"] = time;
        expect_reason(
            interpret_messages_response(
                &messages_body(idle.clone(), assistant.clone(), timed_user),
                &turn,
                &approved,
            ),
            "invalid_user_time",
        );
    }
}

#[test]
fn messages_response_rejects_failed_and_incomplete_idle_marker() {
    let (_temp, approved) = synthetic_approved();
    let turn = valid_turn();
    let response_json = valid_response_json();
    let assistant = assistant_item(&response_json);
    let user = user_item();

    for time in [
        json!(null),
        json!({}),
        json!({"created": -1}),
        json!({"created": 1.5}),
        json!({"created": "1"}),
        json!({"created": 1, "completed": 2}),
        json!({"created": 1, "extra": 2}),
    ] {
        let mut idle = idle_item();
        idle["time"] = time;
        expect_reason(
            interpret_messages_response(
                &messages_body(idle, assistant.clone(), user.clone()),
                &turn,
                &approved,
            ),
            "invalid_idle_time",
        );
    }

    let mut no_outcome = idle_item();
    no_outcome
        .as_object_mut()
        .expect("idle objeto")
        .remove("outcome");
    expect_reason(
        interpret_messages_response(
            &messages_body(no_outcome, assistant.clone(), user.clone()),
            &turn,
            &approved,
        ),
        "idle_failed",
    );

    for outcome in [
        json!(null),
        json!(7),
        json!(""),
        json!("failed"),
        json!("interrupted"),
        json!("aborted"),
        json!("cancelled"),
        json!("error"),
        json!("Succeeded"),
        json!(SECRET_MARKER),
    ] {
        let mut idle = idle_item();
        idle["outcome"] = outcome;
        expect_reason(
            interpret_messages_response(
                &messages_body(idle, assistant.clone(), user.clone()),
                &turn,
                &approved,
            ),
            "idle_failed",
        );
    }

    for error_value in [
        json!({"type": "provider", "message": SECRET_MARKER, "status": 500}),
        json!(SECRET_MARKER),
        json!([]),
        json!(true),
    ] {
        let mut idle = idle_item();
        idle["error"] = error_value;
        expect_reason(
            interpret_messages_response(
                &messages_body(idle, assistant.clone(), user.clone()),
                &turn,
                &approved,
            ),
            "idle_failed",
        );
    }
}

#[test]
fn messages_response_rejects_failed_incomplete_and_degenerate_assistant() {
    let (_temp, approved) = synthetic_approved();
    let turn = valid_turn();
    let response_json = valid_response_json();
    let idle = idle_item();
    let user = user_item();

    let mut assistant = assistant_item(&response_json);
    for time in [
        json!(null),
        json!({}),
        json!({"created": 2}),
        json!({"created": 2, "completed": 1}),
        json!({"created": -2, "completed": 4}),
        json!({"created": 2, "completed": 4, "extra": 5}),
        json!({"created": "2", "completed": 4}),
        json!({"created": 2, "completed": "4"}),
        json!({"created": 2, "completed": 4.5}),
    ] {
        assistant["time"] = time;
        expect_reason(
            interpret_messages_response(
                &messages_body(idle.clone(), assistant.clone(), user.clone()),
                &turn,
                &approved,
            ),
            "assistant_incomplete",
        );
    }
    assistant = assistant_item(&response_json);

    for agent in [
        Value::Null,
        json!(7),
        json!(""),
        json!("build"),
        json!("TRACE-ANALYSIS"),
        json!("trace-analysis "),
        json!(SECRET_MARKER),
    ] {
        let mut bad = assistant.clone();
        bad["agent"] = agent;
        expect_reason(
            interpret_messages_response(
                &messages_body(idle.clone(), bad, user.clone()),
                &turn,
                &approved,
            ),
            "agent_mismatch",
        );
    }

    let mut no_agent = assistant.clone();
    no_agent
        .as_object_mut()
        .expect("assistant objeto")
        .remove("agent");
    expect_reason(
        interpret_messages_response(
            &messages_body(idle.clone(), no_agent, user.clone()),
            &turn,
            &approved,
        ),
        "agent_mismatch",
    );

    for model in [
        Value::Null,
        json!([]),
        json!({}),
        json!({"providerID": PROVIDER_ID}),
        json!({"id": MODEL_ID}),
        json!({"providerID": PROVIDER_ID, "id": MODEL_ID, "extra": true}),
        json!({"providerID": PROVIDER_ID, "id": MODEL_ID, "variant": null}),
        json!({"providerID": PROVIDER_ID, "id": MODEL_ID, "variant": "con espacio"}),
        json!({"providerID": PROVIDER_ID, "id": MODEL_ID, "variant": "a/b"}),
        json!({"providerID": PROVIDER_ID, "id": MODEL_ID, "variant": ""}),
        json!({"providerID": 7, "id": MODEL_ID}),
        json!({"providerID": PROVIDER_ID, "id": 7}),
        json!({"providerID": "", "id": MODEL_ID}),
        json!({"providerID": "con espacio", "id": MODEL_ID}),
        json!({"providerID": PROVIDER_ID, "id": ""}),
        json!({"providerID": PROVIDER_ID, "id": "con espacio"}),
        json!({"providerID": format!("p{}", "a".repeat(128)), "id": MODEL_ID}),
        json!({"providerID": PROVIDER_ID, "id": format!("m{}", "a".repeat(128))}),
        json!({"providerID": "p/rovider", "id": MODEL_ID}),
    ] {
        let mut bad = assistant.clone();
        bad["model"] = model;
        expect_reason(
            interpret_messages_response(
                &messages_body(idle.clone(), bad, user.clone()),
                &turn,
                &approved,
            ),
            "invalid_assistant_model",
        );
    }

    for finish in [
        json!(null),
        json!(7),
        json!(""),
        json!("length"),
        json!("content-filter"),
        json!("tool-calls"),
        json!("stop "),
        json!(SECRET_MARKER),
    ] {
        let mut bad = assistant.clone();
        bad["finish"] = finish;
        expect_reason(
            interpret_messages_response(
                &messages_body(idle.clone(), bad, user.clone()),
                &turn,
                &approved,
            ),
            "assistant_incomplete",
        );
    }

    let mut no_finish = assistant.clone();
    no_finish
        .as_object_mut()
        .expect("assistant objeto")
        .remove("finish");
    expect_reason(
        interpret_messages_response(
            &messages_body(idle.clone(), no_finish, user.clone()),
            &turn,
            &approved,
        ),
        "assistant_incomplete",
    );

    for (finish, error) in [
        (json!("error"), None),
        (json!("failed"), None),
        (
            json!("stop"),
            Some(json!({"type": "provider", "message": SECRET_MARKER})),
        ),
        (json!("stop"), Some(json!(SECRET_MARKER))),
        (json!("stop"), Some(json!(true))),
        (json!("error"), Some(json!({"type": "provider"}))),
    ] {
        let mut bad = assistant.clone();
        bad["finish"] = finish;
        if let Some(error) = error {
            bad["error"] = error;
        }
        expect_reason(
            interpret_messages_response(
                &messages_body(idle.clone(), bad, user.clone()),
                &turn,
                &approved,
            ),
            "assistant_failed",
        );
    }

    for content in [json!(null), json!({}), json!("texto")] {
        let mut bad = assistant.clone();
        bad["content"] = content;
        expect_reason(
            interpret_messages_response(
                &messages_body(idle.clone(), bad, user.clone()),
                &turn,
                &approved,
            ),
            "assistant_invalid_content",
        );
    }

    let mut no_content = assistant.clone();
    no_content
        .as_object_mut()
        .expect("assistant objeto")
        .remove("content");
    expect_reason(
        interpret_messages_response(
            &messages_body(idle.clone(), no_content, user.clone()),
            &turn,
            &approved,
        ),
        "assistant_invalid_content",
    );

    for content in [
        json!([]),
        json!([{"type": "text", "text": ""}]),
        json!([{"type": "text", "text": ""}, {"type": "text", "text": ""}]),
    ] {
        let mut bad = assistant.clone();
        bad["content"] = content;
        expect_reason(
            interpret_messages_response(
                &messages_body(idle.clone(), bad, user.clone()),
                &turn,
                &approved,
            ),
            "assistant_incomplete",
        );
    }

    let too_many: Vec<Value> = (0..=OPENCODE_HTTP_MAX_ASSISTANT_PARTS)
        .map(|_| json!({"type": "text", "text": "x"}))
        .collect();
    let mut bad = assistant.clone();
    bad["content"] = Value::Array(too_many);
    expect_reason(
        interpret_messages_response(
            &messages_body(idle.clone(), bad, user.clone()),
            &turn,
            &approved,
        ),
        "assistant_content_too_large",
    );

    for part in [
        json!(null),
        json!("texto"),
        json!({}),
        json!({"type": "text"}),
        json!({"text": "{}"}),
        json!({"type": 7, "text": "{}"}),
        json!({"type": "text", "text": 7}),
        json!({"type": "text", "text": "{}", "extra": SECRET_MARKER}),
    ] {
        let mut bad = assistant.clone();
        bad["content"] = json!([part]);
        expect_reason(
            interpret_messages_response(
                &messages_body(idle.clone(), bad, user.clone()),
                &turn,
                &approved,
            ),
            "assistant_invalid_part",
        );
    }

    for part_type in [
        "tool",
        "tool_call",
        "Tool",
        "ToolCall",
        "mcp_tool",
        "read_tool",
    ] {
        let mut bad = assistant.clone();
        bad["content"] = json!([{"type": part_type, "text": "{}"}]);
        expect_reason(
            interpret_messages_response(
                &messages_body(idle.clone(), bad, user.clone()),
                &turn,
                &approved,
            ),
            "assistant_tool_part",
        );
    }

    for part_type in ["", "reasoning", "image", "file", "reasoning_text", "mcp"] {
        let mut bad = assistant.clone();
        bad["content"] = json!([{"type": part_type, "text": "{}"}]);
        expect_reason(
            interpret_messages_response(
                &messages_body(idle.clone(), bad, user.clone()),
                &turn,
                &approved,
            ),
            "assistant_non_text_part",
        );
    }

    let mut bad = assistant.clone();
    bad["content"] =
        json!([{"type": "text", "text": "x".repeat(OPENCODE_HTTP_MAX_ASSISTANT_TEXT_BYTES + 1)}]);
    let error = interpret_messages_response(
        &messages_body(idle.clone(), bad, user.clone()),
        &turn,
        &approved,
    )
    .expect_err("texto de parte excesivo");
    assert_eq!(
        error,
        RunnerError::ResponseTooLarge {
            max: OPENCODE_HTTP_MAX_ASSISTANT_TEXT_BYTES
        }
    );
    assert_eq!(error.code(), "response_too_large");
    assert_static_error(&error);

    let mut bad = assistant;
    let half = "x".repeat(OPENCODE_HTTP_MAX_ASSISTANT_TEXT_BYTES / 2 + 1);
    bad["content"] = json!([
        {"type": "text", "text": half},
        {"type": "text", "text": half}
    ]);
    let error = interpret_messages_response(&messages_body(idle, bad, user), &turn, &approved)
        .expect_err("texto concatenado excesivo");
    assert_eq!(
        error,
        RunnerError::ResponseTooLarge {
            max: OPENCODE_HTTP_MAX_ASSISTANT_TEXT_BYTES
        }
    );
    assert_static_error(&error);
}

#[test]
fn messages_response_delegates_model_response_and_citation_validation_safely() {
    let (_temp, approved) = synthetic_approved();
    let turn = valid_turn();
    let malformed = "no-json SECRET_SENTINEL_NO_DEBE_FILTRARSE";
    expect_code(
        interpret_messages_response(&valid_messages_body(malformed), &turn, &approved),
        "invalid_response_json",
    );

    let markdown = format!("```json\n{}\n```", valid_response_json());
    expect_code(
        interpret_messages_response(&valid_messages_body(&markdown), &turn, &approved),
        "invalid_response_json",
    );

    let missing_field = json!({
        "summary": SECRET_MARKER,
        "findings": [{
            "statement": SECRET_MARKER,
            "kind": "observation",
            "evidence_ids": [EVIDENCE_IMAGE]
        }]
    })
    .to_string();
    expect_code(
        interpret_messages_response(&valid_messages_body(&missing_field), &turn, &approved),
        "invalid_response_json",
    );

    let extra_field = json!({
        "summary": "Resumen sintético válido",
        "findings": [{
            "statement": "La captura muestra el estado inicial",
            "kind": "observation",
            "evidence_ids": [EVIDENCE_IMAGE]
        }],
        "limitations": [],
        "extra": true
    })
    .to_string();
    expect_code(
        interpret_messages_response(&valid_messages_body(&extra_field), &turn, &approved),
        "invalid_response_json",
    );

    let duplicate_keys = format!(
        r#"{{"summary":"Resumen","summary":"SECRET_SENTINEL_NO_DEBE_FILTRARSE","findings":[{{"statement":"x","kind":"observation","evidence_ids":["{EVIDENCE_IMAGE}"]}}],"limitations":[]}}"#
    );
    expect_reason(
        interpret_messages_response(&valid_messages_body(&duplicate_keys), &turn, &approved),
        "assistant_duplicate_json_key",
    );

    let nested_duplicate = format!(
        r#"{{"summary":"Resumen","findings":[{{"statement":"x","statement":"SECRET_SENTINEL_NO_DEBE_FILTRARSE","kind":"observation","evidence_ids":["{EVIDENCE_IMAGE}"]}}],"limitations":[]}}"#
    );
    expect_reason(
        interpret_messages_response(&valid_messages_body(&nested_duplicate), &turn, &approved),
        "assistant_duplicate_json_key",
    );

    let unknown_evidence = json!({
        "summary": SECRET_MARKER,
        "findings": [{
            "statement": SECRET_MARKER,
            "kind": "observation",
            "evidence_ids": ["event:step-999999"]
        }],
        "limitations": []
    })
    .to_string();
    expect_code(
        interpret_messages_response(&valid_messages_body(&unknown_evidence), &turn, &approved),
        "unknown_evidence_id",
    );

    let duplicate_citation = json!({
        "summary": "Resumen",
        "findings": [{
            "statement": "Hallazgo",
            "kind": "observation",
            "evidence_ids": [EVIDENCE_IMAGE, EVIDENCE_IMAGE]
        }],
        "limitations": []
    })
    .to_string();
    expect_code(
        interpret_messages_response(&valid_messages_body(&duplicate_citation), &turn, &approved),
        "invalid_response",
    );

    let empty_findings = json!({
        "summary": "Resumen",
        "findings": [],
        "limitations": []
    })
    .to_string();
    expect_code(
        interpret_messages_response(&valid_messages_body(&empty_findings), &turn, &approved),
        "invalid_response",
    );

    let annotation_only = json!({
        "summary": "Resumen",
        "findings": [{
            "statement": "Hallazgo",
            "kind": "observation",
            "evidence_ids": ["annotation:expected"]
        }],
        "limitations": []
    })
    .to_string();
    expect_code(
        interpret_messages_response(&valid_messages_body(&annotation_only), &turn, &approved),
        "invalid_response",
    );

    let empty_statement = json!({
        "summary": "Resumen",
        "findings": [{
            "statement": "   ",
            "kind": "observation",
            "evidence_ids": [EVIDENCE_IMAGE]
        }],
        "limitations": []
    })
    .to_string();
    expect_code(
        interpret_messages_response(&valid_messages_body(&empty_statement), &turn, &approved),
        "invalid_response",
    );
}
