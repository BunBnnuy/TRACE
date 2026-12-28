//! Anonimización defensiva de mensajes antes de crear datos de salida.
//!
//! La anonimización es obligatoria y se aplica siempre antes de recortar el
//! mensaje. Sustituye secretos, URL, rutas, correos, direcciones IP y valores
//! asociados a claves sensibles o identificativas por marcadores estáticos.
//! Es una defensa por patrones: no sustituye la exclusión de datos sensibles
//! en el punto de captura.

use serde::{Deserialize, Serialize};

/// Marcador para secretos y credenciales detectados.
pub const REDACTED: &str = "[REDACTADO]";
/// Marcador para URL completas.
pub const REDACTED_URL: &str = "[URL]";
/// Marcador para rutas de archivo o sistema.
pub const REDACTED_PATH: &str = "[RUTA]";
/// Marcador para direcciones de correo.
pub const REDACTED_EMAIL: &str = "[EMAIL]";
/// Marcador para direcciones IP y otros identificadores de red.
pub const REDACTED_IP: &str = "[IP]";
/// Marcador para valores de claves identificativas (usuario, host, etc.).
pub const REDACTED_IDENTITY: &str = "[DATO]";

/// Resultado de anonimizar y acotar un mensaje.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SanitizedMessage {
    /// Texto final anonimizado, normalizado y acotado.
    pub text: String,
    /// `true` si se aplicó alguna sustitución de anonimización.
    pub anonymized: bool,
    /// `true` si el texto se recortó para no superar `max_chars`.
    pub truncated: bool,
}

/// Anonimiza, normaliza y acota un mensaje crudo.
///
/// - Primero se normalizan espacios y se eliminan caracteres de control y
///   formato bidireccional; así no pueden separar un patrón sensible para
///   reconstruirlo después.
/// - Después se aplican, en orden, URL, correos, rutas, IP, tokens conocidos,
///   credenciales de autenticación y asignaciones con claves sensibles o
///   identificativas. Las cabeceras (`Authorization`, `Cookie`,
///   `Set-Cookie`, etc.) consumen el resto de la línea.
/// - La anonimización ocurre antes del recorte para no exponer fragmentos de
///   un patrón sensible que quedaría por debajo del umbral de detección.
/// - Solo se reconocen como ya anonimizados los valores que son exactamente
///   un marcador; un prefijo con texto adicional se vuelve a redactar.
/// - Si `max_chars` es cero devuelve un texto vacío.
/// - La función es idempotente sobre sus propias salidas (sin contar el
///   recorte, que ya no aplica en la segunda pasada).
///
/// Es una defensa por patrones: no sustituye la exclusión de secretos en el
/// punto de captura ni pretende detectar cualquier dato personal imaginable.
pub fn sanitize_message(raw: &str, max_chars: usize) -> SanitizedMessage {
    if max_chars == 0 {
        return SanitizedMessage {
            text: String::new(),
            anonymized: false,
            truncated: !raw.is_empty(),
        };
    }

    let mut anonymized = false;
    // Se normaliza antes de detectar para que caracteres de control o formato
    // no puedan separar un patrón sensible y reconstruirlo después.
    let mut current = normalize_and_strip(raw);
    let text = if contains_ascii_case_insensitive(&current, "PRIVATE KEY-----") {
        anonymized = true;
        REDACTED.to_owned()
    } else {
        let passes: [fn(&str, usize) -> Option<Found>; 7] = [
            find_next_url,
            find_next_email,
            find_next_path,
            find_next_ip,
            find_next_known_token,
            find_next_auth_credential,
            find_next_sensitive_assignment,
        ];
        for pass in passes {
            let (next, changed) = replace_matches(&current, pass);
            if changed {
                anonymized = true;
                current = next;
            }
        }
        current
    };

    let (text, truncated) = truncate_chars(&text, max_chars);
    SanitizedMessage {
        text,
        anonymized,
        truncated,
    }
}

type Found = (usize, usize, &'static str);

fn contains_ascii_case_insensitive(haystack: &str, needle: &str) -> bool {
    let needle = needle.as_bytes();
    if needle.is_empty() {
        return true;
    }
    haystack
        .as_bytes()
        .windows(needle.len())
        .any(|window| window.eq_ignore_ascii_case(needle))
}

fn replace_matches(input: &str, finder: fn(&str, usize) -> Option<Found>) -> (String, bool) {
    let mut output = String::with_capacity(input.len());
    let mut cursor = 0usize;
    let mut changed = false;
    loop {
        match finder(input, cursor) {
            Some((start, end, replacement)) => {
                if start < cursor
                    || end <= start
                    || end > input.len()
                    || !input.is_char_boundary(start)
                    || !input.is_char_boundary(end)
                {
                    output.push_str(&input[cursor..]);
                    break;
                }
                output.push_str(&input[cursor..start]);
                output.push_str(replacement);
                cursor = end;
                changed = true;
                if cursor >= input.len() {
                    break;
                }
            }
            None => {
                output.push_str(&input[cursor..]);
                break;
            }
        }
    }
    if changed {
        (output, true)
    } else {
        (input.to_owned(), false)
    }
}

fn normalize_and_strip(input: &str) -> String {
    let mut output = String::with_capacity(input.len());
    let mut pending_space = false;
    for ch in input.chars() {
        if ch.is_whitespace() {
            if !output.is_empty() {
                pending_space = true;
            }
            continue;
        }
        if ch.is_control() || is_unsafe_format_char(ch) {
            continue;
        }
        if pending_space {
            output.push(' ');
            pending_space = false;
        }
        output.push(ch);
    }
    output
}

fn is_unsafe_format_char(ch: char) -> bool {
    matches!(
        ch as u32,
        0x00AD
            | 0x061C
            | 0x200B..=0x200F
            | 0x202A..=0x202E
            | 0x2060..=0x206F
            | 0xFEFF
    )
}

fn truncate_chars(text: &str, max_chars: usize) -> (String, bool) {
    if max_chars == 0 {
        return (String::new(), !text.is_empty());
    }
    if text.chars().count() <= max_chars {
        return (text.to_owned(), false);
    }
    let mut output: String = text.chars().take(max_chars - 1).collect();
    output.push('.');
    (output, true)
}

fn is_token_byte(byte: u8) -> bool {
    byte.is_ascii_alphanumeric() || byte == b'_' || byte == b'-'
}

fn is_hspace(byte: u8) -> bool {
    byte == b' ' || byte == b'\t'
}

fn is_url_delim(byte: u8) -> bool {
    byte.is_ascii_whitespace() || matches!(byte, b'"' | b'\'' | b'`' | b'<' | b'>')
}

fn find_next_url(input: &str, from: usize) -> Option<Found> {
    let bytes = input.as_bytes();
    let len = bytes.len();
    let mut p = from;
    while p + 3 <= len {
        if &bytes[p..p + 3] == b"://" {
            let mut start = p;
            while start > from {
                let previous = bytes[start - 1];
                if previous.is_ascii_alphanumeric() || matches!(previous, b'+' | b'-' | b'.') {
                    start -= 1;
                } else {
                    break;
                }
            }
            if start < p && bytes[start].is_ascii_alphabetic() {
                let mut end = p + 3;
                while end < len && !is_url_delim(bytes[end]) {
                    end += 1;
                }
                while end > p + 3
                    && matches!(
                        bytes[end - 1],
                        b'.' | b',' | b';' | b':' | b'!' | b'?' | b')' | b']' | b'}'
                    )
                {
                    end -= 1;
                }
                if end > p + 3 {
                    return Some((start, end, REDACTED_URL));
                }
            }
        }
        p += 1;
    }
    None
}

fn is_email_local_byte(byte: u8) -> bool {
    byte.is_ascii_alphanumeric() || matches!(byte, b'.' | b'_' | b'%' | b'+' | b'-')
}

fn find_next_email(input: &str, from: usize) -> Option<Found> {
    let bytes = input.as_bytes();
    let len = bytes.len();
    let mut search = from;
    while search < len {
        let relative = input[search..].find('@')?;
        let at = search + relative;
        let mut start = at;
        while start > from && is_email_local_byte(bytes[start - 1]) {
            start -= 1;
        }
        let local = &bytes[start..at];
        if !local.is_empty()
            && local.first() != Some(&b'.')
            && local.last() != Some(&b'.')
            && !local.windows(2).any(|pair| pair == b"..")
            && local.iter().any(u8::is_ascii_alphanumeric)
        {
            let mut end = at + 1;
            while end < len
                && (bytes[end].is_ascii_alphanumeric() || matches!(bytes[end], b'-' | b'.'))
            {
                end += 1;
            }
            while end > at + 1 && bytes[end - 1] == b'.' {
                end -= 1;
            }
            let domain = &bytes[at + 1..end];
            if valid_email_domain(domain) {
                return Some((start, end, REDACTED_EMAIL));
            }
        }
        search = at + 1;
    }
    None
}

fn valid_email_domain(domain: &[u8]) -> bool {
    if domain.is_empty() || !domain.contains(&b'.') {
        return false;
    }
    let mut last_label = &b""[..];
    for label in domain.split(|&byte| byte == b'.') {
        if label.is_empty() || label.first() == Some(&b'-') || label.last() == Some(&b'-') {
            return false;
        }
        if !label
            .iter()
            .all(|byte| byte.is_ascii_alphanumeric() || *byte == b'-')
        {
            return false;
        }
        last_label = label;
    }
    last_label.len() >= 2 && last_label.iter().all(u8::is_ascii_alphabetic)
}

fn is_path_word_byte(byte: u8) -> bool {
    byte.is_ascii_alphanumeric() || matches!(byte, b'_' | b'.' | b'-')
}

fn is_path_hard_delim(byte: u8) -> bool {
    byte.is_ascii_whitespace()
        || matches!(
            byte,
            b'"' | b'\'' | b'`' | b'<' | b'>' | b'|' | b'?' | b'*' | b',' | b';' | b'&' | b'='
        )
}

fn is_path_trim_punct(byte: u8) -> bool {
    matches!(
        byte,
        b'.' | b',' | b';' | b':' | b'!' | b'?' | b')' | b']' | b'}'
    )
}

fn starts_new_path(segment: &str) -> bool {
    let bytes = segment.as_bytes();
    if bytes
        .first()
        .is_some_and(|byte| matches!(byte, b'/' | b'\\' | b'~' | b'.'))
    {
        return true;
    }
    bytes.len() >= 3
        && bytes[0].is_ascii_alphabetic()
        && bytes[1] == b':'
        && matches!(bytes[2], b'\\' | b'/')
}

fn scan_path_end(input: &str, start: usize) -> usize {
    let bytes = input.as_bytes();
    let len = bytes.len();
    let mut end = start;
    while end < len && !is_path_hard_delim(bytes[end]) {
        end += 1;
    }
    let initial = &bytes[start..end];
    let prefers_backslash = initial.contains(&b'\\');
    let prefers_forward = initial.contains(&b'/');
    loop {
        let mut probe = end;
        while probe < len && bytes[probe] == b' ' {
            probe += 1;
        }
        if probe == end || probe >= len {
            break;
        }
        let segment_start = probe;
        let mut segment_end = probe;
        while segment_end < len && !is_path_hard_delim(bytes[segment_end]) {
            segment_end += 1;
        }
        if segment_end == segment_start {
            break;
        }
        let segment = &input[segment_start..segment_end];
        if starts_new_path(segment) {
            break;
        }
        let has_backslash = segment.as_bytes().contains(&b'\\');
        let has_forward = segment.as_bytes().contains(&b'/');
        let continues_path =
            (prefers_backslash && has_backslash) || (prefers_forward && has_forward);
        if continues_path {
            end = segment_end;
        } else {
            break;
        }
    }
    while end > start && is_path_trim_punct(bytes[end - 1]) {
        end -= 1;
    }
    end
}

fn find_next_path(input: &str, from: usize) -> Option<Found> {
    let bytes = input.as_bytes();
    let len = bytes.len();
    let mut p = from;
    while p < len {
        let byte = bytes[p];
        let boundary = p == 0 || !is_path_word_byte(bytes[p - 1]);

        // Unidad Windows: C:\... o C:/...
        if boundary
            && byte.is_ascii_alphabetic()
            && p + 2 < len
            && bytes[p + 1] == b':'
            && matches!(bytes[p + 2], b'\\' | b'/')
        {
            let end = scan_path_end(input, p);
            if end > p + 2 {
                return Some((p, end, REDACTED_PATH));
            }
        }

        // UNC o prefijo de dos barras invertidas.
        if boundary && byte == b'\\' && p + 1 < len && bytes[p + 1] == b'\\' {
            let end = scan_path_end(input, p);
            if end > p + 2 {
                return Some((p, end, REDACTED_PATH));
            }
        }

        // Ruta enraizada sin unidad: \Users\...
        if boundary && byte == b'\\' && p + 1 < len && !is_path_hard_delim(bytes[p + 1]) {
            let end = scan_path_end(input, p);
            if end > p + 2 && bytes[p + 1..end].contains(&b'\\') {
                return Some((p, end, REDACTED_PATH));
            }
        }

        // Perfil abreviado: ~\... o ~/...
        if boundary && byte == b'~' && p + 2 < len && matches!(bytes[p + 1], b'\\' | b'/') {
            let end = scan_path_end(input, p);
            if end > p + 2 {
                return Some((p, end, REDACTED_PATH));
            }
        }

        // Ruta absoluta POSIX.
        if boundary
            && byte == b'/'
            && p + 1 < len
            && bytes[p + 1] != b'/'
            && (bytes[p + 1].is_ascii_alphanumeric() || matches!(bytes[p + 1], b'.' | b'~' | b'_'))
        {
            let end = scan_path_end(input, p);
            if end > p + 1 {
                return Some((p, end, REDACTED_PATH));
            }
        }

        // Tokens relativos con barra invertida o perfiles relativos conocidos.
        if boundary && (byte.is_ascii_alphanumeric() || matches!(byte, b'_' | b'.')) {
            let mut q = p;
            while q < len && !is_path_hard_delim(bytes[q]) {
                q += 1;
            }
            if q > p {
                let token = &input[p..q];
                let has_backslash = token.as_bytes().contains(&b'\\');
                let lowered = token.to_ascii_lowercase();
                let forward_sensitive = token.as_bytes().contains(&b'/')
                    && (token.starts_with("./")
                        || token.starts_with("../")
                        || lowered.contains("users/")
                        || lowered.contains("home/"));
                if has_backslash || forward_sensitive {
                    let mut end = q;
                    while end > p && is_path_trim_punct(bytes[end - 1]) {
                        end -= 1;
                    }
                    if end > p + 1 {
                        return Some((p, end, REDACTED_PATH));
                    }
                }
                p = q;
                continue;
            }
        }
        p += 1;
    }
    None
}

fn is_ip_token_byte(byte: u8) -> bool {
    byte.is_ascii_alphanumeric() || matches!(byte, b':' | b'.' | b'%' | b'_')
}

fn is_ip_prev_byte(byte: u8) -> bool {
    byte.is_ascii_alphanumeric() || matches!(byte, b'.' | b':')
}

fn find_next_ip(input: &str, from: usize) -> Option<Found> {
    let bytes = input.as_bytes();
    let len = bytes.len();
    let mut p = from;
    while p < len {
        let byte = bytes[p];
        let boundary = p == 0 || !is_ip_prev_byte(bytes[p - 1]);
        if boundary && (byte.is_ascii_hexdigit() || byte == b':') {
            let mut q = p;
            while q < len && is_ip_token_byte(bytes[q]) {
                q += 1;
            }
            let mut core_end = q;
            while core_end > p && bytes[core_end - 1] == b'.' {
                core_end -= 1;
            }
            if core_end > p && is_ip_candidate(&input[p..core_end]) {
                return Some((p, core_end, REDACTED_IP));
            }
            if q > p {
                p = q;
                continue;
            }
        }
        p += 1;
    }
    None
}

fn is_ip_candidate(token: &str) -> bool {
    if is_ipv4(token) {
        return true;
    }
    if let Some((host, port)) = token.split_once(':') {
        if !port.is_empty()
            && port.bytes().all(|byte| byte.is_ascii_digit())
            && port.len() <= 5
            && is_ipv4(host)
        {
            return true;
        }
    }
    if let Some(host) = token.strip_suffix(':') {
        if is_ipv4(host) {
            return true;
        }
    }
    is_ipv6_or_mac(token)
}

fn is_ipv4(token: &str) -> bool {
    let mut parts = token.split('.');
    let mut count = 0usize;
    for part in parts.by_ref() {
        count += 1;
        if count > 4 || part.is_empty() || part.len() > 3 {
            return false;
        }
        if part.len() > 1 && part.starts_with('0') {
            return false;
        }
        if !part.bytes().all(|byte| byte.is_ascii_digit()) {
            return false;
        }
        match part.parse::<u16>() {
            Ok(value) if value <= 255 => {}
            _ => return false,
        }
    }
    count == 4
}

fn is_ipv6_or_mac(token: &str) -> bool {
    if !token.contains(':') {
        return false;
    }
    let address = token.split('%').next().unwrap_or(token);
    let colons = address.chars().filter(|ch| *ch == ':').count();
    let all_ipv6_chars = address
        .bytes()
        .all(|byte| byte.is_ascii_hexdigit() || matches!(byte, b':' | b'.'));
    if all_ipv6_chars
        && address.bytes().any(|byte| byte.is_ascii_hexdigit())
        && (address.contains("::") || colons == 7)
    {
        return true;
    }
    if !token.contains('%') && colons == 5 {
        let groups: Vec<&str> = address.split(':').collect();
        return groups.len() == 6
            && groups.iter().all(|group| {
                group.len() == 2 && group.bytes().all(|byte| byte.is_ascii_hexdigit())
            });
    }
    false
}

fn find_next_known_token(input: &str, from: usize) -> Option<Found> {
    if let Some(found) = find_next_jwt(input, from) {
        // Se compara con el siguiente token con prefijo para respetar el orden.
        if let Some(other) = find_next_prefixed_token(input, from) {
            if other.0 < found.0 {
                return Some(other);
            }
        }
        return Some(found);
    }
    find_next_prefixed_token(input, from)
}

fn find_next_jwt(input: &str, from: usize) -> Option<Found> {
    let bytes = input.as_bytes();
    let len = bytes.len();
    let mut p = from;
    while p + 3 <= len {
        if &bytes[p..p + 3] == b"eyJ" && (p == 0 || !is_token_byte(bytes[p - 1])) {
            let mut q = p;
            let mut dots = 0usize;
            while q < len {
                let byte = bytes[q];
                if is_token_byte(byte) {
                    q += 1;
                } else if byte == b'.' {
                    dots += 1;
                    q += 1;
                } else {
                    break;
                }
            }
            if q - p >= 30 && dots >= 2 {
                return Some((p, q, REDACTED));
            }
        }
        p += 1;
    }
    None
}

fn find_next_prefixed_token(input: &str, from: usize) -> Option<Found> {
    let bytes = input.as_bytes();
    let len = bytes.len();
    let mut p = from;
    while p < len {
        if !is_token_byte(bytes[p]) {
            p += 1;
            continue;
        }
        if p > 0 && is_token_byte(bytes[p - 1]) {
            p += 1;
            continue;
        }
        let start = p;
        while p < len && is_token_byte(bytes[p]) {
            p += 1;
        }
        if looks_like_prefixed_token(&input[start..p]) {
            return Some((start, p, REDACTED));
        }
    }
    None
}

fn looks_like_prefixed_token(token: &str) -> bool {
    if token.len() < 12 {
        return false;
    }
    let old_github = ["ghp_", "gho_", "ghu_", "ghs_", "ghr_"]
        .iter()
        .any(|prefix| token.starts_with(prefix));
    if old_github && token.len() >= 20 {
        return true;
    }
    if token.starts_with("github_pat_") && token.len() >= 25 {
        return true;
    }
    if token.starts_with("sk-") && token.len() >= 16 {
        return true;
    }
    if ["sk_live_", "sk_test_", "rk_live_"]
        .iter()
        .any(|prefix| token.starts_with(prefix))
        && token.len() >= 20
    {
        return true;
    }
    if ["xoxb-", "xoxp-", "xoxa-", "xoxr-", "xoxs-"]
        .iter()
        .any(|prefix| token.starts_with(prefix))
        && token.len() >= 16
    {
        return true;
    }
    if token.starts_with("glpat-") && token.len() >= 20 {
        return true;
    }
    if token.starts_with("npm_") && token.len() >= 20 {
        return true;
    }
    if token.starts_with("AIza") && token.len() >= 30 {
        return true;
    }
    if (token.starts_with("AKIA") || token.starts_with("ASIA")) && token.len() == 20 {
        let rest = &token[4..];
        if rest
            .bytes()
            .all(|byte| byte.is_ascii_uppercase() || byte.is_ascii_digit())
        {
            return true;
        }
    }
    false
}

fn is_auth_delim(byte: u8) -> bool {
    // No se incluyen cierres como `]`: el candidato debe consumirse completo
    // para que un marcador literal no deje una cola potencialmente sensible.
    byte.is_ascii_whitespace() || matches!(byte, b'"' | b'\'' | b'`' | b',' | b';' | b'&')
}

fn find_next_auth_credential(input: &str, from: usize) -> Option<Found> {
    let bytes = input.as_bytes();
    let len = bytes.len();
    let mut p = from;
    while p < len {
        if p == 0 || !is_token_byte(bytes[p - 1]) {
            for scheme in ["negotiate", "bearer", "basic", "token"] {
                let end = p + scheme.len();
                if end < len
                    && bytes[p..end].eq_ignore_ascii_case(scheme.as_bytes())
                    && matches!(bytes[end], b' ' | b'\t')
                {
                    let mut q = end;
                    while q < len && is_hspace(bytes[q]) {
                        q += 1;
                    }
                    if q < len && !is_auth_delim(bytes[q]) && q + 6 <= len {
                        let start = q;
                        while q < len && !is_auth_delim(bytes[q]) {
                            q += 1;
                        }
                        let candidate = &input[start..q];
                        if looks_like_auth_credential(scheme, candidate) {
                            return Some((p, q, REDACTED));
                        }
                    }
                }
            }
        }
        p += 1;
    }
    None
}

fn looks_like_auth_credential(scheme: &str, candidate: &str) -> bool {
    if candidate.len() < 6 {
        return false;
    }
    match scheme {
        "bearer" | "negotiate" => candidate.len() >= 6,
        "basic" | "token" => {
            if candidate.len() < 8 || !candidate.is_ascii() {
                return false;
            }
            let has_digit_or_symbol = candidate.bytes().any(|byte| {
                byte.is_ascii_digit() || matches!(byte, b'=' | b'+' | b'/' | b'_' | b'-' | b'.')
            });
            let has_upper = candidate.bytes().any(|byte| byte.is_ascii_uppercase());
            let has_lower = candidate.bytes().any(|byte| byte.is_ascii_lowercase());
            has_digit_or_symbol || (has_upper && has_lower && candidate.len() >= 12)
        }
        _ => false,
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum KeyClass {
    Header,
    Sensitive,
}

#[derive(Debug, Clone, Copy)]
struct KeyMatch {
    class: KeyClass,
    placeholder: &'static str,
}

fn is_key_byte(byte: u8) -> bool {
    byte.is_ascii_alphanumeric() || matches!(byte, b'_' | b'-' | b'.') || byte >= 0x80
}

fn is_assignment_value_delim(byte: u8) -> bool {
    // Los cierres `]`, `}` y `)` no delimitan el valor: un valor podría
    // empezar por un marcador entre corchetes y continuar con un secreto.
    byte.is_ascii_whitespace()
        || matches!(
            byte,
            b',' | b';' | b'&' | b'"' | b'\'' | b'<' | b'>' | b'`' | b'|' | b'#'
        )
}

fn is_only_placeholder(value: &str) -> bool {
    let value = value.trim();
    [
        REDACTED,
        REDACTED_URL,
        REDACTED_PATH,
        REDACTED_EMAIL,
        REDACTED_IP,
        REDACTED_IDENTITY,
    ]
    .contains(&value)
}

fn end_of_line(input: &str, from: usize) -> usize {
    let bytes = input.as_bytes();
    let mut end = from;
    while end < bytes.len() && !matches!(bytes[end], b'\n' | b'\r') {
        end += 1;
    }
    end
}

fn find_next_sensitive_assignment(input: &str, from: usize) -> Option<Found> {
    let bytes = input.as_bytes();
    let len = bytes.len();
    let mut scan = from;
    while scan < len {
        let byte = bytes[scan];
        if byte != b'=' && byte != b':' {
            scan += 1;
            continue;
        }
        let separator = scan;
        let mut key_end = separator;
        while key_end > from && is_hspace(bytes[key_end - 1]) {
            key_end -= 1;
        }
        if key_end == from {
            scan += 1;
            continue;
        }
        if matches!(bytes[key_end - 1], b'"' | b'\'') {
            key_end -= 1;
        }
        let mut key_start = key_end;
        while key_start > from && is_key_byte(bytes[key_start - 1]) {
            key_start -= 1;
        }
        if key_start == key_end {
            scan += 1;
            continue;
        }
        let key = &input[key_start..key_end];
        let Some(key_match) = classify_key(key) else {
            scan += 1;
            continue;
        };

        let mut value_start = separator + 1;
        while value_start < len && is_hspace(bytes[value_start]) {
            value_start += 1;
        }
        if value_start < len && bytes[value_start] == b'=' {
            value_start += 1;
            while value_start < len && is_hspace(bytes[value_start]) {
                value_start += 1;
            }
        }
        if value_start >= len || matches!(bytes[value_start], b'\n' | b'\r') {
            scan = separator + 1;
            continue;
        }

        if matches!(bytes[value_start], b'"' | b'\'') {
            let quote = bytes[value_start];
            let content_start = value_start + 1;
            let mut q = content_start;
            let mut closing = None;
            while q < len {
                let current = bytes[q];
                if current == b'\\' {
                    q += 2;
                    if q > len {
                        q = len;
                    }
                    continue;
                }
                if current == quote {
                    closing = Some(q);
                    break;
                }
                q += 1;
            }
            let content_end = closing.unwrap_or_else(|| end_of_line(input, content_start));
            let next_scan = closing.map(|index| index + 1).unwrap_or(content_end);
            if content_end <= content_start {
                scan = next_scan.max(separator + 1);
                continue;
            }
            let value = &input[content_start..content_end];
            if value.trim().is_empty() || is_only_placeholder(value) {
                scan = next_scan.max(separator + 1);
                continue;
            }
            return Some((content_start, content_end, key_match.placeholder));
        }

        let value_end = if key_match.class == KeyClass::Header {
            end_of_line(input, value_start)
        } else {
            let mut end = value_start;
            while end < len && !is_assignment_value_delim(bytes[end]) {
                end += 1;
            }
            end
        };
        if value_end <= value_start {
            scan = separator + 1;
            continue;
        }
        if is_only_placeholder(&input[value_start..value_end]) {
            scan = separator + 1;
            continue;
        }
        return Some((value_start, value_end, key_match.placeholder));
    }
    None
}

fn fold_accent(ch: char) -> Option<char> {
    match ch {
        'á' | 'à' | 'ä' | 'â' | 'ã' | 'å' | 'Á' | 'À' | 'Ä' | 'Â' | 'Ã' | 'Å' => {
            Some('a')
        }
        'é' | 'è' | 'ë' | 'ê' | 'É' | 'È' | 'Ë' | 'Ê' => Some('e'),
        'í' | 'ì' | 'ï' | 'î' | 'Í' | 'Ì' | 'Ï' | 'Î' => Some('i'),
        'ó' | 'ò' | 'ö' | 'ô' | 'õ' | 'Ó' | 'Ò' | 'Ö' | 'Ô' | 'Õ' => Some('o'),
        'ú' | 'ù' | 'ü' | 'û' | 'Ú' | 'Ù' | 'Ü' | 'Û' => Some('u'),
        'ñ' | 'Ñ' => Some('n'),
        'ç' | 'Ç' => Some('c'),
        _ => None,
    }
}

fn normalize_key(key: &str) -> String {
    let mut output = String::with_capacity(key.len() + 4);
    let chars: Vec<char> = key.chars().collect();
    for (index, &ch) in chars.iter().enumerate() {
        if let Some(folded) = fold_accent(ch) {
            output.push(folded);
        } else if ch.is_ascii_uppercase() {
            let previous = index.checked_sub(1).and_then(|i| chars.get(i)).copied();
            let next = chars.get(index + 1).copied();
            let previous_lower_or_digit =
                previous.is_some_and(|c| c.is_ascii_lowercase() || c.is_ascii_digit());
            let acronym_boundary = previous.is_some_and(|c| c.is_ascii_uppercase())
                && next.is_some_and(|c| c.is_ascii_lowercase());
            if !output.is_empty()
                && !output.ends_with('_')
                && (previous_lower_or_digit || acronym_boundary)
            {
                output.push('_');
            }
            output.push(ch.to_ascii_lowercase());
        } else if ch.is_ascii_lowercase() || ch.is_ascii_digit() {
            output.push(ch);
        } else {
            if !output.is_empty() && !output.ends_with('_') {
                output.push('_');
            }
        }
    }
    while output.ends_with('_') {
        output.pop();
    }
    output
}

fn matches_key(normalized: &str, tokens: &[&str]) -> bool {
    tokens.iter().any(|token| {
        normalized == *token
            || normalized
                .strip_suffix(token)
                .is_some_and(|prefix| prefix.ends_with('_'))
    })
}

fn classify_key(key: &str) -> Option<KeyMatch> {
    let normalized = normalize_key(key);
    if normalized.is_empty() {
        return None;
    }

    const HEADER_TOKENS: &[&str] = &[
        "authorization",
        "proxy_authorization",
        "cookie",
        "set_cookie",
    ];
    if matches_key(&normalized, HEADER_TOKENS) {
        return Some(KeyMatch {
            class: KeyClass::Header,
            placeholder: REDACTED,
        });
    }

    const SECRET_TOKENS: &[&str] = &[
        "password",
        "passwd",
        "pwd",
        "passcode",
        "passphrase",
        "pin",
        "secret",
        "secrets",
        "token",
        "api_key",
        "apikey",
        "access_key",
        "accesskey",
        "secret_key",
        "secretkey",
        "private_key",
        "privatekey",
        "client_secret",
        "clientsecret",
        "credential",
        "credentials",
        "session_id",
        "sessionid",
        "session_key",
        "sessionkey",
        "connection_string",
        "connectionstring",
        "signature",
        "auth",
        "otp",
        "cvv",
        "contrasena",
        "contrasenia",
        "clave",
        "secreto",
        "credencial",
        "credenciales",
        "sesion_id",
        "clave_sesion",
        "cadena_conexion",
        "firma",
    ];
    if matches_key(&normalized, SECRET_TOKENS) {
        return Some(KeyMatch {
            class: KeyClass::Sensitive,
            placeholder: REDACTED,
        });
    }

    const PATH_TOKENS: &[&str] = &[
        "path",
        "paths",
        "file",
        "files",
        "filename",
        "file_name",
        "filepath",
        "file_path",
        "directory",
        "directories",
        "dir",
        "folder",
        "ruta",
        "rutas",
        "archivo",
        "archivos",
        "nombre_archivo",
        "carpeta",
        "directorio",
    ];
    if matches_key(&normalized, PATH_TOKENS) {
        return Some(KeyMatch {
            class: KeyClass::Sensitive,
            placeholder: REDACTED_PATH,
        });
    }

    const EMAIL_TOKENS: &[&str] = &[
        "email",
        "e_mail",
        "mail",
        "email_address",
        "correo",
        "correo_electronico",
    ];
    if matches_key(&normalized, EMAIL_TOKENS) {
        return Some(KeyMatch {
            class: KeyClass::Sensitive,
            placeholder: REDACTED_EMAIL,
        });
    }

    const IP_TOKENS: &[&str] = &[
        "ip",
        "ip_address",
        "ipaddress",
        "remote_ip",
        "client_ip",
        "source_ip",
        "remote_addr",
        "client_addr",
        "source_addr",
        "peer_addr",
        "direccion_ip",
        "ip_cliente",
        "ip_remota",
    ];
    if matches_key(&normalized, IP_TOKENS) {
        return Some(KeyMatch {
            class: KeyClass::Sensitive,
            placeholder: REDACTED_IP,
        });
    }

    const IDENTITY_TOKENS: &[&str] = &[
        "user",
        "username",
        "user_name",
        "login",
        "login_name",
        "account",
        "account_name",
        "owner",
        "author",
        "customer",
        "customer_name",
        "full_name",
        "first_name",
        "last_name",
        "display_name",
        "host",
        "hostname",
        "host_name",
        "computer",
        "computer_name",
        "computername",
        "machine",
        "machine_name",
        "device",
        "device_name",
        "profile",
        "user_id",
        "uid",
        "account_id",
        "customer_id",
        "employee_id",
        "usuario",
        "nombre_usuario",
        "cuenta",
        "propietario",
        "autor",
        "cliente",
        "nombre_cliente",
        "nombre_completo",
        "primer_nombre",
        "apellido",
        "equipo",
        "nombre_equipo",
        "maquina",
        "nombre_maquina",
        "dispositivo",
        "nombre_dispositivo",
        "perfil",
        "id_usuario",
        "id_cuenta",
        "id_cliente",
    ];
    if matches_key(&normalized, IDENTITY_TOKENS) {
        return Some(KeyMatch {
            class: KeyClass::Sensitive,
            placeholder: REDACTED_IDENTITY,
        });
    }

    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn redacts_core_categories_and_is_idempotent() {
        let raw = "Inicio https://ejemplo.test/ruta?token=SINTETICO usuario.ficticio@ejemplo.test \
                   C:\\Users\\PersonaFicticia\\AppData\\app.log /home/persona-ficticia/app.log \
                   origen 192.0.2.10:8080 password=SINTETICO_CLAVE usuario=persona_ficticia";
        let first = sanitize_message(raw, 2_000);
        assert!(first.anonymized);
        assert!(!first.truncated);
        assert!(!first.text.contains("SINTETICO"));
        assert!(!first.text.contains("PersonaFicticia"));
        assert!(!first.text.contains("persona-ficticia"));
        assert!(!first.text.contains("192.0.2.10"));
        assert!(first.text.contains(REDACTED_URL));
        assert!(first.text.contains(REDACTED_EMAIL));
        assert!(first.text.contains(REDACTED_PATH));
        assert!(first.text.contains(REDACTED_IP));
        assert!(first.text.contains(REDACTED));
        assert!(first.text.contains(REDACTED_IDENTITY));

        let second = sanitize_message(&first.text, 2_000);
        assert_eq!(second.text, first.text);
        assert!(!second.anonymized);
    }

    #[test]
    fn redacts_before_truncating() {
        let result = sanitize_message("ghp_SINTETICOABCDEFGHIJKLMNOPQRSTUVWXYZ012345", 10);
        assert!(result.truncated);
        assert!(result.anonymized);
        assert_eq!(result.text, "[REDACTAD.");
        assert!(!result.text.contains("ghp_"));
    }

    #[test]
    fn removes_controls_and_bidi() {
        let result = sanitize_message("a\u{202E}b\u{0000}c\nd\te", 200);
        assert_eq!(result.text, "abc d e");
        assert!(!result.anonymized);
    }
}
