//! Genera un paquete de incidente sintetico exportado por `trace-incident`
//! para verificar `trace-mcp` sin escritorio, GUI, JUMP ni datos reales.

use std::env;
use std::fs;
use std::path::{Path, PathBuf};

use sha2::{Digest, Sha256};
use trace_evidence::interaction::{
    AfterCaptureInfo, AfterCaptureStatus, ClickHit, InteractionPolicy, PointerButton,
};
use trace_evidence::uia::{
    export_uia_json, UiaCaptureStatus, UiaClickEvent, UiaContractVersion, UiaControl,
    UiaControlRect, UiaEventKind, UiaInteractionSession, UiaObservationEvent, UiaPolicy,
    UiaTargetScope, UiaTimelineEvent,
};
use trace_evidence::{
    CapturePolicy, Identifier, MarkerEvent, MarkerKind, RelativePngPath, Screenshot,
    ScreenshotEvent, Sha256Digest, TargetApplication, Timestamp, UiaState, WindowsEnvironment,
};
use trace_incident::{export_incident_package, IncidentExportRequest, IncidentSource};

const SESSION_ID: &str = "TRACE-JUMP-REPRO-01";
const WIDTH: u32 = 760;
const HEIGHT: u32 = 560;

fn id(value: &str) -> Identifier {
    Identifier::new(value).expect("identificador sintetico valido")
}

fn sha256_hex(bytes: &[u8]) -> String {
    let digest = Sha256::digest(bytes);
    let mut out = String::with_capacity(64);
    for byte in digest {
        use std::fmt::Write as _;
        let _ = write!(out, "{byte:02x}");
    }
    out
}

fn make_png(width: u32, height: u32, rgb: [u8; 3]) -> Vec<u8> {
    let mut output = Vec::new();
    {
        let mut encoder = png::Encoder::new(&mut output, width, height);
        encoder.set_color(png::ColorType::Rgb);
        encoder.set_depth(png::BitDepth::Eight);
        let mut writer = encoder.write_header().expect("cabecera PNG");
        let mut pixels = Vec::with_capacity((width * height * 3) as usize);
        for _ in 0..(width * height) {
            pixels.extend_from_slice(&rgb);
        }
        writer.write_image_data(&pixels).expect("datos PNG");
    }
    output
}

fn screenshot(screenshot_id: &str, path: &str, digest: &str, caption: &str) -> Screenshot {
    Screenshot {
        id: id(screenshot_id),
        path: RelativePngPath::new(path).expect("ruta PNG relativa"),
        caption: Some(caption.to_owned()),
        width: Some(WIDTH),
        height: Some(HEIGHT),
        sha256: Some(Sha256Digest::new(digest).expect("SHA-256 sintetico")),
    }
}

fn control_state(checked: Option<bool>) -> UiaState {
    UiaState {
        enabled: true,
        focused: false,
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
    x: u32,
    y: u32,
    width: u32,
    height: u32,
) -> UiaControl {
    UiaControl {
        automation_id: Some(automation_id.to_owned()),
        control_type: control_type.to_owned(),
        name: Some(name.to_owned()),
        name_omitted: None,
        state: control_state(checked),
        rect: UiaControlRect {
            x,
            y,
            width,
            height,
        },
    }
}

fn click_event(
    event_id: &str,
    at_ms: u64,
    x: u32,
    y: u32,
    before: &str,
    after: &str,
    after_ms: u64,
    observation_id: &str,
) -> UiaTimelineEvent {
    UiaTimelineEvent {
        event_id: id(event_id),
        at_ms,
        event: UiaEventKind::Click(UiaClickEvent {
            button: PointerButton::Left,
            x,
            y,
            target_width: WIDTH,
            target_height: HEIGHT,
            hit: ClickHit::Child,
            before_screenshot_id: Some(id(before)),
            after_capture: AfterCaptureInfo {
                status: AfterCaptureStatus::Linked,
                screenshot_id: Some(id(after)),
                captured_at_ms: Some(after_ms),
            },
            uia_observation_id: Some(id(observation_id)),
        }),
    }
}

fn observation_event(
    event_id: &str,
    at_ms: u64,
    click_event_id: &str,
    control: UiaControl,
) -> UiaTimelineEvent {
    UiaTimelineEvent {
        event_id: id(event_id),
        at_ms,
        event: UiaEventKind::UiaObservation(UiaObservationEvent {
            click_event_id: id(click_event_id),
            status: UiaCaptureStatus::Captured,
            control: Some(control),
        }),
    }
}

fn screenshot_event(event_id: &str, at_ms: u64, screenshot_id: &str) -> UiaTimelineEvent {
    UiaTimelineEvent {
        event_id: id(event_id),
        at_ms,
        event: UiaEventKind::Screenshot(ScreenshotEvent {
            screenshot_id: id(screenshot_id),
        }),
    }
}

struct TempSource {
    path: PathBuf,
}

impl TempSource {
    fn new() -> Self {
        let path = env::temp_dir().join(format!(
            "trace-jump-repro-source-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|value| value.as_nanos())
                .unwrap_or(0)
        ));
        fs::create_dir_all(path.join("screenshots")).expect("crear origen temporal");
        Self { path }
    }
}

impl Drop for TempSource {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.path);
    }
}

fn build_session(shas: &[String; 5]) -> UiaInteractionSession {
    let controls = [
        control(
            "TraceJump.AttachReceipt",
            "CheckBox",
            "Adjuntar comprobante",
            Some(true),
            48,
            248,
            360,
            28,
        ),
        control(
            "TraceJump.ReviewAddress",
            "CheckBox",
            "Revisar direcci\u{f3}n",
            Some(true),
            48,
            172,
            360,
            28,
        ),
        control(
            "TraceJump.AcceptTerms",
            "CheckBox",
            "Aceptar condiciones",
            Some(true),
            48,
            210,
            360,
            28,
        ),
        control(
            "TraceJump.RecordCheck",
            "Button",
            "Registrar comprobaci\u{f3}n",
            None,
            268,
            364,
            230,
            44,
        ),
    ];
    let clicks = [(160, 262), (160, 186), (160, 224), (380, 386)];
    let click_times = [1_000u64, 2_000, 3_000, 4_000];
    let obs_times = [1_080u64, 2_080, 3_080, 4_080];
    let shot_times = [1_300u64, 2_300, 3_300, 4_300];
    let click_ids = ["evt_0003", "evt_0006", "evt_0009", "evt_0012"];
    let obs_ids = ["evt_0004", "evt_0007", "evt_0010", "evt_0013"];
    let shot_ids = ["evt_0005", "evt_0008", "evt_0011", "evt_0014"];

    let mut events = Vec::new();
    events.push(UiaTimelineEvent {
        event_id: id("evt_0001"),
        at_ms: 0,
        event: UiaEventKind::Marker(MarkerEvent {
            kind: MarkerKind::Start,
            label: "Inicio de la sesi\u{f3}n manual".to_owned(),
        }),
    });
    events.push(screenshot_event("evt_0002", 0, "captura-01"));
    for index in 0..4 {
        let before = if index == 0 {
            "captura-01".to_owned()
        } else {
            format!("captura-{:02}", index + 1)
        };
        let after = format!("captura-{:02}", index + 2);
        events.push(click_event(
            click_ids[index],
            click_times[index],
            clicks[index].0,
            clicks[index].1,
            &before,
            &after,
            shot_times[index],
            obs_ids[index],
        ));
        events.push(observation_event(
            obs_ids[index],
            obs_times[index],
            click_ids[index],
            controls[index].clone(),
        ));
        events.push(screenshot_event(shot_ids[index], shot_times[index], &after));
    }
    events.push(UiaTimelineEvent {
        event_id: id("evt_0015"),
        at_ms: 4_800,
        event: UiaEventKind::Marker(MarkerEvent {
            kind: MarkerKind::End,
            label: "Fin de la sesi\u{f3}n manual".to_owned(),
        }),
    });

    UiaInteractionSession {
        contract_version: UiaContractVersion::V0_3,
        session_id: id(SESSION_ID),
        title: "TRACE-JUMP-REPRO-SOLICITUD - caso sintetico".to_owned(),
        captured_at: Timestamp::new("2026-12-28T12:00:00.000Z").expect("timestamp"),
        environment: WindowsEnvironment {
            os_version: "Windows 11 Pro sintetico".to_owned(),
            os_build: Some("00000".to_owned()),
            locale: Some("es-ES".to_owned()),
            display_scale_percent: Some(100),
        },
        application: TargetApplication {
            name: "TraceJumpReproSynthetic.exe".to_owned(),
            version: Some("0.1.0".to_owned()),
            executable: Some("TraceJumpReproSynthetic.exe".to_owned()),
        },
        capture_policy: CapturePolicy::default(),
        interaction_policy: InteractionPolicy::default(),
        uia_policy: UiaPolicy {
            opt_in: true,
            target_scope: UiaTargetScope::TargetWindowAndPid,
            collects_values: false,
            collects_keyboard: false,
            collects_text: false,
            collects_clipboard: false,
            collects_pointer_path: false,
            excludes_sensitive_text: true,
            excludes_passwords: true,
            excludes_editable_field_names: true,
        },
        screenshots: vec![
            screenshot(
                "captura-01",
                "screenshots/01-inicial.png",
                &shas[0],
                "Captura inicial",
            ),
            screenshot(
                "captura-02",
                "screenshots/02-tras-adjuntar.png",
                &shas[1],
                "Tras Adjuntar comprobante",
            ),
            screenshot(
                "captura-03",
                "screenshots/03-tras-revisar.png",
                &shas[2],
                "Tras Revisar direcci\u{f3}n",
            ),
            screenshot(
                "captura-04",
                "screenshots/04-tras-aceptar.png",
                &shas[3],
                "Tras Aceptar condiciones",
            ),
            screenshot(
                "captura-05",
                "screenshots/05-tras-registrar.png",
                &shas[4],
                "Tras Registrar comprobaci\u{f3}n",
            ),
        ],
        events,
    }
}

fn run() -> Result<PathBuf, String> {
    let mut args = env::args_os().skip(1);
    let output_parent = PathBuf::from(
        args.next()
            .ok_or_else(|| "uso: trace-jump-repro-fixture <directorio_salida>".to_owned())?,
    );
    if args.next().is_some() {
        return Err("uso: trace-jump-repro-fixture <directorio_salida>".to_owned());
    }
    if !output_parent.is_dir() {
        return Err("el directorio de salida debe existir".to_owned());
    }

    let png_specs: [(&str, [u8; 3]); 5] = [
        ("screenshots/01-inicial.png", [235, 240, 248]),
        ("screenshots/02-tras-adjuntar.png", [225, 235, 245]),
        ("screenshots/03-tras-revisar.png", [225, 240, 230]),
        ("screenshots/04-tras-aceptar.png", [245, 235, 220]),
        ("screenshots/05-tras-registrar.png", [240, 228, 228]),
    ];
    let mut images: Vec<Vec<u8>> = Vec::new();
    let mut shas_vec: Vec<String> = Vec::new();
    for (_, rgb) in &png_specs {
        let bytes = make_png(WIDTH, HEIGHT, *rgb);
        shas_vec.push(sha256_hex(&bytes));
        images.push(bytes);
    }
    let shas: [String; 5] = shas_vec
        .try_into()
        .map_err(|_| "sha list size".to_owned())?;
    let session = build_session(&shas);
    let session_json = export_uia_json(&session).map_err(|error| format!("{error:?}"))?;
    let session_sha = sha256_hex(session_json.as_bytes());

    let source = TempSource::new();
    fs::write(source.path.join("session.json"), session_json.as_bytes())
        .map_err(|error| error.to_string())?;
    for ((relative, _), bytes) in png_specs.iter().zip(images.iter()) {
        fs::write(source.path.join(relative), bytes).map_err(|error| error.to_string())?;
    }
    let review = serde_json::json!({
        "review_version": "1",
        "session_id": SESSION_ID,
        "session_sha256": session_sha,
        "expected": "Tras Adjuntar comprobante, Revisar direccion y Aceptar condiciones, Confirmar envio debe quedar habilitado.",
        "observed": "Tras la secuencia, las tres casillas estan marcadas pero Confirmar envio sigue deshabilitado en modo buggy.",
        "bug_markers": [
            {
                "event_index": 8,
                "at_ms": 3000,
                "note": "Confirmar envio sigue deshabilitado tras Aceptar condiciones."
            }
        ]
    });
    let mut review_bytes = serde_json::to_vec_pretty(&review).map_err(|error| error.to_string())?;
    review_bytes.push(b'\n');
    fs::write(source.path.join("review.json"), &review_bytes).map_err(|error| error.to_string())?;

    let mut request = IncidentExportRequest::new();
    for screenshot_id in [
        "captura-01",
        "captura-02",
        "captura-03",
        "captura-04",
        "captura-05",
    ] {
        request = request.with_screenshot(id(screenshot_id));
    }
    let source_package = IncidentSource::open(Path::new(&source.path))
        .map_err(|error| format!("open: {}", error.code()))?;
    let exported = export_incident_package(&source_package, &request, &output_parent)
        .map_err(|error| format!("export: {}", error.code()))?;
    Ok(exported.package_dir)
}

fn main() {
    match run() {
        Ok(path) => {
            println!("{}", path.display());
        }
        Err(error) => {
            eprintln!("{error}");
            std::process::exit(1);
        }
    }
}
