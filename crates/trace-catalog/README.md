# trace-catalog · catálogo local de proyectos QA y referencias TRACE

Biblioteca Rust autónoma con SQLite (`rusqlite` con SQLite empotrado) para
organizar proyectos QA y registrar referencias locales a paquetes TRACE ya
existentes:

- **Paquetes de sesión validados v0.2/v0.3**: directorio con `session.json`
  validado con los contratos reales de `trace-evidence` a través de
  `trace-incident::IncidentSession` (se rechazan v0.1, versiones desconocidas,
  campos desconocidos y sesiones inválidas).
- **Paquetes de incidente exportados**: directorio ya exportado por
  `trace-incident` y validado con `trace-analysis::IncidentPackage::open`
  (manifiesto, tamaños, SHA-256, PNG, pasos y logs filtrados).

No depende de Tauri, del escritorio, de la red, de JUMP ni de APIs de UI. No
escanea directorios ni descubre paquetes automáticamente: solo inspecciona la
raíz concreta que el anfitrión entrega en una llamada de registro o
verificación explícita.

## Garantías principales

- **Solo metadatos en la base de datos**: proyectos, entorno, versión,
  identificadores de sesión, contrato, recuentos y resúmenes SHA-256. Nunca se
  guardan fotos PNG, logs, credenciales ni textos de evidencia (títulos,
  captions, etiquetas UIA, esperado/observado, notas o mensajes).
- **Rutas privadas solo en backend**: la ruta canónica del paquete se conserva
  en la columna interna `private_root` para poder comprobar integridad, pero no
  aparece en ningún DTO serializable, resultado ni error.
- **Deduplicación por proyecto**: registrar dos veces el mismo artefacto
  devuelve la referencia existente con `deduplicated = true`. El mismo paquete
  puede vincularse a proyectos distintos. Reutilizar la misma ruta con otro
  contenido válido se rechaza con `path_already_linked` hasta desvincular.
- **Detección explícita de ausencias y modificaciones**: `Missing` si falta la
  raíz o el archivo principal; `Modified` si el paquete ya no valida o cambió
  su identidad, contrato o resúmenes. Los resúmenes esperados no se
  sobrescriben.
- **Desvincular sin borrar**: `unlink_reference` solo elimina la fila del
  catálogo; nunca borra, mueve ni modifica el paquete original.
- **Migraciones versionadas y atómicas** con rollback, idempotencia y rechazo de
  esquemas futuros.
- **`unsafe` prohibido** (`#![forbid(unsafe_code)]`) y toda la API pública
  documentada.

## Uso rápido

```rust
use std::path::Path;

use trace_catalog::{Catalog, ProjectInput, ProjectSearch};

fn ejemplo(
    database_path: &Path,
    proyecto: &std::path::Path,
    paquete_exportado: &std::path::Path,
) -> Result<(), trace_catalog::CatalogError> {
    let mut catalog = Catalog::open(database_path)?;

    let project = catalog.create_project(ProjectInput::new(
        "Checkout QA",
        "Windows 11 Pro 23H2",
        "2.4.0",
    ).with_description("Regresión de pagos"))?;

    // Registro explícito: la ruta solo se pasa al backend.
    let sesion = catalog.register_validated_session_package(project.id, proyecto)?;
    let incidente = catalog.register_exported_incident_package(project.id, paquete_exportado)?;
    let _ = (sesion.reference.id, incidente.reference.id);

    // Búsqueda paginada de proyectos activos.
    let pagina = catalog.search_projects(&ProjectSearch {
        text: Some("checkout".to_owned()),
        ..ProjectSearch::default()
    })?;
    let _ = (pagina.total_items, pagina.total_pages);

    // Comprobación explícita de integridad y desvinculación sin tocar archivos.
    let estado = catalog.verify_reference(incidente.reference.id)?;
    let _ = estado.state;
    let recibo = catalog.unlink_reference(sesion.reference.id)?;
    assert!(recibo.originals_preserved);
    Ok(())
}
```

## API

### Apertura y migraciones

- `Catalog::open(path)`: abre o crea el archivo SQLite, activa
  `foreign_keys`, `busy_timeout` y `secure_delete`, y aplica las migraciones
  pendientes. La ruta de la base es privada del backend y no aparece en
  errores.
- `Catalog::open_in_memory()`: catálogo efímero para pruebas o sesiones
  temporales.
- `Catalog::schema_version()`: versión aplicada (`SCHEMA_VERSION = 2`).

Migraciones:

1. `initial_catalog`: tablas `projects` y `project_references` con restricciones
   `CHECK`, claves foráneas, unicidad de artefacto y de ruta por proyecto/tipo.
2. `search_and_check_indexes`: índices de búsqueda, estado y comprobación.

Cada migración se registra en `schema_migrations` y en `PRAGMA user_version`
dentro de su propia transacción. Reabrir es idempotente; una versión futura se
rechaza con `unsupported_schema_version` sin modificar la base; un fallo se
revierte con `migration_failed { version }`.

### Proyectos

- `ProjectInput { name, description?, environment, version }`:
  - `name`: 1..=200 caracteres, una línea.
  - `description`: opcional, hasta 1000 caracteres, una línea; vacío se
    normaliza a `None`.
  - `environment`: 1..=120 caracteres, una línea.
  - `version`: 1..=80 caracteres, una línea.
  - Se recortan espacios y se rechazan controles, multilínea, longitudes
    excesivas y contenido sensible según `trace_evidence::has_sensitive_content`.
- `create_project(input) -> Project`
- `get_project(id) -> Project`
- `update_project(id, input) -> Project`: sustituye los cuatro campos; falla con
  `project_archived` si el proyecto está archivado.
- `archive_project(id)` / `unarchive_project(id)`: idempotentes. Un proyecto
  archivado no admite edición ni registro de paquetes; sí permite comprobar y
  desvincular referencias.
- `search_projects(&ProjectSearch) -> Page<Project>`:
  - `text` opcional (máx. 200 caracteres) busca sin distinguir mayúsculas ASCII
    en nombre, descripción, entorno, versión e identificadores de sesión de las
    referencias del proyecto; `%` y `_` son literales.
  - `status`: `active` (por defecto), `archived` o `all`.
  - `page` base 1 y `page_size` en `1..=100` (por defecto 1 y 20).
  - Orden estable: nombre sin distinguir mayúsculas ASCII y luego `id`.
  - `Page<T> { items, page, page_size, total_items, total_pages }`;
    `total_pages = 0` si no hay elementos.
  - No consulta el sistema de archivos.

### Referencias

- `register_validated_session_package(project_id, root) -> Registration`:
  - Inspecciona solo `root/session.json` con límite duro de 32 MiB, rechazando
    raíces no regulares, enlaces simbólicos, puntos de reanálisis y escapes.
  - Valida con `trace_incident::IncidentSession::parse_json_bytes` (contratos
    reales `trace-evidence` v0.2/v0.3).
  - Guarda: tipo, contrato, `session_id`, SHA-256 de `session.json`
    (`source_session_sha256` y `package_sha256`), `captured_at`, número de
    capturas del catálogo, número de eventos y ruta canónica privada.
- `register_exported_incident_package(project_id, root) -> Registration`:
  - Valida el paquete completo con `trace_analysis::IncidentPackage::open`
    (manifiesto, tamaños, SHA-256, PNG, `steps.json`, `filtered-logs.json`).
  - Guarda: tipo, contrato, `session_id`, `source_session_sha256`,
    `package_sha256` = SHA-256 de `manifest.json`, `manifest_sha256`, número de
    capturas exportadas, número de entradas de log filtradas y si incluye logs;
    nunca copia los archivos ni sus textos.
- `Registration { reference, deduplicated }`:
  - mismo proyecto + mismo artefacto (contrato, sesión y resúmenes) → devuelve
    la referencia existente con `deduplicated = true`;
  - mismo proyecto + misma ruta + otro artefacto → `path_already_linked`;
  - si una referencia equivalente estaba `missing`/`modified` y se registra de
    nuevo desde una ruta válida con el mismo artefacto, se actualiza su ruta
    privada y vuelve a `verified`;
  - mismo paquete en otro proyecto → referencia independiente.
- `get_reference(id) -> CatalogReference`
- `list_references(&ReferenceSearch) -> Page<CatalogReference>`:
  - `project_id` obligatorio, `text` opcional sobre `session_id` y versión de
    contrato, `state` (`all` por defecto, `verified`, `missing`, `modified`),
    paginación igual que proyectos y orden por `id` ascendente.
  - No consulta el sistema de archivos.
- `unlink_reference(id) -> UnlinkReceipt`: elimina solo la fila del catálogo y
  devuelve `originals_preserved = true`; nunca toca archivos o directorios.

`CatalogReference` contiene solo metadatos: `id`, `project_id`, `kind`,
`contract_version`, `session_id`, `source_session_sha256`, `package_sha256`,
`manifest_sha256?`, `captured_at?`, `screenshot_count`, `event_count?`,
`log_entry_count`, `has_filtered_logs`, `state`, `state_reason?`,
`registered_at` y `checked_at?`. No incluye rutas ni textos de evidencia.

### Comprobación de integridad

- `verify_reference(id) -> CatalogReference`
- `verify_project_references(project_id) -> Vec<CatalogReference>`
- `verify_all_references() -> Vec<CatalogReference>`: solo recorre raíces ya
  registradas; no escanea directorios ni descubre paquetes.

Estados y motivos estáticos:

- `verified`: el paquete valida y coinciden tipo, contrato, `session_id`,
  `manifest_sha256`, `package_sha256` y `source_session_sha256`.
- `missing`: `missing_root`, `missing_session_json` o `missing_manifest`.
- `modified`: el paquete existe pero falla la validación del contrato o cambia
  su identidad/contrato/resumen (`invalid_*`, `unsafe_*`,
  `contract_version_mismatch`, `session_identity_mismatch`,
  `manifest_digest_mismatch`, `package_digest_mismatch`,
  `source_session_digest_mismatch`, etc.).

La comprobación actualiza `state`, `state_reason` y `checked_at`, pero nunca
reescribe los resúmenes esperados ni modifica el paquete original. Un estado
`missing`/`modified` no es un error de la llamada: queda persistido en la
referencia. Volver a copiar el paquete original restaura `verified` al
comprobarlo.

### Errores

`CatalogError` tiene mensajes estáticos en español, `code()` ASCII estable y
serialización sin rutas, valores de campos, SQL ni contenido de paquetes.
Códigos principales:

`database_open`, `database_error`, `unsupported_schema_version`,
`migration_failed`, `invalid_project_field`, `invalid_search`, `invalid_page`,
`project_not_found`, `reference_not_found`, `project_archived`,
`invalid_package_root`, `invalid_session_package`, `invalid_incident_package`,
`path_already_linked`, `clock_unavailable`.

## Esquema SQLite

- `schema_migrations(version, name, applied_at)`.
- `projects(id, name, description, environment, version, status, created_at,
  updated_at, archived_at)`.
- `project_references(id, project_id, kind, contract_version, session_id,
  source_session_sha256, package_sha256, manifest_sha256, captured_at,
  screenshot_count, event_count, log_entry_count, has_filtered_logs,
  private_root, state, state_reason, registered_at, checked_at)`.

Todas las columnas son `TEXT` o `INTEGER`; no hay `BLOB` ni columnas para
imágenes, captions, logs, credenciales, notas o textos de evidencia. Las
restricciones `CHECK`, claves foráneas y unicidades se aplican en SQLite además
de en la API. `private_root` es la única columna con una ruta local y solo la
usan las operaciones backend de verificación.

## Privacidad, seguridad y límites

- La base SQLite no está cifrada: el anfitrión debe ubicarla en un directorio
  privado de la aplicación y proteger el archivo. `private_root` contiene rutas
  locales del backend; nunca se serializa ni se incluye en errores.
- El rechazo de credenciales en campos de proyecto usa la heurística de
  `trace-evidence`; no sustituye excluir secretos en origen.
- Un paquete de sesión solo acredita `session.json`: el catálogo no lee,
  almacena ni valida los PNG hermanos del bundle. Un paquete exportado se
  valida completo con `trace-analysis` (incluidos PNG y logs filtrados) en
  memoria, pero en la base solo quedan metadatos y resúmenes.
- Las comprobaciones de rutas rechazan enlaces simbólicos, puntos de reanálisis,
  rutas no regulares y escapes; no defienden contra mutaciones concurrentes
  maliciosas del sistema de archivos.
- La integridad es local y detecta cambios accidentales o sustituciones; no
  autentica ni firma el origen de los paquetes.
- La búsqueda de texto no distingue mayúsculas ASCII (`lower`/`instr` de
  SQLite); los caracteres no ASCII se comparan tal cual.
- `Catalog` mantiene una conexión SQLite y no es `Sync`: el anfitrión debe
  envolverlo en un `Mutex` y serializar escrituras.
- El catálogo no ejecuta procesos, no usa red, no toca el escritorio y no
  modifica ni elimina paquetes originales.

## Pruebas y verificación

Todas las pruebas son sintéticas (sesiones v0.2/v0.3 reales generadas en
memoria, PNG sintéticos, paquetes exportados por `trace-incident` y directorios
temporales propios); no usan datos reales, escritorio ni red.

```powershell
cd crates/trace-catalog
cargo fmt --all -- --check
cargo clippy --offline --all-targets -- -D warnings
cargo test --offline
```

Cobertura principal:

- `tests/persistence_and_lifecycle.rs`: alta, edición de entorno/versión,
  archivo/desarchivo, persistencia tras reapertura, validación de campos y
  páginas, migración v1→v2, idempotencia, rechazo de esquema futuro y rollback
  de migración fallida.
- `tests/search_and_dedup.rs`: búsqueda por nombre/descripción/entorno/versión/
  `session_id`, literales `%`/`_`, filtros de estado, paginación, deduplicación
  de sesiones y exportados, paquetes exportados distintos de la misma sesión y
  rechazo de misma ruta con contenido distinto.
- `tests/integrity_and_unlink.rs`: registro v0.2/v0.3 y exportados con
  metadatos esperados, rechazo de paquetes inválidos, detección de raíz/
  `session.json`/`manifest.json` ausentes, modificación de sesión, identidad,
  PNG y manifiesto, restauración a `verified`, lotes explícitos, desvinculación
  sin tocar originales y reglas de proyectos archivados.
- `tests/privacy_and_errors.rs`: escaneo del archivo SQLite y de todas sus
  celdas sin marcadores de evidencia, logs, PNG, credenciales ni columnas
  prohibidas; DTOs y errores sin rutas privadas; serialización estable de
  códigos; ruta privada solo en la columna interna; rechazo de secretos en
  campos de proyecto.

## Integración Tauri

Véase [`docs/TAURI-INTEGRATION.md`](docs/TAURI-INTEGRATION.md) para estado
gestionado, comandos propuestos, tipos TypeScript, selección nativa de rutas
solo en backend, manejo de errores sin rutas y pautas de concurrencia.

## Archivos del crate

| Ruta | Descripción |
| --- | --- |
| `src/lib.rs` | Documentación, módulos y reexportaciones públicas |
| `src/limits.rs` | Límites duros, constantes y versión de esquema |
| `src/error.rs` | `CatalogError` estático, códigos y serialización segura |
| `src/model.rs` | DTO de proyectos, referencias, búsquedas, páginas y recibos |
| `src/validation.rs` | Normalización y validación de entradas y paginación |
| `src/digest.rs` | SHA-256 y reloj UTC RFC 3339 sin dependencias extra |
| `src/fs_safe.rs` | Canonización y lectura acotada sin enlaces/reparse |
| `src/inspect.rs` | Validación con contratos existentes y comparación de resúmenes |
| `src/migrations.rs` | Migraciones SQLite versionadas y transaccionales |
| `src/store.rs` | Implementación de `Catalog` y consultas SQLite |
| `tests/common/mod.rs` | Fixtures sintéticos v0.2/v0.3 y paquetes exportados |
| `tests/*.rs` | Pruebas sintéticas de persistencia, integridad y privacidad |
| `docs/TAURI-INTEGRATION.md` | Guía de integración futura en el backend Tauri |
