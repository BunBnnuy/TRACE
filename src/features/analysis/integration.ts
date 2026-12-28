/**
 * Interfaz pública de integración de la vista previa de análisis TRACE.
 *
 * El componente no importa Tauri, no lee archivos, no abre diálogos, no usa
 * red y no ejecuta modelos. El anfitrión aporta catálogos ya validados por el
 * backend, proveedores declarados y dos callbacks tipados:
 *
 * - `onPreparePreview`: traduce la petición al backend Rust, llama a
 *   `IncidentPackage::prepare_model_input` / `ModelInputPreview::context_json`
 *   y devuelve `{ context, context_json, selected_images }` (metadatos de
 *   imagen sin bytes). Puede cancelarse mediante `options.signal`.
 * - `onRunAnalysis`: recibe la confirmación explícita del usuario
 *   (`sessionId`, `providerId`, `request`, `contextJson` exacto) y devuelve la
 *   respuesta del modelo (objeto `ModelResponse` o su texto JSON). Puede
 *   cancelarse mediante `options.signal`.
 *
 * El componente vuelve a validar la vista previa contra la petición y valida
 * la respuesta contra `context.evidence_index` antes de mostrar resultados o
 * habilitar la navegación de citas. No se envía nada hasta que el usuario
 * confirma; cualquier cambio de datos invalida la confirmación.
 */

import type {
  AnalysisPreviewData,
  AnalysisProvider,
  AnalysisRequest,
  AnalysisResponseInput,
  AnalysisEvidenceKind,
  AnalysisEvidenceTrust,
  LogEntryCandidate,
  ScreenshotCandidate,
} from "./contract";

/** Opciones de trabajo cancelable entregadas a los callbacks del anfitrión. */
export interface AnalysisWorkOptions {
  /** Se aborta al cancelar, al cambiar datos o al desmontar el componente. */
  signal: AbortSignal;
}

/**
 * Prepara la vista previa con `trace-analysis` a partir de la selección
 * explícita. Debe devolver la forma validada de `AnalysisPreviewData`.
 */
export type PrepareAnalysisPreviewHandler = (
  request: AnalysisRequest,
  options: AnalysisWorkOptions,
) => AnalysisPreviewData | Promise<AnalysisPreviewData>;

/**
 * Solicita el análisis al proveedor elegido. Debe devolver `ModelResponse` o
 * su texto JSON; el componente valida esquema, límites y citas antes de
 * mostrar los resultados.
 */
export type RunAnalysisHandler = (
  submission: AnalysisSubmission,
  options: AnalysisWorkOptions,
) => AnalysisResponseInput | Promise<AnalysisResponseInput>;

/** Datos exactos que el usuario confirmó y que el anfitrión puede enviar. */
export interface AnalysisSubmission {
  sessionId: string;
  providerId: string;
  /** Petición explícita en orden de catálogo que originó la vista previa. */
  request: AnalysisRequest;
  /** Texto exacto de `ModelInputPreview::context_json()` mostrado y confirmado. */
  contextJson: string;
  /** Modelo opcional; el backend lo valida con trace-runner. */
  model?: string;
  /** Esfuerzo opcional; el backend lo valida con trace-runner. */
  effort?: string;
}

/** Navegación de una cita validada hacia la evidencia del contexto. */
export interface AnalysisEvidenceNavigation {
  evidence_id: string;
  kind: AnalysisEvidenceKind;
  source_ref: string;
  trust: AnalysisEvidenceTrust;
  findingIndex: number;
  citationIndex: number;
}

/** Notificación opcional cuando el usuario navega a una cita validada. */
export type NavigateAnalysisEvidenceHandler = (navigation: AnalysisEvidenceNavigation) => void;

export interface AnalysisPreviewProps {
  /** Identificador de la sesión TRACE actual, validado por el anfitrión. */
  sessionId: string;
  /** Catálogo de capturas exportadas; ninguna se selecciona por defecto. */
  screenshots: readonly ScreenshotCandidate[];
  /** Catálogo de entradas de log filtradas; ninguna se selecciona por defecto. */
  logEntries: readonly LogEntryCandidate[];
  /** Proveedores que el anfitrión permite elegir; puede estar vacío. */
  providers: readonly AnalysisProvider[];
  /**
   * Prepara la vista previa con `trace-analysis`. Se invoca solo tras pulsar
   * «Preparar vista previa» y puede cancelarse con `options.signal`.
   */
  onPreparePreview: PrepareAnalysisPreviewHandler;
  /**
   * Ejecuta el análisis confirmado con el proveedor elegido. Se invoca solo
   * tras confirmar el texto exacto y puede cancelarse con `options.signal`.
   */
  onRunAnalysis: RunAnalysisHandler;
  /** Notificación opcional al navegar una cita validada. */
  onNavigateEvidence?: NavigateAnalysisEvidenceHandler;
  /** Título visible; por defecto «Vista previa del análisis». */
  heading?: string;
  /** Clase CSS adicional para la raíz `.trace-analysis`. */
  className?: string;
}
