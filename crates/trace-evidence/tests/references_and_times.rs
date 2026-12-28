mod common;

use common::{action, id, marker, minimal_session, policy, screenshot, screenshot_event, uia_node};
use trace_evidence::{
    ContractError, EventKind, LogEvent, LogLevel, MarkerKind, TimelineEvent, TraceSession,
    UiaEvent, UiaNode, UiaRect, UiaState,
};

#[test]
fn screenshot_references_must_exist_and_duplicate_ids_are_rejected() {
    let mut session = minimal_session();
    session.events = vec![screenshot_event(10, "shot-inexistente")];
    assert_eq!(
        session.validate(),
        Err(ContractError::UnknownScreenshot { event_index: 0 })
    );
    assert_eq!(
        session.to_json(),
        Err(ContractError::UnknownScreenshot { event_index: 0 })
    );
    assert_eq!(
        session.to_markdown(),
        Err(ContractError::UnknownScreenshot { event_index: 0 })
    );

    let mut session = minimal_session();
    session.events = vec![
        marker(0, MarkerKind::Start, "Inicio"),
        screenshot_event(5, "fantasma"),
    ];
    assert_eq!(
        session.validate(),
        Err(ContractError::UnknownScreenshot { event_index: 1 })
    );

    let mut session = minimal_session();
    session.screenshots = vec![
        screenshot("shot-001", "screenshots/a.png"),
        screenshot("shot-001", "screenshots/b.png"),
    ];
    assert_eq!(
        session.validate(),
        Err(ContractError::DuplicateScreenshotId { index: 1 })
    );
}

#[test]
fn screenshots_can_be_unreferenced_or_referenced_multiple_times() {
    let mut session = minimal_session();
    session.screenshots = vec![
        screenshot("shot-001", "screenshots/a.png"),
        screenshot("shot-sin-evento", "screenshots/b.png"),
    ];
    session.events = vec![
        screenshot_event(10, "shot-001"),
        screenshot_event(10, "shot-001"),
        marker(20, MarkerKind::End, "Fin"),
    ];
    session
        .validate()
        .expect("referencias repetidas y captura huérfana válidas");
    let markdown = session.to_markdown().unwrap();
    assert_eq!(markdown.matches("screenshots/a.png").count() >= 3, true);
    assert_eq!(markdown.matches("screenshots/b.png").count(), 1);
}

#[test]
fn timeline_offsets_must_be_non_decreasing_and_equal_offsets_are_allowed() {
    let mut session = minimal_session();
    session.events = vec![
        marker(0, MarkerKind::Start, "Inicio"),
        marker(100, MarkerKind::Step, "Paso"),
        marker(100, MarkerKind::Checkpoint, "Checkpoint"),
        marker(250, MarkerKind::End, "Fin"),
    ];
    assert!(session.validate().is_ok());
    let markdown = session.to_markdown().unwrap();
    assert!(markdown.contains("### `00:00:00.100` · Marcador · paso"));
    assert!(markdown.contains("### `00:00:00.100` · Marcador · punto de control"));

    session.events = vec![
        marker(0, MarkerKind::Start, "Inicio"),
        marker(100, MarkerKind::Step, "Paso"),
        marker(99, MarkerKind::Checkpoint, "Retroceso"),
    ];
    assert_eq!(
        session.validate(),
        Err(ContractError::EventsOutOfOrder { index: 2 })
    );
    assert_eq!(
        session.to_json(),
        Err(ContractError::EventsOutOfOrder { index: 2 })
    );
    assert_eq!(
        session.to_markdown(),
        Err(ContractError::EventsOutOfOrder { index: 2 })
    );
}

#[test]
fn empty_timeline_and_negative_offsets_are_rejected() {
    let mut session = minimal_session();
    session.events.clear();
    assert_eq!(session.validate(), Err(ContractError::EmptyTimeline));

    let json = serde_json::json!({
        "contract_version": "0.1",
        "session_id": "qa-neg",
        "title": "Tiempo negativo",
        "captured_at": "2026-12-24T09:00:00Z",
        "environment": { "os_version": "Windows 11 Pro 23H2" },
        "application": { "name": "App" },
        "capture_policy": { "minimum_log_level": "info", "max_uia_nodes": 10, "redact_secrets": true },
        "screenshots": [],
        "events": [{ "at_ms": -1, "event": { "type": "marker", "kind": "start", "label": "Inicio" } }]
    });
    assert!(serde_json::from_value::<TraceSession>(json).is_err());
}

#[test]
fn log_level_below_minimum_policy_is_rejected_with_event_index() {
    let mut session = minimal_session();
    session.capture_policy = policy(LogLevel::Warning, 100);
    session.events = vec![
        marker(0, MarkerKind::Start, "Inicio"),
        TimelineEvent {
            at_ms: 10,
            event: EventKind::Log(
                LogEvent::filtered(LogLevel::Info, id("app.log"), "mensaje informativo").unwrap(),
            ),
        },
        TimelineEvent {
            at_ms: 20,
            event: EventKind::Log(
                LogEvent::filtered(LogLevel::Warning, id("app.log"), "mensaje de aviso").unwrap(),
            ),
        },
    ];
    assert_eq!(
        session.validate(),
        Err(ContractError::LogBelowPolicy { event_index: 1 })
    );

    session.capture_policy = policy(LogLevel::Debug, 100);
    session.events = vec![TimelineEvent {
        at_ms: 0,
        event: EventKind::Log(
            LogEvent::filtered(LogLevel::Debug, id("app.log"), "mensaje de depuración").unwrap(),
        ),
    }];
    assert!(session.validate().is_ok());
}

#[test]
fn uia_rejects_empty_snapshots_duplicate_ids_and_unknown_references() {
    let mut session = minimal_session();
    session.events = vec![TimelineEvent {
        at_ms: 0,
        event: EventKind::Uia(UiaEvent {
            window_title: None,
            focused_node_id: None,
            nodes: Vec::new(),
        }),
    }];
    assert_eq!(
        session.validate(),
        Err(ContractError::EmptyUiaSnapshot { event_index: 0 })
    );

    let state = UiaState {
        enabled: true,
        ..UiaState::default()
    };
    session.events = vec![TimelineEvent {
        at_ms: 0,
        event: EventKind::Uia(UiaEvent {
            window_title: None,
            focused_node_id: None,
            nodes: vec![
                uia_node("n1", None, "Window", None, None, state, &[]),
                uia_node("n1", None, "Button", None, None, state, &[]),
            ],
        }),
    }];
    assert_eq!(
        session.validate(),
        Err(ContractError::DuplicateUiaNodeId {
            event_index: 0,
            node_index: 1,
        })
    );

    session.events = vec![TimelineEvent {
        at_ms: 0,
        event: EventKind::Uia(UiaEvent {
            window_title: None,
            focused_node_id: None,
            nodes: vec![uia_node(
                "n1",
                Some("padre-fantasma"),
                "Button",
                None,
                None,
                state,
                &[],
            )],
        }),
    }];
    assert_eq!(
        session.validate(),
        Err(ContractError::UnknownUiaParent {
            event_index: 0,
            node_index: 0,
        })
    );

    session.events = vec![TimelineEvent {
        at_ms: 0,
        event: EventKind::Uia(UiaEvent {
            window_title: None,
            focused_node_id: Some(id("n2")),
            nodes: vec![uia_node("n1", None, "Window", None, None, state, &[])],
        }),
    }];
    assert_eq!(
        session.validate(),
        Err(ContractError::UnknownUiaFocus { event_index: 0 })
    );
}

#[test]
fn uia_parent_cycles_are_rejected() {
    let state = UiaState {
        enabled: true,
        ..UiaState::default()
    };

    let self_cycle = vec![uia_node("n1", Some("n1"), "Window", None, None, state, &[])];
    let two_cycle = vec![
        uia_node("n1", Some("n2"), "Window", None, None, state, &[]),
        uia_node("n2", Some("n1"), "Button", None, None, state, &[]),
    ];
    let three_cycle = vec![
        uia_node("n1", None, "Window", None, None, state, &[]),
        uia_node("n2", Some("n3"), "Group", None, None, state, &[]),
        uia_node("n3", Some("n2"), "Button", None, None, state, &[]),
    ];
    let acyclic = vec![
        uia_node("n1", None, "Window", None, None, state, &[]),
        uia_node("n2", Some("n1"), "Group", None, None, state, &[]),
        uia_node("n3", Some("n2"), "Button", None, None, state, &[]),
    ];

    for nodes in [self_cycle, two_cycle, three_cycle] {
        let mut session = minimal_session();
        session.events = vec![TimelineEvent {
            at_ms: 0,
            event: EventKind::Uia(UiaEvent {
                window_title: None,
                focused_node_id: None,
                nodes,
            }),
        }];
        assert_eq!(
            session.validate(),
            Err(ContractError::UiaParentCycle { event_index: 0 })
        );
    }

    let mut valid = minimal_session();
    valid.events = vec![TimelineEvent {
        at_ms: 0,
        event: EventKind::Uia(UiaEvent {
            window_title: None,
            focused_node_id: Some(id("n3")),
            nodes: acyclic,
        }),
    }];
    assert!(valid.validate().is_ok());
}

#[test]
fn uia_policy_node_limit_bounds_patterns_and_text_are_validated() {
    let state = UiaState {
        enabled: true,
        ..UiaState::default()
    };
    let mut session = minimal_session();
    session.capture_policy = policy(LogLevel::Info, 2);
    let node = |suffix: &str| {
        uia_node(
            &format!("n{suffix}"),
            None,
            "Button",
            None,
            None,
            state,
            &[],
        )
    };
    session.events = vec![TimelineEvent {
        at_ms: 0,
        event: EventKind::Uia(UiaEvent {
            window_title: None,
            focused_node_id: None,
            nodes: vec![node("1"), node("2"), node("3")],
        }),
    }];
    assert_eq!(
        session.validate(),
        Err(ContractError::UiaTooManyNodes {
            event_index: 0,
            max: 2,
        })
    );

    // La política manda aunque el máximo absoluto del contrato sea 500.
    let mut policy_bound = minimal_session();
    policy_bound.capture_policy = policy(LogLevel::Info, 500);
    policy_bound.events = vec![TimelineEvent {
        at_ms: 0,
        event: EventKind::Uia(UiaEvent {
            window_title: None,
            focused_node_id: None,
            nodes: (1..=501)
                .map(|index| uia_node(&format!("n{index}"), None, "Button", None, None, state, &[]))
                .collect(),
        }),
    }];
    assert_eq!(
        policy_bound.validate(),
        Err(ContractError::UiaTooManyNodes {
            event_index: 0,
            max: 500,
        })
    );

    let mut bounds_session = minimal_session();
    for (width, height) in [(0, 10), (10, 0), (100_001, 10), (10, 100_001)] {
        bounds_session.events = vec![TimelineEvent {
            at_ms: 0,
            event: EventKind::Uia(UiaEvent {
                window_title: None,
                focused_node_id: None,
                nodes: vec![uia_node(
                    "n1",
                    None,
                    "Button",
                    None,
                    Some((0, 0, width, height)),
                    state,
                    &[],
                )],
            }),
        }];
        assert_eq!(
            bounds_session.validate(),
            Err(ContractError::InvalidBounds {
                event_index: 0,
                node_index: 0,
            })
        );
    }
    bounds_session.events = vec![TimelineEvent {
        at_ms: 0,
        event: EventKind::Uia(UiaEvent {
            window_title: None,
            focused_node_id: None,
            nodes: vec![uia_node(
                "n1",
                None,
                "Button",
                None,
                Some((-100, -200, 100_000, 100_000)),
                state,
                &[],
            )],
        }),
    }];
    assert!(bounds_session.validate().is_ok());

    let mut patterns_session = minimal_session();
    let patterns: Vec<String> = (0..=16).map(|index| format!("Patrón{index}")).collect();
    patterns_session.events = vec![TimelineEvent {
        at_ms: 0,
        event: EventKind::Uia(UiaEvent {
            window_title: None,
            focused_node_id: None,
            nodes: vec![UiaNode {
                id: id("n1"),
                parent_id: None,
                control_type: "Button".to_owned(),
                name: None,
                automation_id: None,
                class_name: None,
                bounds: Some(UiaRect {
                    left: 0,
                    top: 0,
                    width: 10,
                    height: 10,
                }),
                state,
                patterns,
            }],
        }),
    }];
    assert_eq!(
        patterns_session.validate(),
        Err(ContractError::TooManyPatterns {
            event_index: 0,
            node_index: 0,
            max: 16,
        })
    );

    let mut action_session = minimal_session();
    action_session.events = vec![action(
        0,
        trace_evidence::ActionKind::Click,
        "Clic\ninválido",
    )];
    assert!(matches!(
        action_session.validate(),
        Err(ContractError::InvalidText {
            field: "action.summary",
            ..
        })
    ));
}
