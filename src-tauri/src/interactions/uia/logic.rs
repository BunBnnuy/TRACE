//! Lógica pura de TRACE-007: peticiones UIA acotadas, saneado conservador de
//! controles y degradación explícita. Sin dependencias de Windows para poder
//! probarla con datos sintéticos sin tocar el escritorio.

use trace_evidence::uia::{
    is_editable_control_type, UiaCaptureStatus, UiaControl, UiaControlRect, UiaNameOmission,
};
use trace_evidence::{
    filter_text, has_sensitive_content, UiaState, MAX_FIELD_CHARS, MAX_LABEL_CHARS,
};

use crate::interactions::logic::ScreenRect;

/// Petición UIA asociada a un clic aceptado y a su ventana/proceso objetivo.
#[derive(Debug, Clone)]
pub(crate) struct UiaRequest {
    pub click_seq: u64,
    pub point_x: i32,
    pub point_y: i32,
    pub target_hwnd: usize,
    pub target_pid: u32,
    pub target_geometry: ScreenRect,
}

/// Metadato bruto devuelto por el proveedor UIA; nunca contiene valores.
#[derive(Debug, Clone)]
pub(crate) struct RawUiaControl {
    pub automation_id: Option<String>,
    pub control_type_id: i32,
    pub name: Option<String>,
    pub is_password: bool,
    pub class_name: Option<String>,
    pub state: UiaState,
    /// Rectángulo absoluto en pantalla; solo se usa en memoria para recortarlo
    /// al rectángulo visible del objetivo.
    pub bounds: ScreenRect,
}

/// Resultado bruto de una consulta UIA.
#[derive(Debug, Clone)]
pub(crate) enum UiaAttemptOutcome {
    Captured(RawUiaControl),
    Degraded(UiaCaptureStatus),
}

/// Resultado UIA con el identificador de clic y el tiempo monotónico.
#[derive(Debug, Clone)]
pub(crate) struct UiaAttempt {
    pub click_seq: u64,
    pub observed_at_ms: u64,
    pub target_geometry: ScreenRect,
    pub outcome: UiaAttemptOutcome,
}

/// Observación ya saneada y lista para incorporarse a la evidencia v0.3.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct FinalizedUiaAttempt {
    pub click_seq: u64,
    pub observed_at_ms: u64,
    pub status: UiaCaptureStatus,
    pub control: Option<UiaControl>,
}

/// Convierte el resultado bruto en observación segura o degradada.
pub(crate) fn finalize_attempt(attempt: UiaAttempt) -> FinalizedUiaAttempt {
    let (status, control) = match attempt.outcome {
        UiaAttemptOutcome::Captured(raw) => match sanitize_control(&raw, attempt.target_geometry) {
            Ok(control) => (UiaCaptureStatus::Captured, Some(control)),
            Err(status) => (degraded_status(status), None),
        },
        UiaAttemptOutcome::Degraded(status) => (degraded_status(status), None),
    };
    FinalizedUiaAttempt {
        click_seq: attempt.click_seq,
        observed_at_ms: attempt.observed_at_ms,
        status,
        control,
    }
}

/// Estado final de un intento sin conservar ni exponer el control bruto.
pub(crate) fn attempt_status(attempt: &UiaAttempt) -> UiaCaptureStatus {
    match &attempt.outcome {
        UiaAttemptOutcome::Captured(raw) => match sanitize_control(raw, attempt.target_geometry) {
            Ok(_) => UiaCaptureStatus::Captured,
            Err(status) => degraded_status(status),
        },
        UiaAttemptOutcome::Degraded(status) => degraded_status(*status),
    }
}

fn degraded_status(status: UiaCaptureStatus) -> UiaCaptureStatus {
    if status == UiaCaptureStatus::Captured {
        UiaCaptureStatus::ProviderError
    } else {
        status
    }
}

/// Sanea el control bruto: recorta el rectángulo relativo al objetivo, filtra
/// el AutomationId y excluye nombres de campos editables, contraseñas y texto
/// potencialmente sensible.
pub(crate) fn sanitize_control(
    raw: &RawUiaControl,
    target: ScreenRect,
) -> Result<UiaControl, UiaCaptureStatus> {
    let rect = relative_clipped_rect(raw.bounds, target)?;
    let control_type = control_type_id_name(raw.control_type_id);
    let (name, name_omitted) = sanitize_name(raw, control_type);
    let automation_id = raw.automation_id.as_deref().and_then(safe_automation_id);
    Ok(UiaControl {
        automation_id,
        control_type: control_type.to_owned(),
        name,
        name_omitted,
        state: raw.state,
        rect,
    })
}

fn sanitize_name(
    raw: &RawUiaControl,
    control_type: &str,
) -> (Option<String>, Option<UiaNameOmission>) {
    let class_lower = raw
        .class_name
        .as_deref()
        .map(|class| class.to_ascii_lowercase())
        .unwrap_or_default();
    if raw.is_password || class_lower.contains("password") {
        return (None, Some(UiaNameOmission::PasswordField));
    }
    if is_editable_raw(raw.control_type_id, raw.class_name.as_deref())
        || is_editable_control_type(control_type)
    {
        return (None, Some(UiaNameOmission::EditableField));
    }
    if matches!(control_type, "Text" | "ToolTip" | "DataItem") {
        return (None, Some(UiaNameOmission::ContentText));
    }
    if !is_safe_label_type(control_type) {
        return (None, Some(UiaNameOmission::NonLabelControl));
    }
    let Some(raw_name) = raw.name.as_deref() else {
        return (None, None);
    };
    let normalized = normalize_inline(raw_name);
    if normalized.is_empty() {
        return (None, None);
    }
    if is_sensitive_uia_name(&normalized) {
        return (None, Some(UiaNameOmission::SensitiveText));
    }
    (Some(filter_text(&normalized, MAX_LABEL_CHARS)), None)
}

fn safe_automation_id(raw: &str) -> Option<String> {
    let normalized = normalize_inline(raw);
    if normalized.is_empty() || is_sensitive_uia_name(&normalized) {
        return None;
    }
    let filtered = filter_text(&normalized, MAX_FIELD_CHARS);
    if filtered.trim().is_empty() {
        None
    } else {
        Some(filtered)
    }
}

fn relative_clipped_rect(
    bounds: ScreenRect,
    target: ScreenRect,
) -> Result<UiaControlRect, UiaCaptureStatus> {
    if target.width == 0 || target.height == 0 {
        return Err(UiaCaptureStatus::TargetChanged);
    }
    if bounds.width == 0 || bounds.height == 0 {
        return Err(UiaCaptureStatus::ProviderError);
    }
    let target_left = i64::from(target.left);
    let target_top = i64::from(target.top);
    let target_right = target_left + i64::from(target.width);
    let target_bottom = target_top + i64::from(target.height);

    let left = i64::from(bounds.left);
    let top = i64::from(bounds.top);
    let right = left + i64::from(bounds.width);
    let bottom = top + i64::from(bounds.height);

    let clipped_left = left.max(target_left);
    let clipped_top = top.max(target_top);
    let clipped_right = right.min(target_right);
    let clipped_bottom = bottom.min(target_bottom);

    if clipped_right <= clipped_left || clipped_bottom <= clipped_top {
        return Err(UiaCaptureStatus::TargetChanged);
    }
    let width =
        u32::try_from(clipped_right - clipped_left).map_err(|_| UiaCaptureStatus::ProviderError)?;
    let height =
        u32::try_from(clipped_bottom - clipped_top).map_err(|_| UiaCaptureStatus::ProviderError)?;
    let x =
        u32::try_from(clipped_left - target_left).map_err(|_| UiaCaptureStatus::ProviderError)?;
    let y = u32::try_from(clipped_top - target_top).map_err(|_| UiaCaptureStatus::ProviderError)?;
    Ok(UiaControlRect {
        x,
        y,
        width,
        height,
    })
}

/// Indica si es seguro leer el nombre accesible para este tipo de control.
/// Se comprueba antes de llamar a `CurrentName`, de modo que los nombres de
/// contraseñas y campos editables ni siquiera se lean.
pub(crate) fn may_read_name(
    control_type_id: i32,
    is_password: bool,
    class_name: Option<&str>,
) -> bool {
    if is_password || class_name.is_some_and(class_looks_like_password) {
        return false;
    }
    if is_editable_raw(control_type_id, class_name) {
        return false;
    }
    let control_type = control_type_id_name(control_type_id);
    is_safe_label_type(control_type)
}

fn is_editable_raw(control_type_id: i32, class_name: Option<&str>) -> bool {
    let control_type = control_type_id_name(control_type_id);
    if is_editable_control_type(control_type) {
        return true;
    }
    class_name.is_some_and(class_looks_like_editable)
}

fn class_looks_like_password(class_name: &str) -> bool {
    class_name.to_ascii_lowercase().contains("password")
}

fn class_looks_like_editable(class_name: &str) -> bool {
    let lower = class_name.to_ascii_lowercase();
    lower == "edit"
        || lower.contains("richedit")
        || lower.contains("password")
        || lower.contains("scintilla")
        || lower.contains(".edit")
}

fn is_safe_label_type(control_type: &str) -> bool {
    matches!(
        control_type,
        "Button"
            | "CheckBox"
            | "RadioButton"
            | "MenuItem"
            | "TabItem"
            | "ListItem"
            | "TreeItem"
            | "Hyperlink"
            | "SplitButton"
            | "Slider"
    )
}

fn normalize_inline(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    let mut pending_space = false;
    for ch in input.chars() {
        if ch.is_control() || ch.is_whitespace() {
            if !out.is_empty() {
                pending_space = true;
            }
        } else {
            if pending_space {
                out.push(' ');
                pending_space = false;
            }
            out.push(ch);
        }
    }
    out
}

fn is_sensitive_uia_name(value: &str) -> bool {
    if has_sensitive_content(value) || value.contains('@') || value.contains("://") {
        return true;
    }
    let lower = value.to_lowercase();
    for word in lower.split(|ch: char| !ch.is_alphanumeric()) {
        if matches!(
            word,
            "password"
                | "passwd"
                | "pwd"
                | "passcode"
                | "secret"
                | "secreto"
                | "token"
                | "credencial"
                | "credenciales"
                | "credential"
                | "credentials"
                | "contraseña"
                | "contrasena"
                | "cookie"
                | "bearer"
                | "cvv"
                | "otp"
                | "pin"
        ) {
            return true;
        }
    }
    let mut digit_run = 0usize;
    for ch in value.chars() {
        if ch.is_ascii_digit() {
            digit_run += 1;
            if digit_run >= 8 {
                return true;
            }
        } else {
            digit_run = 0;
        }
    }
    false
}

/// Traduce el identificador numérico de tipo de control UIA a su nombre
/// canónico del contrato.
pub(crate) fn control_type_id_name(control_type_id: i32) -> &'static str {
    match control_type_id {
        50000 => "Button",
        50001 => "Calendar",
        50002 => "CheckBox",
        50003 => "ComboBox",
        50004 => "Edit",
        50005 => "Hyperlink",
        50006 => "Image",
        50007 => "ListItem",
        50008 => "List",
        50009 => "Menu",
        50010 => "MenuBar",
        50011 => "MenuItem",
        50012 => "ProgressBar",
        50013 => "RadioButton",
        50014 => "ScrollBar",
        50015 => "Slider",
        50016 => "Spinner",
        50017 => "StatusBar",
        50018 => "Tab",
        50019 => "TabItem",
        50020 => "Text",
        50021 => "ToolBar",
        50022 => "ToolTip",
        50023 => "Tree",
        50024 => "TreeItem",
        50025 => "Custom",
        50026 => "Group",
        50027 => "Thumb",
        50028 => "DataGrid",
        50029 => "DataItem",
        50030 => "Document",
        50031 => "SplitButton",
        50032 => "Window",
        50033 => "Pane",
        50034 => "Header",
        50035 => "HeaderItem",
        50036 => "Table",
        50037 => "TitleBar",
        50038 => "Separator",
        50039 => "SemanticZoom",
        50040 => "AppBar",
        _ => "Custom",
    }
}
