//! Lógica del backend para el análisis con IA de paquetes exportados.
//!
//! Toda la entrada del frontend se reduce a tokens opacos, selecciones por ID,
//! el texto de contexto confirmado y metadatos acotados de proveedor. Las
//! rutas del paquete, las vistas previas preparadas y los informes viven solo
//! en memoria del backend. El ejecutor es inyectable para probar el flujo
//! completo sin invocar modelos reales.

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::{Arc, Mutex, MutexGuard};

use serde::{Deserialize, Serialize};
use trace_analysis::{
    AnalysisRequest, IncidentPackage, LogEntryCandidate, ModelInputPreview, ModelResponse,
    ScreenshotCandidate,
};
use trace_cli::{CliTool, DiscoveryRequest, MAX_EXPLICIT_LOCATIONS};
use trace_report::{build_report, AiReport, ProviderMetadata};
#[cfg(test)]
use trace_runner::ProcessFailureDiagnostic;
use trace_runner::{
    validate_claude_model, ApprovedAnalysis, CancellationToken, ClaudeEffort, ClaudeExecutable,
    ClaudeRunner, RunLimits, RunnerError,
};

use crate::cli_discovery::CliDiscoveryManager;
use crate::incident::logic::ExportedPackageRef;

pub(crate) const PROVIDER_CLAUDE: &str = "claude_code";
pub(crate) const PROVIDER_CODEX: &str = "codex";
pub(crate) const PROVIDER_OPENCODE: &str = "opencode";

pub(crate) const ERROR_SESSION_MISMATCH: &str = "analysis_session_mismatch";
pub(crate) const ERROR_PREVIEW_MISSING: &str = "analysis_preview_missing";
pub(crate) const ERROR_CONTEXT_MISMATCH: &str = "analysis_context_mismatch";
pub(crate) const ERROR_BUSY: &str = "analysis_busy";
pub(crate) const ERROR_PROVIDER_UNAVAILABLE: &str = "analysis_provider_unavailable";
pub(crate) const ERROR_REPORT_MISSING: &str = "analysis_report_missing";

pub(crate) const REASON_CLAUDE_NOT_DETECTED: &str = "claude_not_detected";
pub(crate) const REASON_NATIVE_NOT_FOUND: &str = "native_executable_not_found";
pub(crate) const REASON_DETECTION_FAILED: &str = "provider_detection_failed";
pub(crate) const REASON_CODEX_BLOCKED: &str = "restricted_mode_unavailable";
pub(crate) const REASON_OPENCODE_UNSUPPORTED: &str = "provider_not_supported";

const CLAUDE_DESCRIPTION: &str =
    "Ejecuta Claude Code CLI con las opciones restringidas verificadas por trace-runner. Procesa el contexto y las imágenes fuera de este equipo y requiere una sesión de Claude ya configurada en el sistema.";
const CODEX_DESCRIPTION: &str =
    "Codex CLI está bloqueado en esta versión: no existe un modo restringido verificado sin herramientas.";
const OPENCODE_DESCRIPTION: &str =
    "OpenCode no tiene un modo CLI restringido documentado y no se ejecuta desde TRACE.";

/// Petición explícita de selección para la vista previa.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct AnalysisRequestPayload {
    pub(crate) selected_screenshots: Vec<String>,
    pub(crate) selected_log_entries: Vec<String>,
}

impl AnalysisRequestPayload {
    fn to_analysis_request(&self) -> AnalysisRequest {
        AnalysisRequest {
            selected_screenshots: self.selected_screenshots.clone(),
            selected_log_entries: self.selected_log_entries.clone(),
        }
    }
}

/// Envío para preparar la vista previa de un paquete exportado.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub(crate) struct PrepareAnalysisSubmission {
    pub(crate) session_id: String,
    pub(crate) request: AnalysisRequestPayload,
}

/// Envío confirmado para ejecutar el análisis.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub(crate) struct RunAnalysisSubmission {
    pub(crate) session_id: String,
    pub(crate) provider_id: String,
    pub(crate) request: AnalysisRequestPayload,
    pub(crate) context_json: String,
    #[serde(default)]
    pub(crate) model: Option<String>,
    #[serde(default)]
    pub(crate) effort: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub(crate) struct ScreenshotCandidateView {
    pub(crate) screenshot_id: String,
    pub(crate) package_path: String,
    pub(crate) width: u32,
    pub(crate) height: u32,
    pub(crate) sha256: String,
    pub(crate) bytes: u64,
}

impl From<&ScreenshotCandidate> for ScreenshotCandidateView {
    fn from(candidate: &ScreenshotCandidate) -> Self {
        Self {
            screenshot_id: candidate.screenshot_id.clone(),
            package_path: candidate.package_path.clone(),
            width: candidate.width,
            height: candidate.height,
            sha256: candidate.sha256.clone(),
            bytes: candidate.bytes,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub(crate) struct LogEntryCandidateView {
    pub(crate) entry_id: String,
    pub(crate) at_ms: u64,
    pub(crate) timestamp_utc: String,
    pub(crate) level: String,
    pub(crate) source_id: String,
    pub(crate) correlated_evidence_count: usize,
}

impl From<&LogEntryCandidate> for LogEntryCandidateView {
    fn from(candidate: &LogEntryCandidate) -> Self {
        Self {
            entry_id: candidate.entry_id.clone(),
            at_ms: candidate.at_ms,
            timestamp_utc: candidate.timestamp_utc.clone(),
            level: candidate.level.clone(),
            source_id: candidate.source_id.clone(),
            correlated_evidence_count: candidate.correlated_evidence_count,
        }
    }
}

/// Catálogos de capturas y logs del paquete exportado, sin rutas ni mensajes.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub(crate) struct AnalysisPackageView {
    pub(crate) session_id: String,
    pub(crate) contract_version: String,
    pub(crate) screenshots: Vec<ScreenshotCandidateView>,
    pub(crate) log_entries: Vec<LogEntryCandidateView>,
}

/// Proveedor disponible o no para la UI; los motivos son códigos estáticos.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct AnalysisProviderView {
    pub(crate) id: &'static str,
    pub(crate) name: &'static str,
    pub(crate) description: &'static str,
    pub(crate) external_processing: Option<bool>,
    pub(crate) available: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(crate) unavailable_reason: Option<&'static str>,
}

impl AnalysisProviderView {
    fn claude(availability: Result<(), &'static str>) -> Self {
        let unavailable_reason = availability.err();
        Self {
            id: PROVIDER_CLAUDE,
            name: "Claude Code",
            description: CLAUDE_DESCRIPTION,
            external_processing: Some(true),
            available: unavailable_reason.is_none(),
            unavailable_reason,
        }
    }

    fn codex() -> Self {
        Self {
            id: PROVIDER_CODEX,
            name: "Codex CLI",
            description: CODEX_DESCRIPTION,
            external_processing: Some(true),
            available: false,
            unavailable_reason: Some(REASON_CODEX_BLOCKED),
        }
    }

    fn opencode() -> Self {
        Self {
            id: PROVIDER_OPENCODE,
            name: "OpenCode",
            description: OPENCODE_DESCRIPTION,
            external_processing: Some(true),
            available: false,
            unavailable_reason: Some(REASON_OPENCODE_UNSUPPORTED),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub(crate) struct SelectedImageMetaView {
    pub(crate) evidence_id: String,
    pub(crate) screenshot_id: String,
    pub(crate) package_path: String,
    pub(crate) media_type: &'static str,
    pub(crate) width: u32,
    pub(crate) height: u32,
    pub(crate) sha256: String,
}

/// Vista previa entregada a la UI: contexto, texto exacto y metadatos sin PNG.
#[derive(Debug, Clone, Serialize)]
pub(crate) struct AnalysisPreviewView {
    pub(crate) context: serde_json::Value,
    pub(crate) context_json: String,
    pub(crate) selected_images: Vec<SelectedImageMetaView>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub(crate) struct AnalysisReportInfoView {
    pub(crate) available: bool,
    pub(crate) session_id: String,
    pub(crate) context_sha256: String,
    pub(crate) manifest_sha256: String,
    pub(crate) markdown_file_name: &'static str,
    pub(crate) json_file_name: &'static str,
    pub(crate) markdown_bytes: usize,
    pub(crate) json_bytes: usize,
}

/// Respuesta validada y disponibilidad del informe para guardarlo aparte.
#[derive(Debug, Clone, Serialize)]
pub(crate) struct AnalysisRunView {
    pub(crate) response: ModelResponse,
    pub(crate) report: AnalysisReportInfoView,
}

/// Metadatos del informe publicado junto al paquete; nunca incluye rutas.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub(crate) struct PublishedReportView {
    pub(crate) directory_name: String,
    pub(crate) markdown_file_name: &'static str,
    pub(crate) json_file_name: &'static str,
    pub(crate) markdown_sha256: String,
    pub(crate) json_sha256: String,
    pub(crate) markdown_bytes: usize,
    pub(crate) json_bytes: usize,
}

struct PreparedState {
    request: AnalysisRequest,
    context_json: String,
    preview: ModelInputPreview,
}

struct StoredReport {
    report: AiReport,
    session_id: String,
}

struct ActiveRun {
    run_id: u64,
    package_token: String,
    bundle_token: String,
    cancel: CancellationToken,
}

#[derive(Default)]
struct AnalysisState {
    prepared: HashMap<String, PreparedState>,
    reports: HashMap<String, StoredReport>,
    active: Option<ActiveRun>,
    next_run_id: u64,
    provider_locations: Vec<PathBuf>,
}

/// Estado compartido en memoria del backend de análisis.
#[derive(Clone, Default)]
pub(crate) struct AnalysisManager {
    inner: Arc<Mutex<AnalysisState>>,
}

impl AnalysisManager {
    fn lock(&self) -> MutexGuard<'_, AnalysisState> {
        self.inner
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
    }

    /// Recuerda ubicaciones elegidas por el usuario en Configuración para
    /// resolver el ejecutable de Claude. Nunca salen del backend.
    pub(crate) fn remember_provider_locations(&self, locations: &[PathBuf]) {
        let mut guard = self.lock();
        for location in locations {
            if guard.provider_locations.len() >= MAX_EXPLICIT_LOCATIONS {
                break;
            }
            if !guard.provider_locations.contains(location) {
                guard.provider_locations.push(location.clone());
            }
        }
    }

    pub(crate) fn provider_locations_snapshot(&self) -> Vec<PathBuf> {
        self.lock().provider_locations.clone()
    }

    fn store_prepared(
        &self,
        token: &str,
        request: AnalysisRequest,
        context_json: String,
        preview: ModelInputPreview,
    ) -> Result<(), String> {
        let mut guard = self.lock();
        if guard
            .active
            .as_ref()
            .is_some_and(|active| active.package_token == token)
        {
            return Err(ERROR_BUSY.to_owned());
        }
        guard.prepared.insert(
            token.to_owned(),
            PreparedState {
                request,
                context_json,
                preview,
            },
        );
        guard.reports.remove(token);
        Ok(())
    }

    fn begin_verified_run(
        &self,
        package: &ExportedPackageRef,
        request: &AnalysisRequestPayload,
        context_json: &str,
    ) -> Result<(u64, CancellationToken, ModelInputPreview), String> {
        let mut guard = self.lock();
        if guard.active.is_some() {
            return Err(ERROR_BUSY.to_owned());
        }
        let prepared = guard
            .prepared
            .get(&package.token)
            .ok_or_else(|| ERROR_PREVIEW_MISSING.to_owned())?;
        if prepared.request.selected_screenshots != request.selected_screenshots
            || prepared.request.selected_log_entries != request.selected_log_entries
            || prepared.context_json != context_json
        {
            return Err(ERROR_CONTEXT_MISMATCH.to_owned());
        }
        let preview = clone_preview(&prepared.preview);
        guard.next_run_id = guard.next_run_id.saturating_add(1);
        let run_id = guard.next_run_id;
        let cancel = CancellationToken::new();
        guard.active = Some(ActiveRun {
            run_id,
            package_token: package.token.clone(),
            bundle_token: package.bundle_token.clone(),
            cancel: cancel.clone(),
        });
        Ok((run_id, cancel, preview))
    }

    fn finish_run(&self, run_id: u64) {
        let mut guard = self.lock();
        if guard
            .active
            .as_ref()
            .is_some_and(|active| active.run_id == run_id)
        {
            guard.active = None;
        }
    }

    fn store_report(&self, package: &ExportedPackageRef, report: AiReport) -> bool {
        let mut guard = self.lock();
        guard.reports.insert(
            package.token.clone(),
            StoredReport {
                session_id: package.session_id.clone(),
                report,
            },
        );
        true
    }

    fn report_snapshot(&self, token: &str, session_id: &str) -> Option<AiReport> {
        let guard = self.lock();
        let stored = guard.reports.get(token)?;
        if stored.session_id != session_id {
            return None;
        }
        Some(stored.report.clone())
    }

    /// Cancela el análisis activo si pertenece al paquete o sesión indicados.
    /// Un token vacío cancela cualquier trabajo activo.
    pub(crate) fn cancel_active(&self, token: &str) -> bool {
        let guard = self.lock();
        let Some(active) = guard.active.as_ref() else {
            return false;
        };
        if token.is_empty() || active.package_token == token || active.bundle_token == token {
            active.cancel.cancel();
            true
        } else {
            false
        }
    }

    pub(crate) fn cancel_for_bundle(&self, bundle_token: &str) -> bool {
        let guard = self.lock();
        if let Some(active) = guard.active.as_ref() {
            if active.bundle_token == bundle_token {
                active.cancel.cancel();
                return true;
            }
        }
        false
    }

    pub(crate) fn cancel_all(&self) {
        let guard = self.lock();
        if let Some(active) = guard.active.as_ref() {
            active.cancel.cancel();
        }
    }

    /// Invalida tokens de paquetes cerrados: cancela si están activos y borra
    /// vistas previas e informes asociados.
    pub(crate) fn invalidate_tokens(&self, tokens: &[String]) {
        let mut guard = self.lock();
        if let Some(active) = guard.active.as_ref() {
            if tokens.contains(&active.package_token) {
                active.cancel.cancel();
            }
        }
        for token in tokens {
            guard.prepared.remove(token);
            guard.reports.remove(token);
        }
    }
}

fn clone_preview(preview: &ModelInputPreview) -> ModelInputPreview {
    ModelInputPreview {
        context: preview.context.clone(),
        selected_images: preview.selected_images.clone(),
    }
}

/// Resultado acotado de un ejecutor de análisis con su atribución real.
pub(crate) struct AnalysisExecution {
    pub(crate) response: ModelResponse,
    pub(crate) provider_id: &'static str,
    pub(crate) model: Option<String>,
}

/// Ejecutor inyectable del análisis aprobado.
pub(crate) trait AnalysisExecutor: Send + Sync {
    /// Proveedor estático que el ejecutor implementa y declara en el informe.
    fn provider_id(&self) -> &'static str;

    fn execute(
        &self,
        approved: ApprovedAnalysis,
        model: Option<&str>,
        effort: Option<ClaudeEffort>,
        cancel: &CancellationToken,
    ) -> Result<AnalysisExecution, RunnerError>;
}

/// Ejecutor de producción: construye `ClaudeRunner` y llama a `run` en el hilo
/// bloqueante del comando.
pub(crate) struct ClaudeProcessExecutor {
    executable: ClaudeExecutable,
    #[cfg(test)]
    process_failure: Mutex<Option<ProcessFailureDiagnostic>>,
}

impl ClaudeProcessExecutor {
    pub(crate) fn new(executable: ClaudeExecutable) -> Self {
        Self {
            executable,
            #[cfg(test)]
            process_failure: Mutex::new(None),
        }
    }

    /// Diagnóstico seguro del último fallo del proceso principal, si existe.
    #[cfg(test)]
    pub(crate) fn process_failure_diagnostic(&self) -> Option<ProcessFailureDiagnostic> {
        *self
            .process_failure
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
    }
}

impl AnalysisExecutor for ClaudeProcessExecutor {
    fn provider_id(&self) -> &'static str {
        PROVIDER_CLAUDE
    }

    fn execute(
        &self,
        approved: ApprovedAnalysis,
        model: Option<&str>,
        effort: Option<ClaudeEffort>,
        cancel: &CancellationToken,
    ) -> Result<AnalysisExecution, RunnerError> {
        let mut runner = ClaudeRunner::new(self.executable.clone());
        if let Some(model) = model {
            runner = runner.with_model(model)?;
        }
        if let Some(effort) = effort {
            runner = runner.with_effort(effort);
        }
        let limits = RunLimits::default();
        let outcome = {
            #[cfg(test)]
            {
                *self
                    .process_failure
                    .lock()
                    .unwrap_or_else(|poisoned| poisoned.into_inner()) = None;
                match runner.run_with_diagnostic(&approved, &limits, cancel) {
                    Ok(outcome) => Ok(outcome),
                    Err(failure) => {
                        if let Some(diagnostic) = failure.process_failure() {
                            *self
                                .process_failure
                                .lock()
                                .unwrap_or_else(|poisoned| poisoned.into_inner()) =
                                Some(diagnostic);
                        }
                        Err(failure.into_error())
                    }
                }
            }
            #[cfg(not(test))]
            {
                runner.run(&approved, &limits, cancel)
            }
        }?;
        Ok(AnalysisExecution {
            response: outcome.response,
            provider_id: PROVIDER_CLAUDE,
            model: model.map(str::to_owned),
        })
    }
}

/// Abre el paquete exportado con `IncidentPackage::open` y entrega catálogos.
pub(crate) fn open_package_view(
    package: &ExportedPackageRef,
) -> Result<AnalysisPackageView, String> {
    let incident = IncidentPackage::open(&package.path).map_err(|error| error.code().to_owned())?;
    if incident.session_id() != package.session_id {
        return Err(ERROR_SESSION_MISMATCH.to_owned());
    }
    Ok(AnalysisPackageView {
        session_id: incident.session_id().to_owned(),
        contract_version: incident.contract_version().to_owned(),
        screenshots: incident
            .screenshot_candidates()
            .iter()
            .map(ScreenshotCandidateView::from)
            .collect(),
        log_entries: incident
            .log_entry_candidates()
            .iter()
            .map(LogEntryCandidateView::from)
            .collect(),
    })
}

/// Prepara la vista previa y guarda una copia en memoria para la ejecución.
pub(crate) fn prepare_preview(
    manager: &AnalysisManager,
    package: &ExportedPackageRef,
    submission: &PrepareAnalysisSubmission,
) -> Result<AnalysisPreviewView, String> {
    if submission.session_id != package.session_id {
        return Err(ERROR_SESSION_MISMATCH.to_owned());
    }
    let incident = IncidentPackage::open(&package.path).map_err(|error| error.code().to_owned())?;
    if incident.session_id() != package.session_id {
        return Err(ERROR_SESSION_MISMATCH.to_owned());
    }
    let request = submission.request.to_analysis_request();
    let preview = incident
        .prepare_model_input(&request)
        .map_err(|error| error.code().to_owned())?;
    let context_json = preview
        .context_json()
        .map_err(|error| error.code().to_owned())?;
    let context =
        serde_json::to_value(&preview.context).map_err(|_| "serialization_error".to_owned())?;
    let selected_images = preview
        .selected_images
        .iter()
        .map(|image| SelectedImageMetaView {
            evidence_id: image.evidence_id.clone(),
            screenshot_id: image.screenshot_id.clone(),
            package_path: image.package_path.clone(),
            media_type: image.media_type,
            width: image.width,
            height: image.height,
            sha256: image.sha256.clone(),
        })
        .collect();
    manager.store_prepared(&package.token, request, context_json.clone(), preview)?;
    Ok(AnalysisPreviewView {
        context,
        context_json,
        selected_images,
    })
}

struct RunCleanup<'a> {
    manager: &'a AnalysisManager,
    run_id: u64,
}

impl Drop for RunCleanup<'_> {
    fn drop(&mut self) {
        self.manager.finish_run(self.run_id);
    }
}

fn validate_run_fields(
    package: &ExportedPackageRef,
    submission: &RunAnalysisSubmission,
    expected_provider: &'static str,
) -> Result<Option<ClaudeEffort>, String> {
    if submission.session_id != package.session_id {
        return Err(ERROR_SESSION_MISMATCH.to_owned());
    }
    if submission.provider_id != expected_provider {
        return Err(ERROR_PROVIDER_UNAVAILABLE.to_owned());
    }
    match expected_provider {
        PROVIDER_CLAUDE => {
            if let Some(model) = submission.model.as_deref() {
                validate_claude_model(model).map_err(|error| error.code().to_owned())?;
            }
            match submission.effort.as_deref() {
                Some(value) => ClaudeEffort::parse(value)
                    .map(Some)
                    .map_err(|error| error.code().to_owned()),
                None => Ok(None),
            }
        }
        PROVIDER_OPENCODE => {
            if submission.model.is_some() {
                return Err("invalid_model".to_owned());
            }
            if submission.effort.is_some() {
                return Err("invalid_effort".to_owned());
            }
            Ok(None)
        }
        _ => Err(ERROR_PROVIDER_UNAVAILABLE.to_owned()),
    }
}

/// Comprueba campos, disponibilidad del slot y coincidencia exacta con la
/// vista previa preparada antes de resolver o ejecutar ningún proceso.
pub(crate) fn validate_confirmed_submission(
    manager: &AnalysisManager,
    package: &ExportedPackageRef,
    submission: &RunAnalysisSubmission,
) -> Result<(), String> {
    validate_confirmed_submission_for_provider(manager, package, submission, PROVIDER_CLAUDE)
}

/// Variante interna que permite a las pruebas del backend usar el ejecutor
/// local de un proveedor sin abrir el comando de producción a otros proveedores.
pub(crate) fn validate_confirmed_submission_for_provider(
    manager: &AnalysisManager,
    package: &ExportedPackageRef,
    submission: &RunAnalysisSubmission,
    expected_provider: &'static str,
) -> Result<(), String> {
    validate_run_fields(package, submission, expected_provider)?;
    let guard = manager.lock();
    if guard.active.is_some() {
        return Err(ERROR_BUSY.to_owned());
    }
    let prepared = guard
        .prepared
        .get(&package.token)
        .ok_or_else(|| ERROR_PREVIEW_MISSING.to_owned())?;
    if prepared.request.selected_screenshots != submission.request.selected_screenshots
        || prepared.request.selected_log_entries != submission.request.selected_log_entries
        || prepared.context_json != submission.context_json
    {
        return Err(ERROR_CONTEXT_MISMATCH.to_owned());
    }
    Ok(())
}

/// Valida la confirmación, aprueba la entrada, ejecuta el analizador inyectado
/// y construye el informe con `trace-report`.
pub(crate) fn run_analysis_core(
    manager: &AnalysisManager,
    package: &ExportedPackageRef,
    submission: &RunAnalysisSubmission,
    executor: &dyn AnalysisExecutor,
) -> Result<AnalysisRunView, String> {
    let expected_provider = executor.provider_id();
    let effort = validate_run_fields(package, submission, expected_provider)?;

    let (run_id, cancel, preview) =
        manager.begin_verified_run(package, &submission.request, &submission.context_json)?;
    let _cleanup = RunCleanup { manager, run_id };

    let report_preview = clone_preview(&preview);
    let approved = ApprovedAnalysis::approve(preview).map_err(|error| error.code().to_owned())?;
    let execution = executor
        .execute(approved, submission.model.as_deref(), effort, &cancel)
        .map_err(|error| error.code().to_owned())?;
    if execution.provider_id != expected_provider || execution.provider_id != submission.provider_id
    {
        return Err(ERROR_PROVIDER_UNAVAILABLE.to_owned());
    }

    let response_json =
        serde_json::to_string(&execution.response).map_err(|_| "serialization_error".to_owned())?;
    let mut provider = ProviderMetadata::new(execution.provider_id);
    if let Some(model) = execution.model.as_deref() {
        provider = provider.with_model(model);
    }
    let report = build_report(&report_preview, &response_json, &provider)
        .map_err(|error| error.code().to_owned())?;

    let report_info = AnalysisReportInfoView {
        available: true,
        session_id: report.session_id().to_owned(),
        context_sha256: report.context_sha256().to_owned(),
        manifest_sha256: report.manifest_sha256().to_owned(),
        markdown_file_name: trace_report::MARKDOWN_FILE,
        json_file_name: trace_report::JSON_FILE,
        markdown_bytes: report.markdown().len(),
        json_bytes: report.json().len(),
    };
    let _ = manager.store_report(package, report);
    Ok(AnalysisRunView {
        response: execution.response,
        report: report_info,
    })
}

/// Publica explícitamente el informe junto al paquete exportado por token.
pub(crate) fn save_report(
    manager: &AnalysisManager,
    package: &ExportedPackageRef,
) -> Result<PublishedReportView, String> {
    let report = manager
        .report_snapshot(&package.token, &package.session_id)
        .ok_or_else(|| ERROR_REPORT_MISSING.to_owned())?;
    let published = report
        .write_beside_package(&package.path)
        .map_err(|error| error.code().to_owned())?;
    Ok(PublishedReportView {
        directory_name: published.directory_name,
        markdown_file_name: trace_report::MARKDOWN_FILE,
        json_file_name: trace_report::JSON_FILE,
        markdown_sha256: published.markdown_sha256,
        json_sha256: published.json_sha256,
        markdown_bytes: published.markdown_bytes,
        json_bytes: published.json_bytes,
    })
}

/// Resuelve un ejecutable nativo de Claude a partir de `trace-cli` y de las
/// ubicaciones elegidas por el usuario en Configuración.
pub(crate) fn resolve_claude_executable(
    analysis: &AnalysisManager,
    cli: &CliDiscoveryManager,
) -> Result<ClaudeExecutable, &'static str> {
    resolve_claude_executable_with_request(analysis, cli, DiscoveryRequest::from_process_env())
}

/// Variante determinista del resolvedor para pruebas con entorno controlado.
pub(crate) fn resolve_claude_executable_with_request(
    analysis: &AnalysisManager,
    cli: &CliDiscoveryManager,
    base_request: DiscoveryRequest,
) -> Result<ClaudeExecutable, &'static str> {
    let mut locations = analysis.provider_locations_snapshot();
    for location in cli.explicit_locations_snapshot() {
        if locations.len() >= MAX_EXPLICIT_LOCATIONS {
            break;
        }
        if !locations.contains(&location) {
            locations.push(location);
        }
    }
    locations.truncate(MAX_EXPLICIT_LOCATIONS);
    let request = base_request.with_explicit_locations(locations);
    let discovery = trace_cli::discover(&request).map_err(|_| REASON_DETECTION_FAILED)?;
    let Some(tool) = discovery.report().tool(CliTool::ClaudeCode) else {
        return Err(REASON_CLAUDE_NOT_DETECTED);
    };
    if tool.candidates.is_empty() {
        return Err(REASON_CLAUDE_NOT_DETECTED);
    }
    for candidate in &tool.candidates {
        let Some(path) = discovery.candidate_path(&candidate.candidate_id) else {
            continue;
        };
        if let Ok(executable) = ClaudeExecutable::select(path) {
            return Ok(executable);
        }
    }
    Err(REASON_NATIVE_NOT_FOUND)
}

/// Lista de proveedores con Claude habilitado solo si hay un ejecutable
/// nativo verificado; Codex y OpenCode se muestran bloqueados con motivo.
pub(crate) fn provider_views_with_availability(
    claude_availability: Result<(), &'static str>,
) -> Vec<AnalysisProviderView> {
    vec![
        AnalysisProviderView::claude(claude_availability),
        AnalysisProviderView::codex(),
        AnalysisProviderView::opencode(),
    ]
}

/// Resuelve la disponibilidad del proveedor Claude para la UI.
pub(crate) fn claude_availability(
    analysis: &AnalysisManager,
    cli: &CliDiscoveryManager,
) -> Result<(), &'static str> {
    resolve_claude_executable(analysis, cli).map(|_| ())
}

/// Variante determinista de la disponibilidad para pruebas.
#[cfg(test)]
pub(crate) fn claude_availability_with_request(
    analysis: &AnalysisManager,
    cli: &CliDiscoveryManager,
    base_request: DiscoveryRequest,
) -> Result<(), &'static str> {
    resolve_claude_executable_with_request(analysis, cli, base_request).map(|_| ())
}
