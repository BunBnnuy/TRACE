mod common;

use common::{fixture_json, fixture_markdown, fixture_session, minimal_session};

#[test]
fn fixture_exports_are_byte_identical_across_repeated_calls_and_reconstructions() {
    let expected_json = fixture_json();
    let expected_markdown = fixture_markdown();
    assert!(expected_json.ends_with('\n'));
    assert!(expected_markdown.ends_with('\n'));

    for _ in 0..5 {
        let session = fixture_session();
        assert_eq!(session.to_json().unwrap(), expected_json);
        assert_eq!(session.to_markdown().unwrap(), expected_markdown);
        assert_eq!(
            trace_evidence::export_json(&session).unwrap(),
            expected_json
        );
        assert_eq!(
            trace_evidence::export_markdown(&session).unwrap(),
            expected_markdown
        );
    }
}

#[test]
fn json_roundtrip_between_exports_preserves_exact_bytes() {
    let expected_json = fixture_json();
    let expected_markdown = fixture_markdown();

    let mut current_json = expected_json.clone();
    let mut model = fixture_session();
    for _ in 0..3 {
        let reparsed: trace_evidence::TraceSession =
            serde_json::from_str(&current_json).expect("reparsear JSON exportado");
        assert_eq!(reparsed, model);
        let exported = reparsed.to_json().unwrap();
        assert_eq!(exported, expected_json);
        assert_eq!(reparsed.to_markdown().unwrap(), expected_markdown);
        current_json = exported;
        model = reparsed;
    }
}

#[test]
fn clean_fixture_sanitization_is_a_no_op_and_deterministic() {
    let fixture = fixture_session();
    let sanitized_once = fixture.sanitized();
    let sanitized_twice = fixture.sanitized();
    assert_eq!(sanitized_once, fixture);
    assert_eq!(sanitized_once, sanitized_twice);
    assert_eq!(sanitized_once.to_json().unwrap(), fixture_json());
    assert_eq!(sanitized_once.to_markdown().unwrap(), fixture_markdown());
}

#[test]
fn json_formatting_is_pretty_two_space_utf8_with_final_newline() {
    let session = minimal_session();
    let json = session.to_json().unwrap();
    let markdown = session.to_markdown().unwrap();

    assert!(json
        .starts_with("{\n  \"contract_version\": \"0.1\",\n  \"session_id\": \"qa-min-0001\",\n"));
    assert!(json.ends_with("}\n"));
    assert!(!json.ends_with("}\n\n"));
    assert!(std::str::from_utf8(json.as_bytes()).is_ok());
    assert!(std::str::from_utf8(markdown.as_bytes()).is_ok());
    assert!(markdown.ends_with('\n'));
    assert!(markdown.contains("Aplicación sintética"));

    let repeated_json: Vec<String> = (0..3).map(|_| session.to_json().unwrap()).collect();
    let repeated_markdown: Vec<String> = (0..3).map(|_| session.to_markdown().unwrap()).collect();
    assert!(repeated_json.iter().all(|value| value == &json));
    assert!(repeated_markdown.iter().all(|value| value == &markdown));
}

#[test]
fn deterministic_export_of_constructed_multi_event_session() {
    let mut session = minimal_session();
    session.screenshots = vec![
        common::screenshot("shot-b", "screenshots/b.png"),
        common::screenshot("shot-a", "screenshots/a.png"),
    ];
    session.events = vec![
        common::screenshot_event(10, "shot-b"),
        common::screenshot_event(10, "shot-a"),
        common::marker(20, trace_evidence::MarkerKind::End, "Fin"),
    ];
    session.environment.locale = Some("es-ES".to_owned());
    session.application.executable = Some("app.exe".to_owned());

    let first_json = session.to_json().unwrap();
    let first_markdown = session.to_markdown().unwrap();
    for _ in 0..10 {
        let freshly_parsed: trace_evidence::TraceSession =
            serde_json::from_str(&first_json).unwrap();
        assert_eq!(freshly_parsed.to_json().unwrap(), first_json);
        assert_eq!(freshly_parsed.to_markdown().unwrap(), first_markdown);
    }

    // El orden de salida sigue el orden del modelo, no un mapa hash.
    let a_pos = first_markdown.find("screenshots/a.png").unwrap();
    let b_pos = first_markdown.find("screenshots/b.png").unwrap();
    assert!(b_pos < a_pos);
}
