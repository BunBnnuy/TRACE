import type {
  EvidenceEventKind,
  EvidenceMatchKind,
  LogLevel,
  OmissionReason,
  SourceFormat,
  Uncertainty,
} from "./contract";

export const LOG_LEVEL_LABELS: Record<LogLevel, string> = {
  debug: "Depuración",
  info: "Información",
  warning: "Advertencia",
  error: "Error",
};

export const OMISSION_REASON_LABELS: Record<OmissionReason, string> = {
  invalid_path: "Ruta vacía o sin nombre de archivo",
  non_local_path: "Ruta no local o nombre peligroso",
  unsupported_extension: "Extensión no admitida",
  duplicate_source: "Fuente duplicada",
  source_limit_reached: "Límite de fuentes alcanzado",
  total_byte_budget_exhausted: "Presupuesto total de bytes agotado",
  not_regular_file: "No es un archivo regular",
  symbolic_link: "Enlace simbólico",
  unreadable: "No se pudo leer la fuente",
  before_session: "Anterior al inicio de la sesión",
  after_session: "Posterior al fin de la sesión",
  below_minimum_level: "Nivel inferior al mínimo",
  line_too_long: "Línea demasiado larga",
  invalid_utf8: "UTF-8 inválido",
  unrecognized_format: "Formato de línea no reconocido",
  invalid_json: "JSON inválido",
  missing_timestamp: "Falta la marca de tiempo",
  missing_timezone: "Falta la zona horaria",
  invalid_timestamp: "Marca de tiempo inválida",
  missing_level: "Falta el nivel",
  unsupported_level: "Nivel no admitido",
  missing_message: "Falta el mensaje",
  invalid_message: "Mensaje inválido",
  empty_message: "Mensaje vacío",
  entry_limit_reached: "Límite de entradas alcanzado",
};

export const SOURCE_FORMAT_LABELS: Record<SourceFormat, string> = {
  text: "Texto (.log/.txt)",
  jsonl: "JSON Lines (.jsonl)",
};

export const EVIDENCE_KIND_LABELS: Record<EvidenceEventKind, string> = {
  marker: "Marcador",
  action: "Acción",
  screenshot: "Captura",
  uia: "Observación UIA",
  log: "Log",
  other: "Otro",
};

export const EVIDENCE_MATCH_LABELS: Record<EvidenceMatchKind, string> = {
  exact: "Coincidencia exacta",
  proximity: "Proximidad temporal",
};

export const UNCERTAINTY_KIND_LABELS: Record<Uncertainty["kind"], string> = {
  source_truncated: "Fuente truncada",
  total_byte_budget_exhausted: "Presupuesto total agotado",
  max_entries_reached: "Límite de entradas alcanzado",
  omission_details_truncated: "Detalles de omisión truncados",
  submillisecond_timestamp: "Marca con submilisegundos",
  level_collapsed: "Nivel normalizado",
  unusual_timezone_offset: "Desplazamiento horario inusual",
  message_truncated: "Mensaje recortado",
};

export function formatSignedDelta(deltaMs: number): string {
  const sign = deltaMs > 0 ? "+" : "";
  return `${sign}${deltaMs} ms`;
}

export function describeDelta(deltaMs: number): string {
  if (deltaMs > 0) return "evento anterior a la entrada";
  if (deltaMs < 0) return "evento posterior a la entrada";
  return "mismo instante que la entrada";
}

export function formatUtcOffset(offsetMinutes: number): string {
  if (offsetMinutes === 0) return "UTC";
  const sign = offsetMinutes > 0 ? "+" : "-";
  const absolute = Math.abs(offsetMinutes);
  const hours = Math.floor(absolute / 60);
  const minutes = absolute % 60;
  return `UTC${sign}${String(hours).padStart(2, "0")}:${String(minutes).padStart(2, "0")}`;
}

export function formatBytes(bytes: number): string {
  return `${bytes} B`;
}

export function formatDurationMs(ms: number): string {
  return `${ms} ms`;
}

export function describeUncertainty(uncertainty: Uncertainty): string {
  switch (uncertainty.kind) {
    case "source_truncated":
      return `Se leyó solo un prefijo de la fuente: ${uncertainty.unexamined_bytes} bytes sin examinar${
        uncertainty.partial_trailing_line_discarded
          ? " y se descartó el tramo final sin salto de línea"
          : ""
      }.`;
    case "total_byte_budget_exhausted":
      return "Se agotó el presupuesto total de bytes; algunas fuentes quedaron sin abrir.";
    case "max_entries_reached":
      return `Se alcanzó el máximo de ${uncertainty.max_entries} entradas; hay entradas válidas omitidas.`;
    case "omission_details_truncated":
      return `Se conservan como máximo ${uncertainty.max_details} detalles de omisión; los conteos totales siguen siendo exactos.`;
    case "submillisecond_timestamp":
      return "La marca tenía resolución inferior al milisegundo y se truncó para calcular at_ms y correlacionar.";
    case "level_collapsed":
      return `El nivel original ${uncertainty.original_level} se normalizó a ${LOG_LEVEL_LABELS[uncertainty.normalized_level]} y perdió granularidad.`;
    case "unusual_timezone_offset":
      return `Desplazamiento horario explícito inusual: ${formatUtcOffset(uncertainty.offset_minutes)}.`;
    case "message_truncated":
      return `El mensaje anonimizado se recortó a ${uncertainty.max_chars} caracteres.`;
  }
}

const PREVIEW_ERROR_MESSAGES: Record<string, string> = {
  session_not_found:
    "La sesión abierta ya no está disponible. Vuelve a abrir el paquete local.",
  session_mismatch: "La operación de logs no corresponde a la sesión abierta.",
  session_changed:
    "La sesión original cambió desde que se abrió el paquete. Vuelve a abrirlo para continuar.",
  session_invalid:
    "La sesión abierta no permite obtener la ventana temporal y la evidencia para logs.",
  session_task_failed: "La operación de logs se interrumpió de forma inesperada.",
  selection_not_found:
    "La selección de fuentes ya no está disponible; vuelve a elegir los archivos.",
  preview_not_found:
    "La vista previa ya no está vigente. Genera una nueva antes de continuar.",
  invalid_entry_selection:
    "La selección contiene una entrada que no pertenece a la vista previa vigente.",
  duplicate_entry_selection: "La selección contiene entradas duplicadas.",
  empty_entry_selection: "Selecciona explícitamente al menos una entrada para guardar.",
  too_many_selected_entries: "La selección contiene más entradas que el máximo permitido.",
  no_sources: "No hay fuentes seleccionadas para generar la vista previa.",
  invalid_session_id: "El identificador de sesión no es válido para trace-logs.",
  invalid_session_window: "La ventana de la sesión no es válida para la vista previa.",
  invalid_limits: "Los límites solicitados para la vista previa no son válidos.",
  too_many_sources: "Se seleccionaron más fuentes que el máximo admitido (64).",
  too_many_evidence_events:
    "La sesión contiene más eventos de evidencia que el máximo admitido (10 000).",
  must_be_positive: "La ventana de proximidad debe ser mayor que 0 ms.",
  exceeds_hard_maximum: "La ventana de proximidad no puede superar 2000 ms.",
  saved_logs_invalid:
    "El archivo logs.json no tiene un formato válido para reabrir entradas.",
  saved_logs_session_mismatch:
    "El archivo logs.json pertenece a otra sesión o a una versión distinta de la sesión.",
  saved_logs_path_unsafe:
    "El archivo logs.json no es un archivo regular seguro dentro del paquete local.",
  saved_logs_too_large: "El archivo logs.json supera el límite de tamaño permitido.",
  saved_logs_write_failed:
    "No se pudo guardar logs.json de forma segura. El archivo anterior se conserva.",
  log_dialog_unavailable: "No se pudo abrir el selector nativo de archivos de log.",
  log_dialog_failed: "No se pudieron leer los archivos elegidos en el selector nativo.",
  bridge_unavailable:
    "Abre TRACE como aplicación de escritorio para revisar logs de aplicación.",
  invalid_logs_request: "La petición de logs no cumple el contrato permitido.",
  invalid_selection_response:
    "El selector devolvió una selección no válida o con campos no permitidos.",
  invalid_preview_response:
    "La vista previa recibida del motor nativo no cumple el contrato de logs.",
  invalid_saved_logs_response:
    "Las entradas guardadas recibidas del motor nativo no cumplen el contrato de logs.",
  logs_operation_failed: "No se pudo completar la operación de logs.",
};

/**
 * Traduce códigos estáticos del backend a copy en español sin mostrar mensajes
 * crudos que pudieran contener rutas o contenido de archivos.
 */
export function describeOperationError(error: unknown, fallback: string): string {
  if (typeof error === "object" && error !== null) {
    const code = (error as { code?: unknown }).code;
    if (typeof code === "string" && Object.prototype.hasOwnProperty.call(PREVIEW_ERROR_MESSAGES, code)) {
      return PREVIEW_ERROR_MESSAGES[code] ?? fallback;
    }
  }
  return fallback;
}
