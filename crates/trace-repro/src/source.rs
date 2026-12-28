//! Apertura validada del paquete y relectura acotada de `steps.json`.
//!
//! La integridad principal se delega en `trace_analysis::IncidentPackage`.
//! Después se relee `manifest.json` con límite, se comprueba que su SHA-256
//! coincide con el del paquete ya validado y se lee `steps.json` verificando
//! tamaño y SHA-256 contra la entrada del manifiesto.

use std::path::Path;

use serde::Deserialize;
use serde_json::Value;
use trace_analysis::IncidentPackage;

use crate::digest::sha256_hex;
use crate::error::ReproError;
use crate::fs_safe::{canonical_real_directory, read_manifest_bytes, read_steps_bytes};
use crate::limits::MAX_STEPS_BYTES;

const MANIFEST_VERSION: &str = "1";
const PACKAGE_SCHEMA: &str = "trace-incident-package";
const STEPS_SCHEMA: &str = "trace-incident-steps";
const STEPS_SCHEMA_VERSION: &str = "1";
const AGENT_INSTRUCTIONS_FILE: &str = "AGENT_INSTRUCTIONS.md";

#[allow(dead_code)]
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct ManifestRaw {
    manifest_version: String,
    package_schema: String,
    session_id: String,
    contract_version: String,
    source_session_sha256: String,
    files: Vec<ManifestEntryRaw>,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct ManifestEntryRaw {
    path: String,
    #[serde(rename = "media_type")]
    _media_type: String,
    bytes: u64,
    sha256: String,
}

#[allow(dead_code)]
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

#[allow(dead_code)]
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

#[allow(dead_code)]
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct TrustRaw {
    pub(crate) policy: String,
    pub(crate) untrusted_data_fields: Vec<String>,
}

#[allow(dead_code)]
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

#[allow(dead_code)]
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct TesterAnnotationsRaw {
    pub(crate) present: bool,
    pub(crate) expected: Option<String>,
    pub(crate) observed: Option<String>,
    pub(crate) bug_markers: Vec<BugMarkerRaw>,
    #[serde(rename = "trust")]
    _trust: String,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct BugMarkerRaw {
    pub(crate) event_index: usize,
    #[serde(rename = "at_ms")]
    _at_ms: u64,
    pub(crate) note: String,
}

#[allow(dead_code)]
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct UncertaintyRaw {
    pub(crate) code: String,
    pub(crate) event_index: Option<usize>,
    pub(crate) screenshot_id: Option<String>,
    pub(crate) status: Option<String>,
    #[serde(rename = "entry_id")]
    _entry_id: Option<String>,
    #[serde(rename = "message")]
    _message: String,
}

#[allow(dead_code)]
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

/// Paquete validado y `steps.json` releído con verificación de integridad.
pub(crate) struct VerifiedSource {
    pub(crate) package: IncidentPackage,
    pub(crate) steps: StepsFileRaw,
    pub(crate) steps_sha256: String,
    pub(crate) manifest_sha256: String,
}

fn invalid_steps(field: &'static str, reason: &'static str) -> ReproError {
    ReproError::InvalidStepsContract { field, reason }
}

fn verify_steps_payload(entry: &ManifestEntryRaw, bytes: &[u8]) -> Result<(), ReproError> {
    if entry.bytes > MAX_STEPS_BYTES as u64 || bytes.len() > MAX_STEPS_BYTES {
        return Err(ReproError::StepsTooLarge {
            max: MAX_STEPS_BYTES,
        });
    }
    if bytes.len() as u64 != entry.bytes {
        return Err(ReproError::StepsSizeMismatch);
    }
    if sha256_hex(bytes) != entry.sha256 {
        return Err(ReproError::StepsSha256Mismatch);
    }
    Ok(())
}

/// Abre y valida el paquete con `trace-analysis` y relee `steps.json`
/// verificando el manifiesto y su SHA-256 con límites duros.
pub(crate) fn load_verified_source(package_root: &Path) -> Result<VerifiedSource, ReproError> {
    let package = IncidentPackage::open(package_root)?;
    let canonical = canonical_real_directory(package_root).ok_or(ReproError::InvalidPackageRoot)?;

    let manifest_bytes = read_manifest_bytes(&canonical)?;
    if sha256_hex(&manifest_bytes) != package.manifest_sha256() {
        return Err(ReproError::ManifestChanged);
    }
    let manifest: ManifestRaw =
        serde_json::from_slice(&manifest_bytes).map_err(|_| ReproError::InvalidManifestJson)?;
    if manifest.manifest_version != MANIFEST_VERSION
        || manifest.package_schema != PACKAGE_SCHEMA
        || manifest.session_id != package.session_id()
        || manifest.contract_version != package.contract_version()
        || manifest.source_session_sha256 != package.source_session_sha256()
    {
        return Err(ReproError::ManifestChanged);
    }
    let entry = manifest
        .files
        .iter()
        .find(|entry| entry.path == "steps.json")
        .ok_or(ReproError::StepsEntryMissing)?;
    if entry.bytes > MAX_STEPS_BYTES as u64 {
        return Err(ReproError::StepsTooLarge {
            max: MAX_STEPS_BYTES,
        });
    }

    let steps_bytes = read_steps_bytes(&canonical)?;
    verify_steps_payload(entry, &steps_bytes)?;
    let steps: StepsFileRaw =
        serde_json::from_slice(&steps_bytes).map_err(|_| ReproError::InvalidStepsJson)?;

    if steps.schema != STEPS_SCHEMA || steps.schema_version != STEPS_SCHEMA_VERSION {
        return Err(invalid_steps("schema", "unsupported"));
    }
    if steps.session_id != package.session_id() {
        return Err(invalid_steps("session_id", "package_mismatch"));
    }
    if steps.contract_version != package.contract_version() {
        return Err(invalid_steps("contract_version", "package_mismatch"));
    }
    if steps.source_session_sha256 != package.source_session_sha256() {
        return Err(invalid_steps("source_session_sha256", "package_mismatch"));
    }
    if steps.instructions_file != AGENT_INSTRUCTIONS_FILE {
        return Err(invalid_steps("instructions_file", "unexpected_file"));
    }

    let steps_sha256 = entry.sha256.clone();
    let manifest_sha256 = package.manifest_sha256().to_owned();
    Ok(VerifiedSource {
        package,
        steps,
        steps_sha256,
        manifest_sha256,
    })
}

#[cfg(test)]
mod tests {
    use super::{verify_steps_payload, ManifestEntryRaw};
    use crate::digest::sha256_hex;

    fn entry(bytes: u64, sha256: String) -> ManifestEntryRaw {
        ManifestEntryRaw {
            path: "steps.json".to_owned(),
            _media_type: "application/json".to_owned(),
            bytes,
            sha256,
        }
    }

    #[test]
    fn rejects_steps_size_and_sha_mismatches() {
        let payload = b"{}";
        let good_sha = sha256_hex(payload);
        assert!(verify_steps_payload(&entry(2, good_sha.clone()), payload).is_ok());

        let wrong_size = verify_steps_payload(&entry(3, good_sha.clone()), payload).unwrap_err();
        assert_eq!(wrong_size.code(), "steps_size_mismatch");

        let wrong_sha = verify_steps_payload(&entry(2, "0".repeat(64)), payload).unwrap_err();
        assert_eq!(wrong_sha.code(), "steps_sha256_mismatch");

        let too_large = verify_steps_payload(
            &entry((crate::limits::MAX_STEPS_BYTES + 1) as u64, good_sha),
            payload,
        )
        .unwrap_err();
        assert_eq!(too_large.code(), "steps_too_large");
    }
}
