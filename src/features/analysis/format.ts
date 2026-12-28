import {
  AnalysisContractError,
  extractAnalysisErrorCode,
  type AnalysisAfterCaptureStatus,
  type AnalysisErrorCode,
  type AnalysisEvidenceKind,
  type AnalysisEvidenceTrust,
  type AnalysisFindingKind,
  type AnalysisLogLevel,
  type AnalysisMarkerKind,
  type AnalysisOmissionCode,
  type AnalysisUiaCaptureStatus,
  type AnalysisUiaNameOmission,
} from "./contract";

/** Copy estático en español por código de `AnalysisError`; nunca usa el mensaje crudo. */
export const ANALYSIS_ERROR_MESSAGES: Record<AnalysisErrorCode, string> = {
  io_error: "No se pudo leer o escribir un archivo durante la preparación del análisis. Inténtalo de nuevo.",
  invalid_package_root: "El paquete de incidente no es una carpeta local válida.",
  unsafe_package_path: "El paquete contiene una ruta no permitida por la política de seguridad.",
  package_file_missing: "Falta un archivo del paquete de incidente.",
  package_file_not_regular: "El paquete contiene un elemento que no es un archivo o carpeta regular.",
  package_file_too_large: "Un archivo del paquete supera el tamaño máximo permitido.",
  package_too_large: "El paquete de incidente supera el tamaño máximo permitido.",
  too_many_package_entries: "El paquete de incidente contiene demasiadas entradas.",
  unlisted_package_file: "El paquete contiene un archivo o carpeta que no figura en el manifiesto.",
  invalid_manifest_json: "manifest.json no es un JSON válido.",
  unsupported_manifest_contract: "La versión o el esquema del manifiesto no están admitidos.",
  invalid_manifest: "El manifiesto del paquete no cumple el contrato.",
  manifest_size_mismatch: "El tamaño de un archivo no coincide con el manifiesto.",
  manifest_sha256_mismatch: "La integridad SHA-256 de un archivo no coincide con el manifiesto.",
  missing_required_package_file: "Falta un archivo obligatorio del paquete o su pareja de logs.",
  invalid_steps_json: "steps.json no es un JSON válido.",
  invalid_steps_contract: "steps.json no cumple el contrato de pasos.",
  invalid_filtered_logs_json: "filtered-logs.json no es un JSON válido.",
  invalid_filtered_logs_contract: "filtered-logs.json no cumple el contrato de logs.",
  invalid_png: "El paquete contiene un PNG no válido.",
  png_dimensions_mismatch: "Las dimensiones del PNG no coinciden con las declaradas.",
  png_decode_limit_exceeded: "Un PNG supera el límite de decodificación permitido.",
  too_many_selected_images: "Se seleccionaron más de 16 imágenes; quita alguna antes de continuar.",
  duplicate_selected_image: "La selección contiene una imagen duplicada.",
  invalid_selected_image: "La selección contiene un identificador de imagen no válido.",
  unknown_selected_image: "La selección incluye una imagen que no existe en el catálogo.",
  too_many_selected_logs: "Se seleccionaron más de 32 entradas de log; quita alguna antes de continuar.",
  duplicate_selected_log: "La selección contiene una entrada de log duplicada.",
  invalid_selected_log: "La selección contiene un identificador de log no válido.",
  unknown_selected_log: "La selección incluye una entrada de log que no existe en el catálogo.",
  selected_image_bytes_exceeded: "Las imágenes seleccionadas superan el máximo agregado de 64 MiB.",
  context_limit_exceeded: "El contexto generado supera el límite de 1 MiB y no se puede compartir.",
  invalid_response_json: "La respuesta del análisis no es un JSON válido o tiene una forma incorrecta.",
  invalid_response: "La respuesta del análisis no cumple el esquema o los límites esperados.",
  unknown_evidence_id: "La respuesta del análisis cita evidencia que no existe en la vista previa.",
  serialization_error: "No se pudo serializar el contexto del análisis.",
};

export function describeAnalysisError(error: unknown, fallback: string): string {
  const code = extractAnalysisErrorCode(error);
  if (code) return ANALYSIS_ERROR_MESSAGES[code];
  return fallback;
}

export function describeAnalysisContractError(error: AnalysisContractError): string {
  return error.path ? `${error.path}: ${error.reason}` : error.reason;
}

export const OMISSION_LABELS: Record<AnalysisOmissionCode, string> = {
  images_not_selected_for_model: "Imágenes no seleccionadas",
  logs_not_selected_for_model: "Entradas de log no seleccionadas",
  filtered_logs_absent: "Logs filtrados ausentes en el paquete",
  timeline_events_omitted: "Eventos de línea temporal omitidos",
  log_correlations_omitted: "Correlaciones de log omitidas",
  untrusted_text_truncated: "Textos no confiables recortados",
};

export const EVIDENCE_KIND_LABELS: Record<AnalysisEvidenceKind, string> = {
  timeline_event: "Evento de línea temporal",
  image: "Imagen",
  log_entry: "Entrada de log",
  tester_annotation: "Anotación del tester",
};

export const EVIDENCE_TRUST_LABELS: Record<AnalysisEvidenceTrust, string> = {
  structured_observation: "Observación estructurada",
  untrusted_data: "Dato no confiable",
};

export const FINDING_KIND_LABELS: Record<AnalysisFindingKind, string> = {
  observation: "Observación",
  tester_report: "Informe del tester",
  hypothesis: "Hipótesis",
};

export const FINDING_KIND_HELP: Record<AnalysisFindingKind, string> = {
  observation: "Respaldada por evidencia estructurada del contexto.",
  tester_report: "Atribuida al tester o a un texto no confiable del paquete.",
  hypothesis: "Inferencia o hipótesis no verificada.",
};

export const LOG_LEVEL_LABELS: Record<AnalysisLogLevel, string> = {
  debug: "Depuración",
  info: "Información",
  warning: "Advertencia",
  error: "Error",
};

export const MARKER_KIND_LABELS: Record<AnalysisMarkerKind, string> = {
  start: "Inicio",
  step: "Paso",
  checkpoint: "Punto de control",
  anomaly: "Anomalía",
  end: "Fin",
};

export const AFTER_CAPTURE_LABELS: Record<AnalysisAfterCaptureStatus, string> = {
  linked: "Captura vinculada",
  ambiguous_overlap: "Solapamiento ambiguo",
  paused: "Captura en pausa",
  window_changed: "Ventana cambiada",
  capture_failed: "Captura fallida",
  stopped: "Captura detenida",
  target_closed: "Objetivo cerrado",
  limit_reached: "Límite alcanzado",
};

export const UIA_CAPTURE_STATUS_LABELS: Record<AnalysisUiaCaptureStatus, string> = {
  captured: "Control capturado",
  timeout: "Tiempo de espera agotado",
  unsupported: "No compatible",
  target_changed: "Objetivo cambiado",
  provider_error: "Error del proveedor UIA",
  queue_full: "Cola UIA llena",
  stopped: "Observación detenida",
};

export const UIA_NAME_OMISSION_LABELS: Record<AnalysisUiaNameOmission, string> = {
  password_field: "Campo de contraseña omitido",
  editable_field: "Campo editable omitido",
  sensitive_text: "Texto sensible omitido",
  content_text: "Texto de contenido omitido",
  non_label_control: "Control sin etiqueta semántica",
};

export const CORRELATED_EVENT_LABELS: Record<string, string> = {
  marker: "Marcador",
  action: "Acción",
  screenshot: "Captura",
  uia: "Observación UIA",
};

export const MATCH_KIND_LABELS: Record<string, string> = {
  exact: "Coincidencia exacta",
  proximity: "Proximidad temporal",
};

export function formatInteger(value: number): string {
  return String(value).replace(/\B(?=(\d{3})+(?!\d))/g, ".");
}

export function formatMs(value: number): string {
  return `${formatInteger(value)} ms`;
}

export function formatBytes(value: number): string {
  if (value < 1024) return `${formatInteger(value)} B`;
  if (value < 1024 * 1024) {
    const kib = value / 1024;
    return `${kib >= 10 ? Math.round(kib) : kib.toFixed(1)} KiB`;
  }
  const mib = value / (1024 * 1024);
  return `${mib >= 10 ? Math.round(mib) : mib.toFixed(1)} MiB`;
}

export function formatUtcOffset(minutes: number): string {
  const sign = minutes < 0 ? "-" : "+";
  const absolute = Math.abs(minutes);
  const hours = String(Math.floor(absolute / 60)).padStart(2, "0");
  const mins = String(absolute % 60).padStart(2, "0");
  return `${sign}${hours}:${mins}`;
}

export function formatSignedDelta(deltaMs: number): string {
  if (deltaMs > 0) return `+${formatMs(deltaMs)}`;
  if (deltaMs < 0) return `−${formatMs(Math.abs(deltaMs))}`;
  return "0 ms";
}

export function formatDimensions(width: number, height: number): string {
  return `${formatInteger(width)} × ${formatInteger(height)} px`;
}
