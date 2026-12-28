//! Parsers internos para `.log`/`.txt` y `.jsonl`.
//!
//! Los mensajes crudos solo viven durante esta fase; el llamador debe
//! anonimizarlos antes de construir cualquier estructura de salida.

use std::borrow::Cow;

use serde_json::Value;

use crate::error::TimestampError;
use crate::model::{LogLevel, OmissionReason, SourceFormat};
use crate::timestamp::{parse_rfc3339, ParsedTimestamp};

const TIMESTAMP_KEYS: &[&str] = &["timestamp", "time", "ts", "@timestamp", "datetime"];
const LEVEL_KEYS: &[&str] = &["level", "severity", "lvl"];
const MESSAGE_KEYS: &[&str] = &["message", "msg", "text"];

#[derive(Debug)]
pub(crate) struct ParsedLine<'a> {
    pub(crate) timestamp: ParsedTimestamp,
    pub(crate) level: LogLevel,
    pub(crate) original_level: &'static str,
    pub(crate) level_collapsed: bool,
    pub(crate) message: Cow<'a, str>,
}

#[derive(Debug, Clone, Copy)]
struct LevelMapping {
    level: LogLevel,
    canonical_alias: &'static str,
    collapsed: bool,
}

pub(crate) fn parse_line(
    format: SourceFormat,
    line: &str,
) -> Result<ParsedLine<'_>, OmissionReason> {
    match format {
        SourceFormat::Text => parse_text_line(line),
        SourceFormat::JsonLines => parse_json_line(line),
    }
}

fn parse_timestamp_field(value: &str) -> Result<ParsedTimestamp, OmissionReason> {
    parse_rfc3339(value).map_err(|error| match error {
        TimestampError::MissingTimezone | TimestampError::UnknownOffset => {
            OmissionReason::MissingTimezone
        }
        _ => OmissionReason::InvalidTimestamp,
    })
}

fn looks_like_timestamp(token: &str) -> bool {
    let bytes = token.as_bytes();
    bytes.len() >= 5 && bytes[..4].iter().all(u8::is_ascii_digit) && bytes[4] == b'-'
}

fn parse_text_line(line: &str) -> Result<ParsedLine<'_>, OmissionReason> {
    let line = line.trim_start();
    let (timestamp_token, rest) = if let Some(after_open) = line.strip_prefix('[') {
        let Some(close) = after_open.find(']') else {
            return Err(OmissionReason::InvalidTimestamp);
        };
        (&after_open[..close], &after_open[close + 1..])
    } else {
        let end = line.find(char::is_whitespace).unwrap_or(line.len());
        (&line[..end], &line[end..])
    };

    if timestamp_token.is_empty() {
        return Err(OmissionReason::UnrecognizedFormat);
    }
    if !looks_like_timestamp(timestamp_token) {
        if normalize_level_token(timestamp_token).is_some() {
            return Err(OmissionReason::MissingTimestamp);
        }
        return Err(OmissionReason::UnrecognizedFormat);
    }

    let timestamp = parse_timestamp_field(timestamp_token)?;
    let rest = trim_separators(rest);
    if rest.is_empty() {
        return Err(OmissionReason::MissingLevel);
    }
    let level_end = rest.find(char::is_whitespace).unwrap_or(rest.len());
    let level_token = &rest[..level_end];
    let mapping = normalize_level_token(level_token).ok_or(OmissionReason::UnsupportedLevel)?;
    let message = trim_message_start(&rest[level_end..]);
    if message.trim().is_empty() {
        return Err(OmissionReason::EmptyMessage);
    }

    Ok(ParsedLine {
        timestamp,
        level: mapping.level,
        original_level: mapping.canonical_alias,
        level_collapsed: mapping.collapsed,
        message: Cow::Borrowed(message),
    })
}

fn parse_json_line(line: &str) -> Result<ParsedLine<'_>, OmissionReason> {
    let value: Value = serde_json::from_str(line).map_err(|_| OmissionReason::InvalidJson)?;
    let Some(object) = value.as_object() else {
        return Err(OmissionReason::InvalidJson);
    };

    let timestamp_value =
        first_field(object, TIMESTAMP_KEYS).ok_or(OmissionReason::MissingTimestamp)?;
    let timestamp_text = timestamp_value
        .as_str()
        .ok_or(OmissionReason::InvalidTimestamp)?;
    let timestamp = parse_timestamp_field(timestamp_text)?;

    let level_value = first_field(object, LEVEL_KEYS).ok_or(OmissionReason::MissingLevel)?;
    let level_text = level_value
        .as_str()
        .ok_or(OmissionReason::UnsupportedLevel)?;
    let mapping = normalize_level_token(level_text).ok_or(OmissionReason::UnsupportedLevel)?;

    let message_value = first_field(object, MESSAGE_KEYS).ok_or(OmissionReason::MissingMessage)?;
    let message_text = message_value
        .as_str()
        .ok_or(OmissionReason::InvalidMessage)?;
    if message_text.trim().is_empty() {
        return Err(OmissionReason::EmptyMessage);
    }

    Ok(ParsedLine {
        timestamp,
        level: mapping.level,
        original_level: mapping.canonical_alias,
        level_collapsed: mapping.collapsed,
        message: Cow::Owned(message_text.to_owned()),
    })
}

fn first_field<'a>(object: &'a serde_json::Map<String, Value>, keys: &[&str]) -> Option<&'a Value> {
    keys.iter().find_map(|key| object.get(*key))
}

fn trim_separators(mut text: &str) -> &str {
    loop {
        let trimmed = text.trim_start_matches(|ch: char| {
            ch.is_whitespace() || matches!(ch, '|' | ';' | ',' | '-' | ':')
        });
        if trimmed.len() == text.len() {
            break;
        }
        text = trimmed;
    }
    text
}

fn trim_message_start(text: &str) -> &str {
    let mut current = text.trim_start();
    loop {
        let mut chars = current.chars();
        let Some(first) = chars.next() else {
            break;
        };
        if matches!(first, '|' | '-' | ':' | ';' | ',') {
            let rest = chars.as_str();
            if rest.is_empty() {
                current = rest;
                continue;
            }
            if rest.chars().next().is_some_and(char::is_whitespace) {
                current = rest.trim_start();
                continue;
            }
        }
        break;
    }
    current
}

fn normalize_level_token(raw: &str) -> Option<LevelMapping> {
    let mut token = raw.trim();
    loop {
        let before = token;
        token = token.trim();
        if let Some(inner) = token.strip_suffix(':') {
            token = inner;
        }
        for (open, close) in [('[', ']'), ('(', ')'), ('<', '>'), ('{', '}')] {
            if let Some(inner) = token
                .strip_prefix(open)
                .and_then(|value| value.strip_suffix(close))
            {
                token = inner;
                break;
            }
        }
        if let Some(equal) = token.find('=') {
            let (key, value) = token.split_at(equal);
            let key = key.trim();
            if key.eq_ignore_ascii_case("level")
                || key.eq_ignore_ascii_case("severity")
                || key.eq_ignore_ascii_case("lvl")
            {
                token = value.get(1..).unwrap_or("").trim();
            }
        }
        if token.len() == before.len() {
            break;
        }
    }
    if token.is_empty() || !token.is_ascii() {
        return None;
    }
    let upper = token.to_ascii_uppercase();
    let (level, canonical_alias, collapsed) = match upper.as_str() {
        "TRACE" => (LogLevel::Debug, "TRACE", true),
        "DEBUG" => (LogLevel::Debug, "DEBUG", false),
        "INFO" => (LogLevel::Info, "INFO", false),
        "INFORMATION" => (LogLevel::Info, "INFORMATION", false),
        "NOTICE" => (LogLevel::Info, "NOTICE", true),
        "WARN" => (LogLevel::Warning, "WARN", false),
        "WARNING" => (LogLevel::Warning, "WARNING", false),
        "ERROR" => (LogLevel::Error, "ERROR", false),
        "ERR" => (LogLevel::Error, "ERR", false),
        "FATAL" => (LogLevel::Error, "FATAL", true),
        "CRITICAL" => (LogLevel::Error, "CRITICAL", true),
        "CRIT" => (LogLevel::Error, "CRIT", true),
        "ALERT" => (LogLevel::Error, "ALERT", true),
        "EMERGENCY" => (LogLevel::Error, "EMERGENCY", true),
        "SEVERE" => (LogLevel::Error, "SEVERE", true),
        _ => return None,
    };
    Some(LevelMapping {
        level,
        canonical_alias,
        collapsed,
    })
}
