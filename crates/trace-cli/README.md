# trace-cli · v0.1

Biblioteca Rust independiente para **descubrir localmente candidatos** de
Codex, OpenCode, Claude Code y Gemini CLI en Windows a partir de `PATH` y de
ubicaciones explícitas del usuario. No depende de Tauri, de JUMP ni de otros
crates de TRACE; no ejecuta comandos, no lee contenido de archivos, no lee
credenciales, no invoca modelos y no realiza peticiones de red.

## Garantías

- Solo se consultan **metadatos locales** (existencia, tipo de archivo y tipo de
  unidad). Los archivos candidatos nunca se abren ni se ejecutan.
- Se rechazan las rutas relativas, UNC, de dispositivo, verbatim, URL y las
  unidades de red mapeadas. Tampoco se busca implícitamente en el directorio
  actual ni se expanden variables dentro de las rutas.
- Solo se admiten rutas absolutas con unidad local (`X:\...`). Se rechazan los
  enlaces simbólicos y puntos de unión en cualquier componente antes de acceder
  al destino.
- El orden de resolución es determinista: entradas de `PATH` en orden,
  extensiones según `PATHEXT` dentro de cada directorio y, después, ubicaciones
  explícitas en el orden recibido.
- Se distingue **ejecutable** (`.exe`, `.com`) de **shim** (`.cmd`, `.bat`,
  `.ps1`) por la extensión. No se interpreta ni se abre el contenido de un
  shim.
- Los orígenes se expresan como índices (`path_entry` o `explicit_location`).
  Los duplicados léxicos del mismo archivo se consolidan en un candidato con
  `origin` y `duplicate_origins`; las ubicaciones repetidas generan el
  diagnóstico `duplicate_location`.
- El informe `DiscoveryReport` es `serde` (`Serialize` + `Deserialize`) y no
  contiene rutas, nombres de archivo del sistema ni mensajes crudos del sistema
  operativo. Los diagnósticos y errores usan códigos estáticos e índices.
- `Discovery` conserva las rutas reales solo para acceso del backend mediante
  `candidate_path` y `selected_path`; su `Debug` está redactado. Esas rutas
  nunca deben serializarse, registrarse ni enviarse al frontend.
- La presencia de un archivo (`Detected`) no infiere autenticación, visión,
  disponibilidad de modelos, salud, versión ni capacidad de ejecución.

## Contenido

| Ruta | Descripción |
| --- | --- |
| `src/model.rs` | Modelo serializable: herramientas, candidatos, orígenes, diagnósticos y resumen |
| `src/request.rs` | Petición de búsqueda con `PATH`, `PATHEXT` y ubicaciones explícitas |
| `src/windows_path.rs` | Validación léxica de rutas Windows, tipo de unidad y prefijos sin reparse points |
| `src/discover.rs` | Motor de descubrimiento, precedencia, consolidación de duplicados y acceso privado a rutas |
| `src/error.rs` | Errores estáticos de configuración sin rutas |
| `examples/synthetic_discovery.rs` | Ejemplo sintético que imprime un informe JSON |
| `docs/CONTRACT-v0.1.md` | Contrato normativo v0.1 |
| `docs/TAURI-INTEGRATION.md` | Guía técnica de integración futura en Tauri |
| `tests/` | 29 pruebas automatizadas con datos exclusivamente sintéticos |

## Uso mínimo

```rust
use trace_cli::{discover, CliTool, DiscoveryRequest};

fn ejemplo(ubicacion_explicita: std::path::PathBuf) -> Result<(), trace_cli::DiscoveryError> {
    // PATH y PATHEXT del proceso; no se consulta el directorio actual.
    let peticion = DiscoveryRequest::from_process_env()
        .with_explicit_location(ubicacion_explicita);

    let discovery = discover(&peticion)?;
    let informe = discovery.report();

    if let Some(codex) = informe.tool(CliTool::Codex) {
        // La salida tipada solo contiene estados, orígenes por índice y códigos.
        println!("{:?} {:?}", codex.status, codex.selected_candidate_id);
    }

    // La ruta real queda en el backend y no debe serializarse ni registrarse.
    let _ruta_privada_backend = discovery.selected_path(CliTool::Codex);
    Ok(())
}
```

Para construir un informe sin conservar rutas:

```rust
let informe = trace_cli::discover_report(&peticion)?;
let json = serde_json::to_string(&informe).expect("informe serializable");
```

Las pruebas deterministas pueden pasar valores explícitos de entorno sin tocar
el entorno global del proceso:

```rust
use std::ffi::OsString;
use trace_cli::DiscoveryRequest;

let peticion = DiscoveryRequest::with_environment(
    Some(OsString::from(r"C:\ruta-sintetica\bin")),
    Some(OsString::from(".EXE;.CMD")),
    vec![std::path::PathBuf::from(r"C:\otra-ruta-sintetica")],
);
```

## Herramientas reconocidas

| `tool` en JSON | Variante Rust | Nombre base buscado |
| --- | --- | --- |
| `codex` | `CliTool::Codex` | `codex` |
| `opencode` | `CliTool::OpenCode` | `opencode` |
| `claude_code` | `CliTool::ClaudeCode` | `claude` |
| `gemini_cli` | `CliTool::GeminiCli` | `gemini` |

El informe siempre incluye las cuatro herramientas en el orden `Codex`,
`OpenCode`, `ClaudeCode`, `GeminiCli`, con estado `detected` o `not_found`.

## Extensiones, precedencia y duplicados

- Extensiones soportadas:
  - Ejecutables: `.exe`, `.com`.
  - Shims: `.cmd`, `.bat`, `.ps1`.
- Si `PATHEXT` no se suministra, está vacío o solo contiene espacios, se usa
  `DEFAULT_PATH_EXT = ".COM;.EXE;.BAT;.CMD;.PS1"`.
- Si `PATHEXT` se suministra, se respeta su orden (sin distinguir mayúsculas),
  se deduplica y se ignoran entradas no soportadas. Si no queda ninguna
  extensión soportada se emite `no_supported_path_extensions`.
- En un mismo directorio pueden coexistir varias extensiones para la misma
  herramienta: son candidatos distintos, ordenados por `PATHEXT`. El primero
  del orden global queda como `selected`.
- Una entrada de `PATH` con espacios puede ir entre comillas dobles; se recortan
  espacios exteriores y comillas envolventes. Los segmentos vacíos se omiten y
  **nunca** significan el directorio actual. Los índices de diagnóstico son los
  del valor original de `PATH`, incluyendo esos segmentos.
- Las ubicaciones explícitas pueden ser directorios (se aplican las extensiones
  de `PATHEXT`) o archivos exactos. Un archivo exacto debe tener el nombre base
  de una herramienta y una extensión soportada; se acepta aunque `PATHEXT` no
  incluya esa extensión.
- `PATH` tiene precedencia sobre las ubicaciones explícitas. Dentro de una
  ubicación, el orden de `PATHEXT` decide entre extensiones.
- Dos rutas que normalizan al mismo texto sin distinguir mayúsculas (por
  ejemplo, distinta capitalización, `/`, `.` o `..` léxico) representan el mismo
  candidato y el mismo origen duplicado. No se resuelven enlaces simbólicos,
  puntos de unión ni identidad por número de enlace físico.
- Las ubicaciones repetidas siguen procesándose para registrar sus orígenes
  duplicados, pero generan un diagnóstico `duplicate_location`.

## Rutas y límites

- Forma admitida: unidad `X:` seguida de `\` o `/`, con componentes Windows
  válidos. Se rechazan caracteres de control, `<>:"|?*`, componentes terminados
  en espacio o punto, nombres reservados (`CON`, `PRN`, `AUX`, `NUL`, `COM1`–
  `COM9`, `LPT1`–`LPT9`, `CONIN$`, `CONOUT$`), flujos alternativos (`:` dentro
  de un componente) y longitudes superiores a 32 767 caracteres.
- Se rechazan `\\servidor\...`, `//servidor/...`, `\\?\...`, `\\.\...`, URL
  con esquema y cualquier ruta sin unidad local absoluta.
- En Windows se consulta `GetDriveTypeW` antes de cualquier metadato; las
  unidades `DRIVE_REMOTE` se rechazan como no locales y las unidades ausentes no
  se sondean. Es la única llamada FFI del crate y está aislada en un módulo
  privado; el resto del crate prohíbe `unsafe`.
- Se comprueba cada prefijo de la ruta con `symlink_metadata` para rechazar
  enlaces simbólicos y puntos de unión. Entre esa comprobación y los sondeos de
  candidatos existe una ventana TOCTOU inevitable.
- Límites duros de configuración:
  - `MAX_PATH_ENTRIES = 256` segmentos crudos de `PATH`.
  - `MAX_EXPLICIT_LOCATIONS = 64` ubicaciones explícitas.
  - `MAX_PATH_EXT_ENTRIES = 64` segmentos crudos de `PATHEXT`.

Superar un límite devuelve `DiscoveryError` con código estático y contadores,
sin rutas.

## Informe y privacidad

- `DiscoveryReport` contiene `contract_version`, `tools`,
  `effective_extensions`, `diagnostics` y `summary`.
- Cada candidato tiene `candidate_id` opaco y determinista (`codex-01`,
  `opencode-01`, `claude_code-01`, `gemini_cli-01`, ...), `tool`, `kind`,
  `extension`, `origin`, `duplicate_origins` opcional y `selected`.
- `DiscoveryDiagnostic` es una unión etiquetada por `code` con índices
  `entry_index`, `location_index` o referencias `LocationRef { source, index }`.
  No incluye rutas ni textos de error del sistema.
- `DiscoveryRequest` tampoco se serializa y su `Debug` solo muestra contadores e
  indicadores de configuración. `Discovery` solo muestra el informe en `Debug`.
- `Discovery::candidate_path` y `Discovery::selected_path` existen únicamente
  para que el backend conserve o use una ruta local en memoria; no deben
  incluirse en respuestas, diagnósticos, registros ni telemetría.

## Ejemplo y pruebas

```powershell
$env:CARGO_TARGET_DIR = Join-Path $env:TEMP 'trace-cli-target'
cargo fmt --manifest-path crates\trace-cli\Cargo.toml --check
cargo clippy --manifest-path crates\trace-cli\Cargo.toml --all-targets --offline -- -D warnings
cargo test --manifest-path crates\trace-cli\Cargo.toml --offline
cargo run --manifest-path crates\trace-cli\Cargo.toml --offline --example synthetic_discovery
```

Las pruebas crean exclusivamente archivos y directorios temporales sintéticos y
los eliminan al terminar. El directorio `target/` local está ignorado en
`crates/trace-cli/.gitignore`.

## Límites conocidos

- La clasificación ejecutable/shim es únicamente por extensión; un `.exe` puede
  ser a su vez un lanzador o envoltorio, y un shim puede apuntar a destinos no
  verificados. El crate no abre ni interpreta ninguno.
- No se comprueba versión, firma, ACL de ejecución, salud, autenticación,
  capacidades de visión ni acceso a modelos; `Detected` solo indica presencia
  local de un archivo candidato.
- No se hace descubrimiento automático de carpetas de instalación conocidas: la
  integración debe aportar las ubicaciones explícitas aprobadas por el usuario.
- Una carpeta local sincronizada con la nube puede seguir siendo un punto de
  acceso a contenido remoto para el sistema operativo aunque la ruta sea local;
  el rechazo de reparse points reduce ese riesgo, pero no sustituye una política
  de almacenamiento local del usuario.
- No se consulta el contenido de archivos `.shim` de gestores de paquetes ni se
  sigue el destino de un shim. Tampoco se deduplican enlaces duros ni rutas que
  apuntan al mismo archivo mediante reparse points, porque estos se rechazan.
- El comportamiento de sistema de archivos está orientado a Windows; en otras
  plataformas el crate compila para pruebas de sintaxis y contrato, pero no
  sustituye la semántica de resolución de Windows.
- El contrato v0.1 no incluye ejecución, lanzamiento, instalación ni
  verificación funcional de los candidatos.
