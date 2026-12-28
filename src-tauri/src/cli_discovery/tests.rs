#![cfg(target_os = "windows")]

use std::ffi::OsString;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};

use trace_cli::{
    CandidateKind, CliTool, DiscoveryDiagnostic, DiscoveryRequest, LocationRef, ToolStatus,
    MAX_EXPLICIT_LOCATIONS, MAX_PATH_ENTRIES, MAX_PATH_EXT_ENTRIES,
};

use super::logic::{CliDiscoveryManager, CliIntegrationError, CliLocationPickerMode};

static NEXT_ID: AtomicU64 = AtomicU64::new(0);

const FILE_CONTENT_SENTINEL: &str = "contenido-sintetico-que-trace-cli-no-debe-leer";

struct SyntheticRoot {
    path: PathBuf,
}

impl SyntheticRoot {
    fn new(label: &str) -> Self {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|duration| duration.as_nanos())
            .unwrap_or(0);
        let unique = NEXT_ID.fetch_add(1, Ordering::Relaxed);
        let path = std::env::temp_dir().join(format!(
            "trace-cli-integracion-{label}-{}-{nanos}-{unique}",
            std::process::id()
        ));
        fs::create_dir_all(&path).expect("crear raíz sintética");
        Self { path }
    }

    fn join(&self, relative: &str) -> PathBuf {
        self.path.join(relative)
    }

    fn mkdir(&self, relative: &str) -> PathBuf {
        let path = self.join(relative);
        fs::create_dir_all(&path).expect("crear carpeta sintética");
        path
    }

    fn file(&self, relative: &str) -> PathBuf {
        let path = self.join(relative);
        write_synthetic_file(&path);
        path
    }
}

impl Drop for SyntheticRoot {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.path);
    }
}

fn write_synthetic_file(path: &Path) {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).expect("crear padre sintético");
    }
    fs::write(path, FILE_CONTENT_SENTINEL.as_bytes()).expect("escribir archivo sintético");
}

#[test]
fn detects_from_path_and_explicit_locations_without_serializing_private_paths() {
    let root = SyntheticRoot::new("privada-ubicaciones");
    let path_dir = root.mkdir("path-privado-sentinel");
    let explicit_dir = root.mkdir("explicita-privada-sentinel");
    let explicit_file_dir = root.mkdir("archivo-privado-sentinel");

    write_synthetic_file(&path_dir.join("codex.exe"));
    write_synthetic_file(&path_dir.join("codex.cmd"));
    write_synthetic_file(&path_dir.join("opencode.cmd"));
    write_synthetic_file(&explicit_dir.join("claude.exe"));
    write_synthetic_file(&explicit_dir.join("gemini.ps1"));
    let explicit_file = explicit_file_dir.join("opencode.exe");
    write_synthetic_file(&explicit_file);

    let manager = CliDiscoveryManager::default();
    let added = manager
        .add_explicit_locations(vec![explicit_dir, explicit_file])
        .expect("ubicaciones explícitas dentro del límite");
    assert_eq!(added.count, 2);
    assert_eq!(manager.explicit_location_count(), 2);

    let request = DiscoveryRequest::with_environment(
        Some(OsString::from(path_dir.as_os_str())),
        Some(OsString::from(".EXE;.CMD;.PS1")),
        Vec::new(),
    );
    let report = manager.discover_with(request).expect("detección sintética");
    assert_eq!(manager.explicit_location_count(), 2);
    assert!(manager.has_last_discovery());

    assert_eq!(
        report
            .tools
            .iter()
            .map(|entry| entry.tool)
            .collect::<Vec<_>>(),
        CliTool::ALL
    );

    let codex = report.tool(CliTool::Codex).expect("Codex presente");
    assert_eq!(codex.status, ToolStatus::Detected);
    assert_eq!(codex.selected_candidate_id.as_deref(), Some("codex-01"));
    assert_eq!(codex.candidates.len(), 2);
    assert_eq!(codex.candidates[0].extension, ".exe");
    assert_eq!(codex.candidates[0].kind, CandidateKind::Executable);
    assert_eq!(
        codex.candidates[0].origin,
        LocationRef::PathEntry { index: 0 }
    );
    assert!(codex.candidates[0].selected);
    assert_eq!(codex.candidates[1].extension, ".cmd");
    assert_eq!(codex.candidates[1].kind, CandidateKind::Shim);
    assert!(!codex.candidates[1].selected);

    let opencode = report.tool(CliTool::OpenCode).expect("OpenCode presente");
    assert_eq!(opencode.candidates.len(), 2);
    assert_eq!(
        opencode.candidates[0].origin,
        LocationRef::PathEntry { index: 0 }
    );
    assert_eq!(opencode.candidates[0].kind, CandidateKind::Shim);
    assert_eq!(
        opencode.candidates[1].origin,
        LocationRef::ExplicitLocation { index: 1 }
    );
    assert_eq!(opencode.candidates[1].kind, CandidateKind::Executable);
    assert!(!opencode.candidates[1].selected);

    let claude = report
        .tool(CliTool::ClaudeCode)
        .expect("Claude Code presente");
    assert_eq!(claude.candidates.len(), 1);
    assert_eq!(
        claude.candidates[0].origin,
        LocationRef::ExplicitLocation { index: 0 }
    );
    assert_eq!(claude.candidates[0].kind, CandidateKind::Executable);

    let gemini = report
        .tool(CliTool::GeminiCli)
        .expect("Gemini CLI presente");
    assert_eq!(gemini.candidates.len(), 1);
    assert_eq!(gemini.candidates[0].kind, CandidateKind::Shim);
    assert_eq!(gemini.candidates[0].extension, ".ps1");

    assert_eq!(report.summary.detected_tools, 4);
    assert_eq!(report.summary.not_found_tools, 0);
    assert_eq!(report.summary.candidates, 6);
    assert_eq!(report.summary.duplicate_candidate_references, 0);
    assert_eq!(report.summary.diagnostics, 0);
    assert!(report.diagnostics.is_empty());

    let json = serde_json::to_string(&report).expect("informe serializable");
    assert!(!json.contains("privada-ubicaciones"));
    assert!(!json.contains("path-privado-sentinel"));
    assert!(!json.contains("explicita-privada-sentinel"));
    assert!(!json.contains("archivo-privado-sentinel"));
    assert!(!json.contains(FILE_CONTENT_SENTINEL));
    assert!(!json.contains("\\\\"));
    let deserialized: trace_cli::DiscoveryReport =
        serde_json::from_str(&json).expect("informe deserializable");
    assert_eq!(deserialized, report);
}

#[test]
fn omission_diagnostics_are_static_codes_and_indices_without_private_paths() {
    let root = SyntheticRoot::new("privada-omitidas");
    let missing_path = root.join("missing-path-sentinel");
    let file_in_path = root.file("not-a-directory-sentinel.txt");
    let explicit_missing = root.join("explicit-missing-sentinel");
    let explicit_duplicate = root.mkdir("explicit-duplicate-sentinel");
    let unsupported_name = root.file("explicit-file-name-sentinel.txt");
    let unsupported_extension = root.file("codex.txt");

    let path_env = format!(
        r".\relativa-sentinel;\\servidor-sentinel\recurso;{};{}",
        missing_path.display(),
        file_in_path.display()
    );

    let manager = CliDiscoveryManager::default();
    let added = manager
        .add_explicit_locations(vec![
            PathBuf::from(r".\explicit-rel-sentinel"),
            explicit_missing,
            unsupported_name,
            unsupported_extension,
            explicit_duplicate.clone(),
            explicit_duplicate,
        ])
        .expect("ubicaciones sintéticas admitidas");
    assert_eq!(added.count, 6);

    let request = DiscoveryRequest::with_environment(
        Some(OsString::from(path_env)),
        Some(OsString::from(".EXE;.CMD")),
        Vec::new(),
    );
    let report = manager
        .discover_with(request)
        .expect("detección con omisiones");

    assert_eq!(
        report.diagnostics,
        vec![
            DiscoveryDiagnostic::PathEntryRelative { entry_index: 0 },
            DiscoveryDiagnostic::PathEntryNonLocal { entry_index: 1 },
            DiscoveryDiagnostic::PathEntryNotFound { entry_index: 2 },
            DiscoveryDiagnostic::PathEntryNotDirectory { entry_index: 3 },
            DiscoveryDiagnostic::ExplicitLocationRelative { location_index: 0 },
            DiscoveryDiagnostic::ExplicitLocationNotFound { location_index: 1 },
            DiscoveryDiagnostic::ExplicitFileUnsupportedName { location_index: 2 },
            DiscoveryDiagnostic::ExplicitFileUnsupportedExtension {
                location_index: 3,
                tool: CliTool::Codex,
            },
            DiscoveryDiagnostic::DuplicateLocation {
                source: LocationRef::ExplicitLocation { index: 5 },
                related: LocationRef::ExplicitLocation { index: 4 },
            },
        ]
    );
    assert!(report
        .tools
        .iter()
        .all(|entry| entry.status == ToolStatus::NotFound && entry.candidates.is_empty()));
    assert_eq!(report.summary.detected_tools, 0);
    assert_eq!(report.summary.not_found_tools, 4);
    assert_eq!(report.summary.candidates, 0);
    assert_eq!(report.summary.diagnostics, 9);

    let json = serde_json::to_string(&report).expect("diagnósticos serializables");
    for sentinel in [
        "privada-omitidas",
        "relativa-sentinel",
        "servidor-sentinel",
        "missing-path-sentinel",
        "not-a-directory-sentinel",
        "explicit-missing-sentinel",
        "explicit-duplicate-sentinel",
        "explicit-file-name-sentinel",
        "explicit-rel-sentinel",
    ] {
        assert!(!json.contains(sentinel), "el informe filtró {sentinel}");
    }
    assert!(!json.contains("\\\\"));
    assert!(!json.contains(FILE_CONTENT_SENTINEL));
}

#[test]
fn global_diagnostics_cover_missing_path_and_unsupported_path_extensions() {
    let manager = CliDiscoveryManager::default();
    let request =
        DiscoveryRequest::with_environment(None, Some(OsString::from(".TXT;.DOCX")), Vec::new());
    let report = manager.discover_with(request).expect("diagnóstico global");
    assert_eq!(
        report.diagnostics,
        vec![
            DiscoveryDiagnostic::PathEnvironmentMissing,
            DiscoveryDiagnostic::NoSupportedPathExtensions,
        ]
    );
    assert!(report.effective_extensions.is_empty());
    assert_eq!(report.summary.diagnostics, 2);
}

#[test]
fn limits_fail_with_static_counters_and_preserve_previous_state() {
    let manager = CliDiscoveryManager::default();
    let full: Vec<PathBuf> = (0..MAX_EXPLICIT_LOCATIONS)
        .map(|index| PathBuf::from(format!(r"C:\synthetic-limit-sentinel-{index}")))
        .collect();
    let added = manager
        .add_explicit_locations(full)
        .expect("límite exacto de ubicaciones");
    assert_eq!(added.count, MAX_EXPLICIT_LOCATIONS);

    let error = manager
        .add_explicit_locations(vec![PathBuf::from(r"C:\private-location-limit-sentinel")])
        .expect_err("una ubicación más supera el límite");
    assert_eq!(
        error,
        CliIntegrationError::ExplicitLocationLimitReached {
            supplied: MAX_EXPLICIT_LOCATIONS + 1,
            max: MAX_EXPLICIT_LOCATIONS,
        }
    );
    assert_eq!(manager.explicit_location_count(), MAX_EXPLICIT_LOCATIONS);
    let error_json = serde_json::to_string(&error).expect("error serializable");
    assert_eq!(
        error_json,
        r#"{"code":"explicit_location_limit_reached","supplied":65,"max":64}"#
    );
    assert!(!error_json.contains("private-location-limit-sentinel"));

    let cleared = manager.clear();
    assert_eq!(cleared.count, 0);
    assert_eq!(manager.explicit_location_count(), 0);
    assert!(!manager.has_last_discovery());

    let too_many_path = (0..=MAX_PATH_ENTRIES)
        .map(|index| format!(r"C:\limit-sentinel-{index}"))
        .collect::<Vec<_>>()
        .join(";");
    let error = manager
        .discover_with(DiscoveryRequest::with_environment(
            Some(OsString::from(too_many_path)),
            None,
            Vec::new(),
        ))
        .expect_err("PATH excesivo");
    assert_eq!(
        error,
        CliIntegrationError::TooManyPathEntries {
            supplied: MAX_PATH_ENTRIES + 1,
            max: MAX_PATH_ENTRIES,
        }
    );
    assert!(!serde_json::to_string(&error)
        .expect("error serializable")
        .contains("limit-sentinel"));

    let too_many_ext = std::iter::repeat_n(".EXE", MAX_PATH_EXT_ENTRIES + 1)
        .collect::<Vec<_>>()
        .join(";");
    let error = manager
        .discover_with(DiscoveryRequest::with_environment(
            None,
            Some(OsString::from(too_many_ext)),
            Vec::new(),
        ))
        .expect_err("PATHEXT excesivo");
    assert_eq!(
        error,
        CliIntegrationError::TooManyPathExtEntries {
            supplied: MAX_PATH_EXT_ENTRIES + 1,
            max: MAX_PATH_EXT_ENTRIES,
        }
    );
}

#[test]
fn picker_modes_and_errors_serialize_as_static_contract_values() {
    assert_eq!(
        serde_json::to_value(CliLocationPickerMode::Files).expect("modo archivos"),
        serde_json::json!("files")
    );
    assert_eq!(
        serde_json::to_value(CliLocationPickerMode::Folders).expect("modo carpetas"),
        serde_json::json!("folders")
    );
    assert_eq!(
        serde_json::to_value(CliIntegrationError::NativeLocationPickerUnavailable)
            .expect("error estático"),
        serde_json::json!({ "code": "native_location_picker_unavailable" })
    );
    assert_eq!(
        serde_json::to_value(CliIntegrationError::NativeLocationPickerFailed)
            .expect("error estático"),
        serde_json::json!({ "code": "native_location_picker_failed" })
    );
    assert_eq!(
        serde_json::to_value(CliIntegrationError::DiscoveryTaskFailed).expect("error estático"),
        serde_json::json!({ "code": "discovery_task_failed" })
    );
}
