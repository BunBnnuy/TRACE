mod common;

use trace_analysis::{AnalysisRequest, IncidentPackage};
use trace_runner::{
    opencode_supervisor_capability, ApprovedAnalysis, CancellationToken, OpenCodeExecutable,
    OpenCodeModel, OpenCodeRequestOptions, OpenCodeServeSupervisor, OpenCodeSupervisorLimits,
    RunnerError, OPENCODE_SERVE_ARGS, OPENCODE_SUPERVISOR_BLOCKED_REASON,
};

use common::*;

fn synthetic_approved_and_options() -> (TempDir, ApprovedAnalysis, OpenCodeRequestOptions) {
    let temp = TempDir::new("opencode-supervisor-contract");
    let package_dir = base_v02_with_logs_export(
        &temp,
        &["shot-inicial"],
        &["entry-10-aaaaaaaaaaaaaaaa"],
        "El botón debía guardar",
        "El botón no guardó",
    );
    let package = IncidentPackage::open(&package_dir).expect("abrir paquete sintético");
    let request = AnalysisRequest::new()
        .with_screenshot("shot-inicial")
        .with_log_entry("entry-10-aaaaaaaaaaaaaaaa");
    let preview = package
        .prepare_model_input(&request)
        .expect("vista previa sintética");
    let approved = ApprovedAnalysis::approve(preview).expect("aprobar vista previa");
    let model = OpenCodeModel::new("poc-local", "poc-model").expect("modelo");
    let workspace = temp.path().join("workspace");
    let options = OpenCodeRequestOptions::new(
        model,
        "http://127.0.0.1:41234/v1",
        &workspace.to_string_lossy(),
    )
    .expect("opciones locales");
    (temp, approved, options)
}

#[test]
fn public_supervisor_remains_disabled_and_documents_serve_args() {
    assert_eq!(
        OPENCODE_SERVE_ARGS,
        &["serve", "--hostname", "127.0.0.1", "--port", "0"]
    );
    assert!(!OPENCODE_SUPERVISOR_BLOCKED_REASON.is_empty());
    assert!(OPENCODE_SUPERVISOR_BLOCKED_REASON.contains("deshabilitado"));
    let capability = opencode_supervisor_capability();
    assert!(capability.experimental);
    assert!(!capability.production_enabled);
    assert_eq!(capability.verified_serve_args, OPENCODE_SERVE_ARGS);
    assert_eq!(
        capability.blocking_reason,
        OPENCODE_SUPERVISOR_BLOCKED_REASON
    );

    let native = std::env::current_exe().expect("ejecutable de pruebas nativo");
    let executable = OpenCodeExecutable::select(&native).expect("nativo verificado");
    assert_eq!(executable.path(), std::fs::canonicalize(&native).unwrap());
    assert!(executable.bytes() > 0);
    assert_eq!(executable.sha256().len(), 64);
    let debug_exe = format!("{executable:?}");
    assert!(!debug_exe.contains(&native.to_string_lossy().replace('\\', "\\\\")));

    let supervisor = OpenCodeServeSupervisor::new(executable);
    assert_eq!(
        supervisor.capability().verified_serve_args,
        OPENCODE_SERVE_ARGS
    );
    let debug = format!("{supervisor:?}");
    assert!(debug.contains("production_enabled: false"));
    assert!(debug.contains("experimental: true"));
    assert!(!debug.contains(&native.to_string_lossy().replace('\\', "\\\\")));

    let (_temp, approved, options) = synthetic_approved_and_options();
    let error = supervisor
        .run(
            &approved,
            &options,
            &OpenCodeSupervisorLimits::default(),
            &CancellationToken::new(),
        )
        .expect_err("supervisor experimental bloqueado en producción");
    assert_eq!(error, RunnerError::RestrictedModeUnavailable);
    assert_eq!(error.code(), "restricted_mode_unavailable");
    assert!(!error.to_string().contains("opencode.exe"));
    assert!(!error.to_string().contains("trace-runner-opencode"));
}
