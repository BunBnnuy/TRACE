mod common;

use std::path::PathBuf;

use common::{session, SyntheticDir};
use trace_logs::{
    preview_logs, EvidenceEvent, EvidenceEventKind, ExplicitTimestamp, LimitField, LimitRule,
    LogFilters, LogLevel, LogLimits, LogPreviewRequest, OmissionReason, PreviewError,
    SessionWindow, SessionWindowError, TimestampError, UncertaintyKind, HARD_MAX_ENTRIES,
    HARD_MAX_EVIDENCE_EVENTS, HARD_MAX_SOURCES,
};

fn request(id: &str, sources: Vec<PathBuf>) -> LogPreviewRequest {
    LogPreviewRequest::new(
        id,
        session("2026-12-28T10:00:00Z", "2026-12-28T10:05:00Z"),
        sources,
    )
}

#[test]
fn session_window_from_start_and_duration_has_inclusive_bounds() {
    let window = SessionWindow::from_start_and_duration("2026-12-28T10:00:00.250Z", 1_500)
        .expect("ventana por duración");
    assert_eq!(window.started_at.as_str(), "2026-12-28T10:00:00.250Z");
    assert_eq!(window.ended_at.as_str(), "2026-12-28T10:00:01.750Z");
    assert_eq!(window.validate(), Ok(()));

    let dir = SyntheticDir::new("ventana");
    let path = dir.write(
        "sintetico-ventana.txt",
        concat!(
            "2026-12-28T10:00:00.250Z INFO inicio exacto\n",
            "2026-12-28T10:00:00.250249Z INFO submilisegundo\n",
            "2026-12-28T10:00:01.749Z WARN casi fin\n",
            "2026-12-28T10:00:01.750Z ERROR fin exacto\n",
            "2026-12-28T10:00:01.751Z ERROR despues del fin\n",
        ),
    );
    let evidence = vec![
        EvidenceEvent {
            at_ms: 0,
            kind: EvidenceEventKind::Marker,
            label: Some("inicio".to_owned()),
        },
        EvidenceEvent {
            at_ms: 1_500,
            kind: EvidenceEventKind::Screenshot,
            label: None,
        },
    ];
    let request = LogPreviewRequest::new("sesion-ventana-01", window, vec![path])
        .with_evidence_events(evidence);
    let preview = preview_logs(&request).expect("vista previa de ventana");

    assert_eq!(preview.session.started_at_utc, "2026-12-28T10:00:00.250Z");
    assert_eq!(preview.session.ended_at_utc, "2026-12-28T10:00:01.750Z");
    assert_eq!(preview.session.duration_ms, 1_500);

    let at_ms: Vec<u64> = preview.entries.iter().map(|entry| entry.at_ms).collect();
    assert_eq!(at_ms, vec![0, 0, 1_499, 1_500]);
    let messages: Vec<&str> = preview
        .entries
        .iter()
        .map(|entry| entry.message.as_str())
        .collect();
    assert_eq!(
        messages,
        vec!["inicio exacto", "submilisegundo", "casi fin", "fin exacto"]
    );
    assert_eq!(preview.entries[0].correlated_evidence.len(), 1);
    assert_eq!(preview.entries[1].correlated_evidence.len(), 1);
    assert!(preview.entries[2].correlated_evidence.is_empty());
    assert_eq!(preview.entries[3].correlated_evidence.len(), 1);

    assert_eq!(preview.omissions.total, 1);
    assert_eq!(preview.omissions.details[0].line, Some(5));
    assert_eq!(
        preview.omissions.details[0].reason,
        OmissionReason::AfterSession
    );
    assert_eq!(preview.summary.uncertainty_count, 1);
    assert_eq!(
        preview.uncertainties,
        vec![trace_logs::Uncertainty {
            kind: UncertaintyKind::SubmillisecondTimestamp,
            source_id: Some("source-01".to_owned()),
            line: Some(2),
            entry_id: Some("log-000002".to_owned()),
        }]
    );

    // Ventana de duración cero construida con offset equivalente.
    let zero = SessionWindow::new("2026-12-28T10:00:00+02:00", "2026-12-28T08:00:00Z")
        .expect("ventana cero");
    assert_eq!(zero.validate(), Ok(()));
    let request = LogPreviewRequest::new(
        "sesion-cero",
        zero,
        vec![dir.write(
            "sintetico-cero.log",
            "2026-12-28T08:00:00Z INFO instante exacto\n2026-12-28T08:00:00.001Z INFO fuera\n",
        )],
    );
    let preview = preview_logs(&request).expect("vista previa ventana cero");
    assert_eq!(preview.session.started_at_utc, "2026-12-28T08:00:00Z");
    assert_eq!(preview.session.ended_at_utc, "2026-12-28T08:00:00Z");
    assert_eq!(preview.session.duration_ms, 0);
    assert_eq!(preview.entries.len(), 1);
    assert_eq!(preview.entries[0].at_ms, 0);
    assert_eq!(preview.entries[0].message, "instante exacto");
    assert_eq!(
        preview.omissions.details[0].reason,
        OmissionReason::AfterSession
    );

    assert_eq!(
        SessionWindow::new("2026-12-28T10:00:01Z", "2026-12-28T10:00:00Z"),
        Err(SessionWindowError::EndBeforeStart)
    );
    assert_eq!(
        SessionWindow::new("2026-12-28T10:00:00", "2026-12-28T10:00:01Z"),
        Err(SessionWindowError::InvalidStart(
            TimestampError::MissingTimezone
        ))
    );
    assert_eq!(
        SessionWindow::new("2026-12-28T10:00:00Z", "no-es-fecha"),
        Err(SessionWindowError::InvalidEnd(TimestampError::TooShort))
    );
    assert_eq!(
        SessionWindow::from_start_and_duration("9999-12-31T23:59:59Z", 2_000),
        Err(SessionWindowError::DurationOverflow)
    );
}

#[test]
fn timestamps_require_explicit_zone_and_strict_rfc3339() {
    let dir = SyntheticDir::new("timestamps");
    let path = dir.write(
        "sintetico-timestamps.log",
        concat!(
            "2024-02-29T23:59:59.123456789Z INFO bisiesto\n",
            "2024-02-29T23:59:59.123000000Z INFO fraccion exacta\n",
            "2024-02-29T18:59:59.500-05:00 WARN con offset\n",
            "2024-02-30T00:00:00Z ERROR fecha invalida\n",
            "2024-02-29T24:00:00Z ERROR hora invalida\n",
            "2024-02-29T23:00:00 INFO sin zona\n",
            "2024-02-29T23:00:00-00:00 INFO offset desconocido\n",
            "2024-02-29T23:00:00+24:00 INFO offset invalido\n",
            "2024-02-29 23:00:00Z INFO espacio no rfc\n",
            "2024-02-29T23:00:00.1234567890Z INFO diez digitos\n",
        ),
    );
    let evidence = vec![EvidenceEvent {
        at_ms: 3_599_123,
        kind: EvidenceEventKind::Action,
        label: None,
    }];
    let request = LogPreviewRequest::new(
        "sesion-timestamps-01",
        session("2024-02-29T23:00:00Z", "2024-03-01T00:00:00Z"),
        vec![path],
    )
    .with_evidence_events(evidence);
    let preview = preview_logs(&request).expect("vista previa de timestamps");

    let at_ms: Vec<u64> = preview.entries.iter().map(|entry| entry.at_ms).collect();
    assert_eq!(at_ms, vec![3_599_123, 3_599_123, 3_599_500]);
    assert_eq!(preview.entries[0].message, "fraccion exacta");
    assert_eq!(preview.entries[0].timestamp_utc, "2024-02-29T23:59:59.123Z");
    assert_eq!(
        preview.entries[1].timestamp_utc,
        "2024-02-29T23:59:59.123456789Z"
    );
    assert_eq!(preview.entries[1].message, "bisiesto");
    assert_eq!(preview.entries[2].timestamp_utc, "2024-02-29T23:59:59.500Z");
    assert_eq!(preview.entries[2].timestamp_offset_minutes, -300);
    assert_eq!(preview.entries[2].message, "con offset");
    assert_eq!(preview.entries[0].correlated_evidence.len(), 1);
    assert_eq!(preview.entries[1].correlated_evidence.len(), 1);
    assert!(preview.entries[2].correlated_evidence.is_empty());

    assert_eq!(preview.omissions.total, 7);
    let count = |reason: OmissionReason| {
        preview
            .omissions
            .by_reason
            .iter()
            .find(|item| item.reason == reason)
            .map(|item| item.count)
            .unwrap_or(0)
    };
    assert_eq!(count(OmissionReason::InvalidTimestamp), 5);
    assert_eq!(count(OmissionReason::MissingTimezone), 2);
    assert_eq!(preview.omissions.details.len(), 7);
    assert_eq!(
        preview.uncertainties,
        vec![trace_logs::Uncertainty {
            kind: UncertaintyKind::SubmillisecondTimestamp,
            source_id: Some("source-01".to_owned()),
            line: Some(1),
            entry_id: Some("log-000002".to_owned()),
        }]
    );

    let serialized = serde_json::to_string(&preview).expect("serializar timestamps");
    for forbidden in [
        "fecha invalida",
        "hora invalida",
        "sin zona",
        "offset desconocido",
        "offset invalido",
        "espacio no rfc",
        "diez digitos",
    ] {
        assert!(!serialized.contains(forbidden));
    }
}

#[test]
fn unusual_offset_and_level_collapse_are_reported() {
    let dir = SyntheticDir::new("niveles");
    let path = dir.write(
        "sintetico-niveles.log",
        concat!(
            "2026-12-28T15:00:00+15:00 INFO offset inusual\n",
            "2026-12-28T00:00:01Z TRACE traza\n",
            "2026-12-28T00:00:02Z FATAL fallo fatal\n",
            "2026-12-28T00:00:03Z NOTICE aviso\n",
            "2026-12-28T00:00:04Z WARN advertencia\n",
            "2026-12-28T00:00:05Z DEBUG depuracion\n",
        ),
    );
    let request = LogPreviewRequest::new(
        "sesion-niveles-01",
        session("2026-12-28T00:00:00Z", "2026-12-28T00:01:00Z"),
        vec![path],
    )
    .with_filters(LogFilters {
        minimum_level: LogLevel::Debug,
    });
    let preview = preview_logs(&request).expect("vista previa de niveles");

    let levels: Vec<LogLevel> = preview.entries.iter().map(|entry| entry.level).collect();
    assert_eq!(
        levels,
        vec![
            LogLevel::Info,
            LogLevel::Debug,
            LogLevel::Error,
            LogLevel::Info,
            LogLevel::Warning,
            LogLevel::Debug,
        ]
    );
    let aliases: Vec<&str> = preview
        .entries
        .iter()
        .map(|entry| entry.original_level.as_str())
        .collect();
    assert_eq!(
        aliases,
        vec!["INFO", "TRACE", "FATAL", "NOTICE", "WARN", "DEBUG"]
    );
    assert_eq!(preview.entries[0].timestamp_offset_minutes, 900);
    assert_eq!(preview.entries[0].timestamp_utc, "2026-12-28T00:00:00Z");
    assert_eq!(preview.entries[0].at_ms, 0);

    assert_eq!(preview.uncertainties.len(), 4);
    assert_eq!(
        preview.uncertainties[0].kind,
        UncertaintyKind::UnusualTimezoneOffset {
            offset_minutes: 900
        }
    );
    assert_eq!(
        preview.uncertainties[0].entry_id.as_deref(),
        Some("log-000001")
    );
    assert_eq!(
        preview.uncertainties[1].kind,
        UncertaintyKind::LevelCollapsed {
            original_level: "TRACE".to_owned(),
            normalized_level: LogLevel::Debug,
        }
    );
    assert_eq!(
        preview.uncertainties[1].entry_id.as_deref(),
        Some("log-000002")
    );
    assert_eq!(
        preview.uncertainties[2].kind,
        UncertaintyKind::LevelCollapsed {
            original_level: "FATAL".to_owned(),
            normalized_level: LogLevel::Error,
        }
    );
    assert_eq!(
        preview.uncertainties[2].entry_id.as_deref(),
        Some("log-000003")
    );
    assert_eq!(
        preview.uncertainties[3].kind,
        UncertaintyKind::LevelCollapsed {
            original_level: "NOTICE".to_owned(),
            normalized_level: LogLevel::Info,
        }
    );
    assert_eq!(
        preview.uncertainties[3].entry_id.as_deref(),
        Some("log-000004")
    );
    assert_eq!(preview.summary.uncertainty_count, 4);
    assert_eq!(preview.summary.correlated_entries, 0);

    let roundtrip: trace_logs::LogPreview =
        serde_json::from_str(&serde_json::to_string(&preview).expect("serializar niveles"))
            .expect("roundtrip niveles");
    assert_eq!(roundtrip, preview);
    let value = serde_json::to_value(&preview).expect("valor niveles");
    assert_eq!(value["uncertainties"][0]["kind"], "unusual_timezone_offset");
    assert_eq!(value["uncertainties"][0]["offset_minutes"], 900);
    assert_eq!(value["uncertainties"][1]["kind"], "level_collapsed");
}

#[test]
fn plain_text_format_variants_and_rejections() {
    let dir = SyntheticDir::new("formatos");
    let path = dir.write(
        "sintetico-formatos.log",
        concat!(
            "2026-12-28T10:00:00Z INFO simple\n",
            "[2026-12-28T10:00:01Z] [WARN] corchetes\n",
            "2026-12-28T10:00:02Z | level=ERROR | barras\n",
            "2026-12-28T10:00:03Z - warning: guion\n",
            "2026-12-28T10:00:04Z (INFO) parentesis\n",
            "2026-12-28T10:00:05Z INFO:\n",
            "2026-12-28T10:00:06Z\n",
            "2026-12-28T10:00:07Z NOEXISTE mensaje\n",
            "INFO 2026-12-28T10:00:08Z sin timestamp al inicio\n",
            "linea de continuacion sin estructura\n",
            "2026-12-28T10:00:09Z INFO\n",
        ),
    );
    let request = LogPreviewRequest::new(
        "sesion-formatos-01",
        session("2026-12-28T10:00:00Z", "2026-12-28T10:01:00Z"),
        vec![path],
    );
    let preview = preview_logs(&request).expect("vista previa formatos");

    let messages: Vec<&str> = preview
        .entries
        .iter()
        .map(|entry| entry.message.as_str())
        .collect();
    assert_eq!(
        messages,
        vec!["simple", "corchetes", "barras", "guion", "parentesis"]
    );
    let levels: Vec<LogLevel> = preview.entries.iter().map(|entry| entry.level).collect();
    assert_eq!(
        levels,
        vec![
            LogLevel::Info,
            LogLevel::Warning,
            LogLevel::Error,
            LogLevel::Warning,
            LogLevel::Info
        ]
    );
    assert_eq!(preview.entries[3].original_level, "WARNING");

    assert_eq!(preview.omissions.total, 6);
    let count = |reason: OmissionReason| {
        preview
            .omissions
            .by_reason
            .iter()
            .find(|item| item.reason == reason)
            .map(|item| item.count)
            .unwrap_or(0)
    };
    assert_eq!(count(OmissionReason::EmptyMessage), 2);
    assert_eq!(count(OmissionReason::MissingLevel), 1);
    assert_eq!(count(OmissionReason::UnsupportedLevel), 1);
    assert_eq!(count(OmissionReason::MissingTimestamp), 1);
    assert_eq!(count(OmissionReason::UnrecognizedFormat), 1);
    let serialized = serde_json::to_string(&preview).expect("serializar formatos");
    assert!(!serialized.contains("linea de continuacion"));
    assert!(!serialized.contains("NOEXISTE"));
}

#[test]
fn request_validation_errors_are_static_and_serializable() {
    let dir = SyntheticDir::new("errores");
    let path = dir.write("secreto-sintetico.log", "2026-12-28T10:00:00Z INFO hola\n");

    let empty = LogPreviewRequest::new(
        "sesion-error-01",
        session("2026-12-28T10:00:00Z", "2026-12-28T10:01:00Z"),
        Vec::new(),
    );
    let error = preview_logs(&empty).expect_err("sin fuentes");
    assert_eq!(error, PreviewError::NoSources);
    assert_eq!(
        serde_json::to_value(&error).expect("serializar error"),
        serde_json::json!({"code": "no_sources"})
    );

    let limits = LogLimits {
        max_bytes_per_file: 0,
        ..LogLimits::default()
    };
    let error = request("sesion-error-01", vec![path.clone()])
        .with_limits(limits)
        .pipe(|request| preview_logs(&request))
        .expect_err("límite cero");
    assert_eq!(
        error,
        PreviewError::InvalidLimits {
            field: LimitField::MaxBytesPerFile,
            rule: LimitRule::MustBePositive,
        }
    );
    assert_eq!(
        serde_json::from_value::<PreviewError>(
            serde_json::to_value(&error).expect("serializar error de límite")
        )
        .expect("deserializar error de límite"),
        error
    );

    let limits = LogLimits {
        max_entries: HARD_MAX_ENTRIES + 1,
        ..LogLimits::default()
    };
    let error = request("sesion-error-01", vec![path.clone()])
        .with_limits(limits)
        .pipe(|request| preview_logs(&request))
        .expect_err("límite duro");
    assert_eq!(
        error,
        PreviewError::InvalidLimits {
            field: LimitField::MaxEntries,
            rule: LimitRule::ExceedsHardMaximum {
                hard_max: HARD_MAX_ENTRIES,
            },
        }
    );

    let invalid_ids = [
        "",
        "con espacio",
        "con/slash",
        "sk-SINTETICO1234567890",
        &"a".repeat(65),
    ];
    for invalid_id in invalid_ids {
        let error = request(invalid_id, vec![path.clone()])
            .pipe(|request| preview_logs(&request))
            .expect_err("session_id inválido");
        assert_eq!(error, PreviewError::InvalidSessionId);
        let rendered = format!("{error:?} {error}");
        assert!(!rendered.contains("SINTETICO"));
        assert!(!rendered.contains("secreto-sintetico"));
    }

    let invalid_window = SessionWindow {
        started_at: ExplicitTimestamp::parse("2026-12-28T10:00:01Z").unwrap(),
        ended_at: ExplicitTimestamp::parse("2026-12-28T10:00:00Z").unwrap(),
    };
    let error = LogPreviewRequest::new("sesion-error-01", invalid_window, vec![path.clone()])
        .pipe(|request| preview_logs(&request))
        .expect_err("ventana invertida");
    assert_eq!(
        error,
        PreviewError::InvalidSessionWindow {
            reason: SessionWindowError::EndBeforeStart,
        }
    );
    assert_eq!(
        serde_json::from_str::<PreviewError>(
            &serde_json::to_string(&error).expect("serializar ventana inválida")
        )
        .expect("deserializar ventana inválida"),
        error
    );

    let many_sources = (0..=HARD_MAX_SOURCES)
        .map(|index| PathBuf::from(format!("SINTETICO-RUTA-{index}.log")))
        .collect();
    let error = request("sesion-error-01", many_sources)
        .pipe(|request| preview_logs(&request))
        .expect_err("demasiadas fuentes");
    assert_eq!(
        error,
        PreviewError::TooManySources {
            selected: HARD_MAX_SOURCES + 1,
            hard_max: HARD_MAX_SOURCES,
        }
    );
    let error_text = format!("{error:?} {error}");
    assert!(!error_text.contains("SINTETICO-RUTA"));
    assert!(!error_text.contains("secreto-sintetico.log"));
    assert!(!error_text.contains(dir.path().to_string_lossy().as_ref()));

    let too_many_events = (0..=HARD_MAX_EVIDENCE_EVENTS)
        .map(|index| EvidenceEvent {
            at_ms: index as u64,
            kind: EvidenceEventKind::Other,
            label: None,
        })
        .collect();
    let error = request("sesion-error-01", vec![path])
        .with_evidence_events(too_many_events)
        .pipe(|request| preview_logs(&request))
        .expect_err("demasiados eventos");
    assert_eq!(
        error,
        PreviewError::TooManyEvidenceEvents {
            supplied: HARD_MAX_EVIDENCE_EVENTS + 1,
            hard_max: HARD_MAX_EVIDENCE_EVENTS,
        }
    );
}

trait Pipe: Sized {
    fn pipe<T>(self, function: impl FnOnce(Self) -> T) -> T {
        function(self)
    }
}

impl<T> Pipe for T {}

#[test]
fn serde_defaults_timestamp_methods_and_level_order() {
    assert_eq!(
        serde_json::from_str::<LogFilters>("{}").unwrap(),
        LogFilters::default()
    );
    assert_eq!(
        serde_json::from_str::<LogLimits>("{}").unwrap(),
        LogLimits::default()
    );
    let partial: LogLimits =
        serde_json::from_str(r#"{"max_entries": 5}"#).expect("límites parciales");
    assert_eq!(partial.max_entries, 5);
    assert_eq!(
        partial.max_bytes_per_file,
        LogLimits::default().max_bytes_per_file
    );

    let event: EvidenceEvent =
        serde_json::from_str(r#"{"at_ms": 123}"#).expect("evento con valores por defecto");
    assert_eq!(event.at_ms, 123);
    assert_eq!(event.kind, EvidenceEventKind::Other);
    assert_eq!(event.label, None);

    for (kind, serialized) in [
        (EvidenceEventKind::Marker, r#""marker""#),
        (EvidenceEventKind::Action, r#""action""#),
        (EvidenceEventKind::Screenshot, r#""screenshot""#),
        (EvidenceEventKind::Uia, r#""uia""#),
        (EvidenceEventKind::Log, r#""log""#),
        (EvidenceEventKind::Other, r#""other""#),
    ] {
        assert_eq!(serde_json::to_string(&kind).unwrap(), serialized);
    }

    assert!(LogLevel::Debug < LogLevel::Info);
    assert!(LogLevel::Info < LogLevel::Warning);
    assert!(LogLevel::Warning < LogLevel::Error);
    assert_eq!(
        serde_json::to_string(&LogLevel::Warning).unwrap(),
        r#""warning""#
    );
    assert_eq!(
        serde_json::to_string(&trace_logs::LogsContractVersion::default()).unwrap(),
        r#""0.1""#
    );

    let timestamp =
        ExplicitTimestamp::parse("2026-12-28T12:00:00.123456+02:00").expect("timestamp explícito");
    assert_eq!(timestamp.to_utc_rfc3339(), "2026-12-28T10:00:00.123456Z");
    assert_eq!(timestamp.offset_minutes(), 120);
    assert!(timestamp.has_submillisecond_precision());
    assert!(!timestamp.is_unusual_offset());
    assert_eq!(
        timestamp.epoch_millis(),
        ExplicitTimestamp::parse("2026-12-28T10:00:00.123Z")
            .unwrap()
            .epoch_millis()
    );
    assert!(!ExplicitTimestamp::parse("2026-12-28T10:00:00.123000Z")
        .unwrap()
        .has_submillisecond_precision());
    assert!(ExplicitTimestamp::parse("2026-12-28T10:00:00+15:00")
        .unwrap()
        .is_unusual_offset());
    assert_eq!(
        ExplicitTimestamp::parse("2026-12-28T10:00:00"),
        Err(TimestampError::MissingTimezone)
    );
    assert_eq!(
        ExplicitTimestamp::parse("2026-12-28T10:00:00-00:00"),
        Err(TimestampError::UnknownOffset)
    );

    let serialized = serde_json::to_string(&timestamp).unwrap();
    assert_eq!(serialized, r#""2026-12-28T12:00:00.123456+02:00""#);
    let roundtrip: ExplicitTimestamp = serde_json::from_str(&serialized).unwrap();
    assert_eq!(roundtrip, timestamp);
    assert!(serde_json::from_str::<ExplicitTimestamp>(r#""2026-12-28T10:00:00""#).is_err());

    let window = SessionWindow::new("2026-12-28T10:00:00Z", "2026-12-28T10:01:00Z").unwrap();
    let serialized = serde_json::to_string(&window).unwrap();
    assert_eq!(
        serde_json::from_str::<SessionWindow>(&serialized).unwrap(),
        window
    );
}
