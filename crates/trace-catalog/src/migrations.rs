//! Migraciones versionadas del esquema SQLite.
//!
//! Cada migración se aplica dentro de una transacción propia y queda
//! registrada en `schema_migrations` y en `PRAGMA user_version`. Reabrir una
//! base ya actualizada es idempotente; una base con versión futura se rechaza
//! sin modificarla.

use rusqlite::{params, Connection};

use crate::digest::now_utc_rfc3339;
use crate::error::CatalogError;
use crate::limits::SCHEMA_VERSION;

struct Migration {
    version: u32,
    name: &'static str,
    sql: &'static str,
}

const MIGRATION_1_SQL: &str = r#"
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
"#;

const MIGRATION_2_SQL: &str = r#"
CREATE INDEX idx_projects_status_name ON projects(status, name COLLATE NOCASE, id);
CREATE INDEX idx_projects_updated ON projects(updated_at DESC, id DESC);
CREATE INDEX idx_references_project_state ON project_references(project_id, state, id);
CREATE INDEX idx_references_project_session ON project_references(project_id, session_id);
CREATE INDEX idx_references_state ON project_references(state, id);
"#;

const MIGRATIONS: &[Migration] = &[
    Migration {
        version: 1,
        name: "initial_catalog",
        sql: MIGRATION_1_SQL,
    },
    Migration {
        version: 2,
        name: "search_and_check_indexes",
        sql: MIGRATION_2_SQL,
    },
];

pub(crate) fn user_version(conn: &Connection) -> Result<u32, CatalogError> {
    let raw: i64 = conn
        .query_row("PRAGMA user_version", [], |row| row.get(0))
        .map_err(|_| CatalogError::Database {
            operation: "read_schema_version",
        })?;
    u32::try_from(raw).map_err(|_| CatalogError::Database {
        operation: "read_schema_version",
    })
}

pub(crate) fn apply(conn: &mut Connection) -> Result<(), CatalogError> {
    let existing_version = user_version(conn)?;
    if existing_version > SCHEMA_VERSION {
        return Err(CatalogError::UnsupportedSchemaVersion {
            found: existing_version,
            supported: SCHEMA_VERSION,
        });
    }

    conn.execute_batch(
        "CREATE TABLE IF NOT EXISTS schema_migrations (
            version INTEGER PRIMARY KEY NOT NULL,
            name TEXT NOT NULL,
            applied_at TEXT NOT NULL
        );",
    )
    .map_err(|_| CatalogError::Database {
        operation: "create_schema_migrations",
    })?;

    let applied: Vec<u32> = {
        let mut statement = conn
            .prepare("SELECT version FROM schema_migrations ORDER BY version ASC")
            .map_err(|_| CatalogError::Database {
                operation: "read_migrations",
            })?;
        let rows = statement
            .query_map([], |row| row.get::<_, i64>(0))
            .map_err(|_| CatalogError::Database {
                operation: "read_migrations",
            })?;
        let mut versions = Vec::new();
        for row in rows {
            let raw = row.map_err(|_| CatalogError::Database {
                operation: "read_migrations",
            })?;
            let version = u32::try_from(raw).map_err(|_| CatalogError::Database {
                operation: "read_migrations",
            })?;
            if version > SCHEMA_VERSION {
                return Err(CatalogError::UnsupportedSchemaVersion {
                    found: version,
                    supported: SCHEMA_VERSION,
                });
            }
            versions.push(version);
        }
        versions
    };

    for migration in MIGRATIONS {
        if applied.contains(&migration.version) {
            continue;
        }
        let applied_at = now_utc_rfc3339().map_err(|_| CatalogError::MigrationFailed {
            version: migration.version,
        })?;
        let transaction = conn
            .transaction()
            .map_err(|_| CatalogError::MigrationFailed {
                version: migration.version,
            })?;
        transaction
            .execute_batch(migration.sql)
            .map_err(|_| CatalogError::MigrationFailed {
                version: migration.version,
            })?;
        transaction
            .execute(
                "INSERT INTO schema_migrations (version, name, applied_at) VALUES (?1, ?2, ?3)",
                params![migration.version, migration.name, applied_at],
            )
            .map_err(|_| CatalogError::MigrationFailed {
                version: migration.version,
            })?;
        transaction
            .execute_batch(&format!("PRAGMA user_version = {};", migration.version))
            .map_err(|_| CatalogError::MigrationFailed {
                version: migration.version,
            })?;
        transaction
            .commit()
            .map_err(|_| CatalogError::MigrationFailed {
                version: migration.version,
            })?;
    }
    Ok(())
}
