use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use trace_evidence::interaction::{
    export_interaction_json, AfterCaptureInfo, AfterCaptureStatus, ClickEvent, ClickHit,
    InteractionContractVersion, InteractionEventKind, InteractionPolicy, InteractionSession,
    InteractionTimelineEvent, PointerButton,
};
use trace_evidence::{
    CapturePolicy, Identifier, MarkerEvent, MarkerKind, RelativePngPath, Screenshot,
    ScreenshotEvent, Sha256Digest, TargetApplication, Timestamp, WindowsEnvironment,
};
use trace_incident::{
    export_incident_package, IncidentError, IncidentExportRequest, IncidentSource,
    FILTERED_LOGS_FILE, LOG_REFERENCES_FILE,
};

static TEMP_COUNTER: AtomicU64 = AtomicU64::new(0);
const SESSION_ID: &str = "TRACE-LOGS-02";

struct TempDir {
    path: PathBuf,
}

impl TempDir {
    fn new(label: &str) -> Self {
        let sequence = TEMP_COUNTER.fetch_add(1, Ordering::Relaxed);
        let path = std::env::temp_dir().join(format!(
            "trace-incident-logs-test-{}-{}-{}",
            std::process::id(),
            sequence,
            label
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
    let mut out = String::new();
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
) -> Screenshot {
    Screenshot {
        id: id(screenshot_id),
        path: RelativePngPath::new(path).expect("ruta PNG sintética"),
        caption: Some(format!("Captura sintética {screenshot_id}")),
        width: Some(width),
        height: Some(height),
        sha256: Some(Sha256Digest::new(digest).expect("SHA sintético")),
    }
}

fn make_session() -> InteractionSession {
    let png_a = make_png(4, 3, [10, 20, 30]);
    let png_b = make_png(4, 3, [40, 50, 60]);
    InteractionSession {
        contract_version: InteractionContractVersion::V0_2,
        session_id: id(SESSION_ID),
        title: "Sesión sintética de logs".to_owned(),
        captured_at: Timestamp::new("2026-12-24T10:15:30.000Z").expect("timestamp"),
        environment: WindowsEnvironment {
            os_version: "Windows 11 Pro 23H2".to_owned(),
            os_build: Some("22631.0000".to_owned()),
            locale: Some("es-ES".to_owned()),
            display_scale_percent: Some(100),
        },
        application: TargetApplication {
            name: "App sintética".to_owned(),
            version: Some("1.0.0-sintetica".to_owned()),
            executable: Some("app-sintetica.exe".to_owned()),
        },
        capture_policy: CapturePolicy::default(),
        interaction_policy: InteractionPolicy::default(),
        screenshots: vec![
            screenshot("shot-a", "screenshots/01-a.png", 4, 3, &sha256_hex(&png_a)),
            screenshot("shot-b", "screenshots/02-b.png", 4, 3, &sha256_hex(&png_b)),
        ],
        events: vec![
            InteractionTimelineEvent {
                at_ms: 0,
                event: InteractionEventKind::Marker(MarkerEvent {
                    kind: MarkerKind::Start,
                    label: "Inicio sintético".to_owned(),
                }),
            },
            InteractionTimelineEvent {
                at_ms: 0,
                event: InteractionEventKind::Screenshot(ScreenshotEvent {
                    screenshot_id: id("shot-a"),
                }),
            },
            InteractionTimelineEvent {
                at_ms: 1_000,
                event: InteractionEventKind::Click(ClickEvent {
                    button: PointerButton::Left,
                    x: 2,
                    y: 1,
                    target_width: 4,
                    target_height: 3,
                    hit: ClickHit::Target,
                    before_screenshot_id: Some(id("shot-a")),
                    after_capture: AfterCaptureInfo {
                        status: AfterCaptureStatus::Linked,
                        screenshot_id: Some(id("shot-b")),
                        captured_at_ms: Some(1_500),
                    },
                }),
            },
            InteractionTimelineEvent {
                at_ms: 1_500,
                event: InteractionEventKind::Screenshot(ScreenshotEvent {
                    screenshot_id: id("shot-b"),
                }),
            },
            InteractionTimelineEvent {
                at_ms: 2_500,
                event: InteractionEventKind::Marker(MarkerEvent {
                    kind: MarkerKind::End,
                    label: "Fin sintético".to_owned(),
                }),
            },
        ],
    }
}

/// Escribe un bundle v0.2 sintético y devuelve el SHA-256 exacto de session.json.
fn setup_bundle(root: &Path) -> String {
    fs::create_dir_all(root).expect("crear origen");
    let session = make_session();
    session.validate().expect("sesión sintética válida");
    let session_json = export_interaction_json(&session).expect("JSON v0.2");
    fs::write(root.join("session.json"), &session_json).expect("escribir session.json");
    let png_a = make_png(4, 3, [10, 20, 30]);
    let png_b = make_png(4, 3, [40, 50, 60]);
    for (relative, bytes) in [
        ("screenshots/01-a.png", png_a),
        ("screenshots/02-b.png", png_b),
    ] {
        let target = root.join(relative);
        fs::create_dir_all(target.parent().expect("carpeta PNG")).expect("crear carpeta PNG");
        fs::write(target, bytes).expect("escribir PNG sintético");
    }
    sha256_hex(session_json.as_bytes())
}

fn policy_json(
    proximity_window_ms: Option<u64>,
    max_entries: usize,
    max_message_chars: usize,
) -> Value {
    let mut policy = json!({
        "filters": { "minimum_level": "info" },
        "limits": {
            "max_bytes_per_file": 2 * 1024 * 1024,
            "max_total_bytes": 8 * 1024 * 1024,
            "max_line_bytes": 16 * 1024,
            "max_entries": max_entries,
            "max_sources": 16,
            "max_message_chars": max_message_chars
        }
    });
    if let Some(window_ms) = proximity_window_ms {
        policy["proximity_window_ms"] = json!(window_ms);
    }
    policy
}

fn default_policy() -> Value {
    policy_json(Some(500), 2_000, 2_000)
}

fn correlation(
    at_ms: u64,
    kind: &str,
    label: Option<&str>,
    delta_ms: Option<i64>,
    match_kind: Option<&str>,
    tie: bool,
) -> Value {
    let mut map = serde_json::Map::new();
    map.insert("at_ms".to_owned(), json!(at_ms));
    map.insert("kind".to_owned(), json!(kind));
    if let Some(label) = label {
        map.insert("label".to_owned(), json!(label));
    }
    if let Some(delta_ms) = delta_ms {
        map.insert("delta_ms".to_owned(), json!(delta_ms));
    }
    if let Some(match_kind) = match_kind {
        map.insert("match_kind".to_owned(), json!(match_kind));
    }
    if tie {
        map.insert("tie".to_owned(), json!(true));
    }
    Value::Object(map)
}

#[allow(clippy::too_many_arguments)]
fn log_entry(
    entry_id: &str,
    at_ms: u64,
    timestamp_utc: &str,
    level: &str,
    original_level: &str,
    source_id: &str,
    message: &str,
    message_truncated: bool,
    correlations: Vec<Value>,
    correlations_truncated: bool,
) -> Value {
    json!({
        "entry_id": entry_id,
        "at_ms": at_ms,
        "timestamp_utc": timestamp_utc,
        "timestamp_offset_minutes": 0,
        "level": level,
        "original_level": original_level,
        "source_id": source_id,
        "message": message,
        "anonymized": false,
        "message_truncated": message_truncated,
        "correlated_evidence": correlations,
        "correlated_evidence_truncated": correlations_truncated
    })
}

fn write_logs_file(
    root: &Path,
    session_sha256: &str,
    version: &str,
    session_id: &str,
    policy: Value,
    entries: Vec<Value>,
) {
    let file = json!({
        "log_selection_version": version,
        "session_id": session_id,
        "session_sha256": session_sha256,
        "policy": policy,
        "entries": entries
    });
    let mut bytes = serde_json::to_vec_pretty(&file).expect("serializar logs.json");
    bytes.push(b'\n');
    fs::write(root.join("logs.json"), bytes).expect("escribir logs.json sintético");
}

fn base_entries() -> Vec<Value> {
    vec![
        log_entry(
            "entry-10-aaaaaaaaaaaaaaaa",
            0,
            "2026-12-24T10:15:30.000Z",
            "info",
            "INFO",
            "source-01",
            "Inicio sintético permitido",
            false,
            vec![correlation(
                0,
                "marker",
                Some("Inicio sintético"),
                Some(0),
                Some("exact"),
                false,
            )],
            false,
        ),
        log_entry(
            "entry-11-bbbbbbbbbbbbbbbb",
            1_250,
            "2026-12-24T10:15:31.250Z",
            "error",
            "ERROR",
            "source-02",
            "ENTRADA_NO_SELECCIONADA_SENTINEL",
            false,
            vec![],
            false,
        ),
        log_entry(
            "entry-12-cccccccccccccccc",
            1_250,
            "2026-12-24T10:15:31.250Z",
            "warning",
            "WARN",
            "source-01",
            "Clic cercano seleccionado",
            true,
            vec![correlation(
                1_000,
                "action",
                Some("Etiqueta sintética"),
                Some(250),
                Some("proximity"),
                true,
            )],
            true,
        ),
    ]
}

fn read_tree(root: &Path) -> BTreeMap<String, Vec<u8>> {
    fn visit(root: &Path, current: &Path, out: &mut Vec<String>) {
        for entry in fs::read_dir(current).expect("leer directorio sintético") {
            let entry = entry.expect("entrada sintética");
            let path = entry.path();
            if path.is_dir() {
                visit(root, &path, out);
            } else {
                let relative = path
                    .strip_prefix(root)
                    .expect("ruta relativa")
                    .components()
                    .map(|component| component.as_os_str().to_string_lossy().into_owned())
                    .collect::<Vec<_>>()
                    .join("/");
                out.push(relative);
            }
        }
    }
    let mut out = Vec::new();
    visit(root, root, &mut out);
    out.sort();
    out.into_iter()
        .map(|relative| {
            let bytes = fs::read(root.join(relative.split('/').collect::<PathBuf>()))
                .expect("leer archivo del paquete");
            (relative, bytes)
        })
        .collect()
}

fn read_text(path: &Path) -> String {
    fs::read_to_string(path).expect("leer texto UTF-8 del paquete")
}

fn crc32_test(data: &[u8]) -> u32 {
    let mut crc = 0xFFFF_FFFFu32;
    for &byte in data {
        crc ^= u32::from(byte);
        for _ in 0..8 {
            if crc & 1 != 0 {
                crc = (crc >> 1) ^ 0xEDB8_8320;
            } else {
                crc >>= 1;
            }
        }
    }
    !crc
}

fn parse_zip(bytes: &[u8]) -> BTreeMap<String, Vec<u8>> {
    let mut entries = BTreeMap::new();
    let mut offset = 0usize;
    loop {
        let signature = u32::from_le_bytes(
            bytes[offset..offset + 4]
                .try_into()
                .expect("firma ZIP local"),
        );
        if signature != 0x0403_4b50 {
            break;
        }
        let method = u16::from_le_bytes(
            bytes[offset + 8..offset + 10]
                .try_into()
                .expect("método ZIP"),
        );
        assert_eq!(method, 0, "el ZIP debe usar STORE");
        let crc = u32::from_le_bytes(bytes[offset + 14..offset + 18].try_into().expect("CRC ZIP"));
        let compressed = u32::from_le_bytes(
            bytes[offset + 18..offset + 22]
                .try_into()
                .expect("tamaño comprimido ZIP"),
        );
        let uncompressed = u32::from_le_bytes(
            bytes[offset + 22..offset + 26]
                .try_into()
                .expect("tamaño sin comprimir ZIP"),
        );
        assert_eq!(compressed, uncompressed);
        let name_len = u16::from_le_bytes(
            bytes[offset + 26..offset + 28]
                .try_into()
                .expect("longitud nombre ZIP"),
        ) as usize;
        let extra_len = u16::from_le_bytes(
            bytes[offset + 28..offset + 30]
                .try_into()
                .expect("longitud extra ZIP"),
        ) as usize;
        let name_start = offset + 30;
        let data_start = name_start + name_len + extra_len;
        let data_end = data_start + compressed as usize;
        let name = std::str::from_utf8(&bytes[name_start..name_start + name_len])
            .expect("nombre UTF-8 en ZIP")
            .to_owned();
        let data = bytes[data_start..data_end].to_vec();
        assert_eq!(crc32_test(&data), crc, "CRC32 válido para {name}");
        assert!(
            entries.insert(name, data).is_none(),
            "entrada ZIP duplicada"
        );
        offset = data_end;
    }
    let central_signature = u32::from_le_bytes(
        bytes[offset..offset + 4]
            .try_into()
            .expect("firma directorio central"),
    );
    assert_eq!(central_signature, 0x0201_4b50);
    while u32::from_le_bytes(
        bytes[offset..offset + 4]
            .try_into()
            .expect("firma directorio central"),
    ) == 0x0201_4b50
    {
        let name_len = u16::from_le_bytes(
            bytes[offset + 28..offset + 30]
                .try_into()
                .expect("nombre central ZIP"),
        ) as usize;
        let extra_len = u16::from_le_bytes(
            bytes[offset + 30..offset + 32]
                .try_into()
                .expect("extra central ZIP"),
        ) as usize;
        let comment_len = u16::from_le_bytes(
            bytes[offset + 32..offset + 34]
                .try_into()
                .expect("comentario central ZIP"),
        ) as usize;
        offset += 46 + name_len + extra_len + comment_len;
    }
    let eocd = u32::from_le_bytes(bytes[offset..offset + 4].try_into().expect("firma EOCD"));
    assert_eq!(eocd, 0x0605_4b50);
    assert_eq!(
        u16::from_le_bytes(
            bytes[offset + 10..offset + 12]
                .try_into()
                .expect("entradas EOCD")
        ) as usize,
        entries.len()
    );
    entries
}

fn assert_no_forbidden(files: &BTreeMap<String, Vec<u8>>, forbidden: &[&str]) {
    for (path, bytes) in files {
        if path.ends_with(".png") {
            continue;
        }
        let text = std::str::from_utf8(bytes).expect("texto UTF-8 en paquete");
        for needle in forbidden {
            assert!(
                !text.contains(needle),
                "el texto sintético prohibido {needle} apareció en {path}"
            );
        }
    }
}

fn new_output(temp: &TempDir, name: &str) -> PathBuf {
    let out = temp.path().join(name);
    fs::create_dir_all(&out).expect("crear salida sintética");
    out
}

#[test]
fn exports_only_explicitly_selected_saved_log_entries_in_deterministic_package() {
    let temp = TempDir::new("selected-logs");
    let source_root = temp.path().join("origen");
    fs::create_dir_all(&source_root).unwrap();
    let session_sha = setup_bundle(&source_root);
    // Un log fuente ajeno no debe leerse ni copiarse.
    fs::write(
        source_root.join("app.log"),
        "LINEA_ORIGINAL_NO_DEBE_EXPORTARSE\n",
    )
    .unwrap();
    write_logs_file(
        &source_root,
        &session_sha,
        "1",
        SESSION_ID,
        default_policy(),
        base_entries(),
    );
    let logs_before = fs::read(source_root.join("logs.json")).unwrap();
    let session_before = fs::read(source_root.join("session.json")).unwrap();

    let source = IncidentSource::open(&source_root).expect("abrir bundle sintético");
    let request = IncidentExportRequest::new()
        .with_log_entry("entry-12-cccccccccccccccc")
        .with_log_entry("entry-10-aaaaaaaaaaaaaaaa");
    let out_a = new_output(&temp, "salida-a");
    let export_a = export_incident_package(&source, &request, &out_a).expect("exportar logs");

    assert_eq!(export_a.selected_log_entries.len(), 2);
    assert_eq!(
        export_a.selected_log_entries[0].entry_id,
        "entry-10-aaaaaaaaaaaaaaaa"
    );
    assert_eq!(
        export_a.selected_log_entries[1].entry_id,
        "entry-12-cccccccccccccccc"
    );
    assert_eq!(export_a.selected_log_entries[1].level, "warning");
    assert_eq!(export_a.selected_log_entries[1].source_id, "source-01");
    assert_eq!(
        export_a.selected_log_entries[1].correlated_evidence_count,
        1
    );

    let files = read_tree(&export_a.package_dir);
    assert_eq!(
        files.keys().map(String::as_str).collect::<Vec<_>>(),
        vec![
            "AGENT_INSTRUCTIONS.md",
            "BUG_REPORT.md",
            "LOG_REFERENCES.md",
            "REPRODUCTION.md",
            "filtered-logs.json",
            "manifest.json",
            "steps.json"
        ]
    );

    let filtered_text = std::str::from_utf8(&files[FILTERED_LOGS_FILE]).unwrap();
    let filtered: Value = serde_json::from_str(filtered_text).expect("JSON filtrado válido");
    assert_eq!(filtered["schema"], "trace-incident-logs");
    assert_eq!(filtered["schema_version"], "1");
    assert_eq!(filtered["session_id"], SESSION_ID);
    assert_eq!(filtered["contract_version"], "0.2");
    assert_eq!(filtered["source_session_sha256"], session_sha);
    assert_eq!(filtered["selection"]["mode"], "explicit_saved_entries");
    assert_eq!(filtered["selection"]["selected_count"], 2);
    assert_eq!(filtered["selection"]["imported_from_saved_logs_only"], true);
    assert_eq!(filtered["selection"]["original_log_files_read"], false);
    assert_eq!(
        filtered["trust"]["correlation_policy"],
        "timestamp_reference_not_causality"
    );
    assert_eq!(filtered["policy"]["proximity_window_ms"], 500);
    let entries = filtered["entries"].as_array().expect("entradas filtradas");
    assert_eq!(entries.len(), 2);
    assert_eq!(entries[0]["entry_id"], "entry-10-aaaaaaaaaaaaaaaa");
    assert_eq!(entries[1]["entry_id"], "entry-12-cccccccccccccccc");
    assert_eq!(
        entries[1]["correlated_evidence"][0]["match_kind"],
        "proximity"
    );
    assert_eq!(entries[1]["correlated_evidence"][0]["delta_ms"], 250);
    assert_eq!(entries[1]["correlated_evidence"][0]["tie"], true);
    assert_eq!(entries[1]["correlated_evidence_truncated"], true);
    assert!(!filtered_text.contains("entrada-11"));
    assert!(!filtered_text.contains("ENTRADA_NO_SELECCIONADA_SENTINEL"));
    let codes: Vec<&str> = filtered["uncertainty"]
        .as_array()
        .unwrap()
        .iter()
        .map(|item| item["code"].as_str().unwrap())
        .collect();
    for code in [
        "logs_not_reanalyzed_from_originals",
        "log_correlation_not_causality",
        "log_anonymization_heuristic",
        "log_message_truncated",
        "log_correlation_tie",
        "log_correlation_truncated",
    ] {
        assert!(codes.contains(&code), "falta incertidumbre {code}");
    }
    assert!(filtered["uncertainty"]
        .as_array()
        .unwrap()
        .iter()
        .any(|item| item["code"] == "log_correlation_tie"
            && item["entry_id"] == "entry-12-cccccccccccccccc"));

    let references = read_text(&export_a.package_dir.join(LOG_REFERENCES_FILE));
    assert!(references.contains("entry-10-aaaaaaaaaaaaaaaa"));
    assert!(references.contains("entry-12-cccccccccccccccc"));
    assert!(!references.contains("entry-11-bbbbbbbbbbbbbbbb"));
    assert!(!references.contains("ENTRADA_NO_SELECCIONADA_SENTINEL"));
    assert!(references.contains("no demuestra ni atribuye causalidad"));
    assert!(references.contains("coincidencia por proximidad"));
    assert!(references.contains("delta `250` ms"));
    assert!(references.contains("empate de candidatos"));
    assert!(references.contains("truncada"));
    assert!(references.contains("log_correlation_tie"));

    let bug_report = read_text(&export_a.package_dir.join("BUG_REPORT.md"));
    assert!(bug_report.contains("## Logs seleccionados"));
    assert!(bug_report.contains("Entradas de log seleccionadas incluidas:** 2"));
    assert!(bug_report.contains("log_correlation_not_causality"));
    assert!(!bug_report.contains("ENTRADA_NO_SELECCIONADA_SENTINEL"));
    let instructions = read_text(&export_a.package_dir.join("AGENT_INSTRUCTIONS.md"));
    assert!(instructions.contains("filtered-logs.json"));
    assert!(instructions.contains("LOG_REFERENCES.md"));
    assert!(instructions.contains("la correlación temporal no atribuye causalidad"));
    assert!(!instructions.contains("no hay logs."));
    let steps: Value =
        serde_json::from_str(&read_text(&export_a.package_dir.join("steps.json"))).unwrap();
    assert!(steps["uncertainty"]
        .as_array()
        .unwrap()
        .iter()
        .any(|item| item["code"] == "log_correlation_not_causality"));

    let manifest: Value =
        serde_json::from_str(&read_text(&export_a.package_dir.join("manifest.json"))).unwrap();
    let manifest_files = manifest["files"].as_array().unwrap();
    assert_eq!(manifest_files.len(), files.len() - 1);
    assert!(manifest_files
        .iter()
        .all(|entry| entry["path"] != "manifest.json"));
    for entry in manifest_files {
        let path = entry["path"].as_str().unwrap();
        let bytes = files.get(path).expect("archivo en manifiesto");
        assert_eq!(entry["bytes"].as_u64(), Some(bytes.len() as u64));
        assert_eq!(entry["sha256"].as_str(), Some(sha256_hex(bytes).as_str()));
        if path.ends_with(".json") {
            assert_eq!(entry["media_type"], "application/json");
        } else {
            assert_eq!(entry["media_type"], "text/markdown; charset=utf-8");
        }
    }

    let zip_bytes = fs::read(&export_a.zip_path).unwrap();
    assert_eq!(export_a.zip_sha256, sha256_hex(&zip_bytes));
    let zip_entries = parse_zip(&zip_bytes);
    assert_eq!(zip_entries, files);
    assert!(!zip_entries.contains_key("app.log"));
    let forbidden = [
        source_root.to_string_lossy().into_owned(),
        out_a.to_string_lossy().into_owned(),
        "LINEA_ORIGINAL_NO_DEBE_EXPORTARSE".to_owned(),
        "ENTRADA_NO_SELECCIONADA_SENTINEL".to_owned(),
        "app.log".to_owned(),
    ];
    let forbidden_refs: Vec<&str> = forbidden.iter().map(String::as_str).collect();
    assert_no_forbidden(&zip_entries, &forbidden_refs);

    let out_b = new_output(&temp, "salida-b");
    let export_b = export_incident_package(&source, &request, &out_b).expect("reexportar logs");
    assert_eq!(export_a.zip_sha256, export_b.zip_sha256);
    assert_eq!(
        fs::read(&export_a.zip_path).unwrap(),
        fs::read(&export_b.zip_path).unwrap()
    );
    assert_eq!(
        read_tree(&export_a.package_dir),
        read_tree(&export_b.package_dir)
    );

    assert_eq!(
        fs::read(source_root.join("logs.json")).unwrap(),
        logs_before
    );
    assert_eq!(
        fs::read(source_root.join("session.json")).unwrap(),
        session_before
    );
}

#[test]
fn no_log_selection_preserves_previous_package_and_ignores_logs_json() {
    let temp = TempDir::new("no-selection");
    let source_root = temp.path().join("origen");
    fs::create_dir_all(&source_root).unwrap();
    let _session_sha = setup_bundle(&source_root);
    fs::write(source_root.join("logs.json"), "{ esto no es json").unwrap();
    fs::write(source_root.join("app.log"), "LOG_AJENO_SENTINEL\n").unwrap();
    let logs_before = fs::read(source_root.join("logs.json")).unwrap();

    let source = IncidentSource::open(&source_root).unwrap();
    let request = IncidentExportRequest::new().with_screenshot(id("shot-a"));
    let output_parent = new_output(&temp, "salida");
    let export = export_incident_package(&source, &request, &output_parent)
        .expect("sin selección de logs no debe leer logs.json");
    assert!(export.selected_log_entries.is_empty());

    let files = read_tree(&export.package_dir);
    assert_eq!(
        files.keys().map(String::as_str).collect::<Vec<_>>(),
        vec![
            "AGENT_INSTRUCTIONS.md",
            "BUG_REPORT.md",
            "REPRODUCTION.md",
            "manifest.json",
            "screenshots/01-a.png",
            "steps.json"
        ]
    );
    assert!(!files.contains_key(FILTERED_LOGS_FILE));
    assert!(!files.contains_key(LOG_REFERENCES_FILE));
    let bug_report = read_text(&export.package_dir.join("BUG_REPORT.md"));
    assert!(!bug_report.contains("## Logs seleccionados"));
    assert!(!bug_report.contains("Entradas de log seleccionadas"));
    let instructions = read_text(&export.package_dir.join("AGENT_INSTRUCTIONS.md"));
    assert!(instructions.contains("no hay logs."));
    assert!(!instructions.contains("filtered-logs.json"));
    let forbidden = [
        "LOG_AJENO_SENTINEL".to_owned(),
        source_root.to_string_lossy().into_owned(),
    ];
    let refs: Vec<&str> = forbidden.iter().map(String::as_str).collect();
    assert_no_forbidden(&files, &refs);
    assert_eq!(
        fs::read(source_root.join("logs.json")).unwrap(),
        logs_before
    );
}

fn expect_export_error(
    source: &IncidentSource,
    request: &IncidentExportRequest,
    output: &Path,
) -> IncidentError {
    fs::create_dir_all(output).expect("crear salida vacía");
    let error = export_incident_package(source, request, output).expect_err("debe fallar");
    assert!(
        fs::read_dir(output).unwrap().next().is_none(),
        "no debe publicar archivos parciales: {}",
        error.code()
    );
    error
}

#[test]
fn rejects_invalid_logs_selection_session_hash_limits_and_paths_without_partial_output() {
    let temp = TempDir::new("invalid-logs");
    let source_root = temp.path().join("origen");
    fs::create_dir_all(&source_root).unwrap();
    let session_sha = setup_bundle(&source_root);
    let source = IncidentSource::open(&source_root).unwrap();
    let selected = IncidentExportRequest::new().with_log_entry("entry-10-aaaaaaaaaaaaaaaa");

    // Limpieza entre escenarios.
    let reset_logs = || {
        write_logs_file(
            &source_root,
            &session_sha,
            "1",
            SESSION_ID,
            default_policy(),
            base_entries(),
        );
    };
    reset_logs();

    // IDs de selección.
    let err = expect_export_error(
        &source,
        &IncidentExportRequest::new()
            .with_log_entry("entry-10-aaaaaaaaaaaaaaaa")
            .with_log_entry("entry-10-aaaaaaaaaaaaaaaa"),
        &temp.path().join("dup"),
    );
    assert_eq!(err.code(), "duplicate_selected_log_entry");

    let err = expect_export_error(
        &source,
        &IncidentExportRequest::new().with_log_entry("../session.json"),
        &temp.path().join("bad-id"),
    );
    assert_eq!(err.code(), "invalid_selected_log_entry");

    let err = expect_export_error(
        &source,
        &IncidentExportRequest::new().with_log_entry("entry-99-zzzzzzzzzzzzzzzz"),
        &temp.path().join("unknown"),
    );
    assert_eq!(err.code(), "unknown_selected_log_entry");

    let too_many: Vec<String> = (0..=10_000).map(|i| format!("entry-{i}")).collect();
    let err = expect_export_error(
        &source,
        &IncidentExportRequest::new().with_log_entries(too_many),
        &temp.path().join("too-many"),
    );
    assert_eq!(err.code(), "too_many_selected_log_entries");

    // Ausencia y rutas no regulares.
    fs::remove_file(source_root.join("logs.json")).unwrap();
    let err = expect_export_error(&source, &selected, &temp.path().join("missing"));
    assert_eq!(err.code(), "source_file_missing");

    fs::create_dir(source_root.join("logs.json")).unwrap();
    let err = expect_export_error(&source, &selected, &temp.path().join("dir"));
    assert_eq!(err.code(), "source_file_not_regular");
    fs::remove_dir(source_root.join("logs.json")).unwrap();

    // JSON, versión y vínculo de sesión/hash.
    fs::write(source_root.join("logs.json"), "{ roto").unwrap();
    let err = expect_export_error(&source, &selected, &temp.path().join("json"));
    assert_eq!(err.code(), "invalid_saved_logs_json");

    write_logs_file(
        &source_root,
        &session_sha,
        "2",
        SESSION_ID,
        default_policy(),
        base_entries(),
    );
    let err = expect_export_error(&source, &selected, &temp.path().join("version"));
    assert_eq!(err.code(), "unsupported_saved_logs_version");

    write_logs_file(
        &source_root,
        &session_sha,
        "1",
        "TRACE-OTRA",
        default_policy(),
        base_entries(),
    );
    let err = expect_export_error(&source, &selected, &temp.path().join("session"));
    assert_eq!(err.code(), "saved_logs_session_mismatch");

    write_logs_file(
        &source_root,
        &"0".repeat(64),
        "1",
        SESSION_ID,
        default_policy(),
        base_entries(),
    );
    let err = expect_export_error(&source, &selected, &temp.path().join("hash"));
    assert_eq!(err.code(), "saved_logs_session_digest_mismatch");

    // Campo desconocido en raíz.
    reset_logs();
    let mut value: Value =
        serde_json::from_slice(&fs::read(source_root.join("logs.json")).unwrap()).unwrap();
    value["campo_extra"] = json!(true);
    fs::write(
        source_root.join("logs.json"),
        serde_json::to_vec(&value).unwrap(),
    )
    .unwrap();
    let err = expect_export_error(&source, &selected, &temp.path().join("extra"));
    assert_eq!(err.code(), "invalid_saved_logs_json");

    // Límites de política.
    write_logs_file(
        &source_root,
        &session_sha,
        "1",
        SESSION_ID,
        policy_json(Some(500), 2_000, 0),
        base_entries(),
    );
    let err = expect_export_error(&source, &selected, &temp.path().join("limits"));
    assert_eq!(err.code(), "invalid_saved_logs");

    write_logs_file(
        &source_root,
        &session_sha,
        "1",
        SESSION_ID,
        policy_json(Some(2_001), 2_000, 2_000),
        base_entries(),
    );
    let err = expect_export_error(&source, &selected, &temp.path().join("proximity"));
    assert_eq!(err.code(), "invalid_saved_logs");

    write_logs_file(
        &source_root,
        &session_sha,
        "1",
        SESSION_ID,
        policy_json(None, 1, 2_000),
        base_entries(),
    );
    let err = expect_export_error(&source, &selected, &temp.path().join("max-entries"));
    assert_eq!(err.code(), "invalid_saved_logs");

    // Entrada con tiempo fuera de sesión, timestamp inválido, source_id inválido o
    // mensaje vacío tras sanear.
    let mut entries = base_entries();
    entries[0]["at_ms"] = json!(2_501);
    write_logs_file(
        &source_root,
        &session_sha,
        "1",
        SESSION_ID,
        default_policy(),
        entries,
    );
    let err = expect_export_error(&source, &selected, &temp.path().join("entry-time"));
    assert_eq!(err.code(), "invalid_saved_logs");

    let mut entries = base_entries();
    entries[0]["timestamp_utc"] = json!("2026-12-24T10:15:30");
    write_logs_file(
        &source_root,
        &session_sha,
        "1",
        SESSION_ID,
        default_policy(),
        entries,
    );
    let err = expect_export_error(&source, &selected, &temp.path().join("timestamp"));
    assert_eq!(err.code(), "invalid_saved_logs");

    let mut entries = base_entries();
    entries[0]["source_id"] = json!("source-00001");
    write_logs_file(
        &source_root,
        &session_sha,
        "1",
        SESSION_ID,
        default_policy(),
        entries,
    );
    let err = expect_export_error(&source, &selected, &temp.path().join("source"));
    assert_eq!(err.code(), "invalid_saved_logs");

    let mut entries = base_entries();
    entries[0]["message"] = json!("   \u{200b}  ");
    write_logs_file(
        &source_root,
        &session_sha,
        "1",
        SESSION_ID,
        default_policy(),
        entries,
    );
    let err = expect_export_error(&source, &selected, &temp.path().join("empty-message"));
    assert_eq!(err.code(), "invalid_saved_logs");

    let mut entries = base_entries();
    entries[1]["entry_id"] = json!("../session.json");
    write_logs_file(
        &source_root,
        &session_sha,
        "1",
        SESSION_ID,
        default_policy(),
        entries,
    );
    let err = expect_export_error(&source, &selected, &temp.path().join("stored-id"));
    assert_eq!(err.code(), "invalid_saved_logs");

    // Ningún error debe incluir rutas locales.
    let text = err.to_string();
    assert!(!text.contains(&temp.path().to_string_lossy().to_string()));
}

#[test]
fn resanitizes_saved_messages_and_labels_without_private_paths_or_original_lines() {
    let temp = TempDir::new("privacy");
    let source_root = temp.path().join("origen");
    fs::create_dir_all(&source_root).unwrap();
    let session_sha = setup_bundle(&source_root);
    let raw_secret = "SINTETICO_NO_EXPORTAR";
    let raw_path = r"C:\Users\PersonaFicticia\AppData\privado.log";
    let entries = vec![
        log_entry(
            "entry-10-aaaaaaaaaaaaaaaa",
            0,
            "2026-12-24T10:15:30.000Z",
            "error",
            "ERROR",
            "source-01",
            &format!(
                "Inicio password={raw_secret} ruta={raw_path} https://ejemplo.test/x usuario.ficticio@ejemplo.test 192.0.2.10 token ghp_{raw_secret}ABCDEFGHIJKLMNOPQRST"
            ),
            false,
            vec![correlation(
                0,
                "marker",
                Some(&format!(
                    "ruta {raw_path} token=ghp_{raw_secret}ABCDEFGHIJKLMNOPQRST"
                )),
                Some(0),
                Some("exact"),
                false,
            )],
            false,
        ),
        log_entry(
            "entry-11-bbbbbbbbbbbbbbbb",
            1_250,
            "2026-12-24T10:15:31.250Z",
            "info",
            "INFO",
            "source-02",
            &format!("NO_ELEGIDA {raw_secret} {raw_path}"),
            false,
            vec![],
            false,
        ),
    ];
    write_logs_file(
        &source_root,
        &session_sha,
        "1",
        SESSION_ID,
        policy_json(None, 2_000, 200),
        entries,
    );
    fs::write(
        source_root.join("app.log"),
        "LINEA_CRUDA_ORIGINAL_SENTINEL\n",
    )
    .unwrap();
    let logs_before = fs::read(source_root.join("logs.json")).unwrap();

    let source = IncidentSource::open(&source_root).unwrap();
    let request = IncidentExportRequest::new().with_log_entry("entry-10-aaaaaaaaaaaaaaaa");
    let output = new_output(&temp, "salida");
    let export = export_incident_package(&source, &request, &output).expect("exportar saneado");
    let files = read_tree(&export.package_dir);
    let forbidden = [
        raw_secret.to_owned(),
        "PersonaFicticia".to_owned(),
        "privado.log".to_owned(),
        "ejemplo.test".to_owned(),
        "ficticio@ejemplo.test".to_owned(),
        "192.0.2.10".to_owned(),
        "LINEA_CRUDA_ORIGINAL_SENTINEL".to_owned(),
        source_root.to_string_lossy().into_owned(),
    ];
    let refs: Vec<&str> = forbidden.iter().map(String::as_str).collect();
    assert_no_forbidden(&files, &refs);

    let filtered: Value = serde_json::from_slice(&files[FILTERED_LOGS_FILE]).unwrap();
    let entry = &filtered["entries"][0];
    assert_eq!(entry["anonymized"], true);
    let message = entry["message"].as_str().unwrap();
    for marker in ["[REDACTADO]", "[RUTA]", "[URL]", "[EMAIL]", "[IP]"] {
        assert!(
            message.contains(marker),
            "falta marcador {marker}: {message}"
        );
    }
    let label = entry["correlated_evidence"][0]["label"].as_str().unwrap();
    assert!(!label.contains("PersonaFicticia"));
    assert!(label.contains("[REDACTADO]") || label.contains("[RUTA]"));
    assert_ne!(entry["correlated_evidence"][0]["label_truncated"], true);
    assert_eq!(
        export.selected_log_entries[0].entry_id,
        "entry-10-aaaaaaaaaaaaaaaa"
    );
    assert_eq!(
        fs::read(source_root.join("logs.json")).unwrap(),
        logs_before
    );
}

#[test]
fn escapes_markdown_injection_in_log_references_and_marks_correlation_as_non_causal() {
    let temp = TempDir::new("markdown-injection");
    let source_root = temp.path().join("origen");
    fs::create_dir_all(&source_root).unwrap();
    let session_sha = setup_bundle(&source_root);
    let injection = "# Encabezado falso\n[clic](https://malo.test/x) **negrita** <script>alert(1)</script> ```` ``` ```` ![img](x)";
    let label_injection = "[label](https://malo.test/y) <b>x</b> *cursiva*";
    let entries = vec![log_entry(
        "entry-10-aaaaaaaaaaaaaaaa",
        0,
        "2026-12-24T10:15:30.000Z",
        "info",
        "INFO",
        "source-01",
        injection,
        false,
        vec![correlation(
            0,
            "marker",
            Some(label_injection),
            Some(0),
            Some("exact"),
            false,
        )],
        false,
    )];
    write_logs_file(
        &source_root,
        &session_sha,
        "1",
        SESSION_ID,
        default_policy(),
        entries,
    );
    let source = IncidentSource::open(&source_root).unwrap();
    let request = IncidentExportRequest::new().with_log_entry("entry-10-aaaaaaaaaaaaaaaa");
    let output = new_output(&temp, "salida");
    let export = export_incident_package(&source, &request, &output).unwrap();

    let references = read_text(&export.package_dir.join(LOG_REFERENCES_FILE));
    assert!(references.contains("Inicio") || references.contains("Encabezado"));
    assert!(!references.contains("<script>"));
    assert!(!references.contains("<b>"));
    assert!(!references.contains("](https://malo.test"));
    assert!(!references.contains("![img]("));
    assert!(references.contains("\\<script\\>"));
    assert!(references.contains("\\!\\[img\\]"));
    assert!(references.contains("no demuestra ni atribuye causalidad"));

    let filtered_text = read_text(&export.package_dir.join(FILTERED_LOGS_FILE));
    let filtered: Value = serde_json::from_str(&filtered_text).unwrap();
    assert_eq!(
        filtered["trust"]["correlation_policy"],
        "timestamp_reference_not_causality"
    );
    assert_eq!(
        filtered["entries"][0]["correlated_evidence"][0]["match_kind"],
        "exact"
    );
    assert!(filtered["entries"][0]["message"]
        .as_str()
        .unwrap()
        .contains("<script>"));
    assert!(
        filtered_text.contains("untrusted")
            || filtered["trust"]["policy"]
                .as_str()
                .unwrap()
                .contains("no confiables")
    );
}

#[cfg(target_os = "windows")]
#[test]
fn rejects_logs_json_junction_without_touching_outside_target() {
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

    let temp = TempDir::new("junction");
    let source_root = temp.path().join("origen");
    fs::create_dir_all(&source_root).unwrap();
    let _session_sha = setup_bundle(&source_root);
    let outside = temp.path().join("fuera");
    fs::create_dir_all(&outside).unwrap();
    let logs = outside.join("logs.json");
    fs::write(&logs, "{\"no\":\"debe tocarse\"}").unwrap();
    let link = source_root.join("logs.json");
    assert!(make_junction(&link, &outside), "crear junction logs.json");

    let source = IncidentSource::open(&source_root).unwrap();
    let request = IncidentExportRequest::new().with_log_entry("entry-10-aaaaaaaaaaaaaaaa");
    let output = new_output(&temp, "salida");
    let error = expect_export_error(&source, &request, &output);
    assert_eq!(error.code(), "unsafe_source_path");
    remove_junction(&link);
    assert_eq!(
        fs::read_to_string(&logs).unwrap(),
        "{\"no\":\"debe tocarse\"}"
    );
}
