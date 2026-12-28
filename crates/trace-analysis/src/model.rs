//! Modelos deserializables del contrato real exportado por `trace-incident`.
//!
//! Se usan únicamente como frontera de análisis: todas las estructuras
//! rechazan campos desconocidos y el contenido se valida después en
//! `steps`/`logs`/`package`.

use serde::Deserialize;
use serde_json::Value;

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct ManifestFileRaw {
    pub(crate) manifest_version: String,
    pub(crate) package_schema: String,
    pub(crate) session_id: String,
    pub(crate) contract_version: String,
    pub(crate) source_session_sha256: String,
    pub(crate) files: Vec<ManifestEntryRaw>,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct ManifestEntryRaw {
    pub(crate) path: String,
    pub(crate) media_type: String,
    pub(crate) bytes: u64,
    pub(crate) sha256: String,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct StepsFileRaw {
    pub(crate) schema: String,
    pub(crate) schema_version: String,
    pub(crate) session_id: String,
    pub(crate) contract_version: String,
    pub(crate) source_session_sha256: String,
    pub(crate) instructions_file: String,
    pub(crate) execution: ExecutionRaw,
    pub(crate) trust: TrustRaw,
    pub(crate) steps: Vec<StepRaw>,
    pub(crate) tester_annotations: TesterAnnotationsRaw,
    pub(crate) uncertainty: Vec<UncertaintyRaw>,
    pub(crate) selected_screenshots: Vec<SelectedScreenshotRaw>,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct ExecutionRaw {
    pub(crate) mode: String,
    pub(crate) auto_execute: bool,
    pub(crate) requires_human_authorization: bool,
    pub(crate) coordinate_space: String,
    pub(crate) jump_compatibility: String,
    pub(crate) jump_adapter_required: bool,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct TrustRaw {
    pub(crate) policy: String,
    pub(crate) untrusted_data_fields: Vec<String>,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct StepRaw {
    pub(crate) step_id: String,
    pub(crate) event_index: usize,
    pub(crate) event_id: Option<String>,
    pub(crate) at_ms: u64,
    pub(crate) bug_marked: bool,
    pub(crate) kind: String,
    pub(crate) data: Value,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct MarkerDataRaw {
    pub(crate) marker_kind: String,
    pub(crate) label: String,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct ScreenshotDataRaw {
    pub(crate) screenshot_id: String,
    pub(crate) included_in_package: bool,
    pub(crate) package_path: Option<String>,
    pub(crate) caption: Option<String>,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct ClickDataRaw {
    pub(crate) button: String,
    pub(crate) coordinate_space: String,
    pub(crate) x: u32,
    pub(crate) y: u32,
    pub(crate) target_width: u32,
    pub(crate) target_height: u32,
    pub(crate) hit: String,
    pub(crate) before_screenshot_id: Option<String>,
    pub(crate) after_capture: AfterCaptureRaw,
    pub(crate) uia_observation_id: Option<String>,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct AfterCaptureRaw {
    pub(crate) status: String,
    pub(crate) screenshot_id: Option<String>,
    pub(crate) captured_at_ms: Option<u64>,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct UiaObservationDataRaw {
    pub(crate) click_event_id: String,
    pub(crate) status: String,
    pub(crate) control: Option<UiaControlRaw>,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct UiaControlRaw {
    pub(crate) automation_id: Option<String>,
    pub(crate) control_type: String,
    pub(crate) name: Option<String>,
    pub(crate) name_omitted: Option<String>,
    pub(crate) state: UiaStateRaw,
    pub(crate) rect: UiaRectRaw,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct UiaStateRaw {
    pub(crate) enabled: bool,
    pub(crate) focused: bool,
    pub(crate) selected: bool,
    pub(crate) expanded: Option<bool>,
    pub(crate) checked: Option<bool>,
    pub(crate) offscreen: bool,
    pub(crate) read_only: bool,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct UiaRectRaw {
    pub(crate) x: u32,
    pub(crate) y: u32,
    pub(crate) width: u32,
    pub(crate) height: u32,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct TesterAnnotationsRaw {
    pub(crate) present: bool,
    pub(crate) expected: Option<String>,
    pub(crate) observed: Option<String>,
    pub(crate) bug_markers: Vec<BugMarkerRaw>,
    pub(crate) trust: String,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct BugMarkerRaw {
    pub(crate) event_index: usize,
    pub(crate) at_ms: u64,
    pub(crate) note: String,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct UncertaintyRaw {
    pub(crate) code: String,
    pub(crate) event_index: Option<usize>,
    pub(crate) screenshot_id: Option<String>,
    pub(crate) entry_id: Option<String>,
    pub(crate) status: Option<String>,
    #[allow(dead_code)]
    pub(crate) message: String,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct SelectedScreenshotRaw {
    pub(crate) screenshot_id: String,
    pub(crate) package_path: String,
    pub(crate) width: u32,
    pub(crate) height: u32,
    pub(crate) sha256: String,
    pub(crate) catalog_dimensions_declared: bool,
    pub(crate) catalog_sha256_declared: bool,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct LogsFileRaw {
    pub(crate) schema: String,
    pub(crate) schema_version: String,
    pub(crate) session_id: String,
    pub(crate) contract_version: String,
    pub(crate) source_session_sha256: String,
    pub(crate) saved_logs_version: String,
    pub(crate) selection: LogsSelectionRaw,
    pub(crate) policy: AppliedLogPolicyRaw,
    pub(crate) trust: LogsTrustRaw,
    pub(crate) entries: Vec<LogEntryRaw>,
    pub(crate) uncertainty: Vec<UncertaintyRaw>,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct LogsSelectionRaw {
    pub(crate) mode: String,
    pub(crate) selected_count: usize,
    pub(crate) imported_from_saved_logs_only: bool,
    pub(crate) original_log_files_read: bool,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct AppliedLogPolicyRaw {
    pub(crate) filters: LogFiltersRaw,
    pub(crate) limits: LogLimitsRaw,
    pub(crate) proximity_window_ms: Option<u64>,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct LogFiltersRaw {
    pub(crate) minimum_level: String,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct LogLimitsRaw {
    pub(crate) max_bytes_per_file: usize,
    pub(crate) max_total_bytes: usize,
    pub(crate) max_line_bytes: usize,
    pub(crate) max_entries: usize,
    pub(crate) max_sources: usize,
    pub(crate) max_message_chars: usize,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct LogsTrustRaw {
    pub(crate) policy: String,
    pub(crate) untrusted_data_fields: Vec<String>,
    pub(crate) correlation_policy: String,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct LogEntryRaw {
    pub(crate) entry_id: String,
    pub(crate) at_ms: u64,
    pub(crate) timestamp_utc: String,
    pub(crate) timestamp_offset_minutes: i16,
    pub(crate) level: String,
    pub(crate) original_level: String,
    pub(crate) source_id: String,
    pub(crate) message: String,
    pub(crate) anonymized: bool,
    pub(crate) message_truncated: bool,
    pub(crate) correlated_evidence: Vec<CorrelatedEvidenceRaw>,
    #[serde(default)]
    pub(crate) correlated_evidence_truncated: bool,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct CorrelatedEvidenceRaw {
    pub(crate) at_ms: u64,
    pub(crate) kind: String,
    #[serde(default)]
    pub(crate) label: Option<String>,
    #[serde(default)]
    pub(crate) label_truncated: bool,
    #[serde(default)]
    pub(crate) delta_ms: Option<i64>,
    #[serde(default)]
    pub(crate) match_kind: Option<String>,
    #[serde(default)]
    pub(crate) tie: bool,
}

/// Registro interno de incertidumbre sin mensaje libre.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) struct UncertaintyRecord {
    pub(crate) code: String,
    pub(crate) event_index: Option<usize>,
    pub(crate) screenshot_id: Option<String>,
    pub(crate) entry_id: Option<String>,
    pub(crate) status: Option<String>,
}
