use std::collections::HashMap;
use std::fmt::Write as _;

use crate::error::ContractError;
use crate::model::{EventKind, MarkerKind, TraceSession, UiaNode, UiaState, Verdict};
use crate::types::{ContractVersion, Identifier};

/// Valida la sesión y la exporta como Markdown determinista con salto de
/// línea final.
///
/// Todo texto libre se escapa para Markdown y los bloques multilínea se
/// cierran con una valla de backticks más larga que cualquier racha presente
/// en el contenido. Las imágenes se referencian con la misma ruta relativa
/// validada del modelo; el llamador debe ubicar el Markdown en la raíz del
/// bundle para que esas rutas resuelvan.
pub fn export_markdown(session: &TraceSession) -> Result<String, ContractError> {
    session.validate()?;
    Ok(render(session))
}

fn render(session: &TraceSession) -> String {
    let mut out = String::new();
    let _ = writeln!(out, "# TRACE · Sesión QA `{}`", session.session_id);
    out.push('\n');

    let _ = writeln!(out, "## Resumen");
    out.push('\n');
    let _ = writeln!(out, "**Título:** {}", escape_inline(&session.title));
    out.push('\n');
    let _ = writeln!(out, "- **Contrato:** `{}`", ContractVersion::AS_STR);
    let _ = writeln!(out, "- **Capturada (UTC):** `{}`", session.captured_at);
    let _ = writeln!(out, "- **Aplicación:** {}", application_line(session));
    let _ = writeln!(out, "- **Entorno Windows:** {}", environment_line(session));
    let _ = writeln!(out, "- **Política de captura:** {}", policy_line(session));
    let verdict_line = match &session.outcome {
        Some(outcome) => format!(
            "**{}** (`{}`)",
            verdict_label_es(outcome.verdict),
            outcome.verdict.as_str()
        ),
        None => "no registrado".to_owned(),
    };
    let _ = writeln!(out, "- **Veredicto:** {verdict_line}");
    out.push('\n');

    render_outcome(&mut out, session);
    render_screenshots(&mut out, session);

    let screenshots: HashMap<&str, &crate::model::Screenshot> = session
        .screenshots
        .iter()
        .map(|screenshot| (screenshot.id.as_str(), screenshot))
        .collect();
    let _ = writeln!(out, "## Línea temporal");
    out.push('\n');
    for timeline_event in &session.events {
        let time = format_offset(timeline_event.at_ms);
        match &timeline_event.event {
            EventKind::Marker(marker) => {
                let _ = writeln!(
                    out,
                    "### `{time}` · Marcador · {}",
                    marker_kind_label_es(marker.kind)
                );
                out.push('\n');
                let _ = writeln!(out, "{}", escape_inline(&marker.label));
                out.push('\n');
            }
            EventKind::Action(action) => {
                let _ = writeln!(out, "### `{time}` · Acción · `{}`", action.kind.as_str());
                out.push('\n');
                let _ = writeln!(out, "{}", escape_inline(&action.summary));
                out.push('\n');
            }
            EventKind::Screenshot(event) => {
                let _ = writeln!(out, "### `{time}` · Captura `{}`", event.screenshot_id);
                out.push('\n');
                if let Some(screenshot) = screenshots.get(event.screenshot_id.as_str()) {
                    let alt = match &screenshot.caption {
                        Some(caption) => escape_inline(caption),
                        None => format!("Captura {}", screenshot.id),
                    };
                    let _ = writeln!(out, "![{alt}]({})", screenshot.path.as_str());
                } else {
                    let _ = writeln!(out, "Captura referenciada no disponible.");
                }
                out.push('\n');
            }
            EventKind::Uia(uia) => {
                let count = uia.nodes.len();
                let noun = if count == 1 { "nodo" } else { "nodos" };
                let _ = writeln!(out, "### `{time}` · Instantánea UIA · {count} {noun}");
                out.push('\n');
                let mut meta: Vec<String> = Vec::new();
                if let Some(title) = &uia.window_title {
                    meta.push(format!("Ventana: «{}»", escape_inline(title)));
                }
                if let Some(focused) = &uia.focused_node_id {
                    meta.push(format!("Foco: `{focused}`"));
                }
                if !meta.is_empty() {
                    let _ = writeln!(out, "{}", meta.join(" · "));
                    out.push('\n');
                }
                render_uia_nodes(&mut out, &uia.nodes, uia.focused_node_id.as_ref());
                out.push('\n');
            }
            EventKind::Log(log) => {
                let _ = writeln!(
                    out,
                    "### `{time}` · Log · `{}` · `{}`",
                    log.level.as_str(),
                    log.source
                );
                out.push('\n');
                push_fenced(&mut out, &log.message);
                out.push('\n');
            }
        }
    }
    out
}

fn render_outcome(out: &mut String, session: &TraceSession) {
    let _ = writeln!(out, "## Resultado esperado y observado");
    out.push('\n');
    let Some(outcome) = &session.outcome else {
        let _ = writeln!(out, "No se registró una evaluación esperada/observada.");
        out.push('\n');
        return;
    };

    let _ = writeln!(out, "**Esperado**");
    out.push('\n');
    push_fenced(out, &outcome.expected);
    out.push('\n');
    let _ = writeln!(out, "**Observado**");
    out.push('\n');
    push_fenced(out, &outcome.observed);
    out.push('\n');
    if let Some(notes) = &outcome.notes {
        let _ = writeln!(out, "**Notas**");
        out.push('\n');
        push_fenced(out, notes);
        out.push('\n');
    }
}

fn render_screenshots(out: &mut String, session: &TraceSession) {
    let _ = writeln!(out, "## Referencias PNG");
    out.push('\n');
    if session.screenshots.is_empty() {
        let _ = writeln!(out, "Sin capturas referenciadas.");
        out.push('\n');
        return;
    }
    for screenshot in &session.screenshots {
        let mut line = format!(
            "- `{}` — `{}`",
            screenshot.id.as_str(),
            screenshot.path.as_str()
        );
        if let (Some(width), Some(height)) = (screenshot.width, screenshot.height) {
            let _ = write!(line, " — {width}×{height} px");
        }
        if let Some(digest) = &screenshot.sha256 {
            let _ = write!(line, " — SHA-256 `{}`", digest.as_str());
        }
        if let Some(caption) = &screenshot.caption {
            let _ = write!(line, " — {}", escape_inline(caption));
        }
        let _ = writeln!(out, "{line}");
    }
    out.push('\n');
}

fn render_uia_nodes(out: &mut String, nodes: &[UiaNode], focused: Option<&Identifier>) {
    let mut children: HashMap<&str, Vec<usize>> = HashMap::new();
    let mut roots: Vec<usize> = Vec::new();
    for (index, node) in nodes.iter().enumerate() {
        match &node.parent_id {
            Some(parent_id) => {
                children.entry(parent_id.as_str()).or_default().push(index);
            }
            None => roots.push(index),
        }
    }
    for root in roots {
        render_uia_node(out, nodes, &children, focused, root, 0);
    }
}

fn render_uia_node(
    out: &mut String,
    nodes: &[UiaNode],
    children: &HashMap<&str, Vec<usize>>,
    focused: Option<&Identifier>,
    index: usize,
    depth: usize,
) {
    let node = &nodes[index];
    let indent = "  ".repeat(depth);
    let mut parts: Vec<String> = Vec::new();
    parts.push(format!("`{}`", node.id.as_str()));
    parts.push(format!("«{}»", escape_inline(&node.control_type)));
    if let Some(name) = &node.name {
        parts.push(format!("nombre «{}»", escape_inline(name)));
    }
    if let Some(automation_id) = &node.automation_id {
        parts.push(format!("automation_id «{}»", escape_inline(automation_id)));
    }
    if let Some(class_name) = &node.class_name {
        parts.push(format!("clase «{}»", escape_inline(class_name)));
    }
    if let Some(bounds) = &node.bounds {
        parts.push(format!(
            "bounds `{},{} {}×{}`",
            bounds.left, bounds.top, bounds.width, bounds.height
        ));
    }
    parts.push(format!("estados `{}`", format_uia_states(node.state)));
    if !node.patterns.is_empty() {
        let patterns: Vec<String> = node
            .patterns
            .iter()
            .map(|pattern| format!("«{}»", escape_inline(pattern)))
            .collect();
        parts.push(format!("patrones {}", patterns.join(", ")));
    }
    if focused.is_some_and(|focused_id| focused_id == &node.id) {
        parts.push("**foco**".to_owned());
    }
    let _ = writeln!(out, "{indent}- {}", parts.join(" · "));
    if let Some(child_indices) = children.get(node.id.as_str()) {
        for &child_index in child_indices {
            render_uia_node(out, nodes, children, focused, child_index, depth + 1);
        }
    }
}

fn application_line(session: &TraceSession) -> String {
    let application = &session.application;
    let mut line = escape_inline(&application.name);
    if let Some(version) = &application.version {
        let _ = write!(line, " {}", escape_inline(version));
    }
    if let Some(executable) = &application.executable {
        // La validación restrictiva del ejecutable garantiza que solo contiene
        // `[A-Za-z0-9._-]`, por lo que es seguro dentro de un code span.
        let _ = write!(line, " · ejecutable `{executable}`");
    }
    line
}

fn environment_line(session: &TraceSession) -> String {
    let environment = &session.environment;
    let mut line = escape_inline(&environment.os_version);
    if let Some(build) = &environment.os_build {
        let _ = write!(line, " · build «{}»", escape_inline(build));
    }
    if let Some(locale) = &environment.locale {
        let _ = write!(line, " · locale «{}»", escape_inline(locale));
    }
    if let Some(scale) = environment.display_scale_percent {
        let _ = write!(line, " · escala `{scale} %`");
    }
    line
}

fn policy_line(session: &TraceSession) -> String {
    let policy = &session.capture_policy;
    format!(
        "nivel mínimo de log `{}` · máximo UIA `{}` nodos · secretos redactados: sí",
        policy.minimum_log_level.as_str(),
        policy.max_uia_nodes
    )
}

fn format_uia_states(state: UiaState) -> String {
    let mut states: Vec<&str> = Vec::new();
    states.push(if state.enabled { "enabled" } else { "disabled" });
    if state.focused {
        states.push("focused");
    }
    if state.selected {
        states.push("selected");
    }
    if let Some(expanded) = state.expanded {
        states.push(if expanded { "expanded" } else { "collapsed" });
    }
    if let Some(checked) = state.checked {
        states.push(if checked { "checked" } else { "unchecked" });
    }
    if state.offscreen {
        states.push("offscreen");
    }
    if state.read_only {
        states.push("read_only");
    }
    states.join(", ")
}

fn format_offset(at_ms: u64) -> String {
    let total_seconds = at_ms / 1_000;
    let millis = at_ms % 1_000;
    let seconds = total_seconds % 60;
    let minutes = (total_seconds / 60) % 60;
    let hours = total_seconds / 3_600;
    format!("{hours:02}:{minutes:02}:{seconds:02}.{millis:03}")
}

fn marker_kind_label_es(kind: MarkerKind) -> &'static str {
    match kind {
        MarkerKind::Start => "inicio",
        MarkerKind::Step => "paso",
        MarkerKind::Checkpoint => "punto de control",
        MarkerKind::Anomaly => "anomalía",
        MarkerKind::End => "fin",
    }
}

fn verdict_label_es(verdict: Verdict) -> &'static str {
    match verdict {
        Verdict::Pass => "APROBADO",
        Verdict::Fail => "FALLO",
        Verdict::Blocked => "BLOQUEADO",
        Verdict::Inconclusive => "INDETERMINADO",
    }
}

fn push_fenced(out: &mut String, text: &str) {
    let mut longest_run = 0usize;
    let mut current_run = 0usize;
    for ch in text.chars() {
        if ch == '`' {
            current_run += 1;
            longest_run = longest_run.max(current_run);
        } else {
            current_run = 0;
        }
    }
    let fence = "`".repeat(longest_run.saturating_add(1).max(3));
    let _ = writeln!(out, "{fence}text");
    out.push_str(text);
    if !text.ends_with('\n') {
        out.push('\n');
    }
    let _ = writeln!(out, "{fence}");
}

fn escape_inline(input: &str) -> String {
    let mut out = String::with_capacity(input.len() + 8);
    for ch in input.chars() {
        match ch {
            '\\' | '`' | '*' | '_' | '{' | '}' | '[' | ']' | '<' | '>' | '#' | '+' | '-' | '.'
            | '!' | '|' | '~' | '&' => {
                out.push('\\');
                out.push(ch);
            }
            '\r' | '\n' | '\t' => out.push(' '),
            c if c.is_control() => {}
            _ => out.push(ch),
        }
    }
    out
}
