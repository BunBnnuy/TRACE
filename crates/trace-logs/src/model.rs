//! Modelo serializable de la vista previa, filtros, límites y petición.

use std::fmt;
use std::path::PathBuf;

use serde::{Deserialize, Serialize};

use crate::error::{LimitField, LimitRule, PreviewError, ProximityWindowError};
use crate::timestamp::SessionWindow;

/// Versión del contrato de vista previa.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum LogsContractVersion {
    /// Contrato `0.1`.
    #[default]
    #[serde(rename = "0.1")]
    V0_1,
}

impl LogsContractVersion {
    /// Versión actual.
    pub const CURRENT: Self = Self::V0_1;
    /// Representación canónica.
    pub const AS_STR: &'static str = "0.1";
}

impl fmt::Display for LogsContractVersion {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(Self::AS_STR)
    }
}

/// Nivel canónico compatible con `trace-evidence`, ordenado de menor a mayor.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum LogLevel {
    /// Depuración.
    Debug,
    /// Informativo.
    Info,
    /// Advertencia.
    Warning,
    /// Error.
    Error,
}

impl LogLevel {
    /// Nombre canónico en JSON.
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Debug => "debug",
            Self::Info => "info",
            Self::Warning => "warning",
            Self::Error => "error",
        }
    }
}

impl fmt::Display for LogLevel {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

/// Límite por defecto de bytes leídos por archivo (2 MiB).
pub const DEFAULT_MAX_BYTES_PER_FILE: usize = 2 * 1024 * 1024;
/// Límite duro de bytes leídos por archivo (16 MiB).
pub const HARD_MAX_BYTES_PER_FILE: usize = 16 * 1024 * 1024;
/// Límite por defecto de bytes leídos en total (8 MiB).
pub const DEFAULT_MAX_TOTAL_BYTES: usize = 8 * 1024 * 1024;
/// Límite duro de bytes leídos en total (64 MiB).
pub const HARD_MAX_TOTAL_BYTES: usize = 64 * 1024 * 1024;
/// Límite por defecto de bytes por línea (16 KiB).
pub const DEFAULT_MAX_LINE_BYTES: usize = 16 * 1024;
/// Límite duro de bytes por línea (256 KiB).
pub const HARD_MAX_LINE_BYTES: usize = 256 * 1024;
/// Límite por defecto de entradas incluidas (2 000).
pub const DEFAULT_MAX_ENTRIES: usize = 2_000;
/// Límite duro de entradas incluidas (10 000).
pub const HARD_MAX_ENTRIES: usize = 10_000;
/// Límite por defecto de fuentes procesadas (16).
pub const DEFAULT_MAX_SOURCES: usize = 16;
/// Límite duro de fuentes procesadas (64).
pub const HARD_MAX_SOURCES: usize = 64;
/// Límite por defecto de caracteres por mensaje (2 000).
pub const DEFAULT_MAX_MESSAGE_CHARS: usize = 2_000;
/// Límite duro de caracteres por mensaje (2 000).
pub const HARD_MAX_MESSAGE_CHARS: usize = 2_000;
/// Máximo absoluto de eventos de evidencia aceptados en la petición.
pub const HARD_MAX_EVIDENCE_EVENTS: usize = 10_000;
/// Máximo de caracteres de una etiqueta de evidencia ya anonimizada.
pub const MAX_EVIDENCE_LABEL_CHARS: usize = 200;
/// Máximo de detalles individuales de omisión conservados en la salida.
pub const MAX_OMISSION_DETAILS: usize = 512;
/// Longitud máxima de `session_id`.
pub const MAX_SESSION_ID_CHARS: usize = 64;
/// Ventana de proximidad por defecto si se usa [`ProximityWindow::default`] (250 ms).
pub const DEFAULT_PROXIMITY_WINDOW_MS: u64 = 250;
/// Ventana de proximidad máxima admitida (2 000 ms).
pub const HARD_MAX_PROXIMITY_WINDOW_MS: u64 = 2_000;
/// Máximo de candidatos de proximidad conservados por entrada (8).
///
/// Si hay más eventos dentro de la ventana, se conservan los más cercanos en
/// orden determinista y se marca `correlated_evidence_truncated = true`.
pub const MAX_PROXIMITY_CANDIDATES_PER_ENTRY: usize = 8;

/// Ventana inclusiva de correlación por proximidad, en milisegundos.
///
/// Solo se usa si el llamador configura la opción en
/// [`LogPreviewRequest`]. Debe estar en `1..=HARD_MAX_PROXIMITY_WINDOW_MS`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(try_from = "u64", into = "u64")]
pub struct ProximityWindow(u64);

impl ProximityWindow {
    /// Valida y construye una ventana de proximidad en milisegundos.
    pub fn new(window_ms: u64) -> Result<Self, ProximityWindowError> {
        if window_ms == 0 {
            return Err(ProximityWindowError::MustBePositive);
        }
        if window_ms > HARD_MAX_PROXIMITY_WINDOW_MS {
            return Err(ProximityWindowError::ExceedsHardMaximum {
                hard_max_ms: HARD_MAX_PROXIMITY_WINDOW_MS,
            });
        }
        Ok(Self(window_ms))
    }

    /// Ventana en milisegundos.
    pub const fn window_ms(self) -> u64 {
        self.0
    }
}

impl Default for ProximityWindow {
    fn default() -> Self {
        Self(DEFAULT_PROXIMITY_WINDOW_MS)
    }
}

impl TryFrom<u64> for ProximityWindow {
    type Error = ProximityWindowError;

    fn try_from(value: u64) -> Result<Self, Self::Error> {
        Self::new(value)
    }
}

impl From<ProximityWindow> for u64 {
    fn from(value: ProximityWindow) -> Self {
        value.0
    }
}

/// Filtros aplicados a las entradas.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct LogFilters {
    /// Solo se incluyen entradas con nivel igual o superior.
    #[serde(default = "default_minimum_level")]
    pub minimum_level: LogLevel,
}

fn default_minimum_level() -> LogLevel {
    LogLevel::Info
}

impl Default for LogFilters {
    fn default() -> Self {
        Self {
            minimum_level: LogLevel::Info,
        }
    }
}

/// Límites de lectura y salida.
///
/// Todos los campos deben ser mayores que cero y no superar su máximo duro.
/// `max_entries` se aplica en orden de lectura (fuente y línea); la salida se
/// ordena después por tiempo.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct LogLimits {
    /// Bytes máximos leídos de cada archivo.
    pub max_bytes_per_file: usize,
    /// Bytes máximos leídos entre todas las fuentes.
    pub max_total_bytes: usize,
    /// Bytes máximos de una línea lógica, sin `\n` ni `\r` final.
    pub max_line_bytes: usize,
    /// Máximo de entradas incluidas en la vista previa.
    pub max_entries: usize,
    /// Máximo de fuentes procesadas de la lista seleccionada.
    pub max_sources: usize,
    /// Máximo de caracteres Unicode del mensaje ya anonimizado.
    pub max_message_chars: usize,
}

impl Default for LogLimits {
    fn default() -> Self {
        Self {
            max_bytes_per_file: DEFAULT_MAX_BYTES_PER_FILE,
            max_total_bytes: DEFAULT_MAX_TOTAL_BYTES,
            max_line_bytes: DEFAULT_MAX_LINE_BYTES,
            max_entries: DEFAULT_MAX_ENTRIES,
            max_sources: DEFAULT_MAX_SOURCES,
            max_message_chars: DEFAULT_MAX_MESSAGE_CHARS,
        }
    }
}

impl LogLimits {
    /// Valida que todos los límites estén en rango.
    pub fn validate(&self) -> Result<(), PreviewError> {
        validate_limit(
            LimitField::MaxBytesPerFile,
            self.max_bytes_per_file,
            HARD_MAX_BYTES_PER_FILE,
        )?;
        validate_limit(
            LimitField::MaxTotalBytes,
            self.max_total_bytes,
            HARD_MAX_TOTAL_BYTES,
        )?;
        validate_limit(
            LimitField::MaxLineBytes,
            self.max_line_bytes,
            HARD_MAX_LINE_BYTES,
        )?;
        validate_limit(LimitField::MaxEntries, self.max_entries, HARD_MAX_ENTRIES)?;
        validate_limit(LimitField::MaxSources, self.max_sources, HARD_MAX_SOURCES)?;
        validate_limit(
            LimitField::MaxMessageChars,
            self.max_message_chars,
            HARD_MAX_MESSAGE_CHARS,
        )?;
        Ok(())
    }
}

fn validate_limit(field: LimitField, value: usize, hard_max: usize) -> Result<(), PreviewError> {
    if value == 0 {
        return Err(PreviewError::InvalidLimits {
            field,
            rule: LimitRule::MustBePositive,
        });
    }
    if value > hard_max {
        return Err(PreviewError::InvalidLimits {
            field,
            rule: LimitRule::ExceedsHardMaximum { hard_max },
        });
    }
    Ok(())
}

/// Formato deducido de la extensión explícita.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SourceFormat {
    /// `.log` o `.txt`: una línea por entrada con prefijo timestamp + nivel.
    Text,
    /// `.jsonl`: un objeto JSON por línea.
    JsonLines,
}

/// Tipo de evento de `trace-evidence` usado para la correlación.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum EvidenceEventKind {
    /// Marcador.
    Marker,
    /// Acción.
    Action,
    /// Captura.
    Screenshot,
    /// Instantánea UIA.
    #[serde(rename = "uia")]
    Uia,
    /// Log.
    Log,
    /// Cualquier otro tipo, o tipo no especificado.
    #[default]
    Other,
}

/// Resumen de un evento de `trace-evidence` para correlacionar por `at_ms`.
///
/// La etiqueta es entrada cruda del llamador: la biblioteca la anonimiza y
/// acota antes de copiarla a la vista previa. `Debug` no muestra la etiqueta.
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct EvidenceEvent {
    /// Offset en milisegundos desde el inicio de la sesión.
    pub at_ms: u64,
    /// Tipo de evento de evidencia.
    #[serde(default)]
    pub kind: EvidenceEventKind,
    /// Etiqueta breve opcional; nunca se emite sin anonimizar.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub label: Option<String>,
}

impl fmt::Debug for EvidenceEvent {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("EvidenceEvent")
            .field("at_ms", &self.at_ms)
            .field("kind", &self.kind)
            .field("label", &self.label.as_ref().map(|_| "<etiqueta>"))
            .finish()
    }
}

/// Tipo de coincidencia de un evento correlacionado.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum EvidenceMatchKind {
    /// Coincidencia exacta de `at_ms`; siempre tiene prioridad.
    Exact,
    /// Coincidencia por proximidad dentro de la ventana configurada.
    Proximity,
}

/// Evento de evidencia ya correlacionado y con etiqueta anonimizada.
///
/// Los campos `delta_ms`, `match_kind` y `tie` solo se emiten cuando la
/// petición activa la correlación por proximidad; sin esa opción la
/// serialización conserva exactamente el contrato anterior.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CorrelatedEvidenceEvent {
    /// Offset en milisegundos del evento de evidencia.
    pub at_ms: u64,
    /// Tipo de evento de evidencia.
    pub kind: EvidenceEventKind,
    /// Etiqueta anonimizada y acotada, si existía.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub label: Option<String>,
    /// `true` si la etiqueta se recortó a `MAX_EVIDENCE_LABEL_CHARS`.
    #[serde(default, skip_serializing_if = "is_false")]
    pub label_truncated: bool,
    /// Delta firmado `at_ms_entrada - at_ms_evento`, en milisegundos.
    ///
    /// Positivo si el evento ocurrió antes que la entrada, negativo si ocurrió
    /// después y `0` en coincidencia exacta. Solo está presente cuando la
    /// correlación por proximidad está activa. No atribuye causalidad.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub delta_ms: Option<i64>,
    /// Tipo de coincidencia cuando la correlación por proximidad está activa.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub match_kind: Option<EvidenceMatchKind>,
    /// `true` si el candidato de proximidad comparte la mínima distancia
    /// absoluta con otro candidato (empate).
    #[serde(default, skip_serializing_if = "is_false")]
    pub tie: bool,
}

fn is_false(value: &bool) -> bool {
    !*value
}

/// Entrada de log ya filtrada, anonimizada y correlacionada.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct LogPreviewEntry {
    /// Identificador estable en la vista previa: `log-000001`, etc.
    pub entry_id: String,
    /// Offset en milisegundos desde el inicio de la sesión.
    pub at_ms: u64,
    /// Marca de tiempo normalizada a UTC RFC 3339.
    pub timestamp_utc: String,
    /// Desplazamiento original de la marca de tiempo, en minutos.
    pub timestamp_offset_minutes: i16,
    /// Nivel canónico.
    pub level: LogLevel,
    /// Alias conocido de nivel tal como se reconoció (mayúsculas ASCII).
    pub original_level: String,
    /// Identificador opaco de la fuente (`source-01`, ...).
    pub source_id: String,
    /// Mensaje anonimizado, normalizado y acotado.
    pub message: String,
    /// `true` si se aplicó alguna sustitución de anonimización al mensaje.
    pub anonymized: bool,
    /// `true` si el mensaje se recortó por `max_message_chars`.
    pub message_truncated: bool,
    /// Eventos de evidencia correlacionados: coincidencia exacta prioritaria
    /// o, si está activa la proximidad, candidatos dentro de la ventana.
    pub correlated_evidence: Vec<CorrelatedEvidenceEvent>,
    /// `true` si había más candidatos de proximidad dentro de la ventana que
    /// `MAX_PROXIMITY_CANDIDATES_PER_ENTRY`.
    #[serde(default, skip_serializing_if = "is_false")]
    pub correlated_evidence_truncated: bool,
}

/// Motivo de una omisión. Nunca incluye contenido de la línea.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum OmissionReason {
    /// Ruta vacía o sin nombre de archivo.
    InvalidPath,
    /// Ruta no local (UNC, dispositivo, verbatim, etc.).
    NonLocalPath,
    /// Extensión distinta de `.log`, `.txt` o `.jsonl`.
    UnsupportedExtension,
    /// Ruta ya seleccionada antes con la misma representación.
    DuplicateSource,
    /// Se superó `max_sources`; la fuente no se abrió.
    SourceLimitReached,
    /// Se agotó `max_total_bytes`; la fuente no se abrió.
    TotalByteBudgetExhausted,
    /// La ruta existe pero no es un archivo regular.
    NotRegularFile,
    /// La ruta es un enlace simbólico.
    SymbolicLink,
    /// No se pudo leer la fuente.
    Unreadable,
    /// Marca de tiempo anterior al inicio de la sesión.
    BeforeSession,
    /// Marca de tiempo posterior al fin de la sesión.
    AfterSession,
    /// Nivel inferior a `minimum_level`.
    BelowMinimumLevel,
    /// La línea supera `max_line_bytes`.
    LineTooLong,
    /// La línea no es UTF-8 válido.
    InvalidUtf8,
    /// Línea de texto sin la forma esperada.
    UnrecognizedFormat,
    /// Línea `.jsonl` que no es un objeto JSON válido.
    InvalidJson,
    /// Falta el campo de marca de tiempo.
    MissingTimestamp,
    /// La marca de tiempo no tiene zona explícita o usa `-00:00`.
    MissingTimezone,
    /// La marca de tiempo no es RFC 3339 válida.
    InvalidTimestamp,
    /// Falta el campo de nivel.
    MissingLevel,
    /// Nivel ausente de la tabla de alias o con tipo inválido.
    UnsupportedLevel,
    /// Falta el campo de mensaje.
    MissingMessage,
    /// El mensaje no es una cadena.
    InvalidMessage,
    /// El mensaje está vacío o queda vacío tras normalizarlo.
    EmptyMessage,
    /// Se superó `max_entries` en orden de lectura.
    EntryLimitReached,
}

/// Detalle acotado de una omisión.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct OmissionDetail {
    /// Fuente opaca afectada.
    pub source_id: String,
    /// Número de línea física (1-based) si la omisión es de línea.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub line: Option<u64>,
    /// Motivo.
    pub reason: OmissionReason,
}

/// Conteo agregado por motivo.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct OmissionCount {
    /// Motivo.
    pub reason: OmissionReason,
    /// Total exacto de omisiones con ese motivo.
    pub count: u64,
}

/// Reporte de omisiones: conteos exactos y detalles acotados.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct OmissionReport {
    /// Total exacto de registros de omisión (líneas y fuentes).
    pub total: u64,
    /// Conteos exactos por motivo, en orden estable de enum.
    pub by_reason: Vec<OmissionCount>,
    /// Primeros `MAX_OMISSION_DETAILS` detalles en orden de procesamiento.
    pub details: Vec<OmissionDetail>,
    /// `true` si existen más detalles que los conservados.
    pub details_truncated: bool,
}

/// Incertidumbre detectada durante la construcción de la vista previa.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum UncertaintyKind {
    /// Se leyó solo un prefijo de la fuente.
    SourceTruncated {
        /// Bytes que quedaron sin leer según el tamaño observado al abrir.
        unexamined_bytes: u64,
        /// Se descartó un tramo final sin salto de línea por posible corte.
        partial_trailing_line_discarded: bool,
    },
    /// Se agotó el presupuesto total y quedaron fuentes sin abrir.
    TotalByteBudgetExhausted,
    /// Se alcanzó `max_entries`; hay entradas válidas omitidas.
    MaxEntriesReached {
        /// Límite aplicado.
        max_entries: usize,
    },
    /// Los conteos son exactos pero se recortó la lista de detalles.
    OmissionDetailsTruncated {
        /// Máximo de detalles conservados.
        max_details: usize,
    },
    /// La fracción de segundo tenía resolución inferior al milisegundo y se
    /// truncó al calcular `at_ms` y al correlacionar.
    SubmillisecondTimestamp,
    /// Un alias de nivel se colapsó a un nivel canónico de menor granularidad.
    LevelCollapsed {
        /// Alias reconocido (mayúsculas ASCII).
        original_level: String,
        /// Nivel canónico resultante.
        normalized_level: LogLevel,
    },
    /// El desplazamiento explícito es válido pero supera `±14:00`.
    UnusualTimezoneOffset {
        /// Desplazamiento en minutos.
        offset_minutes: i16,
    },
    /// El mensaje anonimizado se recortó por longitud.
    MessageTruncated {
        /// Límite de caracteres aplicado.
        max_chars: usize,
    },
}

/// Incertidumbre con referencias opacas y números de línea seguros.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Uncertainty {
    /// Detalle de la incertidumbre.
    #[serde(flatten)]
    pub kind: UncertaintyKind,
    /// Fuente opaca afectada, si aplica.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub source_id: Option<String>,
    /// Línea física afectada, si aplica.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub line: Option<u64>,
    /// Entrada de la vista previa afectada, si aplica.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub entry_id: Option<String>,
}

/// Estado final de una fuente seleccionada.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "state", rename_all = "snake_case")]
pub enum SourceStatus {
    /// La fuente se abrió y se procesó (posiblemente solo un prefijo).
    Processed {
        /// `true` si se alcanzó un límite de bytes.
        truncated: bool,
        /// Bytes no leídos según el tamaño observado, si hubo truncamiento.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        unexamined_bytes: Option<u64>,
    },
    /// La fuente no se procesó.
    Skipped {
        /// Motivo estático.
        reason: OmissionReason,
    },
}

/// Resumen de una fuente seleccionada, sin ruta ni nombre de archivo.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SourceSummary {
    /// Identificador opaco asignado por posición de selección.
    pub source_id: String,
    /// Formato reconocido por extensión, si la extensión era válida.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub format: Option<SourceFormat>,
    /// Estado final.
    pub status: SourceStatus,
    /// Bytes físicamente leídos de la fuente.
    pub bytes_read: u64,
    /// Bytes pertenecientes a líneas completas procesadas.
    pub bytes_processed: u64,
    /// Entradas incluidas en la vista previa.
    pub entries_included: u64,
    /// Líneas omitidas por motivos de línea.
    pub lines_omitted: u64,
}

/// Ventana de sesión normalizada que se muestra en la vista previa.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PreviewSession {
    /// Inicio en UTC RFC 3339.
    pub started_at_utc: String,
    /// Fin en UTC RFC 3339.
    pub ended_at_utc: String,
    /// Duración truncada a milisegundos.
    pub duration_ms: u64,
}

/// Política efectiva aplicada a la vista previa.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct AppliedLogPolicy {
    /// Filtros.
    pub filters: LogFilters,
    /// Límites validados.
    pub limits: LogLimits,
    /// Ventana de proximidad activa en milisegundos, si se configuró.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub proximity_window_ms: Option<u64>,
}

/// Totales agregados de la vista previa.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PreviewSummary {
    /// Fuentes seleccionadas.
    pub selected_sources: usize,
    /// Fuentes abiertas y procesadas.
    pub processed_sources: usize,
    /// Fuentes omitidas sin procesar.
    pub skipped_sources: usize,
    /// Fuentes procesadas solo parcialmente por límite de bytes.
    pub truncated_sources: usize,
    /// Suma de bytes físicamente leídos.
    pub bytes_read: u64,
    /// Entradas incluidas.
    pub entries_included: usize,
    /// Líneas omitidas por motivos de línea.
    pub lines_omitted: u64,
    /// Omisiones correspondientes a fuentes completas.
    pub source_omissions: u64,
    /// Total de registros de omisión.
    pub omitted_total: u64,
    /// Entradas con alguna sustitución de anonimización.
    pub anonymized_entries: usize,
    /// Entradas con al menos un evento de evidencia correlacionado.
    pub correlated_entries: usize,
    /// Cantidad de incertidumbres reportadas.
    pub uncertainty_count: usize,
}

/// Vista previa serializable y revisable antes de exportar.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct LogPreview {
    /// Versión del contrato de vista previa.
    pub contract_version: LogsContractVersion,
    /// Identificador seguro de la sesión.
    pub session_id: String,
    /// Ventana temporal normalizada.
    pub session: PreviewSession,
    /// Política aplicada.
    pub policy: AppliedLogPolicy,
    /// Entradas incluidas, ordenadas por tiempo.
    pub entries: Vec<LogPreviewEntry>,
    /// Resumen por fuente seleccionada, en orden de selección.
    pub sources: Vec<SourceSummary>,
    /// Omisiones.
    pub omissions: OmissionReport,
    /// Incertidumbres.
    pub uncertainties: Vec<Uncertainty>,
    /// Totales agregados.
    pub summary: PreviewSummary,
}

/// Petición de vista previa.
///
/// `sources` contiene las rutas locales seleccionadas explícitamente. La
/// petición no implementa `Serialize` ni muestra rutas o etiquetas en `Debug`.
#[derive(Clone, PartialEq, Eq)]
pub struct LogPreviewRequest {
    /// Identificador ASCII seguro de la sesión (`1..=64` caracteres).
    pub session_id: String,
    /// Ventana de sesión.
    pub session: SessionWindow,
    /// Rutas locales seleccionadas explícitamente, en orden.
    pub sources: Vec<PathBuf>,
    /// Eventos de `trace-evidence` resumidos para correlación por `at_ms`.
    pub evidence_events: Vec<EvidenceEvent>,
    /// Filtros.
    pub filters: LogFilters,
    /// Límites.
    pub limits: LogLimits,
    /// Ventana opcional de correlación por proximidad. `None` mantiene la
    /// correlación exacta y el contrato de salida anteriores.
    pub proximity_window: Option<ProximityWindow>,
}

impl LogPreviewRequest {
    /// Crea una petición con filtros y límites por defecto, sin evidencia y
    /// con correlación exacta únicamente (`proximity_window = None`).
    pub fn new(
        session_id: impl Into<String>,
        session: SessionWindow,
        sources: Vec<PathBuf>,
    ) -> Self {
        Self {
            session_id: session_id.into(),
            session,
            sources,
            evidence_events: Vec::new(),
            filters: LogFilters::default(),
            limits: LogLimits::default(),
            proximity_window: None,
        }
    }

    /// Reemplaza los filtros.
    pub fn with_filters(mut self, filters: LogFilters) -> Self {
        self.filters = filters;
        self
    }

    /// Reemplaza los límites.
    pub fn with_limits(mut self, limits: LogLimits) -> Self {
        self.limits = limits;
        self
    }

    /// Reemplaza los eventos de evidencia.
    pub fn with_evidence_events(mut self, evidence_events: Vec<EvidenceEvent>) -> Self {
        self.evidence_events = evidence_events;
        self
    }

    /// Activa la correlación por proximidad con una ventana ya validada.
    pub fn with_proximity_window(mut self, window: ProximityWindow) -> Self {
        self.proximity_window = Some(window);
        self
    }

    /// Activa la correlación por proximidad validando la ventana en ms.
    pub fn with_proximity_window_ms(self, window_ms: u64) -> Result<Self, ProximityWindowError> {
        Ok(self.with_proximity_window(ProximityWindow::new(window_ms)?))
    }

    /// Desactiva la correlación por proximidad y vuelve a la coincidencia exacta.
    pub fn without_proximity(mut self) -> Self {
        self.proximity_window = None;
        self
    }
}

impl fmt::Debug for LogPreviewRequest {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("LogPreviewRequest")
            .field("session_id", &self.session_id)
            .field("session", &self.session)
            .field("source_count", &self.sources.len())
            .field("evidence_event_count", &self.evidence_events.len())
            .field("filters", &self.filters)
            .field("limits", &self.limits)
            .field(
                "proximity_window_ms",
                &self.proximity_window.map(ProximityWindow::window_ms),
            )
            .finish()
    }
}
