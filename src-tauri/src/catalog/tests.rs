use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};

use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use trace_catalog::{
    CatalogReference, PackageContract, ProjectInput, ProjectSearch, ProjectStatus,
    ProjectStatusFilter, ReferenceKind, ReferenceSearch, ReferenceState, ReferenceStateFilter,
    Registration,
};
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
use trace_incident::{export_incident_package, IncidentExportRequest, IncidentSource};

use super::logic::{self, CatalogManager, DATABASE_FILE_NAME};
use crate::review::ReviewManager;

static TEMP_COUNTER: AtomicU64 = AtomicU64::new(0);

struct TempDir {
    path: PathBuf,
}

impl TempDir {
    fn new(label: &str) -> Self {
        let sequence = TEMP_COUNTER.fetch_add(1, Ordering::Relaxed);
        let path = std::env::temp_dir().join(format!(
            "trace-catalog-tauri-{}-{}-{label}",
            std::process::id(),
            sequence
        ));
        fs::create_dir_all(&path).expect("crear directorio temporal sintético");
        Self { path }
    }

    fn path(&self) -> &Path {
        &self.path
    }
}

impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.path);
    }
}

fn id(value: &str) -> Identifier {
    Identifier::new(value).expect("identificador sintético")
}

fn sha256_hex(bytes: &[u8]) -> String {
    let digest = Sha256::digest(bytes);
    let mut output = String::new();
    for byte in digest {
        use std::fmt::Write as _;
        let _ = write!(output, "{byte:02x}");
    }
    output
}

fn make_png(width: u32, height: u32, rgb: [u8; 3]) -> Vec<u8> {
    let mut output = Vec::new();
    {
        let mut encoder = png::Encoder::new(&mut output, width, height);
        encoder.set_color(png::ColorType::Rgb);
        encoder.set_depth(png::BitDepth::Eight);
        let mut writer = encoder.write_header().expect("cabecera PNG sintética");
        let mut pixels = Vec::with_capacity((width * height * 3) as usize);
        for _ in 0..width * height {
            pixels.extend_from_slice(&rgb);
        }
        writer
            .write_image_data(&pixels)
            .expect("datos PNG sintéticos");
    }
    output
}

fn screenshot(
    screenshot_id: &str,
    path: &str,
    width: u32,
    height: u32,
    digest: &str,
    caption: &str,
) -> Screenshot {
    Screenshot {
        id: id(screenshot_id),
        path: RelativePngPath::new(path).expect("ruta PNG sintética"),
        caption: Some(caption.to_owned()),
        width: Some(width),
        height: Some(height),
        sha256: Some(Sha256Digest::new(digest).expect("SHA sintético")),
    }
}

fn environment() -> WindowsEnvironment {
    WindowsEnvironment {
        os_version: "Windows 11 Pro 23H2".to_owned(),
        os_build: Some("22631.0000".to_owned()),
        locale: Some("es-ES".to_owned()),
        display_scale_percent: Some(100),
    }
}

fn application() -> TargetApplication {
    TargetApplication {
        name: "App sintética".to_owned(),
        version: Some("1.0.0-sintetica".to_owned()),
        executable: Some("app-sintetica.exe".to_owned()),
    }
}

fn v02_session(session_id: &str, marker: &str, shas: &[&str; 3]) -> InteractionSession {
    let mut timeline = Vec::new();
    timeline.push(InteractionTimelineEvent {
        at_ms: 0,
        event: InteractionEventKind::Marker(MarkerEvent {
            kind: MarkerKind::Start,
            label: format!("Inicio sintético {marker}"),
        }),
    });
    timeline.push(InteractionTimelineEvent {
        at_ms: 0,
        event: InteractionEventKind::Screenshot(ScreenshotEvent {
            screenshot_id: id("shot-inicial"),
        }),
    });
    timeline.push(InteractionTimelineEvent {
        at_ms: 1_000,
        event: InteractionEventKind::Click(ClickEvent {
            button: PointerButton::Left,
            x: 2,
            y: 1,
            target_width: 4,
            target_height: 3,
            hit: ClickHit::Target,
            before_screenshot_id: Some(id("shot-inicial")),
            after_capture: AfterCaptureInfo {
                status: AfterCaptureStatus::Linked,
                screenshot_id: Some(id("shot-despues")),
                captured_at_ms: Some(1_500),
            },
        }),
    });
    timeline.push(InteractionTimelineEvent {
        at_ms: 1_500,
        event: InteractionEventKind::Screenshot(ScreenshotEvent {
            screenshot_id: id("shot-despues"),
        }),
    });
    timeline.push(InteractionTimelineEvent {
        at_ms: 2_000,
        event: InteractionEventKind::Click(ClickEvent {
            button: PointerButton::Right,
            x: 1,
            y: 1,
            target_width: 4,
            target_height: 3,
            hit: ClickHit::Child,
            before_screenshot_id: Some(id("shot-despues")),
            after_capture: AfterCaptureInfo {
                status: AfterCaptureStatus::AmbiguousOverlap,
                screenshot_id: None,
                captured_at_ms: None,
            },
        }),
    });
    timeline.push(InteractionTimelineEvent {
        at_ms: 2_500,
        event: InteractionEventKind::Marker(MarkerEvent {
            kind: MarkerKind::End,
            label: "Fin sintético".to_owned(),
        }),
    });

    InteractionSession {
        contract_version: InteractionContractVersion::V0_2,
        session_id: id(session_id),
        title: format!("Sesión sintética {marker}"),
        captured_at: Timestamp::new("2026-12-24T10:15:30.000Z").expect("timestamp"),
        environment: environment(),
        application: application(),
        capture_policy: CapturePolicy::default(),
        interaction_policy: InteractionPolicy::default(),
        screenshots: vec![
            screenshot(
                "shot-inicial",
                "screenshots/01-inicial.png",
                4,
                3,
                shas[0],
                &format!("Caption inicial {marker}"),
            ),
            screenshot(
                "shot-despues",
                "screenshots/02-despues.png",
                4,
                3,
                shas[1],
                &format!("Caption despues {marker}"),
            ),
            screenshot(
                "shot-no-seleccionada",
                "screenshots/03-no-seleccionada.png",
                4,
                3,
                shas[2],
                "Caption no seleccionada",
            ),
        ],
        events: timeline,
    }
}

fn v03_session(session_id: &str, marker: &str, shas: &[&str; 2]) -> UiaInteractionSession {
    let safe_state = UiaState {
        enabled: true,
        focused: false,
        selected: false,
        expanded: None,
        checked: Some(true),
        offscreen: false,
        read_only: false,
    };
    UiaInteractionSession {
        contract_version: UiaContractVersion::V0_3,
        session_id: id(session_id),
        title: format!("Sesión UIA sintética {marker}"),
        captured_at: Timestamp::new("2026-12-24T11:00:00Z").expect("timestamp"),
        environment: environment(),
        application: application(),
        capture_policy: CapturePolicy::default(),
        interaction_policy: InteractionPolicy::default(),
        uia_policy: UiaPolicy::default(),
        screenshots: vec![
            screenshot(
                "uia-antes",
                "capturas/01-antes.png",
                6,
                4,
                shas[0],
                &format!("Caption UIA antes {marker}"),
            ),
            screenshot(
                "uia-despues",
                "capturas/02-despues.png",
                6,
                4,
                shas[1],
                "Caption UIA despues",
            ),
        ],
        events: vec![
            UiaTimelineEvent {
                event_id: id("evt-001"),
                at_ms: 0,
                event: UiaEventKind::Marker(MarkerEvent {
                    kind: MarkerKind::Start,
                    label: format!("Inicio UIA sintético {marker}"),
                }),
            },
            UiaTimelineEvent {
                event_id: id("evt-002"),
                at_ms: 0,
                event: UiaEventKind::Screenshot(ScreenshotEvent {
                    screenshot_id: id("uia-antes"),
                }),
            },
            UiaTimelineEvent {
                event_id: id("evt-003"),
                at_ms: 1_000,
                event: UiaEventKind::Click(UiaClickEvent {
                    button: PointerButton::Left,
                    x: 3,
                    y: 2,
                    target_width: 6,
                    target_height: 4,
                    hit: ClickHit::Child,
                    before_screenshot_id: Some(id("uia-antes")),
                    after_capture: AfterCaptureInfo {
                        status: AfterCaptureStatus::Linked,
                        screenshot_id: Some(id("uia-despues")),
                        captured_at_ms: Some(1_800),
                    },
                    uia_observation_id: Some(id("evt-004")),
                }),
            },
            UiaTimelineEvent {
                event_id: id("evt-004"),
                at_ms: 1_200,
                event: UiaEventKind::UiaObservation(UiaObservationEvent {
                    click_event_id: id("evt-003"),
                    status: UiaCaptureStatus::Captured,
                    control: Some(UiaControl {
                        automation_id: Some(format!("btnGuardar-{marker}")),
                        control_type: "Button".to_owned(),
                        name: Some(format!("Control {marker}")),
                        name_omitted: None,
                        state: safe_state,
                        rect: UiaControlRect {
                            x: 1,
                            y: 1,
                            width: 2,
                            height: 2,
                        },
                    }),
                }),
            },
            UiaTimelineEvent {
                event_id: id("evt-005"),
                at_ms: 1_800,
                event: UiaEventKind::Screenshot(ScreenshotEvent {
                    screenshot_id: id("uia-despues"),
                }),
            },
            UiaTimelineEvent {
                event_id: id("evt-006"),
                at_ms: 2_200,
                event: UiaEventKind::Click(UiaClickEvent {
                    button: PointerButton::Right,
                    x: 1,
                    y: 1,
                    target_width: 6,
                    target_height: 4,
                    hit: ClickHit::Target,
                    before_screenshot_id: Some(id("uia-despues")),
                    after_capture: AfterCaptureInfo {
                        status: AfterCaptureStatus::AmbiguousOverlap,
                        screenshot_id: None,
                        captured_at_ms: None,
                    },
                    uia_observation_id: Some(id("evt-007")),
                }),
            },
            UiaTimelineEvent {
                event_id: id("evt-007"),
                at_ms: 2_250,
                event: UiaEventKind::UiaObservation(UiaObservationEvent {
                    click_event_id: id("evt-006"),
                    status: UiaCaptureStatus::Timeout,
                    control: None,
                }),
            },
            UiaTimelineEvent {
                event_id: id("evt-008"),
                at_ms: 3_000,
                event: UiaEventKind::Marker(MarkerEvent {
                    kind: MarkerKind::End,
                    label: "Fin UIA sintético".to_owned(),
                }),
            },
        ],
    }
}

fn write_pngs(root: &Path, files: &[(&str, &[u8])]) {
    for (relative, bytes) in files {
        let path = root.join(relative);
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent).expect("crear carpeta PNG");
        }
        fs::write(path, bytes).expect("escribir PNG sintético");
    }
}

fn write_v02_bundle(root: &Path, session: &InteractionSession, pngs: &[(&str, &[u8])]) -> String {
    fs::create_dir_all(root).expect("crear origen");
    session.validate().expect("sesión v0.2 sintética válida");
    let session_json = export_interaction_json(session).expect("JSON v0.2");
    fs::write(root.join("session.json"), &session_json).expect("escribir session.json");
    write_pngs(root, pngs);
    sha256_hex(session_json.as_bytes())
}

fn write_v03_bundle(
    root: &Path,
    session: &UiaInteractionSession,
    pngs: &[(&str, &[u8])],
) -> String {
    fs::create_dir_all(root).expect("crear origen");
    session.validate().expect("sesión v0.3 sintética válida");
    let session_json = export_uia_json(session).expect("JSON v0.3");
    fs::write(root.join("session.json"), &session_json).expect("escribir session.json");
    write_pngs(root, pngs);
    sha256_hex(session_json.as_bytes())
}

fn write_review_json(
    root: &Path,
    session_id: &str,
    session_sha256: &str,
    markers: &[(usize, u64, &str)],
) {
    let bug_markers: Vec<Value> = markers
        .iter()
        .map(|(event_index, at_ms, note)| {
            json!({
                "event_index": event_index,
                "at_ms": at_ms,
                "note": note,
            })
        })
        .collect();
    let review = json!({
        "review_version": "1",
        "session_id": session_id,
        "session_sha256": session_sha256,
        "expected": "Resultado esperado sintético",
        "observed": "Resultado observado sintético",
        "bug_markers": bug_markers,
    });
    let mut bytes = serde_json::to_vec_pretty(&review).expect("serializar review sintético");
    bytes.push(b'\n');
    fs::write(root.join("review.json"), bytes).expect("escribir review.json sintético");
}

fn v02_fixture(temp: &TempDir, dir_name: &str, session_id: &str, marker: &str) -> PathBuf {
    let png_a = make_png(4, 3, [10, 20, 30]);
    let png_b = make_png(4, 3, [40, 50, 60]);
    let png_c = make_png(4, 3, [70, 80, 90]);
    let sha_a = sha256_hex(&png_a);
    let sha_b = sha256_hex(&png_b);
    let sha_c = sha256_hex(&png_c);
    let session = v02_session(
        session_id,
        marker,
        &[sha_a.as_str(), sha_b.as_str(), sha_c.as_str()],
    );
    let pngs_raw = [png_a, png_b, png_c];
    let pngs: [(&str, &[u8]); 3] = [
        ("screenshots/01-inicial.png", &pngs_raw[0]),
        ("screenshots/02-despues.png", &pngs_raw[1]),
        ("screenshots/03-no-seleccionada.png", &pngs_raw[2]),
    ];
    let root = temp.path().join(dir_name);
    write_v02_bundle(&root, &session, &pngs);
    root
}

fn v03_fixture(temp: &TempDir, dir_name: &str, session_id: &str, marker: &str) -> PathBuf {
    let png_a = make_png(6, 4, [1, 2, 3]);
    let png_b = make_png(6, 4, [4, 5, 6]);
    let sha_a = sha256_hex(&png_a);
    let sha_b = sha256_hex(&png_b);
    let session = v03_session(session_id, marker, &[sha_a.as_str(), sha_b.as_str()]);
    let pngs_raw = [png_a, png_b];
    let pngs: [(&str, &[u8]); 2] = [
        ("capturas/01-antes.png", &pngs_raw[0]),
        ("capturas/02-despues.png", &pngs_raw[1]),
    ];
    let root = temp.path().join(dir_name);
    write_v03_bundle(&root, &session, &pngs);
    root
}

fn exported_v03_fixture(temp: &TempDir, dir_name: &str, session_id: &str, marker: &str) -> PathBuf {
    let source_root = v03_fixture(temp, &format!("{dir_name}-origen"), session_id, marker);
    let session_bytes = fs::read(source_root.join("session.json")).expect("leer session.json");
    write_review_json(
        &source_root,
        session_id,
        &sha256_hex(&session_bytes),
        &[(2, 1_000, "nota sintética")],
    );
    let mut request = IncidentExportRequest::new();
    request = request.with_screenshot(id("uia-despues"));
    let source = IncidentSource::open(&source_root).expect("abrir origen sintético");
    let output_parent = temp.path().join(format!("{dir_name}-salida"));
    fs::create_dir_all(&output_parent).expect("crear salida sintética");
    export_incident_package(&source, &request, &output_parent)
        .expect("exportar paquete sintético")
        .package_dir
}

fn snapshot_tree(root: &Path) -> BTreeMap<String, Vec<u8>> {
    fn visit(root: &Path, current: &Path, output: &mut BTreeMap<String, Vec<u8>>) {
        let mut entries: Vec<_> = fs::read_dir(current)
            .expect("leer directorio")
            .map(|entry| entry.expect("entrada"))
            .collect();
        entries.sort_by_key(|entry| entry.file_name());
        for entry in entries {
            let path = entry.path();
            let relative = path
                .strip_prefix(root)
                .expect("ruta relativa")
                .to_string_lossy()
                .replace('\\', "/");
            if path.is_dir() {
                visit(root, &path, output);
            } else {
                output.insert(relative, fs::read(&path).expect("leer archivo"));
            }
        }
    }
    let mut output = BTreeMap::new();
    visit(root, root, &mut output);
    output
}

fn create_project(manager: &CatalogManager, name: &str, environment: &str, version: &str) -> i64 {
    logic::create_project(manager, ProjectInput::new(name, environment, version))
        .expect("crear proyecto")
        .id
}

fn error_keys_and_no_path(error: &serde_json::Value, forbidden: &[&str]) {
    let object = error.as_object().expect("DTO de error objeto");
    let mut keys: Vec<&str> = object.keys().map(String::as_str).collect();
    keys.sort_unstable();
    assert_eq!(keys, ["code", "message"]);
    let serialized = error.to_string();
    for marker in forbidden {
        assert!(
            !serialized.contains(marker),
            "el error no debe incluir la ruta privada"
        );
    }
}

#[test]
fn creates_database_in_missing_parent_persists_and_paginates_projects() {
    let temp = TempDir::new("persistencia");
    let database_path = temp
        .path()
        .join("perfil-local")
        .join("datos")
        .join(DATABASE_FILE_NAME);
    let manager = CatalogManager::open_at(database_path.clone());
    assert!(
        database_path.is_file(),
        "la base debe crearse en el backend"
    );

    for index in 1..=7 {
        let environment = if index == 3 {
            "Windows 11 Pro 23H2"
        } else {
            "Windows 10 QA"
        };
        let input = ProjectInput::new(format!("Proyecto {index:02}"), environment, "1.0.0")
            .with_description(format!("Descripción sintética {index}"));
        logic::create_project(&manager, input).expect("alta de proyecto");
    }

    let by_environment = logic::search_projects(
        &manager,
        ProjectSearch {
            text: Some("23H2".to_owned()),
            ..ProjectSearch::default()
        },
    )
    .expect("búsqueda por entorno");
    assert_eq!(by_environment.total_items, 1);
    assert_eq!(by_environment.items[0].name, "Proyecto 03");

    let first_page = logic::search_projects(
        &manager,
        ProjectSearch {
            page: 1,
            page_size: 3,
            ..ProjectSearch::default()
        },
    )
    .expect("primera página");
    assert_eq!(first_page.total_items, 7);
    assert_eq!(first_page.total_pages, 3);
    assert_eq!(first_page.items.len(), 3);
    let third_page = logic::search_projects(
        &manager,
        ProjectSearch {
            page: 3,
            page_size: 3,
            ..ProjectSearch::default()
        },
    )
    .expect("tercera página");
    assert_eq!(third_page.items.len(), 1);
    assert_eq!(third_page.items[0].name, "Proyecto 07");

    let project_id = first_page.items[0].id;
    let updated = logic::update_project(
        &manager,
        project_id,
        ProjectInput::new("Proyecto 01", "Linux QA", "9.9.9")
            .with_description("Regresión de pagos"),
    )
    .expect("editar entorno y versión");
    assert_eq!(updated.environment, "Linux QA");
    assert_eq!(updated.version, "9.9.9");
    assert_eq!(updated.description.as_deref(), Some("Regresión de pagos"));

    let archived = logic::archive_project(&manager, project_id).expect("archivar");
    assert_eq!(archived.status, ProjectStatus::Archived);
    assert!(archived.archived_at.is_some());
    let active = logic::search_projects(&manager, ProjectSearch::default()).expect("activos");
    assert_eq!(active.total_items, 6);
    let archived_page = logic::search_projects(
        &manager,
        ProjectSearch {
            status: ProjectStatusFilter::Archived,
            ..ProjectSearch::default()
        },
    )
    .expect("archivados");
    assert_eq!(archived_page.total_items, 1);
    let all = logic::search_projects(
        &manager,
        ProjectSearch {
            status: ProjectStatusFilter::All,
            ..ProjectSearch::default()
        },
    )
    .expect("todos");
    assert_eq!(all.total_items, 7);

    let error = logic::update_project(
        &manager,
        project_id,
        ProjectInput::new("No permitido", "Entorno", "1.0.0"),
    )
    .expect_err("un proyecto archivado no se edita");
    assert_eq!(error.code, "project_archived");

    let restored = logic::unarchive_project(&manager, project_id).expect("restaurar");
    assert_eq!(restored.status, ProjectStatus::Active);
    assert!(restored.archived_at.is_none());
    logic::update_project(
        &manager,
        project_id,
        ProjectInput::new("Proyecto 01", "Linux QA", "9.9.10")
            .with_description("Regresión de pagos"),
    )
    .expect("edición tras restaurar");

    drop(manager);
    let reopened = CatalogManager::open_at(database_path);
    let found = logic::search_projects(
        &reopened,
        ProjectSearch {
            text: Some("pagos".to_owned()),
            ..ProjectSearch::default()
        },
    )
    .expect("búsqueda tras reapertura");
    assert_eq!(found.total_items, 1);
    assert_eq!(found.items[0].version, "9.9.10");
    assert_eq!(found.items[0].environment, "Linux QA");
}

#[test]
fn safe_errors_never_expose_database_package_paths_or_details() {
    let temp = TempDir::new("errores");
    let blocker = temp.path().join("archivo-bloqueo-privado");
    fs::write(&blocker, b"no es un directorio").expect("archivo de bloqueo");
    let failed = CatalogManager::open_at(blocker.join(DATABASE_FILE_NAME));
    let error = logic::create_project(&failed, ProjectInput::new("Proyecto", "Windows", "1.0.0"))
        .expect_err("no se puede abrir la base");
    assert_eq!(error.code, "database_open");
    let json = serde_json::to_value(&error).expect("serializar error");
    error_keys_and_no_path(
        &json,
        &["archivo-bloqueo-privado", &temp.path().to_string_lossy()],
    );

    let database = temp.path().join("catalogo.sqlite3");
    let manager = CatalogManager::open_at(database);
    let project_id = create_project(&manager, "Proyecto seguro", "Windows 11", "1.0.0");

    let sentinel = "PaquetePrivado9F3A";
    let missing_root = temp.path().join(sentinel);
    let error = logic::register_selected_root(
        &manager,
        project_id,
        ReferenceKind::ValidatedSessionPackage,
        &missing_root,
    )
    .expect_err("raíz inexistente");
    assert_eq!(error.code, "invalid_package_root");
    let json = serde_json::to_value(&error).expect("serializar error");
    error_keys_and_no_path(&json, &[sentinel, &temp.path().to_string_lossy()]);

    fs::create_dir_all(&missing_root).expect("carpeta sintética vacía");
    let error = logic::register_selected_root(
        &manager,
        project_id,
        ReferenceKind::ValidatedSessionPackage,
        &missing_root,
    )
    .expect_err("sesión inexistente");
    assert_eq!(error.code, "invalid_session_package");
    let json = serde_json::to_value(&error).expect("serializar error");
    error_keys_and_no_path(&json, &[sentinel, &temp.path().to_string_lossy()]);

    let session_root = v02_fixture(
        &temp,
        "ruta-reutilizada-7Q",
        "TRACE-REUTILIZADA",
        "original",
    );
    logic::register_selected_root(
        &manager,
        project_id,
        ReferenceKind::ValidatedSessionPackage,
        &session_root,
    )
    .expect("registro inicial");
    let png_a = make_png(4, 3, [99, 98, 97]);
    let png_b = make_png(4, 3, [96, 95, 94]);
    let png_c = make_png(4, 3, [93, 92, 91]);
    let shas = [sha256_hex(&png_a), sha256_hex(&png_b), sha256_hex(&png_c)];
    let replacement = v02_session(
        "TRACE-REUTILIZADA",
        "cambiado",
        &[shas[0].as_str(), shas[1].as_str(), shas[2].as_str()],
    );
    let replacement_json = export_interaction_json(&replacement).expect("JSON sintético");
    fs::write(session_root.join("session.json"), replacement_json).expect("sustituir sesión");
    let error = logic::register_selected_root(
        &manager,
        project_id,
        ReferenceKind::ValidatedSessionPackage,
        &session_root,
    )
    .expect_err("misma ruta con otro artefacto");
    assert_eq!(error.code, "path_already_linked");
    let json = serde_json::to_value(&error).expect("serializar error");
    error_keys_and_no_path(
        &json,
        &["ruta-reutilizada-7Q", &temp.path().to_string_lossy()],
    );
}

#[test]
fn registration_dedup_integrity_and_unlink_preserve_originals() {
    let temp = TempDir::new("ciclo");
    let manager = CatalogManager::open_at(temp.path().join("catalogo.sqlite3"));
    let project_id = create_project(&manager, "Checkout QA", "Windows 11 Pro 23H2", "2.4.0");

    let secret_marker = "SINTETICO_NO_EXPONER_7Q";
    let session_v02 = v02_fixture(&temp, "sesion-v02", "TRACE-SESION-02", secret_marker);
    let canonical_v02 = fs::canonicalize(&session_v02).expect("raíz canónica");
    let private_v02 = format!("RUTA_PRIVADA_{secret_marker}");
    let session_v03 = v03_fixture(&temp, "sesion-v03", "TRACE-SESION-03", "v03");
    let exported = exported_v03_fixture(&temp, "incidente", "TRACE-EXPORT-03", "export");

    let registered_v02 = logic::register_selected_root(
        &manager,
        project_id,
        ReferenceKind::ValidatedSessionPackage,
        &session_v02,
    )
    .expect("registrar sesión v0.2");
    assert!(!registered_v02.deduplicated);
    assert_eq!(
        registered_v02.reference.kind,
        ReferenceKind::ValidatedSessionPackage
    );
    assert_eq!(
        registered_v02.reference.contract_version,
        PackageContract::V0_2
    );
    assert_eq!(registered_v02.reference.session_id, "TRACE-SESION-02");
    assert_eq!(registered_v02.reference.screenshot_count, 3);
    assert_eq!(registered_v02.reference.event_count, Some(6));
    assert_eq!(registered_v02.reference.state, ReferenceState::Verified);
    assert!(registered_v02.reference.state_reason.is_none());

    let duplicate = logic::register_selected_root(
        &manager,
        project_id,
        ReferenceKind::ValidatedSessionPackage,
        &session_v02,
    )
    .expect("registro duplicado");
    assert!(duplicate.deduplicated);
    assert_eq!(duplicate.reference.id, registered_v02.reference.id);

    let registered_v03 = logic::register_selected_root(
        &manager,
        project_id,
        ReferenceKind::ValidatedSessionPackage,
        &session_v03,
    )
    .expect("registrar sesión v0.3");
    assert!(!registered_v03.deduplicated);
    assert_eq!(
        registered_v03.reference.contract_version,
        PackageContract::V0_3
    );

    let registered_export = logic::register_selected_root(
        &manager,
        project_id,
        ReferenceKind::ExportedIncidentPackage,
        &exported,
    )
    .expect("registrar exportado");
    assert!(!registered_export.deduplicated);
    assert_eq!(
        registered_export.reference.kind,
        ReferenceKind::ExportedIncidentPackage
    );
    assert_eq!(registered_export.reference.session_id, "TRACE-EXPORT-03");
    assert!(registered_export.reference.manifest_sha256.is_some());
    assert_eq!(registered_export.reference.screenshot_count, 1);
    assert!(!registered_export.reference.has_filtered_logs);
    let duplicate_export = logic::register_selected_root(
        &manager,
        project_id,
        ReferenceKind::ExportedIncidentPackage,
        &exported,
    )
    .expect("duplicado exportado");
    assert!(duplicate_export.deduplicated);
    assert_eq!(
        duplicate_export.reference.id,
        registered_export.reference.id
    );

    let page_one = logic::list_references(
        &manager,
        ReferenceSearch {
            project_id,
            page: 1,
            page_size: 2,
            ..ReferenceSearch::for_project(project_id)
        },
    )
    .expect("listar referencias");
    assert_eq!(page_one.total_items, 3);
    assert_eq!(page_one.total_pages, 2);
    assert_eq!(page_one.items.len(), 2);
    let page_two = logic::list_references(
        &manager,
        ReferenceSearch {
            project_id,
            page: 2,
            page_size: 2,
            ..ReferenceSearch::for_project(project_id)
        },
    )
    .expect("segunda página de referencias");
    assert_eq!(page_two.items.len(), 1);

    let verified = logic::verify_all_references(&manager).expect("comprobar todo");
    assert_eq!(verified.len(), 3);
    assert!(verified
        .iter()
        .all(|reference| reference.state == ReferenceState::Verified
            && reference.checked_at.is_some()));
    let verified_project =
        logic::verify_project_references(&manager, project_id).expect("comprobar proyecto");
    assert_eq!(verified_project.len(), 3);

    let session_path = session_v02.join("session.json");
    let original_session = fs::read(&session_path).expect("leer session original");
    let mut tampered = original_session.clone();
    tampered.push(b'\n');
    fs::write(&session_path, &tampered).expect("modificar sesión");
    let modified = logic::verify_reference(&manager, registered_v02.reference.id)
        .expect("la modificación no es error de API");
    assert_eq!(modified.state, ReferenceState::Modified);
    assert_eq!(
        modified.state_reason.as_deref(),
        Some("package_digest_mismatch")
    );
    let modified_only = logic::list_references(
        &manager,
        ReferenceSearch {
            project_id,
            state: ReferenceStateFilter::Modified,
            ..ReferenceSearch::for_project(project_id)
        },
    )
    .expect("filtrar modificadas");
    assert_eq!(modified_only.total_items, 1);
    fs::write(&session_path, &original_session).expect("restaurar sesión");
    let restored =
        logic::verify_reference(&manager, registered_v02.reference.id).expect("recomprobar");
    assert_eq!(restored.state, ReferenceState::Verified);
    assert!(restored.state_reason.is_none());

    let manifest_path = exported.join("manifest.json");
    let original_manifest = fs::read(&manifest_path).expect("leer manifiesto");
    fs::remove_file(&manifest_path).expect("quitar manifiesto");
    let missing_export = logic::verify_reference(&manager, registered_export.reference.id)
        .expect("ausencia no es error de API");
    assert_eq!(missing_export.state, ReferenceState::Missing);
    assert_eq!(
        missing_export.state_reason.as_deref(),
        Some("missing_manifest")
    );
    let missing_only = logic::list_references(
        &manager,
        ReferenceSearch {
            project_id,
            state: ReferenceStateFilter::Missing,
            ..ReferenceSearch::for_project(project_id)
        },
    )
    .expect("filtrar ausentes");
    assert_eq!(missing_only.total_items, 1);
    fs::write(&manifest_path, &original_manifest).expect("restaurar manifiesto");
    assert_eq!(
        logic::verify_reference(&manager, registered_export.reference.id)
            .expect("recomprobar")
            .state,
        ReferenceState::Verified
    );

    let dto_json = serde_json::to_string(&modified).expect("serializar DTO");
    let forbidden_path = canonical_v02.to_string_lossy().into_owned();
    assert!(!dto_json.contains(&forbidden_path));
    assert!(!dto_json.contains(&private_v02));
    assert!(!dto_json.contains(secret_marker));
    assert!(!dto_json.contains("private_root"));

    let before = snapshot_tree(&session_v02);
    let receipt =
        logic::unlink_reference(&manager, registered_v02.reference.id).expect("desvincular");
    assert!(receipt.originals_preserved);
    assert_eq!(receipt.reference_id, registered_v02.reference.id);
    assert_eq!(receipt.kind, ReferenceKind::ValidatedSessionPackage);
    assert_eq!(
        logic::get_reference(&manager, registered_v02.reference.id)
            .expect_err("referencia eliminada del catálogo")
            .code,
        "reference_not_found"
    );
    assert_eq!(
        snapshot_tree(&session_v02),
        before,
        "desvincular no debe tocar los archivos originales"
    );
    let project = logic::get_project(&manager, project_id).expect("proyecto");
    assert_eq!(project.reference_count, 2);
}

#[test]
fn verified_sessions_open_in_review_with_integrity_and_recording_guards() {
    let temp = TempDir::new("revision");
    let manager = CatalogManager::open_at(temp.path().join("catalogo.sqlite3"));
    let project_id = create_project(&manager, "Revisión QA", "Windows 11", "3.0.0");
    let session_root = v03_fixture(&temp, "sesion-revision", "TRACE-REVISION-03", "revision");
    let canonical = fs::canonicalize(&session_root).expect("ruta canónica");
    let exported = exported_v03_fixture(&temp, "incidente-revision", "TRACE-REV-EXP", "rev-export");

    let session = logic::register_selected_root(
        &manager,
        project_id,
        ReferenceKind::ValidatedSessionPackage,
        &session_root,
    )
    .expect("registrar sesión");
    let exported_ref = logic::register_selected_root(
        &manager,
        project_id,
        ReferenceKind::ExportedIncidentPackage,
        &exported,
    )
    .expect("registrar exportado");

    let review = ReviewManager::default();
    let opened = logic::open_verified_session_in_review(
        &manager,
        &review,
        session.reference.id,
        "idle",
        "idle",
    )
    .expect("abrir sesión verificada");
    assert_eq!(opened.contract_version, "0.3");
    assert_eq!(opened.session_id, "TRACE-REVISION-03");
    assert!(!opened.token.is_empty());
    let view_json = serde_json::to_string(&opened).expect("serializar vista");
    let canonical_text = canonical.to_string_lossy().into_owned();
    assert!(!view_json.contains(&canonical_text));
    assert!(!view_json.contains("private_root"));
    assert!(!view_json.contains("session-revision"));

    let stored = review.get(&opened.token).expect("bundle en memoria");
    let screenshot = stored
        .load_screenshot("uia-despues")
        .expect("captura verificada del paquete");
    assert!(screenshot.data_url.starts_with("data:image/png;base64,"));
    assert_eq!(screenshot.integrity, "verified");

    let error = logic::open_verified_session_in_review(
        &manager,
        &review,
        exported_ref.reference.id,
        "idle",
        "idle",
    )
    .expect_err("un exportado no se abre como sesión");
    assert_eq!(error.code, "reference_not_reviewable");

    for phase in ["active", "paused", "stopping"] {
        let error = logic::open_verified_session_in_review(
            &manager,
            &review,
            session.reference.id,
            phase,
            "idle",
        )
        .expect_err("grabación manual en curso");
        assert_eq!(error.code, "interaction_active");

        let error = logic::open_verified_session_in_review(
            &manager,
            &review,
            session.reference.id,
            "idle",
            phase,
        )
        .expect_err("captura retroactiva en curso");
        assert_eq!(error.code, "replay_active");
        assert!(error.message.contains("captura retroactiva"));
        assert!(!error.message.contains("privada"));
    }
    assert!(logic::interaction_blocks_review("active"));
    assert!(logic::interaction_blocks_review("paused"));
    assert!(logic::interaction_blocks_review("stopping"));
    assert!(!logic::interaction_blocks_review("idle"));
    assert!(!logic::interaction_blocks_review("stopped"));
    assert!(!logic::interaction_blocks_review("exported"));
    assert!(logic::replay_blocks_review("active"));
    assert!(logic::replay_blocks_review("paused"));
    assert!(logic::replay_blocks_review("stopping"));
    assert!(!logic::replay_blocks_review("idle"));
    assert!(!logic::replay_blocks_review("stopped"));

    let with_replay_stopped = logic::open_verified_session_in_review(
        &manager,
        &review,
        session.reference.id,
        "idle",
        "stopped",
    )
    .expect("una captura retroactiva detenida no bloquea la apertura");
    assert_ne!(with_replay_stopped.token, opened.token);

    let session_path = session_root.join("session.json");
    let original = fs::read(&session_path).expect("leer sesión");
    let mut tampered = original.clone();
    tampered.push(b'\n');
    fs::write(&session_path, &tampered).expect("alterar sesión");
    let error = logic::open_verified_session_in_review(
        &manager,
        &review,
        session.reference.id,
        "idle",
        "idle",
    )
    .expect_err("la sesión alterada no se abre");
    assert_eq!(error.code, "reference_not_verified");
    let checked = logic::get_reference(&manager, session.reference.id).expect("referencia");
    assert_eq!(checked.state, ReferenceState::Modified);

    fs::write(&session_path, &original).expect("restaurar sesión");
    let reopened = logic::open_verified_session_in_review(
        &manager,
        &review,
        session.reference.id,
        "idle",
        "idle",
    )
    .expect("reabrir tras restaurar");
    assert_ne!(reopened.token, opened.token);

    logic::unlink_reference(&manager, session.reference.id).expect("desvincular");
    let error = logic::open_verified_session_in_review(
        &manager,
        &review,
        session.reference.id,
        "idle",
        "idle",
    )
    .expect_err("referencia desvinculada");
    assert_eq!(error.code, "reference_not_found");
}

#[test]
fn native_picker_flow_is_explicit_cancellable_and_keeps_paths_private() {
    let temp = TempDir::new("selector");
    let manager = CatalogManager::open_at(temp.path().join("catalogo.sqlite3"));
    let project_id = create_project(&manager, "Selector QA", "Windows 11", "1.2.3");
    let session_root = v02_fixture(&temp, "sesion-selector", "TRACE-SELECTOR-02", "selector");
    let canonical_text = fs::canonicalize(&session_root)
        .expect("ruta canónica")
        .to_string_lossy()
        .into_owned();

    let cancelled = logic::choose_and_register_with(
        &manager,
        project_id,
        ReferenceKind::ValidatedSessionPackage,
        0,
        |_owner, kind| {
            assert_eq!(kind, ReferenceKind::ValidatedSessionPackage);
            Ok(None)
        },
    )
    .expect("cancelar no es error");
    assert!(cancelled.is_none());
    assert_eq!(
        logic::list_references(&manager, ReferenceSearch::for_project(project_id),)
            .expect("listar")
            .total_items,
        0
    );

    let picker_error = logic::choose_and_register_with(
        &manager,
        project_id,
        ReferenceKind::ExportedIncidentPackage,
        0,
        |_owner, kind| {
            assert_eq!(kind, ReferenceKind::ExportedIncidentPackage);
            Err(super::CatalogErrorDto::new(
                "native_picker_failed",
                "No se pudo mostrar el selector de paquetes nativo. Vuelve a intentarlo.",
            ))
        },
    )
    .expect_err("error estático del selector");
    assert_eq!(picker_error.code, "native_picker_failed");
    assert!(!picker_error.message.contains(&canonical_text));

    let selected_path = canonical_text.clone();
    let registered: Option<Registration> = logic::choose_and_register_with(
        &manager,
        project_id,
        ReferenceKind::ValidatedSessionPackage,
        0,
        move |_owner, _kind| Ok(Some(selected_path)),
    )
    .expect("registrar selección");
    let registration = registered.expect("selección registrada");
    assert!(!registration.deduplicated);
    let serialized = serde_json::to_string(&registration).expect("serializar registro");
    assert!(!serialized.contains(&canonical_text));
    assert!(!serialized.contains("private_root"));
    assert!(!serialized.contains("sesion-selector"));

    logic::archive_project(&manager, project_id).expect("archivar");
    let called = AtomicBool::new(false);
    let error = logic::choose_and_register_with(
        &manager,
        project_id,
        ReferenceKind::ValidatedSessionPackage,
        0,
        |_owner, _kind| {
            called.store(true, Ordering::SeqCst);
            Ok(None)
        },
    )
    .expect_err("archivado bloquea el registro");
    assert_eq!(error.code, "project_archived");
    assert!(
        !called.load(Ordering::SeqCst),
        "no debe abrirse el selector para un proyecto archivado"
    );
}

#[test]
fn manager_is_send_sync_and_registration_dto_is_pathless() {
    fn assert_send_sync<T: Send + Sync>() {}
    assert_send_sync::<CatalogManager>();

    let value = serde_json::to_value(CatalogReference {
        id: 1,
        project_id: 1,
        kind: ReferenceKind::ValidatedSessionPackage,
        contract_version: PackageContract::V0_3,
        session_id: "TRACE-DTO".to_owned(),
        source_session_sha256: "a".repeat(64),
        package_sha256: "b".repeat(64),
        manifest_sha256: None,
        captured_at: None,
        screenshot_count: 1,
        event_count: Some(2),
        log_entry_count: 0,
        has_filtered_logs: false,
        state: ReferenceState::Verified,
        state_reason: None,
        registered_at: "2026-12-24T10:15:30Z".to_owned(),
        checked_at: None,
    })
    .expect("serializar DTO");
    assert!(!value.to_string().contains("root"));
    assert!(!value.to_string().contains("path"));
}
