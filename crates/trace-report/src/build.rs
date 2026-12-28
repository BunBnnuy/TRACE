//! Validación de entradas y construcción del informe determinista.

use std::collections::BTreeMap;

use trace_analysis::{
    FindingKind, ImageObservation, LogObservation, ModelInputPreview, ModelResponse,
    TimelineEventData, TimelineObservation, UntrustedDataItem, MAX_CONTEXT_JSON_BYTES,
};

use crate::digest::sha256_hex;
use crate::document::{
    AfterCaptureDocument, AiAnalysis, ContextOmissionDocument, ContextUncertaintyDocument,
    CorrelatedEvidenceDocument, EvidenceContext, EvidenceLink, FindingsSections, ProviderDocument,
    ProviderMetadata, ReportContext, ReportEvent, ReportFinding, ReviewNotice, UiaControlDocument,
    UiaRectDocument, UiaStateDocument, UntrustedText,
};
use crate::error::ReportError;
use crate::escape::{is_disallowed_control, neutralize_text};
use crate::fs_safe::{is_safe_directory_segment, is_safe_relative};
use crate::limits::{
    JSON_FILE, MARKDOWN_FILE, MAX_MODEL_ID_CHARS, MAX_PROVIDER_ID_CHARS, MAX_REPORT_JSON_BYTES,
    MAX_REPORT_MARKDOWN_BYTES, REPORT_SCHEMA, REPORT_SCHEMA_VERSION,
};
use crate::render::render_markdown;
use crate::report::AiReport;

const REVIEW_MESSAGE: &str = "Contenido generado por IA. Requiere revisión humana. Las citas verificadas solo acreditan que los identificadores existen en el contexto, no que las afirmaciones sean correctas.";

const SCOPE_LIMITATIONS: [&str; 5] = [
    "Este informe se basa exclusivamente en el contexto acotado preparado para el modelo y no verifica la veracidad de las afirmaciones de la IA.",
    "Las citas validadas acreditan que el identificador existe en el índice de evidencia del contexto, no que la afirmación asociada sea correcta.",
    "Las correlaciones temporales de logs no demuestran causalidad.",
    "La integridad del manifiesto no autentica el origen de la evidencia; los textos no confiables se muestran solo como datos.",
    "El informe no modifica el paquete original ni incluye bytes de imágenes o rutas absolutas.",
];

/// Genera un informe revisable a partir de una vista previa, la respuesta JSON
/// del modelo y metadatos acotados del proveedor.
///
/// La respuesta se revalida siempre con
/// [`ModelInputPreview::validate_response_json`] antes de serializar el
/// contexto, calcular huellas o producir cualquier artefacto. Las citas
/// inventadas, los campos desconocidos y los excesos de límites se rechazan
/// con [`ReportError::Analysis`].
///
/// La salida es determinista: los mismos bytes de entrada producen exactamente
/// el mismo Markdown y el mismo JSON. No se consultan reloj, red, entorno ni
/// sistema de archivos.
pub fn build_report(
    preview: &ModelInputPreview,
    response_json: &str,
    provider: &ProviderMetadata,
) -> Result<AiReport, ReportError> {
    // La revalidación es siempre la primera operación: no se genera nada si
    // la respuesta o alguna cita no superan el contrato de trace-analysis.
    let response = preview.validate_response_json(response_json)?;
    let provider = validate_provider(provider)?;

    let context_json = preview.context_json()?;
    if context_json.len() > MAX_CONTEXT_JSON_BYTES {
        return Err(ReportError::ReportTooLarge {
            artifact: "context_json",
            max: MAX_CONTEXT_JSON_BYTES,
        });
    }
    let context_sha256 = sha256_hex(context_json.as_bytes());

    let analysis = assemble_analysis(
        preview,
        &response,
        provider,
        &context_sha256,
        context_json.len(),
    )?;

    let mut json =
        serde_json::to_string_pretty(&analysis).map_err(|_| ReportError::Serialization)?;
    json.push('\n');
    if json.len() > MAX_REPORT_JSON_BYTES {
        return Err(ReportError::ReportTooLarge {
            artifact: JSON_FILE,
            max: MAX_REPORT_JSON_BYTES,
        });
    }

    let markdown = render_markdown(&analysis);
    if markdown.len() > MAX_REPORT_MARKDOWN_BYTES {
        return Err(ReportError::ReportTooLarge {
            artifact: MARKDOWN_FILE,
            max: MAX_REPORT_MARKDOWN_BYTES,
        });
    }

    Ok(AiReport::new(analysis, markdown, json))
}

fn validate_provider(provider: &ProviderMetadata) -> Result<ProviderDocument, ReportError> {
    let provider_id = &provider.provider_id;
    if provider_id.is_empty() {
        return Err(ReportError::InvalidProviderMetadata {
            field: "provider_id",
            reason: "empty",
        });
    }
    if provider_id.chars().count() > MAX_PROVIDER_ID_CHARS {
        return Err(ReportError::InvalidProviderMetadata {
            field: "provider_id",
            reason: "too_long",
        });
    }
    if !provider_id.chars().all(|ch| ch.is_ascii_graphic()) {
        return Err(ReportError::InvalidProviderMetadata {
            field: "provider_id",
            reason: "invalid_character",
        });
    }

    let model = match &provider.model {
        None => None,
        Some(raw) => {
            if raw.chars().count() > MAX_MODEL_ID_CHARS {
                return Err(ReportError::InvalidProviderMetadata {
                    field: "model",
                    reason: "too_long",
                });
            }
            if raw
                .chars()
                .any(|ch| ch.is_control() || is_disallowed_control(ch))
            {
                return Err(ReportError::InvalidProviderMetadata {
                    field: "model",
                    reason: "invalid_character",
                });
            }
            let trimmed = raw.trim();
            if trimmed.is_empty() {
                return Err(ReportError::InvalidProviderMetadata {
                    field: "model",
                    reason: "empty",
                });
            }
            Some(trimmed.to_owned())
        }
    };

    Ok(ProviderDocument {
        provider_id: provider_id.clone(),
        model,
    })
}

fn assemble_analysis(
    preview: &ModelInputPreview,
    response: &ModelResponse,
    provider: ProviderDocument,
    context_sha256: &str,
    context_json_bytes: usize,
) -> Result<AiAnalysis, ReportError> {
    let context = &preview.context;

    let session_id = stable_required(&context.facts.session_id, "unsafe_session_id")?;
    if !is_safe_directory_segment(&session_id) {
        return Err(ReportError::InvalidPreview {
            reason: "unsafe_session_id",
        });
    }
    let source_session_sha256 = sha256_required(
        &context.facts.source_session_sha256,
        "invalid_source_session_sha256",
    )?;
    let manifest_sha256 =
        sha256_required(&context.facts.manifest_sha256, "invalid_manifest_sha256")?;

    struct IndexedEvidence {
        evidence_id: String,
        kind: String,
        source_ref: String,
        trust: String,
    }

    let mut index_by_id: BTreeMap<String, IndexedEvidence> = BTreeMap::new();
    for entry in &context.evidence_index {
        let id = stable_required(&entry.evidence_id, "unstable_evidence_id")?;
        let normalized = IndexedEvidence {
            evidence_id: id.clone(),
            kind: stable_required(entry.kind, "unstable_evidence_kind")?,
            source_ref: stable_required(&entry.source_ref, "unstable_source_ref")?,
            trust: stable_required(entry.trust, "unstable_evidence_trust")?,
        };
        if index_by_id.insert(id, normalized).is_some() {
            return Err(ReportError::InvalidPreview {
                reason: "duplicate_evidence_index",
            });
        }
    }

    let mut timeline_by_id: BTreeMap<String, &TimelineObservation> = BTreeMap::new();
    for observation in &context.observations.timeline {
        let id = stable_required(&observation.evidence_id, "unstable_evidence_id")?;
        if timeline_by_id.insert(id, observation).is_some() {
            return Err(ReportError::InvalidPreview {
                reason: "duplicate_timeline_observation",
            });
        }
    }

    let mut images_by_id: BTreeMap<String, &ImageObservation> = BTreeMap::new();
    for observation in &context.observations.images {
        let id = stable_required(&observation.evidence_id, "unstable_evidence_id")?;
        if images_by_id.insert(id, observation).is_some() {
            return Err(ReportError::InvalidPreview {
                reason: "duplicate_image_observation",
            });
        }
    }

    let mut logs_by_id: BTreeMap<String, &LogObservation> = BTreeMap::new();
    for observation in &context.observations.logs {
        let id = stable_required(&observation.evidence_id, "unstable_evidence_id")?;
        if logs_by_id.insert(id, observation).is_some() {
            return Err(ReportError::InvalidPreview {
                reason: "duplicate_log_observation",
            });
        }
    }

    let mut texts_by_id: BTreeMap<&str, Vec<&UntrustedDataItem>> = BTreeMap::new();
    for item in &context.untrusted_data {
        texts_by_id
            .entry(item.evidence_id.as_str())
            .or_default()
            .push(item);
    }

    let build_link = |evidence_id: &str| -> Result<EvidenceLink, ReportError> {
        let index = index_by_id
            .get(evidence_id)
            .ok_or(ReportError::InvalidPreview {
                reason: "missing_evidence_index",
            })?;
        let texts = texts_by_id
            .get(evidence_id)
            .map(Vec::as_slice)
            .unwrap_or(&[]);
        let context = match index.kind.as_str() {
            "timeline_event" => {
                let observation =
                    timeline_by_id
                        .get(evidence_id)
                        .ok_or(ReportError::InvalidPreview {
                            reason: "missing_timeline_observation",
                        })?;
                let step_id = stable_required(&observation.step_id, "unstable_source_ref")?;
                if step_id != index.source_ref {
                    return Err(ReportError::InvalidPreview {
                        reason: "timeline_source_ref_mismatch",
                    });
                }
                EvidenceContext::Event {
                    step_id,
                    event_index: observation.event_index,
                    event_id: match &observation.event_id {
                        Some(value) => Some(stable_required(value, "unstable_event_id")?),
                        None => None,
                    },
                    at_ms: observation.at_ms,
                    bug_marked: observation.bug_marked,
                    event: convert_event(&observation.event),
                    untrusted_texts: convert_untrusted_texts(texts),
                }
            }
            "image" => {
                let observation =
                    images_by_id
                        .get(evidence_id)
                        .ok_or(ReportError::InvalidPreview {
                            reason: "missing_image_observation",
                        })?;
                let screenshot_id =
                    stable_required(&observation.screenshot_id, "unstable_source_ref")?;
                if screenshot_id != index.source_ref {
                    return Err(ReportError::InvalidPreview {
                        reason: "image_source_ref_mismatch",
                    });
                }
                if !is_safe_relative(&observation.package_path) {
                    return Err(ReportError::InvalidPreview {
                        reason: "unsafe_image_path",
                    });
                }
                EvidenceContext::Image {
                    screenshot_id,
                    package_path: observation.package_path.clone(),
                    media_type: neutralize_text(observation.media_type),
                    width: observation.width,
                    height: observation.height,
                    sha256: sha256_required(&observation.sha256, "invalid_image_sha256")?,
                    untrusted_texts: convert_untrusted_texts(texts),
                }
            }
            "log_entry" => {
                let observation =
                    logs_by_id
                        .get(evidence_id)
                        .ok_or(ReportError::InvalidPreview {
                            reason: "missing_log_observation",
                        })?;
                let entry_id = stable_required(&observation.entry_id, "unstable_source_ref")?;
                if entry_id != index.source_ref {
                    return Err(ReportError::InvalidPreview {
                        reason: "log_source_ref_mismatch",
                    });
                }
                EvidenceContext::Log {
                    entry_id,
                    at_ms: observation.at_ms,
                    timestamp_utc: neutralized_required(
                        &observation.timestamp_utc,
                        "empty_log_timestamp",
                    )?,
                    timestamp_offset_minutes: observation.timestamp_offset_minutes,
                    level: neutralized_required(&observation.level, "empty_log_level")?,
                    original_level: neutralized_required(
                        &observation.original_level,
                        "empty_log_original_level",
                    )?,
                    source_id: neutralized_required(&observation.source_id, "empty_log_source")?,
                    anonymized: observation.anonymized,
                    message_truncated: observation.message_truncated,
                    correlated_evidence_truncated: observation.correlated_evidence_truncated,
                    correlated_evidence: observation
                        .correlated_evidence
                        .iter()
                        .map(|correlated| CorrelatedEvidenceDocument {
                            at_ms: correlated.at_ms,
                            kind: neutralize_text(&correlated.kind),
                            match_kind: correlated.match_kind.as_deref().map(neutralize_text),
                            delta_ms: correlated.delta_ms,
                            tie: correlated.tie,
                            label_truncated: correlated.label_truncated,
                        })
                        .collect(),
                    untrusted_texts: convert_untrusted_texts(texts),
                }
            }
            "tester_annotation" => {
                let field = index.source_ref.clone();
                if field != "expected" && field != "observed" {
                    return Err(ReportError::InvalidPreview {
                        reason: "invalid_annotation_field",
                    });
                }
                let expected_id = format!("annotation:{field}");
                if expected_id != index.evidence_id {
                    return Err(ReportError::InvalidPreview {
                        reason: "annotation_id_mismatch",
                    });
                }
                let item = texts
                    .iter()
                    .find(|item| item.field == field)
                    .or_else(|| texts.first())
                    .ok_or(ReportError::InvalidPreview {
                        reason: "missing_annotation_text",
                    })?;
                EvidenceContext::Annotation {
                    field,
                    text: neutralize_text(&item.text),
                    truncated: item.truncated,
                }
            }
            _ => {
                return Err(ReportError::InvalidPreview {
                    reason: "unknown_evidence_kind",
                });
            }
        };
        Ok(EvidenceLink {
            evidence_id: index.evidence_id.clone(),
            kind: index.kind.clone(),
            source_ref: index.source_ref.clone(),
            trust: index.trust.clone(),
            context,
        })
    };

    let mut findings = FindingsSections {
        observations: Vec::new(),
        tester_reports: Vec::new(),
        hypotheses: Vec::new(),
    };
    for finding in &response.findings {
        let evidence = finding
            .evidence_ids
            .iter()
            .map(|id| build_link(id))
            .collect::<Result<Vec<_>, _>>()?;
        let report_finding = ReportFinding {
            statement: neutralize_text(&finding.statement),
            evidence,
        };
        match finding.kind {
            FindingKind::Observation => findings.observations.push(report_finding),
            FindingKind::TesterReport => findings.tester_reports.push(report_finding),
            FindingKind::Hypothesis => findings.hypotheses.push(report_finding),
        }
    }

    let omissions = context
        .omissions
        .iter()
        .map(|omission| ContextOmissionDocument {
            code: neutralize_text(omission.code),
            count: omission.count,
            detail: omission.detail.map(neutralize_text),
        })
        .collect();
    let package_uncertainties = context
        .facts
        .package_uncertainties
        .iter()
        .map(|uncertainty| ContextUncertaintyDocument {
            code: neutralize_text(&uncertainty.code),
            event_index: uncertainty.event_index,
            screenshot_id: uncertainty.screenshot_id.as_deref().map(neutralize_text),
            entry_id: uncertainty.entry_id.as_deref().map(neutralize_text),
            status: uncertainty.status.as_deref().map(neutralize_text),
        })
        .collect();

    Ok(AiAnalysis {
        schema: REPORT_SCHEMA.to_owned(),
        schema_version: REPORT_SCHEMA_VERSION.to_owned(),
        review_notice: ReviewNotice {
            ai_generated: true,
            requires_human_review: true,
            message: REVIEW_MESSAGE.to_owned(),
        },
        provider,
        context: ReportContext {
            input_schema: neutralized_required(context.schema, "empty_input_schema")?,
            input_schema_version: neutralized_required(
                context.schema_version,
                "empty_input_schema_version",
            )?,
            session_id,
            contract_version: neutralized_required(
                &context.facts.contract_version,
                "empty_contract_version",
            )?,
            source_session_sha256,
            manifest_sha256,
            manifest_file_count: context.facts.manifest_file_count,
            context_sha256: context_sha256.to_owned(),
            context_json_bytes,
            timeline_event_count: context.facts.timeline_event_count,
            timeline_events_included: context.facts.timeline_events_included,
            bug_marked_events_total: context.facts.bug_marked_events_total,
            available_screenshots: context.facts.available_screenshots,
            selected_images: context.facts.selected_images,
            available_log_entries: context.facts.available_log_entries,
            selected_log_entries: context.facts.selected_log_entries,
            filtered_logs_present: context.facts.filtered_logs_present,
            tester_annotations_present: context.facts.tester_annotations_present,
            omissions,
            package_uncertainties,
        },
        summary: neutralize_text(&response.summary),
        findings,
        limitations: response
            .limitations
            .iter()
            .map(|limitation| neutralize_text(limitation))
            .collect(),
        scope_limitations: SCOPE_LIMITATIONS
            .iter()
            .map(|limitation| (*limitation).to_owned())
            .collect(),
    })
}

fn sha256_required(value: &str, reason: &'static str) -> Result<String, ReportError> {
    if value.len() == 64
        && value
            .bytes()
            .all(|byte| byte.is_ascii_digit() || (b'a'..=b'f').contains(&byte))
    {
        Ok(value.to_owned())
    } else {
        Err(ReportError::InvalidPreview { reason })
    }
}

fn stable_required(value: &str, reason: &'static str) -> Result<String, ReportError> {
    if value.is_empty() || neutralize_text(value) != value {
        Err(ReportError::InvalidPreview { reason })
    } else {
        Ok(value.to_owned())
    }
}

fn neutralized_required(value: &str, reason: &'static str) -> Result<String, ReportError> {
    let normalized = neutralize_text(value);
    if normalized.is_empty() {
        Err(ReportError::InvalidPreview { reason })
    } else {
        Ok(normalized)
    }
}

fn convert_untrusted_texts(items: &[&UntrustedDataItem]) -> Vec<UntrustedText> {
    items
        .iter()
        .map(|item| UntrustedText {
            field: neutralize_text(&item.field),
            text: neutralize_text(&item.text),
            truncated: item.truncated,
        })
        .collect()
}

fn convert_event(event: &TimelineEventData) -> ReportEvent {
    match event {
        TimelineEventData::Marker { marker_kind } => ReportEvent::Marker {
            marker_kind: neutralize_text(marker_kind),
        },
        TimelineEventData::Screenshot {
            screenshot_id,
            included_in_package,
        } => ReportEvent::Screenshot {
            screenshot_id: neutralize_text(screenshot_id),
            included_in_package: *included_in_package,
        },
        TimelineEventData::Click {
            button,
            coordinate_space,
            x,
            y,
            target_width,
            target_height,
            hit,
            before_screenshot_id,
            after_capture,
            uia_observation_id,
        } => ReportEvent::Click {
            button: neutralize_text(button),
            coordinate_space: neutralize_text(coordinate_space),
            x: *x,
            y: *y,
            target_width: *target_width,
            target_height: *target_height,
            hit: neutralize_text(hit),
            before_screenshot_id: before_screenshot_id.as_deref().map(neutralize_text),
            after_capture: AfterCaptureDocument {
                status: neutralize_text(&after_capture.status),
                screenshot_id: after_capture.screenshot_id.as_deref().map(neutralize_text),
                captured_at_ms: after_capture.captured_at_ms,
            },
            uia_observation_id: uia_observation_id.as_deref().map(neutralize_text),
        },
        TimelineEventData::UiaObservation {
            click_event_id,
            status,
            control,
        } => ReportEvent::UiaObservation {
            click_event_id: neutralize_text(click_event_id),
            status: neutralize_text(status),
            control: control.as_ref().map(|control| UiaControlDocument {
                control_type: neutralize_text(&control.control_type),
                name_omitted: control.name_omitted.as_deref().map(neutralize_text),
                state: UiaStateDocument {
                    enabled: control.state.enabled,
                    focused: control.state.focused,
                    selected: control.state.selected,
                    expanded: control.state.expanded,
                    checked: control.state.checked,
                    offscreen: control.state.offscreen,
                    read_only: control.state.read_only,
                },
                rect: UiaRectDocument {
                    x: control.rect.x,
                    y: control.rect.y,
                    width: control.rect.width,
                    height: control.rect.height,
                },
            }),
        },
    }
}
