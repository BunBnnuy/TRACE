use std::ffi::OsString;
use std::path::PathBuf;

use trace_cli::{
    discover_report, CandidateKind, CliTool, DiscoveryContractVersion, DiscoveryDiagnostic,
    DiscoveryError, DiscoveryRequest, ExtensionDescriptor, ToolStatus, DEFAULT_PATH_EXT,
    MAX_EXPLICIT_LOCATIONS, MAX_PATH_ENTRIES, MAX_PATH_EXT_ENTRIES,
};

fn os(value: impl Into<String>) -> OsString {
    OsString::from(value.into())
}

fn expected_default_extensions() -> Vec<ExtensionDescriptor> {
    vec![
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
}

#[test]
fn absent_path_is_reported_and_never_searched() {
    let request = DiscoveryRequest::new(None);
    assert_eq!(request.explicit_location_count(), 0);
    let report = discover_report(&request).expect("informe válido");

    assert_eq!(report.contract_version, DiscoveryContractVersion::CURRENT);
    assert_eq!(report.effective_extensions, expected_default_extensions());
    assert_eq!(
        report
            .tools
            .iter()
            .map(|entry| entry.tool)
            .collect::<Vec<_>>(),
        CliTool::ALL
    );
    for tool in CliTool::ALL {
        let result = report.tool(tool).expect("resultado de herramienta");
        assert_eq!(result.status, ToolStatus::NotFound);
        assert!(result.candidates.is_empty());
        assert_eq!(result.selected_candidate_id, None);
    }
    assert_eq!(report.summary.detected_tools, 0);
    assert_eq!(report.summary.not_found_tools, 4);
    assert_eq!(report.summary.candidates, 0);
    assert_eq!(report.summary.duplicate_candidate_references, 0);
    assert_eq!(report.summary.diagnostics, 1);
    assert_eq!(
        report.diagnostics,
        vec![DiscoveryDiagnostic::PathEnvironmentMissing]
    );

    let json = serde_json::to_string(&report).expect("JSON válido");
    assert!(json.contains(r#""contract_version":"0.1""#));
    assert!(json.contains(r#""code":"path_environment_missing""#));
    assert!(!json.contains("available"));
    assert!(!json.contains("authenticated"));
    assert!(!json.contains("models"));
    assert!(!json.contains("vision"));
    let roundtrip: trace_cli::DiscoveryReport =
        serde_json::from_str(&json).expect("roundtrip válido");
    assert_eq!(roundtrip, report);
}

#[test]
fn empty_path_is_not_missing_path_and_does_not_emit_diagnostics() {
    let request = DiscoveryRequest::new(Some(os("")));
    let report = discover_report(&request).expect("informe válido");
    assert!(report.diagnostics.is_empty());
    assert_eq!(report.summary.not_found_tools, 4);
    assert_eq!(report.summary.detected_tools, 0);
}

#[test]
fn relative_and_nonlocal_entries_are_rejected_with_static_diagnostics() {
    let path_env = os(".;bin;C:relativo;\\raiz;\\\\servidor\\recurso;https://ejemplo.invalid/x");
    let explicit = vec![
        PathBuf::from("."),
        PathBuf::from("bin"),
        PathBuf::from("C:relativo"),
        PathBuf::from(r"\\servidor\recurso"),
        PathBuf::from("https://ejemplo.invalid/x"),
    ];
    let request = DiscoveryRequest::new(Some(path_env)).with_explicit_locations(explicit);
    let report = discover_report(&request).expect("informe válido");

    let path_relative: Vec<usize> = report
        .diagnostics
        .iter()
        .filter_map(|diagnostic| match diagnostic {
            DiscoveryDiagnostic::PathEntryRelative { entry_index } => Some(*entry_index),
            _ => None,
        })
        .collect();
    assert_eq!(path_relative, vec![0, 1, 2, 3]);
    let path_non_local: Vec<usize> = report
        .diagnostics
        .iter()
        .filter_map(|diagnostic| match diagnostic {
            DiscoveryDiagnostic::PathEntryNonLocal { entry_index } => Some(*entry_index),
            _ => None,
        })
        .collect();
    assert_eq!(path_non_local, vec![4, 5]);
    let explicit_relative: Vec<usize> = report
        .diagnostics
        .iter()
        .filter_map(|diagnostic| match diagnostic {
            DiscoveryDiagnostic::ExplicitLocationRelative { location_index } => {
                Some(*location_index)
            }
            _ => None,
        })
        .collect();
    assert_eq!(explicit_relative, vec![0, 1, 2]);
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
    assert_eq!(explicit_non_local, vec![3, 4]);
    assert_eq!(
        report
            .tools
            .iter()
            .filter(|t| t.status == ToolStatus::NotFound)
            .count(),
        4
    );

    let json = serde_json::to_string(&report).expect("JSON válido");
    for forbidden in ["servidor", "ejemplo.invalid", "relativo", "bin"] {
        assert!(!json.contains(forbidden), "no debe aparecer {forbidden}");
    }
    for diagnostic in &report.diagnostics {
        assert!(!diagnostic.code().is_empty());
        let encoded = serde_json::to_string(diagnostic).expect("diagnóstico JSON");
        assert!(encoded.contains(diagnostic.code()));
    }
}

#[test]
fn pathext_is_normalized_deduplicated_and_ordered() {
    let request = DiscoveryRequest::new(Some(os(""))).with_path_ext_env(Some(os(
        " .CMD ; .EXE ; .cmd ; .VBS ; sin-punto ; .PS1 ; .EXE ",
    )));
    let report = discover_report(&request).expect("informe válido");
    assert_eq!(
        report.effective_extensions,
        vec![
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
    assert!(report.diagnostics.is_empty());

    let blank =
        discover_report(&DiscoveryRequest::new(Some(os(""))).with_path_ext_env(Some(os("   "))))
            .expect("informe válido");
    assert_eq!(blank.effective_extensions, expected_default_extensions());
    assert!(blank.diagnostics.is_empty());

    let empty =
        discover_report(&DiscoveryRequest::new(Some(os(""))).with_path_ext_env(Some(os(""))))
            .expect("informe válido");
    assert_eq!(empty.effective_extensions, expected_default_extensions());
    assert!(empty.diagnostics.is_empty());

    let unsupported = discover_report(
        &DiscoveryRequest::new(Some(os(""))).with_path_ext_env(Some(os(".VBS;.JS"))),
    )
    .expect("informe válido");
    assert!(unsupported.effective_extensions.is_empty());
    assert_eq!(
        unsupported.diagnostics,
        vec![DiscoveryDiagnostic::NoSupportedPathExtensions]
    );
    assert_eq!(DEFAULT_PATH_EXT, ".COM;.EXE;.BAT;.CMD;.PS1");
}

#[test]
fn configuration_limits_return_static_errors_without_paths() {
    let path_segments: Vec<String> = (0..=MAX_PATH_ENTRIES)
        .map(|index| format!(r"C:\entrada-{index}"))
        .collect();
    let error = discover_report(&DiscoveryRequest::new(Some(os(path_segments.join(";")))))
        .expect_err("debe superar el límite de PATH");
    assert_eq!(
        error,
        DiscoveryError::TooManyPathEntries {
            supplied: MAX_PATH_ENTRIES + 1,
            max: MAX_PATH_ENTRIES,
        }
    );
    assert_eq!(error.code(), "too_many_path_entries");
    assert!(!error.to_string().contains(r"C:\"));
    assert_eq!(
        serde_json::to_value(&error).expect("error JSON"),
        serde_json::json!({
            "code": "too_many_path_entries",
            "supplied": MAX_PATH_ENTRIES + 1,
            "max": MAX_PATH_ENTRIES
        })
    );

    let explicit: Vec<PathBuf> = (0..=MAX_EXPLICIT_LOCATIONS)
        .map(|index| PathBuf::from(format!(r"C:\entrada-{index}")))
        .collect();
    let error =
        discover_report(&DiscoveryRequest::new(Some(os(""))).with_explicit_locations(explicit))
            .expect_err("debe superar el límite explícito");
    assert_eq!(
        error,
        DiscoveryError::TooManyExplicitLocations {
            supplied: MAX_EXPLICIT_LOCATIONS + 1,
            max: MAX_EXPLICIT_LOCATIONS,
        }
    );
    assert_eq!(error.code(), "too_many_explicit_locations");

    let path_ext_segments: Vec<&str> = (0..=MAX_PATH_EXT_ENTRIES).map(|_| ".EXE").collect();
    let error = discover_report(
        &DiscoveryRequest::new(Some(os("")))
            .with_path_ext_env(Some(os(path_ext_segments.join(";")))),
    )
    .expect_err("debe superar el límite de PATHEXT");
    assert_eq!(
        error,
        DiscoveryError::TooManyPathExtEntries {
            supplied: MAX_PATH_EXT_ENTRIES + 1,
            max: MAX_PATH_EXT_ENTRIES,
        }
    );
    assert_eq!(error.code(), "too_many_path_ext_entries");
    assert!(!error.to_string().contains(".EXE"));
}

#[test]
fn tool_kind_status_and_diagnostic_serialization_is_stable() {
    let cases = [
        (CliTool::Codex, "codex", "codex"),
        (CliTool::OpenCode, "opencode", "opencode"),
        (CliTool::ClaudeCode, "claude_code", "claude"),
        (CliTool::GeminiCli, "gemini_cli", "gemini"),
    ];
    for (tool, id, command_stem) in cases {
        assert_eq!(tool.id(), id);
        assert_eq!(tool.command_stem(), command_stem);
        assert_eq!(
            serde_json::to_string(&tool).expect("tool JSON"),
            format!("\"{id}\"")
        );
        assert_eq!(tool.to_string(), id);
    }
    assert_eq!(
        serde_json::to_string(&ToolStatus::Detected).expect("estado JSON"),
        "\"detected\""
    );
    assert_eq!(
        serde_json::to_string(&ToolStatus::NotFound).expect("estado JSON"),
        "\"not_found\""
    );
    assert_eq!(
        serde_json::to_string(&CandidateKind::Executable).expect("clase JSON"),
        "\"executable\""
    );
    assert_eq!(
        serde_json::to_string(&CandidateKind::Shim).expect("clase JSON"),
        "\"shim\""
    );
    assert_eq!(DiscoveryContractVersion::CURRENT.to_string(), "0.1");
    assert_eq!(DiscoveryContractVersion::AS_STR, "0.1");
}
