//! Implementación SQLite del catálogo de proyectos y referencias.

use std::path::{Path, PathBuf};

use rusqlite::{params, Connection, OptionalExtension, Row};

use crate::digest::now_utc_rfc3339;
use crate::error::CatalogError;
use crate::inspect::{
    evaluate_inspection, inspect_kind, inspect_session_package, map_registration_failure,
    InspectedPackage, PackageMetadata,
};
use crate::migrations;
use crate::model::{
    CatalogReference, PackageContract, Page, Project, ProjectInput, ProjectSearch, ProjectStatus,
    ProjectStatusFilter, ReferenceKind, ReferenceSearch, ReferenceState, ReferenceStateFilter,
    Registration, UnlinkReceipt,
};
use crate::validation::{normalize_project, normalize_project_search, normalize_reference_search};

const PROJECT_COLUMNS: &str = "p.id, p.name, p.description, p.environment, p.version, p.status, \
     p.created_at, p.updated_at, p.archived_at, \
     (SELECT COUNT(*) FROM project_references r WHERE r.project_id = p.id) AS reference_count";

const REFERENCE_COLUMNS: &str = "r.id, r.project_id, r.kind, r.contract_version, r.session_id, \
     r.source_session_sha256, r.package_sha256, r.manifest_sha256, r.captured_at, \
     r.screenshot_count, r.event_count, r.log_entry_count, r.has_filtered_logs, r.state, \
     r.state_reason, r.registered_at, r.checked_at";

/// Catálogo SQLite de proyectos QA y referencias locales verificables.
///
/// La conexión no es compartida entre hilos: un anfitrión Tauri debe
/// envolverla en un `Mutex` y serializar las escrituras. Las rutas privadas de
/// los paquetes viven únicamente en la base de datos y nunca se exponen en
/// DTO ni en errores.
pub struct Catalog {
    conn: Connection,
}

impl std::fmt::Debug for Catalog {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.debug_struct("Catalog").finish_non_exhaustive()
    }
}

struct RawProject {
    id: i64,
    name: String,
    description: Option<String>,
    environment: String,
    version: String,
    status: String,
    created_at: String,
    updated_at: String,
    archived_at: Option<String>,
    reference_count: i64,
}

impl RawProject {
    fn decode(self) -> Result<Project, CatalogError> {
        let status = ProjectStatus::from_db(&self.status).ok_or(CatalogError::Database {
            operation: "decode_project",
        })?;
        let reference_count =
            u32::try_from(self.reference_count).map_err(|_| CatalogError::Database {
                operation: "decode_project",
            })?;
        Ok(Project {
            id: self.id,
            name: self.name,
            description: self.description,
            environment: self.environment,
            version: self.version,
            status,
            reference_count,
            created_at: self.created_at,
            updated_at: self.updated_at,
            archived_at: self.archived_at,
        })
    }
}

struct RawReference {
    id: i64,
    project_id: i64,
    kind: String,
    contract_version: String,
    session_id: String,
    source_session_sha256: String,
    package_sha256: String,
    manifest_sha256: Option<String>,
    captured_at: Option<String>,
    screenshot_count: i64,
    event_count: Option<i64>,
    log_entry_count: i64,
    has_filtered_logs: i64,
    state: String,
    state_reason: Option<String>,
    registered_at: String,
    checked_at: Option<String>,
}

impl RawReference {
    fn decode(self) -> Result<CatalogReference, CatalogError> {
        let kind = ReferenceKind::from_db(&self.kind).ok_or(CatalogError::Database {
            operation: "decode_reference",
        })?;
        let contract_version =
            PackageContract::parse(&self.contract_version).ok_or(CatalogError::Database {
                operation: "decode_reference",
            })?;
        let state = ReferenceState::from_db(&self.state).ok_or(CatalogError::Database {
            operation: "decode_reference",
        })?;
        let screenshot_count =
            u32::try_from(self.screenshot_count).map_err(|_| CatalogError::Database {
                operation: "decode_reference",
            })?;
        let event_count = self
            .event_count
            .map(u32::try_from)
            .transpose()
            .map_err(|_| CatalogError::Database {
                operation: "decode_reference",
            })?;
        let log_entry_count =
            u32::try_from(self.log_entry_count).map_err(|_| CatalogError::Database {
                operation: "decode_reference",
            })?;
        let has_filtered_logs = match self.has_filtered_logs {
            0 => false,
            1 => true,
            _ => {
                return Err(CatalogError::Database {
                    operation: "decode_reference",
                });
            }
        };
        Ok(CatalogReference {
            id: self.id,
            project_id: self.project_id,
            kind,
            contract_version,
            session_id: self.session_id,
            source_session_sha256: self.source_session_sha256,
            package_sha256: self.package_sha256,
            manifest_sha256: self.manifest_sha256,
            captured_at: self.captured_at,
            screenshot_count,
            event_count,
            log_entry_count,
            has_filtered_logs,
            state,
            state_reason: self.state_reason,
            registered_at: self.registered_at,
            checked_at: self.checked_at,
        })
    }
}

struct ReferenceWithRoot {
    reference: CatalogReference,
    private_root: String,
}

fn project_from_row(row: &Row<'_>) -> rusqlite::Result<RawProject> {
    Ok(RawProject {
        id: row.get(0)?,
        name: row.get(1)?,
        description: row.get(2)?,
        environment: row.get(3)?,
        version: row.get(4)?,
        status: row.get(5)?,
        created_at: row.get(6)?,
        updated_at: row.get(7)?,
        archived_at: row.get(8)?,
        reference_count: row.get(9)?,
    })
}

fn reference_from_row(row: &Row<'_>) -> rusqlite::Result<RawReference> {
    Ok(RawReference {
        id: row.get(0)?,
        project_id: row.get(1)?,
        kind: row.get(2)?,
        contract_version: row.get(3)?,
        session_id: row.get(4)?,
        source_session_sha256: row.get(5)?,
        package_sha256: row.get(6)?,
        manifest_sha256: row.get(7)?,
        captured_at: row.get(8)?,
        screenshot_count: row.get(9)?,
        event_count: row.get(10)?,
        log_entry_count: row.get(11)?,
        has_filtered_logs: row.get(12)?,
        state: row.get(13)?,
        state_reason: row.get(14)?,
        registered_at: row.get(15)?,
        checked_at: row.get(16)?,
    })
}

fn reference_with_root_from_row(row: &Row<'_>) -> rusqlite::Result<RawReferenceWithRoot> {
    Ok(RawReferenceWithRoot {
        raw: reference_from_row(row)?,
        private_root: row.get(17)?,
    })
}

struct RawReferenceWithRoot {
    raw: RawReference,
    private_root: String,
}

fn configure_connection(conn: &Connection) -> Result<(), CatalogError> {
    conn.execute_batch(
        "PRAGMA foreign_keys = ON; PRAGMA busy_timeout = 5000; PRAGMA secure_delete = ON;",
    )
    .map_err(|_| CatalogError::Database {
        operation: "configure_connection",
    })
}

fn db_error(operation: &'static str) -> CatalogError {
    CatalogError::Database { operation }
}

fn project_by_id_conn(conn: &Connection, id: i64) -> Result<Project, CatalogError> {
    let raw = conn
        .query_row(
            &format!("SELECT {PROJECT_COLUMNS} FROM projects p WHERE p.id = ?1"),
            params![id],
            project_from_row,
        )
        .optional()
        .map_err(|_| db_error("fetch_project"))?
        .ok_or(CatalogError::ProjectNotFound)?;
    raw.decode()
}

fn project_status_conn(conn: &Connection, id: i64) -> Result<ProjectStatus, CatalogError> {
    let raw: Option<String> = conn
        .query_row(
            "SELECT status FROM projects WHERE id = ?1",
            params![id],
            |row| row.get(0),
        )
        .optional()
        .map_err(|_| db_error("fetch_project_status"))?;
    match raw {
        Some(status) => ProjectStatus::from_db(&status).ok_or(CatalogError::Database {
            operation: "decode_project",
        }),
        None => Err(CatalogError::ProjectNotFound),
    }
}

fn ensure_project_exists_conn(conn: &Connection, id: i64) -> Result<(), CatalogError> {
    let exists: Option<i64> = conn
        .query_row("SELECT 1 FROM projects WHERE id = ?1", params![id], |row| {
            row.get(0)
        })
        .optional()
        .map_err(|_| db_error("fetch_project"))?;
    exists.map(|_| ()).ok_or(CatalogError::ProjectNotFound)
}

fn reference_by_id_conn(conn: &Connection, id: i64) -> Result<CatalogReference, CatalogError> {
    let raw = conn
        .query_row(
            &format!("SELECT {REFERENCE_COLUMNS} FROM project_references r WHERE r.id = ?1"),
            params![id],
            reference_from_row,
        )
        .optional()
        .map_err(|_| db_error("fetch_reference"))?
        .ok_or(CatalogError::ReferenceNotFound)?;
    raw.decode()
}

fn reference_with_root_by_id(
    conn: &Connection,
    id: i64,
) -> Result<ReferenceWithRoot, CatalogError> {
    let raw = conn
        .query_row(
            &format!(
                "SELECT {REFERENCE_COLUMNS}, r.private_root FROM project_references r WHERE r.id = ?1"
            ),
            params![id],
            reference_with_root_from_row,
        )
        .optional()
        .map_err(|_| db_error("fetch_reference"))?
        .ok_or(CatalogError::ReferenceNotFound)?;
    let reference = raw.raw.decode()?;
    Ok(ReferenceWithRoot {
        reference,
        private_root: raw.private_root,
    })
}

fn canonical_root_string(inspected: &InspectedPackage) -> Result<String, CatalogError> {
    inspected
        .canonical_root
        .to_str()
        .map(str::to_owned)
        .ok_or(CatalogError::InvalidPackageRoot)
}

impl Catalog {
    /// Abre o crea el archivo SQLite indicado y aplica las migraciones pendientes.
    ///
    /// La ruta de la base de datos es privada del backend y nunca aparece en
    /// errores. Un esquema más nuevo que [`crate::limits::SCHEMA_VERSION`] se
    /// rechaza sin modificar la base.
    pub fn open(path: impl AsRef<Path>) -> Result<Self, CatalogError> {
        let mut conn = Connection::open(path).map_err(|_| CatalogError::DatabaseOpen)?;
        configure_connection(&conn)?;
        migrations::apply(&mut conn)?;
        Ok(Self { conn })
    }

    /// Abre un catálogo SQLite en memoria, útil para pruebas y sesiones efímeras.
    pub fn open_in_memory() -> Result<Self, CatalogError> {
        let mut conn = Connection::open_in_memory().map_err(|_| CatalogError::DatabaseOpen)?;
        configure_connection(&conn)?;
        migrations::apply(&mut conn)?;
        Ok(Self { conn })
    }

    /// Devuelve la versión de esquema aplicada en la base de datos.
    pub fn schema_version(&self) -> Result<u32, CatalogError> {
        migrations::user_version(&self.conn)
    }

    /// Da de alta un proyecto QA activo.
    pub fn create_project(&mut self, input: ProjectInput) -> Result<Project, CatalogError> {
        let normalized = normalize_project(input)?;
        let now = now_utc_rfc3339()?;
        self.conn
            .execute(
                "INSERT INTO projects (
                    name, description, environment, version, status, created_at, updated_at, archived_at
                 ) VALUES (?1, ?2, ?3, ?4, 'active', ?5, ?5, NULL)",
                params![
                    normalized.name,
                    normalized.description,
                    normalized.environment,
                    normalized.version,
                    now,
                ],
            )
            .map_err(|_| db_error("insert_project"))?;
        let id = self.conn.last_insert_rowid();
        project_by_id_conn(&self.conn, id)
    }

    /// Devuelve un proyecto por identificador, esté activo o archivado.
    pub fn get_project(&self, project_id: i64) -> Result<Project, CatalogError> {
        project_by_id_conn(&self.conn, project_id)
    }

    /// Sustituye nombre, descripción, entorno y versión de un proyecto activo.
    ///
    /// Un proyecto archivado no se puede editar: primero debe desarchivarse.
    pub fn update_project(
        &mut self,
        project_id: i64,
        input: ProjectInput,
    ) -> Result<Project, CatalogError> {
        match project_status_conn(&self.conn, project_id)? {
            ProjectStatus::Active => {}
            ProjectStatus::Archived => return Err(CatalogError::ProjectArchived),
        }
        let normalized = normalize_project(input)?;
        let now = now_utc_rfc3339()?;
        self.conn
            .execute(
                "UPDATE projects
                 SET name = ?1, description = ?2, environment = ?3, version = ?4, updated_at = ?5
                 WHERE id = ?6",
                params![
                    normalized.name,
                    normalized.description,
                    normalized.environment,
                    normalized.version,
                    now,
                    project_id,
                ],
            )
            .map_err(|_| db_error("update_project"))?;
        project_by_id_conn(&self.conn, project_id)
    }

    /// Archiva un proyecto de forma idempotente.
    ///
    /// Las referencias se conservan; el proyecto deja de aparecer en la
    /// búsqueda activa por defecto y no admite ediciones ni altas de paquetes.
    pub fn archive_project(&mut self, project_id: i64) -> Result<Project, CatalogError> {
        let existing = project_by_id_conn(&self.conn, project_id)?;
        if existing.status == ProjectStatus::Archived {
            return Ok(existing);
        }
        let now = now_utc_rfc3339()?;
        self.conn
            .execute(
                "UPDATE projects
                 SET status = 'archived', archived_at = ?1, updated_at = ?1
                 WHERE id = ?2",
                params![now, project_id],
            )
            .map_err(|_| db_error("archive_project"))?;
        project_by_id_conn(&self.conn, project_id)
    }

    /// Devuelve un proyecto archivado al estado activo de forma idempotente.
    pub fn unarchive_project(&mut self, project_id: i64) -> Result<Project, CatalogError> {
        let existing = project_by_id_conn(&self.conn, project_id)?;
        if existing.status == ProjectStatus::Active {
            return Ok(existing);
        }
        let now = now_utc_rfc3339()?;
        self.conn
            .execute(
                "UPDATE projects
                 SET status = 'active', archived_at = NULL, updated_at = ?1
                 WHERE id = ?2",
                params![now, project_id],
            )
            .map_err(|_| db_error("unarchive_project"))?;
        project_by_id_conn(&self.conn, project_id)
    }

    /// Busca proyectos con filtro de texto, estado y paginación.
    ///
    /// El texto se compara sin distinguir mayúsculas ASCII en nombre,
    /// descripción, entorno, versión e identificadores de sesión de las
    /// referencias vinculadas. La búsqueda no toca el sistema de archivos.
    pub fn search_projects(&self, search: &ProjectSearch) -> Result<Page<Project>, CatalogError> {
        let normalized = normalize_project_search(search)?;
        let status_clause = match search.status {
            ProjectStatusFilter::Active => " AND p.status = 'active'",
            ProjectStatusFilter::Archived => " AND p.status = 'archived'",
            ProjectStatusFilter::All => "",
        };
        let where_clause = format!(
            " WHERE (
                ?1 IS NULL
                OR instr(lower(p.name), lower(?1)) > 0
                OR instr(lower(COALESCE(p.description, '')), lower(?1)) > 0
                OR instr(lower(p.environment), lower(?1)) > 0
                OR instr(lower(p.version), lower(?1)) > 0
                OR EXISTS (
                    SELECT 1 FROM project_references r
                    WHERE r.project_id = p.id
                      AND instr(lower(r.session_id), lower(?1)) > 0
                )
            ){status_clause}"
        );
        let text = normalized.text.as_deref();
        let total_raw: i64 = self
            .conn
            .query_row(
                &format!("SELECT COUNT(*) FROM projects p{where_clause}"),
                params![text],
                |row| row.get(0),
            )
            .map_err(|_| db_error("count_projects"))?;
        let total_items = u64::try_from(total_raw).map_err(|_| db_error("count_projects"))?;

        let mut statement = self
            .conn
            .prepare(&format!(
                "SELECT {PROJECT_COLUMNS} FROM projects p{where_clause}
                 ORDER BY p.name COLLATE NOCASE ASC, p.id ASC
                 LIMIT ?2 OFFSET ?3"
            ))
            .map_err(|_| db_error("search_projects"))?;
        let rows = statement
            .query_map(
                params![text, i64::from(search.page_size), normalized.offset],
                project_from_row,
            )
            .map_err(|_| db_error("search_projects"))?;
        let mut items = Vec::new();
        for row in rows {
            let raw = row.map_err(|_| db_error("search_projects"))?;
            items.push(raw.decode()?);
        }
        Ok(Page::new(items, search.page, search.page_size, total_items))
    }

    /// Registra explícitamente un paquete de sesión validado v0.2/v0.3.
    ///
    /// Solo se lee `session.json` de la raíz indicada y se valida con el
    /// contrato real de `trace-evidence`. No se recorre el resto del
    /// directorio ni se buscan paquetes automáticamente. Repetir el mismo
    /// paquete devuelve la referencia existente con `deduplicated = true`.
    pub fn register_validated_session_package(
        &mut self,
        project_id: i64,
        root: &Path,
    ) -> Result<Registration, CatalogError> {
        match project_status_conn(&self.conn, project_id)? {
            ProjectStatus::Active => {}
            ProjectStatus::Archived => return Err(CatalogError::ProjectArchived),
        }
        let inspected = inspect_session_package(root).map_err(|failure| {
            map_registration_failure(ReferenceKind::ValidatedSessionPackage, failure)
        })?;
        let private_root = canonical_root_string(&inspected)?;
        self.insert_reference(project_id, inspected.metadata, private_root)
    }

    /// Registra explícitamente un paquete de incidente ya exportado.
    ///
    /// La raíz debe apuntar a un paquete validado por los contratos existentes
    /// (`trace-analysis` verifica manifiesto, pasos, PNG y logs filtrados).
    /// Solo se guardan metadatos estructurales y resúmenes; no se copian
    /// imágenes, logs ni textos al catálogo.
    pub fn register_exported_incident_package(
        &mut self,
        project_id: i64,
        root: &Path,
    ) -> Result<Registration, CatalogError> {
        match project_status_conn(&self.conn, project_id)? {
            ProjectStatus::Active => {}
            ProjectStatus::Archived => return Err(CatalogError::ProjectArchived),
        }
        let inspected =
            inspect_kind(ReferenceKind::ExportedIncidentPackage, root).map_err(|failure| {
                map_registration_failure(ReferenceKind::ExportedIncidentPackage, failure)
            })?;
        let private_root = canonical_root_string(&inspected)?;
        self.insert_reference(project_id, inspected.metadata, private_root)
    }

    fn insert_reference(
        &mut self,
        project_id: i64,
        metadata: PackageMetadata,
        private_root: String,
    ) -> Result<Registration, CatalogError> {
        let now = now_utc_rfc3339()?;
        let transaction = self
            .conn
            .transaction()
            .map_err(|_| db_error("begin_register_reference"))?;
        match project_status_conn(&transaction, project_id)? {
            ProjectStatus::Active => {}
            ProjectStatus::Archived => return Err(CatalogError::ProjectArchived),
        }

        let existing_by_path = transaction
            .query_row(
                &format!(
                    "SELECT {REFERENCE_COLUMNS} FROM project_references r
                     WHERE r.project_id = ?1 AND r.kind = ?2 AND r.private_root = ?3"
                ),
                params![project_id, metadata.kind.as_db(), private_root],
                reference_from_row,
            )
            .optional()
            .map_err(|_| db_error("find_reference_by_path"))?;
        if let Some(raw) = existing_by_path {
            let existing = raw.decode()?;
            let same_artifact = existing.contract_version == metadata.contract_version
                && existing.session_id == metadata.session_id
                && existing.source_session_sha256 == metadata.source_session_sha256
                && existing.package_sha256 == metadata.package_sha256;
            if !same_artifact {
                return Err(CatalogError::PathAlreadyLinked);
            }
            transaction
                .execute(
                    "UPDATE project_references
                     SET state = 'verified', state_reason = NULL, checked_at = ?1
                     WHERE id = ?2",
                    params![now, existing.id],
                )
                .map_err(|_| db_error("refresh_reference"))?;
            let reference = reference_by_id_conn(&transaction, existing.id)?;
            transaction
                .commit()
                .map_err(|_| db_error("commit_register_reference"))?;
            return Ok(Registration {
                reference,
                deduplicated: true,
            });
        }

        let existing_by_artifact = transaction
            .query_row(
                &format!(
                    "SELECT {REFERENCE_COLUMNS} FROM project_references r
                     WHERE r.project_id = ?1 AND r.kind = ?2 AND r.contract_version = ?3
                       AND r.session_id = ?4 AND r.source_session_sha256 = ?5
                       AND r.package_sha256 = ?6"
                ),
                params![
                    project_id,
                    metadata.kind.as_db(),
                    metadata.contract_version.as_str(),
                    metadata.session_id,
                    metadata.source_session_sha256,
                    metadata.package_sha256,
                ],
                reference_from_row,
            )
            .optional()
            .map_err(|_| db_error("find_reference_by_artifact"))?;
        if let Some(raw) = existing_by_artifact {
            let existing = raw.decode()?;
            if existing.state != ReferenceState::Verified {
                transaction
                    .execute(
                        "UPDATE project_references
                         SET private_root = ?1, state = 'verified', state_reason = NULL,
                             checked_at = ?2
                         WHERE id = ?3",
                        params![private_root, now, existing.id],
                    )
                    .map_err(|_| db_error("refresh_reference"))?;
                let reference = reference_by_id_conn(&transaction, existing.id)?;
                transaction
                    .commit()
                    .map_err(|_| db_error("commit_register_reference"))?;
                return Ok(Registration {
                    reference,
                    deduplicated: true,
                });
            }
            return Ok(Registration {
                reference: existing,
                deduplicated: true,
            });
        }

        let has_filtered_logs = if metadata.has_filtered_logs {
            1_i64
        } else {
            0_i64
        };
        transaction
            .execute(
                "INSERT INTO project_references (
                    project_id, kind, contract_version, session_id,
                    source_session_sha256, package_sha256, manifest_sha256, captured_at,
                    screenshot_count, event_count, log_entry_count, has_filtered_logs,
                    private_root, state, state_reason, registered_at, checked_at
                 ) VALUES (
                    ?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13,
                    'verified', NULL, ?14, ?14
                 )",
                params![
                    project_id,
                    metadata.kind.as_db(),
                    metadata.contract_version.as_str(),
                    metadata.session_id.as_str(),
                    metadata.source_session_sha256.as_str(),
                    metadata.package_sha256.as_str(),
                    metadata.manifest_sha256.as_deref(),
                    metadata.captured_at.as_deref(),
                    i64::from(metadata.screenshot_count),
                    metadata.event_count.map(i64::from),
                    i64::from(metadata.log_entry_count),
                    has_filtered_logs,
                    private_root.as_str(),
                    now.as_str(),
                ],
            )
            .map_err(|_| db_error("insert_reference"))?;
        let id = transaction.last_insert_rowid();
        transaction
            .execute(
                "UPDATE projects SET updated_at = ?1 WHERE id = ?2",
                params![now, project_id],
            )
            .map_err(|_| db_error("touch_project"))?;
        let reference = reference_by_id_conn(&transaction, id)?;
        transaction
            .commit()
            .map_err(|_| db_error("commit_register_reference"))?;
        Ok(Registration {
            reference,
            deduplicated: false,
        })
    }

    /// Devuelve una referencia por identificador, sin consultar el sistema de archivos.
    pub fn get_reference(&self, reference_id: i64) -> Result<CatalogReference, CatalogError> {
        reference_by_id_conn(&self.conn, reference_id)
    }

    /// Resuelve la raíz privada de una referencia para uso interno del anfitrión.
    ///
    /// El anfitrión backend puede usar esta ruta para abrir en revisión una
    /// sesión previamente verificada. La ruta no debe serializarse, registrarse
    /// ni enviarse al frontend; el catálogo no comprueba aquí la integridad ni
    /// modifica el paquete.
    pub fn resolve_reference_root(&self, reference_id: i64) -> Result<PathBuf, CatalogError> {
        reference_with_root_by_id(&self.conn, reference_id)
            .map(|record| PathBuf::from(record.private_root))
    }

    /// Lista o busca referencias de un proyecto con paginación.
    ///
    /// No verifica archivos: el estado mostrado es el de la última comprobación
    /// explícita (`verify_reference` o `verify_project_references`).
    pub fn list_references(
        &self,
        search: &ReferenceSearch,
    ) -> Result<Page<CatalogReference>, CatalogError> {
        ensure_project_exists_conn(&self.conn, search.project_id)?;
        let normalized = normalize_reference_search(search)?;
        let state_clause = match search.state {
            ReferenceStateFilter::All => "",
            ReferenceStateFilter::Verified => " AND r.state = 'verified'",
            ReferenceStateFilter::Missing => " AND r.state = 'missing'",
            ReferenceStateFilter::Modified => " AND r.state = 'modified'",
        };
        let where_clause = format!(
            " WHERE r.project_id = ?1
              AND (
                ?2 IS NULL
                OR instr(lower(r.session_id), lower(?2)) > 0
                OR instr(lower(r.contract_version), lower(?2)) > 0
              ){state_clause}"
        );
        let text = normalized.text.as_deref();
        let total_raw: i64 = self
            .conn
            .query_row(
                &format!("SELECT COUNT(*) FROM project_references r{where_clause}"),
                params![search.project_id, text],
                |row| row.get(0),
            )
            .map_err(|_| db_error("count_references"))?;
        let total_items = u64::try_from(total_raw).map_err(|_| db_error("count_references"))?;

        let mut statement = self
            .conn
            .prepare(&format!(
                "SELECT {REFERENCE_COLUMNS} FROM project_references r{where_clause}
                 ORDER BY r.id ASC
                 LIMIT ?3 OFFSET ?4"
            ))
            .map_err(|_| db_error("list_references"))?;
        let rows = statement
            .query_map(
                params![
                    search.project_id,
                    text,
                    i64::from(search.page_size),
                    normalized.offset,
                ],
                reference_from_row,
            )
            .map_err(|_| db_error("list_references"))?;
        let mut items = Vec::new();
        for row in rows {
            let raw = row.map_err(|_| db_error("list_references"))?;
            items.push(raw.decode()?);
        }
        Ok(Page::new(items, search.page, search.page_size, total_items))
    }

    /// Desvincula una referencia del catálogo sin tocar el paquete original.
    ///
    /// Solo elimina la fila de la base de datos. Nunca borra, mueve ni
    /// modifica archivos o directorios del sistema.
    pub fn unlink_reference(&mut self, reference_id: i64) -> Result<UnlinkReceipt, CatalogError> {
        let now = now_utc_rfc3339()?;
        let transaction = self
            .conn
            .transaction()
            .map_err(|_| db_error("begin_unlink_reference"))?;
        let row: Option<(i64, String, String)> = transaction
            .query_row(
                "SELECT project_id, kind, session_id FROM project_references WHERE id = ?1",
                params![reference_id],
                |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)),
            )
            .optional()
            .map_err(|_| db_error("fetch_reference"))?;
        let Some((project_id, kind_raw, session_id)) = row else {
            return Err(CatalogError::ReferenceNotFound);
        };
        let kind = ReferenceKind::from_db(&kind_raw).ok_or(CatalogError::Database {
            operation: "decode_reference",
        })?;
        transaction
            .execute(
                "DELETE FROM project_references WHERE id = ?1",
                params![reference_id],
            )
            .map_err(|_| db_error("delete_reference"))?;
        transaction
            .execute(
                "UPDATE projects SET updated_at = ?1 WHERE id = ?2",
                params![now, project_id],
            )
            .map_err(|_| db_error("touch_project"))?;
        transaction
            .commit()
            .map_err(|_| db_error("commit_unlink_reference"))?;
        Ok(UnlinkReceipt {
            reference_id,
            project_id,
            kind,
            session_id,
            originals_preserved: true,
        })
    }

    /// Comprueba explícitamente una referencia contra su paquete original.
    ///
    /// Devuelve la referencia actualizada con estado `verified`, `missing` o
    /// `modified` y un motivo estático. Un paquete ausente o modificado no
    /// produce un error de la operación: queda marcado en el catálogo. No
    /// actualiza los resúmenes esperados ni escribe en el paquete.
    pub fn verify_reference(
        &mut self,
        reference_id: i64,
    ) -> Result<CatalogReference, CatalogError> {
        let record = reference_with_root_by_id(&self.conn, reference_id)?;
        let inspected = inspect_kind(record.reference.kind, Path::new(&record.private_root));
        let (state, reason) = match inspected {
            Ok(inspected) => match evaluate_inspection(&record.reference, &inspected.metadata) {
                Ok(()) => (ReferenceState::Verified, None),
                Err(failure) => (failure.state, Some(failure.reason.to_owned())),
            },
            Err(failure) => (failure.state, Some(failure.reason.to_owned())),
        };
        let now = now_utc_rfc3339()?;
        self.conn
            .execute(
                "UPDATE project_references
                 SET state = ?1, state_reason = ?2, checked_at = ?3
                 WHERE id = ?4",
                params![state.as_db(), reason, now, reference_id],
            )
            .map_err(|_| db_error("update_reference_state"))?;
        reference_by_id_conn(&self.conn, reference_id)
    }

    /// Comprueba explícitamente todas las referencias de un proyecto.
    pub fn verify_project_references(
        &mut self,
        project_id: i64,
    ) -> Result<Vec<CatalogReference>, CatalogError> {
        ensure_project_exists_conn(&self.conn, project_id)?;
        let ids: Vec<i64> = {
            let mut statement = self
                .conn
                .prepare("SELECT id FROM project_references WHERE project_id = ?1 ORDER BY id ASC")
                .map_err(|_| db_error("list_reference_ids"))?;
            let rows = statement
                .query_map(params![project_id], |row| row.get::<_, i64>(0))
                .map_err(|_| db_error("list_reference_ids"))?;
            let mut ids = Vec::new();
            for row in rows {
                ids.push(row.map_err(|_| db_error("list_reference_ids"))?);
            }
            ids
        };
        let mut references = Vec::with_capacity(ids.len());
        for id in ids {
            references.push(self.verify_reference(id)?);
        }
        Ok(references)
    }

    /// Comprueba explícitamente todas las referencias registradas en el catálogo.
    ///
    /// Solo recorre las raíces ya registradas; no escanea directorios ni
    /// descubre paquetes nuevos.
    pub fn verify_all_references(&mut self) -> Result<Vec<CatalogReference>, CatalogError> {
        let ids: Vec<i64> = {
            let mut statement = self
                .conn
                .prepare("SELECT id FROM project_references ORDER BY id ASC")
                .map_err(|_| db_error("list_reference_ids"))?;
            let rows = statement
                .query_map([], |row| row.get::<_, i64>(0))
                .map_err(|_| db_error("list_reference_ids"))?;
            let mut ids = Vec::new();
            for row in rows {
                ids.push(row.map_err(|_| db_error("list_reference_ids"))?);
            }
            ids
        };
        let mut references = Vec::with_capacity(ids.len());
        for id in ids {
            references.push(self.verify_reference(id)?);
        }
        Ok(references)
    }
}
