use trace_evidence::interaction::{
    export_interaction_json, AfterCaptureInfo, AfterCaptureStatus, ClickHit, InteractionPolicy,
    InteractionSession, PointerButton,
};
use trace_evidence::uia::{
    export_uia_json, export_uia_markdown, is_editable_control_type, UiaCaptureStatus,
    UiaClickEvent, UiaContractVersion, UiaControl, UiaControlRect, UiaEventKind,
    UiaInteractionSession, UiaNameOmission, UiaObservationEvent, UiaPolicy, UiaTargetScope,
    UiaTimelineEvent,
};
use trace_evidence::{
    CapturePolicy, ContractError, Identifier, MarkerEvent, MarkerKind, RelativePngPath, Screenshot,
    ScreenshotEvent, Sha256Digest, TargetApplication, Timestamp, UiaRect, UiaState,
    WindowsEnvironment,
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

fn safe_state() -> UiaState {
    UiaState {
        enabled: true,
        focused: false,
        selected: false,
        expanded: None,
        checked: Some(false),
        offscreen: false,
        read_only: false,
    }
}

fn button_control() -> UiaControl {
    UiaControl {
        automation_id: Some("btnSave".to_owned()),
        control_type: "Button".to_owned(),
        name: Some("Guardar cambios".to_owned()),
        name_omitted: None,
        state: safe_state(),
        rect: UiaControlRect {
            x: 10,
            y: 12,
            width: 110,
            height: 32,
        },
    }
}

fn click_event(
    at_ms: u64,
    button: PointerButton,
    before: Option<&str>,
    after: AfterCaptureInfo,
    observation_id: Option<&str>,
) -> UiaTimelineEvent {
    UiaTimelineEvent {
        event_id: id("evt_0003"),
        at_ms,
        event: UiaEventKind::Click(UiaClickEvent {
            button,
            x: 120,
            y: 80,
            target_width: 516,
            target_height: 338,
            hit: ClickHit::Child,
            before_screenshot_id: before.map(id),
            after_capture: after,
            uia_observation_id: observation_id.map(id),
        }),
    }
}

fn valid_session() -> UiaInteractionSession {
    UiaInteractionSession {
        contract_version: UiaContractVersion::V0_3,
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
        uia_policy: UiaPolicy::default(),
        screenshots: vec![
            screenshot("captura-01", "screenshots/01-inicial.png", 516, 338),
            screenshot("captura-02", "screenshots/02-tras-clic.png", 516, 338),
        ],
        events: vec![
            UiaTimelineEvent {
                event_id: id("evt_0001"),
                at_ms: 0,
                event: UiaEventKind::Marker(MarkerEvent {
                    kind: MarkerKind::Start,
                    label: "Inicio de la sesión manual".to_owned(),
                }),
            },
            UiaTimelineEvent {
                event_id: id("evt_0002"),
                at_ms: 0,
                event: UiaEventKind::Screenshot(ScreenshotEvent {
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
                Some("evt_0004"),
            ),
            UiaTimelineEvent {
                event_id: id("evt_0004"),
                at_ms: 1300,
                event: UiaEventKind::UiaObservation(UiaObservationEvent {
                    click_event_id: id("evt_0003"),
                    status: UiaCaptureStatus::Captured,
                    control: Some(button_control()),
                }),
            },
            UiaTimelineEvent {
                event_id: id("evt_0005"),
                at_ms: 1720,
                event: UiaEventKind::Screenshot(ScreenshotEvent {
                    screenshot_id: id("captura-02"),
                }),
            },
            UiaTimelineEvent {
                event_id: id("evt_0006"),
                at_ms: 2600,
                event: UiaEventKind::Click(UiaClickEvent {
                    button: PointerButton::Right,
                    x: 120,
                    y: 80,
                    target_width: 516,
                    target_height: 338,
                    hit: ClickHit::Child,
                    before_screenshot_id: Some(id("captura-02")),
                    after_capture: AfterCaptureInfo {
                        status: AfterCaptureStatus::AmbiguousOverlap,
                        screenshot_id: None,
                        captured_at_ms: None,
                    },
                    uia_observation_id: Some(id("evt_0007")),
                }),
            },
            UiaTimelineEvent {
                event_id: id("evt_0007"),
                at_ms: 2600,
                event: UiaEventKind::UiaObservation(UiaObservationEvent {
                    click_event_id: id("evt_0006"),
                    status: UiaCaptureStatus::Timeout,
                    control: None,
                }),
            },
            UiaTimelineEvent {
                event_id: id("evt_0008"),
                at_ms: 3000,
                event: UiaEventKind::Marker(MarkerEvent {
                    kind: MarkerKind::End,
                    label: "Fin de la sesión manual".to_owned(),
                }),
            },
        ],
    }
}

#[test]
fn valid_uia_session_roundtrips_and_exports_deterministically() {
    let session = valid_session();
    session.validate().expect("sesión v0.3 válida");

    let json = export_uia_json(&session).expect("JSON v0.3");
    let reparsed: UiaInteractionSession = serde_json::from_str(&json).expect("reparsear JSON v0.3");
    assert_eq!(reparsed, session);
    assert_eq!(export_uia_json(&reparsed).unwrap(), json);
    assert!(json.starts_with("{\n  \"contract_version\": \"0.3\""));
    assert!(json.ends_with('\n'));
    assert!(json.contains("\"type\": \"uia_observation\""));
    assert!(json.contains("\"click_event_id\": \"evt_0003\""));
    assert!(json.contains("\"uia_observation_id\": \"evt_0004\""));
    assert!(json.contains("\"event_id\": \"evt_0004\""));
    assert!(json.contains("\"automation_id\": \"btnSave\""));
    assert!(json.contains("\"control_type\": \"Button\""));
    assert!(json.contains("\"name\": \"Guardar cambios\""));
    assert!(json.contains("\"rect\""));
    assert!(json.contains("\"status\": \"timeout\""));
    assert!(!json.contains("\"value\""));
    assert!(!json.contains("screen_x"));
    assert!(!json.contains("collects_keyboard\": true"));
    assert!(json.contains("\"opt_in\": true"));
    assert!(json.contains("\"collects_values\": false"));

    let markdown = export_uia_markdown(&session).expect("Markdown v0.3");
    assert_eq!(markdown, session.to_markdown().unwrap());
    assert!(markdown.contains("- **Contrato:** `0.3`"));
    assert!(markdown.contains("**Estado UIA:** capturado"));
    assert!(markdown.contains("`Button` · AutomationId `btnSave`"));
    assert!(markdown.contains("**Nombre seguro:** «Guardar cambios»"));
    assert!(markdown.contains("**Rectángulo relativo:** `x=10, y=12, 110×32` px"));
    assert!(markdown.contains("**Estado UIA:** no disponible (`timeout`)"));
    assert!(markdown.contains("Observación UIA"));
    assert!(markdown.contains("**Observación UIA:** `evt_0004`"));
}

#[test]
fn v03_rejects_wrong_versions_unknown_fields_and_any_value_field() {
    assert_eq!(UiaContractVersion::CURRENT, UiaContractVersion::V0_3);
    assert_eq!(UiaContractVersion::AS_STR, "0.3");
    assert_eq!(UiaContractVersion::default().to_string(), "0.3");
    assert_eq!(
        trace_evidence::interaction::InteractionContractVersion::CURRENT,
        trace_evidence::interaction::InteractionContractVersion::V0_2
    );
    assert_eq!(trace_evidence::ContractVersion::AS_STR, "0.1");

    let value = serde_json::to_value(valid_session()).unwrap();

    for wrong in ["0.1", "0.2", "0.4"] {
        let mut broken = value.clone();
        broken["contract_version"] = serde_json::json!(wrong);
        assert!(serde_json::from_value::<UiaInteractionSession>(broken).is_err());
    }

    let mut unknown_root = value.clone();
    unknown_root["campo_desconocido"] = serde_json::json!(true);
    assert!(serde_json::from_value::<UiaInteractionSession>(unknown_root).is_err());

    let mut unknown_observation = value.clone();
    unknown_observation["events"][3]["event"]["campo_desconocido"] = serde_json::json!(1);
    assert!(serde_json::from_value::<UiaInteractionSession>(unknown_observation).is_err());

    let mut value_field = value.clone();
    value_field["events"][3]["event"]["control"]["value"] = serde_json::json!("texto prohibido");
    assert!(serde_json::from_value::<UiaInteractionSession>(value_field).is_err());

    let mut root_value = value.clone();
    root_value["events"][3]["event"]["control"]["value"] = serde_json::json!(null);
    assert!(serde_json::from_value::<UiaInteractionSession>(root_value).is_err());

    let mut unknown_type = value;
    unknown_type["events"][0]["event"]["type"] = serde_json::json!("key");
    assert!(serde_json::from_value::<UiaInteractionSession>(unknown_type).is_err());
}

#[test]
fn uia_policy_is_opt_in_conservative_and_bounded_to_target_window_pid() {
    let base = valid_session();
    assert!(base.validate().is_ok());
    assert_eq!(
        serde_json::to_string(&UiaTargetScope::TargetWindowAndPid).unwrap(),
        "\"target_window_and_pid\""
    );

    let mutations: [fn(&mut UiaPolicy); 9] = [
        |policy| policy.opt_in = false,
        |policy| policy.collects_values = true,
        |policy| policy.collects_keyboard = true,
        |policy| policy.collects_text = true,
        |policy| policy.collects_clipboard = true,
        |policy| policy.collects_pointer_path = true,
        |policy| policy.excludes_sensitive_text = false,
        |policy| policy.excludes_passwords = false,
        |policy| policy.excludes_editable_field_names = false,
    ];
    for mutate in mutations {
        let mut policy = UiaPolicy::default();
        mutate(&mut policy);
        let mut session = base.clone();
        session.uia_policy = policy;
        assert!(matches!(
            session.validate(),
            Err(ContractError::InvalidInteraction { .. })
        ));
    }
}

#[test]
fn click_and_observation_references_are_bidirectional_strict_and_temporal() {
    let base = valid_session();

    let mut duplicate_id = base.clone();
    duplicate_id.events[1].event_id = id("evt_0001");
    assert!(matches!(
        duplicate_id.validate(),
        Err(ContractError::InvalidInteraction {
            field: "event.event_id",
            ..
        })
    ));

    let mut missing_click_ref = base.clone();
    let UiaEventKind::Click(click) = &mut missing_click_ref.events[2].event else {
        unreachable!()
    };
    click.uia_observation_id = None;
    assert!(matches!(
        missing_click_ref.validate(),
        Err(ContractError::InvalidInteraction {
            field: "click.uia_observation_id",
            ..
        })
    ));

    let mut wrong_click_ref = base.clone();
    let UiaEventKind::Click(click) = &mut wrong_click_ref.events[2].event else {
        unreachable!()
    };
    click.uia_observation_id = Some(id("evt_0007"));
    assert!(matches!(
        wrong_click_ref.validate(),
        Err(ContractError::InvalidInteraction {
            field: "click.uia_observation_id",
            ..
        })
    ));

    let mut unknown_click = base.clone();
    let UiaEventKind::UiaObservation(observation) = &mut unknown_click.events[3].event else {
        unreachable!()
    };
    observation.click_event_id = id("evt_9999");
    assert!(matches!(
        unknown_click.validate(),
        Err(ContractError::InvalidInteraction {
            field: "uia_observation.click_event_id",
            ..
        })
    ));

    let mut references_non_click = base.clone();
    let UiaEventKind::UiaObservation(observation) = &mut references_non_click.events[3].event
    else {
        unreachable!()
    };
    observation.click_event_id = id("evt_0001");
    assert!(matches!(
        references_non_click.validate(),
        Err(ContractError::InvalidInteraction {
            field: "uia_observation.click_event_id",
            ..
        })
    ));

    let mut observation_before_click = base.clone();
    observation_before_click.events.swap(2, 3);
    assert!(observation_before_click.validate().is_err());

    let mut observation_time_before = base.clone();
    observation_time_before.events[3].at_ms = 1200;
    assert!(observation_time_before.validate().is_err());

    let mut extra_observation = base.clone();
    extra_observation.events.insert(
        4,
        UiaTimelineEvent {
            event_id: id("evt_0099"),
            at_ms: 1301,
            event: UiaEventKind::UiaObservation(UiaObservationEvent {
                click_event_id: id("evt_0003"),
                status: UiaCaptureStatus::Timeout,
                control: None,
            }),
        },
    );
    assert!(matches!(
        extra_observation.validate(),
        Err(ContractError::InvalidInteraction {
            field: "click.uia_observation_id",
            ..
        })
    ));
}

#[test]
fn observation_status_must_match_control_presence_and_relative_rect() {
    let base = valid_session();

    let mut captured_without_control = base.clone();
    let UiaEventKind::UiaObservation(observation) = &mut captured_without_control.events[3].event
    else {
        unreachable!()
    };
    observation.control = None;
    assert!(matches!(
        captured_without_control.validate(),
        Err(ContractError::InvalidInteraction {
            field: "uia_observation.control",
            ..
        })
    ));

    let mut degraded_with_control = base.clone();
    let UiaEventKind::UiaObservation(observation) = &mut degraded_with_control.events[6].event
    else {
        unreachable!()
    };
    observation.control = Some(button_control());
    assert!(matches!(
        degraded_with_control.validate(),
        Err(ContractError::InvalidInteraction {
            field: "uia_observation.control",
            ..
        })
    ));

    let mut rect_outside = base.clone();
    let UiaEventKind::UiaObservation(observation) = &mut rect_outside.events[3].event else {
        unreachable!()
    };
    observation.control.as_mut().expect("control").rect.x = 500;
    assert!(matches!(
        rect_outside.validate(),
        Err(ContractError::InvalidInteraction {
            field: "uia.control.rect",
            ..
        })
    ));

    let mut zero_rect = base;
    let UiaEventKind::UiaObservation(observation) = &mut zero_rect.events[3].event else {
        unreachable!()
    };
    observation.control.as_mut().expect("control").rect.width = 0;
    assert!(matches!(
        zero_rect.validate(),
        Err(ContractError::InvalidInteraction {
            field: "uia.control.rect",
            ..
        })
    ));
}

#[test]
fn editable_password_content_and_sensitive_names_are_rejected_or_sanitized() {
    let base = valid_session();

    for control_type in ["Edit", "Document", "ComboBox", "Spinner"] {
        assert!(is_editable_control_type(control_type));
        let mut broken = base.clone();
        {
            let UiaEventKind::UiaObservation(observation) = &mut broken.events[3].event else {
                unreachable!()
            };
            observation.control.as_mut().expect("control").control_type = control_type.to_owned();
        }
        assert!(matches!(
            broken.validate(),
            Err(ContractError::InvalidInteraction {
                field: "uia.control.name",
                ..
            })
        ));

        {
            let UiaEventKind::UiaObservation(observation) = &mut broken.events[3].event else {
                unreachable!()
            };
            let control = observation.control.as_mut().expect("control");
            control.name = None;
            control.name_omitted = Some(UiaNameOmission::EditableField);
        }
        assert!(
            broken.validate().is_ok(),
            "tipo editable saneado {control_type}"
        );
    }

    let mut password = base.clone();
    let UiaEventKind::UiaObservation(observation) = &mut password.events[3].event else {
        unreachable!()
    };
    let control = observation.control.as_mut().expect("control");
    control.control_type = "Edit".to_owned();
    control.name = None;
    control.name_omitted = Some(UiaNameOmission::PasswordField);
    assert!(password.validate().is_ok());

    let mut both_name_and_omitted = base.clone();
    let UiaEventKind::UiaObservation(observation) = &mut both_name_and_omitted.events[3].event
    else {
        unreachable!()
    };
    observation.control.as_mut().expect("control").name_omitted =
        Some(UiaNameOmission::NonLabelControl);
    assert!(matches!(
        both_name_and_omitted.validate(),
        Err(ContractError::InvalidInteraction {
            field: "uia.control.name",
            ..
        })
    ));

    let mut sensitive = base.clone();
    let secret = "password=secreto-sintetico-007";
    let UiaEventKind::UiaObservation(observation) = &mut sensitive.events[3].event else {
        unreachable!()
    };
    observation.control.as_mut().expect("control").name = Some(secret.to_owned());
    let error = sensitive.validate().unwrap_err();
    assert!(!error.to_string().contains(secret));

    let mut unsupported_type = base.clone();
    let UiaEventKind::UiaObservation(observation) = &mut unsupported_type.events[3].event else {
        unreachable!()
    };
    observation.control.as_mut().expect("control").control_type = "PasswordBox".to_owned();
    assert!(matches!(
        unsupported_type.validate(),
        Err(ContractError::InvalidInteraction {
            field: "uia.control.control_type",
            ..
        })
    ));

    let mut sensitive_automation_id = base.clone();
    let UiaEventKind::UiaObservation(observation) = &mut sensitive_automation_id.events[3].event
    else {
        unreachable!()
    };
    observation.control.as_mut().expect("control").automation_id =
        Some("token=valor-sintetico-008".to_owned());
    assert!(sensitive_automation_id.validate().is_err());

    let mut raw = base;
    let UiaEventKind::UiaObservation(observation) = &mut raw.events[3].event else {
        unreachable!()
    };
    let control = observation.control.as_mut().expect("control");
    control.name = Some(secret.to_owned());
    control.automation_id = Some("token=valor-sintetico-009".to_owned());
    let clean = raw.sanitized();
    clean.validate().expect("sesión saneada válida");
    let json = export_uia_json(&clean).expect("JSON saneado");
    assert!(!json.contains(secret));
    assert!(!json.contains("valor-sintetico-009"));
    let UiaEventKind::UiaObservation(observation) = &clean.events[3].event else {
        unreachable!()
    };
    let control = observation.control.as_ref().expect("control");
    assert_eq!(control.name, None);
    assert_eq!(control.name_omitted, Some(UiaNameOmission::SensitiveText));
    assert_eq!(control.automation_id, None);
}

#[test]
fn v02_session_stays_compatible_without_uia_fields() {
    let mut v02 = InteractionSession {
        contract_version: trace_evidence::interaction::InteractionContractVersion::V0_2,
        session_id: id("TRACE-20261224-101530"),
        title: "Sesión manual v0.2".to_owned(),
        captured_at: Timestamp::new("2026-12-24T10:15:30.000Z").expect("timestamp"),
        environment: WindowsEnvironment {
            os_version: "Windows 10.0".to_owned(),
            os_build: None,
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
        screenshots: vec![screenshot(
            "captura-01",
            "screenshots/01-inicial.png",
            516,
            338,
        )],
        events: vec![trace_evidence::interaction::InteractionTimelineEvent {
            at_ms: 0,
            event: trace_evidence::interaction::InteractionEventKind::Marker(MarkerEvent {
                kind: MarkerKind::Start,
                label: "Inicio".to_owned(),
            }),
        }],
    };
    assert!(v02.validate().is_ok());
    let json = export_interaction_json(&v02).expect("JSON v0.2");
    assert!(json.contains("\"contract_version\": \"0.2\""));
    assert!(!json.contains("uia_policy"));
    assert!(!json.contains("event_id"));
    assert!(!json.contains("uia_observation"));

    v02.title = "Sesión manual v0.2 actualizada".to_owned();
    assert!(export_interaction_json(&v02).is_ok());

    // El tipo UiaRect de v0.1 sigue disponible sin cambios.
    let rect = UiaRect {
        left: -10,
        top: 5,
        width: 20,
        height: 10,
    };
    assert_eq!(rect.width, 20);
}
