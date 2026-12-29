//! Interpretación estricta de respuestas HTTP de OpenCode 2.6.7.
//!
//! Este módulo es offline: no realiza transporte HTTP ni procesos. Valida los
//! cuerpos observados en el arnés real (`POST /api/session`,
//! `POST /api/session/:id/prompt` y `GET /api/session/:id/message`) y extrae la
//! única respuesta final de texto del asistente para validarla con
//! [`ApprovedAnalysis::validate_response_json`].
//!
//! La página de mensajes debe corresponder a un único turno fresco y contiene,
//! en el orden descendente observado, `idle`, `assistant` y `user`. La admisión
//! del prompt puede ser el mensaje `msg_...` o un recibo `inb_...`. Se rechazan
//! partes de herramientas o no texto, errores, estados incompletos, duplicados,
//! roles/orden ambiguos, cuerpos excesivos y campos JSON duplicados (también
//! dentro del JSON del asistente). Los errores son estáticos y nunca incluyen
//! texto libre, IDs, Base64 ni rutas.

use std::collections::HashSet;
use std::fmt;

use serde_json::{Map, Value};
use trace_analysis::{ModelResponse, MAX_SELECTED_IMAGES};

use crate::approval::ApprovedAnalysis;
use crate::error::RunnerError;
use crate::limits::MAX_RESPONSE_BYTES;
use crate::opencode::{valid_model_component, OPENCODE_AGENT_ID};

/// Máximo del cuerpo JSON de `POST /api/session`.
pub const OPENCODE_HTTP_MAX_SESSION_RESPONSE_BYTES: usize = 64 * 1024;

/// Máximo del cuerpo JSON de `POST /api/session/:id/prompt`.
///
/// La admisión puede reflejar el payload completo del prompt (texto y adjuntos
/// inline), por lo que se alinea con el máximo de la petición más holgura.
pub const OPENCODE_HTTP_MAX_PROMPT_RESPONSE_BYTES: usize = 128 * 1024 * 1024;

/// Máximo del cuerpo JSON de `GET /api/session/:id/message`.
///
/// La página observada incluye el mensaje `user` con el texto y los adjuntos
/// Base64 originales, además del mensaje del asistente y el marcador `idle`.
pub const OPENCODE_HTTP_MAX_MESSAGES_RESPONSE_BYTES: usize = 128 * 1024 * 1024;

/// Máximo de partes de contenido permitidas en el único mensaje assistant.
pub const OPENCODE_HTTP_MAX_ASSISTANT_PARTS: usize = 64;

/// Máximo de bytes UTF-8 del texto final del asistente antes de validarlo.
pub const OPENCODE_HTTP_MAX_ASSISTANT_TEXT_BYTES: usize = MAX_RESPONSE_BYTES;

const MAX_OPAQUE_ID_CHARS: usize = 128;
const SUPPORTED_IDLE_SUCCESS_OUTCOMES: &[&str] = &["succeeded", "completed", "success"];
const MESSAGE_ORDER: [&str; 3] = ["idle", "assistant", "user"];

/// Identificador de sesión OpenCode validado (`ses_...`).
#[derive(Clone, PartialEq, Eq)]
pub struct OpenCodeSession {
    id: String,
}

impl fmt::Debug for OpenCodeSession {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("OpenCodeSession")
            .field("id_chars", &self.id.len())
            .finish()
    }
}

impl OpenCodeSession {
    /// Identificador de sesión devuelto por `POST /api/session`.
    pub fn id(&self) -> &str {
        &self.id
    }
}

/// Vínculo validado entre la sesión y la admisión de un turno de usuario.
///
/// La respuesta de `POST /api/session/:id/prompt` puede devolver el ID del
/// mensaje de usuario (`msg_...`) o un recibo de la bandeja de sesión
/// (`inb_...`, forma del mock compatible del arnés). Cuando es un `msg_...`, la
/// página de mensajes debe contener exactamente ese mensaje `user`; cuando es
/// un recibo `inb_...`, se acepta el único mensaje `user` `msg_...` de la
/// página fresca de tres elementos.
#[derive(Clone, PartialEq, Eq)]
pub struct OpenCodeTurn {
    session_id: String,
    id: String,
    id_is_message_id: bool,
}

impl fmt::Debug for OpenCodeTurn {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("OpenCodeTurn")
            .field("session_id_chars", &self.session_id.len())
            .field("turn_id_chars", &self.id.len())
            .finish()
    }
}

impl OpenCodeTurn {
    /// Sesión a la que pertenece el turno.
    pub fn session_id(&self) -> &str {
        &self.session_id
    }

    /// ID devuelto por la admisión del prompt (`msg_...` o `inb_...`).
    pub fn id(&self) -> &str {
        &self.id
    }
}

/// Respuesta estricta ya validada contra el contexto aprobado.
///
/// `Debug` solo muestra longitudes y contadores; no expone la respuesta, IDs
/// del servidor ni contenido de evidencia.
pub struct OpenCodeValidatedResponse {
    response: ModelResponse,
    session_id: String,
    turn_id: String,
    assistant_message_id: String,
    provider_id: String,
    model_id: String,
    citations: usize,
    response_bytes: usize,
}

impl fmt::Debug for OpenCodeValidatedResponse {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("OpenCodeValidatedResponse")
            .field("session_id_chars", &self.session_id.len())
            .field("turn_id_chars", &self.turn_id.len())
            .field(
                "assistant_message_id_chars",
                &self.assistant_message_id.len(),
            )
            .field("provider_id_chars", &self.provider_id.len())
            .field("model_id_chars", &self.model_id.len())
            .field("citations", &self.citations)
            .field("response_bytes", &self.response_bytes)
            .finish()
    }
}

impl OpenCodeValidatedResponse {
    /// Respuesta `ModelResponse` validada, con citas comprobadas contra el contexto.
    pub fn response(&self) -> &ModelResponse {
        &self.response
    }

    /// Sesión vinculada por las respuestas HTTP.
    pub fn session_id(&self) -> &str {
        &self.session_id
    }

    /// ID del único mensaje `user` de la página que abre este turno.
    pub fn turn_id(&self) -> &str {
        &self.turn_id
    }

    /// ID del único mensaje assistant aceptado.
    pub fn assistant_message_id(&self) -> &str {
        &self.assistant_message_id
    }

    /// Proveedor declarado por el mensaje assistant.
    pub fn provider_id(&self) -> &str {
        &self.provider_id
    }

    /// Modelo declarado por el mensaje assistant.
    pub fn model_id(&self) -> &str {
        &self.model_id
    }

    /// Número total de citas de la respuesta validada.
    pub fn citations(&self) -> usize {
        self.citations
    }

    /// Bytes UTF-8 exactos del texto del asistente validado.
    pub fn response_bytes(&self) -> usize {
        self.response_bytes
    }
}

/// Interpreta la respuesta de creación de sesión y extrae su ID validado.
pub fn parse_session_response(body: &[u8]) -> Result<OpenCodeSession, RunnerError> {
    let root = parse_strict_json(body, OPENCODE_HTTP_MAX_SESSION_RESPONSE_BYTES)?;
    let root_obj = as_object(&root, "invalid_session_response")?;
    ensure_allowed_keys(root_obj, &["data"], "invalid_session_response")?;
    let data = root_obj
        .get("data")
        .ok_or_else(|| invalid("invalid_session_response"))?;
    let data_obj = as_object(data, "invalid_session_response")?;
    let id = require_string(data_obj, "id", "invalid_session_id")?;
    if !valid_opaque_id(id, "ses_") {
        return Err(invalid("invalid_session_id"));
    }
    Ok(OpenCodeSession { id: id.to_owned() })
}

/// Interpreta la admisión de `POST /api/session/:id/prompt` y vincula sesión/turno.
///
/// Acepta `data.id` con prefijo `msg_...` (mensaje de usuario) o `inb_...`
/// (recibo de admisión observado en el arnés compatible); en ambos casos exige
/// `data.type == "user"` y `data.sessionID` igual al de la sesión creada.
pub fn parse_prompt_response(
    body: &[u8],
    session: &OpenCodeSession,
) -> Result<OpenCodeTurn, RunnerError> {
    let root = parse_strict_json(body, OPENCODE_HTTP_MAX_PROMPT_RESPONSE_BYTES)?;
    let root_obj = as_object(&root, "invalid_prompt_response")?;
    ensure_allowed_keys(root_obj, &["data"], "invalid_prompt_response")?;
    let data = root_obj
        .get("data")
        .ok_or_else(|| invalid("invalid_prompt_response"))?;
    let data_obj = as_object(data, "invalid_prompt_response")?;
    let id = require_string(data_obj, "id", "invalid_turn_id")?;
    let id_is_message_id = valid_opaque_id(id, "msg_");
    if !id_is_message_id && !valid_opaque_id(id, "inb_") {
        return Err(invalid("invalid_turn_id"));
    }
    if require_string(data_obj, "type", "prompt_role_mismatch")? != "user" {
        return Err(invalid("prompt_role_mismatch"));
    }
    if let Some(role) = data_obj.get("role") {
        if role.as_str() != Some("user") {
            return Err(invalid("prompt_role_mismatch"));
        }
    }
    let session_id = require_string(data_obj, "sessionID", "session_mismatch")?;
    if session_id != session.id {
        return Err(invalid("session_mismatch"));
    }
    Ok(OpenCodeTurn {
        session_id: session.id.clone(),
        id: id.to_owned(),
        id_is_message_id,
    })
}

/// Interpreta `GET /api/session/:id/message`, valida el único turno assistant y
/// comprueba `ModelResponse` y citas contra [`ApprovedAnalysis`].
pub fn interpret_messages_response(
    body: &[u8],
    turn: &OpenCodeTurn,
    approved: &ApprovedAnalysis,
) -> Result<OpenCodeValidatedResponse, RunnerError> {
    let root = parse_strict_json(body, OPENCODE_HTTP_MAX_MESSAGES_RESPONSE_BYTES)?;
    let root_obj = as_object(&root, "invalid_messages_envelope")?;
    ensure_allowed_keys(root_obj, &["data", "cursor"], "invalid_messages_envelope")?;
    validate_cursor(root_obj.get("cursor"))?;
    let data = root_obj
        .get("data")
        .and_then(Value::as_array)
        .ok_or_else(|| invalid("invalid_messages_envelope"))?;
    if data.len() < MESSAGE_ORDER.len() {
        return Err(invalid("incomplete_messages"));
    }
    if data.len() > MESSAGE_ORDER.len() {
        return Err(invalid("extra_messages"));
    }

    let mut types = Vec::with_capacity(data.len());
    let mut ids = Vec::with_capacity(data.len());
    for item in data {
        let object = as_object(item, "invalid_message")?;
        let item_type = require_string(object, "type", "invalid_message_role")?;
        if !MESSAGE_ORDER.contains(&item_type) {
            return Err(invalid("invalid_message_role"));
        }
        types.push(item_type);
        let id = require_string(object, "id", "invalid_message_id")?;
        if !valid_opaque_id(id, "msg_") {
            return Err(invalid("invalid_message_id"));
        }
        if ids.contains(&id) {
            return Err(invalid("duplicate_message_id"));
        }
        ids.push(id);
    }
    if MESSAGE_ORDER
        .iter()
        .any(|expected| types.iter().filter(|item| *item == expected).count() > 1)
    {
        return Err(invalid("duplicate_message"));
    }
    if MESSAGE_ORDER
        .iter()
        .any(|expected| !types.iter().any(|item| item == expected))
    {
        return Err(invalid("incomplete_messages"));
    }
    if types != MESSAGE_ORDER {
        return Err(invalid("ambiguous_message_order"));
    }

    let idle = as_object(&data[0], "invalid_message")?;
    validate_common_fields(idle, "idle", "idle", turn)?;
    validate_idle(idle)?;

    let assistant = as_object(&data[1], "invalid_message")?;
    validate_common_fields(assistant, "assistant", "assistant", turn)?;
    let assistant_id = require_string(assistant, "id", "invalid_message_id")?;
    let (provider_id, model_id, assistant_text) = validate_assistant(assistant)?;

    let user = as_object(&data[2], "invalid_message")?;
    validate_common_fields(user, "user", "user", turn)?;
    let user_message_id = validate_user(user, turn)?;

    if assistant_text.len() > OPENCODE_HTTP_MAX_ASSISTANT_TEXT_BYTES {
        return Err(RunnerError::ResponseTooLarge {
            max: OPENCODE_HTTP_MAX_ASSISTANT_TEXT_BYTES,
        });
    }
    // El texto del asistente se valida primero con `serde_json` y se escanea
    // para rechazar claves duplicadas antes de delegar en `ApprovedAnalysis`.
    // Un JSON malformado se deja a `trace-analysis` para conservar su código
    // estático `invalid_response_json`.
    if serde_json::from_str::<Value>(&assistant_text).is_ok()
        && contains_duplicate_object_keys(assistant_text.as_bytes())
    {
        return Err(invalid("assistant_duplicate_json_key"));
    }
    let response = approved.validate_response_json(&assistant_text)?;
    let citations = response
        .findings
        .iter()
        .map(|finding| finding.evidence_ids.len())
        .sum();
    Ok(OpenCodeValidatedResponse {
        response,
        session_id: turn.session_id.clone(),
        turn_id: user_message_id.to_owned(),
        assistant_message_id: assistant_id.to_owned(),
        provider_id,
        model_id,
        citations,
        response_bytes: assistant_text.len(),
    })
}

fn validate_cursor(value: Option<&Value>) -> Result<(), RunnerError> {
    let cursor = value
        .and_then(Value::as_object)
        .ok_or_else(|| invalid("invalid_cursor"))?;
    ensure_allowed_keys(cursor, &["previous", "next"], "invalid_cursor")?;
    for key in ["previous", "next"] {
        match cursor.get(key) {
            Some(Value::String(text)) if text.len() <= 4096 => {}
            Some(Value::Null) => {}
            _ => return Err(invalid("invalid_cursor")),
        }
    }
    Ok(())
}

fn validate_common_fields(
    object: &Map<String, Value>,
    expected_type: &str,
    expected_role: &str,
    turn: &OpenCodeTurn,
) -> Result<(), RunnerError> {
    let allowed: &[&str] = match expected_type {
        "idle" => &[
            "id",
            "time",
            "type",
            "outcome",
            "error",
            "role",
            "sessionID",
        ],
        "assistant" => &[
            "id",
            "time",
            "type",
            "agent",
            "model",
            "content",
            "finish",
            "error",
            "role",
            "sessionID",
        ],
        "user" => &["id", "time", "type", "text", "files", "role", "sessionID"],
        _ => return Err(invalid("invalid_message_role")),
    };
    ensure_allowed_keys(object, allowed, "unexpected_message_field")?;
    if require_string(object, "type", "invalid_message_role")? != expected_type {
        return Err(invalid("invalid_message_role"));
    }
    if let Some(role) = object.get("role") {
        if role.as_str() != Some(expected_role) {
            return Err(invalid("wrong_message_role"));
        }
    }
    if let Some(session_id) = object.get("sessionID") {
        if session_id.as_str() != Some(turn.session_id.as_str()) {
            return Err(invalid("session_mismatch"));
        }
    }
    Ok(())
}

fn validate_idle(idle: &Map<String, Value>) -> Result<(), RunnerError> {
    validate_time(idle, false, "invalid_idle_time")?;
    let outcome = require_string(idle, "outcome", "idle_failed")?;
    if !SUPPORTED_IDLE_SUCCESS_OUTCOMES.contains(&outcome) {
        return Err(invalid("idle_failed"));
    }
    if let Some(error) = idle.get("error") {
        if !error.is_null() {
            return Err(invalid("idle_failed"));
        }
    }
    Ok(())
}

fn validate_user<'a>(
    user: &'a Map<String, Value>,
    turn: &OpenCodeTurn,
) -> Result<&'a str, RunnerError> {
    let id = require_string(user, "id", "invalid_message_id")?;
    if turn.id_is_message_id && id != turn.id {
        return Err(invalid("turn_mismatch"));
    }
    validate_time(user, false, "invalid_user_time")?;
    let text = require_string(user, "text", "invalid_user_message")?;
    if text.is_empty() {
        return Err(invalid("invalid_user_message"));
    }
    if let Some(files) = user.get("files") {
        let files = files
            .as_array()
            .ok_or_else(|| invalid("invalid_user_message"))?;
        if files.len() > MAX_SELECTED_IMAGES || files.iter().any(|item| !item.is_object()) {
            return Err(invalid("invalid_user_message"));
        }
    }
    Ok(id)
}

fn validate_assistant(
    assistant: &Map<String, Value>,
) -> Result<(String, String, String), RunnerError> {
    validate_time(assistant, true, "assistant_incomplete")?;
    if require_string(assistant, "agent", "agent_mismatch")? != OPENCODE_AGENT_ID {
        return Err(invalid("agent_mismatch"));
    }
    let model = assistant
        .get("model")
        .and_then(Value::as_object)
        .ok_or_else(|| invalid("invalid_assistant_model"))?;
    ensure_allowed_keys(
        model,
        &["id", "providerID", "variant"],
        "invalid_assistant_model",
    )?;
    let provider_id = require_string(model, "providerID", "invalid_assistant_model")?;
    let model_id = require_string(model, "id", "invalid_assistant_model")?;
    if !valid_model_component(provider_id, false) || !valid_model_component(model_id, true) {
        return Err(invalid("invalid_assistant_model"));
    }
    if let Some(variant) = model.get("variant") {
        let variant = variant
            .as_str()
            .ok_or_else(|| invalid("invalid_assistant_model"))?;
        if !valid_model_component(variant, false) {
            return Err(invalid("invalid_assistant_model"));
        }
    }

    let error_present = matches!(assistant.get("error"), Some(error) if !error.is_null());
    let finish = require_string(assistant, "finish", "assistant_incomplete")?;
    if error_present || finish == "error" || finish == "failed" {
        return Err(invalid("assistant_failed"));
    }
    if finish != "stop" {
        return Err(invalid("assistant_incomplete"));
    }

    let content = assistant
        .get("content")
        .and_then(Value::as_array)
        .ok_or_else(|| invalid("assistant_invalid_content"))?;
    if content.is_empty() {
        return Err(invalid("assistant_incomplete"));
    }
    if content.len() > OPENCODE_HTTP_MAX_ASSISTANT_PARTS {
        return Err(invalid("assistant_content_too_large"));
    }
    let mut text = String::new();
    for part in content {
        let part = as_object(part, "assistant_invalid_part")?;
        ensure_allowed_keys(part, &["type", "text"], "assistant_invalid_part")?;
        let part_type = require_string(part, "type", "assistant_invalid_part")?;
        if part_type != "text" {
            if part_type.to_ascii_lowercase().contains("tool") {
                return Err(invalid("assistant_tool_part"));
            }
            return Err(invalid("assistant_non_text_part"));
        }
        let part_text = require_string(part, "text", "assistant_invalid_part")?;
        if text.len().saturating_add(part_text.len()) > OPENCODE_HTTP_MAX_ASSISTANT_TEXT_BYTES {
            return Err(RunnerError::ResponseTooLarge {
                max: OPENCODE_HTTP_MAX_ASSISTANT_TEXT_BYTES,
            });
        }
        text.push_str(part_text);
    }
    if text.is_empty() {
        return Err(invalid("assistant_incomplete"));
    }
    Ok((provider_id.to_owned(), model_id.to_owned(), text))
}

fn validate_time(
    object: &Map<String, Value>,
    require_completed: bool,
    reason: &'static str,
) -> Result<(), RunnerError> {
    let time = object
        .get("time")
        .and_then(Value::as_object)
        .ok_or_else(|| invalid(reason))?;
    let allowed: &[&str] = if require_completed {
        &["created", "completed"]
    } else {
        &["created"]
    };
    ensure_allowed_keys(time, allowed, reason)?;
    let created = time
        .get("created")
        .and_then(Value::as_u64)
        .ok_or_else(|| invalid(reason))?;
    if require_completed {
        let completed = time
            .get("completed")
            .and_then(Value::as_u64)
            .ok_or_else(|| invalid(reason))?;
        if completed < created {
            return Err(invalid(reason));
        }
    }
    Ok(())
}

fn valid_opaque_id(value: &str, prefix: &str) -> bool {
    if value.len() <= prefix.len()
        || value.len() > MAX_OPAQUE_ID_CHARS
        || !value.starts_with(prefix)
        || !value.is_ascii()
    {
        return false;
    }
    value.as_bytes()[prefix.len()..]
        .iter()
        .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'_' | b'-'))
}

fn invalid(reason: &'static str) -> RunnerError {
    RunnerError::OpenCodeResponseInvalid { reason }
}

fn as_object<'a>(
    value: &'a Value,
    reason: &'static str,
) -> Result<&'a Map<String, Value>, RunnerError> {
    value.as_object().ok_or_else(|| invalid(reason))
}

fn require_string<'a>(
    object: &'a Map<String, Value>,
    key: &str,
    reason: &'static str,
) -> Result<&'a str, RunnerError> {
    object
        .get(key)
        .and_then(Value::as_str)
        .ok_or_else(|| invalid(reason))
}

fn ensure_allowed_keys(
    object: &Map<String, Value>,
    allowed: &[&str],
    reason: &'static str,
) -> Result<(), RunnerError> {
    if object.keys().any(|key| !allowed.contains(&key.as_str())) {
        return Err(invalid(reason));
    }
    Ok(())
}

pub(crate) fn parse_strict_json(body: &[u8], max_bytes: usize) -> Result<Value, RunnerError> {
    if body.len() > max_bytes {
        return Err(RunnerError::ResponseTooLarge { max: max_bytes });
    }
    let value: Value = serde_json::from_slice(body).map_err(|_| invalid("invalid_json"))?;
    if contains_duplicate_object_keys(body) {
        return Err(invalid("invalid_json"));
    }
    Ok(value)
}

/// Escanea un JSON ya validado por `serde_json` y detecta claves repetidas en
/// cualquier objeto, comparando las claves ya decodificadas (incluidos escapes
/// `\uXXXX`). El recorrido es lineal en bytes y la profundidad ya está acotada
/// por el límite de recursión de `serde_json`.
fn contains_duplicate_object_keys(bytes: &[u8]) -> bool {
    let mut position = 0;
    scan_json_value(bytes, &mut position, 0).unwrap_or(false)
}

fn scan_json_value(bytes: &[u8], position: &mut usize, depth: usize) -> Option<bool> {
    if depth > 512 {
        return None;
    }
    skip_json_whitespace(bytes, position);
    match *bytes.get(*position)? {
        b'{' => {
            *position += 1;
            skip_json_whitespace(bytes, position);
            if *bytes.get(*position)? == b'}' {
                *position += 1;
                return Some(false);
            }
            let mut keys = HashSet::new();
            loop {
                skip_json_whitespace(bytes, position);
                let key = decode_json_string(bytes, position)?;
                if !keys.insert(key) {
                    return Some(true);
                }
                skip_json_whitespace(bytes, position);
                if *bytes.get(*position)? != b':' {
                    return None;
                }
                *position += 1;
                if scan_json_value(bytes, position, depth + 1)? {
                    return Some(true);
                }
                skip_json_whitespace(bytes, position);
                match *bytes.get(*position)? {
                    b',' => *position += 1,
                    b'}' => {
                        *position += 1;
                        return Some(false);
                    }
                    _ => return None,
                }
            }
        }
        b'[' => {
            *position += 1;
            skip_json_whitespace(bytes, position);
            if *bytes.get(*position)? == b']' {
                *position += 1;
                return Some(false);
            }
            loop {
                if scan_json_value(bytes, position, depth + 1)? {
                    return Some(true);
                }
                skip_json_whitespace(bytes, position);
                match *bytes.get(*position)? {
                    b',' => *position += 1,
                    b']' => {
                        *position += 1;
                        return Some(false);
                    }
                    _ => return None,
                }
            }
        }
        b'"' => {
            skip_json_string(bytes, position)?;
            Some(false)
        }
        _ => {
            advance_json_scalar(bytes, position);
            Some(false)
        }
    }
}

fn skip_json_whitespace(bytes: &[u8], position: &mut usize) {
    while matches!(bytes.get(*position), Some(b' ' | b'\t' | b'\r' | b'\n')) {
        *position += 1;
    }
}

fn skip_json_string(bytes: &[u8], position: &mut usize) -> Option<()> {
    if *bytes.get(*position)? != b'"' {
        return None;
    }
    *position += 1;
    while let Some(&byte) = bytes.get(*position) {
        *position += 1;
        if byte == b'\\' {
            // La cadena ya fue validada por `serde_json`: se omite el byte
            // escapado (o la `u` de `\uXXXX`; los dígitos restantes se recorren
            // como bytes ordinarios hasta la comilla de cierre).
            *position += 1;
        } else if byte == b'"' {
            return Some(());
        }
    }
    None
}

fn decode_json_string(bytes: &[u8], position: &mut usize) -> Option<String> {
    let start = *position;
    if *bytes.get(start)? != b'"' {
        return None;
    }
    skip_json_string(bytes, position)?;
    let token = bytes.get(start..*position)?;
    serde_json::from_slice::<String>(token).ok()
}

fn advance_json_scalar(bytes: &[u8], position: &mut usize) {
    while let Some(&byte) = bytes.get(*position) {
        if matches!(byte, b',' | b']' | b'}' | b' ' | b'\t' | b'\r' | b'\n') {
            break;
        }
        *position += 1;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn strict_json_rejects_duplicate_keys_and_trailing_data_without_leaking() {
        let error = parse_strict_json(
            br#"{"data":{"id":"ses_uno"},"data":{"id":"ses_dos"}}"#,
            64 * 1024,
        )
        .expect_err("clave duplicada");
        assert_eq!(error.code(), "opencode_response_invalid");
        assert!(!format!("{error} {error:?}").contains("ses_"));

        let error =
            parse_strict_json(br#"{"data":{}} tail"#, 64 * 1024).expect_err("contenido posterior");
        assert_eq!(error.code(), "opencode_response_invalid");

        let error =
            parse_strict_json(&vec![b' '; 64 * 1024 + 1], 64 * 1024).expect_err("cuerpo excesivo");
        assert_eq!(error, RunnerError::ResponseTooLarge { max: 64 * 1024 });
    }

    #[test]
    fn duplicate_key_scanner_handles_escapes_scopes_and_string_contents() {
        for duplicate in [
            r#"{"a":1,"a":2}"#,
            r#"{"a":{"b":1,"b":2}}"#,
            r#"{"\u0061":1,"a":2}"#,
            r#"{"ñ":1,"\u00f1":2}"#,
            r#"{"a\"b":1,"a\"b":2}"#,
            r#"[{"k":1},{"k":2,"k":3}]"#,
            r#"{"x":"texto","arr":[1,{"z":1,"z":2}]}"#,
        ] {
            let parsed: Value = serde_json::from_str(duplicate).expect("JSON sintáctico válido");
            let _ = parsed;
            assert!(
                contains_duplicate_object_keys(duplicate.as_bytes()),
                "no detectó duplicado en {duplicate}"
            );
            assert!(parse_strict_json(duplicate.as_bytes(), 1024).is_err());
        }

        for valid in [
            r#"{"a":1,"b":{"a":2}}"#,
            r#"{"a":[{"k":1},{"k":2}]}"#,
            r#"{"x":"{\"a\":1,\"a\":2}","y":1}"#,
            r#"{"a\"b":1,"c\"d":2}"#,
            r#"{"a":null,"b":true,"c":false,"d":-1.5e3,"e":[],"f":{}}"#,
            r#"[[],{},"texto]{}[",123,true]"#,
        ] {
            assert!(
                !contains_duplicate_object_keys(valid.as_bytes()),
                "falso duplicado en {valid}"
            );
            assert!(parse_strict_json(valid.as_bytes(), 1024).is_ok());
        }
    }

    #[test]
    fn opaque_ids_are_strict_and_do_not_echo_in_debug() {
        for valid in ["ses_a", "ses_ABC-123", "msg_2bf4c9298001fFz4STmrpCNc7A"] {
            assert!(valid_opaque_id(valid, &valid[..4]));
        }
        for invalid in [
            "",
            "ses_",
            "ses_a b",
            "msg_ñ",
            "otro_123",
            &format!("ses_{}", "a".repeat(130)),
        ] {
            assert!(!valid_opaque_id(
                invalid,
                if invalid.starts_with("msg_") {
                    "msg_"
                } else {
                    "ses_"
                }
            ));
        }
        let session = OpenCodeSession {
            id: "ses_secreto".to_owned(),
        };
        let debug = format!("{session:?}");
        assert!(!debug.contains("ses_secreto"));
    }

    #[test]
    fn idle_outcome_rejects_failures_and_errors() {
        let idle = |object: Value| object.as_object().expect("objeto").clone();
        assert!(validate_idle(&idle(serde_json::json!({
            "id": "msg_idle",
            "time": {"created": 1},
            "type": "idle",
            "outcome": "succeeded"
        })))
        .is_ok());
        for outcome in ["failed", "interrupted", "aborted", "cancelled", "unknown"] {
            let error = validate_idle(&idle(serde_json::json!({
                "id": "msg_idle",
                "time": {"created": 1},
                "type": "idle",
                "outcome": outcome
            })))
            .expect_err("outcome fallido");
            assert!(matches!(
                error,
                RunnerError::OpenCodeResponseInvalid {
                    reason: "idle_failed"
                }
            ));
        }
        let error = validate_idle(&idle(serde_json::json!({
            "id": "msg_idle",
            "time": {"created": 1},
            "type": "idle",
            "outcome": "succeeded",
            "error": {"type": "provider", "message": "SECRETO"}
        })))
        .expect_err("error presente");
        assert!(matches!(
            error,
            RunnerError::OpenCodeResponseInvalid {
                reason: "idle_failed"
            }
        ));
    }

    #[test]
    fn assistant_rejects_tool_parts_incomplete_failed_and_excess() {
        let assistant = |content: Value, finish: &str, error: Option<Value>| {
            let mut object = serde_json::json!({
                "id": "msg_assistant",
                "time": {"created": 1, "completed": 2},
                "type": "assistant",
                "agent": "trace-analysis",
                "model": {"id": "poc-model", "providerID": "poc-local", "variant": "default"},
                "content": content,
                "finish": finish,
            });
            if let Some(error) = error {
                object["error"] = error;
            }
            object.as_object().expect("objeto").clone()
        };
        let valid = assistant(
            serde_json::json!([{"type": "text", "text": "{}"}]),
            "stop",
            None,
        );
        assert!(validate_assistant(&valid).is_ok());

        let tool = assistant(
            serde_json::json!([{"type": "tool", "text": "x"}]),
            "stop",
            None,
        );
        assert!(matches!(
            validate_assistant(&tool),
            Err(RunnerError::OpenCodeResponseInvalid {
                reason: "assistant_tool_part"
            })
        ));
        let unknown_part = assistant(
            serde_json::json!([{"type": "reasoning", "text": "x"}]),
            "stop",
            None,
        );
        assert!(matches!(
            validate_assistant(&unknown_part),
            Err(RunnerError::OpenCodeResponseInvalid {
                reason: "assistant_non_text_part"
            })
        ));
        let failed = assistant(
            serde_json::json!([{"type": "text", "text": "{}"}]),
            "error",
            Some(serde_json::json!({"type": "provider"})),
        );
        assert!(matches!(
            validate_assistant(&failed),
            Err(RunnerError::OpenCodeResponseInvalid {
                reason: "assistant_failed"
            })
        ));
        let incomplete = assistant(
            serde_json::json!([{"type": "text", "text": "{}"}]),
            "length",
            None,
        );
        assert!(matches!(
            validate_assistant(&incomplete),
            Err(RunnerError::OpenCodeResponseInvalid {
                reason: "assistant_incomplete"
            })
        ));
        let empty = assistant(serde_json::json!([]), "stop", None);
        assert!(matches!(
            validate_assistant(&empty),
            Err(RunnerError::OpenCodeResponseInvalid {
                reason: "assistant_incomplete"
            })
        ));
        let mut too_many_parts = Vec::new();
        for _ in 0..=OPENCODE_HTTP_MAX_ASSISTANT_PARTS {
            too_many_parts.push(serde_json::json!({"type": "text", "text": "x"}));
        }
        let too_many = assistant(Value::Array(too_many_parts), "stop", None);
        assert!(matches!(
            validate_assistant(&too_many),
            Err(RunnerError::OpenCodeResponseInvalid {
                reason: "assistant_content_too_large"
            })
        ));
        let huge_text = "x".repeat(OPENCODE_HTTP_MAX_ASSISTANT_TEXT_BYTES + 1);
        let too_large = assistant(
            serde_json::json!([{"type": "text", "text": huge_text}]),
            "stop",
            None,
        );
        assert_eq!(
            validate_assistant(&too_large).expect_err("texto excesivo"),
            RunnerError::ResponseTooLarge {
                max: OPENCODE_HTTP_MAX_ASSISTANT_TEXT_BYTES
            }
        );
    }
}
