//! Saneado de la instantánea del plan antes de exponerla por MCP.
//!
//! Se eliminan todas las claves `package_path`, se restringen las imágenes de
//! referencia y sus leyendas a las autorizadas explícitamente al iniciar y se
//! ocultan identificadores de capturas no autorizadas en incertidumbres.

use std::collections::HashSet;

use serde_json::{json, Value};
use trace_repro::ReproductionPlan;

use crate::error::StartupError;

/// Plan saneado y lista de pasos ya saneados para consultas paginadas.
pub(crate) struct SanitizedPlan {
    pub(crate) value: Value,
    pub(crate) steps: Vec<Value>,
}

pub(crate) fn sanitize_plan(
    plan: &ReproductionPlan,
    authorized_images: &HashSet<String>,
) -> Result<SanitizedPlan, StartupError> {
    let value = serde_json::to_value(plan).map_err(|_| StartupError::Serialization)?;
    sanitize_plan_value(value, authorized_images)
}

pub(crate) fn sanitize_plan_value(
    mut value: Value,
    authorized_images: &HashSet<String>,
) -> Result<SanitizedPlan, StartupError> {
    strip_key_recursive(&mut value, "package_path");

    let references = value
        .get_mut("reference_images")
        .and_then(Value::as_array_mut)
        .ok_or(StartupError::InvalidPlanSnapshot)?;
    let references_before = references.len();
    references.retain(|reference| {
        reference
            .get("screenshot_id")
            .and_then(Value::as_str)
            .is_some_and(|screenshot_id| authorized_images.contains(screenshot_id))
    });
    let withheld_reference_images = references_before.saturating_sub(references.len());

    let steps = value
        .get_mut("steps")
        .and_then(Value::as_array_mut)
        .ok_or(StartupError::InvalidPlanSnapshot)?;
    for step in steps.iter_mut() {
        if let Some(evidence_ids) = step.get_mut("evidence_ids").and_then(Value::as_array_mut) {
            retain_authorized_evidence_ids(evidence_ids, authorized_images);
        }
        let Some(data) = step.get_mut("data").and_then(Value::as_object_mut) else {
            continue;
        };
        if data.get("kind").and_then(Value::as_str) != Some("screenshot") {
            continue;
        }
        let authorized = data
            .get("screenshot_id")
            .and_then(Value::as_str)
            .is_some_and(|screenshot_id| authorized_images.contains(screenshot_id));
        if !authorized {
            data.insert("caption".to_owned(), Value::Null);
        }
    }

    if let Some(bug_evidence_ids) = value
        .get_mut("final_check")
        .and_then(|final_check| final_check.get_mut("bug_evidence_ids"))
        .and_then(Value::as_array_mut)
    {
        retain_authorized_evidence_ids(bug_evidence_ids, authorized_images);
    }

    if let Some(uncertainties) = value.get_mut("uncertainties").and_then(Value::as_array_mut) {
        for uncertainty in uncertainties {
            let Some(object) = uncertainty.as_object_mut() else {
                continue;
            };
            let unauthorized = object
                .get("screenshot_id")
                .and_then(Value::as_str)
                .is_some_and(|screenshot_id| !authorized_images.contains(screenshot_id));
            if unauthorized {
                object.insert("screenshot_id".to_owned(), Value::Null);
            }
        }
    }

    if withheld_reference_images > 0 {
        let omissions = value
            .get_mut("omissions")
            .and_then(Value::as_array_mut)
            .ok_or(StartupError::InvalidPlanSnapshot)?;
        omissions.push(json!({
            "code": "reference_images_withheld_by_mcp",
            "count": withheld_reference_images,
            "description": "Imágenes de referencia no autorizadas explícitamente por ID al iniciar; se omiten su ruta y su leyenda."
        }));
    }

    let steps = value
        .get("steps")
        .and_then(Value::as_array)
        .cloned()
        .ok_or(StartupError::InvalidPlanSnapshot)?;
    Ok(SanitizedPlan { value, steps })
}

fn retain_authorized_evidence_ids(
    evidence_ids: &mut Vec<Value>,
    authorized_images: &HashSet<String>,
) {
    evidence_ids.retain(|evidence_id| {
        evidence_id
            .as_str()
            .and_then(|value| value.strip_prefix("image:"))
            .is_none_or(|screenshot_id| authorized_images.contains(screenshot_id))
    });
}

fn strip_key_recursive(value: &mut Value, key: &str) {
    match value {
        Value::Object(object) => {
            object.remove(key);
            for nested in object.values_mut() {
                strip_key_recursive(nested, key);
            }
        }
        Value::Array(items) => {
            for nested in items {
                strip_key_recursive(nested, key);
            }
        }
        _ => {}
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn strips_paths_and_withholds_unauthorized_images() {
        let authorized: HashSet<String> = ["shot-a".to_owned()].into_iter().collect();
        let raw = json!({
            "reference_images": [
                {"screenshot_id": "shot-a", "package_path": "a.png", "caption": {"trust": "untrusted_data", "text": "cap-a", "truncated": false}},
                {"screenshot_id": "shot-b", "package_path": "b.png", "caption": {"trust": "untrusted_data", "text": "cap-b", "truncated": false}}
            ],
            "steps": [
                {"source": {"step_id": "step-000001"}, "evidence_ids": ["event:step-000001", "image:shot-a", "image:shot-b"], "data": {"kind": "screenshot", "screenshot_id": "shot-a", "package_path": "a.png", "caption": {"trust": "untrusted_data", "text": "cap-a", "truncated": false}}},
                {"source": {"step_id": "step-000002"}, "evidence_ids": ["event:step-000002", "image:shot-b"], "data": {"kind": "screenshot", "screenshot_id": "shot-b", "package_path": "b.png", "caption": {"trust": "untrusted_data", "text": "cap-b", "truncated": false}}}
            ],
            "uncertainties": [
                {"code": "u1", "screenshot_id": "shot-a", "event_index": null, "status": null},
                {"code": "u2", "screenshot_id": "shot-b", "event_index": null, "status": null}
            ],
            "omissions": []
        });
        let sanitized = sanitize_plan_value(raw, &authorized).expect("plan sintético");
        let serialized = sanitized.value.to_string();
        assert!(!serialized.contains("package_path"));
        assert!(!serialized.contains("a.png"));
        assert!(!serialized.contains("b.png"));
        assert!(!serialized.contains("cap-b"));
        assert!(serialized.contains("cap-a"));
        assert_eq!(sanitized.steps.len(), 2);
        assert_eq!(
            sanitized.value["steps"][0]["evidence_ids"],
            json!(["event:step-000001", "image:shot-a"])
        );
        assert_eq!(
            sanitized.value["steps"][1]["evidence_ids"],
            json!(["event:step-000002"])
        );
        assert_eq!(
            sanitized.value["reference_images"].as_array().map(Vec::len),
            Some(1)
        );
        assert_eq!(sanitized.value["steps"][1]["data"]["caption"], Value::Null);
        assert_eq!(
            sanitized.value["uncertainties"][0]["screenshot_id"],
            json!("shot-a")
        );
        assert_eq!(
            sanitized.value["uncertainties"][1]["screenshot_id"],
            Value::Null
        );
        let omissions = sanitized.value["omissions"].as_array().expect("omisiones");
        assert!(omissions.iter().any(|item| {
            item["code"] == "reference_images_withheld_by_mcp" && item["count"] == 1
        }));
    }
}
