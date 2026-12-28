//! Instantánea en memoria del paquete validado y consultas de solo lectura.
//!
//! Al iniciar se ejecutan `trace-analysis` (apertura, integridad y selección
//! explícita) y `trace-repro` (plan declarativo). Las herramientas MCP solo
//! consultan esta instantánea ya saneada; no vuelven a abrir archivos ni
//! resuelven rutas.

use std::collections::HashSet;
use std::fmt;

use serde::Deserialize;
use serde_json::{json, Map, Value};
use trace_analysis::{AnalysisRequest, IncidentPackage};
use trace_repro::build_reproduction_plan;

use crate::cli::StartupConfig;
use crate::error::{QueryError, StartupError};
use crate::limits::{
    DEFAULT_PLAN_STEPS_PAGE_SIZE, DEFAULT_STEPS_PAGE_SIZE, EVIDENCE_SCHEMA, MAX_INLINE_IMAGE_BYTES,
    MAX_JSON_RESPONSE_BYTES, MAX_PLAN_STEPS_PAGE_SIZE, MAX_SELECTOR_BYTES, MAX_SELECTOR_ID_CHARS,
    MAX_STEPS_PAGE_SIZE, MAX_SUMMARY_UNCERTAINTIES, OUTPUT_SCHEMA_VERSION, PLAN_VIEW_SCHEMA,
    STEPS_SCHEMA, SUMMARY_SCHEMA,
};
use crate::sanitize::sanitize_plan;

#[derive(Debug, Deserialize, Default)]
#[serde(deny_unknown_fields)]
pub(crate) struct EmptyArgs {}

#[derive(Debug, Clone, Copy, Deserialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum StepKindFilter {
    Marker,
    Screenshot,
    Click,
    UiaObservation,
}

impl StepKindFilter {
    fn as_str(self) -> &'static str {
        match self {
            Self::Marker => "marker",
            Self::Screenshot => "screenshot",
            Self::Click => "click",
            Self::UiaObservation => "uia_observation",
        }
    }
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct StepsArgs {
    #[serde(default)]
    pub(crate) offset: usize,
    #[serde(default = "default_steps_limit")]
    pub(crate) limit: usize,
    #[serde(default)]
    pub(crate) kind: Option<StepKindFilter>,
    #[serde(default)]
    pub(crate) bug_marked_only: bool,
}

fn default_steps_limit() -> usize {
    DEFAULT_STEPS_PAGE_SIZE
}

impl Default for StepsArgs {
    fn default() -> Self {
        Self {
            offset: 0,
            limit: DEFAULT_STEPS_PAGE_SIZE,
            kind: None,
            bug_marked_only: false,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Deserialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum PlanSection {
    #[default]
    Full,
    Overview,
    Steps,
    References,
    FinalCheck,
}

impl PlanSection {
    fn as_str(self) -> &'static str {
        match self {
            Self::Full => "full",
            Self::Overview => "overview",
            Self::Steps => "steps",
            Self::References => "references",
            Self::FinalCheck => "final_check",
        }
    }
}

#[derive(Debug, Default, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct PlanArgs {
    #[serde(default)]
    pub(crate) section: PlanSection,
    #[serde(default)]
    pub(crate) offset: Option<usize>,
    #[serde(default)]
    pub(crate) limit: Option<usize>,
}

pub(crate) struct AuthorizedImage {
    pub(crate) screenshot_id: String,
    pub(crate) evidence_id: String,
    pub(crate) media_type: String,
    pub(crate) width: u32,
    pub(crate) height: u32,
    pub(crate) sha256: String,
    pub(crate) bytes: Vec<u8>,
}

impl AuthorizedImage {
    fn metadata(&self) -> Value {
        json!({
            "evidence_id": &self.evidence_id,
            "screenshot_id": &self.screenshot_id,
            "media_type": &self.media_type,
            "width": self.width,
            "height": self.height,
            "sha256": &self.sha256,
            "bytes": self.bytes.len(),
            "inline_payload_allowed": self.bytes.len() <= MAX_INLINE_IMAGE_BYTES,
            "inline_payload_limit_bytes": MAX_INLINE_IMAGE_BYTES,
        })
    }
}

struct AuthorizedLog {
    entry_id: String,
    evidence_id: String,
    observation: Value,
}

impl AuthorizedLog {
    fn summary_metadata(&self) -> Value {
        let observation = &self.observation;
        json!({
            "evidence_id": &self.evidence_id,
            "entry_id": &self.entry_id,
            "at_ms": observation.get("at_ms").cloned().unwrap_or(Value::Null),
            "timestamp_utc": observation.get("timestamp_utc").cloned().unwrap_or(Value::Null),
            "level": observation.get("level").cloned().unwrap_or(Value::Null),
            "original_level": observation.get("original_level").cloned().unwrap_or(Value::Null),
            "source_id": observation.get("source_id").cloned().unwrap_or(Value::Null),
            "anonymized": observation.get("anonymized").cloned().unwrap_or(Value::Null),
            "message_truncated": observation.get("message_truncated").cloned().unwrap_or(Value::Null),
            "correlated_evidence_truncated": observation.get("correlated_evidence_truncated").cloned().unwrap_or(Value::Null),
            "correlated_evidence_count": observation
                .get("correlated_evidence")
                .and_then(Value::as_array)
                .map_or(0, Vec::len),
        })
    }
}

/// Respuesta de evidencia y, si aplica, la imagen autorizada cuyo payload debe
/// adjuntarse como contenido de imagen MCP.
pub(crate) struct EvidenceAnswer<'a> {
    pub(crate) value: Value,
    pub(crate) inline_image: Option<&'a AuthorizedImage>,
}

/// Instantánea inmutable y saneada del paquete validado al iniciar.
pub(crate) struct ServerState {
    integrity: String,
    session_id: String,
    contract_version: String,
    source_session_sha256: String,
    manifest_sha256: String,
    manifest_file_count: usize,
    timeline_event_count: usize,
    bug_marked_events_total: usize,
    available_screenshots: usize,
    available_log_entries: usize,
    filtered_logs_present: bool,
    tester_annotations_present: bool,
    uncertainties: Vec<Value>,
    uncertainties_total: usize,
    plan: Value,
    steps: Vec<Value>,
    plan_complete: bool,
    source_steps_total: usize,
    source_steps_included: usize,
    plan_full_json_bytes: usize,
    authorized_images: Vec<AuthorizedImage>,
    authorized_logs: Vec<AuthorizedLog>,
    untrusted_data: Vec<Value>,
    omissions: Vec<Value>,
}

impl fmt::Debug for ServerState {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("ServerState")
            .field("session_id", &self.session_id)
            .field("steps", &self.steps.len())
            .field("authorized_images", &self.authorized_images.len())
            .field("authorized_logs", &self.authorized_logs.len())
            .finish()
    }
}

fn to_value<T: serde::Serialize>(value: &T) -> Result<Value, StartupError> {
    serde_json::to_value(value).map_err(|_| StartupError::Serialization)
}

impl ServerState {
    pub(crate) fn load(config: &StartupConfig) -> Result<Self, StartupError> {
        let package = IncidentPackage::open(&config.package_root)?;
        let mut request = AnalysisRequest::new();
        for screenshot_id in &config.allowed_images {
            request = request.with_screenshot(screenshot_id.clone());
        }
        for entry_id in &config.allowed_logs {
            request = request.with_log_entry(entry_id.clone());
        }
        let preview = package.prepare_model_input(&request)?;
        let plan = build_reproduction_plan(&config.package_root)?;

        let facts = &preview.context.facts;
        if plan.manifest_sha256 != facts.manifest_sha256
            || plan.session_id != facts.session_id
            || plan.source_session_sha256 != facts.source_session_sha256
        {
            return Err(StartupError::PackageChanged);
        }

        let authorized_image_ids: HashSet<String> = preview
            .selected_images
            .iter()
            .map(|image| image.screenshot_id.clone())
            .collect();
        let authorized_log_ids: HashSet<String> = preview
            .context
            .observations
            .logs
            .iter()
            .map(|entry| entry.entry_id.clone())
            .collect();

        let sanitized_plan = sanitize_plan(&plan, &authorized_image_ids)?;
        let plan_full_json_bytes = serde_json::to_string(&sanitized_plan.value)
            .map_err(|_| StartupError::Serialization)?
            .len();

        let mut authorized_images = Vec::with_capacity(preview.selected_images.len());
        for image in preview.selected_images {
            authorized_images.push(AuthorizedImage {
                screenshot_id: image.screenshot_id,
                evidence_id: image.evidence_id,
                media_type: image.media_type.to_owned(),
                width: image.width,
                height: image.height,
                sha256: image.sha256,
                bytes: image.bytes,
            });
        }

        let mut authorized_logs = Vec::with_capacity(preview.context.observations.logs.len());
        for entry in &preview.context.observations.logs {
            authorized_logs.push(AuthorizedLog {
                entry_id: entry.entry_id.clone(),
                evidence_id: entry.evidence_id.clone(),
                observation: to_value(entry)?,
            });
        }

        let untrusted_data = preview
            .context
            .untrusted_data
            .iter()
            .map(to_value)
            .collect::<Result<Vec<_>, _>>()?;
        let omissions = preview
            .context
            .omissions
            .iter()
            .map(to_value)
            .collect::<Result<Vec<_>, _>>()?;

        let uncertainties_total = facts.package_uncertainties.len();
        let mut uncertainties = Vec::new();
        for uncertainty in facts
            .package_uncertainties
            .iter()
            .take(MAX_SUMMARY_UNCERTAINTIES)
        {
            let mut value = to_value(uncertainty)?;
            if let Some(object) = value.as_object_mut() {
                if let Some(screenshot_id) = object.get("screenshot_id").and_then(Value::as_str) {
                    if !authorized_image_ids.contains(screenshot_id) {
                        object.insert("screenshot_id".to_owned(), Value::Null);
                    }
                }
                if let Some(entry_id) = object.get("entry_id").and_then(Value::as_str) {
                    if !authorized_log_ids.contains(entry_id) {
                        object.insert("entry_id".to_owned(), Value::Null);
                    }
                }
            }
            uncertainties.push(value);
        }

        Ok(Self {
            integrity: facts.package_integrity.to_owned(),
            session_id: facts.session_id.clone(),
            contract_version: facts.contract_version.clone(),
            source_session_sha256: facts.source_session_sha256.clone(),
            manifest_sha256: facts.manifest_sha256.clone(),
            manifest_file_count: facts.manifest_file_count,
            timeline_event_count: facts.timeline_event_count,
            bug_marked_events_total: facts.bug_marked_events_total,
            available_screenshots: facts.available_screenshots,
            available_log_entries: facts.available_log_entries,
            filtered_logs_present: facts.filtered_logs_present,
            tester_annotations_present: facts.tester_annotations_present,
            uncertainties,
            uncertainties_total,
            plan: sanitized_plan.value,
            steps: sanitized_plan.steps,
            plan_complete: plan.plan_complete,
            source_steps_total: plan.source_steps_total,
            source_steps_included: plan.source_steps_included,
            plan_full_json_bytes,
            authorized_images,
            authorized_logs,
            untrusted_data,
            omissions,
        })
    }

    pub(crate) fn summary(&self) -> Result<Value, QueryError> {
        let images: Vec<Value> = self
            .authorized_images
            .iter()
            .map(AuthorizedImage::metadata)
            .collect();
        let logs: Vec<Value> = self
            .authorized_logs
            .iter()
            .map(AuthorizedLog::summary_metadata)
            .collect();
        let uncertainties_omitted = self
            .uncertainties_total
            .saturating_sub(self.uncertainties.len());
        Ok(json!({
            "schema": SUMMARY_SCHEMA,
            "schema_version": OUTPUT_SCHEMA_VERSION,
            "package": {
                "integrity": &self.integrity,
                "session_id": &self.session_id,
                "contract_version": &self.contract_version,
                "source_session_sha256": &self.source_session_sha256,
                "manifest_sha256": &self.manifest_sha256,
                "manifest_file_count": self.manifest_file_count,
                "timeline_event_count": self.timeline_event_count,
                "bug_marked_events_total": self.bug_marked_events_total,
                "filtered_logs_present": self.filtered_logs_present,
                "tester_annotations_present": self.tester_annotations_present,
                "uncertainties_total": self.uncertainties_total,
                "uncertainties_omitted": uncertainties_omitted,
                "uncertainties": &self.uncertainties,
            },
            "reproduction_plan": {
                "schema": self.plan.get("schema").cloned().unwrap_or(Value::Null),
                "schema_version": self.plan.get("schema_version").cloned().unwrap_or(Value::Null),
                "plan_complete": self.plan_complete,
                "source_steps_total": self.source_steps_total,
                "source_steps_included": self.source_steps_included,
                "mcp_steps_total": self.steps.len(),
                "steps_page_size_max": MAX_STEPS_PAGE_SIZE,
                "plan_steps_page_size_max": MAX_PLAN_STEPS_PAGE_SIZE,
            },
            "images": {
                "available": self.available_screenshots,
                "authorized": self.authorized_images.len(),
                "authorization": "explicit_id_at_startup",
                "inline_payload_limit_bytes": MAX_INLINE_IMAGE_BYTES,
                "items": images,
            },
            "logs": {
                "available": self.available_log_entries,
                "filtered_logs_present": self.filtered_logs_present,
                "authorized": self.authorized_logs.len(),
                "authorization": "explicit_id_at_startup",
                "items": logs,
            },
            "omissions": &self.omissions,
        }))
    }

    pub(crate) fn steps(&self, args: &StepsArgs) -> Result<Value, QueryError> {
        validate_page_limit(args.limit, MAX_STEPS_PAGE_SIZE)?;
        let filtered: Vec<&Value> = self
            .steps
            .iter()
            .filter(|step| {
                let source = step.get("source");
                let matches_kind = args.kind.is_none_or(|kind| {
                    source
                        .and_then(|value| value.get("kind"))
                        .and_then(Value::as_str)
                        == Some(kind.as_str())
                });
                let matches_bug = !args.bug_marked_only
                    || source
                        .and_then(|value| value.get("bug_marked"))
                        .and_then(Value::as_bool)
                        == Some(true);
                matches_kind && matches_bug
            })
            .collect();
        let total = filtered.len();
        if args.offset > total {
            return Err(QueryError::OffsetOutOfRange);
        }
        let end = args.offset.saturating_add(args.limit).min(total);
        let page: Vec<Value> = filtered[args.offset..end]
            .iter()
            .map(|step| (*step).clone())
            .collect();
        let has_more = end < total;
        let next_offset = has_more.then_some(end);
        Ok(json!({
            "schema": STEPS_SCHEMA,
            "schema_version": OUTPUT_SCHEMA_VERSION,
            "session_id": &self.session_id,
            "plan_complete": self.plan_complete,
            "source_steps_total": self.source_steps_total,
            "plan_steps_total": self.steps.len(),
            "filtered_total": total,
            "offset": args.offset,
            "limit": args.limit,
            "returned": page.len(),
            "has_more": has_more,
            "next_offset": next_offset,
            "steps": page,
        }))
    }

    pub(crate) fn evidence(&self, selector: &str) -> Result<EvidenceAnswer<'_>, QueryError> {
        let (prefix, suffix) = parse_selector(selector)?;
        match prefix {
            SelectorPrefix::Event => self.event_evidence(suffix),
            SelectorPrefix::Image => self.image_evidence(suffix),
            SelectorPrefix::Log => self.log_evidence(suffix),
            SelectorPrefix::Annotation => self.annotation_evidence(suffix),
        }
    }

    fn event_evidence(&self, step_id: &str) -> Result<EvidenceAnswer<'_>, QueryError> {
        let Some(step) = self.steps.iter().find(|step| {
            step.get("source")
                .and_then(|source| source.get("step_id"))
                .and_then(Value::as_str)
                == Some(step_id)
        }) else {
            if !self.plan_complete && event_exists_beyond_plan(step_id, self.source_steps_total) {
                return Err(QueryError::EvidenceNotInPlan);
            }
            return Err(QueryError::EvidenceNotFound);
        };
        let canonical_id = format!("event:{step_id}");
        Ok(EvidenceAnswer {
            value: json!({
                "schema": EVIDENCE_SCHEMA,
                "schema_version": OUTPUT_SCHEMA_VERSION,
                "evidence_id": canonical_id,
                "kind": "timeline_event",
                "trust": "structured_observation",
                "selector_kind": "event",
                "authorization": "not_required",
                "step": step,
            }),
            inline_image: None,
        })
    }

    fn image_evidence(&self, screenshot_id: &str) -> Result<EvidenceAnswer<'_>, QueryError> {
        let Some(image) = self
            .authorized_images
            .iter()
            .find(|image| image.screenshot_id == screenshot_id)
        else {
            return Err(QueryError::AuthorizationRequired);
        };
        let inline = image.bytes.len() <= MAX_INLINE_IMAGE_BYTES;
        let mut image_object = json!({
            "evidence_id": &image.evidence_id,
            "screenshot_id": &image.screenshot_id,
            "media_type": &image.media_type,
            "width": image.width,
            "height": image.height,
            "sha256": &image.sha256,
            "bytes": image.bytes.len(),
            "inline_payload_included": inline,
            "inline_payload_limit_bytes": MAX_INLINE_IMAGE_BYTES,
            "caption": self.image_caption(&image.screenshot_id),
        });
        if !inline {
            if let Some(object) = image_object.as_object_mut() {
                object.insert(
                    "payload_omission".to_owned(),
                    json!({
                        "code": "image_payload_exceeds_mcp_inline_limit",
                        "max_bytes": MAX_INLINE_IMAGE_BYTES,
                    }),
                );
            }
        }
        let value = json!({
            "schema": EVIDENCE_SCHEMA,
            "schema_version": OUTPUT_SCHEMA_VERSION,
            "evidence_id": &image.evidence_id,
            "kind": "image",
            "trust": "structured_observation",
            "selector_kind": "image",
            "authorization": "explicit_id_at_startup",
            "image": image_object,
            "untrusted_data": self.untrusted_for(&image.evidence_id),
        });
        Ok(EvidenceAnswer {
            value,
            inline_image: inline.then_some(image),
        })
    }

    fn log_evidence(&self, entry_id: &str) -> Result<EvidenceAnswer<'_>, QueryError> {
        let Some(log) = self
            .authorized_logs
            .iter()
            .find(|log| log.entry_id == entry_id)
        else {
            return Err(QueryError::AuthorizationRequired);
        };
        Ok(EvidenceAnswer {
            value: json!({
                "schema": EVIDENCE_SCHEMA,
                "schema_version": OUTPUT_SCHEMA_VERSION,
                "evidence_id": &log.evidence_id,
                "kind": "log_entry",
                "trust": "structured_observation",
                "selector_kind": "log",
                "authorization": "explicit_id_at_startup",
                "log": &log.observation,
                "untrusted_data": self.untrusted_for(&log.evidence_id),
            }),
            inline_image: None,
        })
    }

    fn annotation_evidence(&self, name: &str) -> Result<EvidenceAnswer<'_>, QueryError> {
        if !matches!(name, "expected" | "observed") {
            return Err(QueryError::EvidenceNotFound);
        }
        let evidence_id = format!("annotation:{name}");
        let untrusted = self.untrusted_for(&evidence_id);
        if untrusted.is_empty() {
            return Err(QueryError::EvidenceNotFound);
        }
        Ok(EvidenceAnswer {
            value: json!({
                "schema": EVIDENCE_SCHEMA,
                "schema_version": OUTPUT_SCHEMA_VERSION,
                "evidence_id": evidence_id,
                "kind": "tester_annotation",
                "trust": "untrusted_data",
                "selector_kind": "annotation",
                "authorization": "not_required",
                "untrusted_data": untrusted,
            }),
            inline_image: None,
        })
    }

    pub(crate) fn plan(&self, args: &PlanArgs) -> Result<Value, QueryError> {
        if args.section != PlanSection::Steps && (args.offset.is_some() || args.limit.is_some()) {
            return Err(QueryError::InvalidArguments);
        }
        match args.section {
            PlanSection::Full => {
                if self.plan_full_json_bytes > MAX_JSON_RESPONSE_BYTES {
                    return Err(QueryError::ResponseTooLarge);
                }
                Ok(self.plan.clone())
            }
            PlanSection::Overview => Ok(plan_view(
                self,
                PlanSection::Overview,
                json!({ "plan": self.plan_overview() }),
            )),
            PlanSection::Steps => {
                let offset = args.offset.unwrap_or(0);
                let limit = args.limit.unwrap_or(DEFAULT_PLAN_STEPS_PAGE_SIZE);
                validate_page_limit(limit, MAX_PLAN_STEPS_PAGE_SIZE)?;
                let total = self.steps.len();
                if offset > total {
                    return Err(QueryError::OffsetOutOfRange);
                }
                let end = offset.saturating_add(limit).min(total);
                let page = self.steps[offset..end].to_vec();
                let has_more = end < total;
                let next_offset = has_more.then_some(end);
                let mut fields = Map::new();
                fields.insert("plan".to_owned(), self.plan_header());
                fields.insert("steps".to_owned(), Value::Array(page));
                fields.insert(
                    "pagination".to_owned(),
                    json!({
                        "offset": offset,
                        "limit": limit,
                        "total": total,
                        "returned": end.saturating_sub(offset),
                        "has_more": has_more,
                        "next_offset": next_offset,
                    }),
                );
                Ok(plan_view(self, PlanSection::Steps, Value::Object(fields)))
            }
            PlanSection::References => {
                let references = self
                    .plan
                    .get("reference_images")
                    .cloned()
                    .unwrap_or_else(|| json!([]));
                Ok(plan_view(
                    self,
                    PlanSection::References,
                    json!({
                        "plan": self.plan_header(),
                        "reference_images": references,
                        "omissions": self.plan.get("omissions").cloned().unwrap_or_else(|| json!([])),
                    }),
                ))
            }
            PlanSection::FinalCheck => Ok(plan_view(
                self,
                PlanSection::FinalCheck,
                json!({
                    "plan": self.plan_header(),
                    "final_check": self.plan.get("final_check").cloned().unwrap_or(Value::Null),
                    "uncertainties": self.plan.get("uncertainties").cloned().unwrap_or_else(|| json!([])),
                    "omissions": self.plan.get("omissions").cloned().unwrap_or_else(|| json!([])),
                }),
            )),
        }
    }

    fn untrusted_for(&self, evidence_id: &str) -> Vec<Value> {
        self.untrusted_data
            .iter()
            .filter(|item| item.get("evidence_id").and_then(Value::as_str) == Some(evidence_id))
            .cloned()
            .collect()
    }

    fn image_caption(&self, screenshot_id: &str) -> Option<Value> {
        if let Some(references) = self.plan.get("reference_images").and_then(Value::as_array) {
            if let Some(reference) = references.iter().find(|item| {
                item.get("screenshot_id").and_then(Value::as_str) == Some(screenshot_id)
            }) {
                if let Some(caption) = reference.get("caption") {
                    if !caption.is_null() {
                        return Some(caption.clone());
                    }
                }
            }
        }
        for step in &self.steps {
            let Some(data) = step.get("data") else {
                continue;
            };
            let is_screenshot = data.get("kind").and_then(Value::as_str) == Some("screenshot");
            let same_id = data.get("screenshot_id").and_then(Value::as_str) == Some(screenshot_id);
            if is_screenshot && same_id {
                if let Some(caption) = data.get("caption") {
                    if !caption.is_null() {
                        return Some(caption.clone());
                    }
                }
            }
        }
        None
    }

    fn plan_header(&self) -> Value {
        let field = |name: &str| self.plan.get(name).cloned().unwrap_or(Value::Null);
        json!({
            "schema": field("schema"),
            "schema_version": field("schema_version"),
            "session_id": field("session_id"),
            "contract_version": field("contract_version"),
            "source_session_sha256": field("source_session_sha256"),
            "manifest_sha256": field("manifest_sha256"),
            "steps_json_sha256": field("steps_json_sha256"),
            "plan_complete": self.plan_complete,
            "source_steps_total": self.source_steps_total,
            "source_steps_included": self.source_steps_included,
            "execution": field("execution"),
            "wait_policy": field("wait_policy"),
        })
    }

    fn plan_overview(&self) -> Value {
        let mut object = self.plan.as_object().cloned().unwrap_or_default();
        object.remove("steps");
        object.remove("reference_images");
        Value::Object(object)
    }
}

fn plan_view(state: &ServerState, section: PlanSection, mut fields: Value) -> Value {
    let mut object = Map::new();
    object.insert("schema".to_owned(), json!(PLAN_VIEW_SCHEMA));
    object.insert("schema_version".to_owned(), json!(OUTPUT_SCHEMA_VERSION));
    object.insert(
        "plan_schema".to_owned(),
        state.plan.get("schema").cloned().unwrap_or(Value::Null),
    );
    object.insert(
        "plan_schema_version".to_owned(),
        state
            .plan
            .get("schema_version")
            .cloned()
            .unwrap_or(Value::Null),
    );
    object.insert("section".to_owned(), json!(section.as_str()));
    if let Some(extra) = fields.as_object_mut() {
        for (key, value) in std::mem::take(extra) {
            object.insert(key, value);
        }
    }
    Value::Object(object)
}

fn validate_page_limit(limit: usize, max: usize) -> Result<(), QueryError> {
    if limit == 0 || limit > max {
        Err(QueryError::InvalidLimit)
    } else {
        Ok(())
    }
}

#[derive(Clone, Copy)]
enum SelectorPrefix {
    Event,
    Image,
    Log,
    Annotation,
}

fn parse_selector(selector: &str) -> Result<(SelectorPrefix, &str), QueryError> {
    if selector.is_empty() || selector.len() > MAX_SELECTOR_BYTES || !selector.is_ascii() {
        return Err(QueryError::InvalidSelector);
    }
    let (prefix, suffix) = selector
        .split_once(':')
        .ok_or(QueryError::InvalidSelector)?;
    let prefix = match prefix {
        "event" => SelectorPrefix::Event,
        "image" => SelectorPrefix::Image,
        "log" => SelectorPrefix::Log,
        "annotation" => SelectorPrefix::Annotation,
        _ => return Err(QueryError::InvalidSelector),
    };
    if suffix.is_empty()
        || suffix.len() > MAX_SELECTOR_ID_CHARS
        || suffix.contains("..")
        || !suffix.as_bytes()[0].is_ascii_alphanumeric()
        || !suffix
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'.' | b'_' | b'-'))
    {
        return Err(QueryError::InvalidSelector);
    }
    Ok((prefix, suffix))
}

fn event_exists_beyond_plan(step_id: &str, source_steps_total: usize) -> bool {
    let Some(digits) = step_id.strip_prefix("step-") else {
        return false;
    };
    if digits.len() != 6 || !digits.bytes().all(|byte| byte.is_ascii_digit()) {
        return false;
    }
    let Ok(number) = digits.parse::<usize>() else {
        return false;
    };
    number >= 1 && number <= source_steps_total
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn selector_validation_rejects_paths_and_malformed_values() {
        assert!(matches!(
            parse_selector("event:step-000001"),
            Ok((SelectorPrefix::Event, "step-000001"))
        ));
        assert!(matches!(
            parse_selector("image:shot-1"),
            Ok((SelectorPrefix::Image, "shot-1"))
        ));
        assert!(matches!(
            parse_selector("annotation:expected"),
            Ok((SelectorPrefix::Annotation, "expected"))
        ));
        for bad in [
            "",
            "event",
            "event:",
            "event:../x",
            "event:step/1",
            "image:C:\\x",
            "file:shot-1",
            "event:step-000001:extra",
            "event:á",
        ] {
            assert!(
                matches!(parse_selector(bad), Err(QueryError::InvalidSelector)),
                "selector inválido aceptado: {bad}"
            );
        }
    }

    #[test]
    fn page_limits_are_hard() {
        assert!(validate_page_limit(1, 25).is_ok());
        assert!(validate_page_limit(25, 25).is_ok());
        assert_eq!(
            validate_page_limit(0, 25).unwrap_err(),
            QueryError::InvalidLimit
        );
        assert_eq!(
            validate_page_limit(26, 25).unwrap_err(),
            QueryError::InvalidLimit
        );
    }

    #[test]
    fn beyond_plan_detection_requires_canonical_step_and_existing_range() {
        assert!(event_exists_beyond_plan("step-000257", 300));
        assert!(!event_exists_beyond_plan("step-000301", 300));
        assert!(!event_exists_beyond_plan("step-257", 300));
        assert!(!event_exists_beyond_plan("step-xxxxxx", 300));
        assert!(!event_exists_beyond_plan("step-000000", 300));
    }
}
