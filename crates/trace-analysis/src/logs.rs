//! Validación del contrato `filtered-logs.json` (`trace-incident-logs` v1).

use std::collections::{HashMap, HashSet};

use crate::contract::{
    valid_code, valid_evidence_label, valid_opaque_log_id, valid_original_level, valid_sha256,
    valid_source_id, valid_utc_timestamp, EVIDENCE_KINDS, LOG_LEVELS,
};
use crate::error::AnalysisError;
use crate::limits::{
    HARD_MAX_LOG_MESSAGE_CHARS, LOGS_SCHEMA, LOGS_SCHEMA_VERSION, MAX_LOG_CORRELATIONS_PER_ENTRY,
    MAX_LOG_ENTRIES, SAVED_LOGS_VERSION,
};
use crate::model::{LogsFileRaw, UncertaintyRaw, UncertaintyRecord};
use crate::steps::{ValidatedStepKind, ValidatedSteps};

const HARD_MAX_BYTES_PER_FILE: usize = 16 * 1024 * 1024;
const HARD_MAX_TOTAL_BYTES: usize = 64 * 1024 * 1024;
const HARD_MAX_LINE_BYTES: usize = 256 * 1024;
const HARD_MAX_SOURCES: usize = 64;
const HARD_MAX_PROXIMITY_WINDOW_MS: u64 = 2_000;

/// Entrada de log filtrada ya validada.
#[derive(Debug, Clone)]
pub(crate) struct ValidatedLogEntry {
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
    pub(crate) correlated_evidence: Vec<ValidatedCorrelatedEvidence>,
    pub(crate) correlated_evidence_truncated: bool,
}

#[derive(Debug, Clone)]
pub(crate) struct ValidatedCorrelatedEvidence {
    pub(crate) at_ms: u64,
    pub(crate) kind: String,
    pub(crate) label: Option<String>,
    pub(crate) label_truncated: bool,
    pub(crate) delta_ms: Option<i64>,
    pub(crate) match_kind: Option<String>,
    pub(crate) tie: bool,
}

/// Contenido validado de `filtered-logs.json`.
#[derive(Debug, Clone)]
pub(crate) struct ValidatedLogs {
    pub(crate) session_id: String,
    pub(crate) contract_version: &'static str,
    pub(crate) source_session_sha256: String,
    pub(crate) entries: Vec<ValidatedLogEntry>,
    pub(crate) uncertainty: Vec<UncertaintyRecord>,
}

fn invalid(field: &'static str, reason: &'static str) -> AnalysisError {
    AnalysisError::InvalidFilteredLogsContract { field, reason }
}

fn valid_limit(value: usize, max: usize) -> bool {
    value >= 1 && value <= max
}

fn validate_uncertainty(
    raw: Vec<UncertaintyRaw>,
    step_count: usize,
    selected_ids: &HashSet<&str>,
    entry_ids: &HashSet<&str>,
) -> Result<Vec<UncertaintyRecord>, AnalysisError> {
    let mut out = Vec::with_capacity(raw.len());
    for item in raw {
        if !valid_code(&item.code) {
            return Err(invalid("uncertainty.code", "invalid_code"));
        }
        if let Some(status) = &item.status {
            if !valid_code(status) {
                return Err(invalid("uncertainty.status", "invalid_status"));
            }
        }
        if let Some(index) = item.event_index {
            if index >= step_count {
                return Err(invalid("uncertainty.event_index", "unknown_event"));
            }
        }
        if let Some(screenshot_id) = &item.screenshot_id {
            if !selected_ids.contains(screenshot_id.as_str()) {
                return Err(invalid("uncertainty.screenshot_id", "unknown_screenshot"));
            }
        }
        if let Some(entry_id) = &item.entry_id {
            if !entry_ids.contains(entry_id.as_str()) {
                return Err(invalid("uncertainty.entry_id", "unknown_entry"));
            }
        }
        out.push(UncertaintyRecord {
            code: item.code,
            event_index: item.event_index,
            screenshot_id: item.screenshot_id,
            entry_id: item.entry_id,
            status: item.status,
        });
    }
    Ok(out)
}

/// Valida `filtered-logs.json` contra los pasos ya validados.
pub(crate) fn validate_logs(
    raw: LogsFileRaw,
    steps: &ValidatedSteps,
) -> Result<ValidatedLogs, AnalysisError> {
    if raw.schema != LOGS_SCHEMA || raw.schema_version != LOGS_SCHEMA_VERSION {
        return Err(invalid("schema", "unsupported"));
    }
    if raw.session_id != steps.session_id {
        return Err(invalid("session_id", "session_mismatch"));
    }
    if raw.contract_version != steps.contract_version {
        return Err(invalid("contract_version", "session_mismatch"));
    }
    if !valid_sha256(&raw.source_session_sha256)
        || raw.source_session_sha256 != steps.source_session_sha256
    {
        return Err(invalid("source_session_sha256", "digest_mismatch"));
    }
    if raw.saved_logs_version != SAVED_LOGS_VERSION {
        return Err(invalid("saved_logs_version", "unsupported"));
    }
    if raw.selection.mode != "explicit_saved_entries"
        || !raw.selection.imported_from_saved_logs_only
        || raw.selection.original_log_files_read
        || raw.selection.selected_count != raw.entries.len()
    {
        return Err(invalid("selection", "inconsistent"));
    }
    if !LOG_LEVELS.contains(&raw.policy.filters.minimum_level.as_str()) {
        return Err(invalid("policy.filters.minimum_level", "unsupported"));
    }
    let limits = &raw.policy.limits;
    if !valid_limit(limits.max_bytes_per_file, HARD_MAX_BYTES_PER_FILE)
        || !valid_limit(limits.max_total_bytes, HARD_MAX_TOTAL_BYTES)
        || !valid_limit(limits.max_line_bytes, HARD_MAX_LINE_BYTES)
        || !valid_limit(limits.max_entries, MAX_LOG_ENTRIES)
        || !valid_limit(limits.max_sources, HARD_MAX_SOURCES)
        || !valid_limit(limits.max_message_chars, HARD_MAX_LOG_MESSAGE_CHARS)
    {
        return Err(invalid("policy.limits", "out_of_range"));
    }
    if let Some(window_ms) = raw.policy.proximity_window_ms {
        if window_ms == 0 || window_ms > HARD_MAX_PROXIMITY_WINDOW_MS {
            return Err(invalid("policy.proximity_window_ms", "out_of_range"));
        }
    }
    if raw.trust.policy.is_empty()
        || raw.trust.policy.chars().count() > 1_000
        || raw.trust.correlation_policy != "timestamp_reference_not_causality"
        || raw.trust.untrusted_data_fields.len() > 64
        || raw
            .trust
            .untrusted_data_fields
            .iter()
            .any(|field| field.is_empty() || field.len() > 160)
    {
        return Err(invalid("trust", "invalid_shape"));
    }
    if raw.entries.is_empty() || raw.entries.len() > limits.max_entries {
        return Err(invalid("entries", "invalid_count"));
    }

    let mut timeline_kinds: HashMap<u64, HashSet<&'static str>> = HashMap::new();
    for step in &steps.steps {
        let kind = match &step.kind {
            ValidatedStepKind::Marker { .. } => "marker",
            ValidatedStepKind::Click { .. } => "action",
            ValidatedStepKind::Screenshot { .. } => "screenshot",
            ValidatedStepKind::UiaObservation { .. } => "uia",
        };
        timeline_kinds.entry(step.at_ms).or_default().insert(kind);
    }
    let max_at_ms = steps.steps.last().map(|step| step.at_ms).unwrap_or(0);

    let mut seen_ids: HashSet<String> = HashSet::with_capacity(raw.entries.len());
    let mut entries = Vec::with_capacity(raw.entries.len());
    for entry in raw.entries {
        if !valid_opaque_log_id(&entry.entry_id) || !seen_ids.insert(entry.entry_id.clone()) {
            return Err(invalid("entries.entry_id", "invalid_or_duplicate"));
        }
        if entry.at_ms > max_at_ms {
            return Err(invalid("entries.at_ms", "after_session_end"));
        }
        if !valid_utc_timestamp(&entry.timestamp_utc) {
            return Err(invalid("entries.timestamp_utc", "invalid_timestamp"));
        }
        if entry.timestamp_offset_minutes.unsigned_abs() > 23 * 60 + 59 {
            return Err(invalid("entries.timestamp_offset_minutes", "out_of_range"));
        }
        if !LOG_LEVELS.contains(&entry.level.as_str()) {
            return Err(invalid("entries.level", "unsupported"));
        }
        if !valid_original_level(&entry.original_level) {
            return Err(invalid("entries.original_level", "invalid_level"));
        }
        if !valid_source_id(&entry.source_id) {
            return Err(invalid("entries.source_id", "invalid_source_id"));
        }
        if entry.message.is_empty() || entry.message.chars().count() > limits.max_message_chars {
            return Err(invalid("entries.message", "invalid_length"));
        }
        if entry.correlated_evidence.len() > MAX_LOG_CORRELATIONS_PER_ENTRY {
            return Err(invalid("entries.correlated_evidence", "too_many"));
        }

        let mut correlations = Vec::with_capacity(entry.correlated_evidence.len());
        for correlated in entry.correlated_evidence {
            if !EVIDENCE_KINDS.contains(&correlated.kind.as_str()) {
                return Err(invalid("entries.correlated_evidence.kind", "unsupported"));
            }
            let expected_step_kind = match correlated.kind.as_str() {
                "marker" => "marker",
                "action" => "action",
                "screenshot" => "screenshot",
                "uia" => "uia",
                _ => {
                    return Err(invalid(
                        "entries.correlated_evidence.kind",
                        "unknown_event_reference",
                    ))
                }
            };
            let Some(kinds) = timeline_kinds.get(&correlated.at_ms) else {
                return Err(invalid(
                    "entries.correlated_evidence.at_ms",
                    "unknown_event_reference",
                ));
            };
            if !kinds.contains(expected_step_kind) {
                return Err(invalid(
                    "entries.correlated_evidence.kind",
                    "unknown_event_reference",
                ));
            }
            if let Some(label) = &correlated.label {
                if !valid_evidence_label(label) {
                    return Err(invalid(
                        "entries.correlated_evidence.label",
                        "invalid_length",
                    ));
                }
            }
            match &correlated.match_kind {
                None => {
                    if correlated.delta_ms.is_some() || correlated.tie {
                        return Err(invalid(
                            "entries.correlated_evidence.match_kind",
                            "delta_without_match_kind",
                        ));
                    }
                }
                Some(kind) if kind == "exact" => {
                    if correlated.delta_ms != Some(0) || correlated.tie {
                        return Err(invalid(
                            "entries.correlated_evidence.delta_ms",
                            "invalid_exact_match",
                        ));
                    }
                }
                Some(kind) if kind == "proximity" => {
                    let Some(delta_ms) = correlated.delta_ms else {
                        return Err(invalid(
                            "entries.correlated_evidence.delta_ms",
                            "missing_proximity_delta",
                        ));
                    };
                    let Some(window_ms) = raw.policy.proximity_window_ms else {
                        return Err(invalid(
                            "entries.correlated_evidence.delta_ms",
                            "proximity_without_window",
                        ));
                    };
                    if delta_ms == 0 || delta_ms.unsigned_abs() > window_ms {
                        return Err(invalid(
                            "entries.correlated_evidence.delta_ms",
                            "outside_proximity_window",
                        ));
                    }
                }
                Some(_) => {
                    return Err(invalid(
                        "entries.correlated_evidence.match_kind",
                        "unsupported",
                    ));
                }
            }
            correlations.push(ValidatedCorrelatedEvidence {
                at_ms: correlated.at_ms,
                kind: correlated.kind,
                label: correlated.label,
                label_truncated: correlated.label_truncated,
                delta_ms: correlated.delta_ms,
                match_kind: correlated.match_kind,
                tie: correlated.tie,
            });
        }

        entries.push(ValidatedLogEntry {
            entry_id: entry.entry_id,
            at_ms: entry.at_ms,
            timestamp_utc: entry.timestamp_utc,
            timestamp_offset_minutes: entry.timestamp_offset_minutes,
            level: entry.level,
            original_level: entry.original_level,
            source_id: entry.source_id,
            message: entry.message,
            anonymized: entry.anonymized,
            message_truncated: entry.message_truncated,
            correlated_evidence: correlations,
            correlated_evidence_truncated: entry.correlated_evidence_truncated,
        });
    }

    let selected_ids: HashSet<&str> = steps
        .selected_screenshots
        .iter()
        .map(|item| item.screenshot_id.as_str())
        .collect();
    let entry_ids: HashSet<&str> = entries
        .iter()
        .map(|entry| entry.entry_id.as_str())
        .collect();
    let uncertainty = validate_uncertainty(
        raw.uncertainty,
        steps.steps.len(),
        &selected_ids,
        &entry_ids,
    )?;

    Ok(ValidatedLogs {
        session_id: raw.session_id,
        contract_version: steps.contract_version,
        source_session_sha256: raw.source_session_sha256,
        entries,
        uncertainty,
    })
}
