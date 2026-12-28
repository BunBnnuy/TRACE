/**
 * Etiquetas y mensajes estáticos en español para el plan de reproducción.
 * Ningún texto del paquete se interpreta como instrucción ni como HTML.
 */

import {
  extractReproductionErrorCode,
  type ReproductionErrorCode,
  type StepStatus,
} from "./contract";

/** Copy estático en español por código de error seguro. */
export const REPRODUCTION_ERROR_MESSAGES: Record<ReproductionErrorCode, string> = {
  invalid_analysis_token:
    "El paquete exportado ya no está disponible o fue reemplazado por una exportación más reciente. Exporta el incidente de nuevo.",
  reproduction_session_mismatch:
    "El paquete exportado pertenece a otra sesión. Vuelve a abrir y exportar el incidente actual.",
  reproduction_selection_stale:
    "La selección actual ya no coincide con la del paquete exportado. Exporta el incidente de nuevo antes de consultar o guardar el plan.",
  reproduction_package_changed:
    "El paquete cambió durante la validación de integridad. Expórtalo de nuevo antes de continuar.",
  reproduction_task_failed:
    "La tarea nativa del plan de reproducción no pudo completarse. Inténtalo de nuevo.",
  reproduction_output_unexpected:
    "El plan se publicó con una forma inesperada y no se muestra como guardado. Revisa la carpeta de salida antes de repetir.",
  io_error:
    "No se pudo leer o escribir un archivo durante la operación del plan. Inténtalo de nuevo.",
  invalid_package_root: "El paquete de incidente no es una carpeta local válida.",
  unsafe_package_path:
    "El paquete contiene una ruta no permitida por la política de seguridad.",
  package_file_missing: "Falta un archivo del paquete de incidente.",
  package_file_not_regular:
    "El paquete contiene un elemento que no es un archivo o carpeta regular.",
  package_file_too_large: "Un archivo del paquete supera el tamaño máximo permitido.",
  package_too_large: "El paquete de incidente supera el tamaño máximo permitido.",
  too_many_package_entries: "El paquete de incidente contiene demasiadas entradas.",
  unlisted_package_file:
    "El paquete contiene un archivo o carpeta que no figura en el manifiesto.",
  invalid_manifest_json: "manifest.json no es un JSON válido.",
  unsupported_manifest_contract: "La versión o el esquema del manifiesto no están admitidos.",
  invalid_manifest: "El manifiesto del paquete no cumple el contrato.",
  manifest_size_mismatch: "El tamaño de un archivo no coincide con el manifiesto.",
  manifest_sha256_mismatch:
    "La integridad SHA-256 de un archivo no coincide con el manifiesto.",
  missing_required_package_file:
    "Falta un archivo obligatorio del paquete o su pareja de logs.",
  invalid_steps_json: "steps.json no es un JSON válido.",
  invalid_steps_contract: "steps.json no cumple el contrato de pasos.",
  invalid_filtered_logs_json: "filtered-logs.json no es un JSON válido.",
  invalid_filtered_logs_contract: "filtered-logs.json no cumple el contrato de logs.",
  invalid_png: "El paquete contiene un PNG no válido.",
  png_dimensions_mismatch: "Las dimensiones del PNG no coinciden con las declaradas.",
  png_decode_limit_exceeded: "Un PNG supera el límite de decodificación permitido.",
  manifest_missing: "Falta manifest.json al releer la integridad del paquete.",
  manifest_too_large: "manifest.json supera el tamaño máximo permitido.",
  manifest_changed: "manifest.json cambió durante la generación del plan.",
  steps_entry_missing: "steps.json no está listado en el manifiesto.",
  steps_missing: "Falta steps.json en el paquete.",
  steps_too_large: "steps.json supera el tamaño máximo permitido.",
  steps_size_mismatch: "El tamaño de steps.json no coincide con el manifiesto.",
  steps_sha256_mismatch: "El SHA-256 de steps.json no coincide con el manifiesto.",
  plan_json_too_large: "El JSON del plan supera el máximo de 2 MiB.",
  plan_markdown_too_large: "El Markdown del plan supera el máximo de 2 MiB.",
  serialization_error: "No se pudo preparar el contenido del plan de reproducción.",
  invalid_output_parent:
    "No se pudo usar la carpeta hermana del paquete como destino seguro del plan.",
  output_inside_package:
    "El plan no puede guardarse dentro del paquete de incidente original.",
  output_already_exists:
    "Ya existe un plan de reproducción junto al paquete. No se sobrescribe nada; elige una exportación nueva.",
  invalid_plan_schema: "El plan no declara el esquema o la versión esperados.",
  invalid_plan_session_id:
    "El identificador de sesión del plan no es seguro para nombrar la carpeta de salida.",
};

/** Traduce un error del host usando solo códigos estáticos; nunca muestra el texto crudo. */
export function describeReproductionError(error: unknown, fallback: string): string {
  const code = extractReproductionErrorCode(error);
  return code ? REPRODUCTION_ERROR_MESSAGES[code] : fallback;
}

export const STEP_STATUS_LABELS: Record<StepStatus, string> = {
  automatable: "Automatizable",
  ambiguous: "Ambiguo · requiere revisión",
  not_automatable: "No automatizable",
};

export const STEP_KIND_LABELS: Record<string, string> = {
  marker: "Marcador",
  screenshot: "Captura",
  click: "Clic",
  uia_observation: "Observación UIA",
};

export const STEP_REASON_LABELS: Record<string, string> = {
  marker_is_not_an_action: "El marcador no es una acción.",
  screenshot_is_reference_only: "La captura es solo evidencia de referencia.",
  uia_observation_is_metadata_only: "La observación UIA es metadatos del clic.",
  uia_preferred_locator_available: "Hay un localizador UIA preferente.",
  coordinates_fallback_contract_v0_2:
    "Contrato v0.2: se usa la alternativa por coordenadas relativas.",
  uia_control_unavailable: "La observación UIA está degradada y no identificó control.",
  uia_observation_missing: "El clic no tiene observación UIA enlazada.",
  uia_observation_reference_unresolved:
    "La referencia a la observación UIA no se pudo resolver.",
  uia_locator_without_name_or_automation_id:
    "El control UIA no tiene nombre ni AutomationId.",
  uia_locator_text_truncated: "El nombre o AutomationId UIA se recortó por límite.",
  uia_control_missing: "La observación UIA no incluye control.",
};

export const UNCERTAINTY_LABELS: Record<string, string> = {
  window_identity_not_recorded_in_steps_json:
    "La ventana objetivo no se registra en steps.json; exige selección manual.",
  plan_steps_truncated_incomplete:
    "El plan omite pasos por el límite de 256 y está marcado como incompleto.",
  after_capture_not_linked:
    "Un clic no tiene captura posterior atribuida; no se asocia imagen a ese clic.",
  uia_observation_degraded:
    "Una observación UIA está degradada y no identificó ningún control.",
  no_review_annotations:
    "No había anotaciones de revisión guardadas; faltan esperado y observado del tester.",
  missing_tester_expectation: "El resultado esperado del tester está vacío o no registrado.",
  missing_tester_observation: "El resultado observado del tester está vacío o no registrado.",
  no_selected_screenshots:
    "No se seleccionaron capturas PNG; el paquete no incluye imágenes.",
  screenshot_without_catalog_dimensions:
    "Una captura no declaraba dimensiones en el catálogo; se usaron las del PNG validado.",
  screenshot_without_catalog_sha256:
    "Una captura no declaraba SHA-256 en el catálogo; se usó el calculado al validar el PNG.",
  logs_not_reanalyzed_from_originals:
    "Los logs provienen de logs.json y no se releyeron los archivos originales.",
  log_correlation_not_causality:
    "La correlación de logs es temporal y no demuestra causalidad.",
  log_correlation_tie:
    "Hay candidatos de log empatados en distancia temporal; la atribución es ambigua.",
  log_correlation_truncated:
    "La lista de eventos correlacionados de una entrada de log está truncada.",
  log_message_truncated:
    "El mensaje de una entrada de log ya estaba truncado en la vista guardada.",
  log_anonymization_heuristic:
    "La anonimización de logs es heurística y no garantiza ocultar todo dato sensible.",
  integrity_not_authenticated:
    "El manifiesto detecta cambios accidentales, pero no autentica el origen ni firma el paquete.",
  declarative_steps_not_executed:
    "Los pasos son declarativos: no se ejecutaron ni declaran compatibilidad directa con JUMP.",
};

export const OMISSION_LABELS: Record<string, string> = {
  plan_steps_omitted: "Pasos omitidos por el límite del plan.",
  reference_images_omitted: "Imágenes de referencia omitidas por el límite.",
  target_sizes_omitted: "Tamaños de ventana observados omitidos por el límite.",
  source_uncertainties_omitted: "Incertidumbres de origen omitidas por el límite.",
  captured_text_truncated: "Textos capturados recortados por el límite.",
  wait_suggestions_bounded: "Esperas sugeridas acotadas por el presupuesto.",
};

export const WINDOW_SIZE_STATUS_LABELS: Record<string, string> = {
  consistent: "Tamaño de objetivo consistente",
  inconsistent: "Tamaños de objetivo distintos entre clics",
  no_click_targets: "Sin clics con dimensiones de objetivo",
};

export const FINAL_CHECK_STATUS_LABELS: Record<string, string> = {
  complete: "Esperado y observado disponibles",
  missing_expected: "Falta el resultado esperado",
  missing_observed: "Falta el resultado observado",
  missing_both: "Faltan esperado y observado",
};

export const BUTTON_LABELS: Record<string, string> = {
  left: "izquierdo",
  right: "derecho",
};

export function labelOrCode(
  labels: Record<string, string>,
  code: string,
  suffix = "",
): string {
  const label = labels[code];
  if (!label) return suffix ? `${code} (${suffix})` : code;
  return `${label} (${code})`;
}

export function formatExecutableFlag(value: boolean): string {
  return value ? "Sí" : "No";
}

export function formatByteSize(bytes: number): string {
  if (bytes < 1024) return `${bytes} B`;
  const kib = bytes / 1024;
  if (kib < 1024) return `${kib.toFixed(1).replace(".", ",")} KiB`;
  return `${(kib / 1024).toFixed(2).replace(".", ",")} MiB`;
}

export function formatDurationMs(ms: number): string {
  return `${ms} ms`;
}

export function shortenSha256(sha256: string): string {
  return `${sha256.slice(0, 12)}…${sha256.slice(-8)}`;
}
