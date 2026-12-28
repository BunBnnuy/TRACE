mod common;

use common::{fixture_session, id, minimal_session, uia_node};
use trace_evidence::{
    filter_text, has_sensitive_content, redact_sensitive, ContractError, EventKind, LogEvent,
    LogLevel, MarkerKind, TimelineEvent, UiaEvent, UiaState, MAX_LABEL_CHARS, MAX_TITLE_CHARS,
    REDACTED,
};

#[test]
fn pem_private_key_blocks_are_fully_redacted() {
    for sample in [
        "-----BEGIN PRIVATE KEY-----\ncontenido-sintetico\n-----END PRIVATE KEY-----",
        "texto previo\n-----BEGIN RSA PRIVATE KEY-----\ncontenido-sintetico\n-----END RSA PRIVATE KEY-----",
        "-----BEGIN EC PRIVATE KEY-----\ncontenido-sintetico",
    ] {
        assert!(has_sensitive_content(sample));
        assert_eq!(redact_sensitive(sample), REDACTED);
        assert_eq!(redact_sensitive(&redact_sensitive(sample)), REDACTED);
        assert!(!has_sensitive_content(REDACTED));
    }
}

#[test]
fn profile_usernames_are_redacted_preserving_path_structure() {
    let windows = "C:\\Users\\persona-sintetica\\Documents\\nota.txt";
    assert_eq!(
        redact_sensitive(windows),
        "C:\\Users\\[REDACTADO]\\Documents\\nota.txt"
    );
    let unix = "/Users/persona-sintetica/Documentos/nota.txt";
    assert_eq!(
        redact_sensitive(unix),
        "/Users/[REDACTADO]/Documentos/nota.txt"
    );
    let repeated = "/Users/primera-sintetica/a y /users/segunda-sintetica/b";
    assert_eq!(
        redact_sensitive(repeated),
        "/Users/[REDACTADO]/a y /users/[REDACTADO]/b"
    );
    assert!(has_sensitive_content(windows));
    assert!(has_sensitive_content(unix));
    assert!(!has_sensitive_content("C:\\Users\\[REDACTADO]\\Documents"));
}

#[test]
fn url_embedded_credentials_are_redacted_not_the_host_or_path() {
    assert_eq!(
        redact_sensitive("https://usuario-sintetico:clave-sintetica@ejemplo.invalid/ruta?x=1"),
        "https://[REDACTADO]@ejemplo.invalid/ruta?x=1"
    );
    assert_eq!(
        redact_sensitive("ftp://usuario-sintetico:clave-sintetica@host.invalid/archivo"),
        "ftp://[REDACTADO]@host.invalid/archivo"
    );
    assert!(!has_sensitive_content("https://ejemplo.invalid/ruta?x=1"));
}

#[test]
fn jwt_shaped_and_prefixed_synthetic_tokens_are_redacted() {
    let jwt = "eyJzaW50ZXRpY28.eyJwYXlsb2Fk.sintetico-firma";
    let text = format!("inicio {jwt} final");
    assert_eq!(redact_sensitive(&text), "inicio [REDACTADO] final");
    assert!(has_sensitive_content(&text));

    let prefixed = [
        "ghp_sintetico0000000000000000",
        "github_pat_sintetico0000000000000000",
        "sk-sintetico0000000000",
        "xoxb-sintetico0000000000",
        "glpat-sintetico0000000000",
        "npm_sintetico0000000000",
        "AIzaSintetico00000000000000000000",
        "AKIA0123456789ABCDEF",
    ];
    for token in prefixed {
        assert!(has_sensitive_content(token), "debió detectar {token}");
        assert_eq!(redact_sensitive(token), REDACTED);
        let wrapped = format!("valor={token}");
        assert_eq!(redact_sensitive(&wrapped), format!("valor={REDACTED}"));
    }

    for short_or_unrelated in [
        "ghp_corto",
        "sk-corto",
        "xoxb-corto",
        "AKIA0123456789abcdef",
        "token_sin_patron_conocido",
    ] {
        assert_eq!(
            redact_sensitive(short_or_unrelated),
            short_or_unrelated,
            "no debió redactar {short_or_unrelated}"
        );
    }
}

#[test]
fn sensitive_assignments_query_strings_json_and_headers_are_redacted() {
    let cases = [
        ("password=clave-sintetica-123", "password=[REDACTADO]"),
        (
            "usuario=qa&password=clave-sintetica-123&tema=oscuro",
            "usuario=qa&password=[REDACTADO]&tema=oscuro",
        ),
        (
            "GET /api?access_token=token-sintetico&page=1",
            "GET /api?access_token=[REDACTADO]&page=1",
        ),
        (
            r#"{"user":"qa","password":"clave-sintetica-123","token":"token-sintetico-987"}"#,
            r#"{"user":"qa","password":"[REDACTADO]","token":"[REDACTADO]"}"#,
        ),
        (
            "Authorization: Bearer credencial-sintetica",
            "Authorization: [REDACTADO]",
        ),
        ("Cookie: session=abc123; tema=oscuro", "Cookie: [REDACTADO]"),
        (
            "Set-Cookie: id=xyz-sintetico; HttpOnly",
            "Set-Cookie: [REDACTADO]",
        ),
        (
            "Proxy-Authorization: Basic dXNlcjpwYXNz",
            "Proxy-Authorization: [REDACTADO]",
        ),
        ("api_key=api-sintetica", "api_key=[REDACTADO]"),
        ("secret=secreto-sintetico", "secret=[REDACTADO]"),
        (
            "client_secret=\"cs-sintetico\"",
            "client_secret=\"[REDACTADO]\"",
        ),
        ("session_id=sesion-sintetica", "session_id=[REDACTADO]"),
        (
            "connection_string=Server=sintetico;Password=clave",
            "connection_string=[REDACTADO];Password=[REDACTADO]",
        ),
        ("pin=1234", "pin=[REDACTADO]"),
        ("otp=654321", "otp=[REDACTADO]"),
        ("cvv=123", "cvv=[REDACTADO]"),
        ("signature=firma-sintetica", "signature=[REDACTADO]"),
    ];

    for (input, expected) in cases {
        assert_eq!(redact_sensitive(input), expected, "entrada: {input}");
        assert!(has_sensitive_content(input), "entrada sensible: {input}");
        assert_eq!(
            redact_sensitive(&redact_sensitive(input)),
            expected,
            "redacción no idempotente para {input}"
        );
        assert_eq!(filter_text(input, 1000), expected);
    }
}

#[test]
fn authentication_schemes_under_generic_keys_are_redacted_completely() {
    for scheme in ["Bearer", "Basic", "Token", "Negotiate"] {
        let input = format!("token: {scheme} valor-sintetico");
        assert_eq!(redact_sensitive(&input), "token: [REDACTADO]");
        assert_eq!(
            redact_sensitive("password: Bearer valor-sintetico"),
            "password: [REDACTADO]"
        );
    }
}

#[test]
fn already_redacted_values_are_preserved_and_redaction_is_idempotent() {
    let already = [
        "[REDACTADO]",
        "password=[REDACTADO]",
        "Authorization: [REDACTADO]",
        "https://[REDACTADO]@ejemplo.invalid/ruta",
        "C:\\Users\\[REDACTADO]\\Documents",
    ];
    for value in already {
        assert_eq!(redact_sensitive(value), value);
        assert!(!has_sensitive_content(value));
    }

    let inputs = [
        "C:\\Users\\persona-sintetica\\Documents",
        "https://usuario:clave@ejemplo.invalid/ruta",
        "eyJzaW50ZXRpY28.eyJwYXlsb2Fk.sintetico-firma",
        "token=valor-sintetico",
        "Authorization: Bearer valor-sintetico",
        "-----BEGIN PRIVATE KEY-----\ncontenido\n-----END PRIVATE KEY-----",
    ];
    for input in inputs {
        let once = redact_sensitive(input);
        let twice = redact_sensitive(&once);
        assert_eq!(once, twice, "idempotencia fallida para {input}");
        assert!(!has_sensitive_content(&once));
    }
}

#[test]
fn filter_text_counts_unicode_chars_redacts_first_and_truncates_with_ellipsis() {
    assert_eq!(filter_text("", 10), "");
    assert_eq!(filter_text("abc", 0), "");
    assert_eq!(filter_text("áéíóú", 5), "áéíóú");
    assert_eq!(filter_text("áéíóú", 4), "áéí…");
    assert_eq!(filter_text("áéíóú", 4).chars().count(), 4);
    assert_eq!(filter_text("😀😀😀", 2), "😀…");
    assert_eq!(filter_text("😀😀😀", 2).chars().count(), 2);
    assert_eq!(
        filter_text("password=clave-sintetica", 200),
        "password=[REDACTADO]"
    );

    let truncated = filter_text("password=clave-sintetica", 12);
    assert_eq!(truncated.chars().count(), 12);
    assert!(truncated.ends_with('…'));
    assert!(!truncated.contains("clave"));
    assert!(!truncated.contains("sintetica"));
}

#[test]
fn log_event_filtered_redacts_truncates_and_rejects_empty_results() {
    let raw = format!("token=token-sintetico {}", "x".repeat(2_100));
    let event = LogEvent::filtered(LogLevel::Warning, id("app.synthetic"), &raw).unwrap();
    assert_eq!(event.message.chars().count(), 2000);
    assert!(event.message.ends_with('…'));
    assert!(event.message.starts_with("token=[REDACTADO] "));
    assert!(!event.message.contains("token-sintetico"));

    let pem = LogEvent::filtered(
        LogLevel::Error,
        id("app.synthetic"),
        "-----BEGIN PRIVATE KEY-----\ncontenido-sintetico\n-----END PRIVATE KEY-----",
    )
    .unwrap();
    assert_eq!(pem.message, REDACTED);

    let empty = LogEvent::filtered(LogLevel::Info, id("app.synthetic"), " \n\t ");
    assert_eq!(
        empty,
        Err(ContractError::InvalidText {
            field: "log.message",
            reason: "no puede estar vacío",
        })
    );
}

#[test]
fn validation_and_exports_reject_unredacted_secrets_without_leaking_values() {
    let secret = "clave-super-sintetica-123";

    let mut title_session = minimal_session();
    title_session.title = format!("Título con password={secret}");
    let title_error = title_session.validate().unwrap_err();
    assert_eq!(
        title_error,
        ContractError::InvalidText {
            field: "session.title",
            reason: "posible secreto sin redactar",
        }
    );
    assert!(!title_error.to_string().contains(secret));
    assert_eq!(title_session.to_json(), Err(title_error.clone()));
    assert_eq!(title_session.to_markdown(), Err(title_error));

    let mut marker_session = minimal_session();
    marker_session.events = vec![TimelineEvent {
        at_ms: 0,
        event: EventKind::Marker(trace_evidence::MarkerEvent {
            kind: MarkerKind::Step,
            label: format!("Paso con token=token-{secret}"),
        }),
    }];
    let marker_error = marker_session.validate().unwrap_err();
    assert!(matches!(
        marker_error,
        ContractError::InvalidText {
            field: "marker.label",
            reason: "posible secreto sin redactar",
        }
    ));
    assert!(!marker_error.to_string().contains(secret));
    assert!(!format!("{marker_error:?}").contains(secret));

    let mut log_session = minimal_session();
    log_session.events = vec![TimelineEvent {
        at_ms: 0,
        event: EventKind::Log(LogEvent {
            level: LogLevel::Info,
            source: id("app.synthetic"),
            message: format!("Authorization: Bearer {secret}"),
        }),
    }];
    let log_error = log_session.validate().unwrap_err();
    assert_eq!(
        log_error,
        ContractError::InvalidText {
            field: "log.message",
            reason: "posible secreto sin redactar",
        }
    );
    assert!(!log_error.to_string().contains(secret));

    let mut uia_session = minimal_session();
    let state = UiaState {
        enabled: true,
        ..UiaState::default()
    };
    uia_session.events = vec![TimelineEvent {
        at_ms: 0,
        event: EventKind::Uia(UiaEvent {
            window_title: None,
            focused_node_id: None,
            nodes: vec![uia_node(
                "n1",
                None,
                "Edit",
                Some(&format!("api_key=api-{secret}")),
                None,
                state,
                &[],
            )],
        }),
    }];
    let uia_error = uia_session.validate().unwrap_err();
    assert_eq!(
        uia_error,
        ContractError::InvalidText {
            field: "uia.node.name",
            reason: "posible secreto sin redactar",
        }
    );
    assert!(!uia_error.to_string().contains(secret));
}

#[test]
fn sanitized_redacts_all_free_text_without_touching_ids_paths_timestamps_or_structure() {
    let mut session = fixture_session();
    let secret_values = [
        "clave-sintetica-001",
        "token-sintetico-002",
        "api-sintetica-003",
        "secreto-sintetico-004",
        "firma-sintetica-005",
        "atributo-sintetico-006",
    ];

    session.title = "Título password=clave-sintetica-001".to_owned();
    session.environment.locale = Some("token=token-sintetico-002".to_owned());
    session.application.version = Some("api_key=api-sintetica-003".to_owned());
    if let Some(outcome) = &mut session.outcome {
        outcome.expected = "Esperado secret=secreto-sintetico-004\nsegunda línea".to_owned();
        outcome.observed = "Observado Authorization: Bearer token-sintetico-002".to_owned();
        outcome.notes = Some("Nota signature=firma-sintetica-005".to_owned());
    }
    session.screenshots[0].caption = Some("Caption con password=clave-sintetica-001".to_owned());
    if let EventKind::Marker(marker) = &mut session.events[0].event {
        marker.label = "Inicio token=token-sintetico-002".to_owned();
    }
    if let EventKind::Action(action) = &mut session.events[1].event {
        action.summary = "Acción api_key=api-sintetica-003".to_owned();
    }
    let mut touched_uia = false;
    let mut touched_log = false;
    for timeline_event in &mut session.events {
        match &mut timeline_event.event {
            EventKind::Uia(uia) if !touched_uia => {
                uia.window_title = Some("Ventana password=clave-sintetica-001".to_owned());
                uia.nodes[0].name = Some("Nodo token=token-sintetico-002".to_owned());
                uia.nodes[0].class_name = Some("Clase secret=secreto-sintetico-004".to_owned());
                uia.nodes[0].patterns = vec!["Patrón api_key=api-sintetica-003".to_owned()];
                touched_uia = true;
            }
            EventKind::Log(log) if !touched_log => {
                log.message = "Mensaje password=clave-sintetica-001".to_owned();
                touched_log = true;
            }
            _ => {}
        }
    }

    session
        .validate()
        .expect_err("la sesión original contiene secretos");
    let clean = session.sanitized();
    clean.validate().expect("la sesión saneada debe validar");

    assert_eq!(clean.contract_version, session.contract_version);
    assert_eq!(clean.session_id, session.session_id);
    assert_eq!(clean.captured_at, session.captured_at);
    assert_eq!(clean.screenshots[0].id, session.screenshots[0].id);
    assert_eq!(clean.screenshots[0].path, session.screenshots[0].path);
    assert_eq!(clean.screenshots[0].width, session.screenshots[0].width);
    assert_eq!(clean.events[0].at_ms, session.events[0].at_ms);
    assert_eq!(
        clean
            .events
            .iter()
            .map(|event| event.at_ms)
            .collect::<Vec<_>>(),
        session
            .events
            .iter()
            .map(|event| event.at_ms)
            .collect::<Vec<_>>()
    );

    let json = clean.to_json().unwrap();
    let markdown = clean.to_markdown().unwrap();
    for secret in secret_values {
        assert!(!json.contains(secret), "JSON filtró {secret}");
        assert!(!markdown.contains(secret), "Markdown filtró {secret}");
    }
    assert!(json.contains(REDACTED));
    assert!(markdown.contains(REDACTED));
    assert_eq!(clean.sanitized(), clean);
}

#[test]
fn sanitized_truncates_overlong_free_text_with_ellipsis_and_validates() {
    let mut session = minimal_session();
    session.title = "á".repeat(MAX_TITLE_CHARS + 50);
    if let EventKind::Marker(marker) = &mut session.events[0].event {
        marker.label = "b".repeat(MAX_LABEL_CHARS + 50);
    }
    session
        .validate()
        .expect_err("textos originales demasiado largos");

    let clean = session.sanitized();
    assert_eq!(clean.title.chars().count(), MAX_TITLE_CHARS);
    assert!(clean.title.ends_with('…'));
    let EventKind::Marker(marker) = &clean.events[0].event else {
        panic!("se esperaba marcador");
    };
    assert_eq!(marker.label.chars().count(), MAX_LABEL_CHARS);
    assert!(marker.label.ends_with('…'));
    clean
        .validate()
        .expect("la sesión saneada y recortada debe validar");
}
