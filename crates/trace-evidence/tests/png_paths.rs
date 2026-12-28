mod common;

use common::{minimal_session, screenshot};
use trace_evidence::{
    ContractError, RelativePngPath, MAX_PNG_PATH_SEGMENTS, MAX_PNG_SEGMENT_CHARS,
    MAX_RELATIVE_PNG_PATH_CHARS,
};

#[test]
fn valid_relative_png_paths_are_accepted_and_preserved() {
    for valid in [
        "screenshots/01-nota-inicial.png",
        "evidencia/win11/paso-03.png",
        "a.png",
        "A0/b-c.d.e.png",
        "carpeta.1/carpeta-2/archivo_3.png",
    ] {
        let path = RelativePngPath::new(valid).expect("ruta relativa válida");
        assert_eq!(path.as_str(), valid);
        assert_eq!(path.to_string(), valid);
    }

    let mut session = minimal_session();
    session.screenshots = vec![screenshot("shot-001", "evidencia/win11/paso-03.png")];
    assert!(session.validate().is_ok());
    let json = session.to_json().unwrap();
    assert!(json.contains("\"path\": \"evidencia/win11/paso-03.png\""));
}

#[test]
fn contract_invalid_windows_paths_are_rejected_without_echoing_the_path() {
    let invalid_paths = [
        "C:\\capturas\\a.png",
        "/tmp/a.png",
        "../a.png",
        "capturas/../../a.png",
        "screenshots//a.png",
        "screenshots/a.PNG",
        "//servidor/share/a.png",
        "CON.png",
        "screenshots/a.png:stream",
        "%2e%2e/a.png",
        "screenshots/a b.png",
    ];

    for invalid in invalid_paths {
        let error = RelativePngPath::new(invalid).expect_err("ruta debe rechazarse");
        assert!(
            matches!(error, ContractError::UnsafePngPath { .. }),
            "ruta {invalid:?} devolvió {error:?}"
        );
        assert!(
            !error.to_string().contains(invalid),
            "el error no debe incluir la ruta original: {error}"
        );
    }

    let secretish_path = "C:\\perfil-sintetico-privado\\captura.png";
    let error = RelativePngPath::new(secretish_path).unwrap_err();
    assert!(!error.to_string().contains("perfil-sintetico-privado"));

    // La ruta inválida se rechaza también al deserializar el modelo.
    let mut value = serde_json::from_str::<serde_json::Value>(&common::fixture_json()).unwrap();
    value["screenshots"][0]["path"] = serde_json::json!("../escape.png");
    assert!(serde_json::from_value::<trace_evidence::TraceSession>(value).is_err());
}

#[test]
fn windows_reserved_device_names_are_rejected_case_insensitively() {
    let reserved = [
        "CON", "PRN", "AUX", "NUL", "COM1", "COM2", "COM3", "COM4", "COM5", "COM6", "COM7", "COM8",
        "COM9", "LPT1", "LPT2", "LPT3", "LPT4", "LPT5", "LPT6", "LPT7", "LPT8", "LPT9",
    ];
    for name in reserved {
        for candidate in [
            format!("{name}.png"),
            format!("{}.png", name.to_lowercase()),
            format!("screenshots/{name}.captura.png"),
            format!("screenshots/{name}"),
        ] {
            let error = RelativePngPath::new(candidate.clone()).expect_err("nombre reservado");
            assert!(
                matches!(error, ContractError::UnsafePngPath { .. }),
                "nombre reservado {candidate:?} devolvió {error:?}"
            );
        }
    }

    for allowed in [
        "COM0.png",
        "COM10.png",
        "LPT0.png",
        "LPT10.png",
        "CONSOLE.png",
        "PRN2.png",
        "screenshots/COM1x.png",
    ] {
        assert!(
            RelativePngPath::new(allowed).is_ok(),
            "{allowed:?} sí debe aceptarse"
        );
    }
}

#[test]
fn path_segments_reject_empty_hidden_dot_trailing_and_bad_characters() {
    let invalid = [
        "",
        ".png",
        ".hidden.png",
        "screenshots/.hidden.png",
        "screenshots/./a.png",
        "screenshots/../a.png",
        "screenshots/a./b.png",
        "screenshots/a.png/",
        "screenshots\\a.png",
        "C:a.png",
        "a.png:$(calc)",
        "screenshots/a%20b.png",
        "screenshots/a;b.png",
        "screenshots/a@b.png",
        "screenshots/a+b.png",
        "screenshots/a\x00.png",
        "screenshots/á.png",
        "screenshots/a.jpeg",
        "screenshots/a.png.txt",
        "screenshots/a",
    ];
    for invalid_path in invalid {
        assert!(
            matches!(
                RelativePngPath::new(invalid_path),
                Err(ContractError::UnsafePngPath { .. })
            ),
            "debió rechazar {invalid_path:?}"
        );
    }
}

#[test]
fn path_length_segment_count_and_extension_limits_are_enforced() {
    let segment_80 = "a".repeat(MAX_PNG_SEGMENT_CHARS - 4) + ".png";
    assert_eq!(segment_80.chars().count(), MAX_PNG_SEGMENT_CHARS);
    assert!(RelativePngPath::new(segment_80).is_ok());
    let segment_81 = "a".repeat(MAX_PNG_SEGMENT_CHARS - 3) + ".png";
    assert_eq!(segment_81.chars().count(), MAX_PNG_SEGMENT_CHARS + 1);
    assert!(RelativePngPath::new(segment_81).is_err());

    let sixteen: String = (0..MAX_PNG_PATH_SEGMENTS - 1)
        .map(|index| format!("d{index}"))
        .collect::<Vec<_>>()
        .join("/")
        + "/a.png";
    assert_eq!(sixteen.split('/').count(), MAX_PNG_PATH_SEGMENTS);
    assert!(RelativePngPath::new(sixteen).is_ok());
    let seventeen: String = (0..MAX_PNG_PATH_SEGMENTS)
        .map(|index| format!("d{index}"))
        .collect::<Vec<_>>()
        .join("/")
        + "/a.png";
    assert_eq!(seventeen.split('/').count(), MAX_PNG_PATH_SEGMENTS + 1);
    assert!(RelativePngPath::new(seventeen).is_err());

    let segment = "a".repeat(77);
    let max_total = format!("{segment}/{segment}/{segment}/aa.png");
    assert_eq!(max_total.chars().count(), MAX_RELATIVE_PNG_PATH_CHARS);
    assert!(RelativePngPath::new(max_total).is_ok());
    let too_long = format!("{segment}/{segment}/{segment}/aaa.png");
    assert_eq!(too_long.chars().count(), MAX_RELATIVE_PNG_PATH_CHARS + 1);
    assert!(RelativePngPath::new(too_long).is_err());
}

#[test]
fn path_with_secret_pattern_is_rejected() {
    let jwt_like = "screenshots/eyJzaW50ZXRpY28.eyJwYXlsb2Fk.sintetico-firma.png";
    let error = RelativePngPath::new(jwt_like).unwrap_err();
    assert_eq!(
        error,
        ContractError::UnsafePngPath {
            rule: "posible_secreto",
        }
    );
}
