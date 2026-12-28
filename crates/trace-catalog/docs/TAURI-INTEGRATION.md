# Integración futura de `trace-catalog` en Tauri

Documento técnico para integrar `crates/trace-catalog/` en el backend de
TRACE. **Nada de Tauri ni del frontend se modifica en esta entrega**: la
integración debe hacerse en una tarea posterior y `trace-catalog` sigue siendo
un crate independiente, sin dependencia de Tauri, JUMP ni APIs de escritorio.

Regla principal: **el frontend nunca recibe rutas privadas**. La ruta de la
base SQLite, las rutas canónicas de los paquetes y los errores internos viven
solo en el backend. Los DTO de `trace-catalog` ya están diseñados sin rutas y
`CatalogError` solo contiene códigos, campos lógicos y motivos estáticos.

## 1. Dependencia y estado propuesto

En `src-tauri/Cargo.toml`:

```toml
trace-catalog = { path = "../crates/trace-catalog" }
```

En el backend Tauri se propone un estado gestionado con una única conexión
SQLite protegida por un `Mutex` (o `Arc<Mutex<Catalog>>` si se usa
`spawn_blocking`):

```rust
use std::path::PathBuf;
use std::sync::Mutex;

use trace_catalog::Catalog;

struct CatalogState {
    // Ruta privada de la base; nunca se serializa ni se registra en logs.
    database_path: PathBuf,
    catalog: Mutex<Catalog>,
}

impl CatalogState {
    fn open(database_path: PathBuf) -> Result<Self, trace_catalog::CatalogError> {
        let catalog = Catalog::open(&database_path)?;
        Ok(Self {
            database_path,
            catalog: Mutex::new(catalog),
        })
    }
}
```

Recomendaciones:

- Resolver `database_path` en el backend a partir del directorio de datos de la
  aplicación (por ejemplo, `app.path().app_data_dir()` en Tauri 2) y un nombre
  fijo como `trace-catalog.sqlite3`. No aceptar rutas de base desde el
  frontend.
- Crear el directorio padre en el backend antes de `Catalog::open`; el crate no
  crea directorios padre.
- No incluir `database_path` en eventos, logs, telemetría, respuestas ni
  mensajes de error. `CatalogError` ya lo garantiza.
- `Catalog` es `Send` pero no `Sync`; serializar todas las operaciones con el
  `Mutex`. Para operaciones que leen paquetes (registro y verificación), usar
  `tauri::async_runtime::spawn_blocking` o un hilo dedicado si la UI debe seguir
  fluida.
- Al fallar la apertura o una migración, mostrar el código estático
  (`error.code()`) y un mensaje seguro; no concatenar rutas ni detalles de
  SQLite.

## 2. Errores seguros para comandos Tauri

`CatalogError` implementa `Serialize`, pero para una API estable conviene
traducirlo a un DTO propio con `code` y `message`:

```rust
use serde::Serialize;
use trace_catalog::CatalogError;

#[derive(Debug, Serialize)]
struct CatalogErrorDto {
    code: &'static str,
    message: String,
}

impl From<CatalogError> for CatalogErrorDto {
    fn from(error: CatalogError) -> Self {
        Self {
            code: error.code(),
            message: error.to_string(),
        }
    }
}
```

- `message` es siempre texto estático en español; `code` es ASCII estable
  (`project_not_found`, `project_archived`, `invalid_session_package`,
  `invalid_incident_package`, `invalid_package_root`, `path_already_linked`,
  `unsupported_schema_version`, etc.).
- No añadir `format!("{error:?}")` a la respuesta: aunque tampoco incluye
  rutas, el DTO `code`/`message` es más estable para la UI.
- Un estado `missing` o `modified` durante `verify_*` **no es un error**: llega
  como `CatalogReference` con su `state` y `state_reason` estáticos. La UI debe
  mostrar la referencia marcada, no un diálogo de fallo.

## 3. Comandos Tauri propuestos

Los nombres son orientativos y deben adaptarse a la convención de
`src-tauri/src/lib.rs`. Todos los comandos devuelven DTO sin rutas y envuelven
el `Mutex<Catalog>`.

```rust
use tauri::State;
use trace_catalog::{
    CatalogError, CatalogReference, Page, Project, ProjectInput, ProjectSearch,
    ReferenceSearch, Registration, UnlinkReceipt,
};

type ApiResult<T> = Result<T, CatalogErrorDto>;

#[tauri::command]
fn create_catalog_project(
    state: State<'_, CatalogState>,
    input: ProjectInput,
) -> ApiResult<Project> {
    let mut catalog = state
        .catalog
        .lock()
        .map_err(|_| CatalogError::Database { operation: "lock_catalog" })?;
    catalog.create_project(input).map_err(Into::into)
}

#[tauri::command]
fn update_catalog_project(
    state: State<'_, CatalogState>,
    project_id: i64,
    input: ProjectInput,
) -> ApiResult<Project> {
    let mut catalog = state
        .catalog
        .lock()
        .map_err(|_| CatalogError::Database { operation: "lock_catalog" })?;
    catalog
        .update_project(project_id, input)
        .map_err(Into::into)
}

#[tauri::command]
fn archive_catalog_project(
    state: State<'_, CatalogState>,
    project_id: i64,
) -> ApiResult<Project> {
    let mut catalog = state
        .catalog
        .lock()
        .map_err(|_| CatalogError::Database { operation: "lock_catalog" })?;
    catalog.archive_project(project_id).map_err(Into::into)
}

#[tauri::command]
fn unarchive_catalog_project(
    state: State<'_, CatalogState>,
    project_id: i64,
) -> ApiResult<Project> {
    let mut catalog = state
        .catalog
        .lock()
        .map_err(|_| CatalogError::Database { operation: "lock_catalog" })?;
    catalog.unarchive_project(project_id).map_err(Into::into)
}

#[tauri::command]
fn search_catalog_projects(
    state: State<'_, CatalogState>,
    search: ProjectSearch,
) -> ApiResult<Page<Project>> {
    let catalog = state
        .catalog
        .lock()
        .map_err(|_| CatalogError::Database { operation: "lock_catalog" })?;
    catalog.search_projects(&search).map_err(Into::into)
}
```

Comandos equivalentes para referencias:

- `list_catalog_references(search: ReferenceSearch) -> Page<CatalogReference>`
- `get_catalog_reference(reference_id) -> CatalogReference`
- `verify_catalog_reference(reference_id) -> CatalogReference`
- `verify_catalog_project_references(project_id) -> Vec<CatalogReference>`
- `verify_all_catalog_references() -> Vec<CatalogReference>`
- `unlink_catalog_reference(reference_id) -> UnlinkReceipt`

### 3.1 Registro explícito sin rutas desde el frontend

Los comandos de registro **no deben aceptar una ruta arbitraria enviada por el
frontend**. La ruta debe provenir de:

- un diálogo nativo de carpeta abierto en el backend (por ejemplo, un comando
  `choose_and_register_session_package(project_id)` que abre el selector,
  valida con `trace-catalog` y devuelve solo `Registration`), o
- una ruta que el backend ya conoce de una acción propia previa (por ejemplo,
  la carpeta de un paquete recién exportado guardada en memoria del backend,
  igual que en la integración de revisión existente).

Flujo recomendado para un paquete de sesión:

```text
Diálogo nativo de carpeta (backend)
        │ ruta elegida (solo backend, en memoria)
        ▼
register_validated_session_package(project_id, &ruta)
        │ valida session.json con trace-evidence v0.2/v0.3
        ▼
Registration { reference: CatalogReference, deduplicated }  ──► frontend
        │
        └─► la ruta queda en la columna privada private_root
```

Para un paquete exportado:

```text
Carpeta del paquete exportado (elegida en backend o conocida tras exportar)
        ▼
register_exported_incident_package(project_id, &ruta)
        │ valida manifiesto, PNG, pasos y logs con trace-analysis
        ▼
Registration { reference: CatalogReference, deduplicated }  ──► frontend
```

- No usar plugins de shell/filesystem del frontend para elegir ni leer
  paquetes.
- No registrar automáticamente todos los paquetes de una carpeta: cada llamada
  registra una única raíz explícita. El catálogo no escanea directorios padres
  ni descubre paquetes.
- Si `deduplicated` es `true`, la UI puede informar de que el paquete ya estaba
  vinculado al proyecto y seleccionar `reference.id`.
- Para el registro en hilo bloqueante, clonar `Arc<Mutex<Catalog>>` y moverlo a
  `tauri::async_runtime::spawn_blocking`, traduciendo un fallo de unión del
  hilo a un error estático propio (`internal_join_error`) sin texto de ruta.

## 4. Tipos TypeScript sugeridos para el frontend

Los nombres de campos coinciden con la serialización Serde (`snake_case`). Los
enums se serializan como cadenas:

```ts
export type ProjectStatus = "active" | "archived";
export type ProjectStatusFilter = "active" | "archived" | "all";

export interface ProjectInput {
  name: string;
  description?: string | null;
  environment: string;
  version: string;
}

export interface Project {
  id: number;
  name: string;
  description: string | null;
  environment: string;
  version: string;
  status: ProjectStatus;
  reference_count: number;
  created_at: string;
  updated_at: string;
  archived_at: string | null;
}

export interface ProjectSearch {
  text?: string | null;
  status?: ProjectStatusFilter; // por defecto "active"
  page?: number;                // por defecto 1
  page_size?: number;           // por defecto 20, máximo 100
}

export type ReferenceKind =
  | "validated_session_package"
  | "exported_incident_package";
export type PackageContract = "0.2" | "0.3";
export type ReferenceState = "verified" | "missing" | "modified";
export type ReferenceStateFilter = "all" | "verified" | "missing" | "modified";

export interface CatalogReference {
  id: number;
  project_id: number;
  kind: ReferenceKind;
  contract_version: PackageContract;
  session_id: string;
  source_session_sha256: string;
  package_sha256: string;
  manifest_sha256: string | null;
  captured_at: string | null;
  screenshot_count: number;
  event_count: number | null;
  log_entry_count: number;
  has_filtered_logs: boolean;
  state: ReferenceState;
  state_reason: string | null;
  registered_at: string;
  checked_at: string | null;
  // No existe ningún campo de ruta privada en este DTO.
}

export interface Registration {
  reference: CatalogReference;
  deduplicated: boolean;
}

export interface ReferenceSearch {
  project_id: number;
  text?: string | null;
  state?: ReferenceStateFilter; // por defecto "all"
  page?: number;
  page_size?: number;
}

export interface Page<T> {
  items: T[];
  page: number;
  page_size: number;
  total_items: number;
  total_pages: number;
}

export interface UnlinkReceipt {
  reference_id: number;
  project_id: number;
  kind: ReferenceKind;
  session_id: string;
  originals_preserved: boolean;
}

export interface CatalogErrorDto {
  code: string;
  message: string;
}
```

## 5. Flujos de UI recomendados

1. **Proyectos**: formulario de alta/edición con nombre, descripción,
   entorno y versión; acciones archivar/desarchivar. La búsqueda usa
   `search_projects` con `status` y paginación; los proyectos archivados solo
   se editan tras desarchivar.
2. **Referencias del proyecto**: listar con `list_references` (sin acceso a
   disco) mostrando contrato, sesión, recuentos, estado y fechas. Los estados
   `missing`/`modified` se resaltan con `state_reason`.
3. **Registrar paquete**: botón de sesión validada o de incidente exportado;
   abre selector nativo en backend, registra y refresca el listado. Mostrar
   aviso si `deduplicated`.
4. **Comprobar integridad**: botón explícito «Comprobar» por referencia,
   «Comprobar proyecto» o «Comprobar todo». No ejecutar comprobaciones
   automáticas al listar ni en segundo plano: la API no lo hace y la UI debe
   mantenerlo explícito. Tras la comprobación, actualizar filas con el estado
   devuelto.
5. **Desvincular**: confirmación indicando que solo se quita la referencia del
   catálogo y que los archivos originales no se borran ni modifican. Llamar a
   `unlink_reference` y refrescar el proyecto/listado.
6. **Errores**: mostrar `code`/`message` del DTO; para `project_archived`,
   ofrecer desarchivar; para `path_already_linked`, indicar que la ruta ya está
   vinculada con otro contenido y que debe desvincularse antes de volver a
   registrarla.

## 6. Concurrencia, persistencia y privacidad

- Una sola conexión `Catalog` por proceso; el `Mutex` evita accesos
  concurrentes. Las migraciones se aplican al abrir y son atómicas.
- La base SQLite guarda la ruta canónica privada en `private_root` para poder
  verificar integridad. Ese archivo debe residir en el directorio privado de la
  aplicación; no debe copiarse a paquetes exportados ni enviarse al frontend.
- No registrar en logs el contenido de la base ni las rutas de paquetes. Los
  errores de `trace-catalog` son seguros de registrar tal cual.
- El frontend no debe recibir eventos con rutas de paquetes ni de la base.
- Las comprobaciones de integridad son explícitas y locales; no autentican el
  origen de los paquetes ni protegen contra un atacante con acceso concurrente
  al sistema de archivos.
- La base no está cifrada; la protección del archivo SQLite recae en el
  anfitrión.
- Si en el futuro se añade una columna o tabla, debe hacerse con una nueva
  migración versionada en `src/migrations.rs`; no modificar migraciones ya
  publicadas.
