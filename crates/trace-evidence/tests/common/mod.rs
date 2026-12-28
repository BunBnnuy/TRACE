#![allow(dead_code)]

use std::fs;
use std::path::PathBuf;

use trace_evidence::{
    ActionEvent, ActionKind, CapturePolicy, ContractVersion, EventKind, Identifier, LogLevel,
    MarkerEvent, MarkerKind, RelativePngPath, Screenshot, ScreenshotEvent, TargetApplication,
    TimelineEvent, Timestamp, TraceSession, UiaNode, UiaRect, UiaState, WindowsEnvironment,
};

pub fn fixture_dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("examples")
        .join("synthetic")
}

pub fn fixture_json() -> String {
    fs::read_to_string(fixture_dir().join("session.json")).expect("leer fixture JSON")
}

pub fn fixture_markdown() -> String {
    fs::read_to_string(fixture_dir().join("session.md")).expect("leer fixture Markdown")
}

pub fn fixture_session() -> TraceSession {
    serde_json::from_str(&fixture_json()).expect("deserializar fixture sintético")
}

pub fn id(value: &str) -> Identifier {
    Identifier::new(value).expect("identificador sintético válido")
}

pub fn marker(at_ms: u64, kind: MarkerKind, label: &str) -> TimelineEvent {
    TimelineEvent {
        at_ms,
        event: EventKind::Marker(MarkerEvent {
            kind,
            label: label.to_owned(),
        }),
    }
}

pub fn action(at_ms: u64, kind: ActionKind, summary: &str) -> TimelineEvent {
    TimelineEvent {
        at_ms,
        event: EventKind::Action(ActionEvent {
            kind,
            summary: summary.to_owned(),
        }),
    }
}

pub fn screenshot(id_value: &str, path: &str) -> Screenshot {
    Screenshot {
        id: id(id_value),
        path: RelativePngPath::new(path).expect("ruta PNG sintética válida"),
        caption: None,
        width: None,
        height: None,
        sha256: None,
    }
}

pub fn screenshot_event(at_ms: u64, screenshot_id: &str) -> TimelineEvent {
    TimelineEvent {
        at_ms,
        event: EventKind::Screenshot(ScreenshotEvent {
            screenshot_id: id(screenshot_id),
        }),
    }
}

pub fn uia_node(
    node_id: &str,
    parent_id: Option<&str>,
    control_type: &str,
    name: Option<&str>,
    bounds: Option<(i32, i32, u32, u32)>,
    state: UiaState,
    patterns: &[&str],
) -> UiaNode {
    UiaNode {
        id: id(node_id),
        parent_id: parent_id.map(id),
        control_type: control_type.to_owned(),
        name: name.map(str::to_owned),
        automation_id: None,
        class_name: None,
        bounds: bounds.map(|(left, top, width, height)| UiaRect {
            left,
            top,
            width,
            height,
        }),
        state,
        patterns: patterns.iter().map(|value| (*value).to_owned()).collect(),
    }
}

pub fn minimal_session() -> TraceSession {
    TraceSession {
        contract_version: ContractVersion::V0_1,
        session_id: id("qa-min-0001"),
        title: "Sesión mínima sintética".to_owned(),
        captured_at: Timestamp::new("2026-12-24T09:00:00Z").unwrap(),
        environment: WindowsEnvironment {
            os_version: "Windows 11 Pro 23H2".to_owned(),
            os_build: None,
            locale: None,
            display_scale_percent: None,
        },
        application: TargetApplication {
            name: "Aplicación sintética".to_owned(),
            version: None,
            executable: None,
        },
        capture_policy: CapturePolicy::default(),
        outcome: None,
        screenshots: Vec::new(),
        events: vec![marker(0, MarkerKind::Start, "Inicio sintético")],
    }
}

pub fn policy(minimum_log_level: LogLevel, max_uia_nodes: u32) -> CapturePolicy {
    CapturePolicy {
        minimum_log_level,
        max_uia_nodes,
        redact_secrets: true,
    }
}
