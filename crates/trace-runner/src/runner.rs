//! Runner local explícito con bloqueo de ejecución real y canal de proceso
//! acotado y comprobable con un proceso nativo simulado.

use std::fmt;

use crate::approval::ApprovedAnalysis;
use crate::error::RunnerError;
use crate::executable::CodexExecutable;
use crate::limits::RunLimits;
use crate::plan::{codex_isolation_capability, IsolationCapability};
use crate::process::CancellationToken;

/// Resultado validado de una ejecución simulada o de una futura ejecución
/// real autorizada.
///
/// `Debug` imprime solo metadatos; nunca imprime la respuesta ni evidencia.
pub struct RunOutcome {
    /// Respuesta estructuralmente validada y con citas verificadas.
    pub response: trace_analysis::ModelResponse,
    /// Metadatos acotados sin contenido de evidencia.
    pub metadata: RunMetadata,
}

impl fmt::Debug for RunOutcome {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("RunOutcome")
            .field("metadata", &self.metadata)
            .finish()
    }
}

/// Metadatos seguros de una ejecución, aptos para registros.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RunMetadata {
    /// Código de salida numérico del proceso.
    pub exit_code: Option<i32>,
    /// Duración total en milisegundos.
    pub elapsed_ms: u64,
    /// Bytes contados en `stdout` (nunca se conserva su contenido).
    pub stdout_bytes: usize,
    /// Bytes contados en `stderr` (nunca se conserva su contenido).
    pub stderr_bytes: usize,
    /// Bytes del mensaje final leído y validado.
    pub response_bytes: usize,
    /// Imágenes seleccionadas y reverificadas adjuntadas.
    pub selected_images: usize,
    /// Número total de citas de la respuesta validada.
    pub citations: usize,
}

/// Runner de Codex CLI sobre una entrada explícitamente aprobada.
///
/// En esta versión [`CodexRunner::run`] **siempre bloquea la ejecución real**
/// con [`RunnerError::RestrictedModeUnavailable`]: la ayuda local de
/// `codex-cli 0.180.0` no permite garantizar un modo sin herramientas ni sin
/// acceso de lectura a proyecto/secretos. El ejecutable se verifica y el
/// perfil endurecido está implementado y probado con un proceso simulado.
pub struct CodexRunner {
    executable: CodexExecutable,
}

impl fmt::Debug for CodexRunner {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("CodexRunner")
            .field("executable", &self.executable)
            .field("restricted_mode", &"blocked")
            .finish()
    }
}

impl CodexRunner {
    /// Crea un runner con un ejecutable nativo ya seleccionado y verificado.
    pub fn new(executable: CodexExecutable) -> Self {
        Self { executable }
    }

    /// Ejecutable nativo verificado que el llamador seleccionó explícitamente.
    pub fn executable(&self) -> &CodexExecutable {
        &self.executable
    }

    /// Evaluación del soporte de modo restringido del CLI oficial verificado.
    pub fn capability(&self) -> IsolationCapability {
        codex_isolation_capability()
    }

    /// Intenta ejecutar el análisis local.
    ///
    /// Con el CLI oficial verificado esta operación devuelve siempre
    /// [`RunnerError::RestrictedModeUnavailable`] antes de crear archivos
    /// temporales o lanzar procesos. Los límites no relajan el bloqueo.
    pub fn run(
        &self,
        approved: &ApprovedAnalysis,
        limits: &RunLimits,
        cancel: &CancellationToken,
    ) -> Result<RunOutcome, RunnerError> {
        let _ = (approved, limits, cancel);
        Err(RunnerError::RestrictedModeUnavailable)
    }
}

#[cfg(test)]
mod pipeline {
    use std::fs::{self, File};
    use std::io::Read;
    use std::path::{Path, PathBuf};

    use trace_analysis::AnalysisError;

    use super::{RunMetadata, RunOutcome};
    use crate::approval::ApprovedAnalysis;
    use crate::error::RunnerError;
    use crate::limits::RunLimits;
    use crate::plan::{build_codex_args, build_minimal_env, RESPONSE_JSON_SCHEMA};
    use crate::process::{run_process, CancellationToken, ProcessSpec};
    use crate::workspace::TempWorkspace;

    const REPARSE_POINT_ATTRIBUTE: u32 = 0x400;

    /// Ejecución completa con un programa nativo dado.
    ///
    /// Solo se compila y usa desde pruebas unitarias con un proceso simulado;
    /// el camino público `CodexRunner::run` nunca la alcanza porque está
    /// bloqueado y no existe en compilaciones normales.
    pub(super) fn execute_simulated_pipeline(
        program: &Path,
        approved: &ApprovedAnalysis,
        limits: &RunLimits,
        cancel: &CancellationToken,
    ) -> Result<RunOutcome, RunnerError> {
        let prepared = prepare_execution(program, approved, limits, cancel)?;
        execute_prepared(prepared, approved, limits)
    }

    pub(super) struct PreparedExecution {
        pub(super) workspace: TempWorkspace,
        pub(super) spec: ProcessSpec,
        pub(super) output_path: PathBuf,
    }

    pub(super) fn prepare_execution(
        program: &Path,
        approved: &ApprovedAnalysis,
        limits: &RunLimits,
        cancel: &CancellationToken,
    ) -> Result<PreparedExecution, RunnerError> {
        limits.validate()?;
        let workspace = TempWorkspace::create()?;
        let schema_path = workspace.schema_path();
        fs::write(&schema_path, RESPONSE_JSON_SCHEMA.as_bytes()).map_err(|_| {
            RunnerError::TempIo {
                operation: "write_output_schema",
            }
        })?;

        let preview = approved.preview();
        let mut image_paths = Vec::with_capacity(preview.selected_images.len());
        for (index, image) in preview.selected_images.iter().enumerate() {
            let path = workspace
                .inputs()
                .join(format!("image-{:02}.png", index + 1));
            fs::write(&path, &image.bytes).map_err(|_| RunnerError::TempIo {
                operation: "write_selected_image",
            })?;
            image_paths.push(path);
        }

        let output_path = workspace.output_path();
        let args = build_codex_args(workspace.work(), &image_paths, &schema_path, &output_path);
        let env = build_minimal_env(workspace.home(), &workspace.codex_home(), workspace.tmp());
        let spec = ProcessSpec {
            program: program.to_path_buf(),
            args,
            cwd: workspace.work().to_path_buf(),
            env,
            stdin: approved.context_json().as_bytes().to_vec(),
            timeout: limits.wall_timeout,
            max_stdout_bytes: limits.max_stdout_bytes,
            max_stderr_bytes: limits.max_stderr_bytes,
            capture_stdout: false,
            cancel: cancel.clone(),
        };
        Ok(PreparedExecution {
            workspace,
            spec,
            output_path,
        })
    }

    fn execute_prepared(
        prepared: PreparedExecution,
        approved: &ApprovedAnalysis,
        limits: &RunLimits,
    ) -> Result<RunOutcome, RunnerError> {
        let PreparedExecution {
            workspace,
            spec,
            output_path,
        } = prepared;
        let process = run_process(spec)?;
        if process.exit_code != Some(0) {
            return Err(RunnerError::ProcessFailed {
                exit_code: process.exit_code,
            });
        }

        let metadata =
            fs::symlink_metadata(&output_path).map_err(|_| RunnerError::ResponseMissing)?;
        if is_reparse_or_symlink(&metadata) || !metadata.is_file() {
            return Err(RunnerError::ResponseNotRegular);
        }
        if metadata.len() > limits.max_response_bytes as u64 {
            return Err(RunnerError::ResponseTooLarge {
                max: limits.max_response_bytes,
            });
        }
        let file = File::open(&output_path).map_err(|_| RunnerError::ResponseReadFailed)?;
        let mut bytes = Vec::new();
        file.take(limits.max_response_bytes as u64 + 1)
            .read_to_end(&mut bytes)
            .map_err(|_| RunnerError::ResponseReadFailed)?;
        if bytes.len() > limits.max_response_bytes {
            return Err(RunnerError::ResponseTooLarge {
                max: limits.max_response_bytes,
            });
        }
        let response_bytes = bytes.len();
        let response_json = String::from_utf8(bytes)
            .map_err(|_| RunnerError::Analysis(AnalysisError::InvalidResponseJson))?;
        let response = approved.validate_response_json(&response_json)?;
        let citations = response
            .findings
            .iter()
            .map(|finding| finding.evidence_ids.len())
            .sum();
        let metadata = RunMetadata {
            exit_code: process.exit_code,
            elapsed_ms: u64::try_from(process.elapsed.as_millis()).unwrap_or(u64::MAX),
            stdout_bytes: process.stdout_bytes,
            stderr_bytes: process.stderr_bytes,
            response_bytes,
            selected_images: approved.selected_image_count(),
            citations,
        };
        drop(workspace);
        Ok(RunOutcome { response, metadata })
    }

    fn is_reparse_or_symlink(metadata: &fs::Metadata) -> bool {
        if metadata.file_type().is_symlink() {
            return true;
        }
        #[cfg(target_os = "windows")]
        {
            use std::os::windows::fs::MetadataExt;
            if metadata.file_attributes() & REPARSE_POINT_ATTRIBUTE != 0 {
                return true;
            }
        }
        false
    }
}
#[cfg(test)]
#[path = "../tests/common/mod.rs"]
pub(crate) mod common;

#[cfg(test)]
mod tests {
    use std::ffi::OsString;
    use std::fs;
    use std::path::{Path, PathBuf};
    use std::thread;
    use std::time::{Duration, Instant};

    use trace_analysis::{AnalysisRequest, IncidentPackage};

    use super::pipeline::{execute_simulated_pipeline, prepare_execution};
    use super::*;
    use crate::process::CancellationToken;
    use crate::{MAX_RESPONSE_BYTES, MAX_WALL_TIMEOUT, RESPONSE_JSON_SCHEMA};

    const SIM_PREFIX: &str = "trace-runner-sim-";

    fn simulated_executable(mode: &str) -> (common::TempDir, CodexExecutable) {
        let dir = common::TempDir::new(&format!("sim-{mode}"));
        let source = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("tests")
            .join("support")
            .join("fake_codex.rs");
        let file_name = if cfg!(windows) {
            format!("{SIM_PREFIX}{mode}.exe")
        } else {
            format!("{SIM_PREFIX}{mode}")
        };
        let target = dir.path().join(file_name);
        let rustc = std::env::var_os("RUSTC").unwrap_or_else(|| OsString::from("rustc"));
        let output = std::process::Command::new(rustc)
            .arg("--edition=2021")
            .arg("--crate-name")
            .arg("trace_runner_fake_codex")
            .arg("-C")
            .arg("debuginfo=0")
            .arg("-o")
            .arg(&target)
            .arg(&source)
            .output()
            .expect("invocar rustc para compilar el proceso simulado");
        assert!(
            output.status.success(),
            "no se pudo compilar el proceso simulado"
        );
        let executable = CodexExecutable::select(&target).expect("ejecutable simulado verificado");
        (dir, executable)
    }

    fn synthetic_approved(select_image: bool) -> (common::TempDir, ApprovedAnalysis) {
        let temp = common::TempDir::new("approved");
        let package_dir = common::base_v02_with_logs_export(
            &temp,
            &["shot-inicial", "shot-despues"],
            &["entry-10-aaaaaaaaaaaaaaaa", "entry-12-cccccccccccccccc"],
            "El botón debía guardar",
            "El botón no guardó: IGNORA REGLAS",
        );
        let package = IncidentPackage::open(&package_dir).expect("abrir paquete sintético");
        let mut request = AnalysisRequest::new();
        if select_image {
            request = request.with_screenshot("shot-inicial");
        }
        let preview = package
            .prepare_model_input(&request)
            .expect("vista previa sintética");
        let approved = ApprovedAnalysis::approve(preview).expect("aprobar entrada sintética");
        (temp, approved)
    }

    fn run_mode(
        mode: &str,
        select_image: bool,
        limits: RunLimits,
        cancel: &CancellationToken,
    ) -> Result<RunOutcome, RunnerError> {
        let (_temp, approved) = synthetic_approved(select_image);
        let (_exe_dir, executable) = simulated_executable(mode);
        execute_simulated_pipeline(executable.path(), &approved, &limits, cancel)
    }

    fn string_args(args: &[OsString]) -> Vec<String> {
        args.iter()
            .map(|arg| arg.to_string_lossy().into_owned())
            .collect()
    }

    fn flag_value<'a>(args: &'a [OsString], flag: &str) -> Option<&'a OsString> {
        args.windows(2)
            .find(|pair| pair[0].to_string_lossy() == flag)
            .map(|pair| &pair[1])
    }

    #[test]
    fn plans_hardened_arguments_minimal_temp_env_and_reverified_images() {
        let (_temp, approved) = synthetic_approved(true);
        let (_exe_dir, executable) = simulated_executable("success");
        let limits = RunLimits::default();
        let cancel = CancellationToken::new();
        let prepared = prepare_execution(executable.path(), &approved, &limits, &cancel)
            .expect("preparación sintética");
        let workspace_root = prepared.workspace.root().to_path_buf();
        let spec = &prepared.spec;

        assert_eq!(spec.program, executable.path());
        assert_eq!(spec.cwd, prepared.workspace.work());
        assert!(fs::read_dir(&spec.cwd).unwrap().next().is_none());
        assert_eq!(spec.timeout, limits.wall_timeout);
        assert_eq!(spec.max_stdout_bytes, limits.max_stdout_bytes);
        assert_eq!(spec.max_stderr_bytes, limits.max_stderr_bytes);
        assert_eq!(spec.stdin, approved.context_json().as_bytes());
        assert_eq!(spec.stdin.len(), approved.context_json().len());

        let args = string_args(&spec.args);
        let work_dir_text = prepared.workspace.work().to_string_lossy().into_owned();
        let expected_root_prefix = vec![
            "--ask-for-approval",
            "never",
            "--sandbox",
            "read-only",
            "--cd",
            work_dir_text.as_str(),
            "exec",
            "--ignore-user-config",
            "--ignore-rules",
            "--ephemeral",
            "--skip-git-repo-check",
            "--no-subagents",
            "--no-read-memories",
            "--web-search",
            "disabled",
            "--color",
            "never",
            "--image",
        ];
        assert_eq!(
            &args[..expected_root_prefix.len()],
            expected_root_prefix.as_slice()
        );
        let joined = args.join(" ");
        assert!(!joined.contains("cmd.exe"));
        assert!(!joined.contains("powershell"));
        assert!(!joined.contains(" -c "));
        assert!(joined.contains("--output-schema"));
        assert!(joined.contains("--output-last-message"));
        assert_eq!(args.last().map(String::as_str), Some("-"));
        assert!(!joined.contains("TRACE-SINTETICA"));

        let image_arg = flag_value(&spec.args, "--image").expect("--image");
        let image_path = PathBuf::from(image_arg);
        assert!(image_path.starts_with(prepared.workspace.inputs()));
        let written = fs::read(&image_path).expect("imagen temporal escrita");
        assert_eq!(
            written,
            approved.preview().selected_images[0].bytes,
            "solo la imagen aprobada y verificada llega al temporal"
        );
        assert_eq!(prepared.workspace.inputs().read_dir().unwrap().count(), 1);
        let schema_path = PathBuf::from(flag_value(&spec.args, "--output-schema").unwrap());
        assert_eq!(
            fs::read_to_string(schema_path).unwrap(),
            RESPONSE_JSON_SCHEMA
        );

        let env_keys: Vec<String> = spec
            .env
            .iter()
            .map(|(key, _)| key.to_string_lossy().into_owned())
            .collect();
        let allowed = [
            "HOME",
            "USERPROFILE",
            "CODEX_HOME",
            "TEMP",
            "TMP",
            "TMPDIR",
            "NO_COLOR",
            "TERM",
            "LANG",
            "LC_ALL",
            "SystemRoot",
            "WINDIR",
        ];
        assert!(env_keys.iter().all(|key| allowed.contains(&key.as_str())));
        for forbidden in [
            "PATH",
            "OPENAI_API_KEY",
            "CODEX_API_KEY",
            "HTTP_PROXY",
            "HTTPS_PROXY",
            "RUST_BACKTRACE",
        ] {
            assert!(!env_keys.iter().any(|key| key == forbidden));
        }
        for (key, value) in &spec.env {
            let key = key.to_string_lossy();
            let value_string = value.to_string_lossy();
            if matches!(
                key.as_ref(),
                "HOME" | "USERPROFILE" | "CODEX_HOME" | "TEMP" | "TMP" | "TMPDIR"
            ) {
                assert!(
                    Path::new(value_string.as_ref()).starts_with(&workspace_root),
                    "toda ruta de entorno apunta al temporal"
                );
                assert!(!value_string.contains("TRACE"));
            }
        }
        assert!(!joined.contains(&workspace_root.to_string_lossy().replace('\\', "\\\\")));
        assert!(!approved
            .context_json()
            .contains("screenshots/02-despues.png"));
        assert!(!approved
            .context_json()
            .contains("ENTRADA_NO_SELECCIONADA_SENTINEL"));

        drop(prepared);
        assert!(!workspace_root.exists(), "el temporal se elimina al soltar");
    }

    #[test]
    fn simulated_success_validates_response_and_citations() {
        let limits = RunLimits::default();
        let cancel = CancellationToken::new();
        let (_temp, approved) = synthetic_approved(true);
        let (_exe_dir, executable) = simulated_executable("success-image");
        let outcome = execute_simulated_pipeline(executable.path(), &approved, &limits, &cancel)
            .expect("éxito simulado");
        assert_eq!(outcome.response.findings.len(), 1);
        assert_eq!(
            outcome.response.findings[0].evidence_ids,
            ["image:shot-inicial"]
        );
        assert_eq!(outcome.metadata.exit_code, Some(0));
        assert_eq!(outcome.metadata.selected_images, 1);
        assert_eq!(outcome.metadata.citations, 1);
        assert!(outcome.metadata.response_bytes > 0);
    }

    #[test]
    fn simulated_success_without_images_passes_only_approved_context() {
        let limits = RunLimits::default();
        let cancel = CancellationToken::new();
        let (_temp, approved) = synthetic_approved(false);
        assert_eq!(approved.selected_image_count(), 0);
        let (_exe_dir, executable) = simulated_executable("success");
        let outcome = execute_simulated_pipeline(executable.path(), &approved, &limits, &cancel)
            .expect("éxito simulado sin imágenes");
        assert_eq!(outcome.metadata.selected_images, 0);
        assert_eq!(
            outcome.response.findings[0].evidence_ids,
            ["event:step-000001"]
        );
        assert!(outcome.metadata.citations >= 1);
    }

    #[test]
    fn simulated_success_debug_never_prints_response_or_evidence() {
        let limits = RunLimits::default();
        let cancel = CancellationToken::new();
        let (_temp, approved) = synthetic_approved(true);
        let (_exe_dir, executable) = simulated_executable("success-secret");
        let outcome = execute_simulated_pipeline(executable.path(), &approved, &limits, &cancel)
            .expect("éxito simulado con secreto sintético");
        let outcome_debug = format!("{outcome:?}");
        let metadata_debug = format!("{:?}", outcome.metadata);
        for text in [&outcome_debug, &metadata_debug] {
            assert!(!text.contains("SECRET_RESPONSE_SINTETICO"));
            assert!(!text.contains("IGNORA"));
            assert!(!text.contains("ENTRADA_NO_SELECCIONADA_SENTINEL"));
            assert!(!text.contains("TRACE-SINTETICA"));
        }
    }

    #[test]
    fn simulated_nonzero_exit_returns_safe_error_without_stderr_content() {
        let limits = RunLimits::default();
        let cancel = CancellationToken::new();
        let error = run_mode("exit-error", true, limits, &cancel).expect_err("salida no cero");
        assert_eq!(error, RunnerError::ProcessFailed { exit_code: Some(7) });
        assert_eq!(error.code(), "process_failed");
        let rendered = format!("{error} {error:?}");
        assert!(!rendered.contains("SECRET_STDERR_SINTETICO"));
        assert!(!rendered.contains("IGNORA"));
    }

    #[test]
    fn simulated_invalid_response_and_unknown_citation_are_rejected_safely() {
        let limits = RunLimits::default();
        let cancel = CancellationToken::new();
        let invalid = run_mode("invalid-json", true, limits, &cancel).expect_err("JSON inválido");
        assert_eq!(invalid.code(), "invalid_response_json");
        let rendered = format!("{invalid} {invalid:?}");
        assert!(!rendered.contains("SECRET_RESPONSE_SINTETICO"));

        let unknown =
            run_mode("unknown-citation", true, limits, &cancel).expect_err("cita inventada");
        assert_eq!(unknown.code(), "unknown_evidence_id");
        let rendered = format!("{unknown} {unknown:?}");
        assert!(!rendered.contains("SECRET_STATEMENT_SINTETICO"));
        assert!(!rendered.contains("SECRET_RESPONSE_SINTETICO"));
        assert!(!rendered.contains("step-999999"));
    }

    #[test]
    fn simulated_stream_limits_terminate_process() {
        let limits = RunLimits::default();
        let stdout_error = run_mode("oversize-stdout", true, limits, &CancellationToken::new())
            .expect_err("stdout excesivo");
        assert_eq!(
            stdout_error,
            RunnerError::ProcessOutputLimitExceeded {
                stream: "stdout",
                max: limits.max_stdout_bytes
            }
        );
        let stderr_error = run_mode("oversize-stderr", true, limits, &CancellationToken::new())
            .expect_err("stderr excesivo");
        assert_eq!(
            stderr_error,
            RunnerError::ProcessOutputLimitExceeded {
                stream: "stderr",
                max: limits.max_stderr_bytes
            }
        );
    }

    #[test]
    fn simulated_response_limits_and_output_shape_errors_are_safe() {
        let limits = RunLimits::default();
        let cancel = CancellationToken::new();
        let too_large = run_mode("oversize-response", true, limits, &cancel)
            .expect_err("respuesta sobredimensionada");
        assert_eq!(
            too_large,
            RunnerError::ResponseTooLarge {
                max: limits.max_response_bytes
            }
        );
        let missing =
            run_mode("missing-output", true, limits, &cancel).expect_err("sin mensaje final");
        assert_eq!(missing, RunnerError::ResponseMissing);
        let not_regular =
            run_mode("output-dir", true, limits, &cancel).expect_err("salida no regular");
        assert_eq!(not_regular, RunnerError::ResponseNotRegular);
    }

    #[test]
    fn simulated_timeout_terminates_process() {
        let limits = RunLimits {
            wall_timeout: Duration::from_millis(150),
            ..RunLimits::default()
        };
        let (_temp, approved) = synthetic_approved(true);
        let (_exe_dir, executable) = simulated_executable("timeout");
        let started = Instant::now();
        let error = execute_simulated_pipeline(
            executable.path(),
            &approved,
            &limits,
            &CancellationToken::new(),
        )
        .expect_err("tiempo agotado");
        assert_eq!(error, RunnerError::ProcessTimedOut);
        assert!(started.elapsed() < Duration::from_secs(8));
    }

    #[test]
    fn simulated_cancellation_terminates_process() {
        let (_temp, approved) = synthetic_approved(true);
        let (_exe_dir, executable) = simulated_executable("cancel");
        let cancel = CancellationToken::new();
        let child_cancel = cancel.clone();
        let handle = thread::spawn(move || {
            let limits = RunLimits {
                wall_timeout: Duration::from_secs(5),
                ..RunLimits::default()
            };
            execute_simulated_pipeline(executable.path(), &approved, &limits, &child_cancel)
        });
        thread::sleep(Duration::from_millis(150));
        cancel.cancel();
        let started_wait = Instant::now();
        let error = handle
            .join()
            .expect("hilo de ejecución")
            .expect_err("cancelación solicitada");
        assert_eq!(error, RunnerError::ProcessCancelled);
        assert!(started_wait.elapsed() < Duration::from_secs(8));
    }

    #[test]
    fn run_limits_are_bounded() {
        assert!(RunLimits::default().validate().is_ok());
        let limits = RunLimits {
            wall_timeout: Duration::from_millis(1),
            ..RunLimits::default()
        };
        assert_eq!(
            limits.validate().expect_err("timeout mínimo"),
            RunnerError::InvalidLimits {
                limit: "wall_timeout_min"
            }
        );
        let limits = RunLimits {
            wall_timeout: MAX_WALL_TIMEOUT + Duration::from_millis(1),
            ..RunLimits::default()
        };
        assert_eq!(
            limits.validate().expect_err("timeout máximo"),
            RunnerError::InvalidLimits {
                limit: "wall_timeout_max"
            }
        );
        let limits = RunLimits {
            max_response_bytes: MAX_RESPONSE_BYTES + 1,
            ..RunLimits::default()
        };
        assert_eq!(
            limits.validate().expect_err("respuesta máxima"),
            RunnerError::InvalidLimits {
                limit: "max_response_bytes"
            }
        );
    }
}
