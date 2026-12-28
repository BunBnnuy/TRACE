use trace_evidence::uia::{UiaCaptureStatus, UiaNameOmission};
use trace_evidence::{UiaState, MAX_LABEL_CHARS};

use super::logic::{
    control_type_id_name, finalize_attempt, may_read_name, sanitize_control, RawUiaControl,
    UiaAttempt, UiaAttemptOutcome,
};
use crate::interactions::logic::ScreenRect;

fn target() -> ScreenRect {
    ScreenRect {
        left: 120,
        top: 80,
        width: 400,
        height: 300,
    }
}

fn state() -> UiaState {
    UiaState {
        enabled: true,
        focused: false,
        selected: false,
        expanded: None,
        checked: None,
        offscreen: false,
        read_only: false,
    }
}

fn raw_control(control_type_id: i32, name: Option<&str>) -> RawUiaControl {
    RawUiaControl {
        automation_id: Some("btnSave".to_owned()),
        control_type_id,
        name: name.map(str::to_owned),
        is_password: false,
        class_name: Some("Button".to_owned()),
        state: state(),
        bounds: ScreenRect {
            left: 140,
            top: 100,
            width: 120,
            height: 32,
        },
    }
}

#[test]
fn safe_button_keeps_sanitized_metadata_and_relative_rect() {
    let raw = raw_control(50000, Some("  Guardar   cambios \n"));
    let control = sanitize_control(&raw, target()).expect("control sintético válido");
    assert_eq!(control.control_type, "Button");
    assert_eq!(control.automation_id.as_deref(), Some("btnSave"));
    assert_eq!(control.name.as_deref(), Some("Guardar cambios"));
    assert_eq!(control.name_omitted, None);
    assert_eq!((control.rect.x, control.rect.y), (20, 20));
    assert_eq!((control.rect.width, control.rect.height), (120, 32));
    assert!(control.state.enabled);
    assert!(!control.state.read_only);
}

#[test]
fn rect_is_clipped_to_visible_target_and_invalid_bounds_degrade() {
    let mut raw = raw_control(50000, Some("Botón"));
    raw.bounds = ScreenRect {
        left: -50,
        top: 60,
        width: 220,
        height: 70,
    };
    let control = sanitize_control(&raw, target()).expect("recorte sintético");
    assert_eq!((control.rect.x, control.rect.y), (0, 0));
    assert_eq!((control.rect.width, control.rect.height), (50, 50));

    raw.bounds = ScreenRect {
        left: 0,
        top: 0,
        width: 10,
        height: 10,
    };
    assert_eq!(
        sanitize_control(&raw, target()).unwrap_err(),
        UiaCaptureStatus::TargetChanged
    );

    raw.bounds = ScreenRect {
        left: 140,
        top: 100,
        width: 0,
        height: 10,
    };
    assert_eq!(
        sanitize_control(&raw, target()).unwrap_err(),
        UiaCaptureStatus::ProviderError
    );
}

#[test]
fn password_and_editable_fields_never_keep_or_read_names() {
    let mut password = raw_control(50004, Some("password=secreto-sintetico"));
    password.is_password = true;
    password.class_name = Some("Edit".to_owned());
    assert!(!may_read_name(
        password.control_type_id,
        password.is_password,
        password.class_name.as_deref()
    ));
    let control = sanitize_control(&password, target()).expect("control sintético");
    assert_eq!(control.control_type, "Edit");
    assert_eq!(control.name, None);
    assert_eq!(control.name_omitted, Some(UiaNameOmission::PasswordField));

    for kind in [50004, 50003, 50016, 50030] {
        let raw = raw_control(kind, Some("nombre de campo editable"));
        assert!(!may_read_name(
            raw.control_type_id,
            raw.is_password,
            raw.class_name.as_deref()
        ));
        let control = sanitize_control(&raw, target()).expect("control sintético");
        assert_eq!(control.name, None, "tipo {kind}");
        assert_eq!(
            control.name_omitted,
            Some(UiaNameOmission::EditableField),
            "tipo {kind}"
        );
    }
}

#[test]
fn sensitive_content_is_omitted_and_never_serialized() {
    let mut raw = raw_control(50000, Some("usuario@example.test"));
    raw.automation_id = Some("token=valor-sintetico-123".to_owned());
    let control = sanitize_control(&raw, target()).expect("control sintético");
    assert_eq!(control.name, None);
    assert_eq!(control.name_omitted, Some(UiaNameOmission::SensitiveText));
    assert_eq!(control.automation_id, None);

    let raw = raw_control(50000, Some("password=sintetico-visible"));
    let control = sanitize_control(&raw, target()).expect("control sintético");
    assert_eq!(control.name, None);
    assert_eq!(control.name_omitted, Some(UiaNameOmission::SensitiveText));

    let raw = raw_control(50000, Some("1234567890123456"));
    let control = sanitize_control(&raw, target()).expect("control sintético");
    assert_eq!(control.name, None);
    assert_eq!(control.name_omitted, Some(UiaNameOmission::SensitiveText));
}

#[test]
fn non_label_and_content_controls_omit_names_and_long_safe_names_are_bounded() {
    for (kind, expected) in [
        (50020, UiaNameOmission::ContentText),
        (50033, UiaNameOmission::NonLabelControl),
        (50025, UiaNameOmission::NonLabelControl),
    ] {
        let raw = raw_control(kind, Some("contenido potencialmente sensible"));
        assert!(!may_read_name(kind, false, Some("Button")));
        let control = sanitize_control(&raw, target()).expect("control sintético");
        assert_eq!(control.control_type, control_type_id_name(kind));
        assert_eq!(control.name, None);
        assert_eq!(control.name_omitted, Some(expected));
    }

    let long_name = "A".repeat(MAX_LABEL_CHARS + 25);
    let raw = raw_control(50002, Some(&long_name));
    let control = sanitize_control(&raw, target()).expect("control sintético");
    let name = control.name.expect("nombre seguro conservado");
    assert!(name.chars().count() <= MAX_LABEL_CHARS);
    assert!(name.ends_with('…'));
}

#[test]
fn degraded_attempts_are_explicit_and_never_carry_a_control() {
    for status in [
        UiaCaptureStatus::Timeout,
        UiaCaptureStatus::Unsupported,
        UiaCaptureStatus::TargetChanged,
        UiaCaptureStatus::ProviderError,
        UiaCaptureStatus::QueueFull,
        UiaCaptureStatus::Stopped,
    ] {
        let finalized = finalize_attempt(UiaAttempt {
            click_seq: 7,
            observed_at_ms: 250,
            target_geometry: target(),
            outcome: UiaAttemptOutcome::Degraded(status),
        });
        assert_eq!(finalized.click_seq, 7);
        assert_eq!(finalized.observed_at_ms, 250);
        assert_eq!(finalized.status, status);
        assert!(finalized.control.is_none());
    }

    let captured = finalize_attempt(UiaAttempt {
        click_seq: 8,
        observed_at_ms: 300,
        target_geometry: target(),
        outcome: UiaAttemptOutcome::Captured(raw_control(50000, Some("Aceptar"))),
    });
    assert_eq!(captured.status, UiaCaptureStatus::Captured);
    assert_eq!(
        captured.control.as_ref().and_then(|c| c.name.as_deref()),
        Some("Aceptar")
    );
}
