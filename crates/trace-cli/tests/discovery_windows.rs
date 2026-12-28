#![cfg(windows)]

mod common;

use std::fs;
use std::path::{Path, PathBuf};

use common::{join_paths, os, quote_path, write_file, SyntheticDir};
use trace_cli::{
    discover, CandidateKind, CliTool, DiscoveryDiagnostic, DiscoveryRequest, ExtensionDescriptor,
    LocationRef, ToolStatus,
};

fn candidate_kinds(report: &trace_cli::DiscoveryReport) -> &[ExtensionDescriptor] {
    &report.effective_extensions
}

struct CwdGuard {
    previous: PathBuf,
}

impl CwdGuard {
    fn enter(path: &Path) -> Self {
        let previous = std::env::current_dir().expect("directorio actual disponible");
        std::env::set_current_dir(path).expect("cambiar a directorio sintético");
        Self { previous }
    }
}

impl Drop for CwdGuard {
    fn drop(&mut self) {
        let _ = std::env::set_current_dir(&self.previous);
    }
}

#[test]
fn path_directory_order_takes_precedence_over_later_executable() {
    let root = SyntheticDir::new("precedencia-path");
    let first = root.mkdir("primero");
    let second = root.mkdir("segundo");
    let first_codex = first.join("codex.cmd");
    let second_codex = second.join("codex.exe");
    write_file(&first_codex);
    write_file(&second_codex);

    let request = DiscoveryRequest::new(Some(join_paths(&[&first, &second])));
    let discovery = discover(&request).expect("descubrimiento válido");
    let report = discovery.report();

    let codex = report.tool(CliTool::Codex).expect("resultado codex");
    assert_eq!(codex.status, ToolStatus::Detected);
    assert_eq!(codex.candidates.len(), 2);
    assert_eq!(codex.selected_candidate_id.as_deref(), Some("codex-01"));

    let selected = &codex.candidates[0];
    assert_eq!(selected.candidate_id, "codex-01");
    assert_eq!(selected.origin, LocationRef::PathEntry { index: 0 });
    assert_eq!(selected.extension, ".cmd");
    assert_eq!(selected.kind, CandidateKind::Shim);
    assert!(selected.selected);
    assert!(selected.duplicate_origins.is_empty());

    let shadowed = &codex.candidates[1];
    assert_eq!(shadowed.candidate_id, "codex-02");
    assert_eq!(shadowed.origin, LocationRef::PathEntry { index: 1 });
    assert_eq!(shadowed.extension, ".exe");
    assert_eq!(shadowed.kind, CandidateKind::Executable);
    assert!(!shadowed.selected);

    assert_eq!(
        discovery.selected_path(CliTool::Codex),
        Some(first_codex.as_path())
    );
    assert_eq!(
        discovery.candidate_path("codex-02"),
        Some(second_codex.as_path())
    );
    assert_eq!(discovery.candidate_path("inexistente"), None);

    for tool in [CliTool::OpenCode, CliTool::ClaudeCode, CliTool::GeminiCli] {
        let result = report.tool(tool).expect("resultado de herramienta");
        assert_eq!(result.status, ToolStatus::NotFound);
        assert!(result.candidates.is_empty());
        assert_eq!(result.selected_candidate_id, None);
    }
}

#[test]
fn default_extensions_distinguish_executables_and_shims_and_ignore_unknown_files() {
    let root = SyntheticDir::new("extensiones-default");
    let bin = root.mkdir("bin");
    for name in [
        "codex.com",
        "codex.exe",
        "codex.bat",
        "codex.cmd",
        "codex.ps1",
        "codex.txt",
        "codex",
        "codex.exe.bak",
        "opencode.EXE",
    ] {
        write_file(&bin.join(name));
    }

    let request = DiscoveryRequest::new(Some(join_paths(&[&bin])));
    let report = trace_cli::discover_report(&request).expect("informe válido");

    assert_eq!(
        candidate_kinds(&report),
        &[
            ExtensionDescriptor {
                extension: ".com".to_owned(),
                kind: CandidateKind::Executable,
            },
            ExtensionDescriptor {
                extension: ".exe".to_owned(),
                kind: CandidateKind::Executable,
            },
            ExtensionDescriptor {
                extension: ".bat".to_owned(),
                kind: CandidateKind::Shim,
            },
            ExtensionDescriptor {
                extension: ".cmd".to_owned(),
                kind: CandidateKind::Shim,
            },
            ExtensionDescriptor {
                extension: ".ps1".to_owned(),
                kind: CandidateKind::Shim,
            },
        ]
    );

    let codex = report.tool(CliTool::Codex).expect("resultado codex");
    assert_eq!(codex.candidates.len(), 5);
    assert_eq!(
        codex
            .candidates
            .iter()
            .map(|candidate| candidate.extension.as_str())
            .collect::<Vec<_>>(),
        vec![".com", ".exe", ".bat", ".cmd", ".ps1"]
    );
    assert_eq!(
        codex
            .candidates
            .iter()
            .map(|candidate| candidate.kind)
            .collect::<Vec<_>>(),
        vec![
            CandidateKind::Executable,
            CandidateKind::Executable,
            CandidateKind::Shim,
            CandidateKind::Shim,
            CandidateKind::Shim,
        ]
    );
    assert_eq!(codex.selected_candidate_id.as_deref(), Some("codex-01"));
    assert_eq!(
        codex
            .candidates
            .iter()
            .filter(|candidate| candidate.selected)
            .count(),
        1
    );
    assert!(codex.candidates[0].selected);
    assert!(codex.candidates[1..]
        .iter()
        .all(|candidate| !candidate.selected));

    let opencode = report.tool(CliTool::OpenCode).expect("resultado opencode");
    assert_eq!(opencode.candidates.len(), 1);
    assert_eq!(opencode.candidates[0].extension, ".exe");
    assert_eq!(opencode.candidates[0].kind, CandidateKind::Executable);
}

#[test]
fn pathext_controls_order_deduplication_and_filtering() {
    let root = SyntheticDir::new("extensiones-pathext");
    let bin = root.mkdir("bin");
    for name in [
        "codex.exe",
        "codex.cmd",
        "codex.ps1",
        "codex.vbs",
        "method.exe",
    ] {
        write_file(&bin.join(name));
    }

    let path_env = join_paths(&[&bin]);

    let request = DiscoveryRequest::new(Some(path_env.clone())).with_path_ext_env(Some(os(
        " .CMD ; .EXE ; .cmd ; .VBS ; sin-punto ; .PS1 ; .EXE ",
    )));
    let report = trace_cli::discover_report(&request).expect("informe válido");
    assert_eq!(
        candidate_kinds(&report),
        &[
            ExtensionDescriptor {
                extension: ".cmd".to_owned(),
                kind: CandidateKind::Shim,
            },
            ExtensionDescriptor {
                extension: ".exe".to_owned(),
                kind: CandidateKind::Executable,
            },
            ExtensionDescriptor {
                extension: ".ps1".to_owned(),
                kind: CandidateKind::Shim,
            },
        ]
    );
    let codex = report.tool(CliTool::Codex).expect("resultado codex");
    assert_eq!(
        codex
            .candidates
            .iter()
            .map(|candidate| candidate.extension.as_str())
            .collect::<Vec<_>>(),
        vec![".cmd", ".exe", ".ps1"]
    );
    assert!(codex.candidates[0].selected);
    assert_eq!(codex.candidates[0].kind, CandidateKind::Shim);

    let ordered = trace_cli::discover_report(
        &DiscoveryRequest::new(Some(path_env.clone())).with_path_ext_env(Some(os(".CMD;.EXE"))),
    )
    .expect("informe válido");
    assert_eq!(
        candidate_kinds(&ordered),
        &[
            ExtensionDescriptor {
                extension: ".cmd".to_owned(),
                kind: CandidateKind::Shim,
            },
            ExtensionDescriptor {
                extension: ".exe".to_owned(),
                kind: CandidateKind::Executable,
            },
        ]
    );
    let ordered_codex = ordered.tool(CliTool::Codex).expect("resultado codex");
    assert_eq!(
        ordered_codex
            .candidates
            .iter()
            .map(|candidate| candidate.extension.as_str())
            .collect::<Vec<_>>(),
        vec![".cmd", ".exe"]
    );
    assert!(ordered_codex.candidates[0].selected);

    let only_unsupported = trace_cli::discover_report(
        &DiscoveryRequest::new(Some(path_env)).with_path_ext_env(Some(os(".VBS"))),
    )
    .expect("informe válido");
    assert!(only_unsupported.effective_extensions.is_empty());
    assert!(only_unsupported
        .diagnostics
        .contains(&DiscoveryDiagnostic::NoSupportedPathExtensions));
    assert_eq!(
        only_unsupported
            .tool(CliTool::Codex)
            .expect("resultado codex")
            .status,
        ToolStatus::NotFound
    );
}

#[test]
fn handles_spaces_in_directories_quoted_path_entries_and_explicit_files() {
    let root = SyntheticDir::new("espacios");
    let quoted_dir = root.mkdir("Program Files/Codex CLI");
    let spaced_dir = root.mkdir("Herramientas con espacios");
    let explicit_dir = root.mkdir("Mis Herramientas/Claude Code");
    let explicit_file = root.file("Otros Espacios/Gemini CLI/gemini.bat");

    let codex_path = quoted_dir.join("codex.exe");
    let opencode_path = spaced_dir.join("opencode.cmd");
    write_file(&codex_path);
    write_file(&opencode_path);
    write_file(&explicit_dir.join("claude.ps1"));

    let path_env = os(format!(
        "  {} ; {}  ",
        quote_path(&quoted_dir),
        spaced_dir.to_string_lossy()
    ));
    let request = DiscoveryRequest::new(Some(path_env))
        .with_explicit_locations(vec![explicit_dir.clone(), explicit_file.clone()]);
    let discovery = discover(&request).expect("descubrimiento válido");
    let report = discovery.report();

    let codex = report.tool(CliTool::Codex).expect("resultado codex");
    assert_eq!(codex.candidates.len(), 1);
    assert_eq!(
        codex.candidates[0].origin,
        LocationRef::PathEntry { index: 0 }
    );
    assert_eq!(codex.candidates[0].kind, CandidateKind::Executable);
    assert_eq!(
        discovery.selected_path(CliTool::Codex),
        Some(codex_path.as_path())
    );

    let opencode = report.tool(CliTool::OpenCode).expect("resultado opencode");
    assert_eq!(opencode.candidates.len(), 1);
    assert_eq!(
        opencode.candidates[0].origin,
        LocationRef::PathEntry { index: 1 }
    );
    assert_eq!(opencode.candidates[0].kind, CandidateKind::Shim);
    assert_eq!(
        discovery.selected_path(CliTool::OpenCode),
        Some(opencode_path.as_path())
    );

    let claude = report.tool(CliTool::ClaudeCode).expect("resultado claude");
    assert_eq!(claude.candidates.len(), 1);
    assert_eq!(
        claude.candidates[0].origin,
        LocationRef::ExplicitLocation { index: 0 }
    );
    assert_eq!(claude.candidates[0].extension, ".ps1");
    assert_eq!(claude.candidates[0].kind, CandidateKind::Shim);

    let gemini = report.tool(CliTool::GeminiCli).expect("resultado gemini");
    assert_eq!(gemini.candidates.len(), 1);
    assert_eq!(
        gemini.candidates[0].origin,
        LocationRef::ExplicitLocation { index: 1 }
    );
    assert_eq!(gemini.candidates[0].kind, CandidateKind::Shim);
    assert_eq!(
        discovery.selected_path(CliTool::GeminiCli),
        Some(explicit_file.as_path())
    );
}

#[test]
fn explicit_locations_come_after_path_and_detect_all_four_tools() {
    let root = SyntheticDir::new("explicitas");
    let path_dir = root.mkdir("path-bin");
    let explicit_dir = root.mkdir("explicit-bin");
    let explicit_opencode = root.file("Herramientas manuales/opencode.cmd");
    let explicit_gemini = root.file("Otra carpeta/gemini.exe");

    let path_codex = path_dir.join("codex.cmd");
    let explicit_codex = explicit_dir.join("codex.exe");
    let claude_path = explicit_dir.join("claude.bat");
    write_file(&path_codex);
    write_file(&explicit_codex);
    write_file(&claude_path);

    let request =
        DiscoveryRequest::new(Some(join_paths(&[&path_dir]))).with_explicit_locations(vec![
            explicit_dir.clone(),
            explicit_opencode.clone(),
            explicit_gemini.clone(),
        ]);
    let discovery = discover(&request).expect("descubrimiento válido");
    let report = discovery.report();

    let codex = report.tool(CliTool::Codex).expect("resultado codex");
    assert_eq!(codex.candidates.len(), 2);
    assert!(codex.candidates[0].selected);
    assert_eq!(
        codex.candidates[0].origin,
        LocationRef::PathEntry { index: 0 }
    );
    assert_eq!(codex.candidates[0].extension, ".cmd");
    assert!(!codex.candidates[1].selected);
    assert_eq!(
        codex.candidates[1].origin,
        LocationRef::ExplicitLocation { index: 0 }
    );
    assert_eq!(codex.candidates[1].extension, ".exe");
    assert_eq!(
        discovery.selected_path(CliTool::Codex),
        Some(path_codex.as_path())
    );
    assert_eq!(
        discovery.candidate_path(&codex.candidates[1].candidate_id),
        Some(explicit_codex.as_path())
    );

    let opencode = report.tool(CliTool::OpenCode).expect("resultado opencode");
    assert_eq!(opencode.candidates.len(), 1);
    assert_eq!(
        opencode.candidates[0].origin,
        LocationRef::ExplicitLocation { index: 1 }
    );
    assert_eq!(opencode.candidates[0].kind, CandidateKind::Shim);

    let claude = report.tool(CliTool::ClaudeCode).expect("resultado claude");
    assert_eq!(claude.candidates.len(), 1);
    assert_eq!(
        claude.candidates[0].origin,
        LocationRef::ExplicitLocation { index: 0 }
    );
    assert_eq!(claude.candidates[0].extension, ".bat");
    assert_eq!(claude.candidates[0].kind, CandidateKind::Shim);

    let gemini = report.tool(CliTool::GeminiCli).expect("resultado gemini");
    assert_eq!(gemini.candidates.len(), 1);
    assert_eq!(
        gemini.candidates[0].origin,
        LocationRef::ExplicitLocation { index: 2 }
    );
    assert_eq!(gemini.candidates[0].extension, ".exe");
    assert_eq!(gemini.candidates[0].kind, CandidateKind::Executable);
    assert_eq!(report.summary.detected_tools, 4);
    assert_eq!(report.summary.not_found_tools, 0);
}

#[test]
fn exact_explicit_file_is_accepted_even_if_pathext_excludes_its_extension() {
    let root = SyntheticDir::new("archivo-explicito");
    let ps1_file = root.file("herramienta exacta/claude.ps1");
    let request = DiscoveryRequest::new(Some(os("")))
        .with_path_ext_env(Some(os(".EXE")))
        .with_explicit_location(ps1_file.clone());

    let discovery = discover(&request).expect("descubrimiento válido");
    let report = discovery.report();
    let claude = report.tool(CliTool::ClaudeCode).expect("resultado claude");
    assert_eq!(claude.status, ToolStatus::Detected);
    assert_eq!(claude.candidates.len(), 1);
    assert_eq!(claude.candidates[0].extension, ".ps1");
    assert_eq!(claude.candidates[0].kind, CandidateKind::Shim);
    assert_eq!(
        discovery.selected_path(CliTool::ClaudeCode),
        Some(ps1_file.as_path())
    );
}

#[test]
fn duplicate_locations_and_case_or_separator_variants_consolidate_candidates() {
    let root = SyntheticDir::new("duplicados");
    let bin = root.mkdir("bin");
    let codex_path = bin.join("codex.exe");
    let opencode_path = bin.join("opencode.exe");
    write_file(&codex_path);
    write_file(&opencode_path);

    let normal = bin.to_string_lossy().into_owned();
    let trailing = format!("{normal}\\");
    let slashes_and_dots = format!("{}/./sub/../", normal.replace('\\', "/"));
    let upper = normal.to_uppercase();
    let path_env = os(format!("{normal};{trailing};{slashes_and_dots};{upper}"));

    let request = DiscoveryRequest::new(Some(path_env))
        .with_explicit_locations(vec![bin.clone(), opencode_path.clone()]);
    let discovery = discover(&request).expect("descubrimiento válido");
    let report = discovery.report();

    let codex = report.tool(CliTool::Codex).expect("resultado codex");
    assert_eq!(codex.candidates.len(), 1);
    assert_eq!(codex.selected_candidate_id.as_deref(), Some("codex-01"));
    assert_eq!(
        codex.candidates[0].origin,
        LocationRef::PathEntry { index: 0 }
    );
    assert_eq!(
        codex.candidates[0].duplicate_origins,
        vec![
            LocationRef::PathEntry { index: 1 },
            LocationRef::PathEntry { index: 2 },
            LocationRef::PathEntry { index: 3 },
            LocationRef::ExplicitLocation { index: 0 },
        ]
    );
    assert_eq!(
        discovery.selected_path(CliTool::Codex),
        Some(codex_path.as_path())
    );

    let opencode = report.tool(CliTool::OpenCode).expect("resultado opencode");
    assert_eq!(opencode.candidates.len(), 1);
    assert_eq!(
        opencode.candidates[0].duplicate_origins,
        vec![
            LocationRef::PathEntry { index: 1 },
            LocationRef::PathEntry { index: 2 },
            LocationRef::PathEntry { index: 3 },
            LocationRef::ExplicitLocation { index: 0 },
            LocationRef::ExplicitLocation { index: 1 },
        ]
    );
    assert_eq!(
        discovery.selected_path(CliTool::OpenCode),
        Some(opencode_path.as_path())
    );

    let duplicate_diagnostics: Vec<&DiscoveryDiagnostic> = report
        .diagnostics
        .iter()
        .filter(|diagnostic| matches!(diagnostic, DiscoveryDiagnostic::DuplicateLocation { .. }))
        .collect();
    assert_eq!(duplicate_diagnostics.len(), 4);
    assert!(
        duplicate_diagnostics.contains(&&DiscoveryDiagnostic::DuplicateLocation {
            source: LocationRef::PathEntry { index: 1 },
            related: LocationRef::PathEntry { index: 0 },
        })
    );
    assert!(
        duplicate_diagnostics.contains(&&DiscoveryDiagnostic::DuplicateLocation {
            source: LocationRef::PathEntry { index: 2 },
            related: LocationRef::PathEntry { index: 0 },
        })
    );
    assert!(
        duplicate_diagnostics.contains(&&DiscoveryDiagnostic::DuplicateLocation {
            source: LocationRef::PathEntry { index: 3 },
            related: LocationRef::PathEntry { index: 0 },
        })
    );
    assert!(
        duplicate_diagnostics.contains(&&DiscoveryDiagnostic::DuplicateLocation {
            source: LocationRef::ExplicitLocation { index: 0 },
            related: LocationRef::PathEntry { index: 0 },
        })
    );

    assert_eq!(report.summary.candidates, 2);
    assert_eq!(report.summary.duplicate_candidate_references, 9);
}

#[test]
fn different_extensions_in_same_directory_are_distinct_candidates_not_duplicates() {
    let root = SyntheticDir::new("mismo-directorio");
    let bin = root.mkdir("bin");
    write_file(&bin.join("codex.exe"));
    write_file(&bin.join("codex.cmd"));
    write_file(&bin.join("codex.ps1"));

    let report = trace_cli::discover_report(&DiscoveryRequest::new(Some(join_paths(&[&bin]))))
        .expect("informe válido");
    let codex = report.tool(CliTool::Codex).expect("resultado codex");
    assert_eq!(codex.candidates.len(), 3);
    assert!(codex
        .candidates
        .iter()
        .all(|candidate| candidate.duplicate_origins.is_empty()));
    assert_eq!(report.summary.duplicate_candidate_references, 0);
    assert!(codex.candidates[0].extension == ".exe" && codex.candidates[0].selected);
}

#[test]
fn absence_of_tools_and_nonexistent_explicit_locations_report_not_found() {
    let root = SyntheticDir::new("ausencia");
    let empty = root.mkdir("vacio");
    let missing = root.join("no-existe-sintetico");

    let request =
        DiscoveryRequest::new(Some(join_paths(&[&empty]))).with_explicit_location(missing);
    let report = trace_cli::discover_report(&request).expect("informe válido");

    for tool in CliTool::ALL {
        let result = report.tool(tool).expect("resultado de herramienta");
        assert_eq!(result.status, ToolStatus::NotFound);
        assert!(result.candidates.is_empty());
        assert_eq!(result.selected_candidate_id, None);
    }
    assert_eq!(report.summary.detected_tools, 0);
    assert_eq!(report.summary.not_found_tools, 4);
    assert_eq!(report.summary.candidates, 0);
    assert!(matches!(
        report.diagnostics.as_slice(),
        [DiscoveryDiagnostic::ExplicitLocationNotFound { location_index: 0 }]
    ));
    let json = serde_json::to_string(&report).expect("JSON válido");
    assert!(!json.contains("no-existe-sintetico"));
    assert!(!json.contains("trace-cli-sintetico-"));
}

#[test]
fn path_entry_that_is_a_file_or_a_directory_named_like_a_candidate_is_diagnosed() {
    let root = SyntheticDir::new("no-regular");
    let file_as_path_entry = root.file("archivo-suelto.txt");
    let bin = root.mkdir("bin");
    root.mkdir("bin/codex.exe");

    let path_env = os(format!(
        "{};{}",
        file_as_path_entry.to_string_lossy(),
        bin.to_string_lossy()
    ));
    let report =
        trace_cli::discover_report(&DiscoveryRequest::new(Some(path_env))).expect("informe válido");

    assert_eq!(
        report.tool(CliTool::Codex).expect("resultado codex").status,
        ToolStatus::NotFound
    );
    assert!(report
        .diagnostics
        .contains(&DiscoveryDiagnostic::PathEntryNotDirectory { entry_index: 0 }));
    assert!(report
        .diagnostics
        .contains(&DiscoveryDiagnostic::CandidateNotRegularFile {
            tool: CliTool::Codex,
            extension: ".exe".to_owned(),
            source: LocationRef::PathEntry { index: 1 },
        }));
    let json = serde_json::to_string(&report).expect("JSON válido");
    assert!(!json.contains("archivo-suelto"));
    assert!(!json.contains("trace-cli-sintetico-"));
}

#[test]
fn explicit_file_name_and_extension_errors_are_static_and_do_not_leak_paths() {
    let root = SyntheticDir::new("explicitas-errores");
    let unsupported_name = root.file("random-name.exe");
    let unsupported_extension = root.file("codex.txt");
    let no_extension = root.file("codex");
    let valid = root.file("gemini.cmd");
    let missing = root.join("ruta-privada-sintetica-xyz");

    let request = DiscoveryRequest::new(Some(os(""))).with_explicit_locations(vec![
        unsupported_name,
        unsupported_extension,
        no_extension,
        valid.clone(),
        missing,
    ]);
    let discovery = discover(&request).expect("descubrimiento válido");
    let report = discovery.report();

    assert!(report
        .diagnostics
        .contains(&DiscoveryDiagnostic::ExplicitFileUnsupportedName { location_index: 0 }));
    assert!(report
        .diagnostics
        .contains(&DiscoveryDiagnostic::ExplicitFileUnsupportedExtension {
            location_index: 1,
            tool: CliTool::Codex,
        }));
    assert!(report
        .diagnostics
        .contains(&DiscoveryDiagnostic::ExplicitFileUnsupportedExtension {
            location_index: 2,
            tool: CliTool::Codex,
        }));
    assert!(report
        .diagnostics
        .contains(&DiscoveryDiagnostic::ExplicitLocationNotFound { location_index: 4 }));

    let gemini = report.tool(CliTool::GeminiCli).expect("resultado gemini");
    assert_eq!(gemini.candidates.len(), 1);
    assert_eq!(
        gemini.candidates[0].origin,
        LocationRef::ExplicitLocation { index: 3 }
    );
    assert_eq!(gemini.candidates[0].extension, ".cmd");
    assert_eq!(gemini.candidates[0].kind, CandidateKind::Shim);
    assert_eq!(
        discovery.selected_path(CliTool::GeminiCli),
        Some(valid.as_path())
    );

    let json = serde_json::to_string(&report).expect("JSON válido");
    let debug_report = format!("{report:?}");
    let debug_discovery = format!("{discovery:?}");
    let debug_request = format!("{request:?}");
    for rendered in [&json, &debug_report, &debug_discovery, &debug_request] {
        assert!(!rendered.contains("trace-cli-sintetico-"));
        assert!(!rendered.contains("ruta-privada-sintetica-xyz"));
        assert!(!rendered.contains("random-name"));
        assert!(!rendered.contains("codex.txt"));
    }
    assert!(debug_discovery.contains("GeminiCli"));
    assert!(debug_discovery.contains("gemini_cli-01"));
    assert_eq!(
        discovery.candidate_path("gemini_cli-01"),
        Some(valid.as_path())
    );
}

#[test]
fn relative_entries_and_current_directory_are_never_used_implicitly() {
    let root = SyntheticDir::new("cwd-relativo");
    write_file(&root.path().join("codex.exe"));

    let _guard = CwdGuard::enter(root.path());
    let request = DiscoveryRequest::new(Some(os(".;;.\\bin;C:relative;\\root")))
        .with_explicit_locations(vec![
            PathBuf::from("."),
            PathBuf::from("codex.exe"),
            PathBuf::from(".\\codex.exe"),
        ]);
    let report = trace_cli::discover_report(&request).expect("informe válido");

    for tool in CliTool::ALL {
        let result = report.tool(tool).expect("resultado de herramienta");
        assert_eq!(result.status, ToolStatus::NotFound);
        assert!(result.candidates.is_empty());
    }
    let relative_path_entries: Vec<usize> = report
        .diagnostics
        .iter()
        .filter_map(|diagnostic| match diagnostic {
            DiscoveryDiagnostic::PathEntryRelative { entry_index } => Some(*entry_index),
            _ => None,
        })
        .collect();
    assert_eq!(relative_path_entries, vec![0, 2, 3, 4]);
    let relative_explicit: Vec<usize> = report
        .diagnostics
        .iter()
        .filter_map(|diagnostic| match diagnostic {
            DiscoveryDiagnostic::ExplicitLocationRelative { location_index } => {
                Some(*location_index)
            }
            _ => None,
        })
        .collect();
    assert_eq!(relative_explicit, vec![0, 1, 2]);
}

#[test]
fn rejects_unc_device_verbatim_url_and_explicit_relative_locations() {
    let entries = [
        r"\\server\share\bin",
        r"//server/share",
        r"\\?\C:\tools",
        r"\\.\pipe\trace",
        "https://example.invalid/bin",
        "file:///C:/tools",
    ];
    let path_env = os(entries.join(";"));
    let explicit: Vec<PathBuf> = entries.iter().map(PathBuf::from).collect();
    let request = DiscoveryRequest::new(Some(path_env)).with_explicit_locations(explicit);

    let report = trace_cli::discover_report(&request).expect("informe válido");
    for tool in CliTool::ALL {
        assert_eq!(
            report.tool(tool).expect("resultado de herramienta").status,
            ToolStatus::NotFound
        );
    }
    let path_non_local: Vec<usize> = report
        .diagnostics
        .iter()
        .filter_map(|diagnostic| match diagnostic {
            DiscoveryDiagnostic::PathEntryNonLocal { entry_index } => Some(*entry_index),
            _ => None,
        })
        .collect();
    assert_eq!(path_non_local, vec![0, 1, 2, 3, 4, 5]);
    let explicit_non_local: Vec<usize> = report
        .diagnostics
        .iter()
        .filter_map(|diagnostic| match diagnostic {
            DiscoveryDiagnostic::ExplicitLocationNonLocal { location_index } => {
                Some(*location_index)
            }
            _ => None,
        })
        .collect();
    assert_eq!(explicit_non_local, vec![0, 1, 2, 3, 4, 5]);
    assert!(report.effective_extensions.len() == 5);

    let json = serde_json::to_string(&report).expect("JSON válido");
    for forbidden in ["server", "example.invalid", "pipe", "file:///"] {
        assert!(
            !json.contains(forbidden),
            "el JSON no debe incluir {forbidden}"
        );
    }

    let explicit_relative = DiscoveryRequest::new(Some(os(""))).with_explicit_locations(vec![
        PathBuf::from("."),
        PathBuf::from("bin"),
        PathBuf::from("..\\fuera"),
        PathBuf::from("%LOCALAPPDATA%\\bin"),
    ]);
    let relative_report = trace_cli::discover_report(&explicit_relative).expect("informe válido");
    let indices: Vec<usize> = relative_report
        .diagnostics
        .iter()
        .filter_map(|diagnostic| match diagnostic {
            DiscoveryDiagnostic::ExplicitLocationRelative { location_index } => {
                Some(*location_index)
            }
            _ => None,
        })
        .collect();
    assert_eq!(indices, vec![0, 1, 2, 3]);
}

#[test]
fn malformed_explicit_paths_are_rejected_without_leaking_them() {
    let root = SyntheticDir::new("invalidas");
    let invalid_paths = vec![
        root.join("bad|name"),
        root.join("bad?name"),
        root.join("bad<name"),
        root.join("name:stream"),
        root.join("CON"),
    ];
    let request = DiscoveryRequest::new(Some(os(""))).with_explicit_locations(invalid_paths);
    let report = trace_cli::discover_report(&request).expect("informe válido");
    let invalid_indices: Vec<usize> = report
        .diagnostics
        .iter()
        .filter_map(|diagnostic| match diagnostic {
            DiscoveryDiagnostic::ExplicitLocationInvalid { location_index } => {
                Some(*location_index)
            }
            _ => None,
        })
        .collect();
    assert_eq!(invalid_indices, vec![0, 1, 2, 3, 4]);
    let json = serde_json::to_string(&report).expect("JSON válido");
    assert!(!json.contains("trace-cli-sintetico-"));
    assert!(!json.contains("bad|name"));
    assert!(!json.contains("bad?name"));
    let _ = fs::metadata(root.path()).expect("el directorio sintético permanece");
}

#[test]
fn report_is_serializable_roundtrippable_deterministic_and_path_free() {
    let root = SyntheticDir::new("contrato");
    let bin = root.mkdir("bin");
    let codex_path = bin.join("codex.exe");
    write_file(&codex_path);
    write_file(&bin.join("claude.cmd"));
    let request = DiscoveryRequest::new(Some(join_paths(&[&bin])))
        .with_explicit_location(root.join("no-existe-privado"));

    let first = discover(&request).expect("primer descubrimiento");
    let second = discover(&request).expect("segundo descubrimiento");
    assert_eq!(first.report(), second.report());

    let report = first.report();
    assert_eq!(
        report.contract_version,
        trace_cli::DiscoveryContractVersion::CURRENT
    );
    let json = serde_json::to_string(report).expect("JSON válido");
    let parsed: serde_json::Value = serde_json::from_str(&json).expect("JSON parseable");
    let object = parsed.as_object().expect("objeto raíz");
    let mut keys: Vec<&str> = object.keys().map(String::as_str).collect();
    keys.sort_unstable();
    assert_eq!(
        keys,
        vec![
            "contract_version",
            "diagnostics",
            "effective_extensions",
            "summary",
            "tools"
        ]
    );
    assert_eq!(object["contract_version"], serde_json::json!("0.1"));
    let roundtrip: trace_cli::DiscoveryReport =
        serde_json::from_str(&json).expect("roundtrip de informe válido");
    assert_eq!(&roundtrip, report);

    let candidates = report
        .tool(CliTool::Codex)
        .expect("codex")
        .candidates
        .as_slice();
    assert_eq!(candidates.len(), 1);
    assert_eq!(candidates[0].candidate_id, "codex-01");
    let candidate_value = serde_json::to_value(&candidates[0]).expect("candidato JSON");
    let candidate_object = candidate_value.as_object().expect("objeto candidato");
    assert!(candidate_object.contains_key("origin"));
    assert!(!candidate_object.contains_key("duplicate_origins"));
    assert!(!candidate_object.contains_key("path"));
    assert_eq!(candidate_object["kind"], serde_json::json!("executable"));
    assert_eq!(candidate_object["selected"], serde_json::json!(true));

    for rendered in [
        json.clone(),
        format!("{report:?}"),
        format!("{first:?}"),
        format!("{request:?}"),
    ] {
        assert!(!rendered.contains("trace-cli-sintetico-"));
        assert!(!rendered.contains("no-existe-privado"));
        assert!(!rendered.contains("codex.exe"));
        assert!(!rendered.contains("claude.cmd"));
    }
    assert_eq!(
        first.selected_path(CliTool::Codex),
        Some(codex_path.as_path())
    );
}
