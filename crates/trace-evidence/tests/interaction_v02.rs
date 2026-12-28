use trace_evidence::interaction::{
    export_interaction_json, export_interaction_markdown, AfterCaptureInfo, AfterCaptureStatus,
    ClickEvent, ClickHit, InteractionContractVersion, InteractionEventKind, InteractionPolicy,
    InteractionSession, InteractionTimelineEvent, PointerButton, TargetScope,
};
use trace_evidence::{
    CapturePolicy, ContractError, Identifier, MarkerEvent, MarkerKind, RelativePngPath, Screenshot,
    ScreenshotEvent, Sha256Digest, TargetApplication, Timestamp, WindowsEnvironment,
};

fn id(value: &str) -> Identifier {
    Identifier::new(value).expect("identificador sintético")
}

fn screenshot(screenshot_id: &str, path: &str, width: u32, height: u32) -> Screenshot {
    Screenshot {
        id: id(screenshot_id),
        path: RelativePngPath::new(path).expect("ruta sintética"),
        caption: Some("Captura sintética".to_owned()),
        width: Some(width),
        height: Some(height),
        sha256: Some(Sha256Digest::new("ab".repeat(32)).expect("sha sintético")),
    }
}

fn click_event(
    at_ms: u64,
    button: PointerButton,
    before: Option<&str>,
    after: AfterCaptureInfo,
) -> InteractionTimelineEvent {
    InteractionTimelineEvent {
        at_ms,
        event: InteractionEventKind::Click(ClickEvent {
            button,
            x: 120,
            y: 80,
            target_width: 516,
            target_height: 338,
            hit: ClickHit::Child,
            before_screenshot_id: before.map(id),
            after_capture: after,
        }),
    }
}

fn valid_session() -> InteractionSession {
    InteractionSession {
        contract_version: InteractionContractVersion::V0_2,
        session_id: id("TRACE-20261224-101530"),
        title: "Sesión manual · App sintética".to_owned(),
        captured_at: Timestamp::new("2026-12-24T10:15:30.000Z").expect("timestamp"),
        environment: WindowsEnvironment {
            os_version: "Windows 10.0".to_owned(),
            os_build: Some("26300".to_owned()),
            locale: None,
            display_scale_percent: None,
        },
        application: TargetApplication {
            name: "app-sintetica.exe".to_owned(),
            version: None,
            executable: Some("app-sintetica.exe".to_owned()),
        },
        capture_policy: CapturePolicy::default(),
        interaction_policy: InteractionPolicy::default(),
        screenshots: vec![
            screenshot("captura-01", "screenshots/01-inicial.png", 516, 338),
            screenshot("captura-02", "screenshots/02-tras-clic.png", 516, 338),
        ],
        events: vec![
            InteractionTimelineEvent {
                at_ms: 0,
                event: InteractionEventKind::Marker(MarkerEvent {
                    kind: MarkerKind::Start,
                    label: "Inicio de la sesión manual".to_owned(),
                }),
            },
            InteractionTimelineEvent {
                at_ms: 0,
                event: InteractionEventKind::Screenshot(ScreenshotEvent {
                    screenshot_id: id("captura-01"),
                }),
            },
            click_event(
                1250,
                PointerButton::Left,
                Some("captura-01"),
                AfterCaptureInfo {
                    status: AfterCaptureStatus::Linked,
                    screenshot_id: Some(id("captura-02")),
                    captured_at_ms: Some(1720),
                },
            ),
            InteractionTimelineEvent {
                at_ms: 1720,
                event: InteractionEventKind::Screenshot(ScreenshotEvent {
                    screenshot_id: id("captura-02"),
                }),
            },
            click_event(
                2600,
                PointerButton::Right,
                Some("captura-02"),
                AfterCaptureInfo {
                    status: AfterCaptureStatus::AmbiguousOverlap,
                    screenshot_id: None,
                    captured_at_ms: None,
                },
            ),
            InteractionTimelineEvent {
                at_ms: 3000,
                event: InteractionEventKind::Marker(MarkerEvent {
                    kind: MarkerKind::End,
                    label: "Fin de la sesión manual".to_owned(),
                }),
            },
        ],
    }
}

#[test]
fn valid_interaction_session_roundtrips_and_exports_deterministically() {
    let session = valid_session();
    session.validate().expect("sesión v0.2 válida");

    let json = export_interaction_json(&session).expect("JSON v0.2");
    let reparsed: InteractionSession = serde_json::from_str(&json).expect("reparsear JSON v0.2");
    assert_eq!(reparsed, session);
    assert_eq!(reparsed.to_json().unwrap(), json);
    assert_eq!(export_interaction_json(&reparsed).unwrap(), json);

    assert!(json.starts_with("{\n  \"contract_version\": \"0.2\""));
    assert!(json.ends_with('\n'));
    assert!(json.contains("\"type\": \"click\""));
    assert!(json.contains("\"button\": \"left\""));
    assert!(json.contains("\"button\": \"right\""));
    assert!(json.contains("\"status\": \"linked\""));
    assert!(json.contains("\"status\": \"ambiguous_overlap\""));
    assert!(!json.contains("screen_x"));
    assert!(!json.contains("screen_y"));
    assert!(!json.contains("\"keyboard\""));
    assert!(!json.contains("\"clipboard\""));
    assert!(!json.contains("\"pointer_path\""));

    let markdown = export_interaction_markdown(&session).expect("Markdown v0.2");
    assert_eq!(markdown, session.to_markdown().unwrap());
    assert!(markdown.contains("# TRACE · Sesión manual `TRACE-20261224-101530`"));
    assert!(markdown.contains("- **Contrato:** `0.2`"));
    assert!(markdown.contains("solo clics izquierdo y derecho"));
    assert!(markdown.contains("**Posición relativa:** `x=120, y=80` de `516×338` px"));
    assert!(markdown.contains("**Zona:** hijo del objetivo"));
    assert!(markdown.contains("**Captura previa:** `captura-01`"));
    assert!(markdown.contains("**Captura posterior:** `captura-02` en `00:00:01.720`"));
    assert!(markdown.contains("**Captura posterior:** no vinculada (`ambiguous_overlap`)"));
    assert!(markdown.contains("![Captura sintética](screenshots/01-inicial.png)"));
    assert!(markdown.contains("![Captura sintética](screenshots/02-tras-clic.png)"));
}

#[test]
fn interaction_session_rejects_wrong_version_unknown_fields_and_unknown_event_types() {
    assert_eq!(
        InteractionContractVersion::CURRENT,
        InteractionContractVersion::V0_2
    );
    assert_eq!(InteractionContractVersion::AS_STR, "0.2");
    assert_eq!(InteractionContractVersion::default().to_string(), "0.2");

    let value = serde_json::to_value(valid_session()).unwrap();

    let mut wrong_version = value.clone();
    wrong_version["contract_version"] = serde_json::json!("0.1");
    assert!(serde_json::from_value::<InteractionSession>(wrong_version).is_err());

    let mut unknown_root = value.clone();
    unknown_root["campo_desconocido"] = serde_json::json!(true);
    assert!(serde_json::from_value::<InteractionSession>(unknown_root).is_err());

    let mut unknown_click = value.clone();
    unknown_click["events"][2]["event"]["screen_x"] = serde_json::json!(999);
    assert!(serde_json::from_value::<InteractionSession>(unknown_click).is_err());

    let mut unknown_event = value;
    unknown_event["events"][0]["event"]["type"] = serde_json::json!("key");
    assert!(serde_json::from_value::<InteractionSession>(unknown_event).is_err());
}

#[test]
fn click_coordinates_and_target_dimensions_are_bounded() {
    let mut session = valid_session();
    for (width, height, x, y) in [
        (0, 338, 0, 0),
        (516, 0, 0, 0),
        (516, 338, 516, 0),
        (516, 338, 0, 338),
        (32_769, 338, 0, 0),
        (516, 32_769, 0, 0),
    ] {
        let mut broken = session.clone();
        let InteractionEventKind::Click(click) = &mut broken.events[2].event else {
            unreachable!()
        };
        click.target_width = width;
        click.target_height = height;
        click.x = x;
        click.y = y;
        // Mantener la captura posterior vinculada coherente con las dimensiones.
        if let Some(screenshot) = broken.screenshots.get_mut(1) {
            screenshot.width = Some(width.max(1));
            screenshot.height = Some(height.max(1));
        }
        assert!(
            broken.validate().is_err(),
            "debió rechazar {width}x{height} con punto ({x},{y})"
        );
    }
    let InteractionEventKind::Click(click) = &mut session.events[2].event else {
        unreachable!()
    };
    click.x = 515;
    click.y = 337;
    assert!(session.validate().is_ok());
}

#[test]
fn interaction_policy_requires_only_clicks_relative_coordinates_and_no_extra_inputs() {
    let base = valid_session();
    assert!(base.validate().is_ok());

    let mut policy = InteractionPolicy::default();
    policy.buttons = vec![PointerButton::Left];
    let mut session = base.clone();
    session.interaction_policy = policy;
    assert!(matches!(
        session.validate(),
        Err(ContractError::InvalidInteraction {
            field: "interaction_policy.buttons",
            ..
        })
    ));

    let mut policy = InteractionPolicy::default();
    policy.buttons = vec![PointerButton::Left, PointerButton::Left];
    session.interaction_policy = policy;
    assert!(matches!(
        session.validate(),
        Err(ContractError::InvalidInteraction {
            field: "interaction_policy.buttons",
            ..
        })
    ));

    for mutate in [
        (|p: &mut InteractionPolicy| p.relative_coordinates = false) as fn(&mut InteractionPolicy),
        |p: &mut InteractionPolicy| p.collects_keyboard = true,
        |p: &mut InteractionPolicy| p.collects_text = true,
        |p: &mut InteractionPolicy| p.collects_clipboard = true,
        |p: &mut InteractionPolicy| p.collects_pointer_path = true,
    ] {
        let mut policy = InteractionPolicy::default();
        mutate(&mut policy);
        let mut session = base.clone();
        session.interaction_policy = policy;
        assert!(matches!(
            session.validate(),
            Err(ContractError::InvalidInteraction { .. })
        ));
    }

    let mut policy = InteractionPolicy::default();
    policy.target_scope = TargetScope::TargetAndChildren;
    assert_eq!(
        serde_json::to_string(&policy.target_scope).unwrap(),
        "\"target_and_children\""
    );
}

#[test]
fn screenshot_links_must_exist_be_temporal_and_consistent() {
    let base = valid_session();

    let mut missing_before = base.clone();
    let InteractionEventKind::Click(click) = &mut missing_before.events[2].event else {
        unreachable!()
    };
    click.before_screenshot_id = Some(id("captura-99"));
    assert!(matches!(
        missing_before.validate(),
        Err(ContractError::InvalidInteraction {
            field: "click.before_screenshot_id",
            ..
        })
    ));

    let mut future_before = base.clone();
    future_before.events[0].at_ms = 0;
    future_before.events[1].at_ms = 0;
    let InteractionEventKind::Click(click) = &mut future_before.events[2].event else {
        unreachable!()
    };
    click.before_screenshot_id = Some(id("captura-02"));
    assert!(matches!(
        future_before.validate(),
        Err(ContractError::InvalidInteraction {
            field: "click.before_screenshot_id",
            ..
        })
    ));

    let mut linked_without_id = base.clone();
    let InteractionEventKind::Click(click) = &mut linked_without_id.events[2].event else {
        unreachable!()
    };
    click.after_capture.screenshot_id = None;
    assert!(matches!(
        linked_without_id.validate(),
        Err(ContractError::InvalidInteraction {
            field: "click.after_capture.screenshot_id",
            ..
        })
    ));

    let mut after_not_later = base.clone();
    let InteractionEventKind::Click(click) = &mut after_not_later.events[2].event else {
        unreachable!()
    };
    click.after_capture.captured_at_ms = Some(1250);
    assert!(matches!(
        after_not_later.validate(),
        Err(ContractError::InvalidInteraction {
            field: "click.after_capture.captured_at_ms",
            ..
        })
    ));

    let mut after_time_mismatch = base.clone();
    let InteractionEventKind::Click(click) = &mut after_time_mismatch.events[2].event else {
        unreachable!()
    };
    click.after_capture.captured_at_ms = Some(1721);
    assert!(matches!(
        after_time_mismatch.validate(),
        Err(ContractError::InvalidInteraction {
            field: "click.after_capture.captured_at_ms",
            ..
        })
    ));

    let mut after_dimension_mismatch = base.clone();
    after_dimension_mismatch.screenshots[1].width = Some(500);
    assert!(matches!(
        after_dimension_mismatch.validate(),
        Err(ContractError::InvalidInteraction {
            field: "click.after_capture.screenshot_id",
            ..
        })
    ));

    let mut non_linked_with_id = base.clone();
    let InteractionEventKind::Click(click) = &mut non_linked_with_id.events[4].event else {
        unreachable!()
    };
    click.after_capture.screenshot_id = Some(id("captura-02"));
    assert!(matches!(
        non_linked_with_id.validate(),
        Err(ContractError::InvalidInteraction {
            field: "click.after_capture",
            ..
        })
    ));

    let mut duplicate_screenshot_event = base;
    duplicate_screenshot_event.events.insert(
        4,
        InteractionTimelineEvent {
            at_ms: 1800,
            event: InteractionEventKind::Screenshot(ScreenshotEvent {
                screenshot_id: id("captura-02"),
            }),
        },
    );
    assert!(matches!(
        duplicate_screenshot_event.validate(),
        Err(ContractError::InvalidInteraction {
            field: "screenshot_event",
            ..
        })
    ));
}

#[test]
fn timeline_must_be_ordered_nonempty_and_marker_text_is_validated() {
    let mut unordered = valid_session();
    let InteractionEventKind::Click(click) = &mut unordered.events[2].event else {
        unreachable!()
    };
    click.after_capture.captured_at_ms = Some(1720);
    unordered.events[2].at_ms = 1800;
    let InteractionEventKind::Click(click) = &mut unordered.events[2].event else {
        unreachable!()
    };
    click.before_screenshot_id = Some(id("captura-01"));
    assert_eq!(
        unordered.validate(),
        Err(ContractError::EventsOutOfOrder { index: 3 })
    );

    let mut empty = valid_session();
    empty.events.clear();
    assert_eq!(empty.validate(), Err(ContractError::EmptyTimeline));

    let mut bad_marker = valid_session();
    let InteractionEventKind::Marker(marker) = &mut bad_marker.events[0].event else {
        unreachable!()
    };
    marker.label = "dos\nlíneas".to_owned();
    assert!(matches!(
        bad_marker.validate(),
        Err(ContractError::InvalidText {
            field: "marker.label",
            ..
        })
    ));

    let mut empty_label = valid_session();
    let InteractionEventKind::Marker(marker) = &mut empty_label.events[0].event else {
        unreachable!()
    };
    marker.label = "   ".to_owned();
    assert!(matches!(
        empty_label.validate(),
        Err(ContractError::InvalidText {
            field: "marker.label",
            ..
        })
    ));
}

#[test]
fn sanitized_redacts_free_text_and_export_fails_closed_on_secrets() {
    let mut session = valid_session();
    session.title = "Sesión password=secreto-sintetico".to_owned();
    session.screenshots[0].caption = Some("Captura token=secreto-sintetico".to_owned());
    let InteractionEventKind::Marker(marker) = &mut session.events[0].event else {
        unreachable!()
    };
    marker.label = "Inicio con password=secreto-sintetico".to_owned();

    assert!(session.validate().is_err());
    assert!(session.to_json().is_err());
    assert!(session.to_markdown().is_err());

    let clean = session.sanitized();
    let json = clean.to_json().expect("JSON saneado");
    let markdown = clean.to_markdown().expect("Markdown saneado");
    assert!(!json.contains("secreto-sintetico"));
    assert!(!markdown.contains("secreto-sintetico"));
    assert!(json.contains("[REDACTADO]"));
    assert!(markdown.contains("REDACTADO"));
}

#[test]
fn markdown_escapes_free_text_and_deterministic_bytes_are_stable() {
    let mut session = valid_session();
    session.screenshots[0].caption = Some("Captura *sintética* <png>".to_owned());
    let InteractionEventKind::Marker(marker) = &mut session.events[0].event else {
        unreachable!()
    };
    marker.label = "Inicio [sin instrucciones] `x`".to_owned();

    let first = session.to_markdown().unwrap();
    let second = session.to_markdown().unwrap();
    assert_eq!(first, second);
    assert!(first.contains("Captura \\*sintética\\* \\<png\\>"));
    assert!(first.contains("Inicio \\[sin instrucciones\\] \\`x\\`"));
    assert!(first.ends_with('\n'));
}
