use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

use trace_evidence::interaction::{
    export_interaction_json, AfterCaptureInfo, AfterCaptureStatus, ClickEvent, ClickHit,
    InteractionContractVersion, InteractionEventKind, InteractionPolicy, InteractionSession,
    InteractionTimelineEvent, PointerButton,
};
use trace_evidence::uia::{
    export_uia_json, UiaCaptureStatus, UiaClickEvent, UiaContractVersion, UiaControl,
    UiaControlRect, UiaEventKind, UiaInteractionSession, UiaObservationEvent, UiaPolicy,
    UiaTimelineEvent,
};
use trace_evidence::{
    CapturePolicy, Identifier, MarkerEvent, MarkerKind, RelativePngPath, Screenshot,
    ScreenshotEvent, Sha256Digest, TargetApplication, Timestamp, UiaState, WindowsEnvironment,
};

use super::logic::{
    base64_encode, ensure_safe_relative, open_bundle_at, read_capped, resolve_regular_file,
    ReviewBugMarkerDraft, ReviewDraft, MAX_SCREENSHOT_BYTES,
};
use super::ReviewManager;

static TEMP_COUNTER: AtomicU64 = AtomicU64::new(0);

struct TempRoot {
    path: PathBuf,
}

impl TempRoot {
    fn new(label: &str) -> Self {
        let counter = TEMP_COUNTER.fetch_add(1, Ordering::Relaxed);
        let path = std::env::temp_dir().join(format!(
            "trace-review-unit-{}-{}-{}-{counter}",
            label,
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|duration| duration.as_nanos())
                .unwrap_or(0)
        ));
        fs::create_dir_all(&path).expect("directorio temporal de prueba");
        Self { path }
    }
}

impl Drop for TempRoot {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.path);
    }
}

fn id(value: &str) -> Identifier {
    Identifier::new(value).expect("identificador sintético")
}

fn png_bytes(rgb: [u8; 3]) -> Vec<u8> {
    let mut pixels = Vec::with_capacity(4 * 4 * 3);
    for _ in 0..16 {
        pixels.extend_from_slice(&rgb);
    }
    crate::capture::encode_png(4, 4, &pixels).expect("PNG sintético")
}

fn screenshot(id_text: &str, path: &str, width: u32, height: u32, png: &[u8]) -> Screenshot {
    Screenshot {
        id: id(id_text),
        path: RelativePngPath::new(path).expect("ruta PNG sintética"),
        caption: Some("Captura sintética".to_owned()),
        width: Some(width),
        height: Some(height),
        sha256: Some(Sha256Digest::new(crate::capture::sha256_hex(png)).expect("sha sintético")),
    }
}

fn environment() -> WindowsEnvironment {
    WindowsEnvironment {
        os_version: "Windows 10.0".to_owned(),
        os_build: Some("26300".to_owned()),
        locale: None,
        display_scale_percent: None,
    }
}

fn application() -> TargetApplication {
    TargetApplication {
        name: "app-sintetica.exe".to_owned(),
        version: None,
        executable: Some("app-sintetica.exe".to_owned()),
    }
}

fn base_v02(png1: &[u8], png2: &[u8]) -> InteractionSession {
    let session_id = "TRACE-20261224-101530";
    InteractionSession {
        contract_version: InteractionContractVersion::V0_2,
        session_id: id(session_id),
        title: "Sesión manual · App sintética".to_owned(),
        captured_at: Timestamp::new("2026-12-24T10:15:30.000Z").expect("timestamp"),
        environment: environment(),
        application: application(),
        capture_policy: CapturePolicy::default(),
        interaction_policy: InteractionPolicy::default(),
        screenshots: vec![
            screenshot("captura-01", "screenshots/01-inicial.png", 4, 4, png1),
            screenshot("captura-02", "screenshots/02-tras-clic.png", 4, 4, png2),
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
            InteractionTimelineEvent {
                at_ms: 1_250,
                event: InteractionEventKind::Click(ClickEvent {
                    button: PointerButton::Left,
                    x: 1,
                    y: 2,
                    target_width: 4,
                    target_height: 4,
                    hit: ClickHit::Child,
                    before_screenshot_id: Some(id("captura-01")),
                    after_capture: AfterCaptureInfo {
                        status: AfterCaptureStatus::Linked,
                        screenshot_id: Some(id("captura-02")),
                        captured_at_ms: Some(1_720),
                    },
                }),
            },
            InteractionTimelineEvent {
                at_ms: 1_720,
                event: InteractionEventKind::Screenshot(ScreenshotEvent {
                    screenshot_id: id("captura-02"),
                }),
            },
            InteractionTimelineEvent {
                at_ms: 2_500,
                event: InteractionEventKind::Marker(MarkerEvent {
                    kind: MarkerKind::End,
                    label: "Fin de la sesión manual".to_owned(),
                }),
            },
        ],
    }
}

fn base_v03(png1: &[u8], png2: &[u8]) -> UiaInteractionSession {
    let control = UiaControl {
        automation_id: Some("btnSave".to_owned()),
        control_type: "Button".to_owned(),
        name: Some("Guardar cambios".to_owned()),
        name_omitted: None,
        state: UiaState {
            enabled: true,
            focused: false,
            selected: false,
            expanded: None,
            checked: Some(false),
            offscreen: false,
            read_only: false,
        },
        rect: UiaControlRect {
            x: 0,
            y: 0,
            width: 3,
            height: 2,
        },
    };
    UiaInteractionSession {
        contract_version: UiaContractVersion::V0_3,
        session_id: id("TRACE-20261224-101530"),
        title: "Sesión manual · App sintética".to_owned(),
        captured_at: Timestamp::new("2026-12-24T10:15:30.000Z").expect("timestamp"),
        environment: environment(),
        application: application(),
        capture_policy: CapturePolicy::default(),
        interaction_policy: InteractionPolicy::default(),
        uia_policy: UiaPolicy::default(),
        screenshots: vec![
            screenshot("captura-01", "screenshots/01-inicial.png", 4, 4, png1),
            screenshot("captura-02", "screenshots/02-tras-clic.png", 4, 4, png2),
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
            UiaTimelineEvent {
                event_id: id("evt_0003"),
                at_ms: 1_250,
                event: UiaEventKind::Click(UiaClickEvent {
                    button: PointerButton::Left,
                    x: 1,
                    y: 2,
                    target_width: 4,
                    target_height: 4,
                    hit: ClickHit::Child,
                    before_screenshot_id: Some(id("captura-01")),
                    after_capture: AfterCaptureInfo {
                        status: AfterCaptureStatus::Linked,
                        screenshot_id: Some(id("captura-02")),
                        captured_at_ms: Some(1_720),
                    },
                    uia_observation_id: Some(id("evt_0004")),
                }),
            },
            UiaTimelineEvent {
                event_id: id("evt_0004"),
                at_ms: 1_300,
                event: UiaEventKind::UiaObservation(UiaObservationEvent {
                    click_event_id: id("evt_0003"),
                    status: UiaCaptureStatus::Captured,
                    control: Some(control),
                }),
            },
            UiaTimelineEvent {
                event_id: id("evt_0005"),
                at_ms: 1_720,
                event: UiaEventKind::Screenshot(ScreenshotEvent {
                    screenshot_id: id("captura-02"),
                }),
            },
            UiaTimelineEvent {
                event_id: id("evt_0006"),
                at_ms: 2_500,
                event: UiaEventKind::Marker(MarkerEvent {
                    kind: MarkerKind::End,
                    label: "Fin de la sesión manual".to_owned(),
                }),
            },
        ],
    }
}

fn write_bundle(
    base: &Path,
    name: &str,
    session_json: &str,
    screenshots: &[(&str, &[u8])],
) -> PathBuf {
    let root = base.join(name);
    fs::create_dir_all(&root).expect("crear bundle");
    fs::write(root.join("session.json"), session_json).expect("escribir session.json");
    fs::write(root.join("session.md"), "# Sesión sintética\n").expect("escribir session.md");
    for (relative, bytes) in screenshots {
        let target = relative
            .split('/')
            .fold(root.clone(), |path, segment| path.join(segment));
        if let Some(parent) = target.parent() {
            fs::create_dir_all(parent).expect("crear carpeta screenshots");
        }
        fs::write(target, bytes).expect("escribir PNG sintético");
    }
    root
}

fn v02_bundle(base: &Path) -> PathBuf {
    let png1 = png_bytes([255, 0, 0]);
    let png2 = png_bytes([0, 255, 0]);
    let session = base_v02(&png1, &png2);
    session.validate().expect("v0.2 sintética válida");
    let json = export_interaction_json(&session).expect("JSON v0.2");
    write_bundle(
        base,
        "TRACE-20261224-101530",
        &json,
        &[
            ("screenshots/01-inicial.png", &png1),
            ("screenshots/02-tras-clic.png", &png2),
        ],
    )
}

fn v03_bundle(base: &Path) -> PathBuf {
    let png1 = png_bytes([255, 0, 0]);
    let png2 = png_bytes([0, 255, 0]);
    let session = base_v03(&png1, &png2);
    session.validate().expect("v0.3 sintética válida");
    let json = export_uia_json(&session).expect("JSON v0.3");
    write_bundle(
        base,
        "TRACE-20261224-101530",
        &json,
        &[
            ("screenshots/01-inicial.png", &png1),
            ("screenshots/02-tras-clic.png", &png2),
        ],
    )
}

fn digest_file(path: &Path) -> String {
    crate::capture::sha256_hex(&fs::read(path).expect("leer archivo sintético"))
}

#[test]
fn loads_v02_and_v03_and_serves_screenshots_by_validated_id() {
    let temp = TempRoot::new("load");
    let root_v02 = v02_bundle(&temp.path);
    let opened = open_bundle_at(&root_v02).expect("abrir v0.2");
    assert_eq!(opened.view("token".to_owned()).contract_version, "0.2");
    assert!(opened.view("token".to_owned()).review.is_none());
    let shot = opened
        .load_screenshot("captura-02")
        .expect("captura por ID");
    assert_eq!((shot.width, shot.height), (4, 4));
    assert_eq!(shot.integrity, "verified");
    assert!(shot
        .data_url
        .starts_with("data:image/png;base64,iVBORw0KGgo"));
    assert!(opened.load_screenshot("no-existe").is_err());
    assert!(opened.load_screenshot("../session.json").is_err());

    let root_v03 = v03_bundle(&temp.path);
    let opened = open_bundle_at(&root_v03).expect("abrir v0.3");
    let view = opened.view("token-v03".to_owned());
    assert_eq!(view.contract_version, "0.3");
    assert_eq!(view.session["events"][3]["event"]["status"], "captured");
    assert_eq!(
        view.session["events"][3]["event"]["control"]["automation_id"],
        "btnSave"
    );
    let shot = opened.load_screenshot("captura-01").expect("captura v0.3");
    assert_eq!(shot.integrity, "verified");
}

#[test]
fn rejects_unsupported_or_invalid_session_contracts() {
    let temp = TempRoot::new("contracts");
    let root = v02_bundle(&temp.path);

    let v01_dir = temp.path.join("v01");
    fs::create_dir_all(&v01_dir).expect("dir v0.1");
    fs::copy(root.join("session.json"), v01_dir.join("session.json")).expect("copiar sesión");
    let mut value: serde_json::Value =
        serde_json::from_str(&fs::read_to_string(v01_dir.join("session.json")).expect("leer"))
            .expect("json");
    value["contract_version"] = serde_json::json!("0.1");
    fs::write(v01_dir.join("session.json"), value.to_string()).expect("escribir v0.1");
    let error = open_bundle_at(&v01_dir).expect_err("v0.1 rechazado");
    assert!(error.contains("v0.1"));

    let unknown_dir = temp.path.join("unknown");
    fs::create_dir_all(&unknown_dir).expect("dir desconocido");
    let mut value: serde_json::Value =
        serde_json::from_str(&fs::read_to_string(root.join("session.json")).expect("leer"))
            .expect("json");
    value["contract_version"] = serde_json::json!("9.9");
    fs::write(unknown_dir.join("session.json"), value.to_string()).expect("escribir 9.9");
    assert!(open_bundle_at(&unknown_dir).is_err());

    let extra_dir = temp.path.join("extra");
    fs::create_dir_all(&extra_dir).expect("dir extra");
    let mut value: serde_json::Value =
        serde_json::from_str(&fs::read_to_string(root.join("session.json")).expect("leer"))
            .expect("json");
    value["campo_extra"] = serde_json::json!(true);
    fs::write(extra_dir.join("session.json"), value.to_string()).expect("escribir extra");
    let error = open_bundle_at(&extra_dir).expect_err("campo extra rechazado");
    assert!(error.contains("v0.2"));

    let v03 = v03_bundle(&temp.path);
    let broken_v03 = temp.path.join("broken-v03");
    fs::create_dir_all(&broken_v03).expect("dir broken v0.3");
    let mut value: serde_json::Value =
        serde_json::from_str(&fs::read_to_string(v03.join("session.json")).expect("leer"))
            .expect("json");
    value["events"][3]["event"]["control"]["value"] = serde_json::json!("texto prohibido");
    fs::write(broken_v03.join("session.json"), value.to_string()).expect("escribir broken v0.3");
    let error = open_bundle_at(&broken_v03).expect_err("value en v0.3 rechazado");
    assert!(error.contains("v0.3"));

    let missing_dir = temp.path.join("missing");
    fs::create_dir_all(&missing_dir).expect("dir vacío");
    assert!(open_bundle_at(&missing_dir).is_err());

    fs::write(missing_dir.join("session.json"), "{ no-json").expect("json inválido");
    let error = open_bundle_at(&missing_dir).expect_err("json inválido rechazado");
    assert!(error.contains("JSON"));
}

#[test]
fn saves_separate_review_atomically_reopens_and_preserves_originals() {
    let temp = TempRoot::new("save");
    let root = v02_bundle(&temp.path);
    let original_paths = [
        "session.json",
        "session.md",
        "screenshots/01-inicial.png",
        "screenshots/02-tras-clic.png",
    ];
    let before: Vec<String> = original_paths
        .iter()
        .map(|relative| digest_file(&root.join(relative)))
        .collect();

    let opened = open_bundle_at(&root).expect("abrir bundle");
    let draft = ReviewDraft {
        session_id: "TRACE-20261224-101530".to_owned(),
        expected: "El botón guarda el formulario.\nSegunda línea.".to_owned(),
        observed: "El clic no cambió el estado visible.".to_owned(),
        bug_markers: vec![
            ReviewBugMarkerDraft {
                event_index: 2,
                at_ms: 1_250,
                note: "  clic sin efecto  ".to_owned(),
            },
            ReviewBugMarkerDraft {
                event_index: 0,
                at_ms: 0,
                note: String::new(),
            },
        ],
    };
    let saved = opened.save_review(&draft).expect("guardar review.json");
    assert_eq!(saved.bug_markers[0].event_index, 0);
    assert_eq!(saved.bug_markers[1].event_index, 2);
    assert_eq!(saved.bug_markers[1].note, "clic sin efecto");

    let review_path = root.join("review.json");
    let review_text = fs::read_to_string(&review_path).expect("leer review.json");
    let review_json: serde_json::Value = serde_json::from_str(&review_text).expect("json review");
    assert_eq!(review_json["review_version"], "1");
    assert_eq!(review_json["session_id"], "TRACE-20261224-101530");
    assert_eq!(review_json["expected"], draft.expected);
    assert_eq!(review_json["observed"], draft.observed);
    assert_eq!(review_json["bug_markers"].as_array().map(Vec::len), Some(2));
    assert!(!review_text.contains("outcome"));
    let session_json: serde_json::Value =
        serde_json::from_str(&fs::read_to_string(root.join("session.json")).expect("leer session"))
            .expect("json session");
    assert!(session_json.get("outcome").is_none());
    assert!(session_json.get("expected").is_none());

    for (relative, expected_digest) in original_paths.iter().zip(before.iter()) {
        assert_eq!(
            &digest_file(&root.join(relative)),
            expected_digest,
            "el original {relative} no debe cambiar"
        );
    }
    let leftovers: Vec<_> = fs::read_dir(&root)
        .expect("listar raíz")
        .filter_map(Result::ok)
        .map(|entry| entry.file_name().to_string_lossy().into_owned())
        .filter(|name| name.contains(".tmp-"))
        .collect();
    assert!(leftovers.is_empty());

    let reopened = open_bundle_at(&root).expect("reabrir con review.json");
    let review = reopened
        .view("reopen".to_owned())
        .review
        .expect("revisión cargada");
    assert_eq!(review, saved);

    let updated = reopened
        .save_review(&ReviewDraft {
            session_id: review.session_id.clone(),
            expected: "Esperado actualizado".to_owned(),
            observed: "Observado actualizado".to_owned(),
            bug_markers: vec![ReviewBugMarkerDraft {
                event_index: 0,
                at_ms: 0,
                note: "nota actualizada".to_owned(),
            }],
        })
        .expect("segundo guardado");
    let reopened_again = open_bundle_at(&root).expect("reabrir tras segundo guardado");
    assert_eq!(
        reopened_again.view("reopen-2".to_owned()).review,
        Some(updated)
    );

    for (relative, expected_digest) in original_paths.iter().zip(before.iter()) {
        assert_eq!(
            &digest_file(&root.join(relative)),
            expected_digest,
            "el original {relative} sigue intacto tras varios guardados"
        );
    }
}

#[test]
fn save_validates_draft_redacts_and_keeps_previous_file_on_error() {
    let temp = TempRoot::new("save-errors");
    let root = v02_bundle(&temp.path);
    let opened = open_bundle_at(&root).expect("abrir bundle");

    let valid = ReviewDraft {
        session_id: "TRACE-20261224-101530".to_owned(),
        expected: "password=sintetico-secreto".to_owned(),
        observed: "correcto".to_owned(),
        bug_markers: vec![],
    };
    let saved = opened.save_review(&valid).expect("guardar con redacción");
    assert!(saved.expected.contains("[REDACTADO]"));
    assert!(!saved.expected.contains("sintetico-secreto"));
    let before = fs::read(root.join("review.json")).expect("review previo");

    let invalid_drafts = [
        ReviewDraft {
            session_id: "OTRA".to_owned(),
            ..valid.clone()
        },
        ReviewDraft {
            expected: "x".repeat(4_001),
            ..valid.clone()
        },
        ReviewDraft {
            expected: "control\u{0007}".to_owned(),
            ..valid.clone()
        },
        ReviewDraft {
            observed: "control\u{0000}".to_owned(),
            ..valid.clone()
        },
        ReviewDraft {
            bug_markers: vec![ReviewBugMarkerDraft {
                event_index: 999,
                at_ms: 0,
                note: String::new(),
            }],
            ..valid.clone()
        },
        ReviewDraft {
            bug_markers: vec![ReviewBugMarkerDraft {
                event_index: 2,
                at_ms: 999,
                note: String::new(),
            }],
            ..valid.clone()
        },
        ReviewDraft {
            bug_markers: vec![
                ReviewBugMarkerDraft {
                    event_index: 2,
                    at_ms: 1_250,
                    note: String::new(),
                },
                ReviewBugMarkerDraft {
                    event_index: 2,
                    at_ms: 1_250,
                    note: "duplicada".to_owned(),
                },
            ],
            ..valid.clone()
        },
        ReviewDraft {
            bug_markers: vec![ReviewBugMarkerDraft {
                event_index: 0,
                at_ms: 0,
                note: "n".repeat(281),
            }],
            ..valid.clone()
        },
        ReviewDraft {
            bug_markers: vec![ReviewBugMarkerDraft {
                event_index: 0,
                at_ms: 0,
                note: "dos\nlíneas".to_owned(),
            }],
            ..valid.clone()
        },
    ];
    for (index, draft) in invalid_drafts.iter().enumerate() {
        assert!(
            opened.save_review(draft).is_err(),
            "borrador inválido {index} debe rechazarse"
        );
        assert_eq!(
            fs::read(root.join("review.json")).expect("review conservado"),
            before,
            "un fallo de validación no debe alterar review.json"
        );
    }

    let changed = ReviewDraft {
        session_id: "TRACE-20261224-101530".to_owned(),
        expected: "cambio".to_owned(),
        observed: String::new(),
        bug_markers: vec![],
    };
    let mut session: serde_json::Value =
        serde_json::from_str(&fs::read_to_string(root.join("session.json")).expect("leer session"))
            .expect("json");
    session["title"] = serde_json::json!("Título cambiado");
    fs::write(root.join("session.json"), session.to_string()).expect("cambiar session.json");
    let error = opened
        .save_review(&changed)
        .expect_err("sesión cambiada rechazada");
    assert!(error.contains("cambió"));
}

#[test]
fn review_json_errors_are_rejected_without_overwriting() {
    let temp = TempRoot::new("review-errors");
    let root = v02_bundle(&temp.path);
    let opened = open_bundle_at(&root).expect("abrir bundle");
    let saved = opened
        .save_review(&ReviewDraft {
            session_id: "TRACE-20261224-101530".to_owned(),
            expected: "ok".to_owned(),
            observed: "ok".to_owned(),
            bug_markers: vec![],
        })
        .expect("guardar revisión base");
    let review_path = root.join("review.json");
    let base_text = fs::read_to_string(&review_path).expect("leer review");

    let broken_cases = [
        "{ no-json".to_owned(),
        serde_json::json!({
            "review_version": "1",
            "session_id": "TRACE-OTRA",
            "session_sha256": "0".repeat(64),
            "expected": "",
            "observed": "",
            "bug_markers": []
        })
        .to_string(),
        serde_json::json!({
            "review_version": "9",
            "session_id": saved.session_id,
            "session_sha256": "0".repeat(64),
            "expected": "",
            "observed": "",
            "bug_markers": []
        })
        .to_string(),
    ];
    for broken in &broken_cases {
        fs::write(&review_path, broken).expect("escribir review inválido");
        assert!(open_bundle_at(&root).is_err());
    }
    assert_eq!(
        fs::read_to_string(&review_path).expect("review intacto"),
        broken_cases[2]
    );

    fs::write(&review_path, &base_text).expect("restaurar review");
    let mut review_json: serde_json::Value = serde_json::from_str(&base_text).expect("json");
    review_json["bug_markers"] = serde_json::json!([
        {"event_index": 99, "at_ms": 0, "note": ""}
    ]);
    fs::write(&review_path, review_json.to_string()).expect("review marker fuera de rango");
    assert!(open_bundle_at(&root).is_err());
}

#[test]
fn screenshots_reject_integrity_dimension_and_size_failures() {
    let temp = TempRoot::new("shots");
    let root = v02_bundle(&temp.path);
    let opened = open_bundle_at(&root).expect("abrir bundle");

    let shot_path = root.join("screenshots/01-inicial.png");
    let original = fs::read(&shot_path).expect("PNG original");
    let mut tampered = original.clone();
    let last = tampered.len() - 1;
    tampered[last] ^= 0xff;
    fs::write(&shot_path, &tampered).expect("PNG alterado");
    let error = opened
        .load_screenshot("captura-01")
        .expect_err("SHA-256 alterado rechazado");
    assert!(error.contains("integridad"));
    fs::write(&shot_path, &original).expect("restaurar PNG");
    assert!(opened.load_screenshot("captura-01").is_ok());

    fs::write(&shot_path, b"no es un png").expect("contenido no PNG");
    assert!(opened.load_screenshot("captura-01").is_err());
    fs::write(&shot_path, &original).expect("restaurar PNG");

    let mut session: serde_json::Value =
        serde_json::from_str(&fs::read_to_string(root.join("session.json")).expect("leer session"))
            .expect("json session");
    session["screenshots"][0]["width"] = serde_json::json!(5);
    session["screenshots"][0]["height"] = serde_json::json!(5);
    fs::write(root.join("session.json"), session.to_string()).expect("catálogo alterado");
    let mismatched = open_bundle_at(&root).expect("abrir catálogo con dimensiones distintas");
    let error = mismatched
        .load_screenshot("captura-01")
        .expect_err("dimensiones PNG distintas al catálogo rechazadas");
    assert!(error.contains("dimensiones"));

    assert_eq!(base64_encode(b"TRACE"), "VFJBQ0U=");
    assert!(resolve_regular_file(&root, "screenshots/01-inicial.png", 4).is_err());
    assert!(read_capped(&shot_path, 4).is_err());
    let canonical_root = fs::canonicalize(&root).expect("raíz canónica");
    assert_eq!(
        resolve_regular_file(
            &canonical_root,
            "screenshots/01-inicial.png",
            MAX_SCREENSHOT_BYTES
        )
        .expect("límite normal")
        .1
        .len() as usize,
        original.len()
    );

    for unsafe_path in [
        "",
        "../session.json",
        "screenshots/../../fuera.png",
        "screenshots\\01-inicial.png",
        "C:/Windows/win.ini",
        "/abs/ruta.png",
        "screenshots//01-inicial.png",
        "screenshots/.oculto.png",
        "screenshots/01-inicial.png.",
    ] {
        assert!(
            ensure_safe_relative(unsafe_path).is_err(),
            "ruta insegura rechazada: {unsafe_path}"
        );
    }
}

#[cfg(target_os = "windows")]
#[test]
fn rejects_symlinks_junctions_and_reparse_points() {
    use std::process::Command;

    fn make_junction(link: &Path, target: &Path) -> bool {
        Command::new("cmd")
            .args([
                "/C",
                "mklink",
                "/J",
                &link.to_string_lossy(),
                &target.to_string_lossy(),
            ])
            .status()
            .map(|status| status.success())
            .unwrap_or(false)
    }

    fn remove_junction(link: &Path) {
        let _ = Command::new("cmd")
            .args(["/C", "rmdir", &link.to_string_lossy()])
            .status();
    }

    let temp = TempRoot::new("reparse");
    let root = v02_bundle(&temp.path);
    let outside = temp.path.join("fuera");
    fs::create_dir_all(&outside).expect("dir fuera");
    fs::write(outside.join("01-inicial.png"), b"contenido fuera").expect("archivo fuera");

    let screenshots_link = root.join("screenshots-junction");
    let original_screenshots = root.join("screenshots");
    assert!(make_junction(&screenshots_link, &outside));
    fs::rename(&original_screenshots, root.join("screenshots-real")).expect("mover screenshots");
    fs::rename(&screenshots_link, &original_screenshots).expect("colocar junction");
    let opened = open_bundle_at(&root).expect("sesión válida");
    let error = opened
        .load_screenshot("captura-01")
        .expect_err("junction en screenshots rechazado");
    assert!(error.contains("enlace") || error.contains("reanálisis"));
    remove_junction(&original_screenshots);
    fs::rename(root.join("screenshots-real"), &original_screenshots)
        .expect("restaurar screenshots");

    fs::write(root.join("review.json"), "{}").expect("review base");
    fs::remove_file(root.join("review.json")).expect("quitar review archivo");
    let review_link = root.join("review.json");
    assert!(make_junction(&review_link, &outside));
    let error = open_bundle_at(&root).expect_err("review.json junction rechazado");
    assert!(error.contains("enlace") || error.contains("reanálisis"));
    remove_junction(&review_link);
    assert!(fs::read_dir(&outside)
        .expect("listar fuera")
        .filter_map(Result::ok)
        .all(|entry| entry.file_name() == "01-inicial.png"));
}

#[test]
fn manager_keeps_tokens_bounded_and_releases_bundles() {
    let temp = TempRoot::new("manager");
    let root = v02_bundle(&temp.path);
    let manager = ReviewManager::default();
    let mut tokens = Vec::new();
    for _ in 0..9 {
        let bundle = open_bundle_at(&root).expect("abrir bundle");
        tokens.push(manager.insert(bundle).token);
    }
    assert!(manager.get(&tokens[0]).is_err());
    assert!(manager.get(&tokens[1]).is_ok());
    manager.remove(&tokens[1]);
    assert!(manager.get(&tokens[1]).is_err());
}
