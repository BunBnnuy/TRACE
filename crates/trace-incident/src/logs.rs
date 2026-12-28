//! Lectura y validación defensiva de la selección guardada en `logs.json`.
//!
//! Solo se consume el archivo guardado junto al paquete local; nunca se
//! releen los archivos de log originales ni se aceptan rutas del llamador. La
//! validación replica el contrato de `src-tauri/src/logs` y vuelve a aplicar
//! `trace-logs::sanitize_message` a mensajes y etiquetas antes de exportar.

use std::collections::HashSet;
use std::path::Path;

use serde::Deserialize;
use trace_logs::{
    sanitize_message, AppliedLogPolicy, ExplicitTimestamp, LogPreviewEntry, ProximityWindow,
    HARD_MAX_ENTRIES, MAX_EVIDENCE_LABEL_CHARS,
};

use crate::error::IncidentError;
use crate::fs_safe::{read_regular_file_within, SafeReadError};
use crate::limits::{
    MAX_LOG_ENTRY_ID_CHARS, MAX_SAVED_CORRELATIONS_PER_ENTRY, MAX_SAVED_LOGS_BYTES,
    MAX_SELECTED_LOG_ENTRIES, SAVED_LOGS_VERSION,
};

pub(crate) const LOGS_FILE_NAME: &str = "logs.json";

/// Selección ya validada y re-saneada de entradas guardadas de `logs.json`.
#[derive(Debug, Clone)]
pub(crate) struct SelectedLogs {
    pub(crate) policy: AppliedLogPolicy,
    pub(crate) entries: Vec<LogPreviewEntry>,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct SavedLogsFile {
    log_selection_version: String,
    session_id: String,
    session_sha256: String,
    policy: AppliedLogPolicy,
    entries: Vec<LogPreviewEntry>,
}

fn valid_opaque_entry_id(value: &str) -> bool {
    if value.is_empty()
        || value.len() > MAX_LOG_ENTRY_ID_CHARS
        || !value.is_ascii()
        || !value.as_bytes()[0].is_ascii_alphanumeric()
        || value.contains("..")
    {
        return false;
    }
    value
        .bytes()
        .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_' | b'.'))
}

fn valid_source_id(value: &str) -> bool {
    let Some(number) = value.strip_prefix("source-") else {
        return false;
    };
    !number.is_empty() && number.len() <= 4 && number.bytes().all(|byte| byte.is_ascii_digit())
}

fn validate_saved_content(
    policy: &AppliedLogPolicy,
    entries: &mut [LogPreviewEntry],
    duration_ms: u64,
) -> Result<(), IncidentError> {
    policy
        .limits
        .validate()
        .map_err(|_| IncidentError::InvalidSavedLogs {
            field: "policy.limits",
            reason: "invalid_limits",
        })?;
    if let Some(window_ms) = policy.proximity_window_ms {
        ProximityWindow::new(window_ms).map_err(|_| IncidentError::InvalidSavedLogs {
            field: "policy.proximity_window_ms",
            reason: "invalid_proximity_window",
        })?;
    }
    if entries.is_empty() {
        return Err(IncidentError::InvalidSavedLogs {
            field: "entries",
            reason: "empty_entries",
        });
    }
    if entries.len() > HARD_MAX_ENTRIES || entries.len() > policy.limits.max_entries {
        return Err(IncidentError::InvalidSavedLogs {
            field: "entries",
            reason: "too_many_entries",
        });
    }

    let mut seen = HashSet::with_capacity(entries.len());
    for entry in entries {
        if !valid_opaque_entry_id(&entry.entry_id) {
            return Err(IncidentError::InvalidSavedLogs {
                field: "entries.entry_id",
                reason: "invalid_entry_id",
            });
        }
        if !seen.insert(entry.entry_id.clone()) {
            return Err(IncidentError::InvalidSavedLogs {
                field: "entries.entry_id",
                reason: "duplicate_entry_id",
            });
        }
        if !valid_source_id(&entry.source_id) {
            return Err(IncidentError::InvalidSavedLogs {
                field: "entries.source_id",
                reason: "invalid_source_id",
            });
        }
        if entry.at_ms > duration_ms {
            return Err(IncidentError::InvalidSavedLogs {
                field: "entries.at_ms",
                reason: "after_session_end",
            });
        }
        if entry.timestamp_offset_minutes.unsigned_abs() > 23 * 60 + 59 {
            return Err(IncidentError::InvalidSavedLogs {
                field: "entries.timestamp_offset_minutes",
                reason: "invalid_offset",
            });
        }
        if entry.original_level.is_empty()
            || entry.original_level.len() > 32
            || !entry
                .original_level
                .bytes()
                .all(|byte| byte.is_ascii_alphanumeric())
        {
            return Err(IncidentError::InvalidSavedLogs {
                field: "entries.original_level",
                reason: "invalid_original_level",
            });
        }
        if !entry.timestamp_utc.ends_with('Z')
            || ExplicitTimestamp::parse(entry.timestamp_utc.clone()).is_err()
        {
            return Err(IncidentError::InvalidSavedLogs {
                field: "entries.timestamp_utc",
                reason: "invalid_timestamp_utc",
            });
        }

        let sanitized = sanitize_message(&entry.message, policy.limits.max_message_chars);
        entry.message = sanitized.text;
        entry.anonymized |= sanitized.anonymized;
        entry.message_truncated |= sanitized.truncated;
        if entry.message.is_empty() {
            return Err(IncidentError::InvalidSavedLogs {
                field: "entries.message",
                reason: "empty_message",
            });
        }

        if entry.correlated_evidence.len() > MAX_SAVED_CORRELATIONS_PER_ENTRY {
            return Err(IncidentError::InvalidSavedLogs {
                field: "entries.correlated_evidence",
                reason: "too_many_correlations",
            });
        }
        for correlated in &mut entry.correlated_evidence {
            if correlated.at_ms > duration_ms {
                return Err(IncidentError::InvalidSavedLogs {
                    field: "entries.correlated_evidence.at_ms",
                    reason: "after_session_end",
                });
            }
            if let Some(label) = correlated.label.take() {
                let sanitized = sanitize_message(&label, MAX_EVIDENCE_LABEL_CHARS);
                correlated.label_truncated |= sanitized.truncated;
                correlated.label = if sanitized.text.is_empty() {
                    None
                } else {
                    Some(sanitized.text)
                };
            }
        }
    }
    Ok(())
}

fn validate_selected_ids(selected_ids: &[String]) -> Result<HashSet<&str>, IncidentError> {
    if selected_ids.len() > MAX_SELECTED_LOG_ENTRIES {
        return Err(IncidentError::TooManySelectedLogEntries {
            max: MAX_SELECTED_LOG_ENTRIES,
        });
    }
    let mut requested = HashSet::with_capacity(selected_ids.len());
    for entry_id in selected_ids {
        if !valid_opaque_entry_id(entry_id) {
            return Err(IncidentError::InvalidSelectedLogEntry);
        }
        if !requested.insert(entry_id.as_str()) {
            return Err(IncidentError::DuplicateSelectedLogEntry);
        }
    }
    Ok(requested)
}

/// Lee `root/logs.json` con protección de rutas y tamaño, valida su vínculo con
/// la sesión y devuelve solo las entradas seleccionadas, re-saneadas y en el
/// orden guardado.
pub(crate) fn load_selected_logs(
    root: &Path,
    session_id: &str,
    session_sha256: &str,
    duration_ms: u64,
    selected_ids: &[String],
) -> Result<SelectedLogs, IncidentError> {
    let requested = validate_selected_ids(selected_ids)?;

    let bytes =
        read_regular_file_within(root, LOGS_FILE_NAME, MAX_SAVED_LOGS_BYTES).map_err(|error| {
            match error {
                SafeReadError::UnsafePath => IncidentError::UnsafeSourcePath,
                SafeReadError::Missing => IncidentError::SourceFileMissing,
                SafeReadError::NotRegular => IncidentError::SourceFileNotRegular,
                SafeReadError::TooLarge => IncidentError::SourceFileTooLarge {
                    max: MAX_SAVED_LOGS_BYTES,
                },
                SafeReadError::Io => IncidentError::Io {
                    operation: "read_logs",
                },
            }
        })?;

    let mut file: SavedLogsFile =
        serde_json::from_slice(&bytes).map_err(|_| IncidentError::InvalidSavedLogsJson)?;
    if file.log_selection_version != SAVED_LOGS_VERSION {
        return Err(IncidentError::UnsupportedSavedLogsVersion);
    }
    if file.session_id != session_id {
        return Err(IncidentError::SavedLogsSessionMismatch);
    }
    if file.session_sha256 != session_sha256 {
        return Err(IncidentError::SavedLogsSessionDigestMismatch);
    }
    validate_saved_content(&file.policy, &mut file.entries, duration_ms)?;

    let entries: Vec<LogPreviewEntry> = file
        .entries
        .into_iter()
        .filter(|entry| requested.contains(entry.entry_id.as_str()))
        .collect();
    if entries.len() != requested.len() {
        return Err(IncidentError::UnknownSelectedLogEntry);
    }

    Ok(SelectedLogs {
        policy: file.policy,
        entries,
    })
}
