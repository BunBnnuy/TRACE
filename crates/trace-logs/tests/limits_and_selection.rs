mod common;

use std::path::PathBuf;

use common::{session, SyntheticDir};
use trace_logs::{
    preview_logs, LogLimits, LogPreviewRequest, OmissionReason, SourceFormat, SourceStatus,
    UncertaintyKind, MAX_OMISSION_DETAILS,
};

fn base_request(id: &str, sources: Vec<PathBuf>) -> LogPreviewRequest {
    LogPreviewRequest::new(
        id,
        session("2026-12-28T10:00:00Z", "2026-12-28T10:05:00Z"),
        sources,
    )
}

#[test]
fn per_file_byte_limit_keeps_complete_prefix_and_reports_truncation() {
    let dir = SyntheticDir::new("limite-archivo");
    let first = "2026-12-28T10:00:00Z INFO primera linea\n";
    let second = "2026-12-28T10:00:01Z INFO segunda linea SINTETICO_PARCIAL_123456789\n";
    let third = "2026-12-28T10:00:02Z ERROR tercera linea SINTETICO_FUERA_DE_LIMITE\n";
    let content = format!("{first}{second}{third}");
    let file_len = content.len() as u64;
    let path = dir.write("sintetico-grande.log", &content);

    // Corte dentro de la segunda línea: se conserva la primera y se descarta el resto.
    let cut_inside_second = first.len() + 12;
    let request = base_request("sesion-limite-01", vec![path.clone()]).with_limits(LogLimits {
        max_bytes_per_file: cut_inside_second,
        ..LogLimits::default()
    });
    let preview = preview_logs(&request).expect("vista previa truncada");
    assert_eq!(preview.entries.len(), 1);
    assert_eq!(preview.entries[0].message, "primera linea");
    assert_eq!(preview.summary.truncated_sources, 1);
    assert_eq!(preview.sources[0].bytes_read, cut_inside_second as u64);
    assert_eq!(preview.sources[0].bytes_processed, first.len() as u64);
    assert_eq!(preview.sources[0].entries_included, 1);
    assert_eq!(preview.sources[0].lines_omitted, 0);
    let expected_unexamined = file_len - cut_inside_second as u64;
    assert_eq!(
        preview.sources[0].status,
        SourceStatus::Processed {
            truncated: true,
            unexamined_bytes: Some(expected_unexamined),
        }
    );
    assert_eq!(preview.omissions.total, 0);
    assert_eq!(
        preview.uncertainties,
        vec![trace_logs::Uncertainty {
            kind: UncertaintyKind::SourceTruncated {
                unexamined_bytes: expected_unexamined,
                partial_trailing_line_discarded: true,
            },
            source_id: Some("source-01".to_owned()),
            line: None,
            entry_id: None,
        }]
    );
    let serialized = serde_json::to_string(&preview).expect("serializar truncamiento");
    assert!(!serialized.contains("SINTETICO_PARCIAL"));
    assert!(!serialized.contains("SINTETICO_FUERA_DE_LIMITE"));
    assert!(!serialized.contains("segunda linea"));
    assert!(!serialized.contains("sintetico-grande.log"));

    // Corte exacto justo después del salto de línea: no hay línea parcial pendiente.
    let cut_at_newline = first.len();
    let request = base_request("sesion-limite-02", vec![path.clone()]).with_limits(LogLimits {
        max_bytes_per_file: cut_at_newline,
        ..LogLimits::default()
    });
    let preview = preview_logs(&request).expect("vista previa corte exacto");
    assert_eq!(preview.entries.len(), 1);
    assert_eq!(preview.sources[0].bytes_processed, first.len() as u64);
    assert_eq!(
        preview.uncertainties,
        vec![trace_logs::Uncertainty {
            kind: UncertaintyKind::SourceTruncated {
                unexamined_bytes: file_len - cut_at_newline as u64,
                partial_trailing_line_discarded: false,
            },
            source_id: Some("source-01".to_owned()),
            line: None,
            entry_id: None,
        }]
    );

    // Prefijo sin ningún salto de línea: no se procesa nada y se reporta el corte.
    let cut_inside_first = 10;
    let request = base_request("sesion-limite-03", vec![path]).with_limits(LogLimits {
        max_bytes_per_file: cut_inside_first,
        ..LogLimits::default()
    });
    let preview = preview_logs(&request).expect("vista previa prefijo mínimo");
    assert!(preview.entries.is_empty());
    assert_eq!(preview.sources[0].bytes_read, cut_inside_first as u64);
    assert_eq!(preview.sources[0].bytes_processed, 0);
    assert_eq!(preview.omissions.total, 0);
    assert_eq!(
        preview.uncertainties,
        vec![trace_logs::Uncertainty {
            kind: UncertaintyKind::SourceTruncated {
                unexamined_bytes: file_len - cut_inside_first as u64,
                partial_trailing_line_discarded: true,
            },
            source_id: Some("source-01".to_owned()),
            line: None,
            entry_id: None,
        }]
    );
}

#[test]
fn total_byte_budget_skips_or_truncates_remaining_sources() {
    let dir = SyntheticDir::new("presupuesto-total");
    let first = "2026-12-28T10:00:00Z INFO fuente uno\n";
    let second = "2026-12-28T10:00:01Z INFO fuente dos SINTETICO_FUENTE_DOS\n";
    let third = "2026-12-28T10:00:02Z INFO fuente tres SINTETICO_FUENTE_TRES\n";
    let a = dir.write("a.log", first);
    let b = dir.write("b.log", second);
    let c = dir.write("c.log", third);

    // Presupuesto exacto para la primera fuente: las demás no se abren.
    let request = base_request(
        "sesion-presupuesto-01",
        vec![a.clone(), b.clone(), c.clone()],
    )
    .with_limits(LogLimits {
        max_total_bytes: first.len(),
        ..LogLimits::default()
    });
    let preview = preview_logs(&request).expect("vista previa presupuesto exacto");
    assert_eq!(preview.entries.len(), 1);
    assert_eq!(preview.entries[0].message, "fuente uno");
    assert_eq!(preview.summary.bytes_read, first.len() as u64);
    assert_eq!(preview.summary.processed_sources, 1);
    assert_eq!(preview.summary.skipped_sources, 2);
    assert_eq!(preview.sources[1].bytes_read, 0);
    assert_eq!(preview.sources[2].bytes_read, 0);
    assert_eq!(
        preview.sources[1].status,
        SourceStatus::Skipped {
            reason: OmissionReason::TotalByteBudgetExhausted
        }
    );
    assert_eq!(
        preview.sources[2].status,
        SourceStatus::Skipped {
            reason: OmissionReason::TotalByteBudgetExhausted
        }
    );
    assert_eq!(preview.sources[1].format, Some(SourceFormat::Text));
    assert_eq!(preview.omissions.total, 2);
    let budget_omissions = preview
        .omissions
        .by_reason
        .iter()
        .find(|count| count.reason == OmissionReason::TotalByteBudgetExhausted)
        .expect("omisiones por presupuesto");
    assert_eq!(budget_omissions.count, 2);
    assert!(preview.uncertainties.iter().any(|uncertainty| {
        uncertainty.kind == UncertaintyKind::TotalByteBudgetExhausted
            && uncertainty.source_id.is_none()
            && uncertainty.line.is_none()
    }));
    let serialized = serde_json::to_string(&preview).expect("serializar presupuesto");
    assert!(!serialized.contains("SINTETICO_FUENTE_DOS"));
    assert!(!serialized.contains("SINTETICO_FUENTE_TRES"));

    // Presupuesto para la primera fuente y 10 bytes de la segunda.
    let partial_budget = first.len() + 10;
    let request = base_request("sesion-presupuesto-02", vec![a, b, c]).with_limits(LogLimits {
        max_bytes_per_file: 1_000,
        max_total_bytes: partial_budget,
        ..LogLimits::default()
    });
    let preview = preview_logs(&request).expect("vista previa presupuesto parcial");
    assert_eq!(preview.entries.len(), 1);
    assert_eq!(preview.summary.bytes_read, partial_budget as u64);
    assert_eq!(preview.summary.processed_sources, 2);
    assert_eq!(preview.summary.truncated_sources, 1);
    assert_eq!(preview.summary.skipped_sources, 1);
    assert_eq!(preview.sources[1].bytes_read, 10);
    assert_eq!(preview.sources[1].bytes_processed, 0);
    assert_eq!(
        preview.sources[1].status,
        SourceStatus::Processed {
            truncated: true,
            unexamined_bytes: Some(second.len() as u64 - 10),
        }
    );
    assert_eq!(
        preview.sources[2].status,
        SourceStatus::Skipped {
            reason: OmissionReason::TotalByteBudgetExhausted
        }
    );
    assert_eq!(preview.omissions.total, 1);
    assert_eq!(preview.summary.uncertainty_count, 2);
    assert!(matches!(
        preview.uncertainties[0].kind,
        UncertaintyKind::SourceTruncated {
            partial_trailing_line_discarded: true,
            ..
        }
    ));
    assert_eq!(
        preview.uncertainties[1].kind,
        UncertaintyKind::TotalByteBudgetExhausted
    );
}

#[test]
fn source_limit_and_duplicate_selection_are_reported() {
    let dir = SyntheticDir::new("limite-fuentes");
    let a = dir.write("a.log", "2026-12-28T10:00:00Z INFO fuente a\n");
    let b = dir.write("b.log", "2026-12-28T10:00:01Z INFO fuente b\n");

    let request =
        base_request("sesion-fuentes-01", vec![a.clone(), b.clone()]).with_limits(LogLimits {
            max_sources: 1,
            ..LogLimits::default()
        });
    let preview = preview_logs(&request).expect("vista previa límite de fuentes");
    assert_eq!(preview.entries.len(), 1);
    assert_eq!(preview.entries[0].message, "fuente a");
    assert_eq!(
        preview.sources[1].status,
        SourceStatus::Skipped {
            reason: OmissionReason::SourceLimitReached
        }
    );
    assert_eq!(preview.sources[1].format, None);
    assert_eq!(preview.sources[1].bytes_read, 0);
    assert_eq!(preview.omissions.total, 1);
    assert_eq!(preview.omissions.details[0].source_id, "source-02");
    assert_eq!(preview.omissions.details[0].line, None);
    assert_eq!(
        preview.omissions.details[0].reason,
        OmissionReason::SourceLimitReached
    );
    assert_eq!(preview.summary.skipped_sources, 1);
    assert_eq!(preview.summary.source_omissions, 1);

    let duplicate_request = base_request("sesion-fuentes-02", vec![a.clone(), a]);
    let duplicate_preview =
        preview_logs(&duplicate_request).expect("vista previa duplicado exacto");
    assert_eq!(duplicate_preview.entries.len(), 1);
    assert_eq!(duplicate_preview.sources.len(), 2);
    assert!(matches!(
        duplicate_preview.sources[0].status,
        SourceStatus::Processed { .. }
    ));
    assert_eq!(
        duplicate_preview.sources[1].status,
        SourceStatus::Skipped {
            reason: OmissionReason::DuplicateSource
        }
    );
    assert_eq!(
        duplicate_preview.sources[1].format,
        Some(SourceFormat::Text)
    );
    assert_eq!(duplicate_preview.sources[1].bytes_read, 0);
    assert_eq!(duplicate_preview.omissions.total, 1);
    assert_eq!(
        duplicate_preview.omissions.details[0].reason,
        OmissionReason::DuplicateSource
    );
    assert_eq!(
        duplicate_preview.summary.bytes_read,
        "2026-12-28T10:00:00Z INFO fuente a\n".len() as u64
    );
}

#[test]
fn only_explicit_local_supported_files_are_accepted() {
    let dir = SyntheticDir::new("seleccion");
    let csv = dir.write("datos.csv", "columna,valor\nSINTETICO_CSV,1\n");
    let no_extension = dir.write("sin_extension", "SINTETICO_SIN_EXTENSION\n");
    let uppercase = dir.write(
        "MAYUSCULAS.LOG",
        "2026-12-28T10:00:00Z INFO mayusculas aceptadas\n",
    );
    let directory = dir.mkdir("carpeta.log");
    let missing = dir.join("no-existe.log");
    let empty = PathBuf::new();
    let unc = PathBuf::from(r"\\servidor-sintetico\recurso\app.log");
    let verbatim = PathBuf::from(r"\\?\C:\sintetico\app.log");
    let device = PathBuf::from(r"\\.\pipe\sintetico.log");
    let alternate_stream = dir.join("flujo.log:ads.log");

    let sources = vec![
        csv,
        no_extension,
        uppercase,
        directory,
        missing,
        empty,
        unc,
        verbatim,
        device,
        alternate_stream,
    ];
    let request = base_request("sesion-seleccion-01", sources);
    let preview = preview_logs(&request).expect("vista previa de selección");

    assert_eq!(preview.entries.len(), 1);
    assert_eq!(preview.entries[0].message, "mayusculas aceptadas");
    assert_eq!(preview.entries[0].source_id, "source-03");
    assert_eq!(preview.sources.len(), 10);
    assert_eq!(preview.summary.processed_sources, 1);
    assert_eq!(preview.summary.skipped_sources, 9);
    assert_eq!(preview.summary.entries_included, 1);
    assert_eq!(
        preview.summary.bytes_read,
        "2026-12-28T10:00:00Z INFO mayusculas aceptadas\n".len() as u64
    );

    let reasons: Vec<OmissionReason> = preview
        .omissions
        .details
        .iter()
        .map(|detail| detail.reason)
        .collect();
    assert_eq!(
        reasons,
        vec![
            OmissionReason::UnsupportedExtension,
            OmissionReason::UnsupportedExtension,
            OmissionReason::NotRegularFile,
            OmissionReason::Unreadable,
            OmissionReason::InvalidPath,
            OmissionReason::NonLocalPath,
            OmissionReason::NonLocalPath,
            OmissionReason::NonLocalPath,
            OmissionReason::NonLocalPath,
        ]
    );
    assert_eq!(preview.omissions.total, 9);
    assert_eq!(preview.sources[0].format, None);
    assert_eq!(preview.sources[1].format, None);
    assert_eq!(preview.sources[2].format, Some(SourceFormat::Text));
    assert_eq!(preview.sources[3].format, Some(SourceFormat::Text));
    assert_eq!(preview.sources[4].format, Some(SourceFormat::Text));
    for source in &preview.sources[5..] {
        assert_eq!(source.bytes_read, 0);
        assert_eq!(source.format, None);
    }
    for source in &preview.sources[0..1] {
        assert_eq!(source.bytes_read, 0);
    }
    assert_eq!(preview.sources[1].bytes_read, 0);
    assert_eq!(preview.sources[3].bytes_read, 0);
    assert_eq!(preview.sources[4].bytes_read, 0);

    let serialized = serde_json::to_string(&preview).expect("serializar selección");
    for forbidden in [
        dir.path().to_string_lossy().as_ref(),
        "datos.csv",
        "sin_extension",
        "MAYUSCULAS.LOG",
        "carpeta.log",
        "no-existe.log",
        "servidor-sintetico",
        "recurso",
        "sintetico\\app.log",
        "pipe",
        "flujo.log:ads.log",
        "SINTETICO_CSV",
        "SINTETICO_SIN_EXTENSION",
    ] {
        assert!(
            !serialized.contains(forbidden),
            "la salida no debe contener {forbidden:?}"
        );
    }
}

#[cfg(unix)]
#[test]
fn symbolic_link_is_skipped_without_reading() {
    use std::os::unix::fs::symlink;

    let dir = SyntheticDir::new("enlace");
    let target = dir.write("real.log", "2026-12-28T10:00:00Z INFO real\n");
    let link = dir.join("enlace.log");
    symlink(&target, &link).expect("crear enlace simbólico sintético");
    let request = base_request("sesion-enlace-01", vec![link]);
    let preview = preview_logs(&request).expect("vista previa enlace");
    assert!(preview.entries.is_empty());
    assert_eq!(
        preview.sources[0].status,
        SourceStatus::Skipped {
            reason: OmissionReason::SymbolicLink
        }
    );
    assert_eq!(preview.sources[0].bytes_read, 0);
    assert_eq!(
        preview.omissions.details[0].reason,
        OmissionReason::SymbolicLink
    );
}

#[cfg(windows)]
#[test]
fn symbolic_link_is_skipped_without_reading_when_supported() {
    use std::os::windows::fs::symlink_file;

    let dir = SyntheticDir::new("enlace");
    let target = dir.write("real.log", "2026-12-28T10:00:00Z INFO real\n");
    let link = dir.join("enlace.log");
    if symlink_file(&target, &link).is_err() {
        // Sin privilegio de creación de enlaces en este entorno: no hay nada que comprobar.
        return;
    }
    let request = base_request("sesion-enlace-01", vec![link]);
    let preview = preview_logs(&request).expect("vista previa enlace");
    assert!(preview.entries.is_empty());
    assert_eq!(
        preview.sources[0].status,
        SourceStatus::Skipped {
            reason: OmissionReason::SymbolicLink
        }
    );
    assert_eq!(preview.sources[0].bytes_read, 0);
    assert_eq!(
        preview.omissions.details[0].reason,
        OmissionReason::SymbolicLink
    );
}

#[test]
fn alternate_data_streams_and_reserved_device_names_are_rejected() {
    let dir = SyntheticDir::new("nombres-peligrosos");
    let ads = dir.join("archivo.log:flujo.log");
    let con = dir.join("CON.log");
    let nul = dir.join("nul.txt");
    let request = base_request("sesion-nombres-01", vec![ads, con, nul]);
    let preview = preview_logs(&request).expect("vista previa de nombres rechazados");
    assert!(preview.entries.is_empty());
    assert_eq!(preview.summary.skipped_sources, 3);
    assert_eq!(preview.omissions.total, 3);
    for detail in &preview.omissions.details {
        assert_eq!(detail.reason, OmissionReason::NonLocalPath);
    }
    for source in &preview.sources {
        assert_eq!(source.bytes_read, 0);
        assert_eq!(source.format, None);
    }
}

#[test]
fn line_limits_utf8_bom_crlf_and_blank_lines() {
    let dir = SyntheticDir::new("lineas");
    let mut bytes = Vec::new();
    bytes.extend_from_slice(&[0xEF, 0xBB, 0xBF]);
    bytes.extend_from_slice(b"2026-12-28T10:00:00Z INFO primera\r\n");
    bytes.extend_from_slice(b"\r\n");
    bytes.extend_from_slice(b"2026-12-28T10:00:01Z ERROR ");
    bytes.extend_from_slice(&[0xFF, 0xFE]);
    bytes.extend_from_slice(b"\r\n");
    bytes.extend_from_slice(b"2026-12-28T10:00:02Z WARN ");
    bytes.extend_from_slice(&[b'x'; 180]);
    bytes.push(b'\n');
    bytes.extend_from_slice(b"2026-12-28T10:00:03Z WARN tercera\n");
    let exact_prefix = b"2026-12-28T10:00:04Z INFO ";
    let exact_message = "z".repeat(80 - exact_prefix.len());
    bytes.extend_from_slice(exact_prefix);
    bytes.extend_from_slice(exact_message.as_bytes());
    bytes.push(b'\n');
    let path = dir.write("sintetico-lineas.log", &bytes);

    let request = base_request("sesion-lineas-01", vec![path]).with_limits(LogLimits {
        max_line_bytes: 80,
        ..LogLimits::default()
    });
    let preview = preview_logs(&request).expect("vista previa de líneas");

    let messages: Vec<&str> = preview
        .entries
        .iter()
        .map(|entry| entry.message.as_str())
        .collect();
    assert_eq!(messages, vec!["primera", "tercera", exact_message.as_str()]);
    assert_eq!(preview.entries.len(), 3);
    assert_eq!(preview.sources[0].lines_omitted, 2);
    assert_eq!(preview.omissions.total, 2);
    assert_eq!(preview.omissions.details.len(), 2);
    assert_eq!(preview.omissions.details[0].line, Some(3));
    assert_eq!(
        preview.omissions.details[0].reason,
        OmissionReason::InvalidUtf8
    );
    assert_eq!(preview.omissions.details[1].line, Some(4));
    assert_eq!(
        preview.omissions.details[1].reason,
        OmissionReason::LineTooLong
    );
    let by_reason = &preview.omissions.by_reason;
    assert_eq!(
        by_reason
            .iter()
            .find(|item| item.reason == OmissionReason::InvalidUtf8)
            .map(|item| item.count),
        Some(1)
    );
    assert_eq!(
        by_reason
            .iter()
            .find(|item| item.reason == OmissionReason::LineTooLong)
            .map(|item| item.count),
        Some(1)
    );
    let serialized = serde_json::to_string(&preview).expect("serializar líneas");
    assert!(!serialized.contains(&"x".repeat(20)));
    assert!(!serialized.contains('\u{FFFD}'));
}

#[test]
fn max_entries_applies_in_read_order_and_reports_uncertainty() {
    let dir = SyntheticDir::new("limite-entradas");
    let path = dir.write(
        "sintetico-entradas.log",
        concat!(
            "2026-12-28T10:00:00Z INFO uno\n",
            "2026-12-28T10:00:01Z INFO dos\n",
            "2026-12-28T10:00:02Z INFO tres\n",
            "2026-12-28T10:00:03Z INFO cuatro\n",
        ),
    );
    let request = base_request("sesion-entradas-01", vec![path]).with_limits(LogLimits {
        max_entries: 2,
        ..LogLimits::default()
    });
    let preview = preview_logs(&request).expect("vista previa límite de entradas");
    let messages: Vec<&str> = preview
        .entries
        .iter()
        .map(|entry| entry.message.as_str())
        .collect();
    assert_eq!(messages, vec!["uno", "dos"]);
    assert_eq!(preview.entries.len(), 2);
    assert_eq!(preview.omissions.total, 2);
    let limit_count = preview
        .omissions
        .by_reason
        .iter()
        .find(|item| item.reason == OmissionReason::EntryLimitReached)
        .expect("omisiones por límite de entradas");
    assert_eq!(limit_count.count, 2);
    assert_eq!(preview.omissions.details[0].line, Some(3));
    assert_eq!(preview.omissions.details[1].line, Some(4));
    assert_eq!(preview.sources[0].entries_included, 2);
    assert_eq!(preview.sources[0].lines_omitted, 2);
    assert_eq!(preview.summary.lines_omitted, 2);
    assert_eq!(
        preview.uncertainties,
        vec![trace_logs::Uncertainty {
            kind: UncertaintyKind::MaxEntriesReached { max_entries: 2 },
            source_id: None,
            line: None,
            entry_id: None,
        }]
    );
}

#[test]
fn message_truncation_happens_after_anonymization_and_reports_uncertainty() {
    let dir = SyntheticDir::new("recorte-mensaje");
    let path = dir.write(
        "sintetico-recorte.log",
        "2026-12-28T10:00:00Z INFO password=SINTETICO_CLAVE_1234567890\n",
    );
    let request = base_request("sesion-recorte-01", vec![path]).with_limits(LogLimits {
        max_message_chars: 15,
        ..LogLimits::default()
    });
    let preview = preview_logs(&request).expect("vista previa recorte de mensaje");
    assert_eq!(preview.entries.len(), 1);
    let entry = &preview.entries[0];
    assert_eq!(entry.message, "password=[REDA.");
    assert_eq!(entry.message.chars().count(), 15);
    assert!(entry.message_truncated);
    assert!(entry.anonymized);
    assert_eq!(preview.summary.anonymized_entries, 1);
    assert_eq!(
        preview.uncertainties,
        vec![trace_logs::Uncertainty {
            kind: UncertaintyKind::MessageTruncated { max_chars: 15 },
            source_id: Some("source-01".to_owned()),
            line: Some(1),
            entry_id: Some("log-000001".to_owned()),
        }]
    );
    assert!(!serde_json::to_string(&preview)
        .expect("serializar recorte")
        .contains("SINTETICO_CLAVE"));
}

#[test]
fn omission_details_are_capped_while_counts_stay_exact() {
    let dir = SyntheticDir::new("tope-omisiones");
    let mut content = String::new();
    for index in 0..600 {
        content.push_str(&format!("linea sintetica invalida {index}\n"));
    }
    let path = dir.write("sintetico-omisiones.txt", content);
    let request = base_request("sesion-omisiones-01", vec![path]);
    let preview = preview_logs(&request).expect("vista previa de omisiones");
    assert!(preview.entries.is_empty());
    assert_eq!(preview.omissions.total, 600);
    assert_eq!(preview.omissions.details.len(), MAX_OMISSION_DETAILS);
    assert!(preview.omissions.details_truncated);
    assert_eq!(preview.omissions.by_reason.len(), 1);
    assert_eq!(
        preview.omissions.by_reason[0].reason,
        OmissionReason::UnrecognizedFormat
    );
    assert_eq!(preview.omissions.by_reason[0].count, 600);
    assert_eq!(preview.sources[0].lines_omitted, 600);
    assert_eq!(preview.summary.lines_omitted, 600);
    assert_eq!(preview.summary.omitted_total, 600);
    assert_eq!(preview.summary.uncertainty_count, 1);
    assert_eq!(
        preview.uncertainties,
        vec![trace_logs::Uncertainty {
            kind: UncertaintyKind::OmissionDetailsTruncated {
                max_details: MAX_OMISSION_DETAILS,
            },
            source_id: None,
            line: None,
            entry_id: None,
        }]
    );
    let serialized = serde_json::to_string(&preview).expect("serializar omisiones");
    assert!(!serialized.contains("linea sintetica invalida"));
    let roundtrip: trace_logs::LogPreview =
        serde_json::from_str(&serialized).expect("roundtrip omisiones");
    assert_eq!(roundtrip, preview);
}
