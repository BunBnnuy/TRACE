mod common;

use common::{fixture_json, fixture_markdown, fixture_session, id, minimal_session, policy};
use trace_evidence::{
    export_json, export_markdown, ActionEvent, ActionKind, ContractError, ContractVersion,
    EventKind, ExpectedObserved, LogEvent, LogLevel, MarkerEvent, MarkerKind, TimelineEvent,
    Timestamp, TraceSession, UiaEvent, UiaState, Verdict,
};
use trace_evidence::{
    Identifier, Sha256Digest, MAX_FIELD_CHARS, MAX_IDENTIFIER_CHARS, MAX_LONG_TEXT_CHARS,
    MAX_TITLE_CHARS,
};

#[test]
fn fixture_validates_and_model_roundtrips() {
    let original = fixture_session();
    original.validate().expect("el fixture debe validar");

    let serialized = export_json(&original).expect("exportar JSON");
    let reparsed: TraceSession = serde_json::from_str(&serialized).expect("reparsear JSON");
    assert_eq!(reparsed, original);
    assert_eq!(export_json(&reparsed).expect("reexportar JSON"), serialized);
    assert_eq!(reparsed.to_json().unwrap(), serialized);
}

#[test]
fn fixture_exports_match_reference_files_exactly() {
    let session = fixture_session();
    assert_eq!(export_json(&session).unwrap(), fixture_json());
    assert_eq!(export_markdown(&session).unwrap(), fixture_markdown());
    assert_eq!(session.to_json().unwrap(), fixture_json());
    assert_eq!(session.to_markdown().unwrap(), fixture_markdown());
}

#[test]
fn minimal_session_omits_optional_none_fields_and_rejects_nulls_contractually() {
    let session = minimal_session();
    let json = session.to_json().expect("exportar sesión mínima");

    assert!(json.contains("\"contract_version\": \"0.1\""));
    assert!(json.contains("\"type\": \"marker\""));
    assert!(json.contains("\"kind\": \"start\""));
    for omitted in [
        "\"outcome\"",
        "\"os_build\"",
        "\"locale\"",
        "\"display_scale_percent\"",
        "\"version\"",
        "\"executable\"",
        "\"sha256\"",
        "\"caption\"",
        "\"width\"",
        "\"height\"",
        "\"parent_id\"",
        "\"focused_node_id\"",
        "\"window_title\"",
        "\"patterns\"",
    ] {
        assert!(
            !json.contains(omitted),
            "el campo opcional {omitted} no debería emitirse como null"
        );
    }
    assert!(!json.contains("null"));
}

#[test]
fn unknown_fields_versions_and_missing_required_fields_are_rejected() {
    let fixture = serde_json::from_str::<serde_json::Value>(&fixture_json()).unwrap();

    let mut with_unknown_root = fixture.clone();
    with_unknown_root["campo_desconocido"] = serde_json::json!(true);
    assert!(serde_json::from_value::<TraceSession>(with_unknown_root).is_err());

    let mut with_unknown_nested = fixture.clone();
    with_unknown_nested["environment"]["usuario_windows"] = serde_json::json!("sintetico");
    assert!(serde_json::from_value::<TraceSession>(with_unknown_nested).is_err());

    let mut with_unknown_event = fixture.clone();
    with_unknown_event["events"][0]["event"]["extra"] = serde_json::json!("no permitido");
    assert!(serde_json::from_value::<TraceSession>(with_unknown_event).is_err());

    let mut with_unknown_uia_node = fixture.clone();
    with_unknown_uia_node["events"][3]["event"]["nodes"][0]["value"] =
        serde_json::json!("dato sensible");
    assert!(serde_json::from_value::<TraceSession>(with_unknown_uia_node).is_err());

    let mut future_version = fixture.clone();
    future_version["contract_version"] = serde_json::json!("0.2");
    assert!(serde_json::from_value::<TraceSession>(future_version).is_err());

    let mut unknown_event_type = fixture.clone();
    unknown_event_type["events"][0]["event"]["type"] = serde_json::json!("desconocido");
    assert!(serde_json::from_value::<TraceSession>(unknown_event_type).is_err());

    let mut unknown_log_level = fixture.clone();
    unknown_log_level["capture_policy"]["minimum_log_level"] = serde_json::json!("trace");
    assert!(serde_json::from_value::<TraceSession>(unknown_log_level).is_err());

    let mut unknown_verdict = fixture.clone();
    unknown_verdict["outcome"]["verdict"] = serde_json::json!("maybe");
    assert!(serde_json::from_value::<TraceSession>(unknown_verdict).is_err());

    let mut missing_redact = fixture.clone();
    missing_redact["capture_policy"]
        .as_object_mut()
        .unwrap()
        .remove("redact_secrets");
    assert!(serde_json::from_value::<TraceSession>(missing_redact).is_err());

    let mut missing_enabled = fixture;
    missing_enabled["events"][3]["event"]["nodes"][0]["state"]
        .as_object_mut()
        .unwrap()
        .remove("enabled");
    assert!(serde_json::from_value::<TraceSession>(missing_enabled).is_err());
}

#[test]
fn identifiers_enforce_length_alphabet_boundary_and_secret_rules() {
    let max = "a".repeat(MAX_IDENTIFIER_CHARS);
    assert_eq!(Identifier::new(max.clone()).unwrap().as_str(), max);
    assert_eq!(
        Identifier::new("0.inicio_OK-1").unwrap().as_str(),
        "0.inicio_OK-1"
    );
    assert_eq!(
        "qa-win-0001".parse::<Identifier>().unwrap().as_str(),
        "qa-win-0001"
    );

    for invalid in [
        String::new(),
        "a".repeat(MAX_IDENTIFIER_CHARS + 1),
        "-inicio".to_owned(),
        ".inicio".to_owned(),
        "_inicio".to_owned(),
        "con espacio".to_owned(),
        "ruta/png".to_owned(),
        "ruta\\png".to_owned(),
        "dos:puntos".to_owned(),
        "ñandu".to_owned(),
        "emoji-😀".to_owned(),
        "línea\nsiguiente".to_owned(),
        "eyJzaW50ZXRpY28.eyJwYXlsb2Fk.sintetico-firma".to_owned(),
    ] {
        assert_eq!(
            Identifier::new(invalid.clone()),
            Err(ContractError::InvalidIdentifier),
            "debió rechazar identificador {invalid:?}"
        );
    }
}

#[test]
fn timestamps_accept_only_canonical_utc_rfc3339_instants() {
    for valid in [
        "2026-12-24T09:00:00Z",
        "2026-12-24T09:00:00.1Z",
        "2026-12-24T09:00:00.123456789Z",
        "2024-02-29T23:59:59.999Z",
        "2000-02-29T00:00:00Z",
    ] {
        assert_eq!(Timestamp::new(valid).unwrap().as_str(), valid);
    }

    for invalid in [
        "",
        "2026-12-24",
        "2026-12-24T09:00:00",
        "2026-12-24T09:00:00+00:00",
        "2026-12-24T09:00:00-05:00",
        "2026-12-24t09:00:00z",
        "2026-12-24 09:00:00Z",
        "2026-12-24T09:00:00.Z",
        "2026-12-24T09:00:00.0123456789Z",
        "2026-12-24T09:00:00,123Z",
        "2026-13-24T09:00:00Z",
        "2026-00-24T09:00:00Z",
        "2026-12-00T09:00:00Z",
        "2026-12-32T09:00:00Z",
        "2026-02-29T09:00:00Z",
        "1900-02-29T09:00:00Z",
        "2026-04-31T09:00:00Z",
        "2026-12-24T24:00:00Z",
        "2026-12-24T09:60:00Z",
        "2026-12-24T09:00:60Z",
        "2026-12-24T09:00:00ZZ",
        " 2026-12-24T09:00:00Z",
    ] {
        assert_eq!(
            Timestamp::new(invalid),
            Err(ContractError::InvalidTimestamp),
            "debió rechazar timestamp {invalid:?}"
        );
    }
}

#[test]
fn sha256_display_scale_and_text_limits_follow_the_contract() {
    let digest = "0123456789abcdef".repeat(4);
    assert_eq!(Sha256Digest::new(digest.clone()).unwrap().as_str(), digest);
    for invalid in [
        "0123456789abcdef".repeat(3),
        "0123456789ABCDEF".repeat(4),
        format!("g{}", "0".repeat(63)),
        "0".repeat(65),
    ] {
        assert_eq!(
            Sha256Digest::new(invalid),
            Err(ContractError::InvalidSha256)
        );
    }

    let mut session = minimal_session();
    session.environment.display_scale_percent = Some(25);
    assert!(session.validate().is_ok());
    session.environment.display_scale_percent = Some(500);
    assert!(session.validate().is_ok());
    for invalid_scale in [0, 24, 501, u16::MAX] {
        session.environment.display_scale_percent = Some(invalid_scale);
        assert_eq!(session.validate(), Err(ContractError::InvalidDisplayScale));
    }
    session.environment.display_scale_percent = None;

    session.title = "t".repeat(MAX_TITLE_CHARS);
    assert!(session.validate().is_ok());
    session.title = "t".repeat(MAX_TITLE_CHARS + 1);
    assert!(matches!(
        session.validate(),
        Err(ContractError::TextTooLong {
            field: "session.title",
            max: MAX_TITLE_CHARS,
            ..
        })
    ));
    session.title = "Sesión mínima sintética".to_owned();

    session.environment.os_version = "o".repeat(MAX_FIELD_CHARS);
    assert!(session.validate().is_ok());
    session.environment.os_version = "o".repeat(MAX_FIELD_CHARS + 1);
    assert!(matches!(
        session.validate(),
        Err(ContractError::TextTooLong {
            field: "environment.os_version",
            max: MAX_FIELD_CHARS,
            ..
        })
    ));
    session.environment.os_version = "Windows 11 Pro 23H2".to_owned();

    session.outcome = Some(ExpectedObserved {
        verdict: Verdict::Inconclusive,
        expected: "e".repeat(MAX_LONG_TEXT_CHARS),
        observed: "observado\ncon dos líneas\ty tabulador".to_owned(),
        notes: None,
    });
    assert!(session.validate().is_ok());
    session.outcome.as_mut().unwrap().expected = "e".repeat(MAX_LONG_TEXT_CHARS + 1);
    assert!(matches!(
        session.validate(),
        Err(ContractError::TextTooLong {
            field: "outcome.expected",
            max: MAX_LONG_TEXT_CHARS,
            ..
        })
    ));

    session.outcome.as_mut().unwrap().expected = "esperado".to_owned();
    session.outcome.as_mut().unwrap().observed = "con\u{0007}control".to_owned();
    assert_eq!(
        session.validate(),
        Err(ContractError::InvalidText {
            field: "outcome.observed",
            reason: "carácter de control no permitido",
        })
    );
}

#[test]
fn single_line_fields_reject_empty_controls_and_newlines() {
    let mut session = minimal_session();
    for invalid_title in ["", "   ", "dos\nlíneas", "tabulador\t", "retorno\r"] {
        session.title = invalid_title.to_owned();
        assert!(
            matches!(
                session.validate(),
                Err(ContractError::InvalidText {
                    field: "session.title",
                    ..
                })
            ),
            "debió rechazar título {invalid_title:?}"
        );
    }
    session.title = "Título válido".to_owned();

    let mut marker_session = minimal_session();
    marker_session.events = vec![TimelineEvent {
        at_ms: 0,
        event: EventKind::Marker(MarkerEvent {
            kind: MarkerKind::Step,
            label: "Paso\npartido".to_owned(),
        }),
    }];
    assert!(matches!(
        marker_session.validate(),
        Err(ContractError::InvalidText {
            field: "marker.label",
            ..
        })
    ));

    let mut action_session = minimal_session();
    action_session.events = vec![TimelineEvent {
        at_ms: 0,
        event: EventKind::Action(ActionEvent {
            kind: ActionKind::TypeText,
            summary: "Texto\rcon retorno".to_owned(),
        }),
    }];
    assert!(matches!(
        action_session.validate(),
        Err(ContractError::InvalidText {
            field: "action.summary",
            ..
        })
    ));
}

#[test]
fn screenshot_dimensions_require_pairs_and_respect_bounds() {
    let mut session = minimal_session();
    let mut shot = common::screenshot("shot-001", "screenshots/a.png");
    session.screenshots = vec![shot.clone()];
    assert!(session.validate().is_ok());

    shot.width = Some(32_768);
    shot.height = Some(32_768);
    session.screenshots = vec![shot.clone()];
    assert!(session.validate().is_ok());

    shot.width = Some(1);
    shot.height = Some(1);
    session.screenshots = vec![shot.clone()];
    assert!(session.validate().is_ok());

    for (width, height) in [
        (Some(0), Some(1)),
        (Some(1), Some(0)),
        (Some(32_769), Some(10)),
        (Some(10), Some(32_769)),
        (Some(10), None),
        (None, Some(10)),
    ] {
        shot.width = width;
        shot.height = height;
        session.screenshots = vec![shot.clone()];
        assert_eq!(
            session.validate(),
            Err(ContractError::InvalidDimensions { index: 0 }),
            "dimensiones {width:?}x{height:?} debieron rechazarse"
        );
    }
}

#[test]
fn executable_is_a_plain_filename_without_path_or_secret_leak() {
    let mut session = minimal_session();
    for valid in ["app.exe", "contoso-notes_1.2.exe", "A", "a.b-c_d"] {
        session.application.executable = Some(valid.to_owned());
        assert!(session.validate().is_ok(), "ejecutable válido {valid:?}");
    }

    for invalid in [
        "C:\\Program Files\\app.exe",
        "C:app.exe",
        "app/path.exe",
        "app\\name.exe",
        ".app.exe",
        "app.exe.",
        "a..b.exe",
        "app name.exe",
        "app:stream.exe",
        "app\t.exe",
        "",
    ] {
        session.application.executable = Some(invalid.to_owned());
        let result = session.validate();
        assert!(
            matches!(
                result,
                Err(ContractError::InvalidExecutable)
                    | Err(ContractError::InvalidText {
                        field: "application.executable",
                        ..
                    })
            ),
            "ejecutable inválido {invalid:?} devolvió {result:?}"
        );
    }
}

#[test]
fn capture_policy_requires_redaction_and_valid_uia_limit() {
    let mut session = minimal_session();
    session.capture_policy.redact_secrets = false;
    assert_eq!(
        session.validate(),
        Err(ContractError::InvalidPolicy {
            reason: "redact_secrets debe ser true",
        })
    );

    session.capture_policy = policy(LogLevel::Info, 0);
    assert_eq!(
        session.validate(),
        Err(ContractError::InvalidPolicy {
            reason: "max_uia_nodes debe estar entre 1 y 500",
        })
    );
    session.capture_policy.max_uia_nodes = 501;
    assert!(matches!(
        session.validate(),
        Err(ContractError::InvalidPolicy { .. })
    ));
    session.capture_policy.max_uia_nodes = 500;
    assert!(session.validate().is_ok());

    for level in [
        LogLevel::Debug,
        LogLevel::Info,
        LogLevel::Warning,
        LogLevel::Error,
    ] {
        assert_eq!(level.as_str(), format!("{level:?}").to_lowercase());
    }
}

#[test]
fn collection_limits_and_empty_timeline_are_enforced() {
    let mut session = minimal_session();
    session.events.clear();
    assert_eq!(session.validate(), Err(ContractError::EmptyTimeline));

    session.events = (0..=10_000)
        .map(|index| common::marker(index, MarkerKind::Step, "Paso"))
        .collect();
    assert_eq!(
        session.validate(),
        Err(ContractError::TooManyItems {
            field: "events",
            max: 10_000,
        })
    );
    session.events = (0..10_000)
        .map(|index| common::marker(index, MarkerKind::Step, "Paso"))
        .collect();
    assert!(session.validate().is_ok());

    let mut shots_session = minimal_session();
    shots_session.screenshots = (0..=500)
        .map(|index| {
            common::screenshot(
                &format!("shot-{index}"),
                &format!("screenshots/captura-{index}.png"),
            )
        })
        .collect();
    assert_eq!(
        shots_session.validate(),
        Err(ContractError::TooManyItems {
            field: "screenshots",
            max: 500,
        })
    );
    shots_session.screenshots.pop();
    assert!(shots_session.validate().is_ok());
}

#[test]
fn uia_state_defaults_and_minimal_serialized_shape() {
    let json = r#"{
      "contract_version": "0.1",
      "session_id": "qa-uia-min",
      "title": "Sesión UIA mínima",
      "captured_at": "2026-12-24T09:00:00Z",
      "environment": { "os_version": "Windows 11 Pro 23H2" },
      "application": { "name": "App sintética" },
      "capture_policy": { "minimum_log_level": "info", "max_uia_nodes": 5, "redact_secrets": true },
      "screenshots": [],
      "events": [{
        "at_ms": 0,
        "event": {
          "type": "uia",
          "nodes": [{
            "id": "n1",
            "control_type": "Button",
            "state": { "enabled": true }
          }]
        }
      }]
    }"#;
    let session: TraceSession = serde_json::from_str(json).unwrap();
    session.validate().unwrap();
    let EventKind::Uia(UiaEvent { nodes, .. }) = &session.events[0].event else {
        panic!("se esperaba evento UIA");
    };
    assert_eq!(
        nodes[0].state,
        UiaState {
            enabled: true,
            focused: false,
            selected: false,
            expanded: None,
            checked: None,
            offscreen: false,
            read_only: false,
        }
    );
    let exported = session.to_json().unwrap();
    assert!(exported.contains("\"focused\": false"));
    assert!(exported.contains("\"selected\": false"));
    assert!(!exported.contains("\"expanded\""));
    assert!(!exported.contains("\"checked\""));
    assert!(!exported.contains("\"patterns\""));
    assert!(!exported.contains("\"parent_id\""));
}

#[test]
fn enum_labels_serialize_in_snake_case() {
    let marker_kinds = [
        (MarkerKind::Start, "start"),
        (MarkerKind::Step, "step"),
        (MarkerKind::Checkpoint, "checkpoint"),
        (MarkerKind::Anomaly, "anomaly"),
        (MarkerKind::End, "end"),
    ];
    for (kind, expected) in marker_kinds {
        assert_eq!(kind.as_str(), expected);
        assert_eq!(
            serde_json::to_string(&kind).unwrap(),
            format!("\"{expected}\"")
        );
    }

    let action_kinds = [
        (ActionKind::Launch, "launch"),
        (ActionKind::Focus, "focus"),
        (ActionKind::Click, "click"),
        (ActionKind::DoubleClick, "double_click"),
        (ActionKind::RightClick, "right_click"),
        (ActionKind::TypeText, "type_text"),
        (ActionKind::PressKey, "press_key"),
        (ActionKind::Select, "select"),
        (ActionKind::Invoke, "invoke"),
        (ActionKind::Wait, "wait"),
        (ActionKind::Custom, "custom"),
    ];
    for (kind, expected) in action_kinds {
        assert_eq!(kind.as_str(), expected);
        assert_eq!(
            serde_json::to_string(&kind).unwrap(),
            format!("\"{expected}\"")
        );
    }

    let log_levels = [
        (LogLevel::Debug, "debug"),
        (LogLevel::Info, "info"),
        (LogLevel::Warning, "warning"),
        (LogLevel::Error, "error"),
    ];
    for (level, expected) in log_levels {
        assert_eq!(level.as_str(), expected);
        assert_eq!(
            serde_json::to_string(&level).unwrap(),
            format!("\"{expected}\"")
        );
    }

    let verdicts = [
        (Verdict::Pass, "pass"),
        (Verdict::Fail, "fail"),
        (Verdict::Blocked, "blocked"),
        (Verdict::Inconclusive, "inconclusive"),
    ];
    for (verdict, expected) in verdicts {
        assert_eq!(verdict.as_str(), expected);
        assert_eq!(
            serde_json::to_string(&verdict).unwrap(),
            format!("\"{expected}\"")
        );
    }

    assert_eq!(ContractVersion::CURRENT, ContractVersion::V0_1);
    assert_eq!(ContractVersion::AS_STR, "0.1");
    assert_eq!(ContractVersion::default().to_string(), "0.1");
}

#[test]
fn log_event_filtered_applies_maximum_length_and_validation() {
    let raw = "x".repeat(2_000);
    let event = LogEvent::filtered(LogLevel::Info, id("app.synthetic"), &raw).unwrap();
    assert_eq!(event.message, raw);
    assert_eq!(event.message.chars().count(), 2_000);

    let long_raw = "y".repeat(2_500);
    let event = LogEvent::filtered(LogLevel::Info, id("app.synthetic"), &long_raw).unwrap();
    assert_eq!(event.message.chars().count(), 2_000);
    assert!(event.message.ends_with('…'));

    let empty = LogEvent::filtered(LogLevel::Info, id("app.synthetic"), "   ");
    assert_eq!(
        empty,
        Err(ContractError::InvalidText {
            field: "log.message",
            reason: "no puede estar vacío",
        })
    );
}
