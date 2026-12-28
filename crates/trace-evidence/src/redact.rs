//! Redacción defensiva de secretos y filtrado de texto.
//!
//! La redacción es una salvaguarda por patrones, no una garantía exhaustiva.
//! El contrato exige no capturar secretos en origen; aun así, las
//! exportaciones rechazan cualquier texto donde estas reglas detecten un
//! posible secreto sin redactar.

/// Marcador canónico que sustituye a cualquier secreto detectado.
pub const REDACTED: &str = "[REDACTADO]";

/// Devuelve una copia del texto con los patrones sensibles conocidos
/// sustituidos por [`REDACTED`].
///
/// La función es idempotente sobre sus propias salidas y conserva el resto del
/// texto. No recorta longitudes; para ello se usa [`filter_text`].
pub fn redact_sensitive(input: &str) -> String {
    if input.is_empty() {
        return String::new();
    }
    if input.to_ascii_uppercase().contains("PRIVATE KEY-----") {
        return REDACTED.to_owned();
    }

    let mut output = input.to_owned();
    output = replace_matches(&output, find_next_profile_username);
    output = replace_matches(&output, find_next_url_credentials);
    output = replace_matches(&output, find_next_jwt);
    output = replace_matches(&output, find_next_prefixed_token);
    output = replace_matches(&output, find_next_secret_assignment);
    output
}

/// Aplica [`redact_sensitive`] y recorta a `max_chars` caracteres Unicode.
///
/// Si hay recorte, el último carácter es `…` y el resultado nunca supera
/// `max_chars`. La redacción ocurre antes del recorte para no dejar patrones
/// sensibles parcialmente expuestos.
pub fn filter_text(input: &str, max_chars: usize) -> String {
    if max_chars == 0 {
        return String::new();
    }
    let redacted = redact_sensitive(input);
    if redacted.chars().count() <= max_chars {
        return redacted;
    }
    let mut out: String = redacted.chars().take(max_chars - 1).collect();
    out.push('…');
    out
}

/// Indica si [`redact_sensitive`] modificaría el texto.
pub fn has_sensitive_content(input: &str) -> bool {
    redact_sensitive(input) != input
}

fn replace_matches<F>(input: &str, mut finder: F) -> String
where
    F: FnMut(&str, usize) -> Option<(usize, usize)>,
{
    let mut out = String::with_capacity(input.len());
    let mut cursor = 0usize;
    loop {
        match finder(input, cursor) {
            Some((start, end)) => {
                // Todos los localizadores devuelven índices ASCII, por lo que
                // son fronteras válidas de UTF-8.
                if start < cursor || end <= start || end > input.len() {
                    out.push_str(&input[cursor..]);
                    break;
                }
                out.push_str(&input[cursor..start]);
                out.push_str(REDACTED);
                cursor = end;
                if cursor >= input.len() {
                    break;
                }
            }
            None => {
                out.push_str(&input[cursor..]);
                break;
            }
        }
    }
    out
}

fn find_next_profile_username(input: &str, from: usize) -> Option<(usize, usize)> {
    let bytes = input.as_bytes();
    let len = bytes.len();
    let mut p = from;
    while p + 7 <= len {
        let sep = bytes[p];
        if (sep == b'\\' || sep == b'/')
            && bytes.get(p + 6) == Some(&sep)
            && bytes[p + 1..p + 6].eq_ignore_ascii_case(b"Users")
        {
            let start = p + 7;
            let mut q = start;
            while q < len {
                let b = bytes[q];
                if matches!(
                    b,
                    b'\\' | b'/' | b'"' | b'\'' | b'\n' | b'\r' | b'\t' | b'<' | b'>'
                ) {
                    break;
                }
                q += 1;
            }
            if q > start {
                return Some((start, q));
            }
        }
        p += 1;
    }
    None
}

fn find_next_url_credentials(input: &str, from: usize) -> Option<(usize, usize)> {
    let bytes = input.as_bytes();
    let len = bytes.len();
    let mut p = from;
    while p + 3 <= len {
        if &bytes[p..p + 3] == b"://" {
            let start = p + 3;
            let mut end = start;
            while end < len {
                let b = bytes[end];
                if matches!(b, b'/' | b'?' | b'#')
                    || b.is_ascii_whitespace()
                    || matches!(b, b'"' | b'\'' | b'<' | b'>')
                {
                    break;
                }
                end += 1;
            }
            let mut at = None;
            let mut k = start;
            while k < end {
                if bytes[k] == b'@' {
                    at = Some(k);
                }
                k += 1;
            }
            if let Some(at_pos) = at {
                if at_pos > start {
                    return Some((start, at_pos));
                }
            }
            p = if end > p { end } else { p + 1 };
            continue;
        }
        p += 1;
    }
    None
}

fn is_token_byte(b: u8) -> bool {
    b.is_ascii_alphanumeric() || b == b'_' || b == b'-'
}

fn find_next_jwt(input: &str, from: usize) -> Option<(usize, usize)> {
    let bytes = input.as_bytes();
    let len = bytes.len();
    let mut p = from;
    while p + 3 <= len {
        if &bytes[p..p + 3] == b"eyJ" && (p == 0 || !is_token_byte(bytes[p - 1])) {
            let mut q = p;
            let mut dots = 0usize;
            while q < len {
                let b = bytes[q];
                if is_token_byte(b) {
                    q += 1;
                } else if b == b'.' {
                    dots += 1;
                    q += 1;
                } else {
                    break;
                }
            }
            if q - p >= 30 && dots >= 2 {
                return Some((p, q));
            }
        }
        p += 1;
    }
    None
}

fn find_next_prefixed_token(input: &str, from: usize) -> Option<(usize, usize)> {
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
        let token = &input[start..p];
        if looks_like_prefixed_token(token) {
            return Some((start, p));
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
    if token.starts_with("AKIA") && token.len() == 20 {
        let rest = &token[4..];
        return rest
            .bytes()
            .all(|b| b.is_ascii_uppercase() || b.is_ascii_digit());
    }
    false
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum KeyClass {
    Generic,
    Header,
}

fn is_key_byte(b: u8) -> bool {
    b.is_ascii_alphanumeric() || matches!(b, b'_' | b'-' | b'.')
}

fn is_hspace(b: u8) -> bool {
    b == b' ' || b == b'\t'
}

fn is_value_delimiter(b: u8) -> bool {
    b.is_ascii_whitespace()
        || matches!(
            b,
            b'&' | b';' | b',' | b'}' | b']' | b')' | b'"' | b'\'' | b'<' | b'>' | b'`'
        )
}

fn normalize_key(key: &str) -> String {
    let mut out = String::with_capacity(key.len() + 4);
    let mut prev_lower_or_digit = false;
    for ch in key.chars() {
        if ch.is_ascii_uppercase() {
            if prev_lower_or_digit {
                out.push('_');
            }
            out.push(ch.to_ascii_lowercase());
            prev_lower_or_digit = false;
        } else if ch.is_ascii_lowercase() || ch.is_ascii_digit() {
            out.push(ch);
            prev_lower_or_digit = true;
        } else {
            if !out.ends_with('_') {
                out.push('_');
            }
            prev_lower_or_digit = false;
        }
    }
    while out.ends_with('_') {
        out.pop();
    }
    out
}

fn classify_sensitive_key(key: &str) -> Option<KeyClass> {
    let norm = normalize_key(key);
    if matches!(
        norm.as_str(),
        "authorization" | "proxy_authorization" | "cookie" | "set_cookie"
    ) {
        return Some(KeyClass::Header);
    }

    const SUFFIXES: &[&str] = &[
        "password",
        "passwd",
        "pwd",
        "passcode",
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
    ];
    for suffix in SUFFIXES {
        if norm == *suffix {
            return Some(KeyClass::Generic);
        }
        if let Some(prefix) = norm.strip_suffix(suffix) {
            if prefix.ends_with('_') {
                return Some(KeyClass::Generic);
            }
        }
    }
    None
}

fn is_auth_scheme(word: &str) -> bool {
    ["bearer", "basic", "token", "negotiate"]
        .iter()
        .any(|scheme| word.eq_ignore_ascii_case(scheme))
}

fn find_next_secret_assignment(input: &str, from: usize) -> Option<(usize, usize)> {
    let bytes = input.as_bytes();
    let len = bytes.len();
    let mut scan = from;

    while scan < len {
        let b = bytes[scan];
        if b != b':' && b != b'=' {
            scan += 1;
            continue;
        }
        let sep = scan;

        let mut key_end = sep;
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
        let Some(class) = classify_sensitive_key(key) else {
            scan += 1;
            continue;
        };

        let mut v = sep + 1;
        while v < len && is_hspace(bytes[v]) {
            v += 1;
        }
        while v < len && bytes[v] == b'=' {
            v += 1;
            while v < len && is_hspace(bytes[v]) {
                v += 1;
            }
        }
        if v >= len || bytes[v] == b'\n' || bytes[v] == b'\r' {
            scan = sep + 1;
            continue;
        }

        if bytes[v] == b'"' || bytes[v] == b'\'' {
            let quote = bytes[v];
            let content_start = v + 1;
            let mut k = content_start;
            let mut closing = None;
            while k < len {
                let c = bytes[k];
                if c == b'\\' {
                    k += 2;
                    if k > len {
                        k = len;
                    }
                    continue;
                }
                if c == quote {
                    closing = Some(k);
                    break;
                }
                k += 1;
            }
            let content_end = closing.unwrap_or_else(|| {
                let mut e = content_start;
                while e < len && bytes[e] != b'\n' && bytes[e] != b'\r' {
                    e += 1;
                }
                e
            });
            if content_end <= content_start {
                scan = closing.map(|c| c + 1).unwrap_or(content_end);
                continue;
            }
            let value = &input[content_start..content_end];
            if value.trim_start().starts_with(REDACTED) {
                scan = closing.map(|c| c + 1).unwrap_or(content_end);
                continue;
            }
            return Some((content_start, content_end));
        }

        if input[v..].starts_with(REDACTED) {
            scan = v + REDACTED.len();
            continue;
        }

        let value_start = v;
        let value_end = if class == KeyClass::Header {
            let mut e = value_start;
            while e < len && bytes[e] != b'\n' && bytes[e] != b'\r' {
                e += 1;
            }
            e
        } else {
            let mut word_end = value_start;
            while word_end < len && !is_value_delimiter(bytes[word_end]) {
                word_end += 1;
            }
            let word = &input[value_start..word_end];
            if is_auth_scheme(word) {
                let mut after = word_end;
                while after < len && is_hspace(bytes[after]) {
                    after += 1;
                }
                if after > word_end && after < len && !is_value_delimiter(bytes[after]) {
                    if input[after..].starts_with(REDACTED) {
                        scan = after + REDACTED.len();
                        continue;
                    }
                    let mut token_end = after;
                    while token_end < len && !is_value_delimiter(bytes[token_end]) {
                        token_end += 1;
                    }
                    token_end
                } else {
                    word_end
                }
            } else {
                word_end
            }
        };

        if value_end <= value_start {
            scan = sep + 1;
            continue;
        }
        let value = &input[value_start..value_end];
        if value.trim_start().starts_with(REDACTED) {
            scan = value_end;
            continue;
        }
        return Some((value_start, value_end));
    }
    None
}
