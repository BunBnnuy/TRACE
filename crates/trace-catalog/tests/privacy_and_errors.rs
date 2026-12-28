mod common;

use std::fs;

use common::{
    export_v03, make_png, sha256_hex, v02_session, v03_session, write_v02_bundle, TempDir,
};
use rusqlite::types::ValueRef;
use rusqlite::Connection;
use trace_catalog::{Catalog, CatalogError, ProjectInput, ProjectSearch, ReferenceSearch};
use trace_evidence::Timestamp;

const TITLE_MARKER: &str = "EVID_TIT_7Q2";
const EXPECTED_MARKER: &str = "EVID_EXP_8R3";
const OBSERVED_MARKER: &str = "EVID_OBS_9S4";
const NOTE_MARKER: &str = "EVID_NOTE_1T5";
const LOG_MARKER: &str = "EVID_LOG_2U6";
const PATH_SENTINEL: &str = "RUTA_PRIVADA_9F3A";
const SYNTHETIC_TOKEN: &str = "ghp_sintetico0000000000000000";

fn contains_bytes(haystack: &[u8], needle: &[u8]) -> bool {
    if needle.is_empty() || haystack.len() < needle.len() {
        return false;
    }
    haystack
        .windows(needle.len())
        .any(|window| window == needle)
}

fn quotes_identifier(name: &str) -> String {
    format!("\"{}\"", name.replace('"', "\"\""))
}

fn scan_database(database_path: &std::path::Path, forbidden: &[&str]) {
    let raw_bytes = fs::read(database_path).expect("leer archivo SQLite");
    for marker in forbidden {
        assert!(
            !contains_bytes(&raw_bytes, marker.as_bytes()),
            "el archivo SQLite contiene un dato prohibido"
        );
    }
    assert!(
        !contains_bytes(
            &raw_bytes,
            &[0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A]
        ),
        "el archivo SQLite contiene bytes de PNG"
    );

    let connection = Connection::open(database_path).expect("abrir SQLite en crudo");
    let mut table_statement = connection
        .prepare(
            "SELECT name FROM sqlite_master
             WHERE type = 'table' AND name NOT LIKE 'sqlite_%' ORDER BY name",
        )
        .expect("listar tablas");
    let tables: Vec<String> = table_statement
        .query_map([], |row| row.get(0))
        .expect("consultar tablas")
        .map(|row| row.expect("nombre de tabla"))
        .collect();
    assert!(tables.contains(&"projects".to_owned()));
    assert!(tables.contains(&"project_references".to_owned()));
    assert!(tables.contains(&"schema_migrations".to_owned()));

    let forbidden_columns = [
        "png",
        "image",
        "photo",
        "screenshot",
        "caption",
        "expected",
        "observed",
        "evidence",
        "credential",
        "credentials",
        "password",
        "secret",
        "title",
        "log_message",
        "message",
        "payload",
        "blob",
        "content",
        "note",
        "notes",
    ];
    for table in &tables {
        let mut info_statement = connection
            .prepare(&format!("PRAGMA table_info({})", quotes_identifier(table)))
            .expect("pragma table_info");
        let columns: Vec<(String, String)> = info_statement
            .query_map([], |row| {
                Ok((row.get::<_, String>(1)?, row.get::<_, String>(2)?))
            })
            .expect("columnas")
            .map(|row| row.expect("columna"))
            .collect();
        assert!(!columns.is_empty());
        for (column, column_type) in &columns {
            let upper_type = column_type.to_ascii_uppercase();
            assert!(
                upper_type == "TEXT" || upper_type == "INTEGER",
                "columna {column} con tipo no permitido {column_type}"
            );
            let lower_name = column.to_ascii_lowercase();
            assert!(
                !forbidden_columns.contains(&lower_name.as_str()),
                "columna prohibida {column} en {table}"
            );
        }

        let query = format!("SELECT * FROM {}", quotes_identifier(table));
        let mut rows_statement = connection.prepare(&query).expect("preparar lectura");
        let column_count = rows_statement.column_count();
        let mut rows = rows_statement.query([]).expect("consultar filas");
        while let Some(row) = rows.next().expect("siguiente fila") {
            for index in 0..column_count {
                let value = row.get_ref(index).expect("valor de celda");
                let text = match value {
                    ValueRef::Null => String::new(),
                    ValueRef::Integer(number) => number.to_string(),
                    ValueRef::Real(number) => number.to_string(),
                    ValueRef::Text(bytes) => String::from_utf8_lossy(bytes).into_owned(),
                    ValueRef::Blob(_) => panic!("blob inesperado en la base de datos"),
                };
                for marker in forbidden {
                    assert!(
                        !text.contains(marker),
                        "una celda de {table} contiene un dato prohibido"
                    );
                }
            }
        }
    }
}

#[test]
fn database_stores_only_structural_metadata_not_evidence_or_secrets() {
    let temp = TempDir::new("privacidad-db");
    let database = temp.path().join("catalogo.sqlite");
    let mut catalog = Catalog::open(&database).expect("abrir catálogo");

    let project_id = catalog
        .create_project(ProjectInput::new(
            "Proyecto privacidad",
            "Windows 11 Pro 23H2",
            "5.0.0",
        ))
        .expect("proyecto")
        .id;

    let png_a = make_png(4, 3, [10, 20, 30]);
    let png_b = make_png(4, 3, [40, 50, 60]);
    let png_c = make_png(4, 3, [70, 80, 90]);
    let shas = [sha256_hex(&png_a), sha256_hex(&png_b), sha256_hex(&png_c)];
    let session = v02_session(
        "TRACE-PRIV-02",
        TITLE_MARKER,
        &[&shas[0], &shas[1], &shas[2]],
    );
    let pngs_raw = [png_a, png_b, png_c];
    let pngs: [(&str, &[u8]); 3] = [
        ("screenshots/01-inicial.png", &pngs_raw[0]),
        ("screenshots/02-despues.png", &pngs_raw[1]),
        ("screenshots/03-no-seleccionada.png", &pngs_raw[2]),
    ];
    let session_root = temp.path().join("bundle-sesion");
    write_v02_bundle(&session_root, &session, &pngs);
    fs::write(
        session_root.join("logs.json"),
        format!("{{\"mensaje_sintetico\":\"{LOG_MARKER}\"}}"),
    )
    .expect("escribir logs sintéticos que el catálogo no debe leer");
    fs::write(
        session_root.join("evidencia.txt"),
        format!("texto de evidencia {EXPECTED_MARKER}"),
    )
    .expect("escribir texto de evidencia ajeno");

    let registered_session = catalog
        .register_validated_session_package(project_id, &session_root)
        .expect("registrar sesión");

    let png_d = make_png(6, 4, [1, 2, 3]);
    let png_e = make_png(6, 4, [4, 5, 6]);
    let shas_v03 = [sha256_hex(&png_d), sha256_hex(&png_e)];
    let session_v03 = v03_session("TRACE-PRIV-03", TITLE_MARKER, &[&shas_v03[0], &shas_v03[1]]);
    let pngs_v03_raw = [png_d, png_e];
    let pngs_v03: [(&str, &[u8]); 2] = [
        ("capturas/01-antes.png", &pngs_v03_raw[0]),
        ("capturas/02-despues.png", &pngs_v03_raw[1]),
    ];
    let export_root = export_v03(
        &temp,
        &session_v03,
        &pngs_v03,
        &["uia-despues"],
        EXPECTED_MARKER,
        OBSERVED_MARKER,
        &[(2, 1_000, NOTE_MARKER)],
    );
    let bug_report = fs::read_to_string(export_root.join("BUG_REPORT.md")).expect("leer informe");
    assert!(bug_report.contains(EXPECTED_MARKER));
    assert!(bug_report.contains(OBSERVED_MARKER));
    assert!(bug_report.contains(&NOTE_MARKER.replace('_', "\\_")));
    let steps_json = fs::read_to_string(export_root.join("steps.json")).expect("leer pasos");
    assert!(steps_json.contains(NOTE_MARKER));
    let registered_export = catalog
        .register_exported_incident_package(project_id, &export_root)
        .expect("registrar exportado");
    catalog
        .verify_reference(registered_export.reference.id)
        .expect("verificar exportado");
    catalog
        .verify_reference(registered_session.reference.id)
        .expect("verificar sesión");

    for (field, input) in [
        (
            "name",
            ProjectInput::new(SYNTHETIC_TOKEN, "Windows 11", "1.0.0"),
        ),
        (
            "description",
            ProjectInput::new("Proyecto", "Windows 11", "1.0.0").with_description(SYNTHETIC_TOKEN),
        ),
        (
            "environment",
            ProjectInput::new("Proyecto", SYNTHETIC_TOKEN, "1.0.0"),
        ),
        (
            "version",
            ProjectInput::new("Proyecto", "Windows 11", SYNTHETIC_TOKEN),
        ),
    ] {
        let error = catalog
            .create_project(input)
            .expect_err("credencial sintética rechazada");
        assert_eq!(
            error,
            CatalogError::InvalidProjectField {
                field,
                reason: "sensitive_content"
            }
        );
        assert!(!error.to_string().contains(SYNTHETIC_TOKEN));
    }

    drop(catalog);
    let forbidden = [
        TITLE_MARKER,
        EXPECTED_MARKER,
        OBSERVED_MARKER,
        NOTE_MARKER,
        LOG_MARKER,
        SYNTHETIC_TOKEN,
    ];
    scan_database(&database, &forbidden);

    // Los originales siguen intactos y con su evidencia.
    assert!(session_root.join("logs.json").exists());
    assert!(export_root.join("BUG_REPORT.md").exists());
}

#[test]
fn dtos_and_errors_never_expose_private_roots_or_evidence() {
    let temp = TempDir::new(PATH_SENTINEL);
    let database = temp.path().join(format!("catalogo-{PATH_SENTINEL}.sqlite"));
    let mut catalog = Catalog::open(&database).expect("abrir catálogo");
    let created = catalog
        .create_project(ProjectInput::new(
            "Proyecto sin rutas",
            "Windows 11 Pro 23H2",
            "1.2.3",
        ))
        .expect("crear proyecto");

    let png_a = make_png(4, 3, [10, 20, 30]);
    let png_b = make_png(4, 3, [40, 50, 60]);
    let png_c = make_png(4, 3, [70, 80, 90]);
    let shas = [sha256_hex(&png_a), sha256_hex(&png_b), sha256_hex(&png_c)];
    let session = v02_session(
        "TRACE-RUTA-02",
        TITLE_MARKER,
        &[&shas[0], &shas[1], &shas[2]],
    );
    let pngs_raw = [png_a, png_b, png_c];
    let pngs: [(&str, &[u8]); 3] = [
        ("screenshots/01-inicial.png", &pngs_raw[0]),
        ("screenshots/02-despues.png", &pngs_raw[1]),
        ("screenshots/03-no-seleccionada.png", &pngs_raw[2]),
    ];
    let root = temp.path().join(format!("paquete-{PATH_SENTINEL}"));
    write_v02_bundle(&root, &session, &pngs);

    let registration = catalog
        .register_validated_session_package(created.id, &root)
        .expect("registrar");
    let duplicate = catalog
        .register_validated_session_package(created.id, &root)
        .expect("deduplicado");
    let verified = catalog
        .verify_reference(registration.reference.id)
        .expect("verificar");
    let project_page = catalog
        .search_projects(&ProjectSearch {
            text: Some("rutas".to_owned()),
            ..ProjectSearch::default()
        })
        .expect("buscar");
    let reference_page = catalog
        .list_references(&ReferenceSearch::for_project(created.id))
        .expect("listar");
    let project = catalog.get_project(created.id).expect("obtener");
    let receipt = catalog
        .unlink_reference(registration.reference.id)
        .expect("desvincular");

    let serialized = vec![
        serde_json::to_string(&created).expect("serializar proyecto"),
        serde_json::to_string(&registration).expect("serializar registro"),
        serde_json::to_string(&duplicate).expect("serializar duplicado"),
        serde_json::to_string(&verified).expect("serializar verificado"),
        serde_json::to_string(&project_page).expect("serializar página de proyectos"),
        serde_json::to_string(&reference_page).expect("serializar página de referencias"),
        serde_json::to_string(&project).expect("serializar obtenido"),
        serde_json::to_string(&receipt).expect("serializar recibo"),
        format!("{registration:?}"),
        format!("{verified:?}"),
    ];
    for text in &serialized {
        assert!(!text.contains(PATH_SENTINEL));
        assert!(!text.contains(&database.to_string_lossy().to_string()));
        assert!(!text.contains("private_root"));
    }
    let reference_json: serde_json::Value =
        serde_json::from_str(&serde_json::to_string(&verified).expect("json")).expect("valor");
    let object = reference_json.as_object().expect("objeto referencia");
    for forbidden_key in ["private_root", "root", "path", "file_path", "location"] {
        assert!(!object.contains_key(forbidden_key));
    }

    // La fila desvinculada ya no existe en la base de datos.
    {
        let raw = Connection::open(&database).expect("abrir SQLite en crudo");
        let count: i64 = raw
            .query_row(
                "SELECT COUNT(*) FROM project_references WHERE id = ?1",
                [registration.reference.id],
                |row| row.get(0),
            )
            .expect("contar referencias desvinculadas");
        assert_eq!(count, 0);
    }
    // Insertamos otra referencia para comprobar que la ruta solo vive en backend.
    let second = catalog
        .register_validated_session_package(created.id, &root)
        .expect("segundo registro");
    let raw = Connection::open(&database).expect("abrir SQLite en crudo");
    let private_root: String = raw
        .query_row(
            "SELECT private_root FROM project_references WHERE id = ?1",
            [second.reference.id],
            |row| row.get(0),
        )
        .expect("leer columna privada interna");
    assert!(private_root.contains(PATH_SENTINEL));

    // Errores de dominio y de apertura no contienen rutas ni datos privados.
    let invalid_root = temp.path().join(format!("invalido-{PATH_SENTINEL}"));
    fs::create_dir_all(&invalid_root).expect("dir inválido");
    fs::write(invalid_root.join("session.json"), TITLE_MARKER).expect("sesión rota");
    let errors = [
        catalog
            .register_validated_session_package(created.id, &invalid_root)
            .expect_err("paquete inválido"),
        catalog
            .register_validated_session_package(created.id, temp.path())
            .expect_err("sin session.json"),
        catalog
            .register_exported_incident_package(created.id, &invalid_root)
            .expect_err("sin manifest.json"),
        catalog.get_project(999_999).expect_err("proyecto ausente"),
        catalog
            .get_reference(999_999)
            .expect_err("referencia ausente"),
        catalog
            .unlink_reference(999_999)
            .expect_err("desvincular ausente"),
        catalog
            .search_projects(&ProjectSearch {
                page: 0,
                ..ProjectSearch::default()
            })
            .expect_err("página inválida"),
        catalog
            .create_project(ProjectInput::new("", "Windows 11", "1.0.0"))
            .expect_err("campo inválido"),
    ];
    for error in &errors {
        let display = error.to_string();
        let debug = format!("{error:?}");
        assert!(!display.contains(PATH_SENTINEL));
        assert!(!debug.contains(PATH_SENTINEL));
        assert!(!display.contains(&database.to_string_lossy().to_string()));
        assert!(!display.contains(TITLE_MARKER));
        let code = error.code();
        assert!(!code.is_empty());
        assert!(code
            .bytes()
            .all(|byte| byte.is_ascii_lowercase() || byte.is_ascii_digit() || byte == b'_'));
    }

    // Error de versión futura de esquema en una ruta privada.
    let future_database = temp.path().join(format!("futuro-{PATH_SENTINEL}.sqlite"));
    {
        let connection = Connection::open(&future_database).expect("crear DB futura");
        connection
            .execute_batch("PRAGMA user_version = 50;")
            .expect("marcar versión futura");
    }
    let error = Catalog::open(&future_database).expect_err("esquema futuro");
    assert_eq!(
        error,
        CatalogError::UnsupportedSchemaVersion {
            found: 50,
            supported: 2
        }
    );
    assert!(!error.to_string().contains(PATH_SENTINEL));
    assert!(!format!("{error:?}").contains(PATH_SENTINEL));

    // El DTO serializa siempre sin rutas y los tiempos son RFC 3339 UTC.
    assert!(Timestamp::new(created.created_at.clone()).is_ok());
    assert!(
        !serde_json::to_string(&catalog.get_project(created.id).expect("proyecto"))
            .expect("json")
            .contains(PATH_SENTINEL)
    );
}
