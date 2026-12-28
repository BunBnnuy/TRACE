//! Ejemplo sintético autocontenido del contrato v0.1.
//!
//! Uso:
//! - `cargo run --example synthetic_session` imprime JSON y Markdown.
//! - `cargo run --example synthetic_session -- <directorio>` escribe
//!   `session.json` y `session.md` en ese directorio.
//!
//! No se incluyen binarios PNG: las rutas `screenshots/...png` son
//! referencias relativas de ejemplo que el bundle real debe aportar.

use std::error::Error;
use std::fs;
use std::io;
use std::path::PathBuf;

use trace_evidence::{
    export_json, export_markdown, ActionEvent, ActionKind, CapturePolicy, ContractError,
    ContractVersion, EventKind, ExpectedObserved, Identifier, LogEvent, LogLevel, MarkerEvent,
    MarkerKind, RelativePngPath, Screenshot, ScreenshotEvent, TargetApplication, TimelineEvent,
    Timestamp, TraceSession, UiaEvent, UiaNode, UiaRect, UiaState, Verdict, WindowsEnvironment,
};

fn main() -> Result<(), Box<dyn Error>> {
    let session = synthetic_session()?;
    let json = export_json(&session)?;
    let markdown = export_markdown(&session)?;

    let mut args = std::env::args_os().skip(1);
    if let Some(directory) = args.next() {
        if args.next().is_some() {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                "uso: synthetic_session [directorio_salida]",
            )
            .into());
        }
        let directory = PathBuf::from(directory);
        fs::create_dir_all(&directory)?;
        fs::write(directory.join("session.json"), json)?;
        fs::write(directory.join("session.md"), markdown)?;
    } else {
        print!("{json}");
        print!("\n--- MARKDOWN ---\n\n{markdown}");
    }
    Ok(())
}

fn synthetic_session() -> Result<TraceSession, ContractError> {
    let screenshots = vec![
        Screenshot {
            id: id("shot-001")?,
            path: RelativePngPath::new("screenshots/01-nota-inicial.png")?,
            caption: Some("Nota sintética con dos artículos antes de la acción".to_owned()),
            width: Some(1920),
            height: Some(1080),
            sha256: None,
        },
        Screenshot {
            id: id("shot-002")?,
            path: RelativePngPath::new("screenshots/02-tras-anadir.png")?,
            caption: Some("La nota sigue mostrando «Total: 2 artículos»".to_owned()),
            width: Some(1920),
            height: Some(1080),
            sha256: None,
        },
    ];

    let mut events = Vec::new();
    events.push(event(
        0,
        EventKind::Marker(MarkerEvent {
            kind: MarkerKind::Start,
            label: "Inicio de la reproducción sintética".to_owned(),
        }),
    ));
    events.push(event(
        250,
        EventKind::Action(ActionEvent {
            kind: ActionKind::Launch,
            summary: "Abrir Contoso Notas con una nota de prueba local".to_owned(),
        }),
    ));
    events.push(event(
        600,
        EventKind::Screenshot(ScreenshotEvent {
            screenshot_id: id("shot-001")?,
        }),
    ));
    events.push(event(
        900,
        EventKind::Uia(UiaEvent {
            window_title: Some("Contoso Notas — Nota de prueba".to_owned()),
            focused_node_id: Some(id("n3")?),
            nodes: initial_uia_nodes()?,
        }),
    ));
    events.push(event(
        1_050,
        EventKind::Marker(MarkerEvent {
            kind: MarkerKind::Step,
            label: "Paso 1: pulsar «Añadir ítem»".to_owned(),
        }),
    ));
    events.push(event(
        1_150,
        EventKind::Action(ActionEvent {
            kind: ActionKind::Click,
            summary: "Pulsar el botón «Añadir ítem»".to_owned(),
        }),
    ));
    events.push(event(
        1_200,
        EventKind::Action(ActionEvent {
            kind: ActionKind::Wait,
            summary: "Esperar a que termine la sincronización (máximo 2 s)".to_owned(),
        }),
    ));
    events.push(event(
        1_300,
        EventKind::Log(LogEvent::filtered(
            LogLevel::Info,
            id("contoso.notes")?,
            "Evento local: añadir_ítem iniciado (ítem de prueba 3).",
        )?),
    ));
    events.push(event(
        1_450,
        EventKind::Log(LogEvent::filtered(
            LogLevel::Warning,
            id("contoso.sync")?,
            "Sincronización diferida: respuesta simulada 503 para el ítem 3; se reintentará. Cabecera de autenticación: [REDACTADO].",
        )?),
    ));
    events.push(event(
        3_150,
        EventKind::Screenshot(ScreenshotEvent {
            screenshot_id: id("shot-002")?,
        }),
    ));
    events.push(event(
        3_250,
        EventKind::Uia(UiaEvent {
            window_title: Some("Contoso Notas — Nota de prueba".to_owned()),
            focused_node_id: None,
            nodes: final_uia_nodes()?,
        }),
    ));
    events.push(event(
        3_400,
        EventKind::Marker(MarkerEvent {
            kind: MarkerKind::Anomaly,
            label: "El total visible no cambia después de la sincronización".to_owned(),
        }),
    ));
    events.push(event(
        3_600,
        EventKind::Marker(MarkerEvent {
            kind: MarkerKind::End,
            label: "Fin de la reproducción sintética".to_owned(),
        }),
    ));

    let session = TraceSession {
        contract_version: ContractVersion::V0_1,
        session_id: id("qa-win-0001")?,
        title: "La nota no refleja el total actualizado tras añadir un ítem".to_owned(),
        captured_at: Timestamp::new("2026-12-24T09:00:00Z")?,
        environment: WindowsEnvironment {
            os_version: "Windows 11 Pro 23H2".to_owned(),
            os_build: Some("22631.4460".to_owned()),
            locale: Some("es-ES".to_owned()),
            display_scale_percent: Some(150),
        },
        application: TargetApplication {
            name: "Contoso Notas".to_owned(),
            version: Some("4.2.0".to_owned()),
            executable: Some("contoso-notes.exe".to_owned()),
        },
        capture_policy: CapturePolicy {
            minimum_log_level: LogLevel::Info,
            max_uia_nodes: 25,
            redact_secrets: true,
        },
        outcome: Some(ExpectedObserved {
            verdict: Verdict::Fail,
            expected: "Al pulsar «Añadir ítem», la nota muestra «Total: 3 artículos» y el botón «Añadir ítem» permanece habilitado.".to_owned(),
            observed: "La nota conserva «Total: 2 artículos»; el botón vuelve a estar habilitado tras 2 s y el registro muestra un aviso de sincronización diferida.".to_owned(),
            notes: Some("Escenario sintético para el contrato v0.1; la aplicación, la nota y las capturas referenciadas son ficticias.".to_owned()),
        }),
        screenshots,
        events,
    };
    session.validate()?;
    Ok(session)
}

fn event(at_ms: u64, event: EventKind) -> TimelineEvent {
    TimelineEvent { at_ms, event }
}

fn id(value: &str) -> Result<Identifier, ContractError> {
    Identifier::new(value)
}

fn initial_uia_nodes() -> Result<Vec<UiaNode>, ContractError> {
    let root = id("n1")?;
    Ok(vec![
        node(
            "n1",
            None,
            "Window",
            Some("Contoso Notas — Nota de prueba"),
            Some("MainWindow"),
            Some((120, 90, 1440, 900)),
            UiaState {
                enabled: true,
                ..UiaState::default()
            },
            &[],
        )?,
        node(
            "n2",
            Some(&root),
            "Text",
            Some("Lista de artículos"),
            Some("ItemsSummary"),
            Some((180, 260, 620, 120)),
            UiaState {
                enabled: true,
                ..UiaState::default()
            },
            &[],
        )?,
        node(
            "n3",
            Some(&root),
            "Button",
            Some("Añadir ítem"),
            Some("AddItemButton"),
            Some((860, 250, 180, 48)),
            UiaState {
                enabled: true,
                focused: true,
                ..UiaState::default()
            },
            &["Invoke"],
        )?,
        node(
            "n4",
            Some(&root),
            "Text",
            Some("Total: 2 artículos"),
            Some("TotalLabel"),
            Some((860, 330, 240, 36)),
            UiaState {
                enabled: true,
                ..UiaState::default()
            },
            &[],
        )?,
    ])
}

fn final_uia_nodes() -> Result<Vec<UiaNode>, ContractError> {
    let root = id("n1")?;
    Ok(vec![
        node(
            "n1",
            None,
            "Window",
            Some("Contoso Notas — Nota de prueba"),
            Some("MainWindow"),
            Some((120, 90, 1440, 900)),
            UiaState {
                enabled: true,
                ..UiaState::default()
            },
            &[],
        )?,
        node(
            "n2",
            Some(&root),
            "Text",
            Some("Lista de artículos"),
            Some("ItemsSummary"),
            Some((180, 260, 620, 120)),
            UiaState {
                enabled: true,
                ..UiaState::default()
            },
            &[],
        )?,
        node(
            "n3",
            Some(&root),
            "Button",
            Some("Añadir ítem"),
            Some("AddItemButton"),
            Some((860, 250, 180, 48)),
            UiaState {
                enabled: true,
                ..UiaState::default()
            },
            &["Invoke"],
        )?,
        node(
            "n4",
            Some(&root),
            "Text",
            Some("Total: 2 artículos"),
            Some("TotalLabel"),
            Some((860, 330, 240, 36)),
            UiaState {
                enabled: true,
                ..UiaState::default()
            },
            &[],
        )?,
        node(
            "n5",
            Some(&root),
            "Text",
            Some("Sincronización pendiente"),
            Some("SyncStatus"),
            Some((860, 390, 240, 32)),
            UiaState {
                enabled: true,
                ..UiaState::default()
            },
            &[],
        )?,
    ])
}

fn node(
    node_id: &str,
    parent_id: Option<&Identifier>,
    control_type: &str,
    name: Option<&str>,
    automation_id: Option<&str>,
    bounds: Option<(i32, i32, u32, u32)>,
    state: UiaState,
    patterns: &[&str],
) -> Result<UiaNode, ContractError> {
    Ok(UiaNode {
        id: id(node_id)?,
        parent_id: parent_id.cloned(),
        control_type: control_type.to_owned(),
        name: name.map(str::to_owned),
        automation_id: automation_id.map(str::to_owned),
        class_name: None,
        bounds: bounds.map(|(left, top, width, height)| UiaRect {
            left,
            top,
            width,
            height,
        }),
        state,
        patterns: patterns.iter().map(|value| (*value).to_owned()).collect(),
    })
}
