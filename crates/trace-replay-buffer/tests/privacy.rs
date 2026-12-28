mod common;

use common::{
    click_after, clock_at, control_button, default_enabled_buffer, enabled_buffer, inactive_buffer,
    target, ts, uia_captured, T0,
};
use trace_evidence::uia::{UiaCaptureStatus, UiaEventKind, UiaNameOmission};
use trace_replay_buffer::{
    EnableOptions, MarkRequest, ReplayConfig, ScreenshotInput, SnapshotEvidence,
};

#[test]
fn free_text_and_target_metadata_are_redacted_and_normalized_at_ingest() {
    let clock = clock_at(0);
    let mut buffer = enabled_buffer(&clock, ReplayConfig::default());

    // Reemplazamos el objetivo habilitado por uno con secretos sintéticos.
    buffer.disable();
    let mut dirty = target();
    dirty.application.name = "App password=secreto-target-1\nSegunda línea".to_owned();
    dirty.application.version = Some("token=secreto-version".to_owned());
    dirty.environment.os_version = "Windows token=secreto-os".to_owned();
    dirty.environment.locale = Some("password=secreto-locale".to_owned());
    buffer
        .enable(EnableOptions::new(dirty, ts(T0)))
        .expect("habilitar con metadatos sucios");

    let sanitized_target = buffer.target().expect("objetivo").clone();
    assert!(!sanitized_target.application.name.contains("secreto"));
    assert!(sanitized_target.application.name.contains("[REDACTADO]"));
    assert!(!sanitized_target.application.name.contains('\n'));
    assert_eq!(
        sanitized_target.application.version.as_deref(),
        Some("token=[REDACTADO]")
    );
    assert_eq!(
        sanitized_target.environment.locale.as_deref(),
        Some("password=[REDACTADO]")
    );

    let png = common::png_bytes(8, 8, 1);
    buffer
        .capture_screenshot(
            ScreenshotInput::new(png).with_caption("Captura token=secreto-caption\tcon tabulador"),
        )
        .expect("captura");
    clock.advance_ms(50);
    let label = "Fallo password=secreto-label\ncon salto";
    buffer
        .mark(MarkRequest::new(label))
        .expect("marcar con etiqueta sensible");
    let snapshot = buffer.export_snapshot().expect("exportar");
    snapshot.validate().expect("evidencia saneada válida");

    assert!(!snapshot.marker.label.contains("secreto"));
    assert!(snapshot.marker.label.contains("[REDACTADO]"));
    assert!(!snapshot.marker.label.contains('\n'));
    assert_eq!(
        snapshot.screenshots[0].caption.as_deref(),
        Some("Captura token=[REDACTADO] con tabulador")
    );
    let session = snapshot.evidence.as_v02().expect("v0.2");
    assert!(!session.title.contains("secreto"));
    assert!(session.title.contains("[REDACTADO]"));
    assert!(!session.application.name.contains("secreto"));
    assert!(!session.environment.os_version.contains("secreto"));

    for output in [
        snapshot.to_json().expect("JSON instantánea"),
        snapshot.evidence_json().expect("JSON evidencia"),
        snapshot.evidence_markdown().expect("Markdown evidencia"),
        format!("{:?}", buffer),
    ] {
        assert!(!output.contains("secreto-target"));
        assert!(!output.contains("secreto-version"));
        assert!(!output.contains("secreto-os"));
        assert!(!output.contains("secreto-locale"));
        assert!(!output.contains("secreto-caption"));
        assert!(!output.contains("secreto-label"));
        assert!(!output.contains("secreto-"));
    }
    let json = snapshot.evidence_json().unwrap();
    assert!(json.contains("[REDACTADO]"));
}

#[test]
fn uia_sanitization_omits_sensitive_names_editable_names_and_sensitive_automation_ids() {
    let clock = clock_at(0);
    let mut buffer = default_enabled_buffer(&clock);

    let mut sensitive_name = control_button();
    sensitive_name.name = Some("password=secreto-uia-name".to_owned());
    sensitive_name.automation_id = Some("token=secreto-uia-id".to_owned());
    let click_one = buffer.record_click(click_after(None)).expect("clic 1");
    buffer
        .record_uia_observation(click_one, uia_captured(sensitive_name))
        .expect("UIA 1 saneada");

    let mut editable = control_button();
    editable.automation_id = Some("txtNombre".to_owned());
    editable.control_type = "Edit".to_owned();
    editable.name = Some("Nombre completo visible".to_owned());
    editable.name_omitted = None;
    let click_two = buffer.record_click(click_after(None)).expect("clic 2");
    buffer
        .record_uia_observation(click_two, uia_captured(editable))
        .expect("UIA 2 saneada");

    let mut email = control_button();
    email.automation_id = Some("btnCorreo".to_owned());
    email.name = Some("persona@ejemplo.test".to_owned());
    let click_three = buffer.record_click(click_after(None)).expect("clic 3");
    buffer
        .record_uia_observation(click_three, uia_captured(email))
        .expect("UIA 3 saneada");

    let mut password_field = control_button();
    password_field.automation_id = Some("txtPasswordBox".to_owned());
    password_field.name = Some("Valor visible que no debe salir".to_owned());
    password_field.name_omitted = Some(UiaNameOmission::PasswordField);
    let click_four = buffer.record_click(click_after(None)).expect("clic 4");
    buffer
        .record_uia_observation(click_four, uia_captured(password_field))
        .expect("UIA 4 saneada");

    // Un control degradado no lleva control; el estado se conserva.
    let click_five = buffer.record_click(click_after(None)).expect("clic 5");
    buffer
        .record_uia_observation(
            click_five,
            common::uia_degraded(UiaCaptureStatus::ProviderError),
        )
        .expect("UIA 5 degradada");

    let _ = buffer
        .mark(MarkRequest::new("Privacidad UIA"))
        .expect("marcar");
    let snapshot = buffer.export_snapshot().expect("exportar");
    snapshot.validate().expect("v0.3 válida");
    let SnapshotEvidence::V0_3(session) = &snapshot.evidence else {
        panic!("v0.3");
    };
    let observations: Vec<_> = session
        .events
        .iter()
        .filter_map(|event| match &event.event {
            UiaEventKind::UiaObservation(observation) => Some(observation),
            _ => None,
        })
        .collect();
    assert_eq!(observations.len(), 5);

    let first = observations[0].control.as_ref().expect("control 1");
    assert_eq!(first.name, None);
    assert_eq!(first.name_omitted, Some(UiaNameOmission::SensitiveText));
    assert_eq!(first.automation_id, None);

    let second = observations[1].control.as_ref().expect("control 2");
    assert_eq!(second.control_type, "Edit");
    assert_eq!(second.name, None);
    assert_eq!(second.name_omitted, Some(UiaNameOmission::EditableField));
    assert_eq!(second.automation_id.as_deref(), Some("txtNombre"));

    let third = observations[2].control.as_ref().expect("control 3");
    assert_eq!(third.name, None);
    assert_eq!(third.name_omitted, Some(UiaNameOmission::SensitiveText));
    assert_eq!(third.automation_id.as_deref(), Some("btnCorreo"));

    let fourth = observations[3].control.as_ref().expect("control 4");
    assert_eq!(fourth.name, None);
    assert_eq!(fourth.name_omitted, Some(UiaNameOmission::PasswordField));
    assert_eq!(fourth.automation_id.as_deref(), Some("txtPasswordBox"));

    assert_eq!(observations[4].status, UiaCaptureStatus::ProviderError);
    assert_eq!(observations[4].control, None);

    for output in [
        snapshot.to_json().expect("JSON instantánea"),
        snapshot.evidence_json().expect("JSON evidencia"),
        snapshot.evidence_markdown().expect("Markdown evidencia"),
    ] {
        for forbidden in [
            "secreto-uia-name",
            "secreto-uia-id",
            "Nombre completo visible",
            "persona@ejemplo.test",
            "Valor visible que no debe salir",
        ] {
            assert!(!output.contains(forbidden), "se filtró {forbidden}");
        }
    }
}

#[test]
fn destroyed_or_untrusted_input_errors_never_echo_content() {
    let clock = clock_at(0);
    let mut buffer = inactive_buffer(ReplayConfig::default(), &clock);
    let secret = "password=secreto-error-123";

    let mut dirty_target = target();
    dirty_target.application.name = "App".to_owned();
    dirty_target.application.executable = Some(secret.to_owned());
    let error = buffer
        .enable(EnableOptions::new(dirty_target, ts(T0)))
        .expect_err("ejecutable con patrón sensible no es un nombre seguro");
    assert_eq!(error.code(), "invalid_target");
    let text = format!("{error} {error:?}");
    assert!(!text.contains("secreto-error-123"));
    assert!(!text.contains("secreto"));

    let clock = clock_at(0);
    let mut buffer = default_enabled_buffer(&clock);
    let error = buffer
        .capture_screenshot(ScreenshotInput::new(
            format!("no es PNG {secret}").into_bytes(),
        ))
        .expect_err("bytes inválidos");
    assert_eq!(error.code(), "invalid_png");
    assert!(!format!("{error} {error:?}").contains("secreto"));

    let huge = ScreenshotInput::new(vec![0u8; buffer.config().max_screenshot_bytes + 1]);
    let error = buffer
        .capture_screenshot(huge)
        .expect_err("demasiado grande");
    assert_eq!(error.code(), "screenshot_too_large");
    assert!(!format!("{error} {error:?}").contains("secreto"));

    let error = buffer
        .mark(MarkRequest::new("con texto sensible").with_post_context_ms(u64::MAX))
        .expect_err("contexto fuera de límite");
    assert_eq!(error.code(), "invalid_post_context");
    assert!(!format!("{error} {error:?}").contains("secreto"));
    assert!(buffer.pending_marker().is_none());

    // Una instantánea JSON inválida no reenvía el contenido recibido.
    let invalid_json = format!("{{\"snapshot_version\":\"1\",\"campo\":\"{secret}\"}}");
    let error =
        trace_replay_buffer::ReplaySnapshot::from_json(&invalid_json).expect_err("JSON inválido");
    assert_eq!(error.code(), "invalid_snapshot");
    assert!(!format!("{error} {error:?}").contains("secreto"));
}
