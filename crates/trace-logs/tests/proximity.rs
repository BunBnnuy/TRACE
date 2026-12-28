mod common;

use common::{session, SyntheticDir};
use serde_json::Value;
use trace_logs::{
    preview_logs, EvidenceEvent, EvidenceEventKind, EvidenceMatchKind, LogPreviewRequest,
    ProximityWindow, ProximityWindowError, DEFAULT_PROXIMITY_WINDOW_MS,
    HARD_MAX_PROXIMITY_WINDOW_MS, MAX_PROXIMITY_CANDIDATES_PER_ENTRY, REDACTED_IDENTITY,
    REDACTED_PATH,
};

fn base_request(id: &str, path: std::path::PathBuf) -> LogPreviewRequest {
    LogPreviewRequest::new(
        id,
        session("2026-12-28T10:00:00Z", "2026-12-28T10:01:00Z"),
        vec![path],
    )
}

fn event(at_ms: u64, kind: EvidenceEventKind, label: &str) -> EvidenceEvent {
    EvidenceEvent {
        at_ms,
        kind,
        label: Some(label.to_owned()),
    }
}

#[test]
fn click_followed_by_exception_180ms_is_a_signed_proximity_candidate() {
    let dir = SyntheticDir::new("proximidad-clic-excepcion");
    let path = dir.write(
        "sintetico-proximidad.log",
        "2026-12-28T10:00:01.180Z ERROR Excepcion tras clic password=SINTETICO_EXCEPCION\n",
    );
    let evidence = vec![event(
        1_000,
        EvidenceEventKind::Action,
        "clic usuario=persona_ficticia ruta=C:\\Users\\PersonaFicticia\\app.log",
    )];
    let request = base_request("sesion-proximidad-01", path)
        .with_evidence_events(evidence)
        .with_proximity_window_ms(180)
        .expect("ventana de 180 ms válida");

    let preview = preview_logs(&request).expect("vista previa con proximidad");
    assert_eq!(preview.policy.proximity_window_ms, Some(180));
    assert_eq!(preview.entries.len(), 1);
    let entry = &preview.entries[0];
    assert_eq!(entry.at_ms, 1_180);
    assert_eq!(entry.message, "Excepcion tras clic password=[REDACTADO]");
    assert!(entry.anonymized);
    assert!(!entry.correlated_evidence_truncated);
    assert_eq!(entry.correlated_evidence.len(), 1);

    let candidate = &entry.correlated_evidence[0];
    assert_eq!(candidate.at_ms, 1_000);
    assert_eq!(candidate.kind, EvidenceEventKind::Action);
    assert_eq!(candidate.delta_ms, Some(180));
    assert_eq!(candidate.match_kind, Some(EvidenceMatchKind::Proximity));
    assert!(!candidate.tie);
    let label = candidate.label.as_deref().expect("etiqueta anonimizada");
    assert!(label.contains(REDACTED_IDENTITY));
    assert!(label.contains(REDACTED_PATH));
    assert!(!label.contains("persona_ficticia"));
    assert!(!label.contains("PersonaFicticia"));
    assert_eq!(preview.summary.correlated_entries, 1);
    assert_eq!(preview.summary.uncertainty_count, 0);

    let serialized = serde_json::to_string(&preview).expect("serializar proximidad");
    assert!(serialized.contains("\"delta_ms\":180"));
    assert!(serialized.contains("\"match_kind\":\"proximity\""));
    assert!(serialized.contains("\"proximity_window_ms\":180"));
    for forbidden in [
        "SINTETICO_EXCEPCION",
        "persona_ficticia",
        "PersonaFicticia",
        "sintetico-proximidad.log",
        dir.path().to_string_lossy().as_ref(),
    ] {
        assert!(
            !serialized.contains(forbidden),
            "la salida de proximidad no debe contener {forbidden:?}"
        );
    }

    let roundtrip: trace_logs::LogPreview =
        serde_json::from_str(&serialized).expect("roundtrip de proximidad");
    assert_eq!(roundtrip, preview);
    let again = preview_logs(&request).expect("segunda vista previa con proximidad");
    assert_eq!(again, preview);
    assert_eq!(
        serde_json::to_string(&again).expect("serializar segunda vista previa"),
        serialized
    );
}

#[test]
fn negative_delta_and_tie_are_explicit_and_deterministic() {
    let dir = SyntheticDir::new("proximidad-negativos-empate");
    let path = dir.write(
        "sintetico-proximidad.log",
        concat!(
            "2026-12-28T10:00:01.000Z INFO registro con evento posterior\n",
            "2026-12-28T10:00:02.000Z INFO registro con empate\n",
        ),
    );
    let evidence = vec![
        event(1_180, EvidenceEventKind::Log, "evento posterior"),
        event(1_820, EvidenceEventKind::Action, "candidato anterior"),
        event(2_180, EvidenceEventKind::Screenshot, "candidato posterior"),
    ];
    let request = base_request("sesion-proximidad-02", path)
        .with_evidence_events(evidence)
        .with_proximity_window_ms(180)
        .expect("ventana de 180 ms válida");
    let preview = preview_logs(&request).expect("vista previa con delta negativo y empate");

    let negative = &preview.entries[0];
    assert_eq!(negative.at_ms, 1_000);
    assert_eq!(negative.correlated_evidence.len(), 1);
    let posterior = &negative.correlated_evidence[0];
    assert_eq!(posterior.at_ms, 1_180);
    assert_eq!(posterior.delta_ms, Some(-180));
    assert_eq!(posterior.match_kind, Some(EvidenceMatchKind::Proximity));
    assert!(!posterior.tie);

    let tied = &preview.entries[1];
    assert_eq!(tied.at_ms, 2_000);
    assert_eq!(tied.correlated_evidence.len(), 2);
    assert!(!tied.correlated_evidence_truncated);
    // Orden determinista: menor |delta| y, a igual distancia, delta ascendente
    // (-180 antes que +180); ambos comparten la distancia mínima.
    assert_eq!(tied.correlated_evidence[0].at_ms, 2_180);
    assert_eq!(tied.correlated_evidence[0].delta_ms, Some(-180));
    assert_eq!(
        tied.correlated_evidence[0].kind,
        EvidenceEventKind::Screenshot
    );
    assert!(tied.correlated_evidence[0].tie);
    assert_eq!(tied.correlated_evidence[1].at_ms, 1_820);
    assert_eq!(tied.correlated_evidence[1].delta_ms, Some(180));
    assert_eq!(tied.correlated_evidence[1].kind, EvidenceEventKind::Action);
    assert!(tied.correlated_evidence[1].tie);
    assert!(tied
        .correlated_evidence
        .iter()
        .all(|candidate| candidate.match_kind == Some(EvidenceMatchKind::Proximity)));

    let serialized = serde_json::to_string(&preview).expect("serializar empate");
    assert!(serialized.contains("\"delta_ms\":-180"));
    assert!(serialized.contains("\"tie\":true"));
    let roundtrip: trace_logs::LogPreview =
        serde_json::from_str(&serialized).expect("roundtrip empate");
    assert_eq!(roundtrip, preview);
    let again = preview_logs(&request).expect("segunda vista previa empate");
    assert_eq!(
        serde_json::to_string(&again).expect("serializar segunda vista previa empate"),
        serialized
    );
}

#[test]
fn exact_match_takes_priority_and_is_not_capped_by_proximity_limit() {
    let dir = SyntheticDir::new("proximidad-exacto");
    let path = dir.write(
        "sintetico-proximidad.log",
        "2026-12-28T10:00:01.000Z INFO coincidencia exacta prioritaria\n",
    );
    let mut evidence: Vec<EvidenceEvent> = (0..10)
        .map(|index| event(1_000, EvidenceEventKind::Action, &format!("exacto-{index}")))
        .collect();
    evidence.push(event(
        1_180,
        EvidenceEventKind::Marker,
        "cercano SINTETICO_NO_DEBE_SALIR",
    ));
    assert!(evidence.len() > MAX_PROXIMITY_CANDIDATES_PER_ENTRY);
    let request = base_request("sesion-proximidad-03", path)
        .with_evidence_events(evidence)
        .with_proximity_window_ms(250)
        .expect("ventana válida");
    let preview = preview_logs(&request).expect("vista previa con prioridad exacta");

    assert_eq!(preview.entries.len(), 1);
    let entry = &preview.entries[0];
    assert_eq!(entry.at_ms, 1_000);
    assert_eq!(entry.correlated_evidence.len(), 10);
    assert!(!entry.correlated_evidence_truncated);
    for (index, candidate) in entry.correlated_evidence.iter().enumerate() {
        assert_eq!(candidate.at_ms, 1_000);
        assert_eq!(candidate.delta_ms, Some(0));
        assert_eq!(candidate.match_kind, Some(EvidenceMatchKind::Exact));
        assert!(!candidate.tie);
        assert_eq!(
            candidate.label.as_deref(),
            Some(format!("exacto-{index}").as_str())
        );
    }
    let serialized = serde_json::to_string(&preview).expect("serializar prioridad exacta");
    assert!(!serialized.contains("SINTETICO_NO_DEBE_SALIR"));
    assert!(!serialized.contains("cercano"));
    assert!(serialized.contains("\"match_kind\":\"exact\""));
    assert!(serialized.contains("\"delta_ms\":0"));
}

#[test]
fn window_boundary_is_inclusive_and_out_of_window_events_are_not_matched() {
    let dir = SyntheticDir::new("proximidad-ventana");
    let path = dir.write(
        "sintetico-proximidad.log",
        concat!(
            "2026-12-28T10:00:01.000Z INFO limite inclusivo\n",
            "2026-12-28T10:00:05.000Z INFO fuera de ventana\n",
        ),
    );
    let evidence = vec![
        event(1_250, EvidenceEventKind::Action, "dentro en el limite"),
        event(4_749, EvidenceEventKind::Action, "fuera por 1 ms antes"),
        event(5_251, EvidenceEventKind::Action, "fuera por 1 ms despues"),
    ];
    let request = base_request("sesion-proximidad-04", path)
        .with_evidence_events(evidence)
        .with_proximity_window_ms(250)
        .expect("ventana válida");
    let preview = preview_logs(&request).expect("vista previa de límites de ventana");

    let inside = &preview.entries[0];
    assert_eq!(inside.at_ms, 1_000);
    assert_eq!(inside.correlated_evidence.len(), 1);
    assert_eq!(inside.correlated_evidence[0].at_ms, 1_250);
    assert_eq!(inside.correlated_evidence[0].delta_ms, Some(-250));
    assert_eq!(
        inside.correlated_evidence[0].match_kind,
        Some(EvidenceMatchKind::Proximity)
    );
    assert!(!inside.correlated_evidence[0].tie);

    let outside = &preview.entries[1];
    assert_eq!(outside.at_ms, 5_000);
    assert!(outside.correlated_evidence.is_empty());
    assert!(!outside.correlated_evidence_truncated);

    let serialized = serde_json::to_string(&preview).expect("serializar ventana");
    assert!(!serialized.contains("fuera por 1 ms"));
    assert_eq!(preview.summary.correlated_entries, 1);
}

#[test]
fn multiple_non_tied_candidates_are_explicit_and_sorted_by_distance() {
    let dir = SyntheticDir::new("proximidad-multiples");
    let path = dir.write(
        "sintetico-proximidad.log",
        "2026-12-28T10:00:03.000Z INFO varios candidatos\n",
    );
    let evidence = vec![
        event(2_700, EvidenceEventKind::Marker, "fuera de ventana"),
        event(2_850, EvidenceEventKind::Action, "antes lejano"),
        event(3_100, EvidenceEventKind::Screenshot, "despues cercano"),
        event(3_150, EvidenceEventKind::Uia, "despues lejano"),
    ];
    let request = base_request("sesion-proximidad-05", path)
        .with_evidence_events(evidence)
        .with_proximity_window_ms(200)
        .expect("ventana válida");
    let preview = preview_logs(&request).expect("vista previa con múltiples candidatos");

    let entry = &preview.entries[0];
    assert_eq!(entry.at_ms, 3_000);
    assert_eq!(entry.correlated_evidence.len(), 3);
    assert!(!entry.correlated_evidence_truncated);
    let deltas: Vec<Option<i64>> = entry
        .correlated_evidence
        .iter()
        .map(|candidate| candidate.delta_ms)
        .collect();
    assert_eq!(deltas, vec![Some(-100), Some(-150), Some(150)]);
    assert!(entry.correlated_evidence.iter().all(|candidate| {
        candidate.match_kind == Some(EvidenceMatchKind::Proximity) && !candidate.tie
    }));
    let serialized = serde_json::to_string(&preview).expect("serializar múltiples");
    assert!(!serialized.contains("fuera de ventana"));
}

#[test]
fn proximity_window_and_candidate_limits_are_bounded_and_serializable() {
    assert_eq!(
        ProximityWindow::new(0),
        Err(ProximityWindowError::MustBePositive)
    );
    assert_eq!(
        ProximityWindow::new(HARD_MAX_PROXIMITY_WINDOW_MS + 1),
        Err(ProximityWindowError::ExceedsHardMaximum {
            hard_max_ms: HARD_MAX_PROXIMITY_WINDOW_MS,
        })
    );
    assert_eq!(
        ProximityWindow::new(HARD_MAX_PROXIMITY_WINDOW_MS)
            .expect("máximo duro admitido")
            .window_ms(),
        HARD_MAX_PROXIMITY_WINDOW_MS
    );
    assert_eq!(
        ProximityWindow::default().window_ms(),
        DEFAULT_PROXIMITY_WINDOW_MS
    );
    let window = ProximityWindow::new(180).expect("ventana válida");
    let encoded = serde_json::to_string(&window).expect("serializar ventana");
    assert_eq!(encoded, "180");
    assert_eq!(
        serde_json::from_str::<ProximityWindow>(&encoded).expect("deserializar ventana"),
        window
    );
    assert!(serde_json::from_str::<ProximityWindow>("0").is_err());
    assert!(serde_json::from_str::<ProximityWindow>("2001").is_err());
    let error = ProximityWindow::new(0).expect_err("cero inválido");
    let rendered = format!("{error} {error:?}");
    assert!(!rendered.contains("SINTETICO"));

    let dir = SyntheticDir::new("proximidad-tope");
    let path = dir.write(
        "sintetico-proximidad.log",
        "2026-12-28T10:00:05.000Z INFO objetivo con tope\n",
    );
    let request = base_request("sesion-proximidad-06", path.clone());
    assert_eq!(
        request
            .with_proximity_window_ms(0)
            .expect_err("cero rechazado por el constructor"),
        ProximityWindowError::MustBePositive
    );

    // 12 eventos dentro de la ventana; se conservan los 8 más cercanos.
    let evidence: Vec<EvidenceEvent> = (0..12)
        .map(|index| {
            event(
                4_901 + index,
                EvidenceEventKind::Action,
                &format!("candidato-{index:02}"),
            )
        })
        .collect();
    let request = base_request("sesion-proximidad-06", path)
        .with_evidence_events(evidence)
        .with_proximity_window_ms(250)
        .expect("ventana válida");
    let preview = preview_logs(&request).expect("vista previa con tope de candidatos");
    let entry = &preview.entries[0];
    assert_eq!(entry.at_ms, 5_000);
    assert_eq!(
        entry.correlated_evidence.len(),
        MAX_PROXIMITY_CANDIDATES_PER_ENTRY
    );
    assert!(entry.correlated_evidence_truncated);
    let deltas: Vec<Option<i64>> = entry
        .correlated_evidence
        .iter()
        .map(|candidate| candidate.delta_ms)
        .collect();
    assert_eq!(
        deltas,
        vec![
            Some(88),
            Some(89),
            Some(90),
            Some(91),
            Some(92),
            Some(93),
            Some(94),
            Some(95)
        ]
    );
    let serialized = serde_json::to_string(&preview).expect("serializar tope de candidatos");
    assert!(serialized.contains("\"correlated_evidence_truncated\":true"));
    // Los cuatro candidatos más lejanos no se emiten.
    for omitted in [
        "candidato-00",
        "candidato-01",
        "candidato-02",
        "candidato-03",
    ] {
        assert!(!serialized.contains(omitted), "no debe emitir {omitted}");
    }
    let roundtrip: trace_logs::LogPreview =
        serde_json::from_str(&serialized).expect("roundtrip tope de candidatos");
    assert_eq!(roundtrip, preview);
    let again = preview_logs(&request).expect("segunda vista previa con tope");
    assert_eq!(
        serde_json::to_string(&again).expect("serializar segunda vista previa con tope"),
        serialized
    );
}

#[test]
fn disabled_proximity_preserves_legacy_contract_and_wire_shape() {
    let dir = SyntheticDir::new("proximidad-regresion");
    let path = dir.write(
        "sintetico-proximidad.log",
        concat!(
            "2026-12-28T10:00:01.000Z INFO coincidencia exacta\n",
            "2026-12-28T10:00:01.180Z ERROR excepcion sin coincidencia exacta\n",
        ),
    );
    let evidence = vec![
        event(1_000, EvidenceEventKind::Action, "clic exacto"),
        event(
            1_100,
            EvidenceEventKind::Marker,
            "cercano no correlacionado",
        ),
    ];
    let request = base_request("sesion-proximidad-07", path).with_evidence_events(evidence.clone());
    assert_eq!(request.proximity_window, None);
    let preview = preview_logs(&request).expect("vista previa sin proximidad");

    assert_eq!(preview.policy.proximity_window_ms, None);
    assert_eq!(preview.entries.len(), 2);
    let exact = &preview.entries[0];
    assert_eq!(exact.at_ms, 1_000);
    assert_eq!(exact.correlated_evidence.len(), 1);
    assert_eq!(exact.correlated_evidence[0].at_ms, 1_000);
    assert_eq!(exact.correlated_evidence[0].delta_ms, None);
    assert_eq!(exact.correlated_evidence[0].match_kind, None);
    assert!(!exact.correlated_evidence[0].tie);
    assert!(!exact.correlated_evidence_truncated);
    let near_entry = &preview.entries[1];
    assert_eq!(near_entry.at_ms, 1_180);
    assert!(near_entry.correlated_evidence.is_empty());
    assert!(!near_entry.correlated_evidence_truncated);

    let value = serde_json::to_value(&preview).expect("valor JSON sin proximidad");
    assert!(value["policy"].get("proximity_window_ms").is_none());
    assert!(value["entries"][0]
        .get("correlated_evidence_truncated")
        .is_none());
    let correlated = value["entries"][0]["correlated_evidence"][0]
        .as_object()
        .expect("objeto de evidencia correlacionada");
    assert!(correlated.get("delta_ms").is_none());
    assert!(correlated.get("match_kind").is_none());
    assert!(correlated.get("tie").is_none());
    assert!(correlated.get("label_truncated").is_none());

    let serialized = serde_json::to_string(&preview).expect("serializar sin proximidad");
    assert!(!serialized.contains("proximity_window_ms"));
    assert!(!serialized.contains("delta_ms"));
    assert!(!serialized.contains("match_kind"));
    assert!(!serialized.contains("correlated_evidence_truncated"));
    assert!(!serialized.contains("cercano no correlacionado"));
    let roundtrip: trace_logs::LogPreview =
        serde_json::from_str(&serialized).expect("roundtrip sin proximidad");
    assert_eq!(roundtrip, preview);

    // Activar y desactivar la opción vuelve exactamente al modo previo.
    let disabled_again = request
        .clone()
        .with_proximity_window(ProximityWindow::new(250).expect("ventana válida"))
        .without_proximity();
    assert_eq!(disabled_again.proximity_window, None);
    let preview_again =
        preview_logs(&disabled_again).expect("vista previa tras desactivar proximidad");
    assert_eq!(preview_again, preview);
    assert_eq!(
        serde_json::to_string(&preview_again).expect("serializar tras desactivar"),
        serialized
    );

    let legacy_value: Value = serde_json::from_str(&serialized).expect("valor legado");
    assert!(legacy_value["entries"][0]
        .get("correlated_evidence")
        .is_some());
}
