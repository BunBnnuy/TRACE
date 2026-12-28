//! Documento versionado `trace-ai-analysis` v1 y sus tipos públicos.
//!
//! El documento separa los hallazgos en observaciones, relatos del tester e
//! hipótesis, y conserva las citas validadas junto a los datos estructurados
//! del contexto. Los textos del modelo y los textos no confiables se guardan
//! ya neutralizados como datos de una sola línea.

use serde::{Deserialize, Serialize};

/// Metadatos acotados del proveedor que produjo la respuesta.
///
/// `provider_id` debe ser un identificador ASCII visible no vacío de hasta
/// [`crate::MAX_PROVIDER_ID_CHARS`] caracteres. `model`, si existe, se recorta
/// en extremos y admite texto imprimible de hasta [`crate::MAX_MODEL_ID_CHARS`]
/// caracteres, sin controles ni formatos invisibles. La validación definitiva
/// ocurre siempre en [`crate::build_report`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProviderMetadata {
    /// Identificador declarado del proveedor.
    pub provider_id: String,
    /// Nombre o identificador opcional del modelo.
    pub model: Option<String>,
}

impl ProviderMetadata {
    /// Crea metadatos con proveedor y sin modelo declarado.
    pub fn new(provider_id: impl Into<String>) -> Self {
        Self {
            provider_id: provider_id.into(),
            model: None,
        }
    }

    /// Añade el modelo declarado.
    pub fn with_model(mut self, model: impl Into<String>) -> Self {
        self.model = Some(model.into());
        self
    }
}

/// Documento JSON determinista y versionado del informe de análisis de IA.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AiAnalysis {
    /// Esquema fijo (`trace-ai-analysis`).
    pub schema: String,
    /// Versión del esquema (`1`).
    pub schema_version: String,
    /// Aviso explícito de contenido generado por IA y revisión humana.
    pub review_notice: ReviewNotice,
    /// Metadatos acotados del proveedor que produjo la respuesta.
    pub provider: ProviderDocument,
    /// Procedencia, huellas y alcance acotado del contexto enviado.
    pub context: ReportContext,
    /// Resumen de la respuesta de IA, neutralizado como dato.
    pub summary: String,
    /// Hallazgos separados por naturaleza.
    pub findings: FindingsSections,
    /// Limitaciones declaradas por la IA, neutralizadas como datos.
    pub limitations: Vec<String>,
    /// Limitaciones fijas del propio informe, ajenas al modelo.
    pub scope_limitations: Vec<String>,
}

/// Aviso de revisión humana obligatoria.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ReviewNotice {
    /// Siempre `true`: el contenido fue generado por IA.
    pub ai_generated: bool,
    /// Siempre `true`: el contenido requiere revisión humana.
    pub requires_human_review: bool,
    /// Mensaje fijo en español.
    pub message: String,
}

/// Proveedor y modelo opcional declarados por el anfitrión.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ProviderDocument {
    /// Identificador acotado del proveedor.
    pub provider_id: String,
    /// Modelo opcional declarado; `null` si no se informó.
    pub model: Option<String>,
}

/// Metadatos de procedencia y alcance del contexto exacto enviado al modelo.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ReportContext {
    /// Esquema del contexto de entrada (`trace-analysis-model-input`).
    pub input_schema: String,
    /// Versión del esquema del contexto de entrada.
    pub input_schema_version: String,
    /// Identificador validado de la sesión.
    pub session_id: String,
    /// Versión del contrato de evidencia del paquete.
    pub contract_version: String,
    /// SHA-256 de la sesión de origen declarado en el paquete.
    pub source_session_sha256: String,
    /// SHA-256 de los bytes exactos de `manifest.json`.
    pub manifest_sha256: String,
    /// Número de archivos listados y verificados en el manifiesto.
    pub manifest_file_count: usize,
    /// SHA-256 de los bytes exactos devueltos por `ModelInputPreview::context_json`.
    pub context_sha256: String,
    /// Tamaño en bytes UTF-8 del contexto exacto enviado.
    pub context_json_bytes: usize,
    /// Total de eventos de la línea temporal del paquete.
    pub timeline_event_count: usize,
    /// Eventos de la línea temporal incluidos en el contexto.
    pub timeline_events_included: usize,
    /// Total de eventos marcados como bug por el tester.
    pub bug_marked_events_total: usize,
    /// Capturas exportadas disponibles en el paquete.
    pub available_screenshots: usize,
    /// Imágenes seleccionadas explícitamente e incluidas en el contexto.
    pub selected_images: usize,
    /// Entradas de log filtradas disponibles en el paquete.
    pub available_log_entries: usize,
    /// Entradas de log seleccionadas explícitamente e incluidas en el contexto.
    pub selected_log_entries: usize,
    /// Indica si el paquete contiene `filtered-logs.json` y `LOG_REFERENCES.md`.
    pub filtered_logs_present: bool,
    /// Indica si el paquete contiene anotaciones del tester.
    pub tester_annotations_present: bool,
    /// Omisiones y truncamientos aplicados al construir el contexto.
    pub omissions: Vec<ContextOmissionDocument>,
    /// Incertidumbres estructuradas declaradas por el paquete.
    pub package_uncertainties: Vec<ContextUncertaintyDocument>,
}

/// Omisión o truncamiento del contexto, con código estable y conteo.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ContextOmissionDocument {
    /// Código estable de la omisión.
    pub code: String,
    /// Cantidad de elementos afectados.
    pub count: usize,
    /// Descripción fija de la omisión, si existe.
    pub detail: Option<String>,
}

/// Incertidumbre estructurada procedente del paquete, sin mensajes libres.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ContextUncertaintyDocument {
    /// Código estable de la incertidumbre.
    pub code: String,
    /// Índice de evento afectado, si aplica.
    pub event_index: Option<usize>,
    /// Captura afectada, si aplica.
    pub screenshot_id: Option<String>,
    /// Entrada de log afectada, si aplica.
    pub entry_id: Option<String>,
    /// Estado estructurado asociado, si aplica.
    pub status: Option<String>,
}

/// Hallazgos separados en las tres naturalezas admitidas por el contrato.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct FindingsSections {
    /// Observaciones atribuidas a evidencia estructurada del contexto.
    pub observations: Vec<ReportFinding>,
    /// Relatos atribuidos por la IA al tester o a texto no confiable.
    pub tester_reports: Vec<ReportFinding>,
    /// Hipótesis o inferencias de la IA no presentadas como hechos.
    pub hypotheses: Vec<ReportFinding>,
}

/// Hallazgo individual con su enunciado y sus evidencias contextualizadas.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ReportFinding {
    /// Enunciado generado por la IA, neutralizado como dato.
    pub statement: String,
    /// Evidencias citadas, en el mismo orden que `evidence_ids` en la respuesta.
    pub evidence: Vec<EvidenceLink>,
}

/// Cita validada enlazada con su entrada de índice y datos del contexto.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct EvidenceLink {
    /// ID exacto de evidencia citado (`event:`, `image:`, `log:` o `annotation:`).
    pub evidence_id: String,
    /// Categoría del índice (`timeline_event`, `image`, `log_entry` o `tester_annotation`).
    pub kind: String,
    /// Referencia de origen en el paquete (`step-...`, `shot-...`, `entry-...`, etc.).
    pub source_ref: String,
    /// Confianza estructural (`structured_observation` o `untrusted_data`).
    pub trust: String,
    /// Datos del contexto asociados a la evidencia.
    pub context: EvidenceContext,
}

/// Datos de contexto de una evidencia citada, sin bytes de imagen ni rutas absolutas.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum EvidenceContext {
    /// Evento de la línea temporal con paso, tiempo y carga estructurada.
    Event {
        /// Identificador canónico del paso (`step-XXXXXX`).
        step_id: String,
        /// Índice basado en cero en la línea temporal original.
        event_index: usize,
        /// Identificador estable del evento en v0.3, si existe.
        event_id: Option<String>,
        /// Offset en milisegundos desde el inicio de la sesión.
        at_ms: u64,
        /// Indica si el tester marcó el evento como bug.
        bug_marked: bool,
        /// Carga estructurada validada del evento, sin textos no confiables.
        event: ReportEvent,
        /// Textos no confiables asociados al evento (etiquetas, leyendas, notas, UIA).
        untrusted_texts: Vec<UntrustedText>,
    },
    /// Imagen seleccionada: solo metadatos, ruta relativa y SHA-256.
    Image {
        /// Identificador de la captura en el catálogo.
        screenshot_id: String,
        /// Ruta relativa segura dentro del paquete.
        package_path: String,
        /// Tipo MIME verificado.
        media_type: String,
        /// Ancho verificado en píxeles.
        width: u32,
        /// Alto verificado en píxeles.
        height: u32,
        /// SHA-256 de los bytes exactos del PNG.
        sha256: String,
        /// Textos no confiables asociados (por ejemplo, la leyenda).
        untrusted_texts: Vec<UntrustedText>,
    },
    /// Entrada de log seleccionada con metadatos y textos no confiables asociados.
    Log {
        /// Identificador opaco de la entrada.
        entry_id: String,
        /// Offset en milisegundos desde el inicio de la sesión.
        at_ms: u64,
        /// Marca de tiempo UTC normalizada.
        timestamp_utc: String,
        /// Desplazamiento horario original en minutos.
        timestamp_offset_minutes: i16,
        /// Nivel canónico.
        level: String,
        /// Alias original del nivel.
        original_level: String,
        /// Fuente opaca (`source-N`); nunca una ruta.
        source_id: String,
        /// Indica si el mensaje fue anonimizado heurísticamente.
        anonymized: bool,
        /// Indica si el mensaje ya venía truncado en el paquete.
        message_truncated: bool,
        /// Indica si la lista de correlaciones venía truncada en el paquete.
        correlated_evidence_truncated: bool,
        /// Correlaciones temporales incluidas (no implican causalidad).
        correlated_evidence: Vec<CorrelatedEvidenceDocument>,
        /// Textos no confiables asociados (mensaje y etiquetas de correlación).
        untrusted_texts: Vec<UntrustedText>,
    },
    /// Anotación del tester tratada como texto no confiable.
    Annotation {
        /// Campo de la anotación (`expected` u `observed`).
        field: String,
        /// Texto neutralizado de la anotación.
        text: String,
        /// Indica si el texto se recortó al límite del contexto.
        truncated: bool,
    },
}

/// Texto no confiable asociado a una evidencia, ya neutralizado.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct UntrustedText {
    /// Nombre lógico del campo de origen.
    pub field: String,
    /// Texto neutralizado de una sola línea; siempre debe tratarse como dato.
    pub text: String,
    /// Indica si el contexto recortó el texto.
    pub truncated: bool,
}

/// Carga estructurada y validada de un evento de la línea temporal.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum ReportEvent {
    /// Marcador de la sesión.
    Marker {
        /// Tipo canónico de marcador.
        marker_kind: String,
    },
    /// Evento de captura.
    Screenshot {
        /// Identificador de la captura en el catálogo.
        screenshot_id: String,
        /// Indica si el PNG fue incluido en el paquete exportado.
        included_in_package: bool,
    },
    /// Clic con coordenadas relativas al área visible del objetivo.
    Click {
        /// Botón (`left` o `right`).
        button: String,
        /// Espacio de coordenadas declarado.
        coordinate_space: String,
        /// Coordenada X relativa al objetivo.
        x: u32,
        /// Coordenada Y relativa al objetivo.
        y: u32,
        /// Ancho del objetivo en el momento del clic.
        target_width: u32,
        /// Alto del objetivo en el momento del clic.
        target_height: u32,
        /// Zona del clic (`target` o `child`).
        hit: String,
        /// Captura previa referenciada, si existe.
        before_screenshot_id: Option<String>,
        /// Estado y vínculo de la captura posterior.
        after_capture: AfterCaptureDocument,
        /// Observación UIA recíproca en v0.3, si existe.
        uia_observation_id: Option<String>,
    },
    /// Observación UIA asociada a un clic (solo v0.3).
    UiaObservation {
        /// `event_id` del clic referenciado.
        click_event_id: String,
        /// Estado canónico de la observación UIA.
        status: String,
        /// Control estructurado si la observación fue capturada.
        control: Option<UiaControlDocument>,
    },
}

/// Estado y vínculo de la captura posterior de un clic.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AfterCaptureDocument {
    /// Estado canónico de la captura posterior.
    pub status: String,
    /// Captura vinculada, si existe.
    pub screenshot_id: Option<String>,
    /// Offset de la captura vinculada, si existe.
    pub captured_at_ms: Option<u64>,
}

/// Control UIA observado, sin nombres libres (esos van en `untrusted_texts`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct UiaControlDocument {
    /// Tipo de control admitido por `trace-evidence`.
    pub control_type: String,
    /// Motivo estructurado de omisión del nombre, si se omitió.
    pub name_omitted: Option<String>,
    /// Indicadores de estado del control.
    pub state: UiaStateDocument,
    /// Rectángulo relativo al objetivo del clic.
    pub rect: UiaRectDocument,
}

/// Estado booleano del control UIA.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct UiaStateDocument {
    /// Control habilitado.
    pub enabled: bool,
    /// Control con foco.
    pub focused: bool,
    /// Control seleccionado.
    pub selected: bool,
    /// Estado expandido, si aplica.
    pub expanded: Option<bool>,
    /// Estado marcado, si aplica.
    pub checked: Option<bool>,
    /// Control fuera de pantalla.
    pub offscreen: bool,
    /// Control de solo lectura.
    pub read_only: bool,
}

/// Rectángulo relativo de un control UIA.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct UiaRectDocument {
    /// Coordenada X.
    pub x: u32,
    /// Coordenada Y.
    pub y: u32,
    /// Ancho.
    pub width: u32,
    /// Alto.
    pub height: u32,
}

/// Correlación temporal de una entrada de log con un evento (no causal).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CorrelatedEvidenceDocument {
    /// Offset del evento correlacionado.
    pub at_ms: u64,
    /// Tipo de evento correlacionado.
    pub kind: String,
    /// Tipo de coincidencia (`exact` o `proximity`), si consta.
    pub match_kind: Option<String>,
    /// Diferencia firmada en milisegundos, si consta.
    pub delta_ms: Option<i64>,
    /// Indica empate de candidatos a mínima distancia temporal.
    pub tie: bool,
    /// Indica si la etiqueta correlacionada venía truncada en el paquete.
    pub label_truncated: bool,
}
