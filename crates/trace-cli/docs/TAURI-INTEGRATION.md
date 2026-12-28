# Integración futura de `trace-cli` en Tauri

Documento técnico para integrar `crates/trace-cli/` en el backend de TRACE.
**Nada de Tauri se modifica en esta entrega**: la integración debe hacerse en una
tarea posterior y `trace-cli` debe seguir siendo un crate independiente, sin
dependencia de Tauri, JUMP ni otros componentes.

Regla principal: **el frontend recibe únicamente `DiscoveryReport`**. Las rutas
reales se quedan en el backend, nunca se serializan, registran o muestran en
mensajes de error.

## 1. Dependencia y estado propuestos

En `src-tauri/Cargo.toml`:

```toml
trace-cli = { path = "../crates/trace-cli" }
```

En el backend Tauri se propone un estado gestionado con las ubicaciones
explícitas ya aprobadas por el usuario y el último descubrimiento en memoria:

```rust
use std::path::PathBuf;
use std::sync::Mutex;

#[derive(Default)]
struct CliDiscoveryState {
    // Rutas elegidas con el diálogo nativo. Solo viven en el backend.
    explicit_locations: Mutex<Vec<PathBuf>>,
    // Conserva el resultado para un uso posterior del backend (por ejemplo,
    // consultar candidate_path). Discovery no implementa Serialize.
    last_discovery: Mutex<Option<trace_cli::Discovery>>,
}
```

Recomendaciones:

- Limpiar `explicit_locations` y `last_discovery` al cambiar de sesión, cerrar
  la vista o salir de la aplicación.
- No persistir rutas en logs, configuración exportable, eventos ni telemetría.
- No usar plugins de shell, filesystem o HTTP para ejecutar o leer candidatos.
- Si solo se necesita presencia, se puede descartar `Discovery` y conservar
  `DiscoveryReport`; si una tarea futura necesitara la ruta real, debe pedirla al
  backend por `candidate_path`/`selected_path` sin exponerla al frontend.

## 2. Flujo recomendado

```text
Diálogo nativo (carpetas o archivos elegidos por el usuario)
        │  rutas explícitas (solo backend, en memoria)
        ▼
set_cli_explicit_locations ──► CliDiscoveryState.explicit_locations
        │  (opcional) devuelve solo cantidad de ubicaciones
        ▼
discover_cli_tools()
        │  backend: DiscoveryRequest::from_process_env()
        │           .with_explicit_locations(explicit_locations.clone())
        │  trace_cli::discover(&request)
        ▼
Discovery ──► guardar en last_discovery
        │
        └──► DiscoveryReport (sin rutas) ──► frontend tipado
```

- `DiscoveryRequest::from_process_env()` lee `PATH` y `PATHEXT` del proceso. No
  busca en el directorio actual, no expande variables y no escanea carpetas de
  instalación conocidas por su cuenta.
- Las ubicaciones explícitas solo deben provenir de una acción del usuario
  (diálogo nativo de carpeta o archivo, o una lista que el usuario haya
  aprobado). No deducir rutas privadas desde el frontend.
- `trace_cli::discover` solo consulta metadatos locales y es acotado por
  `MAX_PATH_ENTRIES`, `MAX_EXPLICIT_LOCATIONS` y `MAX_PATH_EXT_ENTRIES`. Aun
  así, si se integra en una ventana congelada, puede ejecutarse dentro de
  `tauri::async_runtime::spawn_blocking`; cualquier error de unión del hilo debe
  traducirse a un código estático propio (por ejemplo `internal_join_error`),
  nunca a texto con rutas.
- No pasar las rutas a la respuesta, a un segundo comando de frontend ni a
  `console.log`/telemetría. El comando devuelve el `DiscoveryReport` ya
  serializable.

## 3. Comandos Tauri propuestos

Los nombres son orientativos y deben adaptarse a la convención de
`src-tauri/src/lib.rs`; deben conservar estas propiedades de privacidad.

### 3.1 `set_cli_explicit_locations`

- Abre el diálogo nativo desde el backend (carpetas o archivos, selección
  múltiple si se necesita).
- Sustituye `explicit_locations` por las rutas elegidas, únicamente en memoria.
- Devuelve solo un objeto sin rutas, por ejemplo
  `{ "count": 2 }` o `null` si se cancela.
- No acepta rutas arbitrarias enviadas por el frontend como fuente principal.

### 3.2 `discover_cli_tools`

```rust
use tauri::State;
use trace_cli::{discover, DiscoveryError, DiscoveryReport, DiscoveryRequest};

#[tauri::command]
fn discover_cli_tools(
    state: State<'_, CliDiscoveryState>,
) -> Result<DiscoveryReport, DiscoveryError> {
    let explicit = state
        .explicit_locations
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
        .clone();

    let request = DiscoveryRequest::from_process_env().with_explicit_locations(explicit);
    let discovery = discover(&request)?;

    // El informe no contiene rutas; es seguro serializarlo hacia la UI.
    let report = discovery.report().clone();
    *state
        .last_discovery
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner()) = Some(discovery);

    Ok(report)
}
```

`DiscoveryError` ya implementa `Serialize` con etiqueta `code` y contadores
estáticos, sin rutas ni mensajes del sistema operativo. No convertir sus
variantes a cadenas con `Debug` ni añadir contexto con nombres de carpeta.

### 3.3 `clear_cli_discovery` (opcional)

Vacía `last_discovery` y, si el usuario lo confirma, `explicit_locations`.
También debe ejecutarse al cambiar de sesión o cerrar la vista. No escribe
archivos ni guarda historial de rutas.

## 4. Tipos TypeScript del contrato v0.1

Reflejan exactamente el JSON de `serde`:

```ts
type CliTool = "codex" | "opencode" | "claude_code" | "gemini_cli";
type CandidateKind = "executable" | "shim";
type ToolStatus = "detected" | "not_found";

type LocationRef =
  | { source: "path_entry"; index: number }
  | { source: "explicit_location"; index: number };

interface ExtensionDescriptor {
  extension: string; // minúsculas, con punto inicial, p. ej. ".exe"
  kind: CandidateKind;
}

interface CliCandidate {
  candidate_id: string; // opaco y determinista, p. ej. "codex-01"
  tool: CliTool;
  kind: CandidateKind;
  extension: string;
  origin: LocationRef;
  duplicate_origins?: LocationRef[]; // omitido si está vacío
  selected: boolean;
}

interface ToolDiscovery {
  tool: CliTool;
  status: ToolStatus;
  selected_candidate_id?: string; // omitido si status === "not_found"
  candidates: CliCandidate[];
}

type DiscoveryDiagnostic =
  | { code: "path_environment_missing" }
  | { code: "no_supported_path_extensions" }
  | { code: "path_entry_relative"; entry_index: number }
  | { code: "path_entry_non_local"; entry_index: number }
  | { code: "path_entry_invalid"; entry_index: number }
  | { code: "path_entry_not_found"; entry_index: number }
  | { code: "path_entry_not_directory"; entry_index: number }
  | { code: "path_entry_reparse_point"; entry_index: number }
  | { code: "path_entry_unreadable"; entry_index: number }
  | { code: "explicit_location_relative"; location_index: number }
  | { code: "explicit_location_non_local"; location_index: number }
  | { code: "explicit_location_invalid"; location_index: number }
  | { code: "explicit_location_not_found"; location_index: number }
  | { code: "explicit_location_reparse_point"; location_index: number }
  | { code: "explicit_location_unreadable"; location_index: number }
  | { code: "explicit_file_not_regular"; location_index: number }
  | { code: "explicit_file_unsupported_name"; location_index: number }
  | {
      code: "explicit_file_unsupported_extension";
      location_index: number;
      tool: CliTool;
    }
  | { code: "duplicate_location"; source: LocationRef; related: LocationRef }
  | {
      code: "candidate_not_regular_file";
      tool: CliTool;
      extension: string;
      source: LocationRef;
    }
  | {
      code: "candidate_reparse_point";
      tool: CliTool;
      extension: string;
      source: LocationRef;
    }
  | {
      code: "candidate_unreadable";
      tool: CliTool;
      extension: string;
      source: LocationRef;
    };

interface DiscoverySummary {
  detected_tools: number;
  not_found_tools: number;
  candidates: number;
  duplicate_candidate_references: number;
  diagnostics: number;
}

interface DiscoveryReport {
  contract_version: "0.1";
  tools: ToolDiscovery[]; // orden fijo: codex, opencode, claude_code, gemini_cli
  effective_extensions: ExtensionDescriptor[];
  diagnostics: DiscoveryDiagnostic[];
  summary: DiscoverySummary;
}

type DiscoveryError =
  | { code: "too_many_path_entries"; supplied: number; max: number }
  | { code: "too_many_explicit_locations"; supplied: number; max: number }
  | { code: "too_many_path_ext_entries"; supplied: number; max: number };
```

Los diagnósticos se muestran con textos estáticos traducidos a partir de `code`
y sus índices; nunca se muestran rutas crudas ni errores del sistema operativo.

## 5. Presentación y reglas de privacidad en la UI

- Mostrar estados como **«Detectado en disco»** y **«No encontrado en las
  ubicaciones revisadas»**. No mostrar «disponible», «instalado y listo»,
  «autenticado», «conectado», «modelos disponibles» ni «visión» a partir de
  `Detected`.
- La presencia de un archivo no demuestra autenticación, visión, acceso a
  modelos ni que el comando funcione. La UI no debe ejecutar el candidato ni
  inferir capacidades por su nombre o extensión.
- Mostrar `extension` y `kind` como *ejecutable* o *shim*, dejando claro que es
  una clasificación por extensión y no una inspección del contenido.
- Mostrar los orígenes como «PATH (entrada N)» o «Ubicación explícita N», nunca
  como rutas. Si hay `duplicate_origins`, indicar «también referenciado desde
  otra entrada» sin revelar dónde.
- Mostrar diagnósticos con su significado estático y el índice de la entrada o
  ubicación afectada; no mostrar el valor de `PATH` ni las rutas elegidas.
- No registrar `DiscoveryRequest`, las rutas de `Discovery`, ni el resultado de
  `candidate_path`/`selected_path` en consola, telemetría o crash reports.
- La UI no debe reconstruir ni cachear rutas recibidas por otros canales. Si en
  una fase posterior se lanza un candidato, la decisión de qué ruta usar debe
  hacerse en el backend con `Discovery::selected_path` o `candidate_path`, y
  nunca aceptando una ruta arbitraria del frontend para esa operación.

## 6. Lista de comprobación para la tarea Tauri

- [ ] Añadir la dependencia local `trace-cli` y el estado con `explicit_locations` y `last_discovery`.
- [ ] Implementar la selección de ubicaciones explícitas mediante diálogo nativo y devolver solo la cantidad.
- [ ] Construir `DiscoveryRequest::from_process_env().with_explicit_locations(...)` en el backend.
- [ ] Ejecutar `trace_cli::discover` y devolver únicamente `DiscoveryReport`.
- [ ] Tipar la respuesta con los tipos TypeScript del contrato v0.1.
- [ ] No añadir campos de ruta ni estados de autenticación/modelo/visión.
- [ ] Limpiar el estado al cambiar de sesión, cerrar la vista o salir.
- [ ] No usar plugins de shell, filesystem o HTTP para ejecutar o leer candidatos.
- [ ] Añadir pruebas de integración con directorios sintéticos que comprueben que el JSON devuelto no contiene rutas privadas.
- [ ] Revisar que logs, errores y telemetría solo usen códigos estáticos e índices.
