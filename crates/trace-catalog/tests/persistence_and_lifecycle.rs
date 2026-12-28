mod common;

use common::TempDir;
use rusqlite::Connection;
use trace_catalog::{
    Catalog, CatalogError, ProjectInput, ProjectSearch, ProjectStatus, ProjectStatusFilter,
};
use trace_evidence::Timestamp;

#[test]
fn project_create_edit_archive_and_reopen_persist() {
    let temp = TempDir::new("persistencia");
    let database = temp.path().join("catalog.sqlite");

    let mut catalog = Catalog::open(&database).expect("abrir catálogo");
    assert_eq!(catalog.schema_version().expect("versión"), 2);

    let created = catalog
        .create_project(
            ProjectInput::new("  Compra QA  ", "  Windows 11 Pro  ", "  2.4.0 ")
                .with_description("  Flujo de checkout  "),
        )
        .expect("crear proyecto");
    assert_eq!(created.name, "Compra QA");
    assert_eq!(created.environment, "Windows 11 Pro");
    assert_eq!(created.version, "2.4.0");
    assert_eq!(created.description.as_deref(), Some("Flujo de checkout"));
    assert_eq!(created.status, ProjectStatus::Active);
    assert_eq!(created.reference_count, 0);
    assert!(created.archived_at.is_none());
    assert!(Timestamp::new(created.created_at.clone()).is_ok());
    assert!(Timestamp::new(created.updated_at.clone()).is_ok());

    let updated = catalog
        .update_project(
            created.id,
            ProjectInput {
                name: "Compra QA España".to_owned(),
                description: Some("Regresión de pago".to_owned()),
                environment: "Windows 11 Pro 24H2".to_owned(),
                version: "2.5.0".to_owned(),
            },
        )
        .expect("editar proyecto");
    assert_eq!(updated.id, created.id);
    assert_eq!(updated.name, "Compra QA España");
    assert_eq!(updated.environment, "Windows 11 Pro 24H2");
    assert_eq!(updated.version, "2.5.0");
    assert_eq!(updated.description.as_deref(), Some("Regresión de pago"));
    assert_eq!(updated.status, ProjectStatus::Active);
    assert_eq!(updated.created_at, created.created_at);

    let archived = catalog.archive_project(created.id).expect("archivar");
    assert_eq!(archived.status, ProjectStatus::Archived);
    assert!(archived.archived_at.is_some());
    let archived_again = catalog
        .archive_project(created.id)
        .expect("archivar idempotente");
    assert_eq!(archived_again, archived);

    let active_default = catalog
        .search_projects(&ProjectSearch::default())
        .expect("buscar activos");
    assert_eq!(active_default.total_items, 0);
    let archived_search = catalog
        .search_projects(&ProjectSearch {
            status: ProjectStatusFilter::Archived,
            ..ProjectSearch::default()
        })
        .expect("buscar archivados");
    assert_eq!(archived_search.total_items, 1);
    assert_eq!(archived_search.items[0].id, created.id);

    let error = catalog
        .update_project(
            created.id,
            ProjectInput::new("No permitido", "Windows", "9.9.9"),
        )
        .expect_err("archivado no editable");
    assert_eq!(error, CatalogError::ProjectArchived);
    let error = catalog
        .archive_project(999_999)
        .expect_err("proyecto inexistente");
    assert_eq!(error, CatalogError::ProjectNotFound);

    let restored = catalog.unarchive_project(created.id).expect("desarchivar");
    assert_eq!(restored.status, ProjectStatus::Active);
    assert!(restored.archived_at.is_none());
    let restored_again = catalog.unarchive_project(created.id).expect("idempotente");
    assert_eq!(restored_again, restored);

    drop(catalog);
    let reopened = Catalog::open(&database).expect("reabrir catálogo");
    assert_eq!(reopened.schema_version().expect("versión"), 2);
    let persisted = reopened
        .get_project(created.id)
        .expect("proyecto persistido");
    assert_eq!(persisted.name, "Compra QA España");
    assert_eq!(persisted.description.as_deref(), Some("Regresión de pago"));
    assert_eq!(persisted.environment, "Windows 11 Pro 24H2");
    assert_eq!(persisted.version, "2.5.0");
    assert_eq!(persisted.status, ProjectStatus::Active);
    assert_eq!(persisted.created_at, created.created_at);
}

#[test]
fn project_input_validation_and_sensitive_text_rejection() {
    let mut catalog = Catalog::open_in_memory().expect("catálogo en memoria");
    let synthetic_token = "ghp_sintetico0000000000000000";

    let cases = [
        (
            ProjectInput::new("   ", "Windows 11", "1.0.0"),
            "name",
            "empty",
        ),
        (
            ProjectInput::new("Linea\nDos", "Windows 11", "1.0.0"),
            "name",
            "multiline",
        ),
        (
            ProjectInput::new("x".repeat(201), "Windows 11", "1.0.0"),
            "name",
            "too_long",
        ),
        (
            ProjectInput::new("Proyecto", "Windows 11", "1.0.0").with_description(synthetic_token),
            "description",
            "sensitive_content",
        ),
        (
            ProjectInput::new("Proyecto", synthetic_token, "1.0.0"),
            "environment",
            "sensitive_content",
        ),
        (
            ProjectInput::new("Proyecto", "Windows 11", synthetic_token),
            "version",
            "sensitive_content",
        ),
    ];

    for (input, field, reason) in cases {
        let error = catalog
            .create_project(input)
            .expect_err("entrada inválida rechazada");
        assert_eq!(error, CatalogError::InvalidProjectField { field, reason });
        assert!(!error.to_string().contains(synthetic_token));
        assert!(!format!("{error:?}").contains(synthetic_token));
    }
    assert_eq!(
        catalog
            .search_projects(&ProjectSearch::default())
            .expect("listado")
            .total_items,
        0
    );

    let created = catalog
        .create_project(ProjectInput::new("Seguro", "Windows 11", "1.0.0"))
        .expect("proyecto válido");
    let cleared = catalog
        .update_project(
            created.id,
            ProjectInput {
                name: "Seguro 2".to_owned(),
                description: Some("   ".to_owned()),
                environment: "Windows 11".to_owned(),
                version: "1.0.1".to_owned(),
            },
        )
        .expect("descripción vacía se normaliza a None");
    assert_eq!(cleared.description, None);
    assert_eq!(cleared.version, "1.0.1");
}

#[test]
fn pagination_parameters_are_validated() {
    let catalog = Catalog::open_in_memory().expect("catálogo en memoria");
    for (page, page_size, field, reason) in [
        (0, 20, "page", "must_be_positive"),
        (1, 0, "page_size", "out_of_range"),
        (1, 101, "page_size", "out_of_range"),
    ] {
        let error = catalog
            .search_projects(&ProjectSearch {
                page,
                page_size,
                ..ProjectSearch::default()
            })
            .expect_err("paginación inválida");
        assert_eq!(error, CatalogError::InvalidPage { field, reason });
    }
}

#[test]
fn migrations_are_idempotent_and_upgrade_from_v1() {
    let temp = TempDir::new("migraciones");
    let database = temp.path().join("v1.sqlite");

    {
        let connection = Connection::open(&database).expect("crear sqlite sintético");
        connection
            .execute_batch(
                "CREATE TABLE schema_migrations (
                    version INTEGER PRIMARY KEY NOT NULL,
                    name TEXT NOT NULL,
                    applied_at TEXT NOT NULL
                );
                INSERT INTO schema_migrations (version, name, applied_at)
                VALUES (1, 'initial_catalog', '2026-12-24T09:00:00.000Z');
                CREATE TABLE projects (
                    id INTEGER PRIMARY KEY AUTOINCREMENT,
                    name TEXT NOT NULL,
                    description TEXT,
                    environment TEXT NOT NULL,
                    version TEXT NOT NULL,
                    status TEXT NOT NULL CHECK (status IN ('active', 'archived')),
                    created_at TEXT NOT NULL,
                    updated_at TEXT NOT NULL,
                    archived_at TEXT,
                    CHECK (
                        (status = 'archived' AND archived_at IS NOT NULL)
                        OR (status = 'active' AND archived_at IS NULL)
                    )
                );
                CREATE TABLE project_references (
                    id INTEGER PRIMARY KEY AUTOINCREMENT,
                    project_id INTEGER NOT NULL REFERENCES projects(id) ON DELETE CASCADE,
                    kind TEXT NOT NULL CHECK (
                        kind IN ('validated_session_package', 'exported_incident_package')
                    ),
                    contract_version TEXT NOT NULL CHECK (contract_version IN ('0.2', '0.3')),
                    session_id TEXT NOT NULL,
                    source_session_sha256 TEXT NOT NULL CHECK (length(source_session_sha256) = 64),
                    package_sha256 TEXT NOT NULL CHECK (length(package_sha256) = 64),
                    manifest_sha256 TEXT CHECK (manifest_sha256 IS NULL OR length(manifest_sha256) = 64),
                    captured_at TEXT,
                    screenshot_count INTEGER NOT NULL CHECK (screenshot_count >= 0),
                    event_count INTEGER CHECK (event_count IS NULL OR event_count >= 0),
                    log_entry_count INTEGER NOT NULL CHECK (log_entry_count >= 0),
                    has_filtered_logs INTEGER NOT NULL CHECK (has_filtered_logs IN (0, 1)),
                    private_root TEXT NOT NULL CHECK (length(private_root) > 0),
                    state TEXT NOT NULL CHECK (state IN ('verified', 'missing', 'modified')),
                    state_reason TEXT,
                    registered_at TEXT NOT NULL,
                    checked_at TEXT,
                    UNIQUE (project_id, kind, contract_version, session_id, source_session_sha256, package_sha256),
                    UNIQUE (project_id, kind, private_root)
                );
                PRAGMA user_version = 1;",
            )
            .expect("crear esquema v1 sintético");
    }

    let mut catalog = Catalog::open(&database).expect("migrar v1 a v2");
    assert_eq!(catalog.schema_version().expect("versión"), 2);
    let project = catalog
        .create_project(ProjectInput::new("Migrado", "Windows 11", "1.0.0"))
        .expect("operar tras migrar");
    drop(catalog);

    let catalog = Catalog::open(&database).expect("reabrir sin reaplicar");
    assert_eq!(catalog.schema_version().expect("versión"), 2);
    assert_eq!(
        catalog.get_project(project.id).expect("proyecto").name,
        "Migrado"
    );
    drop(catalog);

    let connection = Connection::open(&database).expect("inspeccionar sqlite");
    let count: i64 = connection
        .query_row("SELECT COUNT(*) FROM schema_migrations", [], |row| {
            row.get(0)
        })
        .expect("contar migraciones");
    assert_eq!(count, 2);
    let version: i64 = connection
        .query_row("PRAGMA user_version", [], |row| row.get(0))
        .expect("leer user_version");
    assert_eq!(version, 2);
    let indexes: i64 = connection
        .query_row(
            "SELECT COUNT(*) FROM sqlite_master WHERE type = 'index' AND name LIKE 'idx_%'",
            [],
            |row| row.get(0),
        )
        .expect("contar índices");
    assert_eq!(indexes, 5);
}

#[test]
fn newer_schema_is_rejected_without_changes() {
    let temp = TempDir::new("esquema-futuro");
    let database = temp.path().join("futuro.sqlite");
    {
        let connection = Connection::open(&database).expect("crear sqlite sintético");
        connection
            .execute_batch("PRAGMA user_version = 99;")
            .expect("marcar versión futura");
    }
    let error = Catalog::open(&database).expect_err("versión futura rechazada");
    assert_eq!(
        error,
        CatalogError::UnsupportedSchemaVersion {
            found: 99,
            supported: 2
        }
    );
    assert!(!error
        .to_string()
        .contains(&temp.path().to_string_lossy().to_string()));
    let connection = Connection::open(&database).expect("reabrir sqlite");
    let version: i64 = connection
        .query_row("PRAGMA user_version", [], |row| row.get(0))
        .expect("leer versión");
    assert_eq!(version, 99);
}

#[test]
fn failed_migration_rolls_back() {
    let temp = TempDir::new("migracion-fallida");
    let database = temp.path().join("roto.sqlite");
    {
        let connection = Connection::open(&database).expect("crear sqlite sintético");
        connection
            .execute_batch(
                "CREATE TABLE schema_migrations (
                    version INTEGER PRIMARY KEY NOT NULL,
                    name TEXT NOT NULL,
                    applied_at TEXT NOT NULL
                );
                INSERT INTO schema_migrations (version, name, applied_at)
                VALUES (1, 'initial_catalog', '2026-12-24T09:00:00.000Z');
                PRAGMA user_version = 1;",
            )
            .expect("crear v1 incompleto");
    }
    let error = Catalog::open(&database).expect_err("migración 2 falla sin tablas");
    assert_eq!(error, CatalogError::MigrationFailed { version: 2 });
    let connection = Connection::open(&database).expect("reabrir sqlite");
    let version: i64 = connection
        .query_row("PRAGMA user_version", [], |row| row.get(0))
        .expect("leer versión");
    assert_eq!(version, 1);
    let count: i64 = connection
        .query_row("SELECT COUNT(*) FROM schema_migrations", [], |row| {
            row.get(0)
        })
        .expect("contar migraciones");
    assert_eq!(count, 1);
}
