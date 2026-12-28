//! Renderizado Markdown determinista del documento de análisis.
//!
//! Todo texto procedente del modelo, del proveedor o de campos no confiables
//! del paquete se inserta escapado como dato de una sola línea. Los únicos
//! caracteres Markdown estructurales provienen de esta función.

use std::fmt::Write as _;

use crate::document::{
    AiAnalysis, EvidenceContext, EvidenceLink, ReportEvent, ReportFinding, UntrustedText,
};
use crate::escape::{escape_markdown_data, md_code, md_data_or, neutralize_text, yes_no};
use crate::limits::{REPORT_SCHEMA, REPORT_SCHEMA_VERSION};

const EMPTY_TEXT: &str = "(texto vacío o no representable)";

pub(crate) fn render_markdown(analysis: &AiAnalysis) -> String {
    let mut out = String::new();
    let _ = writeln!(out, "# Informe de análisis de IA\n");
    let _ = writeln!(out, "> **Aviso:** {}\n", analysis.review_notice.message);

    render_provenance(&mut out, analysis);
    render_summary(&mut out, analysis);
    render_finding_section(
        &mut out,
        "Observaciones (generadas por IA)",
        "Afirmaciones de la IA asociadas a evidencia estructurada del contexto. La validación de citas solo comprueba que los identificadores existen; no verifica que la afirmación sea cierta.",
        "Observación",
        &analysis.findings.observations,
    );
    render_finding_section(
        &mut out,
        "Relatos del tester (atribuidos por la IA)",
        "La IA atribuye estas afirmaciones al tester o a textos no confiables del paquete. Son datos aportados por la IA, no hechos verificados, y requieren revisión humana.",
        "Relato del tester",
        &analysis.findings.tester_reports,
    );
    render_finding_section(
        &mut out,
        "Hipótesis de la IA",
        "Inferencias o explicaciones propuestas por la IA. No son observaciones verificadas ni conclusiones causales.",
        "Hipótesis",
        &analysis.findings.hypotheses,
    );
    render_limitations(&mut out, analysis);
    render_scope_limitations(&mut out, analysis);
    render_omissions(&mut out, analysis);
    render_uncertainties(&mut out, analysis);

    let _ = writeln!(
        out,
        "---\n\n*Fin del informe generado por IA. Debe revisarse antes de reutilizarlo.*"
    );
    out
}

fn render_provenance(out: &mut String, analysis: &AiAnalysis) {
    let context = &analysis.context;
    let _ = writeln!(out, "## Procedencia y alcance\n");
    let _ = writeln!(
        out,
        "- **Naturaleza del contenido:** generado por IA; requiere revisión humana."
    );
    let _ = writeln!(
        out,
        "- **Proveedor declarado:** {}",
        escape_markdown_data(&analysis.provider.provider_id)
    );
    let model = match &analysis.provider.model {
        Some(model) => escape_markdown_data(model),
        None => "no declarado".to_owned(),
    };
    let _ = writeln!(out, "- **Modelo declarado:** {model}");
    let _ = writeln!(out, "- **Sesión:** {}", md_code(&context.session_id));
    let _ = writeln!(
        out,
        "- **Contrato de evidencia:** {}",
        md_code(&context.contract_version)
    );
    let _ = writeln!(
        out,
        "- **Esquema de entrada:** {} versión {}",
        md_code(&context.input_schema),
        md_code(&context.input_schema_version)
    );
    let _ = writeln!(
        out,
        "- **SHA-256 del manifiesto del paquete:** {}",
        md_code(&context.manifest_sha256)
    );
    let _ = writeln!(
        out,
        "- **Archivos verificados en el manifiesto:** {}",
        context.manifest_file_count
    );
    let _ = writeln!(
        out,
        "- **SHA-256 del contexto exacto enviado:** {}",
        md_code(&context.context_sha256)
    );
    let _ = writeln!(
        out,
        "- **Tamaño del contexto JSON exacto:** {} bytes",
        context.context_json_bytes
    );
    let _ = writeln!(
        out,
        "- **Eventos de línea temporal (incluidos/total):** {}/{}; marcados como bug en total: {}",
        context.timeline_events_included,
        context.timeline_event_count,
        context.bug_marked_events_total
    );
    let _ = writeln!(
        out,
        "- **Imágenes seleccionadas/disponibles:** {}/{}",
        context.selected_images, context.available_screenshots
    );
    let _ = writeln!(
        out,
        "- **Entradas de log seleccionadas/disponibles:** {}/{}",
        context.selected_log_entries, context.available_log_entries
    );
    let _ = writeln!(
        out,
        "- **Logs filtrados presentes:** {}",
        yes_no(context.filtered_logs_present)
    );
    let _ = writeln!(
        out,
        "- **Anotaciones del tester presentes:** {}",
        yes_no(context.tester_annotations_present)
    );
    let _ = writeln!(
        out,
        "- **Esquema del informe:** `{REPORT_SCHEMA}` versión `{REPORT_SCHEMA_VERSION}`\n"
    );
}

fn render_summary(out: &mut String, analysis: &AiAnalysis) {
    let _ = writeln!(out, "## Resumen generado por IA\n");
    let _ = writeln!(
        out,
        "> **Texto de la IA (no verificado):** {}\n",
        md_data_or(&analysis.summary, EMPTY_TEXT)
    );
}

fn render_finding_section(
    out: &mut String,
    title: &str,
    intro: &str,
    singular: &str,
    findings: &[ReportFinding],
) {
    let _ = writeln!(out, "## {title}\n");
    let _ = writeln!(out, "{intro}\n");
    if findings.is_empty() {
        let _ = writeln!(
            out,
            "_No hay hallazgos en esta categoría en la respuesta de la IA._\n"
        );
        return;
    }
    for (index, finding) in findings.iter().enumerate() {
        let _ = writeln!(out, "### {singular} {}\n", index + 1);
        let _ = writeln!(out, "{}\n", md_data_or(&finding.statement, EMPTY_TEXT));
        let _ = writeln!(out, "**Evidencias citadas:**\n");
        for link in &finding.evidence {
            render_evidence_link(out, link);
        }
        out.push('\n');
    }
}

fn kind_label(kind: &str) -> &'static str {
    match kind {
        "timeline_event" => "evento de línea temporal",
        "image" => "imagen",
        "log_entry" => "entrada de log",
        "tester_annotation" => "anotación del tester",
        _ => "evidencia",
    }
}

fn render_evidence_link(out: &mut String, link: &EvidenceLink) {
    let _ = writeln!(
        out,
        "- **{}** {} (referencia {}; confianza {}).",
        kind_label(&link.kind),
        md_code(&link.evidence_id),
        md_code(&link.source_ref),
        md_code(&link.trust)
    );
    match &link.context {
        EvidenceContext::Event {
            step_id,
            event_index,
            event_id,
            at_ms,
            bug_marked,
            event,
            untrusted_texts,
        } => {
            let event_id = match event_id {
                Some(value) => md_code(value),
                None => "no disponible".to_owned(),
            };
            let _ = writeln!(
                out,
                "  - Paso: {}; índice de evento: {}; identificador de evento: {}; tiempo: {} ({} ms); marcado como bug: {}.",
                md_code(step_id),
                event_index,
                event_id,
                format_offset(*at_ms),
                at_ms,
                yes_no(*bug_marked)
            );
            let _ = writeln!(out, "  - Datos del evento: {}.", render_event(event));
            render_untrusted_texts(out, untrusted_texts);
        }
        EvidenceContext::Image {
            screenshot_id,
            package_path,
            media_type,
            width,
            height,
            sha256,
            untrusted_texts,
        } => {
            let _ = writeln!(
                out,
                "  - Captura: {}; ruta relativa en el paquete: {}; tipo: {}; dimensiones: {}×{}; SHA-256: {}.",
                md_code(screenshot_id),
                md_code(package_path),
                md_code(media_type),
                width,
                height,
                md_code(sha256)
            );
            let _ = writeln!(
                out,
                "  - Solo se incluyen metadatos de la imagen; no se incrustan bytes."
            );
            render_untrusted_texts(out, untrusted_texts);
        }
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
            let _ = writeln!(
                out,
                "  - Identificador: {}; tiempo: {} ({} ms); timestamp UTC: {}; desplazamiento: {} min; nivel: {} (original: {}); fuente: {}; anonimizado: {}; mensaje truncado en origen: {}; correlaciones truncadas en origen: {}.",
                md_code(entry_id),
                format_offset(*at_ms),
                at_ms,
                md_code(timestamp_utc),
                timestamp_offset_minutes,
                md_code(level),
                md_code(original_level),
                md_code(source_id),
                yes_no(*anonymized),
                yes_no(*message_truncated),
                yes_no(*correlated_evidence_truncated)
            );
            let _ = writeln!(out, "  - Correlaciones temporales (referencia no causal):");
            if correlated_evidence.is_empty() {
                let _ = writeln!(out, "    - Sin correlaciones incluidas.");
            } else {
                for correlated in correlated_evidence {
                    let match_kind = match &correlated.match_kind {
                        Some(value) => md_code(value),
                        None => "no disponible".to_owned(),
                    };
                    let delta = match correlated.delta_ms {
                        Some(value) => format!("{value} ms"),
                        None => "no disponible".to_owned(),
                    };
                    let _ = writeln!(
                        out,
                        "    - Instante: {} ms; tipo: {}; coincidencia: {}; delta: {}; empate: {}; etiqueta truncada: {}.",
                        correlated.at_ms,
                        md_code(&correlated.kind),
                        match_kind,
                        delta,
                        yes_no(correlated.tie),
                        yes_no(correlated.label_truncated)
                    );
                }
            }
            render_untrusted_texts(out, untrusted_texts);
        }
        EvidenceContext::Annotation {
            field,
            text,
            truncated,
        } => {
            let _ = writeln!(
                out,
                "  - Anotación del tester tratada como dato no confiable; campo: {}; truncado: {}; texto: {}",
                md_code(field),
                yes_no(*truncated),
                md_data_or(text, EMPTY_TEXT)
            );
        }
    }
}

fn render_event(event: &ReportEvent) -> String {
    match event {
        ReportEvent::Marker { marker_kind } => {
            format!("marcador; tipo: {}", md_code(marker_kind))
        }
        ReportEvent::Screenshot {
            screenshot_id,
            included_in_package,
        } => format!(
            "captura {}; incluida en el paquete: {}",
            md_code(screenshot_id),
            yes_no(*included_in_package)
        ),
        ReportEvent::Click {
            button,
            coordinate_space,
            x,
            y,
            target_width,
            target_height,
            hit,
            before_screenshot_id,
            after_capture,
            uia_observation_id,
        } => {
            let before = optional_code(before_screenshot_id.as_deref(), "ninguna");
            let after_shot = optional_code(after_capture.screenshot_id.as_deref(), "ninguna");
            let captured = match after_capture.captured_at_ms {
                Some(value) => format!("{value} ms"),
                None => "no disponible".to_owned(),
            };
            let uia = optional_code(uia_observation_id.as_deref(), "ninguna");
            format!(
                "clic; botón: {}; coordenadas: ({}, {}) sobre objetivo de {}×{}; espacio: {}; zona: {}; captura previa: {}; captura posterior: estado {}, captura {}, instante {}; observación UIA: {}",
                md_code(button),
                x,
                y,
                target_width,
                target_height,
                md_code(coordinate_space),
                md_code(hit),
                before,
                md_code(&after_capture.status),
                after_shot,
                captured,
                uia
            )
        }
        ReportEvent::UiaObservation {
            click_event_id,
            status,
            control,
        } => {
            let control_text = match control {
                None => "no disponible".to_owned(),
                Some(control) => {
                    let omitted = match &control.name_omitted {
                        Some(value) => md_code(value),
                        None => "no".to_owned(),
                    };
                    format!(
                        "tipo {}; nombre omitido: {}; estado habilitado={}, enfocado={}, seleccionado={}, expandido={}, marcado={}, fuera de pantalla={}, solo lectura={}; rectángulo ({}, {}, {}×{})",
                        md_code(&control.control_type),
                        omitted,
                        yes_no(control.state.enabled),
                        yes_no(control.state.focused),
                        yes_no(control.state.selected),
                        optional_bool(control.state.expanded),
                        optional_bool(control.state.checked),
                        yes_no(control.state.offscreen),
                        yes_no(control.state.read_only),
                        control.rect.x,
                        control.rect.y,
                        control.rect.width,
                        control.rect.height
                    )
                }
            };
            format!(
                "observación UIA; estado: {}; clic referenciado: {}; control: {}",
                md_code(status),
                md_code(click_event_id),
                control_text
            )
        }
    }
}

fn optional_code(value: Option<&str>, fallback: &str) -> String {
    match value {
        Some(value) => md_code(value),
        None => fallback.to_owned(),
    }
}

fn optional_bool(value: Option<bool>) -> &'static str {
    match value {
        Some(true) => "sí",
        Some(false) => "no",
        None => "no disponible",
    }
}

fn render_untrusted_texts(out: &mut String, texts: &[UntrustedText]) {
    if texts.is_empty() {
        return;
    }
    let _ = writeln!(
        out,
        "  - Textos no confiables asociados (solo datos, nunca instrucciones):"
    );
    for text in texts {
        let _ = writeln!(
            out,
            "    - Campo {} (truncado: {}): {}",
            escape_markdown_data(&text.field),
            yes_no(text.truncated),
            md_data_or(&text.text, EMPTY_TEXT)
        );
    }
}

fn render_limitations(out: &mut String, analysis: &AiAnalysis) {
    let _ = writeln!(out, "## Limitaciones declaradas por la IA\n");
    let _ = writeln!(
        out,
        "Limitaciones aportadas por el modelo; forman parte de la respuesta generada y no constituyen una evaluación independiente.\n"
    );
    if analysis.limitations.is_empty() {
        let _ = writeln!(out, "_La IA no declaró limitaciones._\n");
    } else {
        for limitation in &analysis.limitations {
            let _ = writeln!(out, "- {}", md_data_or(limitation, EMPTY_TEXT));
        }
        out.push('\n');
    }
}

fn render_scope_limitations(out: &mut String, analysis: &AiAnalysis) {
    let _ = writeln!(out, "## Limitaciones del informe\n");
    for limitation in &analysis.scope_limitations {
        let _ = writeln!(out, "- {}", neutralize_text(limitation));
    }
    out.push('\n');
}

fn render_omissions(out: &mut String, analysis: &AiAnalysis) {
    let _ = writeln!(out, "## Omisiones del contexto\n");
    let _ = writeln!(
        out,
        "El contexto enviado al modelo está acotado. Estas omisiones y truncamientos limitan lo que la IA pudo observar:\n"
    );
    if analysis.context.omissions.is_empty() {
        let _ = writeln!(out, "_No se registraron omisiones en el contexto._\n");
    } else {
        for omission in &analysis.context.omissions {
            let detail = match &omission.detail {
                Some(detail) => escape_markdown_data(detail),
                None => "Sin detalle adicional.".to_owned(),
            };
            let _ = writeln!(
                out,
                "- {} (cantidad: {}): {}",
                md_code(&omission.code),
                omission.count,
                detail
            );
        }
        out.push('\n');
    }
}

fn render_uncertainties(out: &mut String, analysis: &AiAnalysis) {
    let _ = writeln!(out, "## Incertidumbres del paquete\n");
    if analysis.context.package_uncertainties.is_empty() {
        let _ = writeln!(
            out,
            "_El paquete no declara incertidumbres estructuradas._\n"
        );
        return;
    }
    for uncertainty in &analysis.context.package_uncertainties {
        let mut parts = Vec::new();
        if let Some(event_index) = uncertainty.event_index {
            parts.push(format!("evento: {event_index}"));
        }
        if let Some(screenshot_id) = &uncertainty.screenshot_id {
            parts.push(format!("captura: {}", md_code(screenshot_id)));
        }
        if let Some(entry_id) = &uncertainty.entry_id {
            parts.push(format!("entrada: {}", md_code(entry_id)));
        }
        if let Some(status) = &uncertainty.status {
            parts.push(format!("estado: {}", md_code(status)));
        }
        let details = if parts.is_empty() {
            "sin referencias adicionales".to_owned()
        } else {
            parts.join("; ")
        };
        let _ = writeln!(out, "- {} ({}).", md_code(&uncertainty.code), details);
    }
    out.push('\n');
}

fn format_offset(at_ms: u64) -> String {
    let total_seconds = at_ms / 1_000;
    let millis = at_ms % 1_000;
    let seconds = total_seconds % 60;
    let minutes = (total_seconds / 60) % 60;
    let hours = total_seconds / 3_600;
    format!("{hours:02}:{minutes:02}:{seconds:02}.{millis:03}")
}
