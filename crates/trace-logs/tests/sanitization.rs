use trace_logs::{
    sanitize_message, SanitizedMessage, REDACTED, REDACTED_EMAIL, REDACTED_IDENTITY, REDACTED_IP,
    REDACTED_PATH, REDACTED_URL,
};

fn assert_clean(result: &SanitizedMessage, forbidden: &[&str]) {
    for value in forbidden {
        assert!(
            !result.text.contains(value),
            "no debe contener {value:?}: {:?}",
            result.text
        );
    }
}

#[test]
fn sanitizes_urls_emails_paths_ips_secrets_and_identities() {
    let raw = concat!(
        "url https://ejemplo.test/a?x=1 ",
        "correo persona.ficticia@ejemplo.test ",
        "ruta C:\\Users\\PersonaFicticia\\AppData\\app.log ",
        "posix /home/persona-ficticia/app.log ",
        "ip 192.0.2.25:8443 ",
        "ipv6 2001:db8::25 ",
        "mac AA:BB:CC:DD:EE:FF ",
        "password=SINTETICO_CLAVE ",
        "token: SINTETICO_TOKEN ",
        "usuario=persona_ficticia ",
        "host=equipo-ficticio"
    );
    let result = sanitize_message(raw, 2_000);
    assert!(result.anonymized);
    assert!(!result.truncated);
    assert_clean(
        &result,
        &[
            "https://ejemplo.test",
            "persona.ficticia@ejemplo.test",
            "PersonaFicticia",
            "persona-ficticia",
            "192.0.2.25",
            "2001:db8::25",
            "AA:BB:CC:DD:EE:FF",
            "SINTETICO_CLAVE",
            "SINTETICO_TOKEN",
            "persona_ficticia",
            "equipo-ficticio",
        ],
    );
    for placeholder in [
        REDACTED_URL,
        REDACTED_EMAIL,
        REDACTED_PATH,
        REDACTED_IP,
        REDACTED,
        REDACTED_IDENTITY,
    ] {
        assert!(
            result.text.contains(placeholder),
            "falta {placeholder:?} en {:?}",
            result.text
        );
    }
}

#[test]
fn private_key_block_redacts_whole_message() {
    let raw = "inicio -----BEGIN RSA PRIVATE KEY-----\nSINTETICO_CLAVE_PRIVADA\n-----END RSA PRIVATE KEY----- fin";
    let result = sanitize_message(raw, 2_000);
    assert_eq!(result.text, REDACTED);
    assert!(result.anonymized);
    assert!(!result.truncated);

    let lower = sanitize_message("contenido private key----- sintetico", 2_000);
    assert_eq!(lower.text, REDACTED);
    assert!(lower.anonymized);
}

#[test]
fn redacts_authorization_cookies_and_quoted_json_assignments() {
    let raw = "Authorization: Bearer SINTETICO123, Cookie: sesion=SINTETICO; tema=oscuro";
    let result = sanitize_message(raw, 2_000);
    assert_eq!(result.text, "Authorization: [REDACTADO]");
    assert!(result.anonymized);
    assert_clean(&result, &["SINTETICO123", "SINTETICO;", "oscuro", "Cookie"]);

    let cookie = sanitize_message("Cookie: sesion=SINTETICO; tema=oscuro", 2_000);
    assert_eq!(cookie.text, "Cookie: [REDACTADO]");
    assert!(cookie.anonymized);

    let json_raw = r#"{"user":"persona_ficticia","password":"SINTETICO_JSON","host":"equipo-ficticio","msg":"hola"}"#;
    let result = sanitize_message(json_raw, 2_000);
    assert_eq!(
        result.text,
        r#"{"user":"[DATO]","password":"[REDACTADO]","host":"[DATO]","msg":"hola"}"#
    );
    assert_clean(
        &result,
        &["persona_ficticia", "SINTETICO_JSON", "equipo-ficticio"],
    );

    let basic = sanitize_message("cabecera basic dXNlcjpwYXNz== final", 2_000);
    assert_eq!(basic.text, "cabecera [REDACTADO] final");
    assert!(basic.anonymized);

    let prose = sanitize_message(
        "El token expirado y la basic configuration siguen visibles",
        2_000,
    );
    assert_eq!(
        prose.text,
        "El token expirado y la basic configuration siguen visibles"
    );
    assert!(!prose.anonymized);
}

#[test]
fn redacts_spanish_keys_camel_case_acronyms_and_cookie_headers() {
    let raw = concat!(
        "apiKey=SINTETICO_API; ",
        "DBPassword=SINTETICO_DB; ",
        "ruta=C:\\Users\\PersonaFicticia\\x.txt; ",
        "correo=persona@ejemplo.test; ",
        "ip=198.51.100.4; ",
        "usuario=persona_ficticia; ",
        "session_id=SINTETICO_SESION; ",
        "contrasena=SINTETICO_CLAVE; ",
        "contraseña=SINTETICO_ACENTO; ",
        "DIRECCIÓN_IP=SINTETICO_DIRECCION; ",
        "Set-Cookie: id=SINTETICO_COOKIE; ruta=/privada"
    );
    let result = sanitize_message(raw, 2_000);
    assert_clean(
        &result,
        &[
            "SINTETICO_API",
            "SINTETICO_DB",
            "PersonaFicticia",
            "persona@ejemplo.test",
            "198.51.100.4",
            "persona_ficticia",
            "SINTETICO_SESION",
            "SINTETICO_CLAVE",
            "SINTETICO_ACENTO",
            "SINTETICO_DIRECCION",
            "SINTETICO_COOKIE",
            "/privada",
        ],
    );
    assert_eq!(
        result.text,
        concat!(
            "apiKey=[REDACTADO]; ",
            "DBPassword=[REDACTADO]; ",
            "ruta=[RUTA]; ",
            "correo=[EMAIL]; ",
            "ip=[IP]; ",
            "usuario=[DATO]; ",
            "session_id=[REDACTADO]; ",
            "contrasena=[REDACTADO]; ",
            "contraseña=[REDACTADO]; ",
            "DIRECCIÓN_IP=[IP]; ",
            "Set-Cookie: [REDACTADO]"
        )
    );
}

#[test]
fn redacts_relative_paths_profiles_unc_and_escaped_values() {
    let raw = concat!(
        "../datos/SINTETICO.log ",
        "./relativo/archivo.txt ",
        "~/perfil/archivo ",
        "dominio\\usuario ",
        "\\Users\\PersonaFicticia\\archivo ",
        "/var/log/app.log ",
        "\\\\servidor\\recurso\\archivo.log ",
        "C:\\Program Files\\App\\datos.txt."
    );
    let result = sanitize_message(raw, 2_000);
    assert_eq!(
        result.text,
        "[RUTA] [RUTA] [RUTA] [RUTA] [RUTA] [RUTA] [RUTA] [RUTA]."
    );
    assert!(result.anonymized);
    assert_clean(
        &result,
        &[
            "SINTETICO",
            "relativo",
            "perfil",
            "dominio",
            "PersonaFicticia",
            "/var/log",
            "servidor",
            "Program Files",
        ],
    );
}

#[test]
fn redacts_ip_variants_without_touching_non_ip_text() {
    let raw =
        "IPv4 192.0.2.25. IPv4:puerto 198.51.100.7:443 IPv6 2001:db8::1 MAC AA:BB:CC:DD:EE:FF";
    let result = sanitize_message(raw, 2_000);
    assert_eq!(
        result.text,
        "IPv4 [IP]. IPv4:puerto [IP] IPv6 [IP] MAC [IP]"
    );
    assert!(result.anonymized);

    for unchanged in [
        "version v1.2.3.4 y hora 10:15:30 y fecha 2026-12-28",
        "version 1.2.3.4.5",
        "cociente 10/20 y ruta logica a/b",
        "texto sin patrones sensibles",
        "El usuario inicio sesion correctamente",
    ] {
        let result = sanitize_message(unchanged, 2_000);
        assert_eq!(result.text, unchanged, "no debía cambiar {unchanged:?}");
        assert!(!result.anonymized);
    }
}

#[test]
fn trailing_punctuation_is_preserved_outside_placeholders() {
    let result = sanitize_message(
        "ver https://ejemplo.test/a. correo persona@ejemplo.test.",
        2_000,
    );
    assert_eq!(result.text, "ver [URL]. correo [EMAIL].");
    assert!(result.anonymized);
}

#[test]
fn redaction_precedes_truncation_so_no_secret_prefix_is_exposed() {
    let token_result = sanitize_message("ghp_SINTETICOABCDEFGHIJKLMNOPQRSTUVWXYZ012345", 5);
    assert!(token_result.anonymized);
    assert!(token_result.truncated);
    assert_eq!(token_result.text, "[RED.");
    assert!(!token_result.text.contains("ghp_"));

    let assignment_result = sanitize_message("password=SINTETICO_CLAVE_123", 8);
    assert!(assignment_result.anonymized);
    assert!(assignment_result.truncated);
    assert_eq!(assignment_result.text.chars().count(), 8);
    assert!(!assignment_result.text.contains("SINTETICO"));
    assert!(!assignment_result.text.contains("123"));
}

#[test]
fn controls_and_bidi_format_characters_are_removed_or_collapsed() {
    let result = sanitize_message(
        "inicio\u{202E} oculto\u{0000} fin\nsegunda\tlinea\u{200B}\u{FEFF}",
        2_000,
    );
    assert_eq!(result.text, "inicio oculto fin segunda linea");
    assert!(!result.anonymized);
    assert!(!result.truncated);

    for (obfuscated, forbidden) in [
        ("pass\u{0000}word=SINTETICO_CLAVE", "SINTETICO_CLAVE"),
        (
            "ghp_\u{200B}SINTETICOABCDEFGHIJKLMNOPQRSTUVWXYZ",
            "SINTETICOABCDEFGHIJKLMNOPQRSTUVWXYZ",
        ),
        (
            "https://\u{202E}ejemplo.test?token=SINTETICO_URL",
            "ejemplo.test",
        ),
    ] {
        let cleaned = sanitize_message(obfuscated, 2_000);
        assert!(cleaned.anonymized, "debe anonimizar {obfuscated:?}");
        assert!(
            !cleaned.text.contains(forbidden),
            "no debe filtrar {forbidden:?} en {:?}",
            cleaned.text
        );
    }
}

#[test]
fn placeholder_prefixes_and_bracketed_values_cannot_bypass_redaction() {
    let cases = [
        (
            "password=[REDACTADO]SINTETICO_CLAVE",
            "password=[REDACTADO]",
        ),
        (
            r#"password="[REDACTADO]SINTETICO_CLAVE""#,
            r#"password="[REDACTADO]""#,
        ),
        ("token=(SINTETICO_TOKEN)resto", "token=[REDACTADO]"),
        ("Bearer [REDACTADO]SINTETICO123", "[REDACTADO]"),
        (
            "Authorization: [REDACTADO]SINTETICO123",
            "Authorization: [REDACTADO]",
        ),
    ];
    for (raw, expected) in cases {
        let cleaned = sanitize_message(raw, 2_000);
        assert_eq!(cleaned.text, expected, "caso {raw:?}");
        assert!(cleaned.anonymized, "caso {raw:?}");
        assert!(!cleaned.text.contains("SINTETICO"), "caso {raw:?}");
        let second = sanitize_message(&cleaned.text, 2_000);
        assert_eq!(second.text, cleaned.text, "idempotencia {raw:?}");
        assert!(!second.anonymized, "segunda pasada {raw:?}");
    }
}

#[test]
fn sanitization_is_idempotent_on_accepted_outputs() {
    let samples = [
        "password=SINTETICO_CLAVE usuario=persona_ficticia",
        "password=[REDACTADO] usuario=[DATO]",
        "Authorization: Bearer SINTETICO123, Cookie: a=SINTETICO",
        "https://ejemplo.test/a persona@ejemplo.test C:\\Users\\PersonaFicticia\\x.log",
        "texto limpio sin cambios",
        "-----BEGIN PRIVATE KEY-----\nSINTETICO\n-----END PRIVATE KEY-----",
        "apiKey=SINTETICO; ruta=../datos/archivo.log; ip=192.0.2.1",
    ];
    for raw in samples {
        let first = sanitize_message(raw, 2_000);
        let second = sanitize_message(&first.text, 2_000);
        assert_eq!(second.text, first.text, "idempotencia para {raw:?}");
        assert!(!second.anonymized, "segunda pasada para {raw:?}");
        assert!(!second.truncated, "segunda pasada truncada para {raw:?}");
    }
}

#[test]
fn normalization_precedes_redaction_against_control_obfuscation() {
    let key_split = sanitize_message("pass\u{0000}word=SINTETICO_OBFUSCADO", 2_000);
    assert_eq!(key_split.text, "password=[REDACTADO]");
    assert!(key_split.anonymized);
    assert_clean(&key_split, &["SINTETICO_OBFUSCADO", "\u{0000}"]);

    let token_split = sanitize_message(
        "ghp_\u{200B}SINTETICOABCDEFGHIJKLMNOPQRSTUVWXYZ012345",
        2_000,
    );
    assert_eq!(token_split.text, REDACTED);
    assert!(token_split.anonymized);

    let pem_split = sanitize_message("PRIVATE\u{202E} KEY-----\nSINTETICO_CLAVE", 2_000);
    assert_eq!(pem_split.text, REDACTED);
    assert!(pem_split.anonymized);

    let header_split = sanitize_message("Cookie:\u{0007} sesion=SINTETICO", 2_000);
    assert_eq!(header_split.text, "Cookie: [REDACTADO]");
    assert!(header_split.anonymized);
}

#[test]
fn raw_placeholder_prefixes_cannot_bypass_redaction() {
    let assignment = sanitize_message("password=[REDACTADO]SINTETICO_CLAVE", 2_000);
    assert_eq!(assignment.text, "password=[REDACTADO]");
    assert!(assignment.anonymized);
    assert_clean(&assignment, &["SINTETICO_CLAVE"]);

    let quoted = sanitize_message("token=\"[RUTA]SINTETICO_TOKEN\"", 2_000);
    assert_eq!(quoted.text, "token=\"[REDACTADO]\"");
    assert!(quoted.anonymized);
    assert_clean(&quoted, &["SINTETICO_TOKEN", "RUTA"]);

    let header = sanitize_message("Authorization: [REDACTADO]SINTETICO_HEADER", 2_000);
    assert_eq!(header.text, "Authorization: [REDACTADO]");
    assert!(header.anonymized);
    assert_clean(&header, &["SINTETICO_HEADER"]);

    let bearer = sanitize_message("Bearer [REDACTADO]SINTETICO_BEARER", 2_000);
    assert_eq!(bearer.text, REDACTED);
    assert!(bearer.anonymized);
    assert_clean(&bearer, &["SINTETICO_BEARER"]);

    // Los marcadores exactos ya producidos sí se conservan de forma idempotente.
    for already_clean in [
        "password=[REDACTADO]",
        "token=\"[REDACTADO]\"",
        "Authorization: [REDACTADO]",
        "Cookie: [REDACTADO]",
    ] {
        let result = sanitize_message(already_clean, 2_000);
        assert_eq!(result.text, already_clean);
        assert!(!result.anonymized);
    }
}

#[test]
fn zero_limit_returns_empty_sanitized_message() {
    let result = sanitize_message("password=SINTETICO", 0);
    assert_eq!(result.text, "");
    assert!(result.truncated);
    assert!(!result.anonymized);

    let empty = sanitize_message("", 10);
    assert_eq!(empty.text, "");
    assert!(!empty.truncated);
    assert!(!empty.anonymized);
}
