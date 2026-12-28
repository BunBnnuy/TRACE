//! Emisor sintetico: usa `trace-replay-buffer` y `trace-catalog` reales.

use std::fs;
use std::path::{Path, PathBuf};

use serde_json::{json, Value};
use trace_catalog::{Catalog, ProjectInput, ReferenceState};
use trace_evidence::interaction::{ClickHit, PointerButton};
use trace_evidence::uia::{UiaCaptureStatus, UiaControl, UiaControlRect};
use trace_evidence::{Identifier, TargetApplication, Timestamp, UiaState, WindowsEnvironment};
use trace_replay_buffer::{
    CaptureTarget, ClickInput, ClickToken, EnableOptions, MarkRequest, ReplayBuffer, ReplayConfig,
    ScreenshotInput, SimulatedClock, SnapshotEvidence, UiaObservationInput,
};

use crate::PROJECT_NAME;

const WIDTH: u32 = 762;
const HEIGHT: u32 = 587;
pub(crate) const SYNTHETIC_EXECUTABLE: &str = "TraceJumpReproSynthetic.exe";
pub(crate) const SYNTHETIC_WINDOW_TITLE: &str = "TRACE-JUMP-REPRO-SOLICITUD";
pub(crate) const EXPECTED_PROJECT_DESCRIPTION: &str = "Prueba local sin datos reales";
pub(crate) const EXPECTED_PROJECT_ENVIRONMENT: &str = "Windows QA sintetico";
pub(crate) const EXPECTED_PROJECT_VERSION: &str = "1.0.0-sintetica";

struct FixtureSpec {
    contract: &'static str,
    captured_at: &'static str,
}

fn identifier(value: &str) -> Identifier {
    Identifier::new(value.to_owned()).expect("identificador sintetico valido")
}

fn timestamp(value: &str) -> Timestamp {
    Timestamp::new(value.to_owned()).expect("timestamp sintetico valido")
}

fn make_png(width: u32, height: u32, rgb: [u8; 3]) -> Vec<u8> {
    let mut output = Vec::new();
    {
        let mut encoder = png::Encoder::new(&mut output, width, height);
        encoder.set_color(png::ColorType::Rgb);
        encoder.set_depth(png::BitDepth::Eight);
        let mut writer = encoder.write_header().expect("cabecera PNG sintetica");
        let mut pixels = Vec::with_capacity((width * height * 3) as usize);
        for _ in 0..(width * height) {
            pixels.extend_from_slice(&rgb);
        }
        writer
            .write_image_data(&pixels)
            .expect("datos PNG sinteticos");
    }
    output
}

fn control_state(checked: Option<bool>, focused: bool) -> UiaState {
    UiaState {
        enabled: true,
        focused,
        selected: false,
        expanded: None,
        checked,
        offscreen: false,
        read_only: false,
    }
}

fn control(
    automation_id: &str,
    control_type: &str,
    name: &str,
    checked: Option<bool>,
    rect: (u32, u32, u32, u32),
) -> UiaControl {
    UiaControl {
        automation_id: Some(automation_id.to_owned()),
        control_type: control_type.to_owned(),
        name: Some(name.to_owned()),
        name_omitted: None,
        state: control_state(checked, true),
        rect: UiaControlRect {
            x: rect.0,
            y: rect.1,
            width: rect.2,
            height: rect.3,
        },
    }
}

fn synthetic_controls() -> [UiaControl; 4] {
    [
        control(
            "TraceJump.AttachReceipt",
            "CheckBox",
            "Adjuntar comprobante",
            Some(true),
            (48, 248, 360, 28),
        ),
        control(
            "TraceJump.ReviewAddress",
            "CheckBox",
            "Revisar direcci\u{f3}n",
            Some(true),
            (48, 172, 360, 28),
        ),
        control(
            "TraceJump.AcceptTerms",
            "CheckBox",
            "Aceptar condiciones",
            Some(true),
            (48, 210, 360, 28),
        ),
        control(
            "TraceJump.RecordCheck",
            "Button",
            "Registrar comprobaci\u{f3}n",
            None,
            (268, 364, 230, 44),
        ),
    ]
}

fn target() -> CaptureTarget {
    CaptureTarget::new(
        identifier("0x0000000000001234"),
        TargetApplication {
            name: SYNTHETIC_EXECUTABLE.to_owned(),
            version: None,
            executable: Some(SYNTHETIC_EXECUTABLE.to_owned()),
        },
        WindowsEnvironment {
            os_version: "Windows 10.0".to_owned(),
            os_build: Some("26300".to_owned()),
            locale: None,
            display_scale_percent: None,
        },
    )
}

fn click_input(x: u32, y: u32, before: trace_replay_buffer::ScreenshotToken) -> ClickInput {
    ClickInput {
        button: PointerButton::Left,
        x,
        y,
        target_width: WIDTH,
        target_height: HEIGHT,
        hit: ClickHit::Child,
        before_screenshot: Some(before),
    }
}

fn record_uia(
    buffer: &mut ReplayBuffer,
    click: ClickToken,
    control: UiaControl,
) -> Result<(), String> {
    buffer
        .record_uia_observation(
            click,
            UiaObservationInput {
                status: UiaCaptureStatus::Captured,
                control: Some(control),
            },
        )
        .map_err(|error| format!("no se pudo registrar UIA sintetica: {error:?}"))
}

fn shoot(
    buffer: &mut ReplayBuffer,
    rgb: [u8; 3],
    caption: &str,
) -> Result<trace_replay_buffer::ScreenshotToken, String> {
    buffer
        .capture_screenshot(
            ScreenshotInput::new(make_png(WIDTH, HEIGHT, rgb)).with_caption(caption),
        )
        .map_err(|error| format!("no se pudo capturar PNG sintetico: {error:?}"))
}

fn link_after(
    buffer: &mut ReplayBuffer,
    click: ClickToken,
    shot: trace_replay_buffer::ScreenshotToken,
) -> Result<(), String> {
    buffer
        .link_after_capture(click, shot)
        .map_err(|error| format!("no se pudo vincular captura posterior: {error:?}"))
}

fn build_snapshot(spec: &FixtureSpec) -> Result<trace_replay_buffer::ReplaySnapshot, String> {
    let clock = SimulatedClock::new(0);
    let mut buffer = ReplayBuffer::with_config_and_clock(
        ReplayConfig {
            max_post_context_ms: 10_000,
            ..ReplayConfig::default()
        },
        Box::new(clock.clone()),
    )
    .map_err(|error| format!("configuracion sintetica invalida: {error:?}"))?;
    buffer
        .enable(EnableOptions::new(target(), timestamp(spec.captured_at)))
        .map_err(|error| format!("no se pudo habilitar el buffer sintetico: {error:?}"))?;

    let with_uia = spec.contract == "0.3";
    let controls = synthetic_controls();
    let click_points = [(200, 262), (200, 186), (200, 224), (383, 386)];
    let click_captions = [
        "Despues del clic en Adjuntar comprobante",
        "Despues del clic en Revisar direccion",
        "Despues del clic en Aceptar condiciones",
        "Despues del clic en Registrar comprobacion",
    ];

    let mut last_shot = shoot(&mut buffer, [235, 240, 248], "Captura inicial")?;

    for (index, ((x, y), caption)) in click_points.iter().zip(click_captions).enumerate() {
        clock.advance_ms(1_000);
        let click = buffer
            .record_click(click_input(*x, *y, last_shot))
            .map_err(|error| format!("no se pudo registrar clic sintetico: {error:?}"))?;
        if with_uia {
            clock.advance_ms(80);
            record_uia(&mut buffer, click, controls[index].clone())?;
            clock.advance_ms(220);
        } else {
            clock.advance_ms(300);
        }
        let after = shoot(&mut buffer, [220 + index as u8 * 4, 230, 240], caption)?;
        link_after(&mut buffer, click, after)?;
        last_shot = after;
        if index < 3 {
            clock.advance_ms(700);
            last_shot = shoot(&mut buffer, [225, 236, 246], "Captura peri\u{f3}dica")?;
        }
    }

    clock.advance_ms(200);
    buffer
        .mark(
            MarkRequest::new("Confirmar envio sigue deshabilitado tras Aceptar condiciones")
                .with_post_context_ms(1_000),
        )
        .map_err(|error| format!("no se pudo marcar bug sintetico: {error:?}"))?;
    clock.advance_ms(500);
    let _ = shoot(
        &mut buffer,
        [244, 232, 232],
        "Captura peri\u{f3}dica posterior",
    )?;
    clock.advance_ms(600);
    let snapshot = buffer
        .export_snapshot()
        .map_err(|error| format!("no se pudo exportar instantanea sintetica: {error:?}"))?;
    snapshot
        .validate()
        .map_err(|error| format!("instantanea sintetica invalida: {error:?}"))?;
    Ok(snapshot)
}

fn stamp_from_timestamp(timestamp: &str) -> Result<String, String> {
    let bytes = timestamp.as_bytes();
    if bytes.len() < 19 || !bytes[..19].is_ascii() {
        return Err("captured_at sintetico sin fecha valida".to_owned());
    }
    let digits = |start: usize, end: usize| {
        bytes[start..end]
            .iter()
            .map(|byte| char::from(*byte))
            .collect::<String>()
    };
    Ok(format!(
        "{}{}{}-{}{}{}",
        digits(0, 4),
        digits(5, 7),
        digits(8, 10),
        digits(11, 13),
        digits(14, 16),
        digits(17, 19)
    ))
}

fn write_bundle(
    destination: &Path,
    snapshot: &trace_replay_buffer::ReplaySnapshot,
) -> Result<PathBuf, String> {
    let stamp = stamp_from_timestamp(snapshot.captured_at.as_str())?;
    let bundle = destination.join(format!("TRACE-{stamp}"));
    fs::create_dir_all(bundle.join("screenshots"))
        .map_err(|error| format!("no se pudo crear bundle sintetico: {error}"))?;
    let json = snapshot
        .evidence_json()
        .map_err(|error| format!("no se pudo exportar session.json sintetico: {error:?}"))?;
    let markdown = snapshot
        .evidence_markdown()
        .map_err(|error| format!("no se pudo exportar session.md sintetico: {error:?}"))?;
    for image in &snapshot.screenshots {
        let relative = image
            .path
            .as_str()
            .strip_prefix("screenshots/")
            .ok_or_else(|| "ruta PNG sintetica fuera de screenshots/".to_owned())?;
        fs::write(bundle.join("screenshots").join(relative), &image.png)
            .map_err(|error| format!("no se pudo escribir PNG sintetico: {error}"))?;
    }
    fs::write(bundle.join("session.json"), json.as_bytes())
        .map_err(|error| format!("no se pudo escribir session.json sintetico: {error}"))?;
    fs::write(bundle.join("session.md"), markdown.as_bytes())
        .map_err(|error| format!("no se pudo escribir session.md sintetico: {error}"))?;
    Ok(bundle)
}

/// Emite un bundle retroactivo y una base de catalogo validos en `output_root`.
pub(crate) fn emit_fixture(output_root: &Path, contract: &str) -> Result<Value, String> {
    let spec = match contract {
        "0.2" => FixtureSpec {
            contract: "0.2",
            captured_at: "2026-12-28T12:05:00.000Z",
        },
        "0.3" => FixtureSpec {
            contract: "0.3",
            captured_at: "2026-12-28T12:00:00.000Z",
        },
        other => return Err(format!("contrato sintetico no admitido: {other}")),
    };
    if output_root.exists() {
        let empty = fs::read_dir(output_root)
            .map_err(|error| format!("no se pudo leer la salida sintetica: {error}"))?
            .next()
            .is_none();
        if !empty {
            return Err("la carpeta de salida sintetica debe estar vacia o no existir".to_owned());
        }
    } else {
        fs::create_dir_all(output_root)
            .map_err(|error| format!("no se pudo crear la salida sintetica: {error}"))?;
    }

    let snapshot = build_snapshot(&spec)?;
    let bundle_parent = output_root.join("bundle");
    fs::create_dir_all(&bundle_parent)
        .map_err(|error| format!("no se pudo crear bundle/ sintetico: {error}"))?;
    let bundle = write_bundle(&bundle_parent, &snapshot)?;

    let app_data = output_root.join("app-data");
    fs::create_dir_all(&app_data)
        .map_err(|error| format!("no se pudo crear app-data sintetico: {error}"))?;
    let database = app_data.join("trace-catalog.sqlite3");
    let mut catalog = Catalog::open(&database)
        .map_err(|error| format!("no se pudo abrir catalogo sintetico: {error}"))?;
    let project = catalog
        .create_project(
            ProjectInput::new(
                PROJECT_NAME,
                EXPECTED_PROJECT_ENVIRONMENT,
                EXPECTED_PROJECT_VERSION,
            )
            .with_description(EXPECTED_PROJECT_DESCRIPTION),
        )
        .map_err(|error| format!("no se pudo crear proyecto sintetico: {error}"))?;
    let registration = catalog
        .register_validated_session_package(project.id, &bundle)
        .map_err(|error| format!("no se pudo registrar bundle sintetico: {error}"))?;
    let verified = catalog
        .verify_reference(registration.reference.id)
        .map_err(|error| format!("no se pudo comprobar referencia sintetica: {error}"))?;
    if verified.state != ReferenceState::Verified {
        return Err("la referencia sintetica no quedo verificada".to_owned());
    }
    drop(catalog);

    Ok(json!({
        "bundle": bundle.to_string_lossy(),
        "database": database.to_string_lossy(),
        "project_name": PROJECT_NAME,
        "session_id": snapshot.session_id.as_str(),
        "contract": spec.contract,
        "screenshots": snapshot.screenshots.len(),
        "clicks": 4,
        "events": match &snapshot.evidence {
            SnapshotEvidence::V0_2(session) => session.events.len(),
            SnapshotEvidence::V0_3(session) => session.events.len(),
        },
    }))
}
