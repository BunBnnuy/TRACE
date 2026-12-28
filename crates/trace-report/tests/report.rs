mod common;

use std::fs;
use std::path::{Path, PathBuf};

use serde_json::{json, Value};
use trace_analysis::{AnalysisError, AnalysisRequest, IncidentPackage, ModelInputPreview};
use trace_report::{
    build_report, write_report_beside_package, AiReport, EvidenceContext, ProviderMetadata,
    ReportError, ReportEvent, MAX_MODEL_ID_CHARS, MAX_PROVIDER_ID_CHARS, MAX_REPORT_JSON_BYTES,
    MAX_REPORT_MARKDOWN_BYTES,
};

use common::{
    export_v02_package, export_v03_package, png_fixtures, sha256_hex, snapshot_tree, TempDir,
};

const SESSION_ID: &str = "TRACE-SINTETICA-02";
const EXPECTED_TEXT: &str = "El botón debía guardar el formulario.";
const OBSERVED_TEXT: &str = "El botón no guardó el formulario.";
const BUG_NOTE: &str = "Fallo al guardar";
const MARKER_LABEL: &str = "Inicio sintético";
const LOG_MESSAGE: &str = "Clic cercano seleccionado";

fn safe_package(temp: &TempDir) -> PathBuf {
    export_v02_package(
        temp,
        EXPECTED_TEXT,
        OBSERVED_TEXT,
        BUG_NOTE,
        MARKER_LABEL,
        LOG_MESSAGE,
    )
}

fn preview_for(package_dir: &Path) -> (IncidentPackage, ModelInputPreview) {
    let package = IncidentPackage::open(package_dir).expect("abrir paquete sintético");
    let request = AnalysisRequest::new()
        .with_screenshot("shot-inicial")
        .with_log_entry("entry-12-cccccccccccccccc");
    let preview = package
        .prepare_model_input(&request)
        .expect("preparar vista previa sintética");
    (package, preview)
}

fn safe_response() -> Value {
    json!({
        "summary": "La captura inicial y el log advertido acompañan al clic marcado como bug.",
        "findings": [
            {
                "statement": "El clic izquierdo ocurrió a 1000 ms y tiene captura posterior enlazada.",
                "kind": "observation",
                "evidence_ids": [
                    "event:step-000003",
                    "image:shot-inicial",
                    "log:entry-12-cccccccccccccccc"
                ]
            },
            {
                "statement": "El tester esperaba que el botón guardara y observó que no lo hizo.",
                "kind": "tester_report",
                "evidence_ids": ["annotation:expected", "annotation:observed"]
            },
            {
                "statement": "Es posible que el segundo clic no guardara por el estado previo.",
                "kind": "hypothesis",
                "evidence_ids": ["event:step-000005"]
            }
        ],
        "limitations": ["No se adjuntó la captura no seleccionada."]
    })
}

fn provider() -> ProviderMetadata {
    ProviderMetadata::new("proveedor-prueba").with_model("modelo-sintetico-1")
}

fn build_safe(preview: &ModelInputPreview) -> AiReport {
    build_report(preview, &safe_response().to_string(), &provider()).expect("informe válido")
}

fn assert_no_controls(value: &Value) {
    match value {
        Value::String(text) => {
            for ch in text.chars() {
                assert!(
                    !ch.is_control() && !is_format_control(ch),
                    "control sin neutralizar: U+{:04X}",
                    ch as u32
                );
            }
        }
        Value::Array(items) => {
            for item in items {
                assert_no_controls(item);
            }
        }
        Value::Object(map) => {
            for (key, item) in map {
                for ch in key.chars() {
                    assert!(
                        !ch.is_control() && !is_format_control(ch),
                        "control sin neutralizar en clave: U+{:04X}",
                        ch as u32
                    );
                }
                assert_no_controls(item);
            }
        }
        _ => {}
    }
}

fn is_format_control(ch: char) -> bool {
    matches!(
        ch as u32,
        0x061C
            | 0x200B..=0x200F
            | 0x202A..=0x202E
            | 0x2060..=0x206F
            | 0xFEFF
            | 0xFFF9..=0xFFFB
    )
}

fn assert_contains_all(haystack: &str, needles: &[&str]) {
    for needle in needles {
        assert!(
            haystack.contains(needle),
            "falta el fragmento esperado: {needle}"
        );
    }
}

#[test]
fn valid_report_links_evidence_context_hashes_and_publishes_atomically() {
    let temp = TempDir::new("valid");
    let package_dir = safe_package(&temp);
    let (package, preview) = preview_for(&package_dir);
    let png_a = png_fixtures().0;
    let png_b = png_fixtures().1;
    let context_json = preview.context_json().expect("contexto JSON");
    let expected_context_sha = sha256_hex(context_json.as_bytes());

    let report = build_safe(&preview);
    let analysis = report.analysis();

    assert_eq!(analysis.schema, "trace-ai-analysis");
    assert_eq!(analysis.schema_version, "1");
    assert!(analysis.review_notice.ai_generated);
    assert!(analysis.review_notice.requires_human_review);
    assert!(analysis.review_notice.message.contains("revisión humana"));
    assert_eq!(analysis.provider.provider_id, "proveedor-prueba");
    assert_eq!(
        analysis.provider.model.as_deref(),
        Some("modelo-sintetico-1")
    );
    assert_eq!(analysis.context.session_id, SESSION_ID);
    assert_eq!(analysis.context.manifest_sha256, package.manifest_sha256());
    assert_eq!(analysis.context.context_sha256, expected_context_sha);
    assert_eq!(analysis.context.context_json_bytes, context_json.len());
    assert_eq!(analysis.context.timeline_event_count, 6);
    assert_eq!(analysis.context.timeline_events_included, 6);
    assert_eq!(analysis.context.available_screenshots, 2);
    assert_eq!(analysis.context.selected_images, 1);
    assert_eq!(analysis.context.available_log_entries, 2);
    assert_eq!(analysis.context.selected_log_entries, 1);
    assert_eq!(analysis.findings.observations.len(), 1);
    assert_eq!(analysis.findings.tester_reports.len(), 1);
    assert_eq!(analysis.findings.hypotheses.len(), 1);
    assert_eq!(
        analysis.limitations,
        vec!["No se adjuntó la captura no seleccionada."]
    );
    assert!(analysis.scope_limitations.len() >= 4);

    let observation = &analysis.findings.observations[0];
    assert_eq!(observation.evidence.len(), 3);
    assert_eq!(observation.evidence[0].evidence_id, "event:step-000003");
    assert_eq!(observation.evidence[0].kind, "timeline_event");
    match &observation.evidence[0].context {
        EvidenceContext::Event {
            step_id,
            event_index,
            at_ms,
            bug_marked,
            event,
            untrusted_texts,
            ..
        } => {
            assert_eq!(step_id, "step-000003");
            assert_eq!(*event_index, 2);
            assert_eq!(*at_ms, 1_000);
            assert!(*bug_marked);
            match event {
                ReportEvent::Click {
                    button,
                    x,
                    y,
                    after_capture,
                    before_screenshot_id,
                    ..
                } => {
                    assert_eq!(button, "left");
                    assert_eq!((*x, *y), (2, 1));
                    assert_eq!(before_screenshot_id.as_deref(), Some("shot-inicial"));
                    assert_eq!(after_capture.status, "linked");
                    assert_eq!(after_capture.screenshot_id.as_deref(), Some("shot-despues"));
                    assert_eq!(after_capture.captured_at_ms, Some(1_500));
                }
                other => panic!("evento inesperado: {other:?}"),
            }
            assert!(untrusted_texts.iter().any(|text| text.text == BUG_NOTE));
        }
        other => panic!("contexto inesperado: {other:?}"),
    }

    match &observation.evidence[1].context {
        EvidenceContext::Image {
            screenshot_id,
            package_path,
            media_type,
            width,
            height,
            sha256,
            ..
        } => {
            assert_eq!(screenshot_id, "shot-inicial");
            assert_eq!(package_path, "screenshots/01-inicial.png");
            assert_eq!(media_type, "image/png");
            assert_eq!((*width, *height), (4, 3));
            assert_eq!(*sha256, sha256_hex(&png_a));
        }
        other => panic!("contexto inesperado: {other:?}"),
    }

    match &observation.evidence[2].context {
        EvidenceContext::Log {
            entry_id,
            at_ms,
            timestamp_utc,
            timestamp_offset_minutes,
            level,
            original_level,
            source_id,
            anonymized,
            message_truncated,
            correlated_evidence_truncated,
            correlated_evidence,
            untrusted_texts,
        } => {
            assert_eq!(entry_id, "entry-12-cccccccccccccccc");
            assert_eq!(*at_ms, 1_250);
            assert_eq!(timestamp_utc, "2026-12-24T10:15:31.250Z");
            assert_eq!(*timestamp_offset_minutes, 0);
            assert_eq!(level, "warning");
            assert_eq!(original_level, "WARN");
            assert_eq!(source_id, "source-01");
            assert!(!*anonymized);
            assert!(*message_truncated);
            assert!(*correlated_evidence_truncated);
            assert_eq!(correlated_evidence.len(), 1);
            assert_eq!(correlated_evidence[0].kind, "action");
            assert_eq!(correlated_evidence[0].delta_ms, Some(250));
            assert!(correlated_evidence[0].tie);
            assert!(untrusted_texts.iter().any(|text| text.text == LOG_MESSAGE));
            assert!(untrusted_texts
                .iter()
                .any(|text| text.text == "Etiqueta sintética"));
        }
        other => panic!("contexto inesperado: {other:?}"),
    }

    let tester_report = &analysis.findings.tester_reports[0];
    assert_eq!(tester_report.evidence.len(), 2);
    match &tester_report.evidence[0].context {
        EvidenceContext::Annotation {
            field,
            text,
            truncated,
        } => {
            assert_eq!(field, "expected");
            assert_eq!(text, EXPECTED_TEXT);
            assert!(!*truncated);
        }
        other => panic!("contexto inesperado: {other:?}"),
    }
    match &tester_report.evidence[1].context {
        EvidenceContext::Annotation { field, text, .. } => {
            assert_eq!(field, "observed");
            assert_eq!(text, OBSERVED_TEXT);
        }
        other => panic!("contexto inesperado: {other:?}"),
    }

    let omission_codes: Vec<(&str, usize)> = analysis
        .context
        .omissions
        .iter()
        .map(|omission| (omission.code.as_str(), omission.count))
        .collect();
    assert!(omission_codes.contains(&("images_not_selected_for_model", 1)));
    assert!(omission_codes.contains(&("logs_not_selected_for_model", 1)));

    let markdown = report.markdown();
    assert_contains_all(
        markdown,
        &[
            "# Informe de análisis de IA",
            "Contenido generado por IA. Requiere revisión humana.",
            "## Procedencia y alcance",
            "## Resumen generado por IA",
            "## Observaciones (generadas por IA)",
            "## Relatos del tester (atribuidos por la IA)",
            "## Hipótesis de la IA",
            "## Limitaciones declaradas por la IA",
            "## Limitaciones del informe",
            "## Omisiones del contexto",
            "proveedor\\-prueba",
            "modelo\\-sintetico\\-1",
            SESSION_ID,
            package.manifest_sha256(),
            &expected_context_sha,
            "screenshots/01-inicial.png",
            &sha256_hex(&png_a),
            "event:step-000003",
            "step-000003",
            "00:00:01.000",
            "1000 ms",
            "entry-12-cccccccccccccccc",
            "2026-12-24T10:15:31.250Z",
            "source-01",
            "images_not_selected_for_model",
            "logs_not_selected_for_model",
            "No se adjuntó la captura no seleccionada",
            "El botón debía guardar el formulario",
            "El botón no guardó el formulario",
        ],
    );
    assert!(markdown.ends_with('\n'));
    assert!(!markdown.contains('\r'));

    let json_text = report.json();
    assert_eq!(
        json_text,
        format!(
            "{}\n",
            serde_json::to_string_pretty(report.analysis()).expect("serializar análisis")
        )
    );
    assert!(json_text.ends_with('\n'));
    assert!(!json_text.contains('\r'));
    let parsed: Value = serde_json::from_str(json_text).expect("JSON del informe");
    assert_eq!(parsed["schema"], "trace-ai-analysis");
    assert_eq!(parsed["schema_version"], "1");
    assert_eq!(parsed["review_notice"]["ai_generated"], true);
    assert_eq!(parsed["review_notice"]["requires_human_review"], true);
    assert_eq!(
        parsed["context"]["manifest_sha256"],
        package.manifest_sha256()
    );
    assert_eq!(parsed["context"]["context_sha256"], expected_context_sha);
    assert_eq!(parsed["context"]["context_json_bytes"], context_json.len());
    assert_eq!(parsed["provider"]["provider_id"], "proveedor-prueba");
    assert_eq!(parsed["provider"]["model"], "modelo-sintetico-1");
    assert_eq!(
        parsed["findings"]["observations"].as_array().unwrap().len(),
        1
    );
    assert_eq!(
        parsed["findings"]["tester_reports"]
            .as_array()
            .unwrap()
            .len(),
        1
    );
    assert_eq!(
        parsed["findings"]["hypotheses"].as_array().unwrap().len(),
        1
    );
    let image_context = &parsed["findings"]["observations"][0]["evidence"][1]["context"];
    assert_eq!(image_context["type"], "image");
    assert_eq!(image_context["package_path"], "screenshots/01-inicial.png");
    assert_eq!(image_context["sha256"], sha256_hex(&png_a));
    let image_keys: Vec<&str> = image_context
        .as_object()
        .unwrap()
        .keys()
        .map(String::as_str)
        .collect();
    assert!(!image_keys.contains(&"bytes"));
    assert_no_controls(&parsed);

    // Sin rutas absolutas ni bytes PNG en ninguno de los artefactos.
    let temp_text = temp.path().to_string_lossy();
    let package_text = package_dir.to_string_lossy();
    for artifact in [markdown, json_text] {
        assert!(!artifact.contains(temp_text.as_ref()));
        assert!(!artifact.contains(package_text.as_ref()));
        for image in [&png_a, &png_b] {
            assert!(!artifact
                .as_bytes()
                .windows(image.len())
                .any(|window| window == image.as_slice()));
        }
    }

    // Publicación opcional junto al paquete, sin tocar el original.
    let package_before = snapshot_tree(&package_dir);
    let parent = package_dir.parent().expect("padre del paquete");
    let published = report
        .write_beside_package(&package_dir)
        .expect("publicar informe");
    assert_eq!(
        published.directory_name,
        format!("trace-report-{SESSION_ID}")
    );
    assert_eq!(published.directory, parent.join(&published.directory_name));
    assert_eq!(
        published.markdown_path,
        published.directory.join("AI_ANALYSIS.md")
    );
    assert_eq!(
        published.json_path,
        published.directory.join("ai-analysis.json")
    );
    assert_eq!(
        fs::read(&published.markdown_path).unwrap(),
        report.markdown().as_bytes()
    );
    assert_eq!(
        fs::read(&published.json_path).unwrap(),
        report.json().as_bytes()
    );
    assert_eq!(
        published.markdown_sha256,
        sha256_hex(report.markdown().as_bytes())
    );
    assert_eq!(published.json_sha256, sha256_hex(report.json().as_bytes()));
    assert_eq!(published.markdown_bytes, report.markdown().len());
    assert_eq!(published.json_bytes, report.json().len());
    let published_tree = snapshot_tree(&published.directory);
    assert_eq!(
        published_tree
            .keys()
            .map(String::as_str)
            .collect::<Vec<_>>(),
        vec!["AI_ANALYSIS.md", "ai-analysis.json"]
    );
    assert_eq!(snapshot_tree(&package_dir), package_before);
    assert_no_staging_left(parent);

    // Un segundo intento no sobrescribe ni altera el informe publicado.
    let before_second = snapshot_tree(&published.directory);
    let error = write_report_beside_package(&package_dir, &report)
        .expect_err("no debe sobrescribir un destino existente");
    assert_eq!(error, ReportError::DestinationAlreadyExists);
    assert_eq!(error.code(), "destination_already_exists");
    assert_eq!(snapshot_tree(&published.directory), before_second);
    assert_eq!(snapshot_tree(&package_dir), package_before);
    assert_no_staging_left(parent);
}

fn assert_no_staging_left(parent: &Path) {
    let leftovers: Vec<String> = fs::read_dir(parent)
        .expect("leer padre")
        .map(|entry| entry.unwrap().file_name().to_string_lossy().into_owned())
        .filter(|name| name.starts_with(".trace-report-staging-"))
        .collect();
    assert!(
        leftovers.is_empty(),
        "quedaron directorios de staging: {leftovers:?}"
    );
}

#[test]
fn rejects_invented_citation_and_invalid_responses_without_generating() {
    let temp = TempDir::new("invented");
    let package_dir = safe_package(&temp);
    let (_package, preview) = preview_for(&package_dir);
    let parent = package_dir.parent().expect("padre del paquete");

    let invented = json!({
        "summary": "Cita inventada",
        "findings": [{
            "statement": "Cita un paso que no existe.",
            "kind": "observation",
            "evidence_ids": ["event:step-999999"]
        }],
        "limitations": []
    });
    // Aunque el proveedor también sea inválido, primero se revalida la respuesta.
    let error = build_report(&preview, &invented.to_string(), &ProviderMetadata::new(""))
        .expect_err("debe rechazar una cita inventada");
    assert_eq!(
        error,
        ReportError::Analysis(AnalysisError::UnknownEvidenceId { finding_index: 0 })
    );
    assert_eq!(error.code(), "unknown_evidence_id");
    assert!(!error.to_string().contains("step-999999"));

    let unknown_field = json!({
        "summary": "x",
        "findings": [{
            "statement": "x",
            "kind": "observation",
            "evidence_ids": ["event:step-000001"]
        }],
        "limitations": [],
        "extra": true
    });
    assert_eq!(
        build_report(&preview, &unknown_field.to_string(), &provider()).unwrap_err(),
        ReportError::Analysis(AnalysisError::InvalidResponseJson)
    );
    assert_eq!(
        build_report(&preview, "{no es json", &provider())
            .unwrap_err()
            .code(),
        "invalid_response_json"
    );

    let annotation_only_observation = json!({
        "summary": "x",
        "findings": [{
            "statement": "Observación basada solo en anotación no confiable.",
            "kind": "observation",
            "evidence_ids": ["annotation:expected"]
        }],
        "limitations": []
    });
    assert_eq!(
        build_report(
            &preview,
            &annotation_only_observation.to_string(),
            &provider()
        )
        .unwrap_err(),
        ReportError::Analysis(AnalysisError::InvalidResponse {
            field: "findings.evidence_ids",
            reason: "observation_requires_non_annotation_evidence",
        })
    );

    // Ningún intento fallido debe crear el directorio de salida.
    let names: Vec<String> = fs::read_dir(parent)
        .unwrap()
        .map(|entry| entry.unwrap().file_name().to_string_lossy().into_owned())
        .collect();
    assert!(
        !names.iter().any(|name| name.starts_with("trace-report-")),
        "no debe generarse salida tras un rechazo: {names:?}"
    );
    assert_no_staging_left(parent);
}

#[test]
fn escapes_markdown_html_links_and_controls_in_model_and_untrusted_text() {
    let temp = TempDir::new("injection");
    let expected = "Esperado [clic](javascript:alert(1)) <img src=x onerror=alert(2)>";
    let observed = "Observado ![x](https://evil.example/a.png) **negrita** &lt;script&gt;";
    let bug_note = "Nota <script>alert('nota')</script> [enlace](https://evil.example/n)";
    let marker_label = "Inicio [m](https://evil.example/m) <svg onload=alert(3)>";
    let log_message = "Mensaje <iframe src=x></iframe> https://evil.example/log";
    let package_dir = export_v02_package(
        &temp,
        expected,
        observed,
        bug_note,
        marker_label,
        log_message,
    );
    let (_package, preview) = preview_for(&package_dir);

    let injected_response = json!({
        "summary": "Resumen <script>alert('s')</script> [click](https://evil.example/s) ![img](https://evil.example/i.png) &lt;b&gt; \u{0000}\u{202e} final\nsegunda línea",
        "findings": [
            {
                "statement": "Observación <b>fuerte</b> [x](javascript:void(0)) `código` \u{0007}",
                "kind": "observation",
                "evidence_ids": [
                    "event:step-000001",
                    "image:shot-inicial",
                    "log:entry-12-cccccccccccccccc"
                ]
            },
            {
                "statement": "El tester dijo <script>alert('t')</script> [x](https://evil.example/t)",
                "kind": "tester_report",
                "evidence_ids": ["annotation:expected", "annotation:observed"]
            },
            {
                "statement": "```html\n<script>alert('h')</script>\n``` **hipótesis**",
                "kind": "hypothesis",
                "evidence_ids": ["event:step-000003"]
            }
        ],
        "limitations": ["Limitación <iframe src=x></iframe> https://evil.example/l \u{0007}\nsegunda"]
    });
    let report = build_report(&preview, &injected_response.to_string(), &provider())
        .expect("informe con inyecciones");
    let markdown = report.markdown();
    let parsed: Value = serde_json::from_str(report.json()).expect("JSON válido");

    // El Markdown no contiene HTML crudo, enlaces, imágenes, autollenlaces ni
    // controles procedentes de los datos. Las entidades de entrada se escapan
    // con barra invertida y los ángulos se codifican como `&lt;`/`&gt;`.
    for forbidden in [
        "<",
        "<script",
        "<img",
        "<svg",
        "<iframe",
        "<b>",
        "</",
        "javascript:",
        "https://",
        "http://",
        "](",
        "![",
        "onerror=",
        "onload=",
        "```",
        "\u{0000}",
        "\u{202e}",
        "\u{0007}",
        "\r",
    ] {
        assert!(
            !markdown.contains(forbidden),
            "el Markdown no debe contener crudo: {forbidden:?}"
        );
    }

    // Los textos siguen presentes como datos escapados, no se eliminan.
    assert_contains_all(
        markdown,
        &[
            "Resumen &lt;script&gt;alert\\(\\'s\\'\\)&lt;\\/script&gt;",
            "\\[click\\]\\(https\\:\\/\\/evil\\.example\\/s\\)",
            "\\!\\[img\\]\\(https\\:\\/\\/evil\\.example\\/i\\.png\\)",
            "\\&lt\\;b\\&gt\\;",
            "Observación &lt;b&gt;fuerte&lt;\\/b&gt;",
            "El tester dijo &lt;script&gt;",
            "\\`\\`\\`html &lt;script&gt;alert\\(\\'h\\'\\)&lt;\\/script&gt; \\`\\`\\`",
            "Esperado \\[clic\\]\\(javascript\\:alert\\(1\\)\\) &lt;img src\\=x onerror\\=alert\\(2\\)&gt;",
            "Observado \\!\\[x\\]\\(https\\:\\/\\/evil\\.example\\/a\\.png\\) \\*\\*negrita\\*\\* \\&lt\\;script\\&gt\\;",
            "Nota &lt;script&gt;alert\\(\\'nota\\'\\)&lt;\\/script&gt;",
            "Inicio \\[m\\]\\(https\\:\\/\\/evil\\.example\\/m\\) &lt;svg onload\\=alert\\(3\\)&gt;",
            // trace-logs sanea la URL y el cierre tipo etiqueta antes de exportar;
            // el texto resultante también se escapa como dato en el informe.
            "Mensaje &lt;iframe src\\=x&gt;&lt;\\[RUTA\\]&gt; \\[URL\\]",
            "Limitación &lt;iframe src\\=x&gt;&lt;\\/iframe&gt; https\\:\\/\\/evil\\.example\\/l segunda",
        ],
    );
    // La inyección no crea encabezados ni líneas nuevas: solo los 3 hallazgos.
    assert_eq!(markdown.matches("\n### ").count(), 3);

    // El JSON conserva los textos como datos neutralizados de una sola línea.
    assert_no_controls(&parsed);
    let summary = parsed["summary"].as_str().unwrap();
    assert!(summary.contains("Resumen <script>"));
    assert!(summary.ends_with("final segunda línea"));
    assert!(!summary.contains('\n'));
    assert!(parsed["limitations"][0]
        .as_str()
        .unwrap()
        .ends_with("l segunda"));

    let observation_evidence = parsed["findings"]["observations"][0]["evidence"]
        .as_array()
        .unwrap();
    let marker_texts = observation_evidence[0]["context"]["untrusted_texts"]
        .as_array()
        .unwrap();
    assert!(marker_texts.iter().any(|item| {
        item["text"]
            .as_str()
            .unwrap()
            .contains("<svg onload=alert(3)>")
            && item["field"] == "marker.label"
    }));
    let log_texts = observation_evidence[2]["context"]["untrusted_texts"]
        .as_array()
        .unwrap();
    let preview_log_message = preview
        .context
        .untrusted_data
        .iter()
        .find(|item| item.evidence_id == "log:entry-12-cccccccccccccccc" && item.field == "message")
        .expect("mensaje de log en el contexto")
        .text
        .clone();
    assert!(preview_log_message.contains("<iframe src=x>"));
    assert!(log_texts
        .iter()
        .any(|item| item["field"] == "message" && item["text"] == preview_log_message));
    let tester_evidence = parsed["findings"]["tester_reports"][0]["evidence"]
        .as_array()
        .unwrap();
    assert_eq!(
        tester_evidence[0]["context"]["text"],
        "Esperado [clic](javascript:alert(1)) <img src=x onerror=alert(2)>"
    );
    assert_eq!(
        tester_evidence[1]["context"]["text"],
        "Observado ![x](https://evil.example/a.png) **negrita** &lt;script&gt;"
    );
}

#[test]
fn output_is_deterministic_and_independent_of_package_location() {
    let temp_a = TempDir::new("det-a");
    let temp_b = TempDir::new("det-b");
    let package_a = safe_package(&temp_a);
    let package_b = safe_package(&temp_b);
    let (_pkg_a, preview_a) = preview_for(&package_a);
    let (_pkg_b, preview_b) = preview_for(&package_b);
    let response = safe_response().to_string();

    let report_a1 = build_report(&preview_a, &response, &provider()).unwrap();
    let report_a2 = build_report(&preview_a, &response, &provider()).unwrap();
    let report_b = build_report(&preview_b, &response, &provider()).unwrap();

    assert_eq!(report_a1, report_a2);
    assert_eq!(report_a1.markdown(), report_b.markdown());
    assert_eq!(report_a1.json(), report_b.json());
    assert_eq!(report_a1.analysis(), report_b.analysis());
    assert_eq!(report_a1.context_sha256(), report_b.context_sha256());
    assert_eq!(report_a1.manifest_sha256(), report_b.manifest_sha256());

    let temp_a_text = temp_a.path().to_string_lossy();
    let temp_b_text = temp_b.path().to_string_lossy();
    for artifact in [report_a1.markdown(), report_a1.json()] {
        assert!(!artifact.contains(temp_a_text.as_ref()));
        assert!(!artifact.contains(temp_b_text.as_ref()));
        assert!(!artifact.contains('\r'));
        assert!(artifact.ends_with('\n'));
    }
}

#[test]
fn enforces_response_and_provider_metadata_limits() {
    let temp = TempDir::new("limits");
    let package_dir = safe_package(&temp);
    let (_package, preview) = preview_for(&package_dir);
    let p = provider();

    // Resumen: máximo exacto aceptado y máximo + 1 rechazado.
    let mut max_summary = safe_response();
    max_summary["summary"] = json!("s".repeat(4_000));
    let report = build_report(&preview, &max_summary.to_string(), &p).expect("resumen máximo");
    assert_eq!(report.analysis().summary.chars().count(), 4_000);
    assert!(report.markdown().len() <= MAX_REPORT_MARKDOWN_BYTES);
    assert!(report.json().len() <= MAX_REPORT_JSON_BYTES);
    let mut too_long_summary = max_summary.clone();
    too_long_summary["summary"] = json!("s".repeat(4_001));
    let error = build_report(&preview, &too_long_summary.to_string(), &p).unwrap_err();
    assert_eq!(
        error,
        ReportError::Analysis(AnalysisError::InvalidResponse {
            field: "summary",
            reason: "too_long",
        })
    );
    assert_eq!(error.code(), "invalid_response");

    // Número de hallazgos: 32 aceptado, 33 rechazado.
    let finding = json!({
        "statement": "Hallazgo breve.",
        "kind": "observation",
        "evidence_ids": ["event:step-000001"]
    });
    let mut max_findings = json!({
        "summary": "x",
        "findings": vec![finding.clone(); 32],
        "limitations": []
    });
    build_report(&preview, &max_findings.to_string(), &p).expect("32 hallazgos");
    max_findings["findings"] = json!(vec![finding; 33]);
    assert_eq!(
        build_report(&preview, &max_findings.to_string(), &p).unwrap_err(),
        ReportError::Analysis(AnalysisError::InvalidResponse {
            field: "findings",
            reason: "too_many",
        })
    );

    // Citas: 8 aceptadas, 9 rechazadas.
    let eight_ids = [
        "event:step-000001",
        "event:step-000002",
        "event:step-000003",
        "event:step-000004",
        "event:step-000005",
        "event:step-000006",
        "image:shot-inicial",
        "log:entry-12-cccccccccccccccc",
    ];
    let mut eight = safe_response();
    eight["findings"] = json!([{
        "statement": "Ocho citas válidas.",
        "kind": "observation",
        "evidence_ids": eight_ids
    }]);
    build_report(&preview, &eight.to_string(), &p).expect("8 citas");
    let mut nine_ids = eight_ids.to_vec();
    nine_ids.push("annotation:expected");
    eight["findings"][0]["evidence_ids"] = json!(nine_ids);
    assert_eq!(
        build_report(&preview, &eight.to_string(), &p).unwrap_err(),
        ReportError::Analysis(AnalysisError::InvalidResponse {
            field: "findings.evidence_ids",
            reason: "too_many",
        })
    );

    // Limitaciones: 16 aceptadas, 17 rechazadas; 500 aceptadas, 501 rechazadas.
    let mut sixteen = safe_response();
    sixteen["limitations"] = json!(vec!["l".repeat(500); 16]);
    build_report(&preview, &sixteen.to_string(), &p).expect("16 limitaciones");
    sixteen["limitations"] = json!(vec!["l"; 17]);
    assert_eq!(
        build_report(&preview, &sixteen.to_string(), &p).unwrap_err(),
        ReportError::Analysis(AnalysisError::InvalidResponse {
            field: "limitations",
            reason: "too_many",
        })
    );
    sixteen["limitations"] = json!(["l".repeat(501)]);
    assert_eq!(
        build_report(&preview, &sixteen.to_string(), &p).unwrap_err(),
        ReportError::Analysis(AnalysisError::InvalidResponse {
            field: "limitations",
            reason: "too_long",
        })
    );

    // Respuesta por encima del máximo de bytes JSON (aunque cada campo respete
    // su límite en caracteres, los caracteres no ASCII ocupan más bytes).
    let oversized_bytes = json!({
        "summary": "ñ".repeat(4_000),
        "findings": vec![json!({
            "statement": "ñ".repeat(1_000),
            "kind": "observation",
            "evidence_ids": ["event:step-000001"]
        }); 32],
        "limitations": (0..16).map(|_| "ñ".repeat(500)).collect::<Vec<_>>()
    })
    .to_string();
    assert!(oversized_bytes.len() > 64 * 1024);
    assert_eq!(
        build_report(&preview, &oversized_bytes, &p).unwrap_err(),
        ReportError::Analysis(AnalysisError::InvalidResponse {
            field: "response",
            reason: "too_large",
        })
    );

    // Metadatos del proveedor: bordes exactos y rechazo de excesos/controles.
    let valid_response = safe_response().to_string();
    let max_provider = "a".repeat(MAX_PROVIDER_ID_CHARS);
    let max_model = "m".repeat(MAX_MODEL_ID_CHARS);
    let report = build_report(
        &preview,
        &valid_response,
        &ProviderMetadata::new(max_provider.clone()).with_model(max_model.clone()),
    )
    .expect("metadatos en el máximo");
    assert_eq!(
        report.analysis().provider.provider_id.chars().count(),
        MAX_PROVIDER_ID_CHARS
    );
    assert_eq!(
        report
            .analysis()
            .provider
            .model
            .as_deref()
            .unwrap()
            .chars()
            .count(),
        MAX_MODEL_ID_CHARS
    );

    let too_long_provider = ProviderMetadata::new("a".repeat(MAX_PROVIDER_ID_CHARS + 1));
    assert_eq!(
        build_report(&preview, &valid_response, &too_long_provider).unwrap_err(),
        ReportError::InvalidProviderMetadata {
            field: "provider_id",
            reason: "too_long",
        }
    );
    assert_eq!(
        build_report(&preview, &valid_response, &ProviderMetadata::new("")).unwrap_err(),
        ReportError::InvalidProviderMetadata {
            field: "provider_id",
            reason: "empty",
        }
    );
    for invalid in ["con espacio", "linea\nnueva", "ñ", "<script>"] {
        if invalid == "<script>" {
            // Es ASCII visible: se acepta como identificador y se escapa en Markdown.
            let report = build_report(&preview, &valid_response, &ProviderMetadata::new(invalid))
                .expect("proveedor ASCII visible");
            assert!(!report.markdown().contains("<script>"));
            assert!(report.markdown().contains("&lt;script&gt;"));
            continue;
        }
        assert_eq!(
            build_report(&preview, &valid_response, &ProviderMetadata::new(invalid)).unwrap_err(),
            ReportError::InvalidProviderMetadata {
                field: "provider_id",
                reason: "invalid_character",
            },
            "{invalid:?}"
        );
    }

    let too_long_model = ProviderMetadata::new("p").with_model("m".repeat(MAX_MODEL_ID_CHARS + 1));
    assert_eq!(
        build_report(&preview, &valid_response, &too_long_model).unwrap_err(),
        ReportError::InvalidProviderMetadata {
            field: "model",
            reason: "too_long",
        }
    );
    let empty_model = ProviderMetadata::new("p").with_model("   ");
    assert_eq!(
        build_report(&preview, &valid_response, &empty_model).unwrap_err(),
        ReportError::InvalidProviderMetadata {
            field: "model",
            reason: "empty",
        }
    );
    let control_model = ProviderMetadata::new("p").with_model("modelo\nmalo");
    assert_eq!(
        build_report(&preview, &valid_response, &control_model).unwrap_err(),
        ReportError::InvalidProviderMetadata {
            field: "model",
            reason: "invalid_character",
        }
    );
    let bidi_model = ProviderMetadata::new("p").with_model("modelo\u{202e}malo");
    assert_eq!(
        build_report(&preview, &valid_response, &bidi_model).unwrap_err(),
        ReportError::InvalidProviderMetadata {
            field: "model",
            reason: "invalid_character",
        }
    );
    let padded_model = ProviderMetadata::new("p").with_model("  modelo  ");
    let report = build_report(&preview, &valid_response, &padded_model).unwrap();
    assert_eq!(report.analysis().provider.model.as_deref(), Some("modelo"));
}

#[test]
fn rejects_existing_file_destination_and_invalid_package_directory() {
    // Destino existente como archivo.
    let temp = TempDir::new("existing-file");
    let package_dir = safe_package(&temp);
    let (_package, preview) = preview_for(&package_dir);
    let report = build_safe(&preview);
    let target = package_dir
        .parent()
        .unwrap()
        .join(format!("trace-report-{SESSION_ID}"));
    fs::write(&target, b"destino previo").expect("crear archivo de destino");
    let package_before = snapshot_tree(&package_dir);
    let error = report
        .write_beside_package(&package_dir)
        .expect_err("un archivo existente debe rechazarse");
    assert_eq!(error, ReportError::DestinationAlreadyExists);
    assert_eq!(fs::read(&target).unwrap(), b"destino previo");
    assert_eq!(snapshot_tree(&package_dir), package_before);
    assert_no_staging_left(package_dir.parent().unwrap());

    // Directorio de paquete inexistente o sin manifiesto.
    let missing = temp.path().join("no-existe");
    assert_eq!(
        report.write_beside_package(&missing).unwrap_err(),
        ReportError::InvalidPackageDirectory
    );
    let without_manifest = temp.path().join("sin-manifiesto");
    fs::create_dir_all(&without_manifest).unwrap();
    assert_eq!(
        report.write_beside_package(&without_manifest).unwrap_err(),
        ReportError::InvalidPackageDirectory
    );

    // El paquete original sigue intacto y no hay salida parcial.
    assert_eq!(snapshot_tree(&package_dir), package_before);
    assert!(!target.is_dir());
}

#[test]
fn v03_uia_event_report_keeps_structured_control_and_escapes_untrusted_name() {
    let temp = TempDir::new("v03-uia");
    let control_name = "Botón <script>alert('uia')</script> [x](https://evil.example/uia)";
    let package_dir = export_v03_package(&temp, control_name);
    let package = IncidentPackage::open(&package_dir).expect("abrir paquete v0.3");
    let request = AnalysisRequest::new().with_screenshot("uia-antes");
    let preview = package
        .prepare_model_input(&request)
        .expect("vista previa v0.3");
    let response = json!({
        "summary": "La observación UIA corresponde al clic izquierdo.",
        "findings": [{
            "statement": "El control UIA capturado es un botón marcado.",
            "kind": "observation",
            "evidence_ids": [
                "event:step-000004",
                "event:step-000003",
                "image:uia-antes"
            ]
        }],
        "limitations": []
    });

    let report = build_report(
        &preview,
        &response.to_string(),
        &ProviderMetadata::new("proveedor-uia"),
    )
    .expect("informe UIA");
    let analysis = report.analysis();
    assert_eq!(analysis.context.session_id, "TRACE-SINTETICA-03");
    assert_eq!(analysis.context.contract_version, "0.3");
    assert_eq!(analysis.context.timeline_event_count, 8);
    assert_eq!(analysis.context.available_screenshots, 2);
    assert_eq!(analysis.context.selected_images, 1);
    assert_eq!(analysis.context.available_log_entries, 0);
    assert!(!analysis.context.filtered_logs_present);
    assert!(!analysis.context.tester_annotations_present);

    let evidence = &analysis.findings.observations[0].evidence;
    assert_eq!(evidence.len(), 3);
    match &evidence[0].context {
        EvidenceContext::Event {
            step_id,
            event_index,
            event_id,
            at_ms,
            event,
            untrusted_texts,
            ..
        } => {
            assert_eq!(step_id, "step-000004");
            assert_eq!(*event_index, 3);
            assert_eq!(event_id.as_deref(), Some("evt-004"));
            assert_eq!(*at_ms, 1_200);
            match event {
                ReportEvent::UiaObservation {
                    click_event_id,
                    status,
                    control,
                } => {
                    assert_eq!(click_event_id, "evt-003");
                    assert_eq!(status, "captured");
                    let control = control.as_ref().expect("control UIA");
                    assert_eq!(control.control_type, "Button");
                    assert_eq!(control.name_omitted, None);
                    assert!(control.state.enabled);
                    assert!(!control.state.focused);
                    assert_eq!(control.state.checked, Some(true));
                    assert_eq!((control.rect.x, control.rect.y), (1, 1));
                    assert_eq!((control.rect.width, control.rect.height), (2, 2));
                }
                other => panic!("evento UIA inesperado: {other:?}"),
            }
            assert!(untrusted_texts
                .iter()
                .any(|text| { text.field == "uia.control.name" && text.text == control_name }));
            assert!(untrusted_texts.iter().any(|text| {
                text.field == "uia.control.automation_id" && text.text == "btnGuardar"
            }));
        }
        other => panic!("contexto inesperado: {other:?}"),
    }
    match &evidence[1].context {
        EvidenceContext::Event { step_id, event, .. } => {
            assert_eq!(step_id, "step-000003");
            match event {
                ReportEvent::Click {
                    before_screenshot_id,
                    after_capture,
                    uia_observation_id,
                    ..
                } => {
                    assert_eq!(before_screenshot_id.as_deref(), Some("uia-antes"));
                    assert_eq!(after_capture.screenshot_id.as_deref(), Some("uia-despues"));
                    assert_eq!(uia_observation_id.as_deref(), Some("evt-004"));
                }
                other => panic!("clic inesperado: {other:?}"),
            }
        }
        other => panic!("contexto inesperado: {other:?}"),
    }
    match &evidence[2].context {
        EvidenceContext::Image {
            package_path,
            width,
            height,
            ..
        } => {
            assert_eq!(package_path, "capturas/01-antes.png");
            assert_eq!((*width, *height), (6, 4));
        }
        other => panic!("contexto inesperado: {other:?}"),
    }

    let markdown = report.markdown();
    assert!(!markdown.contains("<script>"));
    assert!(!markdown.contains("https://"));
    assert!(!markdown.contains("]("));
    assert_contains_all(
        markdown,
        &[
            "observación UIA",
            "evt-004",
            "evt-003",
            "estado: `captured`",
            "tipo `Button`",
            "marcado=sí",
            "rectángulo (1, 1, 2×2)",
            "&lt;script&gt;alert\\(\\'uia\\'\\)&lt;\\/script&gt;",
            "capturas/01-antes.png",
        ],
    );
    let parsed: Value = serde_json::from_str(report.json()).expect("JSON UIA");
    assert_no_controls(&parsed);
    assert_eq!(
        parsed["findings"]["observations"][0]["evidence"][0]["context"]["event"]["type"],
        "uia_observation"
    );
    assert_eq!(
        parsed["findings"]["observations"][0]["evidence"][0]["context"]["event"]["control"]
            ["state"]["checked"],
        true
    );
    assert_eq!(
        parsed["findings"]["observations"][0]["evidence"][0]["context"]["event"]["control"]["rect"]
            ["height"],
        2
    );
}

#[cfg(unix)]
#[test]
fn rejects_symlink_destination_without_touching_outside_target() {
    let temp = TempDir::new("symlink-dest");
    let package_dir = safe_package(&temp);
    let (_package, preview) = preview_for(&package_dir);
    let report = build_safe(&preview);
    let target = package_dir
        .parent()
        .unwrap()
        .join(format!("trace-report-{SESSION_ID}"));
    let outside = temp.path().join("fuera-del-destino");
    fs::create_dir_all(&outside).unwrap();
    fs::write(outside.join("centinela.txt"), b"intacto").unwrap();
    std::os::unix::fs::symlink(&outside, &target).expect("crear enlace simbólico de prueba");

    let before_outside = snapshot_tree(&outside);
    let error = report
        .write_beside_package(&package_dir)
        .expect_err("un enlace simbólico en el destino debe rechazarse");
    assert_eq!(error, ReportError::UnsafeDestination);
    assert_eq!(error.code(), "unsafe_destination");
    assert_eq!(snapshot_tree(&outside), before_outside);
    assert!(fs::symlink_metadata(&target)
        .unwrap()
        .file_type()
        .is_symlink());
    assert_no_staging_left(package_dir.parent().unwrap());
}

#[cfg(target_os = "windows")]
#[test]
fn rejects_windows_junction_destination_without_touching_outside_target() {
    use std::process::Command;

    fn make_junction(link: &Path, target: &Path) -> bool {
        Command::new("cmd")
            .args([
                "/C",
                "mklink",
                "/J",
                &link.to_string_lossy(),
                &target.to_string_lossy(),
            ])
            .status()
            .map(|status| status.success())
            .unwrap_or(false)
    }

    fn remove_junction(link: &Path) {
        let _ = Command::new("cmd")
            .args(["/C", "rmdir", &link.to_string_lossy()])
            .status();
    }

    let temp = TempDir::new("junction-dest");
    let package_dir = safe_package(&temp);
    let (_package, preview) = preview_for(&package_dir);
    let report = build_safe(&preview);
    let target = package_dir
        .parent()
        .unwrap()
        .join(format!("trace-report-{SESSION_ID}"));
    let outside = temp.path().join("fuera-del-destino");
    fs::create_dir_all(&outside).unwrap();
    fs::write(outside.join("centinela.txt"), b"intacto").unwrap();
    assert!(
        make_junction(&target, &outside),
        "crear junction de prueba en el destino"
    );

    let before_outside = snapshot_tree(&outside);
    let error = report
        .write_beside_package(&package_dir)
        .expect_err("un punto de reanálisis en el destino debe rechazarse");
    remove_junction(&target);
    assert_eq!(error, ReportError::UnsafeDestination);
    assert_eq!(error.code(), "unsafe_destination");
    assert_eq!(snapshot_tree(&outside), before_outside);
    assert_no_staging_left(package_dir.parent().unwrap());
}
