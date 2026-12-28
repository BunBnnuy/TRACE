//! Construcción de la vista previa acotada, filtrada y anonimizada.

use std::collections::{BTreeMap, HashSet};
use std::fs::{self, File};
use std::io::Read;
use std::path::{Path, PathBuf};

use crate::error::PreviewError;
use crate::model::{
    AppliedLogPolicy, CorrelatedEvidenceEvent, EvidenceEvent, LogLevel, LogLimits, LogPreview,
    LogPreviewEntry, LogPreviewRequest, LogsContractVersion, OmissionCount, OmissionDetail,
    OmissionReason, OmissionReport, PreviewSession, PreviewSummary, SourceFormat, SourceStatus,
    SourceSummary, Uncertainty, UncertaintyKind, HARD_MAX_EVIDENCE_EVENTS, HARD_MAX_SOURCES,
    MAX_EVIDENCE_LABEL_CHARS, MAX_OMISSION_DETAILS, MAX_SESSION_ID_CHARS,
};
use crate::parser::parse_line;
use crate::sanitize::sanitize_message;
use crate::timestamp::SessionWindow;

const NANOS_PER_MILLI: i128 = 1_000_000;

/// Construye una vista previa revisable a partir de una petición validada.
///
/// Los errores de configuración devuelven [`PreviewError`] sin incluir rutas,
/// textos ni etiquetas. Los problemas de fuentes concretas se registran como
/// omisiones e incertidumbres dentro de la vista previa.
pub fn preview_logs(request: &LogPreviewRequest) -> Result<LogPreview, PreviewError> {
    validate_request(request)?;

    let start_nanos = request.session.start_nanos();
    let end_nanos = request.session.end_nanos();
    let duration_ms = ((end_nanos - start_nanos) / NANOS_PER_MILLI) as u64;
    let evidence = sanitize_evidence(&request.evidence_events);

    let mut acc = BuildAcc {
        limits: &request.limits,
        minimum_level: request.filters.minimum_level,
        start_nanos,
        end_nanos,
        evidence: &evidence,
        candidates: Vec::new(),
        sources: Vec::new(),
        omissions: OmissionAccumulator::default(),
        uncertainties: Vec::new(),
        remaining_total: request.limits.max_total_bytes,
        budget_exhausted_uncertainty: false,
        max_entries_reached: false,
    };

    let mut seen_paths: HashSet<PathBuf> = HashSet::new();
    for (index, path) in request.sources.iter().enumerate() {
        let summary = acc.process_source(index, path, &mut seen_paths);
        acc.sources.push(summary);
    }

    let BuildAcc {
        mut candidates,
        sources,
        omissions,
        mut uncertainties,
        budget_exhausted_uncertainty,
        max_entries_reached,
        limits,
        ..
    } = acc;

    candidates.sort_by(|left, right| {
        left.at_ms
            .cmp(&right.at_ms)
            .then(left.timestamp_nanos.cmp(&right.timestamp_nanos))
            .then(left.source_index.cmp(&right.source_index))
            .then(left.line.cmp(&right.line))
    });

    let mut entries = Vec::with_capacity(candidates.len());
    for (index, candidate) in candidates.into_iter().enumerate() {
        let entry_id = format!("log-{:06}", index + 1);
        if candidate.submillisecond {
            uncertainties.push(Uncertainty {
                kind: UncertaintyKind::SubmillisecondTimestamp,
                source_id: Some(candidate.source_id.clone()),
                line: Some(candidate.line),
                entry_id: Some(entry_id.clone()),
            });
        }
        if candidate.level_collapsed {
            uncertainties.push(Uncertainty {
                kind: UncertaintyKind::LevelCollapsed {
                    original_level: candidate.original_level.clone(),
                    normalized_level: candidate.level,
                },
                source_id: Some(candidate.source_id.clone()),
                line: Some(candidate.line),
                entry_id: Some(entry_id.clone()),
            });
        }
        if candidate.unusual_offset {
            uncertainties.push(Uncertainty {
                kind: UncertaintyKind::UnusualTimezoneOffset {
                    offset_minutes: candidate.timestamp_offset_minutes,
                },
                source_id: Some(candidate.source_id.clone()),
                line: Some(candidate.line),
                entry_id: Some(entry_id.clone()),
            });
        }
        if candidate.message_truncated {
            uncertainties.push(Uncertainty {
                kind: UncertaintyKind::MessageTruncated {
                    max_chars: limits.max_message_chars,
                },
                source_id: Some(candidate.source_id.clone()),
                line: Some(candidate.line),
                entry_id: Some(entry_id.clone()),
            });
        }

        entries.push(LogPreviewEntry {
            entry_id,
            at_ms: candidate.at_ms,
            timestamp_utc: candidate.timestamp_utc,
            timestamp_offset_minutes: candidate.timestamp_offset_minutes,
            level: candidate.level,
            original_level: candidate.original_level,
            source_id: candidate.source_id,
            message: candidate.message,
            anonymized: candidate.anonymized,
            message_truncated: candidate.message_truncated,
            correlated_evidence: candidate.correlated_evidence,
        });
    }

    if budget_exhausted_uncertainty {
        uncertainties.push(Uncertainty {
            kind: UncertaintyKind::TotalByteBudgetExhausted,
            source_id: None,
            line: None,
            entry_id: None,
        });
    }
    if max_entries_reached {
        uncertainties.push(Uncertainty {
            kind: UncertaintyKind::MaxEntriesReached {
                max_entries: limits.max_entries,
            },
            source_id: None,
            line: None,
            entry_id: None,
        });
    }
    if omissions.details_truncated {
        uncertainties.push(Uncertainty {
            kind: UncertaintyKind::OmissionDetailsTruncated {
                max_details: MAX_OMISSION_DETAILS,
            },
            source_id: None,
            line: None,
            entry_id: None,
        });
    }

    let lines_omitted: u64 = sources.iter().map(|source| source.lines_omitted).sum();
    let omissions = omissions.finish();
    let processed_sources = sources
        .iter()
        .filter(|source| matches!(source.status, SourceStatus::Processed { .. }))
        .count();
    let skipped_sources = sources.len() - processed_sources;
    let truncated_sources = sources
        .iter()
        .filter(|source| {
            matches!(
                source.status,
                SourceStatus::Processed {
                    truncated: true,
                    ..
                }
            )
        })
        .count();
    let bytes_read = sources.iter().map(|source| source.bytes_read).sum();
    let anonymized_entries = entries.iter().filter(|entry| entry.anonymized).count();
    let correlated_entries = entries
        .iter()
        .filter(|entry| !entry.correlated_evidence.is_empty())
        .count();

    let summary = PreviewSummary {
        selected_sources: request.sources.len(),
        processed_sources,
        skipped_sources,
        truncated_sources,
        bytes_read,
        entries_included: entries.len(),
        lines_omitted,
        source_omissions: omissions.total.saturating_sub(lines_omitted),
        omitted_total: omissions.total,
        anonymized_entries,
        correlated_entries,
        uncertainty_count: uncertainties.len(),
    };

    let start = request.session.started_at.parsed();
    let end = request.session.ended_at.parsed();

    Ok(LogPreview {
        contract_version: LogsContractVersion::CURRENT,
        session_id: request.session_id.clone(),
        session: PreviewSession {
            started_at_utc: start.to_utc_rfc3339(),
            ended_at_utc: end.to_utc_rfc3339(),
            duration_ms,
        },
        policy: AppliedLogPolicy {
            filters: request.filters.clone(),
            limits: request.limits.clone(),
        },
        entries,
        sources,
        omissions,
        uncertainties,
        summary,
    })
}

fn validate_request(request: &LogPreviewRequest) -> Result<(), PreviewError> {
    if request.sources.is_empty() {
        return Err(PreviewError::NoSources);
    }
    if request.sources.len() > HARD_MAX_SOURCES {
        return Err(PreviewError::TooManySources {
            selected: request.sources.len(),
            hard_max: HARD_MAX_SOURCES,
        });
    }
    if request.evidence_events.len() > HARD_MAX_EVIDENCE_EVENTS {
        return Err(PreviewError::TooManyEvidenceEvents {
            supplied: request.evidence_events.len(),
            hard_max: HARD_MAX_EVIDENCE_EVENTS,
        });
    }
    request.limits.validate()?;
    validate_session_window(&request.session)?;
    if !valid_session_id(&request.session_id) {
        return Err(PreviewError::InvalidSessionId);
    }
    Ok(())
}

fn validate_session_window(window: &SessionWindow) -> Result<(), PreviewError> {
    window
        .validate()
        .map_err(|reason| PreviewError::InvalidSessionWindow { reason })
}

fn valid_session_id(value: &str) -> bool {
    if value.is_empty() || value.len() > MAX_SESSION_ID_CHARS || !value.is_ascii() {
        return false;
    }
    let bytes = value.as_bytes();
    if !bytes[0].is_ascii_alphanumeric() {
        return false;
    }
    if !bytes
        .iter()
        .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'.' | b'_' | b'-'))
    {
        return false;
    }
    let sanitized = sanitize_message(value, MAX_SESSION_ID_CHARS);
    !sanitized.anonymized && !sanitized.truncated && sanitized.text == value
}

fn sanitize_evidence(events: &[EvidenceEvent]) -> BTreeMap<u64, Vec<CorrelatedEvidenceEvent>> {
    let mut map: BTreeMap<u64, Vec<CorrelatedEvidenceEvent>> = BTreeMap::new();
    for event in events {
        let mut label_truncated = false;
        let label = event.label.as_deref().and_then(|raw| {
            let sanitized = sanitize_message(raw, MAX_EVIDENCE_LABEL_CHARS);
            label_truncated = sanitized.truncated;
            if sanitized.text.is_empty() {
                None
            } else {
                Some(sanitized.text)
            }
        });
        map.entry(event.at_ms)
            .or_default()
            .push(CorrelatedEvidenceEvent {
                at_ms: event.at_ms,
                kind: event.kind,
                label,
                label_truncated,
            });
    }
    map
}

fn is_local_selected_path(path: &Path) -> bool {
    if path.as_os_str().is_empty() {
        return false;
    }
    let text = path.to_string_lossy();
    if text.starts_with("\\\\") || text.starts_with("//") {
        return false;
    }
    // Rechaza flujos alternativos de Windows (ADS) y nombres con dos puntos
    // en el archivo, aunque la plataforma permita esos caracteres.
    if path
        .file_name()
        .is_some_and(|name| name.to_string_lossy().contains(':'))
    {
        return false;
    }
    if path.components().any(|component| match component {
        std::path::Component::Normal(name) => is_windows_device_name(&name.to_string_lossy()),
        _ => false,
    }) {
        return false;
    }
    #[cfg(windows)]
    {
        use std::path::{Component, Prefix};
        for component in path.components() {
            if let Component::Prefix(prefix) = component {
                match prefix.kind() {
                    Prefix::Disk(_) => {
                        if !path.has_root() {
                            return false;
                        }
                    }
                    Prefix::UNC(_, _)
                    | Prefix::VerbatimUNC(_, _)
                    | Prefix::DeviceNS(_)
                    | Prefix::VerbatimDisk(_)
                    | Prefix::Verbatim(_) => return false,
                }
            }
        }
    }
    true
}

fn is_windows_device_name(component: &str) -> bool {
    let stem = component
        .split('.')
        .next()
        .unwrap_or("")
        .trim_end_matches([' ', '.'])
        .to_ascii_uppercase();
    if matches!(stem.as_str(), "CON" | "PRN" | "AUX" | "NUL" | "CLOCK$") {
        return true;
    }
    let bytes = stem.as_bytes();
    bytes.len() == 4
        && (stem.starts_with("COM") || stem.starts_with("LPT"))
        && matches!(bytes[3], b'1'..=b'9')
}

fn source_format(path: &Path) -> Result<SourceFormat, OmissionReason> {
    if path.file_name().is_none() {
        return Err(OmissionReason::InvalidPath);
    }
    let extension = path
        .extension()
        .and_then(|extension| extension.to_str())
        .ok_or(OmissionReason::UnsupportedExtension)?;
    if extension.eq_ignore_ascii_case("log") || extension.eq_ignore_ascii_case("txt") {
        Ok(SourceFormat::Text)
    } else if extension.eq_ignore_ascii_case("jsonl") {
        Ok(SourceFormat::JsonLines)
    } else {
        Err(OmissionReason::UnsupportedExtension)
    }
}

#[derive(Debug, Default)]
struct OmissionAccumulator {
    total: u64,
    by_reason: BTreeMap<OmissionReason, u64>,
    details: Vec<OmissionDetail>,
    details_truncated: bool,
}

impl OmissionAccumulator {
    fn record(&mut self, source_id: &str, line: Option<u64>, reason: OmissionReason) {
        self.total = self.total.saturating_add(1);
        let counter = self.by_reason.entry(reason).or_insert(0);
        *counter = counter.saturating_add(1);
        if self.details.len() < MAX_OMISSION_DETAILS {
            self.details.push(OmissionDetail {
                source_id: source_id.to_owned(),
                line,
                reason,
            });
        } else {
            self.details_truncated = true;
        }
    }

    fn finish(self) -> OmissionReport {
        OmissionReport {
            total: self.total,
            by_reason: self
                .by_reason
                .into_iter()
                .map(|(reason, count)| OmissionCount { reason, count })
                .collect(),
            details: self.details,
            details_truncated: self.details_truncated,
        }
    }
}

struct Candidate {
    at_ms: u64,
    timestamp_nanos: i128,
    timestamp_utc: String,
    timestamp_offset_minutes: i16,
    level: LogLevel,
    original_level: String,
    source_id: String,
    source_index: usize,
    line: u64,
    message: String,
    anonymized: bool,
    message_truncated: bool,
    submillisecond: bool,
    level_collapsed: bool,
    unusual_offset: bool,
    correlated_evidence: Vec<CorrelatedEvidenceEvent>,
}

struct BuildAcc<'a> {
    limits: &'a LogLimits,
    minimum_level: LogLevel,
    start_nanos: i128,
    end_nanos: i128,
    evidence: &'a BTreeMap<u64, Vec<CorrelatedEvidenceEvent>>,
    candidates: Vec<Candidate>,
    sources: Vec<SourceSummary>,
    omissions: OmissionAccumulator,
    uncertainties: Vec<Uncertainty>,
    remaining_total: usize,
    budget_exhausted_uncertainty: bool,
    max_entries_reached: bool,
}

impl BuildAcc<'_> {
    fn process_source(
        &mut self,
        index: usize,
        path: &Path,
        seen_paths: &mut HashSet<PathBuf>,
    ) -> SourceSummary {
        let source_id = format!("source-{:02}", index + 1);

        if index >= self.limits.max_sources {
            return skipped_source(self, source_id, None, OmissionReason::SourceLimitReached);
        }
        if path.as_os_str().is_empty() {
            return skipped_source(self, source_id, None, OmissionReason::InvalidPath);
        }
        if !is_local_selected_path(path) {
            return skipped_source(self, source_id, None, OmissionReason::NonLocalPath);
        }
        let format = match source_format(path) {
            Ok(format) => format,
            Err(reason) => return skipped_source(self, source_id, None, reason),
        };
        if !seen_paths.insert(path.to_path_buf()) {
            return skipped_source(
                self,
                source_id,
                Some(format),
                OmissionReason::DuplicateSource,
            );
        }
        if self.remaining_total == 0 {
            self.budget_exhausted_uncertainty = true;
            return skipped_source(
                self,
                source_id,
                Some(format),
                OmissionReason::TotalByteBudgetExhausted,
            );
        }

        let cap = self.limits.max_bytes_per_file.min(self.remaining_total);
        let link_metadata = match fs::symlink_metadata(path) {
            Ok(metadata) => metadata,
            Err(_) => {
                return skipped_source(self, source_id, Some(format), OmissionReason::Unreadable)
            }
        };
        if link_metadata.file_type().is_symlink() {
            return skipped_source(self, source_id, Some(format), OmissionReason::SymbolicLink);
        }
        if !link_metadata.file_type().is_file() {
            return skipped_source(
                self,
                source_id,
                Some(format),
                OmissionReason::NotRegularFile,
            );
        }

        let file = match File::open(path) {
            Ok(file) => file,
            Err(_) => {
                return skipped_source(self, source_id, Some(format), OmissionReason::Unreadable)
            }
        };
        let metadata = match file.metadata() {
            Ok(metadata) => metadata,
            Err(_) => {
                return skipped_source(self, source_id, Some(format), OmissionReason::Unreadable)
            }
        };
        if !metadata.is_file() {
            return skipped_source(
                self,
                source_id,
                Some(format),
                OmissionReason::NotRegularFile,
            );
        }

        let file_len = metadata.len();
        let truncated = file_len > cap as u64;
        let capacity = file_len.min(cap as u64) as usize;
        let mut buffer = Vec::with_capacity(capacity);
        let mut limited = file.take(cap as u64);
        let read_result = limited.read_to_end(&mut buffer);
        let physically_read = buffer.len();
        self.remaining_total = self.remaining_total.saturating_sub(physically_read);

        if read_result.is_err() {
            let mut summary =
                skipped_source(self, source_id, Some(format), OmissionReason::Unreadable);
            summary.bytes_read = physically_read as u64;
            return summary;
        }

        let (complete_bytes, partial_trailing_line_discarded): (&[u8], bool) = if truncated {
            match buffer.iter().rposition(|&byte| byte == b'\n') {
                Some(position) => (&buffer[..=position], position + 1 < buffer.len()),
                None => (&buffer[..0], !buffer.is_empty()),
            }
        } else {
            (&buffer[..], false)
        };
        let unexamined_bytes = if truncated {
            file_len.saturating_sub(physically_read as u64)
        } else {
            0
        };

        if truncated {
            self.uncertainties.push(Uncertainty {
                kind: UncertaintyKind::SourceTruncated {
                    unexamined_bytes,
                    partial_trailing_line_discarded,
                },
                source_id: Some(source_id.clone()),
                line: None,
                entry_id: None,
            });
        }

        let mut summary = SourceSummary {
            source_id: source_id.clone(),
            format: Some(format),
            status: SourceStatus::Processed {
                truncated,
                unexamined_bytes: if truncated {
                    Some(unexamined_bytes)
                } else {
                    None
                },
            },
            bytes_read: physically_read as u64,
            bytes_processed: complete_bytes.len() as u64,
            entries_included: 0,
            lines_omitted: 0,
        };

        process_complete_lines(self, &mut summary, format, complete_bytes, index);
        summary
    }
}

fn skipped_source(
    acc: &mut BuildAcc<'_>,
    source_id: String,
    format: Option<SourceFormat>,
    reason: OmissionReason,
) -> SourceSummary {
    acc.omissions.record(&source_id, None, reason);
    SourceSummary {
        source_id,
        format,
        status: SourceStatus::Skipped { reason },
        bytes_read: 0,
        bytes_processed: 0,
        entries_included: 0,
        lines_omitted: 0,
    }
}

fn omit_line(
    acc: &mut BuildAcc<'_>,
    summary: &mut SourceSummary,
    line: u64,
    reason: OmissionReason,
) {
    acc.omissions.record(&summary.source_id, Some(line), reason);
    summary.lines_omitted = summary.lines_omitted.saturating_add(1);
}

fn process_complete_lines(
    acc: &mut BuildAcc<'_>,
    summary: &mut SourceSummary,
    format: SourceFormat,
    bytes: &[u8],
    source_index: usize,
) {
    let mut line_number = 0u64;
    for segment in bytes.split_inclusive(|&byte| byte == b'\n') {
        line_number += 1;
        let mut content = segment;
        if content.last() == Some(&b'\n') {
            content = &content[..content.len() - 1];
        }
        if content.last() == Some(&b'\r') {
            content = &content[..content.len() - 1];
        }
        if line_number == 1 && content.starts_with(&[0xEF, 0xBB, 0xBF]) {
            content = &content[3..];
        }
        if content.len() > acc.limits.max_line_bytes {
            omit_line(acc, summary, line_number, OmissionReason::LineTooLong);
            continue;
        }
        let Ok(text) = std::str::from_utf8(content) else {
            omit_line(acc, summary, line_number, OmissionReason::InvalidUtf8);
            continue;
        };
        if text.trim().is_empty() {
            continue;
        }
        let parsed = match parse_line(format, text) {
            Ok(parsed) => parsed,
            Err(reason) => {
                omit_line(acc, summary, line_number, reason);
                continue;
            }
        };
        if parsed.timestamp.unix_nanos < acc.start_nanos {
            omit_line(acc, summary, line_number, OmissionReason::BeforeSession);
            continue;
        }
        if parsed.timestamp.unix_nanos > acc.end_nanos {
            omit_line(acc, summary, line_number, OmissionReason::AfterSession);
            continue;
        }
        if parsed.level < acc.minimum_level {
            omit_line(acc, summary, line_number, OmissionReason::BelowMinimumLevel);
            continue;
        }
        if parsed.message.trim().is_empty() {
            omit_line(acc, summary, line_number, OmissionReason::EmptyMessage);
            continue;
        }
        if acc.candidates.len() >= acc.limits.max_entries {
            acc.max_entries_reached = true;
            omit_line(acc, summary, line_number, OmissionReason::EntryLimitReached);
            continue;
        }

        let sanitized = sanitize_message(parsed.message.as_ref(), acc.limits.max_message_chars);
        if sanitized.text.is_empty() {
            omit_line(acc, summary, line_number, OmissionReason::EmptyMessage);
            continue;
        }

        let timestamp_utc = parsed.timestamp.to_utc_rfc3339();
        let submillisecond = parsed.timestamp.has_submillisecond_precision();
        let unusual_offset = parsed.timestamp.is_unusual_offset();
        let timestamp_offset_minutes = parsed.timestamp.offset_minutes;
        let at_ms = ((parsed.timestamp.unix_nanos - acc.start_nanos) / NANOS_PER_MILLI) as u64;
        let correlated_evidence = acc.evidence.get(&at_ms).cloned().unwrap_or_default();

        acc.candidates.push(Candidate {
            at_ms,
            timestamp_nanos: parsed.timestamp.unix_nanos,
            timestamp_utc,
            timestamp_offset_minutes,
            level: parsed.level,
            original_level: parsed.original_level.to_owned(),
            source_id: summary.source_id.clone(),
            source_index,
            line: line_number,
            message: sanitized.text,
            anonymized: sanitized.anonymized,
            message_truncated: sanitized.truncated,
            submillisecond,
            level_collapsed: parsed.level_collapsed,
            unusual_offset,
            correlated_evidence,
        });
        summary.entries_included = summary.entries_included.saturating_add(1);
    }
}
