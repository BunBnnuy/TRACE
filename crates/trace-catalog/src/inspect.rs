//! Inspección explícita de paquetes con los contratos existentes.
//!
//! - Paquetes de sesión: solo se lee `session.json` (con límite duro y sin
//!   enlaces) y se valida con `trace_incident::IncidentSession`, que usa los
//!   contratos reales de `trace-evidence` v0.2/v0.3.
//! - Paquetes de incidente exportados: se valida el paquete completo con
//!   `trace_analysis::IncidentPackage::open` (manifiesto, tamaños, SHA-256,
//!   PNG, pasos y logs filtrados) y solo se extraen metadatos estructurales.
//!
//! Ninguno de estos datos se persiste: únicamente se devuelven recuentos,
//! identificadores, contrato, resúmenes e instantes.

use std::fs;
use std::path::{Path, PathBuf};

use crate::digest::sha256_hex;
use crate::error::CatalogError;
use crate::fs_safe::{
    canonical_real_directory, is_reparse_or_symlink, read_regular_file, LocalReadError, RootError,
};
use crate::limits::{INCIDENT_MANIFEST_FILE, SESSION_FILE};
use crate::model::{CatalogReference, PackageContract, ReferenceKind, ReferenceState};

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct PackageMetadata {
    pub(crate) kind: ReferenceKind,
    pub(crate) contract_version: PackageContract,
    pub(crate) session_id: String,
    pub(crate) source_session_sha256: String,
    pub(crate) package_sha256: String,
    pub(crate) manifest_sha256: Option<String>,
    pub(crate) captured_at: Option<String>,
    pub(crate) screenshot_count: u32,
    pub(crate) event_count: Option<u32>,
    pub(crate) log_entry_count: u32,
    pub(crate) has_filtered_logs: bool,
}

pub(crate) struct InspectedPackage {
    pub(crate) metadata: PackageMetadata,
    pub(crate) canonical_root: PathBuf,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct InspectFailure {
    pub(crate) state: ReferenceState,
    pub(crate) reason: &'static str,
}

fn failure(state: ReferenceState, reason: &'static str) -> InspectFailure {
    InspectFailure { state, reason }
}

fn canonical_root(root: &Path) -> Result<PathBuf, InspectFailure> {
    match canonical_real_directory(root) {
        Ok(path) => Ok(path),
        Err(RootError::Missing) => Err(failure(ReferenceState::Missing, "missing_root")),
        Err(RootError::Invalid) => Err(failure(ReferenceState::Modified, "invalid_root")),
    }
}

pub(crate) fn inspect_session_package(root: &Path) -> Result<InspectedPackage, InspectFailure> {
    let canonical = canonical_root(root)?;
    let bytes = match read_regular_file(
        &canonical,
        SESSION_FILE,
        trace_incident::MAX_SESSION_JSON_BYTES,
    ) {
        Ok(bytes) => bytes,
        Err(LocalReadError::Missing) => {
            return Err(failure(ReferenceState::Missing, "missing_session_json"));
        }
        Err(LocalReadError::UnsafePath) => {
            return Err(failure(ReferenceState::Modified, "unsafe_session_path"));
        }
        Err(LocalReadError::NotRegular) => {
            return Err(failure(ReferenceState::Modified, "session_not_regular"));
        }
        Err(LocalReadError::TooLarge) => {
            return Err(failure(ReferenceState::Modified, "session_too_large"));
        }
        Err(LocalReadError::Io) => {
            return Err(failure(ReferenceState::Modified, "session_unreadable"));
        }
    };
    let session = trace_incident::IncidentSession::parse_json_bytes(&bytes)
        .map_err(|error| failure(ReferenceState::Modified, error.code()))?;
    let contract_version = PackageContract::parse(session.contract_version())
        .ok_or_else(|| failure(ReferenceState::Modified, "unsupported_contract"))?;
    let screenshot_count = u32::try_from(session.screenshots().len())
        .map_err(|_| failure(ReferenceState::Modified, "invalid_counts"))?;
    let event_count = u32::try_from(session.event_count())
        .map_err(|_| failure(ReferenceState::Modified, "invalid_counts"))?;
    let session_sha256 = sha256_hex(&bytes);
    let metadata = PackageMetadata {
        kind: ReferenceKind::ValidatedSessionPackage,
        contract_version,
        session_id: session.session_id().as_str().to_owned(),
        source_session_sha256: session_sha256.clone(),
        package_sha256: session_sha256,
        manifest_sha256: None,
        captured_at: Some(session.captured_at().as_str().to_owned()),
        screenshot_count,
        event_count: Some(event_count),
        log_entry_count: 0,
        has_filtered_logs: false,
    };
    Ok(InspectedPackage {
        metadata,
        canonical_root: canonical,
    })
}

pub(crate) fn inspect_incident_package(root: &Path) -> Result<InspectedPackage, InspectFailure> {
    let canonical = canonical_root(root)?;
    let manifest_path = canonical.join(INCIDENT_MANIFEST_FILE);
    match fs::symlink_metadata(&manifest_path) {
        Ok(metadata) => {
            if is_reparse_or_symlink(&metadata) {
                return Err(failure(ReferenceState::Modified, "unsafe_manifest_path"));
            }
            if !metadata.is_file() {
                return Err(failure(ReferenceState::Modified, "manifest_not_regular"));
            }
        }
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
            return Err(failure(ReferenceState::Missing, "missing_manifest"));
        }
        Err(_) => return Err(failure(ReferenceState::Modified, "manifest_unreadable")),
    }

    let package = trace_analysis::IncidentPackage::open(&canonical)
        .map_err(|error| failure(ReferenceState::Modified, error.code()))?;
    let contract_version = PackageContract::parse(package.contract_version())
        .ok_or_else(|| failure(ReferenceState::Modified, "unsupported_contract"))?;
    let screenshot_count = u32::try_from(package.screenshot_candidates().len())
        .map_err(|_| failure(ReferenceState::Modified, "invalid_counts"))?;
    let log_entry_count = u32::try_from(package.log_entry_candidates().len())
        .map_err(|_| failure(ReferenceState::Modified, "invalid_counts"))?;
    let manifest_sha256 = package.manifest_sha256().to_owned();
    let metadata = PackageMetadata {
        kind: ReferenceKind::ExportedIncidentPackage,
        contract_version,
        session_id: package.session_id().to_owned(),
        source_session_sha256: package.source_session_sha256().to_owned(),
        package_sha256: manifest_sha256.clone(),
        manifest_sha256: Some(manifest_sha256),
        captured_at: None,
        screenshot_count,
        event_count: None,
        log_entry_count,
        has_filtered_logs: package.has_filtered_logs(),
    };
    Ok(InspectedPackage {
        metadata,
        canonical_root: canonical,
    })
}

pub(crate) fn inspect_kind(
    kind: ReferenceKind,
    root: &Path,
) -> Result<InspectedPackage, InspectFailure> {
    match kind {
        ReferenceKind::ValidatedSessionPackage => inspect_session_package(root),
        ReferenceKind::ExportedIncidentPackage => inspect_incident_package(root),
    }
}

pub(crate) fn map_registration_failure(
    kind: ReferenceKind,
    failure: InspectFailure,
) -> CatalogError {
    if matches!(failure.reason, "missing_root" | "invalid_root") {
        return CatalogError::InvalidPackageRoot;
    }
    match kind {
        ReferenceKind::ValidatedSessionPackage => CatalogError::InvalidSessionPackage {
            reason: failure.reason,
        },
        ReferenceKind::ExportedIncidentPackage => CatalogError::InvalidIncidentPackage {
            reason: failure.reason,
        },
    }
}

/// Compara la inspección actual con los resúmenes registrados. Nunca
/// actualiza los resúmenes esperados: una diferencia se informa como
/// modificación.
pub(crate) fn evaluate_inspection(
    expected: &CatalogReference,
    actual: &PackageMetadata,
) -> Result<(), InspectFailure> {
    if expected.kind != actual.kind {
        return Err(failure(ReferenceState::Modified, "kind_mismatch"));
    }
    if expected.contract_version != actual.contract_version {
        return Err(failure(
            ReferenceState::Modified,
            "contract_version_mismatch",
        ));
    }
    if expected.session_id != actual.session_id {
        return Err(failure(
            ReferenceState::Modified,
            "session_identity_mismatch",
        ));
    }
    if expected.manifest_sha256 != actual.manifest_sha256 {
        return Err(failure(
            ReferenceState::Modified,
            "manifest_digest_mismatch",
        ));
    }
    if expected.package_sha256 != actual.package_sha256 {
        return Err(failure(ReferenceState::Modified, "package_digest_mismatch"));
    }
    if expected.source_session_sha256 != actual.source_session_sha256 {
        return Err(failure(
            ReferenceState::Modified,
            "source_session_digest_mismatch",
        ));
    }
    Ok(())
}
