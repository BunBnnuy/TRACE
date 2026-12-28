# Contrato de descubrimiento local de CLIs · v0.1

Este documento es normativo para `trace-cli` v0.1. Define qué entradas se
aceptan, cómo se recorren las ubicaciones, cómo se consolidan duplicados, qué
forma tiene el informe serializable y qué garantías de privacidad y no
inferencia deben conservarse.

## 1. Alcance

`trace-cli` descubre **candidatos locales** de cuatro CLIs en Windows:

| `tool` | Nombre base del comando | Variante |
| --- | --- | --- |
| `codex` | `codex` | Codex CLI |
| `opencode` | `opencode` | OpenCode |
| `claude_code` | `claude` | Claude Code |
| `gemini_cli` | `gemini` | Gemini CLI |

El alcance termina en la existencia y clasificación por extensión de archivos
candidatos. El crate:

- no abre archivos candidatos ni lee su contenido (incluidos shims o posibles
  credenciales);
- no ejecuta ni lanza procesos (tampoco `cmd`, PowerShell ni el candidato);
- no invoca modelos, APIs ni servicios de red;
- no instala, actualiza ni repara herramientas;
- no verifica autenticación, salud, versión, visión, acceso a modelos ni
  disponibilidad de ningún servicio.

`Detected` solo significa que existe al menos un archivo local regular con el
nombre base y una extensión soportada en una ubicación admitida.

## 2. Entrada de configuración

La API Rust construye [`DiscoveryRequest`] con:

- `path_env: Option<OsString>`: valor completo de `PATH`. `None` significa que no
  hay `PATH` disponible; no se sustituye por el entorno del proceso, el
  directorio actual ni rutas conocidas.
- `path_ext_env: Option<OsString>`: valor completo de `PATHEXT`. `None`, vacío o
  solo espacios activa la lista por defecto.
- `explicit_locations: Vec<PathBuf>`: ubicaciones absolutas locales elegidas
  explícitamente por el usuario. Pueden ser directorios o archivos exactos.

`DiscoveryRequest::from_process_env()` lee únicamente las variables `PATH` y
`PATHEXT` del proceso. `DiscoveryRequest::with_environment(...)` permite al
llamador aportar valores controlados sin tocar el entorno global.

Límites duros:

| Constante | Valor | Uso |
| --- | ---: | --- |
| `MAX_PATH_ENTRIES` | 256 | Segmentos crudos obtenidos al dividir `PATH` por `;` |
| `MAX_EXPLICIT_LOCATIONS` | 64 | Elementos de `explicit_locations` |
| `MAX_PATH_EXT_ENTRIES` | 64 | Segmentos crudos obtenidos al dividir `PATHEXT` por `;` |

Si se supera un límite, `discover` devuelve `DiscoveryError` con un código
estático (`too_many_path_entries`, `too_many_explicit_locations` o
`too_many_path_ext_entries`) y los contadores `supplied` y `max`, sin rutas.

## 3. Variables de entorno y extensiones

### 3.1 `PATH`

- Se divide únicamente por `;`; no se usa `:` porque forma parte de las letras
  de unidad de Windows.
- En Windows la división conserva unidades UTF-16 nativas; los segmentos no
  UTF-8 se diagnostican como `path_entry_invalid`.
- Cada segmento se recorta con espacios exteriores y se le quitan comillas dobles
  envolventes si forman un par (`"..."`). Los espacios interiores se conservan.
- Un segmento vacío o solo con espacios se omite silenciosamente y **nunca**
  representa el directorio actual.
- Los índices `entry_index` son base cero respecto al valor original de `PATH`,
  contando también los segmentos vacíos omitidos.
- No se expanden variables como `%USERPROFILE%`. Un segmento sin unidad
  absoluta se rechaza como relativo.
- Cada entrada debe ser una ruta absoluta con unidad local que apunte a un
  directorio local existente. Un archivo u otro elemento genera
  `path_entry_not_directory`.

### 3.2 `PATHEXT`

- Se divide por `;`, se recortan espacios exteriores y comillas envolventes, se
  normaliza a minúsculas y se exige un punto inicial seguido de caracteres
  ASCII alfanuméricos.
- Solo se reconocen estas extensiones y clases:
  - `.com`, `.exe` → `executable`
  - `.bat`, `.cmd`, `.ps1` → `shim`
- Las entradas no soportadas se ignoran. La primera aparición de una extensión
  conserva su posición; las repeticiones se deduplican.
- Si `PATHEXT` es `None`, vacío o solo contiene espacios, se usa:
  `.COM;.EXE;.BAT;.CMD;.PS1` (`DEFAULT_PATH_EXT`).
- Si `PATHEXT` tiene entradas no vacías pero ninguna soportada, la lista efectiva
  queda vacía y se emite `no_supported_path_extensions`. Los archivos exactos
  explícitos con extensión soportada se siguen admitiendo.

### 3.3 Ubicaciones explícitas

- Se procesan después de todas las entradas de `PATH`, en el orden recibido.
- Si la ubicación es un directorio existente, se buscan las cuatro herramientas
  con la lista efectiva de extensiones en orden de `PATHEXT`.
- Si la ubicación es un archivo regular existente:
  - su nombre base debe coincidir sin distinguir mayúsculas con `codex`,
    `opencode`, `claude` o `gemini`;
  - su extensión debe ser una de las cinco soportadas, aunque no figure en
    `PATHEXT`;
  - se registra como candidato con origen `explicit_location`.
- Un archivo con nombre no reconocido genera `explicit_file_unsupported_name`;
  un nombre reconocido con extensión no soportada genera
  `explicit_file_unsupported_extension` con `tool`.
- Si la ubicación no es archivo ni directorio regular se genera
  `explicit_file_not_regular`.

## 4. Validación de rutas Windows

Las rutas se interpretan siempre con sintaxis Windows, también al compilar en
otras plataformas para pruebas de contrato.

1. Se rechazan cadenas vacías, con NUL, caracteres de control, longitud superior
   a 32 767 caracteres, comillas dobles interiores o sin emparejar, y caracteres
   `< > : " | ? *` en componentes (el `:` solo se admite como separador de
   unidad al principio).
2. Se rechazan como **no locales** las que empiezan por
   `\\` o `//`, las formas de dispositivo/verbatim (`\\?\...`, `\\.\...`) y las
   URL con esquema (`esquema://...`, con al menos dos caracteres de esquema).
   `C://...` se interpreta como unidad `C:` con barras repetidas, no como URL.
3. Se rechazan como **relativas** las que no tienen la forma
   `letra_ASCII:\` o `letra_ASCII:/`, incluyendo `.`, `.\bin`, `bin`, `\raíz`,
   `C:relativa`, `C:`, `..\x` y rutas con `%VARIABLE%`.
4. Se normaliza léxicamente:
   - `\` y `/` son separadores equivalentes;
   - separadores repetidos se colapsan;
   - `.` se elimina;
   - `..` elimina el componente anterior; si intenta salir de la raíz, la ruta
     es inválida;
   - la letra de unidad se guarda en mayúsculas;
   - se rechazan componentes terminados en espacio o punto, nombres de
     dispositivo reservados (`CON`, `PRN`, `AUX`, `NUL`, `COM1`–`COM9`,
     `LPT1`–`LPT9`, `CONIN$`, `CONOUT$`, con o sin extensión) y flujos
     alternativos de datos (`archivo:flujo`).
5. La clave de duplicado es el texto normalizado convertido a minúsculas. No se
   resuelven enlaces simbólicos, puntos de unión ni identidad de enlace físico.
6. En Windows se consulta `GetDriveTypeW` para la letra de unidad antes de
   cualquier metadato:
   - `DRIVE_REMOTE` se rechaza como no local;
   - unidades ausentes/desconocidas se reportan como no encontradas sin sondeo;
   - solo se admiten unidades locales (fija, extraíble, CD-ROM o RAM).
7. Se inspeccionan todos los prefijos con `symlink_metadata`. Si un prefijo es
   enlace simbólico o punto de unión, se rechaza la ubicación o el candidato sin
   seguirlo. También se rechaza un candidato que exista pero no sea un archivo
   regular.

## 5. Orden de búsqueda, candidatos y duplicados

Para cada ubicación válida se sondean las herramientas en orden
`Codex`, `OpenCode`, `ClaudeCode`, `GeminiCli` y, para cada una, las extensiones
efectivas en orden de `PATHEXT`, con el nombre
`<nombre-base><extensión>`.

La precedencia global de candidatos de una herramienta es:

1. entradas de `PATH` en orden creciente de `entry_index`;
2. dentro de cada ubicación, orden de extensiones efectivas;
3. ubicaciones explícitas en orden creciente de `location_index`, con el mismo
   orden de extensiones.

Cada archivo único (misma herramienta y misma clave de ruta normalizada) se
convierte en un solo candidato:

- `origin` es el primer origen encontrado;
- `duplicate_origins` enumera, en orden de aparición, los demás orígenes que
  resuelven al mismo archivo (sin repetir un origen idéntico);
- el primer candidato de cada herramienta en el orden global es el único con
  `selected = true` y su identificador aparece en `selected_candidate_id`;
- los candidatos posteriores de la misma herramienta quedan presentes pero no
  seleccionados (por ejemplo, `.exe` y `.cmd` en el mismo directorio).

Cada ubicación válida ya procesada con la misma clave de ubicación genera un
diagnóstico `duplicate_location { source, related }`, donde `source` es la
referencia repetida y `related` la primera. La ubicación repetida se vuelve a
procesar para registrar sus orígenes duplicados en los candidatos.

Los identificadores `candidate_id` son opacos y deterministas:
`<tool>-<ordinal de dos dígitos>` por herramienta, empezando en `01` en el orden
de creación (`codex-01`, `codex-02`, `opencode-01`, ...).

## 6. Modelo JSON

Los tipos Rust derivan `Serialize` y `Deserialize`. Los campos opcionales
indicados se omiten en JSON cuando están vacíos o son `None`.

### 6.1 `DiscoveryReport`

```json
{
  "contract_version": "0.1",
  "tools": [
    {
      "tool": "codex",
      "status": "detected",
      "selected_candidate_id": "codex-01",
      "candidates": [
        {
          "candidate_id": "codex-01",
          "tool": "codex",
          "kind": "executable",
          "extension": ".exe",
          "origin": { "source": "path_entry", "index": 0 },
          "selected": true
        }
      ]
    },
    { "tool": "opencode", "status": "not_found", "candidates": [] },
    { "tool": "claude_code", "status": "not_found", "candidates": [] },
    { "tool": "gemini_cli", "status": "not_found", "candidates": [] }
  ],
  "effective_extensions": [
    { "extension": ".com", "kind": "executable" },
    { "extension": ".exe", "kind": "executable" },
    { "extension": ".bat", "kind": "shim" },
    { "extension": ".cmd", "kind": "shim" },
    { "extension": ".ps1", "kind": "shim" }
  ],
  "diagnostics": [],
  "summary": {
    "detected_tools": 1,
    "not_found_tools": 3,
    "candidates": 1,
    "duplicate_candidate_references": 0,
    "diagnostics": 0
  }
}
```

`tools` contiene siempre las cuatro herramientas en orden canónico. Si una
herramienta no tiene candidatos: `status = "not_found"`, no tiene
`selected_candidate_id` y `candidates = []`.

### 6.2 Tipos

- `tool`: `"codex" | "opencode" | "claude_code" | "gemini_cli"`.
- `kind`: `"executable" | "shim"`.
- `extension`: minúsculas con punto inicial.
- `LocationRef`: `{ "source": "path_entry" | "explicit_location", "index": n }`.
- `CliCandidate`:
  - `candidate_id: string`
  - `tool: CliTool`
  - `kind: CandidateKind`
  - `extension: string`
  - `origin: LocationRef`
  - `duplicate_origins?: LocationRef[]` (omitido si está vacío)
  - `selected: boolean`
- `ToolDiscovery`:
  - `tool: CliTool`
  - `status: "detected" | "not_found"`
  - `selected_candidate_id?: string` (omitido si `not_found`)
  - `candidates: CliCandidate[]`
- `ExtensionDescriptor`: `{ "extension": string, "kind": CandidateKind }`.
- `DiscoverySummary`:
  - `detected_tools`, `not_found_tools`, `candidates`
  - `duplicate_candidate_references`: suma de `duplicate_origins.len()`
  - `diagnostics`: longitud de `diagnostics`

El informe no tiene campos de ruta, nombre de archivo del sistema, contenido,
usuario, versión, autenticación, visión, modelos ni disponibilidad.

### 6.3 Diagnósticos

Cada diagnóstico es un objeto con etiqueta `code` en `snake_case`; los campos
son índices o valores enumerados estáticos, nunca rutas ni mensajes del sistema.

| `code` | Campos | Significado |
| --- | --- | --- |
| `path_environment_missing` | — | `path_env` era `None` |
| `no_supported_path_extensions` | — | `PATHEXT` no vacío sin extensiones soportadas |
| `path_entry_relative` | `entry_index` | Entrada de `PATH` relativa o dependiente de unidad/directorio actual |
| `path_entry_non_local` | `entry_index` | Entrada UNC, dispositivo, verbatim, URL o unidad remota |
| `path_entry_invalid` | `entry_index` | Entrada con sintaxis inválida o no UTF-8 |
| `path_entry_not_found` | `entry_index` | Entrada inexistente o unidad local no disponible |
| `path_entry_not_directory` | `entry_index` | La entrada existe pero no es directorio |
| `path_entry_reparse_point` | `entry_index` | Enlace simbólico o punto de unión en la ruta |
| `path_entry_unreadable` | `entry_index` | Error al consultar metadatos |
| `explicit_location_relative` | `location_index` | Ubicación explícita relativa |
| `explicit_location_non_local` | `location_index` | Ubicación explícita UNC, dispositivo, verbatim, URL o unidad remota |
| `explicit_location_invalid` | `location_index` | Ubicación explícita con sintaxis inválida o no UTF-8 |
| `explicit_location_not_found` | `location_index` | Ubicación explícita inexistente o unidad local no disponible |
| `explicit_location_reparse_point` | `location_index` | Enlace simbólico o punto de unión en la ruta |
| `explicit_location_unreadable` | `location_index` | Error al consultar metadatos |
| `explicit_file_not_regular` | `location_index` | La ruta existe pero no es archivo ni directorio |
| `explicit_file_unsupported_name` | `location_index` | Archivo explícito con nombre base no reconocido |
| `explicit_file_unsupported_extension` | `location_index`, `tool` | Nombre reconocido con extensión no soportada |
| `duplicate_location` | `source`, `related` (`LocationRef`) | Ubicación ya procesada |
| `candidate_not_regular_file` | `tool`, `extension`, `source` | Ruta candidata existente no regular |
| `candidate_reparse_point` | `tool`, `extension`, `source` | Ruta candidata con enlace simbólico o punto de unión |
| `candidate_unreadable` | `tool`, `extension`, `source` | Error al consultar metadatos de un candidato |

La ausencia normal de una herramienta o de una extensión candidata no genera
diagnósticos; solo produce `status = "not_found"` o simplemente no añade ese
candidato. El orden de diagnósticos es determinista: diagnósticos globales,
luego entradas de `PATH` en orden y luego ubicaciones explícitas en orden.

### 6.4 Errores

`DiscoveryError` es una unión etiquetada por `code`:

- `too_many_path_entries { supplied, max }`
- `too_many_explicit_locations { supplied, max }`
- `too_many_path_ext_entries { supplied, max }`

No contiene rutas ni texto del sistema operativo.

## 7. Privacidad y no inferencia

- El único objeto seguro para enviar al frontend es `DiscoveryReport` (o
  `Discovery::report()`); todos sus campos son estáticos, índices o
  identificadores opacos.
- Las rutas reales solo viven en `Discovery` y se consultan con
  `candidate_path` / `selected_path` para uso del backend. `Debug` de
  `Discovery` y `DiscoveryRequest` no muestra rutas.
- Los errores de E/S se traducen a códigos estáticos; no se propaga
  `std::io::Error` ni su texto.
- Un resultado `Detected` no demuestra autenticación, visión, modelos
  disponibles ni funcionamiento. El contrato prohíbe presentar la presencia como
  disponibilidad.
- La comprobación es local y acotada; no hay escritura, ejecución, red ni
  lectura de contenido.

## 8. Limitaciones normativas

- La identidad de duplicados es léxica (texto normalizado sin mayúsculas); no se
  deduplican enlaces duros ni rutas alternativas a través de reparse points
  porque estos se rechazan.
- La comprobación de prefijos y el sondeo de candidatos son operaciones de
  metadatos separadas; existe una ventana TOCTOU entre ambas.
- La clasificación por extensión no inspecciona el contenido: un `.exe` puede
  ser un lanzador y un shim puede apuntar a un destino no verificado.
- Las rutas locales en carpetas sincronizadas con la nube pueden depender de un
  proveedor externo para hidratar contenido, aunque el crate rechaza reparse
  points y unidades de red mapeadas.
- En plataformas distintas de Windows el crate conserva la sintaxis y el
  contrato, pero no aplica la detección de unidades remotas de `GetDriveTypeW`
  ni pretende reproducir la resolución nativa del sistema de archivos Windows.
