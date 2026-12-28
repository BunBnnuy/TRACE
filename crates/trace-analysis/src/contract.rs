//! Validadores de primitivas del contrato real de `trace-evidence`/`trace-incident`.

use crate::limits::{
    MAX_EVIDENCE_LABEL_CHARS, MAX_FIELD_CHARS, MAX_IDENTIFIER_CHARS, MAX_IMAGE_DIMENSION,
    MAX_LABEL_CHARS, MAX_LOG_ENTRY_ID_CHARS, MAX_REVIEW_BUG_NOTE_CHARS, MAX_REVIEW_LONG_TEXT_CHARS,
};

pub(crate) const SUPPORTED_CONTROL_TYPES: &[&str] = &[
    "Button",
    "Calendar",
    "CheckBox",
    "ComboBox",
    "Edit",
    "Hyperlink",
    "Image",
    "ListItem",
    "List",
    "Menu",
    "MenuBar",
    "MenuItem",
    "ProgressBar",
    "RadioButton",
    "ScrollBar",
    "Slider",
    "Spinner",
    "StatusBar",
    "Tab",
    "TabItem",
    "Text",
    "ToolBar",
    "ToolTip",
    "Tree",
    "TreeItem",
    "Custom",
    "Group",
    "Thumb",
    "DataGrid",
    "DataItem",
    "Document",
    "SplitButton",
    "Window",
    "Pane",
    "Header",
    "HeaderItem",
    "Table",
    "TitleBar",
    "Separator",
    "SemanticZoom",
];

pub(crate) const EDITABLE_CONTROL_TYPES: &[&str] = &["Edit", "Document", "ComboBox", "Spinner"];

pub(crate) const MARKER_KINDS: &[&str] = &["start", "step", "checkpoint", "anomaly", "end"];

pub(crate) const AFTER_CAPTURE_STATUSES: &[&str] = &[
    "linked",
    "ambiguous_overlap",
    "paused",
    "window_changed",
    "capture_failed",
    "stopped",
    "target_closed",
    "limit_reached",
];

pub(crate) const UIA_CAPTURE_STATUSES: &[&str] = &[
    "captured",
    "timeout",
    "unsupported",
    "target_changed",
    "provider_error",
    "queue_full",
    "stopped",
];

pub(crate) const UIA_NAME_OMISSIONS: &[&str] = &[
    "password_field",
    "editable_field",
    "sensitive_text",
    "content_text",
    "non_label_control",
];

pub(crate) const LOG_LEVELS: &[&str] = &["debug", "info", "warning", "error"];

pub(crate) const EVIDENCE_KINDS: &[&str] =
    &["marker", "action", "screenshot", "uia", "log", "other"];

pub(crate) fn valid_identifier(value: &str) -> bool {
    if value.is_empty() || value.len() > MAX_IDENTIFIER_CHARS || !value.is_ascii() {
        return false;
    }
    let bytes = value.as_bytes();
    if !bytes[0].is_ascii_alphanumeric() {
        return false;
    }
    bytes
        .iter()
        .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'.' | b'_' | b'-'))
}

pub(crate) fn valid_opaque_log_id(value: &str) -> bool {
    if value.is_empty()
        || value.len() > MAX_LOG_ENTRY_ID_CHARS
        || !value.is_ascii()
        || value.contains("..")
    {
        return false;
    }
    let bytes = value.as_bytes();
    bytes[0].is_ascii_alphanumeric()
        && bytes
            .iter()
            .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_' | b'.'))
}

pub(crate) fn valid_sha256(value: &str) -> bool {
    value.len() == 64
        && value
            .bytes()
            .all(|byte| byte.is_ascii_digit() || (b'a'..=b'f').contains(&byte))
}

pub(crate) fn valid_source_id(value: &str) -> bool {
    let Some(number) = value.strip_prefix("source-") else {
        return false;
    };
    !number.is_empty() && number.len() <= 4 && number.bytes().all(|byte| byte.is_ascii_digit())
}

pub(crate) fn valid_original_level(value: &str) -> bool {
    !value.is_empty() && value.len() <= 32 && value.bytes().all(|byte| byte.is_ascii_alphanumeric())
}

pub(crate) fn valid_contract_version(value: &str) -> bool {
    matches!(value, "0.2" | "0.3")
}

pub(crate) fn valid_code(value: &str) -> bool {
    !value.is_empty()
        && value.len() <= 64
        && value.is_ascii()
        && value
            .bytes()
            .all(|byte| byte.is_ascii_lowercase() || byte.is_ascii_digit() || byte == b'_')
}

fn is_leap_year(year: u32) -> bool {
    (year.is_multiple_of(4) && !year.is_multiple_of(100)) || year.is_multiple_of(400)
}

fn days_in_month(year: u32, month: u32) -> u32 {
    match month {
        1 | 3 | 5 | 7 | 8 | 10 | 12 => 31,
        4 | 6 | 9 | 11 => 30,
        2 => {
            if is_leap_year(year) {
                29
            } else {
                28
            }
        }
        _ => 0,
    }
}

/// Valida un instante UTC RFC 3339 estricto con sufijo `Z` y fracción opcional
/// de 1 a 9 dígitos, sin offsets ni fechas imposibles.
pub(crate) fn valid_utc_timestamp(value: &str) -> bool {
    let bytes = value.as_bytes();
    if bytes.len() < 20 || bytes.len() > 30 || !value.is_ascii() {
        return false;
    }
    if bytes[4] != b'-'
        || bytes[7] != b'-'
        || bytes[10] != b'T'
        || bytes[13] != b':'
        || bytes[16] != b':'
    {
        return false;
    }
    if *bytes.last().unwrap_or(&0) != b'Z' {
        return false;
    }
    let digits = |start: usize, end: usize| -> Option<u32> {
        let slice = value.get(start..end)?;
        if !slice.bytes().all(|byte| byte.is_ascii_digit()) {
            return None;
        }
        slice.parse::<u32>().ok()
    };
    let Some(year) = digits(0, 4) else {
        return false;
    };
    let Some(month) = digits(5, 7) else {
        return false;
    };
    let Some(day) = digits(8, 10) else {
        return false;
    };
    let Some(hour) = digits(11, 13) else {
        return false;
    };
    let Some(minute) = digits(14, 16) else {
        return false;
    };
    let Some(second) = digits(17, 19) else {
        return false;
    };
    if !(1..=12).contains(&month) || day == 0 || day > days_in_month(year, month) {
        return false;
    }
    if hour > 23 || minute > 59 || second > 59 {
        return false;
    }
    if bytes.len() == 20 {
        return true;
    }
    if bytes[19] != b'.' {
        return false;
    }
    let fraction_len = bytes.len() - 21;
    if !(1..=9).contains(&fraction_len) {
        return false;
    }
    value[20..20 + fraction_len]
        .bytes()
        .all(|byte| byte.is_ascii_digit())
}

pub(crate) fn valid_png_relative_path(value: &str) -> bool {
    crate::fs_safe::is_safe_relative(value) && value.ends_with(".png")
}

pub(crate) fn valid_label(value: &str) -> bool {
    value.chars().count() <= MAX_LABEL_CHARS
}

pub(crate) fn valid_review_long_text(value: &str) -> bool {
    value.chars().count() <= MAX_REVIEW_LONG_TEXT_CHARS
}

pub(crate) fn valid_bug_note(value: &str) -> bool {
    value.chars().count() <= MAX_REVIEW_BUG_NOTE_CHARS
}

pub(crate) fn valid_optional_field_text(value: Option<&str>) -> bool {
    value.is_none_or(|text| text.chars().count() <= MAX_FIELD_CHARS)
}

pub(crate) fn valid_evidence_label(value: &str) -> bool {
    !value.is_empty() && value.chars().count() <= MAX_EVIDENCE_LABEL_CHARS
}

pub(crate) fn valid_control_type(value: &str) -> bool {
    SUPPORTED_CONTROL_TYPES.contains(&value)
}

pub(crate) fn valid_uia_extent(value: u32) -> bool {
    value <= 100_000
}

pub(crate) fn valid_dimension(value: u32) -> bool {
    (1..=MAX_IMAGE_DIMENSION).contains(&value)
}

pub(crate) fn valid_frame_rect(x: u32, y: u32, width: u32, height: u32) -> bool {
    width >= 1
        && height >= 1
        && width <= MAX_IMAGE_DIMENSION
        && height <= MAX_IMAGE_DIMENSION
        && x < width
        && y < height
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn validates_utc_timestamps() {
        for valid in [
            "2026-12-24T10:15:30Z",
            "2026-12-24T10:15:30.000Z",
            "2024-02-29T23:59:59.123456789Z",
        ] {
            assert!(valid_utc_timestamp(valid), "{valid}");
        }
        for invalid in [
            "2026-12-24T10:15:30",
            "2026-12-24T10:15:30+00:00",
            "2026-02-29T10:15:30Z",
            "2026-13-01T10:15:30Z",
            "2026-12-24T24:00:00Z",
            "2026-12-24T10:15:60Z",
            "2026-12-24T10:15:30.Z",
            "2026-12-24T10:15:30.1234567890Z",
        ] {
            assert!(!valid_utc_timestamp(invalid), "{invalid}");
        }
    }

    #[test]
    fn validates_identifiers_and_opaque_ids() {
        assert!(valid_identifier("TRACE-SINTETICA-02"));
        assert!(!valid_identifier("../x"));
        assert!(!valid_identifier(""));
        assert!(valid_opaque_log_id("entry-10-aaaaaaaaaaaaaaaa"));
        assert!(!valid_opaque_log_id("entry..10"));
        assert!(!valid_opaque_log_id("a/b"));
    }
}
