//! Validación del contrato `steps.json` (`trace-incident-steps` v1) y de sus
//! referencias internas.

use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};

use crate::contract::{
    valid_bug_note, valid_code, valid_contract_version, valid_control_type, valid_dimension,
    valid_frame_rect, valid_identifier, valid_label, valid_opaque_log_id,
    valid_optional_field_text, valid_png_relative_path, valid_review_long_text, valid_sha256,
    valid_uia_extent, AFTER_CAPTURE_STATUSES, EDITABLE_CONTROL_TYPES, MARKER_KINDS,
    UIA_CAPTURE_STATUSES, UIA_NAME_OMISSIONS,
};
use crate::error::AnalysisError;
use crate::limits::{
    AGENT_INSTRUCTIONS_FILE, MAX_REVIEW_MARKERS, MAX_SELECTED_EXPORT_SCREENSHOTS,
    MAX_TIMELINE_EVENTS, STEPS_SCHEMA, STEPS_SCHEMA_VERSION,
};
use crate::model::{
    ClickDataRaw, MarkerDataRaw, ScreenshotDataRaw, SelectedScreenshotRaw, StepRaw, StepsFileRaw,
    TesterAnnotationsRaw, UiaControlRaw, UiaObservationDataRaw, UncertaintyRaw, UncertaintyRecord,
};

/// Captura seleccionada para exportación tal como consta en `steps.json`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct SelectedScreenshotRecord {
    pub(crate) screenshot_id: String,
    pub(crate) package_path: String,
    pub(crate) width: u32,
    pub(crate) height: u32,
    pub(crate) sha256: String,
    pub(crate) catalog_dimensions_declared: bool,
    pub(crate) catalog_sha256_declared: bool,
}

/// Paso de la línea temporal ya validado.
#[derive(Debug, Clone)]
pub(crate) struct ValidatedStep {
    pub(crate) event_index: usize,
    pub(crate) step_id: String,
    pub(crate) event_id: Option<String>,
    pub(crate) at_ms: u64,
    pub(crate) bug_marked: bool,
    pub(crate) kind: ValidatedStepKind,
}

#[derive(Debug, Clone)]
pub(crate) enum ValidatedStepKind {
    Marker {
        marker_kind: String,
        label: String,
    },
    Screenshot {
        screenshot_id: String,
        included_in_package: bool,
        caption: Option<String>,
    },
    Click {
        button: String,
        x: u32,
        y: u32,
        target_width: u32,
        target_height: u32,
        hit: String,
        before_screenshot_id: Option<String>,
        after_status: String,
        after_screenshot_id: Option<String>,
        after_captured_at_ms: Option<u64>,
        uia_observation_id: Option<String>,
    },
    UiaObservation {
        click_event_id: String,
        status: String,
        control: Option<ValidatedUiaControl>,
    },
}

#[derive(Debug, Clone)]
pub(crate) struct ValidatedUiaControl {
    pub(crate) automation_id: Option<String>,
    pub(crate) control_type: String,
    pub(crate) name: Option<String>,
    pub(crate) name_omitted: Option<String>,
    pub(crate) state: ValidatedUiaState,
    pub(crate) rect: ValidatedUiaRect,
}

#[derive(Debug, Clone)]
pub(crate) struct ValidatedUiaState {
    pub(crate) enabled: bool,
    pub(crate) focused: bool,
    pub(crate) selected: bool,
    pub(crate) expanded: Option<bool>,
    pub(crate) checked: Option<bool>,
    pub(crate) offscreen: bool,
    pub(crate) read_only: bool,
}

#[derive(Debug, Clone, Copy)]
pub(crate) struct ValidatedUiaRect {
    pub(crate) x: u32,
    pub(crate) y: u32,
    pub(crate) width: u32,
    pub(crate) height: u32,
}

/// Contenido validado de `steps.json`.
#[derive(Debug, Clone)]
pub(crate) struct ValidatedSteps {
    pub(crate) session_id: String,
    pub(crate) contract_version: &'static str,
    pub(crate) source_session_sha256: String,
    pub(crate) steps: Vec<ValidatedStep>,
    pub(crate) selected_screenshots: Vec<SelectedScreenshotRecord>,
    pub(crate) tester_present: bool,
    pub(crate) tester_expected: Option<String>,
    pub(crate) tester_observed: Option<String>,
    pub(crate) bug_notes: BTreeMap<usize, String>,
    pub(crate) uncertainty: Vec<UncertaintyRecord>,
}

fn invalid(field: &'static str, reason: &'static str) -> AnalysisError {
    AnalysisError::InvalidStepsContract { field, reason }
}

fn parse_data<T: serde::de::DeserializeOwned>(
    raw: &StepRaw,
    field: &'static str,
) -> Result<T, AnalysisError> {
    serde_json::from_value(raw.data.clone()).map_err(|_| invalid(field, "invalid_shape"))
}

fn validate_selected_screenshots(
    raw: Vec<SelectedScreenshotRaw>,
) -> Result<Vec<SelectedScreenshotRecord>, AnalysisError> {
    if raw.len() > MAX_SELECTED_EXPORT_SCREENSHOTS {
        return Err(invalid("selected_screenshots", "too_many"));
    }
    let mut ids = HashSet::new();
    let mut paths: HashMap<String, (u32, u32, String)> = HashMap::new();
    let mut out = Vec::with_capacity(raw.len());
    for item in raw {
        if !valid_identifier(&item.screenshot_id) || !ids.insert(item.screenshot_id.clone()) {
            return Err(invalid(
                "selected_screenshots.screenshot_id",
                "invalid_or_duplicate",
            ));
        }
        if !valid_png_relative_path(&item.package_path) {
            return Err(invalid("selected_screenshots.package_path", "unsafe_path"));
        }
        if !valid_dimension(item.width) || !valid_dimension(item.height) {
            return Err(invalid("selected_screenshots.dimensions", "out_of_range"));
        }
        if !valid_sha256(&item.sha256) {
            return Err(invalid("selected_screenshots.sha256", "invalid_digest"));
        }
        let current = (item.width, item.height, item.sha256.clone());
        if let Some(previous) = paths.get(&item.package_path) {
            if previous != &current {
                return Err(invalid(
                    "selected_screenshots.package_path",
                    "conflicting_duplicate_path",
                ));
            }
        } else {
            paths.insert(item.package_path.clone(), current);
        }
        out.push(SelectedScreenshotRecord {
            screenshot_id: item.screenshot_id,
            package_path: item.package_path,
            width: item.width,
            height: item.height,
            sha256: item.sha256,
            catalog_dimensions_declared: item.catalog_dimensions_declared,
            catalog_sha256_declared: item.catalog_sha256_declared,
        });
    }
    Ok(out)
}

fn validate_control(control: UiaControlRaw) -> Result<ValidatedUiaControl, AnalysisError> {
    if !valid_control_type(&control.control_type) {
        return Err(invalid("steps.uia.control.control_type", "unsupported"));
    }
    if let Some(automation_id) = &control.automation_id {
        if automation_id.is_empty() || !valid_optional_field_text(Some(automation_id)) {
            return Err(invalid("steps.uia.control.automation_id", "invalid_text"));
        }
    }
    if let Some(name) = &control.name {
        if !valid_label(name) {
            return Err(invalid("steps.uia.control.name", "too_long"));
        }
        if control.name_omitted.is_some() {
            return Err(invalid("steps.uia.control.name", "name_and_omission"));
        }
        if EDITABLE_CONTROL_TYPES.contains(&control.control_type.as_str()) {
            return Err(invalid("steps.uia.control.name", "editable_name"));
        }
    } else if let Some(reason) = &control.name_omitted {
        if !UIA_NAME_OMISSIONS.contains(&reason.as_str()) {
            return Err(invalid("steps.uia.control.name_omitted", "unsupported"));
        }
    }
    let rect = control.rect;
    if rect.width == 0
        || rect.height == 0
        || !valid_uia_extent(rect.x)
        || !valid_uia_extent(rect.y)
        || !valid_uia_extent(rect.width)
        || !valid_uia_extent(rect.height)
    {
        return Err(invalid("steps.uia.control.rect", "out_of_range"));
    }
    Ok(ValidatedUiaControl {
        automation_id: control.automation_id,
        control_type: control.control_type,
        name: control.name,
        name_omitted: control.name_omitted,
        state: ValidatedUiaState {
            enabled: control.state.enabled,
            focused: control.state.focused,
            selected: control.state.selected,
            expanded: control.state.expanded,
            checked: control.state.checked,
            offscreen: control.state.offscreen,
            read_only: control.state.read_only,
        },
        rect: ValidatedUiaRect {
            x: rect.x,
            y: rect.y,
            width: rect.width,
            height: rect.height,
        },
    })
}

struct ValidatedTester {
    present: bool,
    expected: Option<String>,
    observed: Option<String>,
    notes: BTreeMap<usize, String>,
}

fn validate_tester(
    raw: TesterAnnotationsRaw,
    steps: &[ValidatedStep],
) -> Result<ValidatedTester, AnalysisError> {
    if raw.trust != "untrusted_data" {
        return Err(invalid("tester_annotations.trust", "unexpected_value"));
    }
    if raw.bug_markers.len() > MAX_REVIEW_MARKERS {
        return Err(invalid("tester_annotations.bug_markers", "too_many"));
    }
    let mut notes = BTreeMap::new();
    if raw.present {
        let expected = raw
            .expected
            .ok_or_else(|| invalid("tester_annotations.expected", "missing"))?;
        let observed = raw
            .observed
            .ok_or_else(|| invalid("tester_annotations.observed", "missing"))?;
        if !valid_review_long_text(&expected) {
            return Err(invalid("tester_annotations.expected", "too_long"));
        }
        if !valid_review_long_text(&observed) {
            return Err(invalid("tester_annotations.observed", "too_long"));
        }
        for marker in raw.bug_markers {
            let Some(step) = steps.get(marker.event_index) else {
                return Err(invalid(
                    "tester_annotations.bug_markers.event_index",
                    "unknown_event",
                ));
            };
            if marker.at_ms != step.at_ms {
                return Err(invalid(
                    "tester_annotations.bug_markers.at_ms",
                    "event_mismatch",
                ));
            }
            if !valid_bug_note(&marker.note) {
                return Err(invalid("tester_annotations.bug_markers.note", "too_long"));
            }
            if notes.insert(marker.event_index, marker.note).is_some() {
                return Err(invalid(
                    "tester_annotations.bug_markers.event_index",
                    "duplicate",
                ));
            }
        }
        let bug_marked: BTreeSet<usize> = steps
            .iter()
            .filter(|step| step.bug_marked)
            .map(|step| step.event_index)
            .collect();
        let annotated: BTreeSet<usize> = notes.keys().copied().collect();
        if bug_marked != annotated {
            return Err(invalid("steps.bug_marked", "tester_bug_markers_mismatch"));
        }
        Ok(ValidatedTester {
            present: true,
            expected: Some(expected),
            observed: Some(observed),
            notes,
        })
    } else {
        if raw.expected.is_some() || raw.observed.is_some() || !raw.bug_markers.is_empty() {
            return Err(invalid("tester_annotations", "inconsistent_absence"));
        }
        if steps.iter().any(|step| step.bug_marked) {
            return Err(invalid("steps.bug_marked", "annotations_absent"));
        }
        Ok(ValidatedTester {
            present: false,
            expected: None,
            observed: None,
            notes,
        })
    }
}

fn validate_uncertainty(
    raw: Vec<UncertaintyRaw>,
    step_count: usize,
    selected_ids: &HashSet<&str>,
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
            if !valid_identifier(screenshot_id) || !selected_ids.contains(screenshot_id.as_str()) {
                return Err(invalid("uncertainty.screenshot_id", "unknown_screenshot"));
            }
        }
        if let Some(entry_id) = &item.entry_id {
            if !valid_opaque_log_id(entry_id) {
                return Err(invalid("uncertainty.entry_id", "invalid_entry_id"));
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

/// Valida y normaliza `steps.json`. No lee archivos ni resuelve el manifiesto.
pub(crate) fn validate_steps(raw: StepsFileRaw) -> Result<ValidatedSteps, AnalysisError> {
    if raw.schema != STEPS_SCHEMA || raw.schema_version != STEPS_SCHEMA_VERSION {
        return Err(invalid("schema", "unsupported"));
    }
    if !valid_identifier(&raw.session_id) {
        return Err(invalid("session_id", "invalid_identifier"));
    }
    if !valid_contract_version(&raw.contract_version) {
        return Err(invalid("contract_version", "unsupported"));
    }
    let contract_version = if raw.contract_version == "0.2" {
        "0.2"
    } else {
        "0.3"
    };
    if !valid_sha256(&raw.source_session_sha256) {
        return Err(invalid("source_session_sha256", "invalid_digest"));
    }
    if raw.instructions_file != AGENT_INSTRUCTIONS_FILE {
        return Err(invalid("instructions_file", "unexpected_file"));
    }
    let exec = raw.execution;
    if exec.mode != "declarative_only"
        || exec.auto_execute
        || !exec.requires_human_authorization
        || exec.coordinate_space != "target_window_relative_pixels"
        || exec.jump_compatibility != "not_declared"
        || !exec.jump_adapter_required
    {
        return Err(invalid("execution", "unexpected_policy"));
    }
    if raw.trust.policy.is_empty()
        || raw.trust.policy.chars().count() > 1_000
        || raw.trust.untrusted_data_fields.len() > 64
        || raw
            .trust
            .untrusted_data_fields
            .iter()
            .any(|field| field.is_empty() || field.len() > 160)
    {
        return Err(invalid("trust", "invalid_shape"));
    }
    if raw.steps.is_empty() || raw.steps.len() > MAX_TIMELINE_EVENTS {
        return Err(invalid("steps", "invalid_count"));
    }
    let selected_screenshots = validate_selected_screenshots(raw.selected_screenshots)?;
    let selected_by_id: HashMap<&str, &SelectedScreenshotRecord> = selected_screenshots
        .iter()
        .map(|item| (item.screenshot_id.as_str(), item))
        .collect();

    let mut steps = Vec::with_capacity(raw.steps.len());
    let mut previous_at_ms: Option<u64> = None;
    let mut event_ids: HashSet<String> = HashSet::new();
    let mut screenshot_event_times: HashMap<String, u64> = HashMap::new();
    for (index, raw_step) in raw.steps.into_iter().enumerate() {
        if raw_step.event_index != index {
            return Err(invalid("steps.event_index", "non_sequential"));
        }
        if raw_step.step_id != format!("step-{:06}", index + 1) {
            return Err(invalid("steps.step_id", "non_canonical"));
        }
        if let Some(previous) = previous_at_ms {
            if raw_step.at_ms < previous {
                return Err(invalid("steps.at_ms", "out_of_order"));
            }
        }
        previous_at_ms = Some(raw_step.at_ms);
        match contract_version {
            "0.2" => {
                if raw_step.event_id.is_some() {
                    return Err(invalid("steps.event_id", "unexpected_in_v02"));
                }
            }
            _ => {
                let event_id = raw_step
                    .event_id
                    .as_ref()
                    .ok_or_else(|| invalid("steps.event_id", "missing_in_v03"))?;
                if !valid_identifier(event_id) || !event_ids.insert(event_id.clone()) {
                    return Err(invalid("steps.event_id", "invalid_or_duplicate"));
                }
            }
        }
        let kind = match raw_step.kind.as_str() {
            "marker" => {
                let data: MarkerDataRaw = parse_data(&raw_step, "steps.data")?;
                if !MARKER_KINDS.contains(&data.marker_kind.as_str()) {
                    return Err(invalid("steps.data.marker_kind", "unsupported"));
                }
                if !valid_label(&data.label) {
                    return Err(invalid("steps.data.label", "too_long"));
                }
                ValidatedStepKind::Marker {
                    marker_kind: data.marker_kind,
                    label: data.label,
                }
            }
            "screenshot" => {
                let data: ScreenshotDataRaw = parse_data(&raw_step, "steps.data")?;
                if !valid_identifier(&data.screenshot_id) {
                    return Err(invalid("steps.data.screenshot_id", "invalid_identifier"));
                }
                if data.included_in_package {
                    let path = data
                        .package_path
                        .as_deref()
                        .ok_or_else(|| invalid("steps.data.package_path", "missing"))?;
                    if !valid_png_relative_path(path) {
                        return Err(invalid("steps.data.package_path", "unsafe_path"));
                    }
                    let selected = selected_by_id
                        .get(data.screenshot_id.as_str())
                        .ok_or_else(|| invalid("steps.data.screenshot_id", "not_selected"))?;
                    if selected.package_path != path {
                        return Err(invalid("steps.data.package_path", "selection_mismatch"));
                    }
                } else if data.package_path.is_some() || data.caption.is_some() {
                    return Err(invalid(
                        "steps.data.package_path",
                        "unexpected_payload_for_unselected",
                    ));
                }
                if let Some(caption) = &data.caption {
                    if !valid_label(caption) {
                        return Err(invalid("steps.data.caption", "too_long"));
                    }
                }
                if screenshot_event_times
                    .insert(data.screenshot_id.clone(), raw_step.at_ms)
                    .is_some()
                {
                    return Err(invalid("steps.screenshot_id", "duplicate_event"));
                }
                ValidatedStepKind::Screenshot {
                    screenshot_id: data.screenshot_id,
                    included_in_package: data.included_in_package,
                    caption: data.caption,
                }
            }
            "click" => {
                let data: ClickDataRaw = parse_data(&raw_step, "steps.data")?;
                if data.coordinate_space != "target_window_relative_pixels" {
                    return Err(invalid("steps.data.coordinate_space", "unexpected"));
                }
                if !matches!(data.button.as_str(), "left" | "right") {
                    return Err(invalid("steps.data.button", "unsupported"));
                }
                if !matches!(data.hit.as_str(), "target" | "child") {
                    return Err(invalid("steps.data.hit", "unsupported"));
                }
                if !valid_frame_rect(0, 0, data.target_width, data.target_height) {
                    return Err(invalid("steps.data.target", "out_of_range"));
                }
                if data.x >= data.target_width || data.y >= data.target_height {
                    return Err(invalid("steps.data.point", "out_of_range"));
                }
                if let Some(before) = &data.before_screenshot_id {
                    if !valid_identifier(before) {
                        return Err(invalid(
                            "steps.data.before_screenshot_id",
                            "invalid_identifier",
                        ));
                    }
                }
                if !AFTER_CAPTURE_STATUSES.contains(&data.after_capture.status.as_str()) {
                    return Err(invalid("steps.data.after_capture.status", "unsupported"));
                }
                if data.after_capture.status == "linked" {
                    let Some(after_id) = &data.after_capture.screenshot_id else {
                        return Err(invalid("steps.data.after_capture.screenshot_id", "missing"));
                    };
                    if !valid_identifier(after_id) || data.after_capture.captured_at_ms.is_none() {
                        return Err(invalid("steps.data.after_capture", "incomplete_link"));
                    }
                } else if data.after_capture.screenshot_id.is_some()
                    || data.after_capture.captured_at_ms.is_some()
                {
                    return Err(invalid("steps.data.after_capture", "unexpected_link_data"));
                }
                match contract_version {
                    "0.2" => {
                        if data.uia_observation_id.is_some() {
                            return Err(invalid(
                                "steps.data.uia_observation_id",
                                "unexpected_in_v02",
                            ));
                        }
                    }
                    _ => {
                        let Some(obs_id) = &data.uia_observation_id else {
                            return Err(invalid("steps.data.uia_observation_id", "missing_in_v03"));
                        };
                        if !valid_identifier(obs_id) {
                            return Err(invalid(
                                "steps.data.uia_observation_id",
                                "invalid_identifier",
                            ));
                        }
                    }
                }
                ValidatedStepKind::Click {
                    button: data.button,
                    x: data.x,
                    y: data.y,
                    target_width: data.target_width,
                    target_height: data.target_height,
                    hit: data.hit,
                    before_screenshot_id: data.before_screenshot_id,
                    after_status: data.after_capture.status,
                    after_screenshot_id: data.after_capture.screenshot_id,
                    after_captured_at_ms: data.after_capture.captured_at_ms,
                    uia_observation_id: data.uia_observation_id,
                }
            }
            "uia_observation" => {
                if contract_version != "0.3" {
                    return Err(invalid("steps.kind", "uia_observation_not_allowed"));
                }
                let data: UiaObservationDataRaw = parse_data(&raw_step, "steps.data")?;
                if !valid_identifier(&data.click_event_id) {
                    return Err(invalid("steps.data.click_event_id", "invalid_identifier"));
                }
                if !UIA_CAPTURE_STATUSES.contains(&data.status.as_str()) {
                    return Err(invalid("steps.data.status", "unsupported"));
                }
                let control = match (data.status.as_str(), data.control) {
                    ("captured", Some(control)) => Some(validate_control(control)?),
                    ("captured", None) => {
                        return Err(invalid("steps.data.control", "missing_for_captured"));
                    }
                    (_, Some(_)) => {
                        return Err(invalid("steps.data.control", "unexpected_for_degraded"));
                    }
                    (_, None) => None,
                };
                ValidatedStepKind::UiaObservation {
                    click_event_id: data.click_event_id,
                    status: data.status,
                    control,
                }
            }
            _ => return Err(invalid("steps.kind", "unsupported")),
        };
        steps.push(ValidatedStep {
            event_index: index,
            step_id: raw_step.step_id,
            event_id: raw_step.event_id,
            at_ms: raw_step.at_ms,
            bug_marked: raw_step.bug_marked,
            kind,
        });
    }

    // Referencias a capturas y UIA entre pasos.
    let mut clicks_by_event_id: HashMap<&str, &ValidatedStep> = HashMap::new();
    let mut observations_by_event_id: HashMap<&str, &ValidatedStep> = HashMap::new();
    for step in &steps {
        if let Some(event_id) = step.event_id.as_deref() {
            match step.kind {
                ValidatedStepKind::Click { .. } => {
                    clicks_by_event_id.insert(event_id, step);
                }
                ValidatedStepKind::UiaObservation { .. } => {
                    observations_by_event_id.insert(event_id, step);
                }
                _ => {}
            }
        }
    }

    for step in &steps {
        match &step.kind {
            ValidatedStepKind::Click {
                x: _,
                y: _,
                target_width,
                target_height,
                before_screenshot_id,
                after_status,
                after_screenshot_id,
                after_captured_at_ms,
                uia_observation_id,
                ..
            } => {
                if let Some(before_id) = before_screenshot_id {
                    let Some(captured_at) = screenshot_event_times.get(before_id) else {
                        return Err(invalid(
                            "steps.data.before_screenshot_id",
                            "unknown_screenshot",
                        ));
                    };
                    if *captured_at > step.at_ms {
                        return Err(invalid("steps.data.before_screenshot_id", "not_prior"));
                    }
                }
                if after_status == "linked" {
                    let after_id = after_screenshot_id
                        .as_deref()
                        .ok_or_else(|| invalid("steps.data.after_capture", "missing"))?;
                    let captured_at_ms = after_captured_at_ms
                        .ok_or_else(|| invalid("steps.data.after_capture", "missing"))?;
                    let Some(event_time) = screenshot_event_times.get(after_id) else {
                        return Err(invalid(
                            "steps.data.after_capture.screenshot_id",
                            "unknown_screenshot",
                        ));
                    };
                    if *event_time != captured_at_ms || captured_at_ms <= step.at_ms {
                        return Err(invalid(
                            "steps.data.after_capture.captured_at_ms",
                            "not_linked_event",
                        ));
                    }
                    if let Some(selected) = selected_by_id.get(after_id) {
                        if selected.width != *target_width || selected.height != *target_height {
                            return Err(invalid(
                                "steps.data.after_capture.screenshot_id",
                                "dimensions_mismatch",
                            ));
                        }
                    }
                }
                if let Some(obs_id) = uia_observation_id {
                    let Some(click_event_id) = step.event_id.as_deref() else {
                        return Err(invalid("steps.event_id", "missing_in_v03"));
                    };
                    let Some(obs_step) = observations_by_event_id.get(obs_id.as_str()) else {
                        return Err(invalid(
                            "steps.data.uia_observation_id",
                            "unknown_observation",
                        ));
                    };
                    let ValidatedStepKind::UiaObservation {
                        click_event_id: linked_click,
                        status,
                        control,
                    } = &obs_step.kind
                    else {
                        return Err(invalid(
                            "steps.data.uia_observation_id",
                            "not_uia_observation",
                        ));
                    };
                    if obs_step.event_index <= step.event_index {
                        return Err(invalid(
                            "steps.data.uia_observation_id",
                            "observation_not_later",
                        ));
                    }
                    if obs_step.at_ms < step.at_ms || linked_click != click_event_id {
                        return Err(invalid(
                            "steps.data.uia_observation_id",
                            "observation_mismatch",
                        ));
                    }
                    if let Some(control) = control {
                        let right = control.rect.x.checked_add(control.rect.width);
                        let bottom = control.rect.y.checked_add(control.rect.height);
                        if right.is_none_or(|value| value > *target_width)
                            || bottom.is_none_or(|value| value > *target_height)
                        {
                            return Err(invalid("steps.uia.control.rect", "outside_click_target"));
                        }
                        if *status != "captured" {
                            return Err(invalid("steps.data.control", "degraded_has_control"));
                        }
                    } else if *status == "captured" {
                        return Err(invalid("steps.data.control", "missing_for_captured"));
                    }
                }
            }
            ValidatedStepKind::UiaObservation {
                click_event_id,
                status,
                ..
            } => {
                let Some(obs_event_id) = step.event_id.as_deref() else {
                    return Err(invalid("steps.event_id", "missing_in_v03"));
                };
                let Some(click_step) = clicks_by_event_id.get(click_event_id.as_str()) else {
                    return Err(invalid("steps.data.click_event_id", "unknown_click"));
                };
                let ValidatedStepKind::Click {
                    uia_observation_id, ..
                } = &click_step.kind
                else {
                    return Err(invalid("steps.data.click_event_id", "not_click"));
                };
                if click_step.event_index >= step.event_index || click_step.at_ms > step.at_ms {
                    return Err(invalid("steps.data.click_event_id", "click_not_prior"));
                }
                if uia_observation_id.as_deref() != Some(obs_event_id) {
                    return Err(invalid("steps.data.click_event_id", "not_reciprocal"));
                }
                if *status == "captured" && click_step.event_id.is_none() {
                    return Err(invalid("steps.event_id", "missing_in_v03"));
                }
            }
            _ => {}
        }
    }

    let tester = validate_tester(raw.tester_annotations, &steps)?;

    let selected_ids: HashSet<&str> = selected_screenshots
        .iter()
        .map(|item| item.screenshot_id.as_str())
        .collect();
    let uncertainty = validate_uncertainty(raw.uncertainty, steps.len(), &selected_ids)?;

    Ok(ValidatedSteps {
        session_id: raw.session_id,
        contract_version,
        source_session_sha256: raw.source_session_sha256,
        steps,
        selected_screenshots,
        tester_present: tester.present,
        tester_expected: tester.expected,
        tester_observed: tester.observed,
        bug_notes: tester.notes,
        uncertainty,
    })
}
