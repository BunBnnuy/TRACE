use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::mpsc::{self, Receiver, Sender};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::Duration;

use trace_analysis::{FindingKind, ModelResponse, ResponseFinding};
use trace_cli::DiscoveryRequest;
use trace_runner::{
    ApprovedAnalysis, CancellationToken, ClaudeEffort, ClaudeExecutable, ProcessFailureCategory,
    ProcessFailureDiagnostic, RunnerError,
};

use super::logic::{
    claude_availability_with_request, open_package_view, prepare_preview,
    provider_views_with_availability, resolve_claude_executable,
    resolve_claude_executable_with_request, run_analysis_core, save_report,
    validate_confirmed_submission, AnalysisExecution, AnalysisExecutor, AnalysisManager,
    AnalysisPreviewView, AnalysisRunView, ClaudeProcessExecutor, PrepareAnalysisSubmission,
    PublishedReportView, RunAnalysisSubmission, ERROR_BUSY, ERROR_CONTEXT_MISMATCH,
    ERROR_PREVIEW_MISSING, ERROR_PROVIDER_UNAVAILABLE, ERROR_REPORT_MISSING,
    ERROR_SESSION_MISMATCH, PROVIDER_CLAUDE, REASON_CLAUDE_NOT_DETECTED, REASON_CODEX_BLOCKED,
    REASON_NATIVE_NOT_FOUND, REASON_OPENCODE_UNSUPPORTED,
};
use crate::cli_discovery::CliDiscoveryManager;
use crate::incident::logic::{ExportedPackageRef, ExportedPackageSelection, IncidentManager};

#[path = "../../../crates/trace-analysis/tests/common/mod.rs"]
pub(crate) mod common;

const SESSION_ID: &str = "TRACE-SINTETICA-02";

fn make_package() -> (common::TempDir, PathBuf) {
    let temp = common::TempDir::new("analysis-bridge");
    let package_dir = common::base_v02_with_logs_export(
        &temp,
        &["shot-inicial", "shot-despues"],
        &["entry-10-aaaaaaaaaaaaaaaa", "entry-12-cccccccccccccccc"],
        "El botón debía guardar",
        "El botón no guardó",
    );
    (temp, package_dir)
}

fn package_ref(token: &str, package_dir: &Path) -> ExportedPackageRef {
    ExportedPackageRef {
        token: token.to_owned(),
        path: package_dir.to_path_buf(),
        session_id: SESSION_ID.to_owned(),
        bundle_token: "bundle-analysis-test".to_owned(),
        selection: ExportedPackageSelection::default(),
    }
}

fn prepare_submission(screens: &[&str], logs: &[&str]) -> PrepareAnalysisSubmission {
    PrepareAnalysisSubmission {
        session_id: SESSION_ID.to_owned(),
        request: super::logic::AnalysisRequestPayload {
            selected_screenshots: screens.iter().map(|value| (*value).to_owned()).collect(),
            selected_log_entries: logs.iter().map(|value| (*value).to_owned()).collect(),
        },
    }
}

fn run_submission(context_json: &str) -> RunAnalysisSubmission {
    RunAnalysisSubmission {
        session_id: SESSION_ID.to_owned(),
        provider_id: "claude_code".to_owned(),
        request: super::logic::AnalysisRequestPayload {
            selected_screenshots: vec!["shot-inicial".to_owned()],
            selected_log_entries: vec!["entry-10-aaaaaaaaaaaaaaaa".to_owned()],
        },
        context_json: context_json.to_owned(),
        model: None,
        effort: None,
    }
}

fn valid_response(evidence_id: &str) -> ModelResponse {
    ModelResponse {
        summary: "Resumen sintético del análisis".to_owned(),
        findings: vec![ResponseFinding {
            statement: "Hallazgo sintético respaldado por la captura".to_owned(),
            kind: FindingKind::Observation,
            evidence_ids: vec![evidence_id.to_owned()],
        }],
        limitations: vec!["Limitación sintética".to_owned()],
    }
}

fn run_outcome(response: ModelResponse) -> AnalysisExecution {
    AnalysisExecution {
        response,
        provider_id: PROVIDER_CLAUDE,
        model: None,
    }
}

struct ImmediateExecutor {
    response: ModelResponse,
    calls: AtomicUsize,
    seen_model: Mutex<Option<String>>,
    seen_effort: Mutex<Option<ClaudeEffort>>,
}

impl ImmediateExecutor {
    fn new(response: ModelResponse) -> Self {
        Self {
            response,
            calls: AtomicUsize::new(0),
            seen_model: Mutex::new(None),
            seen_effort: Mutex::new(None),
        }
    }
}

impl AnalysisExecutor for ImmediateExecutor {
    fn provider_id(&self) -> &'static str {
        PROVIDER_CLAUDE
    }

    fn execute(
        &self,
        _approved: ApprovedAnalysis,
        model: Option<&str>,
        effort: Option<ClaudeEffort>,
        _cancel: &CancellationToken,
    ) -> Result<AnalysisExecution, RunnerError> {
        self.calls.fetch_add(1, Ordering::SeqCst);
        *self.seen_model.lock().unwrap() = model.map(str::to_owned);
        *self.seen_effort.lock().unwrap() = effort;
        Ok(AnalysisExecution {
            response: self.response.clone(),
            provider_id: PROVIDER_CLAUDE,
            model: model.map(str::to_owned),
        })
    }
}

struct ErrorExecutor {
    error: RunnerError,
}

impl AnalysisExecutor for ErrorExecutor {
    fn provider_id(&self) -> &'static str {
        PROVIDER_CLAUDE
    }

    fn execute(
        &self,
        _approved: ApprovedAnalysis,
        _model: Option<&str>,
        _effort: Option<ClaudeEffort>,
        _cancel: &CancellationToken,
    ) -> Result<AnalysisExecution, RunnerError> {
        Err(self.error.clone())
    }
}

struct BlockingExecutor {
    started: Mutex<Option<Sender<()>>>,
    release: Mutex<Receiver<()>>,
    response: ModelResponse,
}

impl AnalysisExecutor for BlockingExecutor {
    fn provider_id(&self) -> &'static str {
        PROVIDER_CLAUDE
    }

    fn execute(
        &self,
        _approved: ApprovedAnalysis,
        _model: Option<&str>,
        _effort: Option<ClaudeEffort>,
        _cancel: &CancellationToken,
    ) -> Result<AnalysisExecution, RunnerError> {
        if let Some(sender) = self.started.lock().unwrap().take() {
            let _ = sender.send(());
        }
        self.release
            .lock()
            .unwrap()
            .recv_timeout(Duration::from_secs(10))
            .map_err(|_| RunnerError::ProcessWaitFailed)?;
        Ok(run_outcome(self.response.clone()))
    }
}

struct CancelExecutor {
    started: Mutex<Option<Sender<()>>>,
}

impl AnalysisExecutor for CancelExecutor {
    fn provider_id(&self) -> &'static str {
        PROVIDER_CLAUDE
    }

    fn execute(
        &self,
        _approved: ApprovedAnalysis,
        _model: Option<&str>,
        _effort: Option<ClaudeEffort>,
        cancel: &CancellationToken,
    ) -> Result<AnalysisExecution, RunnerError> {
        if let Some(sender) = self.started.lock().unwrap().take() {
            let _ = sender.send(());
        }
        while !cancel.is_cancelled() {
            thread::sleep(Duration::from_millis(5));
        }
        Err(RunnerError::ProcessCancelled)
    }
}

fn tree_snapshot(root: &Path) -> BTreeMap<String, Vec<u8>> {
    fn walk(root: &Path, dir: &Path, out: &mut BTreeMap<String, Vec<u8>>) {
        let mut entries: Vec<_> = fs::read_dir(dir)
            .expect("leer directorio")
            .map(|entry| entry.expect("entrada").path())
            .collect();
        entries.sort();
        for path in entries {
            if path.is_dir() {
                walk(root, &path, out);
            } else {
                let relative = path
                    .strip_prefix(root)
                    .expect("ruta relativa")
                    .to_string_lossy()
                    .replace('\\', "/");
                out.insert(relative, fs::read(&path).expect("leer archivo"));
            }
        }
    }
    let mut out = BTreeMap::new();
    walk(root, root, &mut out);
    out
}

#[test]
fn exported_package_tokens_are_opaque_and_tied_to_bundle() {
    let (_temp, package_dir) = make_package();
    let incident = IncidentManager::default();
    let token_a = incident.register_exported_package(
        &package_dir,
        SESSION_ID,
        "bundle-a",
        ExportedPackageSelection::default(),
    );
    let token_b = incident.register_exported_package(
        &package_dir,
        SESSION_ID,
        "bundle-b",
        ExportedPackageSelection::default(),
    );
    assert_ne!(token_a, token_b);
    assert!(token_a.starts_with("analysis-package-"));
    assert!(!token_a.contains(&package_dir.to_string_lossy().to_string()));

    let resolved = incident.exported_package(&token_a).expect("token propio");
    assert_eq!(resolved.path, package_dir);
    assert_eq!(resolved.session_id, SESSION_ID);
    assert_eq!(resolved.bundle_token, "bundle-a");
    assert_eq!(
        incident.exported_package("token-ajeno").unwrap_err(),
        "invalid_analysis_token"
    );
    assert_eq!(
        incident.exported_package("").unwrap_err(),
        "invalid_analysis_token"
    );

    let removed = incident.invalidate_bundle_exports("bundle-a");
    assert_eq!(removed, vec![token_a.clone()]);
    assert_eq!(
        incident.exported_package(&token_a).unwrap_err(),
        "invalid_analysis_token"
    );
    assert!(incident.exported_package(&token_b).is_ok());
}

#[test]
fn opens_package_catalogs_without_paths_or_image_bytes() {
    let (_temp, package_dir) = make_package();
    let package = package_ref("pkg-catalogs", &package_dir);
    let view = open_package_view(&package).expect("catálogos del paquete");
    assert_eq!(view.session_id, SESSION_ID);
    assert_eq!(view.contract_version, "0.2");
    assert_eq!(view.screenshots.len(), 2);
    assert_eq!(view.log_entries.len(), 2);
    assert_eq!(view.screenshots[0].screenshot_id, "shot-inicial");
    assert!(view.screenshots[0].bytes > 0);
    assert_eq!(view.log_entries[0].entry_id, "entry-10-aaaaaaaaaaaaaaaa");

    let json = serde_json::to_string(&view).expect("serializar catálogos");
    assert!(!json.contains(&package_dir.to_string_lossy().to_string()));
    assert!(!json.contains("C:\\\\"));
    assert!(!json.contains("bytes_base64"));
    assert!(!json.contains("PNG"));
}

#[test]
fn prepares_preview_without_png_bytes_and_rejects_foreign_session() {
    let (_temp, package_dir) = make_package();
    let package = package_ref("pkg-preview", &package_dir);
    let manager = AnalysisManager::default();
    let submission = prepare_submission(&["shot-inicial"], &["entry-10-aaaaaaaaaaaaaaaa"]);
    let preview = prepare_preview(&manager, &package, &submission).expect("vista previa");
    assert!(preview.context.is_object());
    assert!(preview
        .context_json
        .starts_with("{\"schema\":\"trace-analysis-model-input\""));
    assert_eq!(preview.selected_images.len(), 1);
    assert_eq!(preview.selected_images[0].screenshot_id, "shot-inicial");

    let value = serde_json::to_value(&preview).expect("serializar vista previa");
    let image = value["selected_images"][0].as_object().expect("imagen");
    assert!(!image.contains_key("bytes"));
    let mut keys: Vec<&str> = image.keys().map(String::as_str).collect();
    keys.sort();
    assert_eq!(
        keys,
        vec![
            "evidence_id",
            "height",
            "media_type",
            "package_path",
            "screenshot_id",
            "sha256",
            "width"
        ]
    );
    let text = value.to_string();
    assert!(!text.contains("C:\\\\"));
    assert!(!text.contains("iVBORw0KGgo"));
    assert!(!text.contains("BASE64"));

    let foreign = PrepareAnalysisSubmission {
        session_id: "TRACE-OTRA-99".to_owned(),
        request: submission.request.clone(),
    };
    assert_eq!(
        prepare_preview(&manager, &package, &foreign).unwrap_err(),
        ERROR_SESSION_MISMATCH
    );
    assert_eq!(
        prepare_preview(
            &manager,
            &ExportedPackageRef {
                token: "pkg-preview-2".to_owned(),
                path: package_dir.clone(),
                session_id: "TRACE-OTRA-99".to_owned(),
                bundle_token: "bundle-2".to_owned(),
                selection: ExportedPackageSelection::default(),
            },
            &submission
        )
        .unwrap_err(),
        ERROR_SESSION_MISMATCH
    );
}

#[test]
fn altered_context_foreign_token_and_other_selection_are_rejected() {
    let (_temp, package_dir) = make_package();
    let package = package_ref("pkg-confirm", &package_dir);
    let manager = AnalysisManager::default();
    let submission = prepare_submission(&["shot-inicial"], &["entry-10-aaaaaaaaaaaaaaaa"]);
    let preview = prepare_preview(&manager, &package, &submission).expect("vista previa");
    let executor = ImmediateExecutor::new(valid_response("image:shot-inicial"));

    let mut altered = run_submission(&preview.context_json);
    altered.context_json.push(' ');
    assert_eq!(
        run_analysis_core(&manager, &package, &altered, &executor).unwrap_err(),
        ERROR_CONTEXT_MISMATCH
    );
    assert_eq!(executor.calls.load(Ordering::SeqCst), 0);

    let mut other_selection = run_submission(&preview.context_json);
    other_selection.request.selected_log_entries.clear();
    assert_eq!(
        run_analysis_core(&manager, &package, &other_selection, &executor).unwrap_err(),
        ERROR_CONTEXT_MISMATCH
    );
    assert_eq!(executor.calls.load(Ordering::SeqCst), 0);

    let foreign_package = package_ref("pkg-ajeno", &package_dir);
    assert_eq!(
        run_analysis_core(
            &manager,
            &foreign_package,
            &run_submission(&preview.context_json),
            &executor
        )
        .unwrap_err(),
        ERROR_PREVIEW_MISSING
    );
    assert_eq!(
        run_analysis_core(
            &manager,
            &package,
            &RunAnalysisSubmission {
                session_id: "TRACE-OTRA-99".to_owned(),
                ..run_submission(&preview.context_json)
            },
            &executor
        )
        .unwrap_err(),
        ERROR_SESSION_MISMATCH
    );
    assert_eq!(executor.calls.load(Ordering::SeqCst), 0);

    let success = run_analysis_core(
        &manager,
        &package,
        &run_submission(&preview.context_json),
        &executor,
    )
    .expect("ejecución confirmada exacta");
    assert_eq!(success.response.summary, "Resumen sintético del análisis");
    assert_eq!(executor.calls.load(Ordering::SeqCst), 1);
    assert_eq!(*executor.seen_model.lock().unwrap(), None);
    assert_eq!(*executor.seen_effort.lock().unwrap(), None);
}

#[test]
fn success_generates_report_and_explicit_save_writes_beside_package() {
    let (_temp, package_dir) = make_package();
    let package = package_ref("pkg-success", &package_dir);
    let manager = AnalysisManager::default();
    let preview = prepare_preview(
        &manager,
        &package,
        &prepare_submission(&["shot-inicial"], &["entry-10-aaaaaaaaaaaaaaaa"]),
    )
    .expect("vista previa");
    let executor = ImmediateExecutor::new(valid_response("image:shot-inicial"));
    let mut submission = run_submission(&preview.context_json);
    submission.model = Some("sonnet".to_owned());
    submission.effort = Some("high".to_owned());
    let before = tree_snapshot(&package_dir);

    let result = run_analysis_core(&manager, &package, &submission, &executor).expect("análisis");
    assert_eq!(
        *executor.seen_model.lock().unwrap(),
        Some("sonnet".to_owned())
    );
    assert_eq!(
        *executor.seen_effort.lock().unwrap(),
        Some(ClaudeEffort::High)
    );
    assert!(result.report.available);
    assert_eq!(result.report.session_id, SESSION_ID);
    assert_eq!(result.report.markdown_file_name, "AI_ANALYSIS.md");
    assert_eq!(result.report.json_file_name, "ai-analysis.json");
    assert!(result.report.markdown_bytes > 0);
    assert_eq!(tree_snapshot(&package_dir), before, "el paquete no cambia");

    let published = save_report(&manager, &package).expect("guardar informe");
    assert_eq!(
        published.directory_name,
        format!("trace-report-{SESSION_ID}")
    );
    assert_eq!(published.markdown_file_name, "AI_ANALYSIS.md");
    assert_eq!(published.json_file_name, "ai-analysis.json");
    assert!(published.markdown_bytes > 0);
    assert!(published.json_bytes > 0);
    let published_json = serde_json::to_string(&published).expect("serializar publicación");
    assert!(!published_json.contains("C:\\\\"));
    assert!(!published_json.contains(&package_dir.to_string_lossy().to_string()));

    let report_dir = package_dir
        .parent()
        .expect("padre")
        .join(&published.directory_name);
    let markdown = fs::read_to_string(report_dir.join("AI_ANALYSIS.md")).expect("markdown");
    let report_json = fs::read_to_string(report_dir.join("ai-analysis.json")).expect("json");
    assert!(markdown.contains("Resumen sintético del análisis"));
    assert!(markdown.contains("sonnet"));
    assert!(report_json.contains("\"provider_id\": \"claude_code\""));
    assert!(!markdown.contains("C:\\\\"));
    assert!(!report_json.contains("C:\\\\"));
    assert_eq!(
        tree_snapshot(&package_dir),
        before,
        "el paquete original intacto"
    );
    assert!(!package_dir.join("AI_ANALYSIS.md").exists());

    assert_eq!(
        save_report(&manager, &package).unwrap_err(),
        "destination_already_exists"
    );
    assert_eq!(
        save_report(&AnalysisManager::default(), &package).unwrap_err(),
        ERROR_REPORT_MISSING
    );
    assert_eq!(
        save_report(
            &manager,
            &ExportedPackageRef {
                token: package.token.clone(),
                session_id: "TRACE-OTRA-99".to_owned(),
                ..package.clone()
            }
        )
        .unwrap_err(),
        ERROR_REPORT_MISSING
    );
}

#[test]
fn concurrent_execution_is_rejected_and_slot_recovers() {
    let (_temp, package_dir) = make_package();
    let package = package_ref("pkg-busy", &package_dir);
    let manager = AnalysisManager::default();
    let preview = prepare_preview(
        &manager,
        &package,
        &prepare_submission(&["shot-inicial"], &["entry-10-aaaaaaaaaaaaaaaa"]),
    )
    .expect("vista previa");
    let submission = run_submission(&preview.context_json);

    let (started_tx, started_rx) = mpsc::channel();
    let (release_tx, release_rx) = mpsc::channel();
    let blocking = BlockingExecutor {
        started: Mutex::new(Some(started_tx)),
        release: Mutex::new(release_rx),
        response: valid_response("image:shot-inicial"),
    };
    let thread_manager = manager.clone();
    let thread_package = package.clone();
    let thread_submission = submission.clone();
    let handle = thread::spawn(move || {
        run_analysis_core(
            &thread_manager,
            &thread_package,
            &thread_submission,
            &blocking,
        )
    });
    started_rx
        .recv_timeout(Duration::from_secs(10))
        .expect("primer análisis iniciado");

    let second = ImmediateExecutor::new(valid_response("image:shot-inicial"));
    assert_eq!(
        run_analysis_core(&manager, &package, &submission, &second).unwrap_err(),
        ERROR_BUSY
    );
    assert_eq!(second.calls.load(Ordering::SeqCst), 0);

    release_tx.send(()).expect("liberar primer análisis");
    let first = handle
        .join()
        .expect("hilo")
        .expect("primer análisis válido");
    assert_eq!(first.response.summary, "Resumen sintético del análisis");

    let third = ImmediateExecutor::new(valid_response("image:shot-inicial"));
    run_analysis_core(&manager, &package, &submission, &third).expect("slot liberado");
    assert_eq!(third.calls.load(Ordering::SeqCst), 1);
}

#[test]
fn cancellation_cancels_token_and_clears_active_slot() {
    let (_temp, package_dir) = make_package();
    let package = package_ref("pkg-cancel", &package_dir);
    let manager = AnalysisManager::default();
    let preview = prepare_preview(
        &manager,
        &package,
        &prepare_submission(&["shot-inicial"], &["entry-10-aaaaaaaaaaaaaaaa"]),
    )
    .expect("vista previa");
    let submission = run_submission(&preview.context_json);

    let (started_tx, started_rx) = mpsc::channel();
    let cancelling = CancelExecutor {
        started: Mutex::new(Some(started_tx)),
    };
    let thread_manager = manager.clone();
    let thread_package = package.clone();
    let thread_submission = submission.clone();
    let handle = thread::spawn(move || {
        run_analysis_core(
            &thread_manager,
            &thread_package,
            &thread_submission,
            &cancelling,
        )
    });
    started_rx
        .recv_timeout(Duration::from_secs(10))
        .expect("análisis en curso");
    assert!(!manager.cancel_active("otro-token"));
    assert!(manager.cancel_active(&package.token));
    let error = handle.join().expect("hilo").unwrap_err();
    assert_eq!(error, "process_cancelled");
    assert!(!manager.cancel_active(&package.token), "sin trabajo activo");

    let after = ImmediateExecutor::new(valid_response("image:shot-inicial"));
    run_analysis_core(&manager, &package, &submission, &after).expect("reintento tras cancelar");
    assert_eq!(after.calls.load(Ordering::SeqCst), 1);

    let removed = vec![package.token.clone()];
    manager.invalidate_tokens(&removed);
    assert_eq!(
        run_analysis_core(&manager, &package, &submission, &after).unwrap_err(),
        ERROR_PREVIEW_MISSING
    );
    assert_eq!(
        save_report(&manager, &package).unwrap_err(),
        ERROR_REPORT_MISSING
    );
}

#[test]
fn errors_are_static_safe_codes_and_invalid_response_is_not_reported() {
    let (_temp, package_dir) = make_package();
    let package = package_ref("pkg-errors", &package_dir);
    let manager = AnalysisManager::default();
    let preview = prepare_preview(
        &manager,
        &package,
        &prepare_submission(&["shot-inicial"], &["entry-10-aaaaaaaaaaaaaaaa"]),
    )
    .expect("vista previa");
    let base = run_submission(&preview.context_json);

    let executor = ImmediateExecutor::new(valid_response("image:shot-inicial"));
    let mut codex = base.clone();
    codex.provider_id = "codex".to_owned();
    assert_eq!(
        run_analysis_core(&manager, &package, &codex, &executor).unwrap_err(),
        ERROR_PROVIDER_UNAVAILABLE
    );
    let mut opencode = base.clone();
    opencode.provider_id = "opencode".to_owned();
    assert_eq!(
        run_analysis_core(&manager, &package, &opencode, &executor).unwrap_err(),
        ERROR_PROVIDER_UNAVAILABLE
    );
    let mut bad_model = base.clone();
    bad_model.model = Some("modelo con espacios".to_owned());
    assert_eq!(
        run_analysis_core(&manager, &package, &bad_model, &executor).unwrap_err(),
        "invalid_model"
    );
    let mut bad_effort = base.clone();
    bad_effort.effort = Some("ultra".to_owned());
    assert_eq!(
        run_analysis_core(&manager, &package, &bad_effort, &executor).unwrap_err(),
        "invalid_effort"
    );
    assert_eq!(executor.calls.load(Ordering::SeqCst), 0);

    let failing = ErrorExecutor {
        error: RunnerError::RestrictedModeUnavailable,
    };
    assert_eq!(
        run_analysis_core(&manager, &package, &base, &failing).unwrap_err(),
        "restricted_mode_unavailable"
    );
    let failing = ErrorExecutor {
        error: RunnerError::HelpProcessFailed {
            exit_code: Some(23),
        },
    };
    assert_eq!(
        run_analysis_core(&manager, &package, &base, &failing).unwrap_err(),
        "help_process_failed"
    );
    let failing = ErrorExecutor {
        error: RunnerError::ProcessFailed { exit_code: Some(7) },
    };
    assert_eq!(
        run_analysis_core(&manager, &package, &base, &failing).unwrap_err(),
        "process_failed"
    );

    let invented = ImmediateExecutor::new(valid_response("event:step-999999"));
    let error = run_analysis_core(&manager, &package, &base, &invented).unwrap_err();
    assert_eq!(error, "unknown_evidence_id");
    assert!(!error.contains("999999"));
    assert!(!error.contains("Resumen"));
    assert_eq!(
        save_report(&manager, &package).unwrap_err(),
        ERROR_REPORT_MISSING,
        "una respuesta inválida no genera informe"
    );
}

#[test]
fn provider_availability_uses_trace_cli_and_native_header() {
    let temp = common::TempDir::new("analysis-provider");
    let analysis = AnalysisManager::default();
    let cli = CliDiscoveryManager::default();
    let request = DiscoveryRequest::with_environment(None, Some(".EXE;.CMD".into()), Vec::new());

    assert_eq!(
        claude_availability_with_request(&analysis, &cli, request.clone()).unwrap_err(),
        REASON_CLAUDE_NOT_DETECTED
    );

    let shim_dir = temp.path().join("solo-shim");
    fs::create_dir_all(&shim_dir).expect("carpeta shim");
    fs::write(shim_dir.join("claude.cmd"), b"@echo off\r\n").expect("shim sintético");
    analysis.remember_provider_locations(&[shim_dir]);
    assert_eq!(
        claude_availability_with_request(&analysis, &cli, request.clone()).unwrap_err(),
        REASON_NATIVE_NOT_FOUND
    );

    let native_dir = temp.path().join("nativo");
    fs::create_dir_all(&native_dir).expect("carpeta nativa");
    let mut pe = vec![0u8; 128];
    pe[0] = b'M';
    pe[1] = b'Z';
    pe[60..64].copy_from_slice(&64u32.to_le_bytes());
    pe[64..68].copy_from_slice(b"PE\0\0");
    fs::write(native_dir.join("claude.exe"), &pe).expect("PE sintético");
    analysis.remember_provider_locations(std::slice::from_ref(&native_dir));
    assert!(claude_availability_with_request(&analysis, &cli, request.clone()).is_ok());
    assert!(resolve_claude_executable_with_request(&analysis, &cli, request.clone()).is_ok());

    // El estado de detección de Configuración también alimenta la resolución.
    let cli_with_explicit = CliDiscoveryManager::default();
    cli_with_explicit
        .add_explicit_locations(vec![native_dir])
        .expect("ubicación explícita sintética");
    let analysis_via_cli = AnalysisManager::default();
    assert!(
        claude_availability_with_request(&analysis_via_cli, &cli_with_explicit, request).is_ok()
    );

    let views = provider_views_with_availability(Ok(()));
    assert_eq!(views.len(), 3);
    assert_eq!(views[0].id, "claude_code");
    assert!(views[0].available);
    assert_eq!(views[0].external_processing, Some(true));
    assert_eq!(views[0].unavailable_reason, None);
    assert!(!views[1].available);
    assert_eq!(views[1].unavailable_reason, Some(REASON_CODEX_BLOCKED));
    assert!(!views[2].available);
    assert_eq!(
        views[2].unavailable_reason,
        Some(REASON_OPENCODE_UNSUPPORTED)
    );

    let views = provider_views_with_availability(Err(REASON_CLAUDE_NOT_DETECTED));
    assert!(!views[0].available);
    assert_eq!(
        views[0].unavailable_reason,
        Some(REASON_CLAUDE_NOT_DETECTED)
    );
    let json = serde_json::to_string(&views).expect("serializar proveedores");
    assert!(!json.contains("C:\\\\"));
    assert!(json.contains("\"externalProcessing\":true"));
    assert!(json.contains("\"unavailableReason\":\"claude_not_detected\""));
}

#[test]
fn cancel_for_bundle_and_invalidate_clean_work() {
    let (_temp, package_dir) = make_package();
    let mut package = package_ref("pkg-bundle", &package_dir);
    package.bundle_token = "bundle-clean".to_owned();
    let manager = Arc::new(AnalysisManager::default());
    let preview = prepare_preview(
        &manager,
        &package,
        &prepare_submission(&["shot-inicial"], &["entry-10-aaaaaaaaaaaaaaaa"]),
    )
    .expect("vista previa");
    let submission = run_submission(&preview.context_json);

    let (started_tx, started_rx) = mpsc::channel();
    let cancelling = CancelExecutor {
        started: Mutex::new(Some(started_tx)),
    };
    let handle = {
        let manager = manager.clone();
        let package = package.clone();
        let submission = submission.clone();
        thread::spawn(move || run_analysis_core(&manager, &package, &submission, &cancelling))
    };
    started_rx
        .recv_timeout(Duration::from_secs(10))
        .expect("análisis iniciado");
    assert!(!manager.cancel_for_bundle("otro-bundle"));
    assert!(manager.cancel_for_bundle("bundle-clean"));
    assert_eq!(
        handle.join().expect("hilo").unwrap_err(),
        "process_cancelled"
    );

    manager.invalidate_tokens(&[package.token.clone()]);
    assert_eq!(
        run_analysis_core(
            &manager,
            &package,
            &submission,
            &ImmediateExecutor::new(valid_response("image:shot-inicial"))
        )
        .unwrap_err(),
        ERROR_PREVIEW_MISSING
    );
}

#[test]
fn analysis_preview_uses_only_censored_derivative_from_exported_package() {
    use trace_incident::{
        export_incident_package, IncidentExportRequest, IncidentSource, PrivacyRegion,
    };

    let temp = common::TempDir::new("analysis-privacy");
    let source_root = temp.path().join("origen");
    let output_parent = temp.path().join("salida");
    fs::create_dir_all(&output_parent).unwrap();
    let original = common::make_png(4, 3, [20, 40, 60]);
    let other = common::make_png(4, 3, [30, 50, 70]);
    let skipped = common::make_png(4, 3, [40, 60, 80]);
    let sha_a = common::sha256_hex(&original);
    let sha_b = common::sha256_hex(&other);
    let sha_c = common::sha256_hex(&skipped);
    let session = common::base_v02_session(&[&sha_a, &sha_b, &sha_c]);
    common::write_v02_bundle(
        &source_root,
        &session,
        &[
            ("screenshots/01-inicial.png", &original),
            ("screenshots/02-despues.png", &other),
            ("screenshots/03-no-seleccionada.png", &skipped),
        ],
    );
    let source = IncidentSource::open(&source_root).unwrap();
    let request = IncidentExportRequest::new()
        .with_screenshot(common::id("shot-inicial"))
        .with_privacy_regions(common::id("shot-inicial"), [PrivacyRegion::new(1, 1, 2, 1)]);
    let export = export_incident_package(&source, &request, &output_parent).unwrap();
    assert_ne!(export.selected_screenshots[0].sha256, sha_a);
    assert_eq!(
        fs::read(source_root.join("screenshots/01-inicial.png")).unwrap(),
        original,
        "original intacto"
    );

    let package = package_ref("pkg-privacy", &export.package_dir);
    let view = open_package_view(&package).expect("catálogos del paquete censurado");
    assert_eq!(view.screenshots.len(), 1);
    assert_eq!(
        view.screenshots[0].sha256,
        export.selected_screenshots[0].sha256
    );
    assert!(view.screenshots[0].bytes > 0);
    let manager = AnalysisManager::default();
    let preview = prepare_preview(
        &manager,
        &package,
        &prepare_submission(&["shot-inicial"], &[]),
    )
    .expect("vista previa del derivado");
    assert_eq!(preview.selected_images.len(), 1);
    assert_eq!(
        preview.selected_images[0].sha256,
        export.selected_screenshots[0].sha256
    );
    assert!(preview
        .context_json
        .contains(&export.selected_screenshots[0].sha256));
    assert!(!preview.context_json.contains(&sha_a));
    assert!(!preview.selected_images[0]
        .package_path
        .contains("02-despues"));
}

fn simulated_claude(mode: &str) -> (common::TempDir, ClaudeExecutable) {
    let dir = common::TempDir::new(&format!("claude-{mode}"));
    let source = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("..")
        .join("crates")
        .join("trace-runner")
        .join("tests")
        .join("support")
        .join("fake_claude.rs");
    let file_name = if cfg!(windows) {
        format!("trace-runner-fake-claude-{mode}.exe")
    } else {
        format!("trace-runner-fake-claude-{mode}")
    };
    let target = dir.path().join(file_name);
    let rustc = std::env::var_os("RUSTC").unwrap_or_else(|| "rustc".into());
    let output = std::process::Command::new(rustc)
        .arg("--edition=2021")
        .arg("--crate-name")
        .arg("trace_runner_fake_claude")
        .arg("-C")
        .arg("debuginfo=0")
        .arg("-o")
        .arg(&target)
        .arg(&source)
        .output()
        .expect("invocar rustc para compilar el proceso simulado");
    assert!(
        output.status.success(),
        "no se pudo compilar el proceso simulado: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    let executable = ClaudeExecutable::select(&target).expect("ejecutable simulado verificado");
    (dir, executable)
}

fn sibling(exe: &Path, suffix: &str) -> PathBuf {
    let file_name = exe
        .file_name()
        .expect("nombre de ejecutable")
        .to_string_lossy();
    exe.with_file_name(format!("{file_name}.{suffix}"))
}

fn workspace_root_from_log(exe: &Path) -> Option<PathBuf> {
    let text = fs::read_to_string(sibling(exe, "cwdtxt")).ok()?;
    let cwd = PathBuf::from(text.trim());
    cwd.parent().map(Path::to_path_buf)
}

#[test]
fn simulated_claude_process_end_to_end_generates_publishable_report() {
    let (temp, package_dir) = make_package();
    let package = package_ref("pkg-offline-flow", &package_dir);
    let manager = AnalysisManager::default();
    let preview = prepare_preview(
        &manager,
        &package,
        &prepare_submission(&["shot-inicial"], &["entry-10-aaaaaaaaaaaaaaaa"]),
    )
    .expect("vista previa autorizada");
    assert_eq!(preview.selected_images.len(), 1);
    assert!(preview.context_json.contains("image:shot-inicial"));
    assert!(!preview.context_json.contains("image:shot-despues"));
    assert!(!preview
        .context_json
        .contains("log:entry-12-cccccccccccccccc"));
    assert!(!preview
        .context_json
        .contains("ENTRADA_NO_SELECCIONADA_SENTINEL"));

    let (_exe_dir, executable) = simulated_claude("success-image");
    let exe_path = executable.path().to_path_buf();
    let executor = ClaudeProcessExecutor::new(executable);
    let mut submission = run_submission(&preview.context_json);
    submission.model = Some("sonnet".to_owned());
    submission.effort = Some("high".to_owned());
    let before = tree_snapshot(&package_dir);

    let result =
        run_analysis_core(&manager, &package, &submission, &executor).expect("análisis simulado");
    assert_eq!(result.response.summary, "Respuesta sintética validada");
    assert_eq!(
        result.response.findings[0].evidence_ids,
        ["image:shot-inicial"]
    );
    assert!(result.report.available);
    assert_eq!(result.report.session_id, SESSION_ID);
    assert_eq!(result.report.markdown_file_name, "AI_ANALYSIS.md");
    assert_eq!(result.report.json_file_name, "ai-analysis.json");
    assert!(result.report.markdown_bytes > 0);
    assert!(result.report.json_bytes > 0);
    assert_eq!(result.report.context_sha256.len(), 64);
    assert_eq!(result.report.manifest_sha256.len(), 64);
    let workspace_root =
        workspace_root_from_log(&exe_path).expect("el proceso simulado registró su cwd");
    assert!(
        !workspace_root.exists(),
        "el entorno temporal debe eliminarse tras el éxito"
    );
    assert_eq!(
        tree_snapshot(&package_dir),
        before,
        "el paquete no cambia durante el análisis"
    );

    let published = save_report(&manager, &package).expect("guardar informe");
    assert_eq!(
        published.directory_name,
        format!("trace-report-{SESSION_ID}")
    );
    let report_dir = package_dir
        .parent()
        .expect("padre")
        .join(&published.directory_name);
    let markdown = fs::read_to_string(report_dir.join("AI_ANALYSIS.md")).expect("markdown");
    let report_json = fs::read_to_string(report_dir.join("ai-analysis.json")).expect("json");
    assert_eq!(published.markdown_bytes, markdown.len());
    assert_eq!(published.json_bytes, report_json.len());
    assert!(markdown.contains("Respuesta sintética validada"));
    assert!(markdown.contains("Hallazgo sintético con imagen aprobada"));
    assert!(markdown.contains("image:shot-inicial"));
    assert!(report_json.contains("\"provider_id\": \"claude_code\""));
    assert!(report_json.contains("\"model\": \"sonnet\""));
    let temp_text = temp.path().to_string_lossy().into_owned();
    for artifact in [&markdown, &report_json] {
        for forbidden in [
            "screenshots/02-despues.png",
            "ENTRADA_NO_SELECCIONADA_SENTINEL",
            "SECRET_STDERR_SINTETICO",
            "SECRET_RESPONSE_SINTETICO",
            temp_text.as_str(),
        ] {
            assert!(!artifact.contains(forbidden), "{forbidden}");
        }
    }
    assert_eq!(
        tree_snapshot(&package_dir),
        before,
        "el paquete original intacto"
    );
}

#[test]
fn analysis_without_prepared_confirmation_is_denied_before_process() {
    let (_temp, package_dir) = make_package();
    let package = package_ref("pkg-denied", &package_dir);
    let manager = AnalysisManager::default();
    let (_exe_dir, executable) = simulated_claude("success-image");
    let exe_path = executable.path().to_path_buf();
    let before = tree_snapshot(&package_dir);

    let unconfirmed = run_submission("{}");
    assert_eq!(
        validate_confirmed_submission(&manager, &package, &unconfirmed).unwrap_err(),
        ERROR_PREVIEW_MISSING
    );
    let executor = ClaudeProcessExecutor::new(executable);
    assert_eq!(
        run_analysis_core(&manager, &package, &unconfirmed, &executor).unwrap_err(),
        ERROR_PREVIEW_MISSING
    );
    assert!(
        !sibling(&exe_path, "cwdtxt").exists(),
        "no debe lanzarse el proceso sin vista previa preparada"
    );
    assert_eq!(
        save_report(&manager, &package).unwrap_err(),
        ERROR_REPORT_MISSING
    );
    assert_eq!(tree_snapshot(&package_dir), before);

    let preview = prepare_preview(
        &manager,
        &package,
        &prepare_submission(&["shot-inicial"], &["entry-10-aaaaaaaaaaaaaaaa"]),
    )
    .expect("vista previa autorizada");
    let mut tampered = run_submission(&preview.context_json);
    tampered.context_json.push(' ');
    assert_eq!(
        validate_confirmed_submission(&manager, &package, &tampered).unwrap_err(),
        ERROR_CONTEXT_MISMATCH
    );
    assert_eq!(
        run_analysis_core(&manager, &package, &tampered, &executor).unwrap_err(),
        ERROR_CONTEXT_MISMATCH
    );
    let mut other_selection = run_submission(&preview.context_json);
    other_selection.request.selected_log_entries.clear();
    assert_eq!(
        run_analysis_core(&manager, &package, &other_selection, &executor).unwrap_err(),
        ERROR_CONTEXT_MISMATCH
    );
    assert!(
        !sibling(&exe_path, "cwdtxt").exists(),
        "no debe lanzarse el proceso con confirmación alterada"
    );
    assert_eq!(
        save_report(&manager, &package).unwrap_err(),
        ERROR_REPORT_MISSING
    );
    assert_eq!(tree_snapshot(&package_dir), before);
}

#[test]
fn simulated_claude_process_failure_is_safe_and_leaves_no_report() {
    let (temp, package_dir) = make_package();
    let package = package_ref("pkg-process-failure", &package_dir);
    let manager = AnalysisManager::default();
    let preview = prepare_preview(
        &manager,
        &package,
        &prepare_submission(&["shot-inicial"], &["entry-10-aaaaaaaaaaaaaaaa"]),
    )
    .expect("vista previa autorizada");
    let submission = run_submission(&preview.context_json);
    let (_exe_dir, executable) = simulated_claude("exit-error");
    let exe_path = executable.path().to_path_buf();
    let executor = ClaudeProcessExecutor::new(executable);
    let before = tree_snapshot(&package_dir);

    let error = run_analysis_core(&manager, &package, &submission, &executor)
        .expect_err("fallo del proceso simulado");
    assert_eq!(error, "process_failed");
    let temp_text = temp.path().to_string_lossy().into_owned();
    for secret in [
        "SECRET_STDERR_SINTETICO",
        "SECRET_RESPONSE_SINTETICO",
        "IGNORA",
        temp_text.as_str(),
    ] {
        assert!(!error.contains(secret), "{secret}");
    }
    let workspace_root =
        workspace_root_from_log(&exe_path).expect("el proceso simulado llegó a ejecutarse");
    assert!(
        !workspace_root.exists(),
        "el entorno temporal debe eliminarse tras el fallo"
    );
    assert_eq!(
        save_report(&manager, &package).unwrap_err(),
        ERROR_REPORT_MISSING
    );
    assert!(!package_dir
        .parent()
        .expect("padre")
        .join(format!("trace-report-{SESSION_ID}"))
        .exists());
    assert_eq!(tree_snapshot(&package_dir), before);
}

#[test]
fn simulated_help_phase_failure_is_distinct_and_never_launches_main_process() {
    let (_temp, package_dir) = make_package();
    let package = package_ref("pkg-help-failure", &package_dir);
    let manager = AnalysisManager::default();
    let preview = prepare_preview(
        &manager,
        &package,
        &prepare_submission(&["shot-inicial"], &["entry-10-aaaaaaaaaaaaaaaa"]),
    )
    .expect("vista previa autorizada");
    let submission = run_submission(&preview.context_json);
    let (_exe_dir, executable) = simulated_claude("help-exit-error");
    let exe_path = executable.path().to_path_buf();
    let executor = ClaudeProcessExecutor::new(executable);
    let before = tree_snapshot(&package_dir);

    let error = run_analysis_core(&manager, &package, &submission, &executor)
        .expect_err("fallo de la fase de ayuda simulado");
    assert_eq!(error, "help_process_failed");
    assert_ne!(error, "process_failed");
    for secret in [
        "SECRET_HELP_STDOUT_SINTETICO",
        "SECRET_HELP_STDERR_SINTETICO",
        "IGNORA",
        "ruta\\sintetica",
        "--arg-secreto",
    ] {
        assert!(!error.contains(secret), "{secret}");
    }
    assert!(
        !sibling(&exe_path, "main-ran").exists(),
        "no debe lanzarse el proceso principal si falla --help"
    );
    assert!(
        !sibling(&exe_path, "cwdtxt").exists(),
        "solo debe ejecutarse la comprobación --help"
    );
    assert_eq!(
        save_report(&manager, &package).unwrap_err(),
        ERROR_REPORT_MISSING
    );
    assert!(!package_dir
        .parent()
        .expect("padre")
        .join(format!("trace-report-{SESSION_ID}"))
        .exists());
    assert_eq!(tree_snapshot(&package_dir), before);
}

// Prueba de integración opcional sin GUI para Claude Code real. Solo se
// compila en cfg(test), usa el paquete sintético de las pruebas del backend y
// no forma parte del binario de producción. La activación y la confirmación
// del SHA-256 exacto del contexto son dos condiciones separadas; sin ambas no
// se resuelve el ejecutable ni se lanza ningún proceso.

const REAL_CLAUDE_SMOKE_ACTIVATION_ENV: &str = "TRACE_CLAUDE_REAL_SMOKE";
const REAL_CLAUDE_SMOKE_ACTIVATION_VALUE: &str = "1";
const REAL_CLAUDE_SMOKE_CONFIRMATION_ENV: &str = "TRACE_CLAUDE_REAL_SMOKE_CONFIRM_SHA256";

fn real_claude_smoke_gate(
    activation: Option<&str>,
    confirmation: Option<&str>,
    preview_context_sha256: &str,
) -> Result<(), &'static str> {
    match activation {
        None | Some("") => return Err("real_smoke_activation_required"),
        Some(value) if value != REAL_CLAUDE_SMOKE_ACTIVATION_VALUE => {
            return Err("real_smoke_activation_invalid");
        }
        Some(_) => {}
    }
    match confirmation {
        None | Some("") => return Err("real_smoke_confirmation_required"),
        Some(value) if value != preview_context_sha256 => {
            return Err("real_smoke_confirmation_mismatch");
        }
        Some(_) => {}
    }
    Ok(())
}

fn prepare_synthetic_claude_smoke() -> (
    common::TempDir,
    AnalysisManager,
    ExportedPackageRef,
    AnalysisPreviewView,
) {
    let (temp, package_dir) = make_package();
    let package = package_ref("pkg-claude-real-smoke", &package_dir);
    let manager = AnalysisManager::default();
    let preview = prepare_preview(
        &manager,
        &package,
        &prepare_submission(&["shot-inicial"], &["entry-10-aaaaaaaaaaaaaaaa"]),
    )
    .expect("vista previa sintética preparada");
    (temp, manager, package, preview)
}

fn execute_confirmed_claude_smoke_with_diagnostic<F>(
    manager: &AnalysisManager,
    package: &ExportedPackageRef,
    preview: &AnalysisPreviewView,
    activation: Option<&str>,
    confirmation: Option<&str>,
    process_failure: &mut Option<ProcessFailureDiagnostic>,
    resolve_executable: F,
) -> Result<(AnalysisRunView, PublishedReportView), String>
where
    F: FnOnce() -> Result<ClaudeExecutable, String>,
{
    *process_failure = None;
    let preview_sha256 = common::sha256_hex(preview.context_json.as_bytes());
    real_claude_smoke_gate(activation, confirmation, &preview_sha256).map_err(str::to_owned)?;
    let submission = run_submission(&preview.context_json);
    validate_confirmed_submission(manager, package, &submission)?;
    let executable = resolve_executable()?;
    let executor = ClaudeProcessExecutor::new(executable);
    let run = match run_analysis_core(manager, package, &submission, &executor) {
        Ok(run) => run,
        Err(error) => {
            *process_failure = executor.process_failure_diagnostic();
            return Err(error);
        }
    };
    let published = save_report(manager, package)?;
    Ok((run, published))
}

fn execute_confirmed_claude_smoke<F>(
    manager: &AnalysisManager,
    package: &ExportedPackageRef,
    preview: &AnalysisPreviewView,
    activation: Option<&str>,
    confirmation: Option<&str>,
    resolve_executable: F,
) -> Result<(AnalysisRunView, PublishedReportView), String>
where
    F: FnOnce() -> Result<ClaudeExecutable, String>,
{
    let mut process_failure = None;
    execute_confirmed_claude_smoke_with_diagnostic(
        manager,
        package,
        preview,
        activation,
        confirmation,
        &mut process_failure,
        resolve_executable,
    )
}

fn format_smoke_failure(code: &str, process_failure: Option<ProcessFailureDiagnostic>) -> String {
    match process_failure {
        None => format!("smoke real rechazado: {code}"),
        Some(diagnostic) => format!(
            "smoke real rechazado: {code} exit_code={} category={}",
            diagnostic
                .exit_code
                .map_or_else(|| "none".to_owned(), |code| code.to_string()),
            diagnostic.category_code()
        ),
    }
}

#[test]
#[ignore = "muestra la vista previa sintética exacta; no resuelve ni ejecuta Claude"]
fn claude_real_smoke_preview_only() {
    let (_temp, _manager, _package, preview) = prepare_synthetic_claude_smoke();
    let preview_sha256 = common::sha256_hex(preview.context_json.as_bytes());
    println!("TRACE_CLAUDE_REAL_SMOKE_PREVIEW_SHA256={preview_sha256}");
    let image = &preview.selected_images[0];
    println!(
        "TRACE_CLAUDE_REAL_SMOKE_PREVIEW_IMAGE=evidence_id:{} screenshot_id:{} media_type:{} width:{} height:{} sha256:{} package_path:{}",
        image.evidence_id,
        image.screenshot_id,
        image.media_type,
        image.width,
        image.height,
        image.sha256,
        image.package_path
    );
    println!("TRACE_CLAUDE_REAL_SMOKE_PREVIEW_JSON_BEGIN");
    println!("{}", preview.context_json);
    println!("TRACE_CLAUDE_REAL_SMOKE_PREVIEW_JSON_END");
    assert_eq!(preview.selected_images.len(), 1);
    assert!(preview.context_json.contains("image:shot-inicial"));
    assert!(!preview.context_json.contains("image:shot-despues"));
    assert!(!preview
        .context_json
        .contains("log:entry-12-cccccccccccccccc"));
    assert!(!preview
        .context_json
        .contains("ENTRADA_NO_SELECCIONADA_SENTINEL"));
}

#[test]
fn claude_real_smoke_gate_rejects_missing_or_wrong_confirmation_before_resolver() {
    let (_temp, manager, package, preview) = prepare_synthetic_claude_smoke();
    let preview_sha256 = common::sha256_hex(preview.context_json.as_bytes());
    let before = tree_snapshot(&package.path);
    let (_exe_dir, executable) = simulated_claude("success-image");
    let exe_path = executable.path().to_path_buf();
    let resolver_calls = AtomicUsize::new(0);

    let cases = [
        (
            None,
            Some(preview_sha256.clone()),
            "real_smoke_activation_required",
        ),
        (
            Some(""),
            Some(preview_sha256.clone()),
            "real_smoke_activation_required",
        ),
        (
            Some("0"),
            Some(preview_sha256.clone()),
            "real_smoke_activation_invalid",
        ),
        (
            Some(REAL_CLAUDE_SMOKE_ACTIVATION_VALUE),
            None,
            "real_smoke_confirmation_required",
        ),
        (
            Some(REAL_CLAUDE_SMOKE_ACTIVATION_VALUE),
            Some(String::new()),
            "real_smoke_confirmation_required",
        ),
        (
            Some(REAL_CLAUDE_SMOKE_ACTIVATION_VALUE),
            Some("0".repeat(64)),
            "real_smoke_confirmation_mismatch",
        ),
    ];
    for (activation, confirmation, expected) in cases {
        let error = execute_confirmed_claude_smoke(
            &manager,
            &package,
            &preview,
            activation,
            confirmation.as_deref(),
            || {
                resolver_calls.fetch_add(1, Ordering::SeqCst);
                Ok(executable.clone())
            },
        )
        .unwrap_err();
        assert_eq!(error, expected);
    }

    let mut altered_preview = preview.clone();
    altered_preview.context_json.push(' ');
    let error = execute_confirmed_claude_smoke(
        &manager,
        &package,
        &altered_preview,
        Some(REAL_CLAUDE_SMOKE_ACTIVATION_VALUE),
        Some(&preview_sha256),
        || {
            resolver_calls.fetch_add(1, Ordering::SeqCst);
            Ok(executable.clone())
        },
    )
    .unwrap_err();
    assert_eq!(error, "real_smoke_confirmation_mismatch");

    let altered_sha256 = common::sha256_hex(altered_preview.context_json.as_bytes());
    let error = execute_confirmed_claude_smoke(
        &manager,
        &package,
        &altered_preview,
        Some(REAL_CLAUDE_SMOKE_ACTIVATION_VALUE),
        Some(&altered_sha256),
        || {
            resolver_calls.fetch_add(1, Ordering::SeqCst);
            Ok(executable.clone())
        },
    )
    .unwrap_err();
    assert_eq!(error, ERROR_CONTEXT_MISMATCH);

    assert_eq!(resolver_calls.load(Ordering::SeqCst), 0);
    assert!(
        !sibling(&exe_path, "cwdtxt").exists(),
        "el proceso simulado no debe lanzarse antes de las confirmaciones"
    );
    assert_eq!(
        save_report(&manager, &package).unwrap_err(),
        ERROR_REPORT_MISSING
    );
    assert!(!package
        .path
        .parent()
        .expect("padre")
        .join(format!("trace-report-{SESSION_ID}"))
        .exists());
    assert_eq!(tree_snapshot(&package.path), before);
}

#[test]
fn claude_real_smoke_offline_with_fake_process_prepares_confirms_and_publishes() {
    let (temp, manager, package, preview) = prepare_synthetic_claude_smoke();
    let preview_sha256 = common::sha256_hex(preview.context_json.as_bytes());
    let before = tree_snapshot(&package.path);
    let (_exe_dir, executable) = simulated_claude("success-image");
    let exe_path = executable.path().to_path_buf();
    let resolver_calls = AtomicUsize::new(0);

    let (result, published) = execute_confirmed_claude_smoke(
        &manager,
        &package,
        &preview,
        Some(REAL_CLAUDE_SMOKE_ACTIVATION_VALUE),
        Some(&preview_sha256),
        || {
            resolver_calls.fetch_add(1, Ordering::SeqCst);
            Ok(executable.clone())
        },
    )
    .expect("smoke offline con proceso simulado");

    assert_eq!(resolver_calls.load(Ordering::SeqCst), 1);
    assert_eq!(result.response.summary, "Respuesta sintética validada");
    assert_eq!(
        result.response.findings[0].evidence_ids,
        ["image:shot-inicial"]
    );
    assert!(result.report.available);
    assert_eq!(result.report.session_id, SESSION_ID);
    assert_eq!(result.report.context_sha256, preview_sha256);
    assert_eq!(result.report.markdown_file_name, "AI_ANALYSIS.md");
    assert_eq!(result.report.json_file_name, "ai-analysis.json");
    assert_eq!(
        published.directory_name,
        format!("trace-report-{SESSION_ID}")
    );
    assert_eq!(published.markdown_bytes, result.report.markdown_bytes);
    assert_eq!(published.json_bytes, result.report.json_bytes);

    let report_dir = package
        .path
        .parent()
        .expect("padre")
        .join(&published.directory_name);
    let markdown = fs::read_to_string(report_dir.join("AI_ANALYSIS.md")).expect("markdown");
    let report_json = fs::read_to_string(report_dir.join("ai-analysis.json")).expect("json");
    assert_eq!(markdown.len(), published.markdown_bytes);
    assert_eq!(report_json.len(), published.json_bytes);
    assert!(markdown.contains("Respuesta sintética validada"));
    assert!(markdown.contains("image:shot-inicial"));
    assert!(report_json.contains("\"provider_id\": \"claude_code\""));
    let temp_text = temp.path().to_string_lossy().into_owned();
    for artifact in [&markdown, &report_json] {
        for forbidden in [
            "screenshots/02-despues.png",
            "ENTRADA_NO_SELECCIONADA_SENTINEL",
            temp_text.as_str(),
        ] {
            assert!(!artifact.contains(forbidden), "{forbidden}");
        }
    }

    assert_eq!(preview.selected_images.len(), 1);
    assert_eq!(preview.selected_images[0].screenshot_id, "shot-inicial");
    assert!(preview.context_json.contains("image:shot-inicial"));
    assert!(!preview.context_json.contains("image:shot-despues"));
    assert!(!preview
        .context_json
        .contains("log:entry-12-cccccccccccccccc"));
    assert!(!preview
        .context_json
        .contains("ENTRADA_NO_SELECCIONADA_SENTINEL"));
    assert!(
        sibling(&exe_path, "cwdtxt").exists(),
        "el proceso simulado debe haberse ejecutado tras las confirmaciones"
    );
    let workspace_root =
        workspace_root_from_log(&exe_path).expect("el proceso simulado registró su cwd");
    assert!(
        !workspace_root.exists(),
        "el entorno temporal del proceso debe eliminarse"
    );
    assert_eq!(tree_snapshot(&package.path), before);
}

#[test]
fn claude_real_smoke_exposes_safe_main_failure_diagnostic_without_leaks() {
    let (temp, manager, package, preview) = prepare_synthetic_claude_smoke();
    let preview_sha256 = common::sha256_hex(preview.context_json.as_bytes());
    let before = tree_snapshot(&package.path);

    let cases = [
        (
            "exit-auth-error",
            23,
            "authentication",
            Some(ProcessFailureCategory::Authentication),
            [
                "SECRET_AUTH_STDOUT_SINTETICO",
                "SECRET_AUTH_STDERR_SINTETICO",
            ],
        ),
        (
            "exit-unknown-error",
            23,
            "unknown",
            None,
            [
                "SECRET_UNKNOWN_STDOUT_SINTETICO",
                "SECRET_UNKNOWN_STDERR_SINTETICO",
            ],
        ),
        (
            "exit-malicious-diagnostic",
            19,
            "unknown",
            None,
            ["SECRET_MALICIOSO", "SECRET_MALICIOSO_STDERR"],
        ),
    ];
    for (mode, exit_code, expected_category, category, secrets) in cases {
        let (_exe_dir, executable) = simulated_claude(mode);
        let exe_path = executable.path().to_path_buf();
        let mut process_failure = None;
        let error = execute_confirmed_claude_smoke_with_diagnostic(
            &manager,
            &package,
            &preview,
            Some(REAL_CLAUDE_SMOKE_ACTIVATION_VALUE),
            Some(&preview_sha256),
            &mut process_failure,
            || Ok(executable.clone()),
        )
        .expect_err("fallo principal simulado");
        assert_eq!(error, "process_failed");
        let diagnostic = process_failure.expect("diagnóstico principal expuesto");
        assert_eq!(diagnostic.exit_code, Some(exit_code));
        assert_eq!(diagnostic.category, category);
        assert_eq!(diagnostic.category_code(), expected_category);
        let safe = format_smoke_failure(&error, Some(diagnostic));
        assert_eq!(
            safe,
            format!(
                "smoke real rechazado: process_failed exit_code={exit_code} category={expected_category}"
            )
        );
        let exe_path_text = exe_path.to_string_lossy().into_owned();
        let temp_text = temp.path().to_string_lossy().into_owned();
        for forbidden in [
            secrets[0],
            secrets[1],
            "IGNORA",
            "ruta\\privada",
            "--arg-secreto",
            exe_path_text.as_str(),
            temp_text.as_str(),
        ] {
            assert!(!safe.contains(forbidden), "{forbidden}");
        }
        assert!(sibling(&exe_path, "cwdtxt").exists());
        assert_workspace_cleaned(&exe_path);
    }
    assert_eq!(
        format_smoke_failure("process_failed", None),
        "smoke real rechazado: process_failed"
    );
    assert_eq!(
        save_report(&manager, &package).unwrap_err(),
        ERROR_REPORT_MISSING
    );
    assert!(!package
        .path
        .parent()
        .expect("padre")
        .join(format!("trace-report-{SESSION_ID}"))
        .exists());
    assert_eq!(tree_snapshot(&package.path), before);
}

fn assert_workspace_cleaned(exe: &Path) {
    if let Some(root) = workspace_root_from_log(exe) {
        assert!(!root.exists(), "el entorno temporal debe eliminarse");
    }
}

#[test]
#[ignore = "invoca Claude Code real; requiere TRACE_CLAUDE_REAL_SMOKE=1 y TRACE_CLAUDE_REAL_SMOKE_CONFIRM_SHA256 exacto"]
fn claude_real_smoke_analysis_requires_explicit_activation_and_confirmation() {
    let (_temp, manager, package, preview) = prepare_synthetic_claude_smoke();
    let preview_sha256 = common::sha256_hex(preview.context_json.as_bytes());
    let activation = std::env::var(REAL_CLAUDE_SMOKE_ACTIVATION_ENV).ok();
    let confirmation = std::env::var(REAL_CLAUDE_SMOKE_CONFIRMATION_ENV).ok();
    let cli = CliDiscoveryManager::default();
    let mut process_failure = None;

    let (result, published) = execute_confirmed_claude_smoke_with_diagnostic(
        &manager,
        &package,
        &preview,
        activation.as_deref(),
        confirmation.as_deref(),
        &mut process_failure,
        || resolve_claude_executable(&manager, &cli).map_err(str::to_owned),
    )
    .unwrap_or_else(|code| panic!("{}", format_smoke_failure(&code, process_failure)));

    assert!(result.report.available);
    assert_eq!(result.report.session_id, SESSION_ID);
    assert_eq!(result.report.context_sha256, preview_sha256);
    assert!(!result.response.findings.is_empty());
    let report_dir = package
        .path
        .parent()
        .expect("padre")
        .join(&published.directory_name);
    assert_eq!(
        fs::read(report_dir.join("AI_ANALYSIS.md"))
            .expect("markdown publicado")
            .len(),
        published.markdown_bytes
    );
    let report_json =
        fs::read_to_string(report_dir.join("ai-analysis.json")).expect("json publicado");
    assert_eq!(report_json.len(), published.json_bytes);
    assert!(report_json.contains("\"provider_id\": \"claude_code\""));
    let citations: usize = result
        .response
        .findings
        .iter()
        .map(|finding| finding.evidence_ids.len())
        .sum();
    println!(
        "TRACE_CLAUDE_REAL_SMOKE_OK session={} findings={} citations={} context_sha256={} markdown_bytes={} json_bytes={}",
        result.report.session_id,
        result.response.findings.len(),
        citations,
        result.report.context_sha256,
        published.markdown_bytes,
        published.json_bytes
    );
}
