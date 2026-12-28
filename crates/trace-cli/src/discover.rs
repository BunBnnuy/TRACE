//! Motor de descubrimiento local de candidatos.
//!
//! Solo consulta metadatos de archivos y directorios locales. No abre archivos,
//! no lee su contenido, no ejecuta procesos, no invoca modelos ni realiza
//! peticiones de red.

use std::collections::HashMap;
use std::ffi::OsString;
use std::fmt;
use std::fs;
use std::io::ErrorKind;
use std::path::{Path, PathBuf};

use crate::error::DiscoveryError;
use crate::model::{
    CandidateKind, CliCandidate, CliTool, DiscoveryContractVersion, DiscoveryDiagnostic,
    DiscoveryReport, DiscoverySummary, ExtensionDescriptor, LocationRef, ToolDiscovery, ToolStatus,
    DEFAULT_PATH_EXT, MAX_EXPLICIT_LOCATIONS, MAX_PATH_ENTRIES, MAX_PATH_EXT_ENTRIES,
};
use crate::request::DiscoveryRequest;
use crate::windows_path::{
    drive_kind, inspect_local_path, normalize_env_segment, split_env_list, DriveKind,
    LocalPathKind, LocalWindowsPath, PathInspectionError, PathSyntaxError,
};

/// Resultado del descubrimiento con acceso privado del backend a las rutas.
///
/// El informe público ([`Discovery::report`]) no contiene rutas. Los métodos
/// [`Discovery::candidate_path`] y [`Discovery::selected_path`] están pensados
/// exclusivamente para el backend (por ejemplo, para conservar una referencia
/// local en memoria); nunca deben serializarse, registrarse ni enviarse al
/// frontend. El `Debug` de este tipo solo muestra el informe.
pub struct Discovery {
    report: DiscoveryReport,
    entries: Vec<ResolvedEntry>,
}

struct ResolvedEntry {
    candidate_id: String,
    path: PathBuf,
}

impl Discovery {
    /// Informe tipado y seguro para serializar hacia Tauri o la interfaz.
    pub fn report(&self) -> &DiscoveryReport {
        &self.report
    }

    /// Consume el resultado y devuelve únicamente el informe sin rutas.
    pub fn into_report(self) -> DiscoveryReport {
        self.report
    }

    /// Ruta real de un candidato para uso exclusivo del backend.
    ///
    /// No incluir el valor devuelto en respuestas, diagnósticos, errores,
    /// registros ni telemetría. Devuelve `None` si el identificador no existe.
    pub fn candidate_path(&self, candidate_id: &str) -> Option<&Path> {
        self.entries
            .iter()
            .find(|entry| entry.candidate_id == candidate_id)
            .map(|entry| entry.path.as_path())
    }

    /// Ruta real del candidato seleccionado por precedencia para una
    /// herramienta, para uso exclusivo del backend.
    pub fn selected_path(&self, tool: CliTool) -> Option<&Path> {
        let selected_id = self.report.tool(tool)?.selected_candidate_id.as_deref()?;
        self.candidate_path(selected_id)
    }
}

impl fmt::Debug for Discovery {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Discovery")
            .field("report", &self.report)
            .finish_non_exhaustive()
    }
}

/// Ejecuta el descubrimiento local descrito por la petición.
pub fn discover(request: &DiscoveryRequest) -> Result<Discovery, DiscoveryError> {
    let path_segments = match &request.path_env {
        Some(raw) => split_env_list(raw, ';'),
        None => Vec::new(),
    };
    if path_segments.len() > MAX_PATH_ENTRIES {
        return Err(DiscoveryError::TooManyPathEntries {
            supplied: path_segments.len(),
            max: MAX_PATH_ENTRIES,
        });
    }
    if request.explicit_locations.len() > MAX_EXPLICIT_LOCATIONS {
        return Err(DiscoveryError::TooManyExplicitLocations {
            supplied: request.explicit_locations.len(),
            max: MAX_EXPLICIT_LOCATIONS,
        });
    }

    let (effective_extensions, unsupported_only) = resolve_extensions(&request.path_ext_env)?;
    let mut builder = Builder::new(effective_extensions.clone());

    if request.path_env.is_none() {
        builder.push_diagnostic(DiscoveryDiagnostic::PathEnvironmentMissing);
    }
    if unsupported_only {
        builder.push_diagnostic(DiscoveryDiagnostic::NoSupportedPathExtensions);
    }

    for (entry_index, segment) in path_segments.iter().enumerate() {
        let origin = LocationRef::PathEntry { index: entry_index };
        let Some(text) = segment.to_str() else {
            builder.push_diagnostic(DiscoveryDiagnostic::PathEntryInvalid { entry_index });
            continue;
        };
        let normalized = normalize_env_segment(text);
        if normalized.is_empty() {
            // Un segmento vacío de PATH no significa el directorio actual.
            continue;
        }
        let local = match LocalWindowsPath::parse(&normalized) {
            Ok(local) => local,
            Err(PathSyntaxError::Relative) => {
                builder.push_diagnostic(DiscoveryDiagnostic::PathEntryRelative { entry_index });
                continue;
            }
            Err(PathSyntaxError::NonLocal) => {
                builder.push_diagnostic(DiscoveryDiagnostic::PathEntryNonLocal { entry_index });
                continue;
            }
            Err(PathSyntaxError::Invalid) => {
                builder.push_diagnostic(DiscoveryDiagnostic::PathEntryInvalid { entry_index });
                continue;
            }
        };
        if !accept_drive(&local, &mut builder, origin) {
            continue;
        }
        match inspect_local_path(&local) {
            Ok(LocalPathKind::Directory) => {
                builder.register_location(local.key().to_owned(), origin);
                search_directory(&mut builder, &effective_extensions, &local, origin);
            }
            Ok(LocalPathKind::File | LocalPathKind::Other) => {
                builder.push_diagnostic(DiscoveryDiagnostic::PathEntryNotDirectory { entry_index });
            }
            Err(PathInspectionError::NotFound) => {
                builder.push_diagnostic(DiscoveryDiagnostic::PathEntryNotFound { entry_index });
            }
            Err(PathInspectionError::Unreadable) => {
                builder.push_diagnostic(DiscoveryDiagnostic::PathEntryUnreadable { entry_index });
            }
            Err(PathInspectionError::ReparsePoint) => {
                builder.push_diagnostic(DiscoveryDiagnostic::PathEntryReparsePoint { entry_index });
            }
        }
    }

    for (location_index, raw_path) in request.explicit_locations.iter().enumerate() {
        let origin = LocationRef::ExplicitLocation {
            index: location_index,
        };
        let Some(text) = raw_path.to_str() else {
            builder
                .push_diagnostic(DiscoveryDiagnostic::ExplicitLocationInvalid { location_index });
            continue;
        };
        let local = match LocalWindowsPath::parse(text) {
            Ok(local) => local,
            Err(PathSyntaxError::Relative) => {
                builder.push_diagnostic(DiscoveryDiagnostic::ExplicitLocationRelative {
                    location_index,
                });
                continue;
            }
            Err(PathSyntaxError::NonLocal) => {
                builder.push_diagnostic(DiscoveryDiagnostic::ExplicitLocationNonLocal {
                    location_index,
                });
                continue;
            }
            Err(PathSyntaxError::Invalid) => {
                builder.push_diagnostic(DiscoveryDiagnostic::ExplicitLocationInvalid {
                    location_index,
                });
                continue;
            }
        };
        if !accept_drive(&local, &mut builder, origin) {
            continue;
        }
        match inspect_local_path(&local) {
            Ok(LocalPathKind::Directory) => {
                builder.register_location(local.key().to_owned(), origin);
                search_directory(&mut builder, &effective_extensions, &local, origin);
            }
            Ok(LocalPathKind::File) => {
                builder.register_location(local.key().to_owned(), origin);
                if let Some(file_name) = local.file_name() {
                    handle_explicit_file(&mut builder, &local, file_name, location_index);
                } else {
                    builder.push_diagnostic(DiscoveryDiagnostic::ExplicitFileNotRegular {
                        location_index,
                    });
                }
            }
            Ok(LocalPathKind::Other) => {
                builder.push_diagnostic(DiscoveryDiagnostic::ExplicitFileNotRegular {
                    location_index,
                });
            }
            Err(PathInspectionError::NotFound) => {
                builder.push_diagnostic(DiscoveryDiagnostic::ExplicitLocationNotFound {
                    location_index,
                });
            }
            Err(PathInspectionError::Unreadable) => {
                builder.push_diagnostic(DiscoveryDiagnostic::ExplicitLocationUnreadable {
                    location_index,
                });
            }
            Err(PathInspectionError::ReparsePoint) => {
                builder.push_diagnostic(DiscoveryDiagnostic::ExplicitLocationReparsePoint {
                    location_index,
                });
            }
        }
    }

    Ok(builder.build())
}

/// Ejecuta el descubrimiento y devuelve solo el informe sin rutas.
pub fn discover_report(request: &DiscoveryRequest) -> Result<DiscoveryReport, DiscoveryError> {
    Ok(discover(request)?.into_report())
}

fn accept_drive(local: &LocalWindowsPath, builder: &mut Builder, origin: LocationRef) -> bool {
    let kind = drive_kind(local.drive());
    if kind == DriveKind::Local {
        return true;
    }
    let diagnostic = match (kind, origin) {
        (DriveKind::Remote, LocationRef::PathEntry { index }) => {
            DiscoveryDiagnostic::PathEntryNonLocal { entry_index: index }
        }
        (DriveKind::Remote, LocationRef::ExplicitLocation { index }) => {
            DiscoveryDiagnostic::ExplicitLocationNonLocal {
                location_index: index,
            }
        }
        (_, LocationRef::PathEntry { index }) => {
            DiscoveryDiagnostic::PathEntryNotFound { entry_index: index }
        }
        (_, LocationRef::ExplicitLocation { index }) => {
            DiscoveryDiagnostic::ExplicitLocationNotFound {
                location_index: index,
            }
        }
    };
    builder.push_diagnostic(diagnostic);
    false
}

fn search_directory(
    builder: &mut Builder,
    extensions: &[ExtensionDescriptor],
    directory: &LocalWindowsPath,
    origin: LocationRef,
) {
    for tool in CliTool::ALL {
        for extension in extensions {
            let file_name = format!("{}{}", tool.command_stem(), extension.extension);
            let (path, path_key) = directory.child_file(&file_name);
            match probe_path(&path) {
                ProbeOutcome::Missing => {}
                ProbeOutcome::File => {
                    builder.add_candidate(
                        tool,
                        extension.kind,
                        extension.extension.clone(),
                        origin,
                        path,
                        path_key,
                    );
                }
                ProbeOutcome::NotRegularFile => {
                    builder.push_diagnostic(DiscoveryDiagnostic::CandidateNotRegularFile {
                        tool,
                        extension: extension.extension.clone(),
                        source: origin,
                    });
                }
                ProbeOutcome::ReparsePoint => {
                    builder.push_diagnostic(DiscoveryDiagnostic::CandidateReparsePoint {
                        tool,
                        extension: extension.extension.clone(),
                        source: origin,
                    });
                }
                ProbeOutcome::Unreadable => {
                    builder.push_diagnostic(DiscoveryDiagnostic::CandidateUnreadable {
                        tool,
                        extension: extension.extension.clone(),
                        source: origin,
                    });
                }
            }
        }
    }
}

fn handle_explicit_file(
    builder: &mut Builder,
    local: &LocalWindowsPath,
    file_name: &str,
    location_index: usize,
) {
    let origin = LocationRef::ExplicitLocation {
        index: location_index,
    };
    let (stem, extension) = match file_name.rsplit_once('.') {
        Some((stem, extension)) => (stem, format!(".{}", extension.to_ascii_lowercase())),
        None => (file_name, String::new()),
    };
    let Some(tool) = tool_for_stem(stem) else {
        builder
            .push_diagnostic(DiscoveryDiagnostic::ExplicitFileUnsupportedName { location_index });
        return;
    };
    let Some(kind) = kind_for_extension(&extension) else {
        builder.push_diagnostic(DiscoveryDiagnostic::ExplicitFileUnsupportedExtension {
            location_index,
            tool,
        });
        return;
    };
    builder.add_candidate(
        tool,
        kind,
        extension,
        origin,
        local.path(),
        local.key().to_owned(),
    );
}

enum ProbeOutcome {
    Missing,
    File,
    NotRegularFile,
    ReparsePoint,
    Unreadable,
}

fn probe_path(path: &Path) -> ProbeOutcome {
    match fs::symlink_metadata(path) {
        Ok(metadata) => {
            let file_type = metadata.file_type();
            if file_type.is_symlink() {
                ProbeOutcome::ReparsePoint
            } else if file_type.is_file() {
                ProbeOutcome::File
            } else {
                ProbeOutcome::NotRegularFile
            }
        }
        Err(error) if matches!(error.kind(), ErrorKind::NotFound | ErrorKind::NotADirectory) => {
            ProbeOutcome::Missing
        }
        Err(_) => ProbeOutcome::Unreadable,
    }
}

fn tool_for_stem(stem: &str) -> Option<CliTool> {
    CliTool::ALL
        .into_iter()
        .find(|tool| stem.eq_ignore_ascii_case(tool.command_stem()))
}

fn kind_for_extension(extension: &str) -> Option<CandidateKind> {
    match extension {
        ".exe" | ".com" => Some(CandidateKind::Executable),
        ".cmd" | ".bat" | ".ps1" => Some(CandidateKind::Shim),
        _ => None,
    }
}

fn default_extensions() -> Vec<ExtensionDescriptor> {
    DEFAULT_PATH_EXT
        .split(';')
        .filter_map(|extension| {
            let normalized = extension.to_ascii_lowercase();
            kind_for_extension(&normalized).map(|kind| ExtensionDescriptor {
                extension: normalized,
                kind,
            })
        })
        .collect()
}

fn resolve_extensions(
    path_ext_env: &Option<OsString>,
) -> Result<(Vec<ExtensionDescriptor>, bool), DiscoveryError> {
    let Some(raw) = path_ext_env.as_ref() else {
        return Ok((default_extensions(), false));
    };
    if raw.is_empty() {
        return Ok((default_extensions(), false));
    }
    let segments = split_env_list(raw, ';');
    if segments.len() > MAX_PATH_EXT_ENTRIES {
        return Err(DiscoveryError::TooManyPathExtEntries {
            supplied: segments.len(),
            max: MAX_PATH_EXT_ENTRIES,
        });
    }
    let mut extensions: Vec<ExtensionDescriptor> = Vec::new();
    let mut saw_nonempty = false;
    for segment in segments {
        let Some(text) = segment.to_str() else {
            saw_nonempty = true;
            continue;
        };
        let normalized = normalize_env_segment(text);
        if normalized.is_empty() {
            continue;
        }
        saw_nonempty = true;
        let candidate = normalized.to_ascii_lowercase();
        let Some(rest) = candidate.strip_prefix('.') else {
            continue;
        };
        if rest.is_empty() || !rest.bytes().all(|byte| byte.is_ascii_alphanumeric()) {
            continue;
        }
        let Some(kind) = kind_for_extension(&candidate) else {
            continue;
        };
        if extensions
            .iter()
            .any(|existing| existing.extension == candidate)
        {
            continue;
        }
        extensions.push(ExtensionDescriptor {
            extension: candidate,
            kind,
        });
    }
    if !saw_nonempty {
        return Ok((default_extensions(), false));
    }
    let unsupported_only = extensions.is_empty();
    Ok((extensions, unsupported_only))
}

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
struct CandidateKey {
    tool: CliTool,
    path_key: String,
}

struct FoundCandidate {
    candidate_id: String,
    tool: CliTool,
    kind: CandidateKind,
    extension: String,
    origin: LocationRef,
    duplicate_origins: Vec<LocationRef>,
    selected: bool,
    path: PathBuf,
}

struct Builder {
    effective_extensions: Vec<ExtensionDescriptor>,
    diagnostics: Vec<DiscoveryDiagnostic>,
    candidates: Vec<FoundCandidate>,
    candidate_index: HashMap<CandidateKey, usize>,
    location_index: HashMap<String, LocationRef>,
    next_ordinal: HashMap<CliTool, usize>,
}

impl Builder {
    fn new(effective_extensions: Vec<ExtensionDescriptor>) -> Self {
        Self {
            effective_extensions,
            diagnostics: Vec::new(),
            candidates: Vec::new(),
            candidate_index: HashMap::new(),
            location_index: HashMap::new(),
            next_ordinal: HashMap::new(),
        }
    }

    fn push_diagnostic(&mut self, diagnostic: DiscoveryDiagnostic) {
        self.diagnostics.push(diagnostic);
    }

    fn register_location(&mut self, key: String, origin: LocationRef) {
        if let Some(related) = self.location_index.get(&key).copied() {
            self.diagnostics
                .push(DiscoveryDiagnostic::DuplicateLocation {
                    source: origin,
                    related,
                });
        } else {
            self.location_index.insert(key, origin);
        }
    }

    fn add_candidate(
        &mut self,
        tool: CliTool,
        kind: CandidateKind,
        extension: String,
        origin: LocationRef,
        path: PathBuf,
        path_key: String,
    ) {
        let key = CandidateKey { tool, path_key };
        if let Some(index) = self.candidate_index.get(&key).copied() {
            let candidate = &mut self.candidates[index];
            if candidate.origin != origin && !candidate.duplicate_origins.contains(&origin) {
                candidate.duplicate_origins.push(origin);
            }
            return;
        }
        let ordinal = self.next_ordinal.entry(tool).or_insert(0);
        *ordinal += 1;
        let candidate_id = format!("{}-{:02}", tool.id(), *ordinal);
        let index = self.candidates.len();
        self.candidate_index.insert(key, index);
        self.candidates.push(FoundCandidate {
            candidate_id,
            tool,
            kind,
            extension,
            origin,
            duplicate_origins: Vec::new(),
            selected: false,
            path,
        });
    }

    fn build(mut self) -> Discovery {
        let mut selected_tools: HashMap<CliTool, bool> = HashMap::new();
        for candidate in &mut self.candidates {
            if !selected_tools
                .get(&candidate.tool)
                .copied()
                .unwrap_or(false)
            {
                candidate.selected = true;
                selected_tools.insert(candidate.tool, true);
            }
        }

        let mut tools = Vec::with_capacity(CliTool::ALL.len());
        let mut detected_tools = 0;
        for tool in CliTool::ALL {
            let mut tool_candidates = Vec::new();
            let mut selected_candidate_id = None;
            for candidate in self
                .candidates
                .iter()
                .filter(|candidate| candidate.tool == tool)
            {
                if candidate.selected {
                    selected_candidate_id = Some(candidate.candidate_id.clone());
                }
                tool_candidates.push(CliCandidate {
                    candidate_id: candidate.candidate_id.clone(),
                    tool: candidate.tool,
                    kind: candidate.kind,
                    extension: candidate.extension.clone(),
                    origin: candidate.origin,
                    duplicate_origins: candidate.duplicate_origins.clone(),
                    selected: candidate.selected,
                });
            }
            let status = if tool_candidates.is_empty() {
                ToolStatus::NotFound
            } else {
                detected_tools += 1;
                ToolStatus::Detected
            };
            tools.push(ToolDiscovery {
                tool,
                status,
                selected_candidate_id,
                candidates: tool_candidates,
            });
        }

        let candidate_count = self.candidates.len();
        let duplicate_candidate_references = self
            .candidates
            .iter()
            .map(|candidate| candidate.duplicate_origins.len())
            .sum();
        let diagnostic_count = self.diagnostics.len();
        let summary = DiscoverySummary {
            detected_tools,
            not_found_tools: CliTool::ALL.len().saturating_sub(detected_tools),
            candidates: candidate_count,
            duplicate_candidate_references,
            diagnostics: diagnostic_count,
        };
        let entries = self
            .candidates
            .iter()
            .map(|candidate| ResolvedEntry {
                candidate_id: candidate.candidate_id.clone(),
                path: candidate.path.clone(),
            })
            .collect();
        let report = DiscoveryReport {
            contract_version: DiscoveryContractVersion::CURRENT,
            tools,
            effective_extensions: self.effective_extensions,
            diagnostics: self.diagnostics,
            summary,
        };
        Discovery { report, entries }
    }
}
