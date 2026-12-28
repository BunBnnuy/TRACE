mod common;

use common::{session, SyntheticDir};
use serde_json::json;
use trace_logs::{
    preview_logs, EvidenceEvent, EvidenceEventKind, LogFilters, LogLevel, LogPreviewRequest,
    OmissionReason, SourceFormat, SourceStatus, UncertaintyKind, REDACTED, REDACTED_EMAIL,
    REDACTED_IDENTITY, REDACTED_PATH, REDACTED_URL,
};

#[test]
fn preview_filters_orders_anonymizes_and_correlates_synthetic_text_logs() {
    let dir = SyntheticDir::new("principal");
    let log_path = dir.write(
        "sintetico-principal.log",
        concat!(
            "\u{FEFF}2026-12-28T10:00:00.000Z INFO Inicio controlado usuario=persona_ficticia\r\n",
            "2026-12-28T12:00:01.250+02:00 [WARN] Aviso con C:\\Users\\PersonaFicticia\\datos\\app.log\r\n",
            "[2026-12-28T05:00:02-05:00] [ERROR] Fallo de prueba https://ejemplo.test/caso?token=SINTETICO_URL\r\n",
            "\r\n",
            "2026-12-28T10:00:03.500Z DEBUG Depuracion fuera de nivel SINTETICO_BAJO_NIVEL\r\n",
            "2026-12-28T09:59:59.999Z ERROR Antes de sesion SINTETICO_ANTES\r\n",
            "2026-12-28T10:00:05.001Z ERROR Despues de sesion SINTETICO_DESPUES\r\n",
            "2026-12-28T10:00:04Z FATAL Cierre fatal nivel colapsado\r\n",
            "2026-12-28T10:00:05Z WARN Limite final inclusivo\r\n",
        ),
    );
    let txt_path = dir.write(
        "sintetico-apoyo.txt",
        "2026-12-28T10:00:01.000Z | INFO | Desde texto plano con correo persona.ficticia@ejemplo.test\n",
    );

    let evidence = vec![
        EvidenceEvent {
            at_ms: 0,
            kind: EvidenceEventKind::Marker,
            label: Some("Inicio usuario=persona_ficticia".to_owned()),
        },
        EvidenceEvent {
            at_ms: 1_250,
            kind: EvidenceEventKind::Action,
            label: Some("C:\\Users\\PersonaFicticia\\app.log".to_owned()),
        },
        EvidenceEvent {
            at_ms: 1_250,
            kind: EvidenceEventKind::Screenshot,
            label: None,
        },
        EvidenceEvent {
            at_ms: 2_000,
            kind: EvidenceEventKind::Uia,
            label: Some(" \t ".to_owned()),
        },
        EvidenceEvent {
            at_ms: 5_000,
            kind: EvidenceEventKind::Log,
            label: Some("Cierre token=SINTETICO_EVIDENCIA".to_owned()),
        },
        EvidenceEvent {
            at_ms: 9_999,
            kind: EvidenceEventKind::Marker,
            label: Some("Evento sin log SINTETICO_SIN_LOG".to_owned()),
        },
    ];

    let request = LogPreviewRequest::new(
        "sesion-sintetica-01",
        session("2026-12-28T10:00:00Z", "2026-12-28T10:00:05Z"),
        vec![log_path.clone(), txt_path.clone()],
    )
    .with_evidence_events(evidence);

    let preview = preview_logs(&request).expect("vista previa sintética válida");

    assert_eq!(
        preview.contract_version,
        trace_logs::LogsContractVersion::V0_1
    );
    assert_eq!(preview.contract_version.to_string(), "0.1");
    assert_eq!(preview.session_id, "sesion-sintetica-01");
    assert_eq!(preview.session.started_at_utc, "2026-12-28T10:00:00Z");
    assert_eq!(preview.session.ended_at_utc, "2026-12-28T10:00:05Z");
    assert_eq!(preview.session.duration_ms, 5_000);
    assert_eq!(preview.policy.filters, LogFilters::default());
    assert_eq!(preview.policy.limits, trace_logs::LogLimits::default());

    let at_ms: Vec<u64> = preview.entries.iter().map(|entry| entry.at_ms).collect();
    assert_eq!(at_ms, vec![0, 1_000, 1_250, 2_000, 4_000, 5_000]);
    let entry_ids: Vec<&str> = preview
        .entries
        .iter()
        .map(|entry| entry.entry_id.as_str())
        .collect();
    assert_eq!(
        entry_ids,
        vec![
            "log-000001",
            "log-000002",
            "log-000003",
            "log-000004",
            "log-000005",
            "log-000006"
        ]
    );

    // La entrada de source-02 (1 000 ms) se intercala antes de la de 1 250 ms.
    assert_eq!(preview.entries[0].source_id, "source-01");
    assert_eq!(preview.entries[1].source_id, "source-02");
    assert_eq!(preview.entries[2].source_id, "source-01");

    assert_eq!(preview.entries[0].timestamp_utc, "2026-12-28T10:00:00Z");
    assert_eq!(preview.entries[0].timestamp_offset_minutes, 0);
    assert_eq!(preview.entries[0].level, LogLevel::Info);
    assert_eq!(preview.entries[0].original_level, "INFO");
    assert_eq!(
        preview.entries[0].message,
        "Inicio controlado usuario=[DATO]"
    );
    assert!(preview.entries[0].anonymized);
    assert_eq!(preview.entries[0].correlated_evidence.len(), 1);
    assert_eq!(
        preview.entries[0].correlated_evidence[0].label.as_deref(),
        Some("Inicio usuario=[DATO]")
    );

    assert_eq!(
        preview.entries[1].message,
        "Desde texto plano con correo [EMAIL]"
    );
    assert!(preview.entries[1].anonymized);
    assert!(preview.entries[1].correlated_evidence.is_empty());

    assert_eq!(preview.entries[2].timestamp_utc, "2026-12-28T10:00:01.250Z");
    assert_eq!(preview.entries[2].timestamp_offset_minutes, 120);
    assert_eq!(preview.entries[2].level, LogLevel::Warning);
    assert_eq!(preview.entries[2].original_level, "WARN");
    assert_eq!(preview.entries[2].message, "Aviso con [RUTA]");
    assert!(preview.entries[2].message.contains(REDACTED_PATH));
    assert_eq!(preview.entries[2].correlated_evidence.len(), 2);
    assert_eq!(
        preview.entries[2].correlated_evidence[0].kind,
        EvidenceEventKind::Action
    );
    assert_eq!(
        preview.entries[2].correlated_evidence[0].label.as_deref(),
        Some("[RUTA]")
    );
    assert_eq!(
        preview.entries[2].correlated_evidence[1].kind,
        EvidenceEventKind::Screenshot
    );
    assert_eq!(preview.entries[2].correlated_evidence[1].label, None);

    assert_eq!(preview.entries[3].timestamp_utc, "2026-12-28T10:00:02Z");
    assert_eq!(preview.entries[3].timestamp_offset_minutes, -300);
    assert_eq!(preview.entries[3].level, LogLevel::Error);
    assert_eq!(preview.entries[3].message, "Fallo de prueba [URL]");
    assert!(preview.entries[3].message.contains(REDACTED_URL));
    assert_eq!(preview.entries[3].correlated_evidence.len(), 1);
    assert_eq!(
        preview.entries[3].correlated_evidence[0].kind,
        EvidenceEventKind::Uia
    );
    assert_eq!(preview.entries[3].correlated_evidence[0].label, None);

    assert_eq!(preview.entries[4].level, LogLevel::Error);
    assert_eq!(preview.entries[4].original_level, "FATAL");
    assert_eq!(preview.entries[4].message, "Cierre fatal nivel colapsado");
    assert!(!preview.entries[4].anonymized);

    assert_eq!(preview.entries[5].at_ms, 5_000);
    assert_eq!(preview.entries[5].message, "Limite final inclusivo");
    assert_eq!(preview.entries[5].correlated_evidence.len(), 1);
    assert_eq!(
        preview.entries[5].correlated_evidence[0].kind,
        EvidenceEventKind::Log
    );
    assert_eq!(
        preview.entries[5].correlated_evidence[0].label.as_deref(),
        Some("Cierre token=[REDACTADO]")
    );

    assert_eq!(preview.sources.len(), 2);
    assert_eq!(preview.sources[0].source_id, "source-01");
    assert_eq!(preview.sources[0].format, Some(SourceFormat::Text));
    assert_eq!(
        preview.sources[0].status,
        SourceStatus::Processed {
            truncated: false,
            unexamined_bytes: None
        }
    );
    assert_eq!(preview.sources[0].entries_included, 5);
    assert_eq!(preview.sources[0].lines_omitted, 3);
    assert_eq!(preview.sources[1].source_id, "source-02");
    assert_eq!(preview.sources[1].entries_included, 1);
    assert_eq!(preview.sources[1].lines_omitted, 0);

    assert_eq!(preview.summary.selected_sources, 2);
    assert_eq!(preview.summary.processed_sources, 2);
    assert_eq!(preview.summary.skipped_sources, 0);
    assert_eq!(preview.summary.truncated_sources, 0);
    assert_eq!(preview.summary.entries_included, 6);
    assert_eq!(preview.summary.lines_omitted, 3);
    assert_eq!(preview.summary.source_omissions, 0);
    assert_eq!(preview.summary.omitted_total, 3);
    assert_eq!(preview.summary.anonymized_entries, 4);
    assert_eq!(preview.summary.correlated_entries, 4);
    assert_eq!(preview.summary.uncertainty_count, 1);

    assert_eq!(preview.omissions.total, 3);
    assert_eq!(preview.omissions.details.len(), 3);
    assert!(!preview.omissions.details_truncated);
    let below = preview
        .omissions
        .by_reason
        .iter()
        .find(|count| count.reason == OmissionReason::BelowMinimumLevel)
        .expect("omisión por nivel");
    assert_eq!(below.count, 1);
    let before = preview
        .omissions
        .by_reason
        .iter()
        .find(|count| count.reason == OmissionReason::BeforeSession)
        .expect("omisión anterior a sesión");
    assert_eq!(before.count, 1);
    let after = preview
        .omissions
        .by_reason
        .iter()
        .find(|count| count.reason == OmissionReason::AfterSession)
        .expect("omisión posterior a sesión");
    assert_eq!(after.count, 1);

    let collapsed: Vec<_> = preview
        .uncertainties
        .iter()
        .filter(|uncertainty| matches!(uncertainty.kind, UncertaintyKind::LevelCollapsed { .. }))
        .collect();
    assert_eq!(collapsed.len(), 1);
    assert_eq!(collapsed[0].entry_id.as_deref(), Some("log-000005"));
    assert_eq!(
        collapsed[0].kind,
        UncertaintyKind::LevelCollapsed {
            original_level: "FATAL".to_owned(),
            normalized_level: LogLevel::Error,
        }
    );

    let serialized = serde_json::to_string(&preview).expect("serializar vista previa");
    let roundtrip: trace_logs::LogPreview =
        serde_json::from_str(&serialized).expect("deserializar vista previa");
    assert_eq!(roundtrip, preview);
    let reserialized = serde_json::to_string(&roundtrip).expect("reserializar vista previa");
    assert_eq!(serialized, reserialized);

    let again = preview_logs(&request).expect("segunda vista previa");
    assert_eq!(again, preview);
    assert_eq!(
        serde_json::to_string(&again).expect("serializar segunda vista previa"),
        serialized
    );

    for forbidden in [
        dir.path().to_string_lossy().as_ref(),
        "sintetico-principal.log",
        "sintetico-apoyo.txt",
        "PersonaFicticia",
        "persona_ficticia",
        "SINTETICO_BAJO_NIVEL",
        "SINTETICO_ANTES",
        "SINTETICO_DESPUES",
        "SINTETICO_EVIDENCIA",
        "SINTETICO_SIN_LOG",
        "SINTETICO_URL",
        "https://ejemplo.test",
        "persona.ficticia@ejemplo.test",
    ] {
        assert!(
            !serialized.contains(forbidden),
            "la salida no debe contener {forbidden:?}"
        );
    }

    let request_debug = format!("{request:?}");
    assert!(!request_debug.contains("sintetico-principal"));
    assert!(!request_debug.contains("SINTETICO_EVIDENCIA"));
}

#[test]
fn jsonl_accepts_aliases_ignores_unknown_fields_and_reports_malformed_lines() {
    let dir = SyntheticDir::new("jsonl");
    let path = dir.join("sintetico-registros.jsonl");
    let contents = [
        json!({"timestamp":"2026-12-28T10:00:00Z","level":"INFO","message":"Arranque","extra":"SINTETICO_CAMPO_DESCONOCIDO"}).to_string(),
        json!({"time":"2026-12-28T10:00:01.500Z","severity":"warn","msg":"Segundo","contexto":{"password":"SINTETICO_JSON_ANIDADO"}}).to_string(),
        json!({"ts":"2026-12-28T10:00:02Z","lvl":"ERROR","message":"Tercero"}).to_string(),
        json!({"@timestamp":"2026-12-28T10:00:03Z","level":"info","message":"Cuarto con correo persona@ejemplo.test"}).to_string(),
        json!({"datetime":"2026-12-28T10:00:04Z","level":"debug","text":"quinto"}).to_string(),
        "not json SINTETICO_JSON_INVALIDO".to_owned(),
        "[]".to_owned(),
        json!({"level":"INFO","message":"sin timestamp"}).to_string(),
        json!({"timestamp":"2026-12-28T10:00:00","level":"INFO","message":"sin zona"}).to_string(),
        json!({"timestamp":123,"level":"INFO","message":"tipo"}).to_string(),
        json!({"timestamp":"2026-12-28T10:00:00Z","message":"sin nivel"}).to_string(),
        json!({"timestamp":"2026-12-28T10:00:00Z","level":42,"message":"nivel numero"}).to_string(),
        json!({"timestamp":"2026-12-28T10:00:00Z","level":"INFO"}).to_string(),
        json!({"timestamp":"2026-12-28T10:00:00Z","level":"INFO","message":42}).to_string(),
        json!({"timestamp":"2026-12-28T10:00:00Z","level":"INFO","message":"   "}).to_string(),
        String::new(),
        json!({"timestamp":"2026-12-28T12:00:05+02:00","level":"INFO","message":"Quinto"}).to_string(),
    ]
    .join("\n");
    let path = {
        std::fs::write(&path, format!("{contents}\n")).expect("escribir jsonl sintético");
        path
    };

    let evidence = vec![
        EvidenceEvent {
            at_ms: 1_500,
            kind: EvidenceEventKind::Action,
            label: Some("Accion sintetica".to_owned()),
        },
        EvidenceEvent {
            at_ms: 5_000,
            kind: EvidenceEventKind::Log,
            label: None,
        },
    ];
    let request = LogPreviewRequest::new(
        "sesion-jsonl-01",
        session("2026-12-28T10:00:00Z", "2026-12-28T10:01:00Z"),
        vec![path],
    )
    .with_evidence_events(evidence);
    let preview = preview_logs(&request).expect("vista previa jsonl");

    let at_ms: Vec<u64> = preview.entries.iter().map(|entry| entry.at_ms).collect();
    assert_eq!(at_ms, vec![0, 1_500, 2_000, 3_000, 5_000]);
    let levels: Vec<LogLevel> = preview.entries.iter().map(|entry| entry.level).collect();
    assert_eq!(
        levels,
        vec![
            LogLevel::Info,
            LogLevel::Warning,
            LogLevel::Error,
            LogLevel::Info,
            LogLevel::Info
        ]
    );
    assert_eq!(preview.entries[0].message, "Arranque");
    assert_eq!(preview.entries[1].message, "Segundo");
    assert_eq!(preview.entries[2].message, "Tercero");
    assert_eq!(preview.entries[3].message, "Cuarto con correo [EMAIL]");
    assert!(preview.entries[3].message.contains(REDACTED_EMAIL));
    assert!(preview.entries[3].anonymized);
    assert_eq!(preview.entries[4].message, "Quinto");
    assert_eq!(preview.entries[4].timestamp_offset_minutes, 120);
    assert_eq!(preview.entries[1].correlated_evidence.len(), 1);
    assert_eq!(preview.entries[4].correlated_evidence.len(), 1);

    assert_eq!(preview.sources.len(), 1);
    assert_eq!(preview.sources[0].format, Some(SourceFormat::JsonLines));
    assert_eq!(preview.sources[0].entries_included, 5);
    assert_eq!(preview.sources[0].lines_omitted, 11);
    assert_eq!(preview.omissions.total, 11);

    let expected = [
        (OmissionReason::BelowMinimumLevel, 1),
        (OmissionReason::InvalidJson, 2),
        (OmissionReason::MissingTimestamp, 1),
        (OmissionReason::MissingTimezone, 1),
        (OmissionReason::InvalidTimestamp, 1),
        (OmissionReason::MissingLevel, 1),
        (OmissionReason::UnsupportedLevel, 1),
        (OmissionReason::MissingMessage, 1),
        (OmissionReason::InvalidMessage, 1),
        (OmissionReason::EmptyMessage, 1),
    ];
    for (reason, count) in expected {
        let actual = preview
            .omissions
            .by_reason
            .iter()
            .find(|item| item.reason == reason)
            .map(|item| item.count)
            .unwrap_or(0);
        assert_eq!(actual, count, "conteo de {reason:?}");
    }

    let serialized = serde_json::to_string(&preview).expect("serializar vista previa jsonl");
    for forbidden in [
        "sintetico-registros.jsonl",
        "SINTETICO_CAMPO_DESCONOCIDO",
        "SINTETICO_JSON_ANIDADO",
        "SINTETICO_JSON_INVALIDO",
        "persona@ejemplo.test",
        "not json",
        "sin timestamp",
        "contexto",
    ] {
        assert!(
            !serialized.contains(forbidden),
            "la salida jsonl no debe contener {forbidden:?}"
        );
    }
}

#[test]
fn correlation_is_exact_preserves_event_order_and_sanitizes_labels() {
    let dir = SyntheticDir::new("correlacion");
    let path = dir.write(
        "sintetico-correlacion.txt",
        concat!(
            "2026-12-28T10:00:00.999Z INFO Milisegundo previo\n",
            "2026-12-28T10:00:01.000Z INFO Objetivo exacto\n",
            "2026-12-28T10:00:03.000Z INFO Etiqueta larga\n",
        ),
    );

    let long_label = format!(
        "Cierre con password=SINTETICO_LABEL y ruta C:\\Users\\PersonaFicticia\\fin.txt {}",
        "detalle ".repeat(40)
    );
    let evidence = vec![
        EvidenceEvent {
            at_ms: 1_000,
            kind: EvidenceEventKind::Marker,
            label: Some("C:\\Users\\PersonaFicticia\\inicio.txt".to_owned()),
        },
        EvidenceEvent {
            at_ms: 1_000,
            kind: EvidenceEventKind::Action,
            label: Some("usuario=persona_ficticia".to_owned()),
        },
        // `kind` omitido en JSON: debe quedar como Other.
        serde_json::from_value::<EvidenceEvent>(json!({"at_ms": 1_000, "label": "tercero"}))
            .expect("EvidenceEvent con kind por defecto"),
        EvidenceEvent {
            at_ms: 1_001,
            kind: EvidenceEventKind::Marker,
            label: Some("No debe correlacionar con 1000".to_owned()),
        },
        EvidenceEvent {
            at_ms: 3_000,
            kind: EvidenceEventKind::Log,
            label: Some(" \u{202E} ".to_owned()),
        },
        EvidenceEvent {
            at_ms: 3_001,
            kind: EvidenceEventKind::Log,
            label: Some(long_label),
        },
    ];

    let request = LogPreviewRequest::new(
        "sesion-correlacion-01",
        session("2026-12-28T10:00:00Z", "2026-12-28T10:01:00Z"),
        vec![path],
    )
    .with_evidence_events(evidence);

    for event in &request.evidence_events {
        let debug = format!("{event:?}");
        assert!(!debug.contains("PersonaFicticia"));
        assert!(!debug.contains("SINTETICO_LABEL"));
        assert!(!debug.contains("persona_ficticia"));
    }

    let preview = preview_logs(&request).expect("vista previa de correlación");
    assert_eq!(preview.entries.len(), 3);

    assert!(preview.entries[0].correlated_evidence.is_empty());
    assert_eq!(preview.entries[0].at_ms, 999);

    let matched = &preview.entries[1];
    assert_eq!(matched.at_ms, 1_000);
    assert_eq!(matched.correlated_evidence.len(), 3);
    assert_eq!(
        matched.correlated_evidence[0].kind,
        EvidenceEventKind::Marker
    );
    assert_eq!(
        matched.correlated_evidence[0].label.as_deref(),
        Some(REDACTED_PATH)
    );
    assert_eq!(
        matched.correlated_evidence[1].kind,
        EvidenceEventKind::Action
    );
    assert_eq!(
        matched.correlated_evidence[1].label.as_deref(),
        Some("usuario=[DATO]")
    );
    assert_eq!(
        matched.correlated_evidence[2].kind,
        EvidenceEventKind::Other
    );
    assert_eq!(
        matched.correlated_evidence[2].label.as_deref(),
        Some("tercero")
    );
    assert!(matched
        .correlated_evidence
        .iter()
        .all(|event| event.at_ms == 1_000));

    // La etiqueta de 3 000 solo contenía formato: el evento existe con etiqueta nula.
    assert_eq!(preview.entries[2].at_ms, 3_000);
    assert_eq!(preview.entries[2].correlated_evidence.len(), 1);
    assert_eq!(preview.entries[2].correlated_evidence[0].at_ms, 3_000);
    assert_eq!(preview.entries[2].correlated_evidence[0].label, None);

    // El evento de 3 001 y su etiqueta sensible no aparecen.
    let serialized = serde_json::to_string(&preview).expect("serializar correlación");
    assert!(!serialized.contains("SINTETICO_LABEL"));
    assert!(!serialized.contains("PersonaFicticia"));
    assert!(!serialized.contains("persona_ficticia"));
    assert!(!serialized.contains("No debe correlacionar"));
    assert!(!serialized.contains("detalle detalle"));
    assert_eq!(preview.summary.correlated_entries, 2);

    // Serde conserva el tag "uia" y la etiqueta anonimizada.
    let roundtrip: trace_logs::LogPreview =
        serde_json::from_str(&serialized).expect("roundtrip correlación");
    assert_eq!(roundtrip, preview);
    assert!(serialized.contains(REDACTED_IDENTITY));
    assert!(serialized.contains(REDACTED_PATH));
}

#[test]
fn evidence_label_limit_truncates_after_sanitizing() {
    let dir = SyntheticDir::new("etiqueta-larga");
    let path = dir.write(
        "sintetico-etiqueta.txt",
        "2026-12-28T10:00:02Z INFO Objetivo\n",
    );
    let long_label = format!("password=SINTETICO_ETIQUETA {}", "palabra ".repeat(60));
    let request = LogPreviewRequest::new(
        "sesion-etiqueta-01",
        session("2026-12-28T10:00:00Z", "2026-12-28T10:01:00Z"),
        vec![path],
    )
    .with_evidence_events(vec![EvidenceEvent {
        at_ms: 2_000,
        kind: EvidenceEventKind::Log,
        label: Some(long_label),
    }]);
    let preview = preview_logs(&request).expect("vista previa etiqueta larga");
    assert_eq!(preview.entries.len(), 1);
    let label = preview.entries[0].correlated_evidence[0]
        .label
        .as_deref()
        .expect("etiqueta presente");
    assert!(label.chars().count() <= trace_logs::MAX_EVIDENCE_LABEL_CHARS);
    assert!(label.ends_with('.'));
    assert!(label.contains(REDACTED));
    assert!(preview.entries[0].correlated_evidence[0].label_truncated);
    assert!(!label.contains("SINTETICO_ETIQUETA"));
    assert!(!format!("{preview:?}").contains("SINTETICO_ETIQUETA"));
    let serialized = serde_json::to_string(&preview).expect("serializar etiqueta larga");
    assert!(serialized.contains("\"label_truncated\":true"));
    let roundtrip: trace_logs::LogPreview =
        serde_json::from_str(&serialized).expect("roundtrip etiqueta larga");
    assert_eq!(roundtrip, preview);
}
