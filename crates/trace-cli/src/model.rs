//! Modelo serializable del informe de descubrimiento local.
//!
//! El informe no contiene rutas absolutas ni relativas, nombres de archivo del
//! sistema, mensajes del sistema operativo ni contenido de archivos. Las
//! ubicaciones se identifican por índice y los candidatos por un identificador
//! opaco estable.

use std::fmt;

use serde::{Deserialize, Serialize};

/// Versión del contrato del informe de descubrimiento.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum DiscoveryContractVersion {
    /// Contrato `0.1`.
    #[default]
    #[serde(rename = "0.1")]
    V0_1,
}

impl DiscoveryContractVersion {
    /// Versión actual.
    pub const CURRENT: Self = Self::V0_1;
    /// Representación canónica en JSON.
    pub const AS_STR: &'static str = "0.1";
}

impl fmt::Display for DiscoveryContractVersion {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(Self::AS_STR)
    }
}

/// CLIs de IA reconocidos por el descubrimiento.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CliTool {
    /// OpenAI Codex CLI; nombre de comando `codex`.
    Codex,
    /// OpenCode; nombre de comando `opencode`.
    #[serde(rename = "opencode")]
    OpenCode,
    /// Anthropic Claude Code; nombre de comando `claude`.
    ClaudeCode,
    /// Google Gemini CLI; nombre de comando `gemini`.
    GeminiCli,
}

impl CliTool {
    /// Orden canónico y determinista de herramientas en los informes.
    pub const ALL: [Self; 4] = [
        Self::Codex,
        Self::OpenCode,
        Self::ClaudeCode,
        Self::GeminiCli,
    ];

    /// Identificador estable en ASCII y en JSON.
    pub const fn id(self) -> &'static str {
        match self {
            Self::Codex => "codex",
            Self::OpenCode => "opencode",
            Self::ClaudeCode => "claude_code",
            Self::GeminiCli => "gemini_cli",
        }
    }

    /// Nombre base del comando en Windows, sin extensión.
    pub const fn command_stem(self) -> &'static str {
        match self {
            Self::Codex => "codex",
            Self::OpenCode => "opencode",
            Self::ClaudeCode => "claude",
            Self::GeminiCli => "gemini",
        }
    }
}

impl fmt::Display for CliTool {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.id())
    }
}

/// Clase del archivo candidato según su extensión.
///
/// La clase describe únicamente la extensión reconocida (`executable` para
/// `.exe`/`.com`, `shim` para `.cmd`/`.bat`/`.ps1`). No inspecciona el
/// contenido ni garantiza que el archivo se ejecute correctamente.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CandidateKind {
    /// Ejecutable nativo de Windows (`.exe` o `.com`).
    Executable,
    /// Shim o script de Windows (`.cmd`, `.bat` o `.ps1`).
    Shim,
}

impl CandidateKind {
    /// Representación canónica en JSON.
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Executable => "executable",
            Self::Shim => "shim",
        }
    }
}

/// Referencia a una entrada de la configuración de búsqueda, sin revelar la
/// ruta.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(tag = "source", rename_all = "snake_case")]
pub enum LocationRef {
    /// Entrada de `PATH` situada en el índice indicado (base cero).
    PathEntry {
        /// Índice del segmento dentro del valor original de `PATH`,
        /// incluyendo segmentos vacíos que no se buscaron.
        index: usize,
    },
    /// Ubicación explícita situada en el índice indicado (base cero).
    ExplicitLocation {
        /// Índice dentro de `explicit_locations`.
        index: usize,
    },
}

/// Extensión efectiva usada para resolver comandos en directorios.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ExtensionDescriptor {
    /// Extensión normalizada en minúsculas, con punto inicial.
    pub extension: String,
    /// Clase asociada a la extensión.
    pub kind: CandidateKind,
}

/// Estado de presencia de una herramienta tras el descubrimiento.
///
/// `Detected` significa únicamente que existe al menos un archivo candidato
/// local que superó las comprobaciones de metadatos. No implica autenticación,
/// salud, capacidad de ejecución, visión, acceso a modelos ni disponibilidad de
/// ningún servicio.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ToolStatus {
    /// Se encontró al menos un candidato local.
    Detected,
    /// No se encontró ningún candidato en las ubicaciones buscadas.
    NotFound,
}

/// Candidato local encontrado.
///
/// Un candidato representa un archivo distinto. Si el mismo archivo aparece
/// por varias entradas de `PATH` o ubicaciones explícitas, se conserva un solo
/// candidato con el origen principal y las referencias duplicadas en
/// `duplicate_origins`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CliCandidate {
    /// Identificador opaco y determinista dentro del informe, por ejemplo
    /// `codex-01`. El backend puede canjearlo por la ruta real sin enviarla al
    /// frontend.
    pub candidate_id: String,
    /// Herramienta a la que corresponde el nombre base del archivo.
    pub tool: CliTool,
    /// Clase derivada de la extensión.
    pub kind: CandidateKind,
    /// Extensión normalizada en minúsculas, con punto inicial.
    pub extension: String,
    /// Primer origen en el orden de búsqueda (el de mayor precedencia).
    pub origin: LocationRef,
    /// Otros orígenes que resuelven al mismo archivo. Se omiten en JSON si
    /// está vacío.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub duplicate_origins: Vec<LocationRef>,
    /// `true` solo para el candidato de mayor precedencia de la herramienta.
    pub selected: bool,
}

/// Resultado del descubrimiento para una herramienta.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ToolDiscovery {
    /// Herramienta descrita.
    pub tool: CliTool,
    /// Presencia de candidatos locales; nunca disponibilidad del servicio.
    pub status: ToolStatus,
    /// Identificador del candidato seleccionado por precedencia, si existe.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub selected_candidate_id: Option<String>,
    /// Candidatos únicos en orden de precedencia.
    pub candidates: Vec<CliCandidate>,
}

/// Diagnóstico estructurado sin rutas ni mensajes crudos del sistema.
///
/// Cada variante se serializa como objeto con etiqueta `code` en
/// `snake_case`. Los índices son base cero y permiten al llamador relacionar el
/// diagnóstico con su propia entrada de configuración sin exponer la ruta.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "code", rename_all = "snake_case")]
pub enum DiscoveryDiagnostic {
    /// No se suministró `PATH` (`path_env` era `None`).
    PathEnvironmentMissing,
    /// `PATHEXT` tenía entradas no vacías, pero ninguna extensión soportada.
    NoSupportedPathExtensions,
    /// La entrada de `PATH` era relativa, vacía tras normalizar o dependía de
    /// la unidad/directorio actual; se rechazó sin buscarla.
    PathEntryRelative {
        /// Índice del segmento de `PATH`.
        entry_index: usize,
    },
    /// La entrada de `PATH` era UNC, dispositivo, verbatim, URL o una unidad
    /// remota; se rechazó sin acceder a ella.
    PathEntryNonLocal {
        /// Índice del segmento de `PATH`.
        entry_index: usize,
    },
    /// La entrada de `PATH` tenía sintaxis inválida, caracteres no admitidos o
    /// no era UTF-8 válido.
    PathEntryInvalid {
        /// Índice del segmento de `PATH`.
        entry_index: usize,
    },
    /// La entrada de `PATH` no existe o su unidad local no está disponible.
    PathEntryNotFound {
        /// Índice del segmento de `PATH`.
        entry_index: usize,
    },
    /// La entrada de `PATH` existe, pero es un archivo u otro elemento que no
    /// es un directorio.
    PathEntryNotDirectory {
        /// Índice del segmento de `PATH`.
        entry_index: usize,
    },
    /// La entrada de `PATH` o alguno de sus componentes es un enlace simbólico
    /// o punto de unión; no se siguió.
    PathEntryReparsePoint {
        /// Índice del segmento de `PATH`.
        entry_index: usize,
    },
    /// No se pudieron consultar los metadatos de la entrada de `PATH`.
    PathEntryUnreadable {
        /// Índice del segmento de `PATH`.
        entry_index: usize,
    },
    /// La ubicación explícita era relativa o dependía del directorio actual.
    ExplicitLocationRelative {
        /// Índice dentro de `explicit_locations`.
        location_index: usize,
    },
    /// La ubicación explícita era UNC, dispositivo, verbatim, URL o unidad
    /// remota.
    ExplicitLocationNonLocal {
        /// Índice dentro de `explicit_locations`.
        location_index: usize,
    },
    /// La ubicación explícita tenía sintaxis inválida o no era UTF-8 válida.
    ExplicitLocationInvalid {
        /// Índice dentro de `explicit_locations`.
        location_index: usize,
    },
    /// La ubicación explícita no existe o su unidad local no está disponible.
    ExplicitLocationNotFound {
        /// Índice dentro de `explicit_locations`.
        location_index: usize,
    },
    /// La ubicación explícita o alguno de sus componentes es un enlace
    /// simbólico o punto de unión; no se siguió.
    ExplicitLocationReparsePoint {
        /// Índice dentro de `explicit_locations`.
        location_index: usize,
    },
    /// No se pudieron consultar los metadatos de la ubicación explícita.
    ExplicitLocationUnreadable {
        /// Índice dentro de `explicit_locations`.
        location_index: usize,
    },
    /// La ubicación explícita existe, pero no es ni directorio ni archivo
    /// regular.
    ExplicitFileNotRegular {
        /// Índice dentro de `explicit_locations`.
        location_index: usize,
    },
    /// El archivo explícito no tiene el nombre base de ninguna herramienta
    /// soportada.
    ExplicitFileUnsupportedName {
        /// Índice dentro de `explicit_locations`.
        location_index: usize,
    },
    /// El archivo explícito tiene el nombre de una herramienta, pero una
    /// extensión no soportada.
    ExplicitFileUnsupportedExtension {
        /// Índice dentro de `explicit_locations`.
        location_index: usize,
        /// Herramienta identificada por el nombre base del archivo.
        tool: CliTool,
    },
    /// Una ubicación válida ya había sido procesada antes (igualdad léxica sin
    /// distinguir mayúsculas). Se procesó de nuevo solo para registrar el
    /// origen duplicado.
    DuplicateLocation {
        /// Referencia duplicada.
        source: LocationRef,
        /// Primera referencia a la misma ubicación.
        related: LocationRef,
    },
    /// Existía una ruta con el nombre de un candidato, pero no era un archivo
    /// regular (por ejemplo, un directorio).
    CandidateNotRegularFile {
        /// Herramienta cuyo nombre coincidía.
        tool: CliTool,
        /// Extensión sondeada.
        extension: String,
        /// Ubicación donde apareció.
        source: LocationRef,
    },
    /// La ruta candidata era un enlace simbólico o punto de unión; no se
    /// siguió.
    CandidateReparsePoint {
        /// Herramienta cuyo nombre coincidía.
        tool: CliTool,
        /// Extensión sondeada.
        extension: String,
        /// Ubicación donde apareció.
        source: LocationRef,
    },
    /// No se pudieron consultar los metadatos de una ruta candidata.
    CandidateUnreadable {
        /// Herramienta cuyo nombre coincidía.
        tool: CliTool,
        /// Extensión sondeada.
        extension: String,
        /// Ubicación donde apareció.
        source: LocationRef,
    },
}

impl DiscoveryDiagnostic {
    /// Código estable en ASCII (coincide con el campo `code` en JSON).
    pub const fn code(&self) -> &'static str {
        match self {
            Self::PathEnvironmentMissing => "path_environment_missing",
            Self::NoSupportedPathExtensions => "no_supported_path_extensions",
            Self::PathEntryRelative { .. } => "path_entry_relative",
            Self::PathEntryNonLocal { .. } => "path_entry_non_local",
            Self::PathEntryInvalid { .. } => "path_entry_invalid",
            Self::PathEntryNotFound { .. } => "path_entry_not_found",
            Self::PathEntryNotDirectory { .. } => "path_entry_not_directory",
            Self::PathEntryReparsePoint { .. } => "path_entry_reparse_point",
            Self::PathEntryUnreadable { .. } => "path_entry_unreadable",
            Self::ExplicitLocationRelative { .. } => "explicit_location_relative",
            Self::ExplicitLocationNonLocal { .. } => "explicit_location_non_local",
            Self::ExplicitLocationInvalid { .. } => "explicit_location_invalid",
            Self::ExplicitLocationNotFound { .. } => "explicit_location_not_found",
            Self::ExplicitLocationReparsePoint { .. } => "explicit_location_reparse_point",
            Self::ExplicitLocationUnreadable { .. } => "explicit_location_unreadable",
            Self::ExplicitFileNotRegular { .. } => "explicit_file_not_regular",
            Self::ExplicitFileUnsupportedName { .. } => "explicit_file_unsupported_name",
            Self::ExplicitFileUnsupportedExtension { .. } => "explicit_file_unsupported_extension",
            Self::DuplicateLocation { .. } => "duplicate_location",
            Self::CandidateNotRegularFile { .. } => "candidate_not_regular_file",
            Self::CandidateReparsePoint { .. } => "candidate_reparse_point",
            Self::CandidateUnreadable { .. } => "candidate_unreadable",
        }
    }
}

/// Resumen agregado del informe.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DiscoverySummary {
    /// Herramientas con al menos un candidato local (`status = detected`).
    pub detected_tools: usize,
    /// Herramientas sin candidatos locales (`status = not_found`).
    pub not_found_tools: usize,
    /// Total de candidatos únicos.
    pub candidates: usize,
    /// Total de referencias duplicadas a candidatos ya listados.
    pub duplicate_candidate_references: usize,
    /// Total de diagnósticos estructurados.
    pub diagnostics: usize,
}

/// Informe completo de descubrimiento local, seguro para serializar hacia la
/// interfaz.
///
/// No contiene rutas ni contenido de archivos. Los diagnósticos y los orígenes
/// usan índices de la configuración de entrada y códigos estáticos.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DiscoveryReport {
    /// Versión del contrato (`0.1`).
    pub contract_version: DiscoveryContractVersion,
    /// Resultados por herramienta en el orden canónico de [`CliTool::ALL`].
    pub tools: Vec<ToolDiscovery>,
    /// Extensiones efectivas en el orden de resolución aplicado.
    pub effective_extensions: Vec<ExtensionDescriptor>,
    /// Diagnósticos en orden determinista de configuración y búsqueda.
    pub diagnostics: Vec<DiscoveryDiagnostic>,
    /// Conteos agregados.
    pub summary: DiscoverySummary,
}

impl DiscoveryReport {
    /// Devuelve el resultado de una herramienta concreta, si existe.
    pub fn tool(&self, tool: CliTool) -> Option<&ToolDiscovery> {
        self.tools.iter().find(|entry| entry.tool == tool)
    }
}

/// Límite máximo de segmentos crudos aceptados en `PATH`.
pub const MAX_PATH_ENTRIES: usize = 256;
/// Límite máximo de ubicaciones explícitas aceptadas.
pub const MAX_EXPLICIT_LOCATIONS: usize = 64;
/// Límite máximo de segmentos crudos aceptados en `PATHEXT`.
pub const MAX_PATH_EXT_ENTRIES: usize = 64;
/// `PATHEXT` por defecto usado cuando la petición no suministra uno utilizable.
///
/// Es una lista de descubrimiento: incluye `.PS1` al final además de las
/// extensiones clásicas de Windows.
pub const DEFAULT_PATH_EXT: &str = ".COM;.EXE;.BAT;.CMD;.PS1";
