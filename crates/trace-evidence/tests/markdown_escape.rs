mod common;

use common::{action, id, marker, minimal_session, policy, screenshot, screenshot_event, uia_node};
use trace_evidence::{
    EventKind, ExpectedObserved, LogEvent, LogLevel, MarkerKind, Sha256Digest, TimelineEvent,
    UiaEvent, UiaState, Verdict,
};

fn assert_no_unescaped_lt(markdown: &str) {
    let bytes = markdown.as_bytes();
    for (index, byte) in bytes.iter().enumerate() {
        if *byte == b'<' {
            assert!(
                index > 0 && bytes[index - 1] == b'\\',
                "se encontró '<' sin escapar en Markdown"
            );
        }
    }
}

#[test]
fn inline_summary_application_and_environment_escape_markdown_and_html() {
    let mut session = minimal_session();
    session.title =
        "# Título *negrita* _cursiva_ `code` <script>alert(1)</script> [enlace](x) - guion. ¡Fin!"
            .to_owned();
    session.application.name = "App *sintética*".to_owned();
    session.application.version = Some("v<1>_beta".to_owned());
    session.application.executable = Some("app.exe".to_owned());
    session.environment.os_version = "Windows *11* _Pro_".to_owned();
    session.environment.os_build = Some("build-`x`".to_owned());
    session.environment.locale = Some("es<ES>".to_owned());
    session.environment.display_scale_percent = Some(125);
    session.events = vec![
        marker(0, MarkerKind::Start, "Paso *1* _x_ [a] <b> `c` # ! . -"),
        action(
            10,
            trace_evidence::ActionKind::Click,
            "Clic > *ahora* <img src=x onerror=alert(1)>",
        ),
    ];

    let markdown = session.to_markdown().unwrap();
    assert!(markdown.contains(
        "**Título:** \\# Título \\*negrita\\* \\_cursiva\\_ \\`code\\` \\<script\\>alert(1)\\</script\\> \\[enlace\\](x) \\- guion\\. ¡Fin\\!"
    ));
    assert!(markdown
        .contains("- **Aplicación:** App \\*sintética\\* v\\<1\\>\\_beta · ejecutable `app.exe`"));
    assert!(markdown.contains(
        "- **Entorno Windows:** Windows \\*11\\* \\_Pro\\_ · build «build\\-\\`x\\`» · locale «es\\<ES\\>» · escala `125 %`"
    ));
    assert!(markdown.contains("Paso \\*1\\* \\_x\\_ \\[a\\] \\<b\\> \\`c\\` \\# \\! \\. \\-"));
    assert!(markdown.contains("Clic \\> \\*ahora\\* \\<img src=x onerror=alert(1)\\>"));
    assert_no_unescaped_lt(&markdown);
    assert!(!markdown.contains("<script>"));
    assert!(!markdown.contains("**negrita**"));
}

#[test]
fn multiline_blocks_and_logs_expand_fences_beyond_backtick_runs() {
    let expected = "inicio\n```valla triple```\nfin de esperado";
    let observed = "observado con `valla simple` y\n```\nbloque\n```\nfinal";
    let notes = "nota con ````` cinco backticks\ny cierre";
    let log_double = "log con `````` seis backticks";
    let log_plain = "log sin backticks\nsegunda línea\n";

    let mut session = minimal_session();
    session.outcome = Some(ExpectedObserved {
        verdict: Verdict::Fail,
        expected: expected.to_owned(),
        observed: observed.to_owned(),
        notes: Some(notes.to_owned()),
    });
    session.events = vec![
        TimelineEvent {
            at_ms: 0,
            event: EventKind::Log(
                LogEvent::filtered(LogLevel::Info, id("app.log"), log_plain).unwrap(),
            ),
        },
        TimelineEvent {
            at_ms: 10,
            event: EventKind::Log(
                LogEvent::filtered(LogLevel::Warning, id("app.log"), log_double).unwrap(),
            ),
        },
    ];

    let markdown = session.to_markdown().unwrap();
    let fence3 = "`".repeat(3);
    let fence4 = "`".repeat(4);
    let fence6 = "`".repeat(6);
    let fence7 = "`".repeat(7);
    assert!(markdown.contains(&format!("{fence4}text\n{expected}\n{fence4}\n")));
    assert!(markdown.contains(&format!("{fence4}text\n{observed}\n{fence4}\n")));
    assert!(markdown.contains(&format!("{fence6}text\n{notes}\n{fence6}\n")));
    assert!(markdown.contains(&format!("{fence3}text\n{log_plain}{fence3}\n")));
    assert!(markdown.contains(&format!("{fence7}text\n{log_double}\n{fence7}\n")));
}

#[test]
fn screenshot_links_preserve_relative_paths_and_escape_alt_text() {
    let digest = Sha256Digest::new("0123456789abcdef".repeat(4)).unwrap();
    let mut first = screenshot("shot-001", "screenshots/01-nota.png");
    first.caption = Some("Nota *con* [corchetes] <tag> `code`!".to_owned());
    first.width = Some(1920);
    first.height = Some(1080);
    first.sha256 = Some(digest.clone());
    let second = screenshot("shot-002", "evidencia/win11/paso-03.png");
    let mut orphan = screenshot("shot-huerfana", "screenshots/sin-evento.png");
    orphan.caption = Some("Captura sin evento".to_owned());

    let mut session = minimal_session();
    session.screenshots = vec![first, second, orphan];
    session.events = vec![
        screenshot_event(0, "shot-001"),
        screenshot_event(500, "shot-002"),
        marker(600, MarkerKind::End, "Fin"),
    ];

    let markdown = session.to_markdown().unwrap();
    assert!(markdown.contains(
        "![Nota \\*con\\* \\[corchetes\\] \\<tag\\> \\`code\\`\\!](screenshots/01-nota.png)"
    ));
    assert!(markdown.contains("![Captura shot-002](evidencia/win11/paso-03.png)"));
    assert!(markdown.contains(&format!(
        "- `shot-001` — `screenshots/01-nota.png` — 1920×1080 px — SHA-256 `{}` — Nota \\*con\\* \\[corchetes\\] \\<tag\\> \\`code\\`\\!",
        digest.as_str()
    )));
    assert!(markdown.contains("- `shot-002` — `evidencia/win11/paso-03.png`\n"));
    assert!(
        markdown.contains("- `shot-huerfana` — `screenshots/sin-evento.png` — Captura sin evento")
    );
    assert_eq!(markdown.matches("screenshots/01-nota.png").count(), 2);
    assert_eq!(markdown.matches("evidencia/win11/paso-03.png").count(), 2);
    assert_eq!(markdown.matches("screenshots/sin-evento.png").count(), 1);
}

#[test]
fn uia_tree_is_indented_focus_is_marked_and_values_are_escaped() {
    let focused_state = UiaState {
        enabled: true,
        focused: true,
        selected: true,
        expanded: Some(true),
        checked: Some(false),
        offscreen: true,
        read_only: true,
    };
    let disabled_state = UiaState {
        enabled: false,
        ..UiaState::default()
    };
    let mut n1 = uia_node(
        "n1",
        None,
        "Window",
        Some("Raíz *principal*"),
        Some((10, 20, 300, 200)),
        UiaState {
            enabled: true,
            ..UiaState::default()
        },
        &[],
    );
    n1.class_name = Some("Clase_<x>".to_owned());
    let mut n2 = uia_node(
        "n2",
        Some("n1"),
        "Button",
        Some("Botón [Aceptar]"),
        Some((-5, -10, 100, 40)),
        focused_state,
        &["Invoke", "Patrón_*<x>*"],
    );
    n2.automation_id = Some("Aceptar_1".to_owned());
    n2.class_name = Some("Clase`X`".to_owned());
    let n3 = uia_node(
        "n3",
        Some("n2"),
        "Text",
        None,
        None,
        UiaState {
            expanded: Some(false),
            checked: Some(true),
            ..disabled_state
        },
        &[],
    );
    let n4 = uia_node(
        "n4",
        Some("n1"),
        "Text",
        Some("Final sin foco"),
        None,
        UiaState {
            enabled: true,
            ..UiaState::default()
        },
        &[],
    );

    let mut session = minimal_session();
    session.events = vec![TimelineEvent {
        at_ms: 1_234,
        event: EventKind::Uia(UiaEvent {
            window_title: Some("Ventana *<title>*".to_owned()),
            focused_node_id: Some(id("n2")),
            nodes: vec![n1, n2, n3, n4],
        }),
    }];

    let markdown = session.to_markdown().unwrap();
    assert!(markdown.contains("### `00:00:01.234` · Instantánea UIA · 4 nodos"));
    assert!(markdown.contains("Ventana: «Ventana \\*\\<title\\>\\*» · Foco: `n2`"));
    assert!(markdown.contains(
        "- `n1` · «Window» · nombre «Raíz \\*principal\\*» · clase «Clase\\_\\<x\\>» · bounds `10,20 300×200` · estados `enabled`"
    ));
    assert!(markdown.contains(
        "  - `n2` · «Button» · nombre «Botón \\[Aceptar\\]» · automation_id «Aceptar\\_1» · clase «Clase\\`X\\`» · bounds `-5,-10 100×40` · estados `enabled, focused, selected, expanded, unchecked, offscreen, read_only` · patrones «Invoke», «Patrón\\_\\*\\<x\\>\\*» · **foco**"
    ));
    assert!(markdown.contains("    - `n3` · «Text» · estados `disabled, collapsed, checked`"));
    assert!(markdown.contains("  - `n4` · «Text» · nombre «Final sin foco» · estados `enabled`"));
    assert_eq!(markdown.matches("**foco**").count(), 1);
    let p1 = markdown.find("`n1` · «Window»").unwrap();
    let p2 = markdown.find("`n2` · «Button»").unwrap();
    let p3 = markdown.find("`n3` · «Text»").unwrap();
    let p4 = markdown.find("`n4` · «Text»").unwrap();
    assert!(p1 < p2 && p2 < p3 && p3 < p4);
}

#[test]
fn absent_outcome_and_empty_screenshots_have_explicit_placeholders() {
    let session = minimal_session();
    let markdown = session.to_markdown().unwrap();

    assert!(markdown.starts_with("# TRACE · Sesión QA `qa-min-0001`\n"));
    assert!(markdown.contains("- **Contrato:** `0.1`"));
    assert!(markdown.contains("- **Capturada (UTC):** `2026-12-24T09:00:00Z`"));
    assert!(markdown.contains("- **Veredicto:** no registrado"));
    assert!(markdown.contains(
        "## Resultado esperado y observado\n\nNo se registró una evaluación esperada/observada.\n"
    ));
    assert!(markdown.contains("## Referencias PNG\n\nSin capturas referenciadas.\n"));
    assert!(markdown.contains("## Línea temporal"));
    assert!(markdown.contains("### `00:00:00.000` · Marcador · inicio\n\nInicio sintético\n"));
    assert!(markdown.ends_with('\n'));
}

#[test]
fn verdict_labels_and_notes_are_rendered_deterministically() {
    let cases = [
        (Verdict::Pass, "APROBADO", "pass"),
        (Verdict::Fail, "FALLO", "fail"),
        (Verdict::Blocked, "BLOQUEADO", "blocked"),
        (Verdict::Inconclusive, "INDETERMINADO", "inconclusive"),
    ];
    for (verdict, spanish, token) in cases {
        let mut session = minimal_session();
        session.outcome = Some(ExpectedObserved {
            verdict,
            expected: "esperado".to_owned(),
            observed: "observado".to_owned(),
            notes: Some("nota".to_owned()),
        });
        let markdown = session.to_markdown().unwrap();
        assert!(markdown.contains(&format!("- **Veredicto:** **{spanish}** (`{token}`)")));
        assert!(markdown.contains("**Esperado**\n\n```text\nesperado\n```\n"));
        assert!(markdown.contains("**Observado**\n\n```text\nobservado\n```\n"));
        assert!(markdown.contains("**Notas**\n\n```text\nnota\n```\n"));
    }

    let mut without_notes = minimal_session();
    without_notes.outcome = Some(ExpectedObserved {
        verdict: Verdict::Pass,
        expected: "e".to_owned(),
        observed: "o".to_owned(),
        notes: None,
    });
    assert!(!without_notes.to_markdown().unwrap().contains("**Notas**"));
}

#[test]
fn timeline_offsets_render_as_hours_minutes_seconds_and_milliseconds() {
    let offsets = [0, 1_234, 61_005, 3_723_004, 86_399_999];
    let labels = [
        "00:00:00.000",
        "00:00:01.234",
        "00:01:01.005",
        "01:02:03.004",
        "23:59:59.999",
    ];
    let mut session = minimal_session();
    session.events = offsets
        .iter()
        .enumerate()
        .map(|(index, at_ms)| marker(*at_ms, MarkerKind::Step, &format!("Paso {index}")))
        .collect();
    let markdown = session.to_markdown().unwrap();
    for label in labels {
        assert!(
            markdown.contains(&format!("### `{label}` · Marcador · paso")),
            "falta offset {label}"
        );
    }
}

#[test]
fn links_and_html_in_action_or_marker_text_remain_escaped_single_lines() {
    let mut session = minimal_session();
    session.capture_policy = policy(LogLevel::Debug, 100);
    session.events = vec![
        marker(
            0,
            MarkerKind::Step,
            "[clic](javascript:alert(1)) <img src=x onerror=alert(1)>",
        ),
        action(
            1,
            trace_evidence::ActionKind::Click,
            "**no negrita** _no cursiva_ ~~no tachado~~ <b>no html</b>",
        ),
    ];
    let markdown = session.to_markdown().unwrap();
    assert!(markdown.contains("\\[clic\\](javascript:alert(1)) \\<img src=x onerror=alert(1)\\>"));
    assert!(markdown.contains(
        "\\*\\*no negrita\\*\\* \\_no cursiva\\_ \\~\\~no tachado\\~\\~ \\<b\\>no html\\</b\\>"
    ));
    assert!(!markdown.contains("[clic](javascript:"));
    assert!(markdown.contains("\\[clic\\](javascript:"));
    assert_no_unescaped_lt(&markdown);
}
