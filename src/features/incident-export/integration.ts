/**
 * Interfaz pública de integración de la exportación de incidentes TRACE.
 *
 * El componente no importa App, Tauri ni el backend: el anfitrión abre el
 * selector nativo de carpeta, conserva las rutas en el host y expone una
 * selección opaca (`destinationId`). Las miniaturas se piden solo por ID del
 * catálogo validado y la exportación se entrega mediante callback tipado.
 *
 * Conexión posterior recomendada:
 * 1. Pasar la sesión validada de la revisión (`validateInteractionSession`).
 * 2. Pasar la revisión guardada (`SessionReviewDraft | null`) y
 *    `hasPendingReviewChanges` sincronizado con el estado sucio de la review.
 * 3. Resolver miniaturas con `loadScreenshotThumbnail(id)` solo para IDs del
 *    catálogo.
 * 4. En `onChooseDestination`, abrir el selector nativo en el backend y
 *    devolver `{ destinationId, displayName }` sin rutas.
 * 5. En `onExportIncident`, invocar el comando del backend con la sesión y el
 *    destino opacos, `request.selected_screenshots` y la revisión normalizada;
 *    devolver el `IncidentExport` real o lanzar un error con `code`.
 */

import type { ReviewableSession } from "../review/contract";
import type { ScreenshotImageLoader } from "../review/integration";
import type { SessionReviewDraft } from "../review/reviewDraft";
import type {
  IncidentDestinationSelection,
  IncidentExportRequest,
  IncidentExportResult,
} from "./contract";

/** Cargador seguro de miniaturas: recibe exclusivamente un ID validado del catálogo. */
export type IncidentThumbnailLoader = ScreenshotImageLoader;

/**
 * Abre el selector nativo de carpeta en el anfitrión. Devuelve una selección
 * opaca o `null`/`undefined` si se cancela. Nunca recibe ni devuelve rutas.
 */
export type ChooseIncidentDestinationHandler = () =>
  | IncidentDestinationSelection
  | null
  | undefined
  | Promise<IncidentDestinationSelection | null | undefined>;

/** Petición tipada que el componente entrega al anfitrión al exportar. */
export interface IncidentExportSubmission {
  sessionId: string;
  /** Identificador opaco de la carpeta elegida con el selector nativo. */
  destinationId: string;
  /** Solicitud equivalente a `IncidentExportRequest` de `crates/trace-incident`. */
  request: IncidentExportRequest;
  /**
   * Revisión normalizada para la sesión, o `null` si no hay revisión guardada.
   * El anfitrión la traduce a `ReviewAnnotations` / `review.json` al llamar al
   * backend; nunca se envían rutas.
   */
  review: SessionReviewDraft | null;
}

/**
 * Exporta el incidente con el backend. Debe devolver la forma serializada de
 * `IncidentExport` o lanzar un error con `code` de `IncidentError`.
 */
export type ExportIncidentHandler = (
  submission: IncidentExportSubmission,
) => IncidentExportResult | Promise<IncidentExportResult>;

export interface IncidentExportProps {
  /** Sesión TRACE v0.2 o v0.3 validada de la revisión actual. */
  session: ReviewableSession;
  /**
   * Revisión guardada de la sesión. `null`/`undefined` indica que no hay
   * anotaciones persistidas y el paquete lo reflejará como incertidumbre.
   */
  review?: SessionReviewDraft | null;
  /**
   * `true` cuando hay notas o cambios de revisión sin guardar. Bloquea la
   * exportación para no generar un paquete con anotaciones desactualizadas.
   */
  hasPendingReviewChanges?: boolean;
  /**
   * Callback seguro de miniaturas por ID de captura validado. Si se omite,
   * las capturas muestran el marcador «Sin vista previa».
   */
  loadScreenshotThumbnail?: IncidentThumbnailLoader;
  /** Abre el selector nativo de destino (selección opaca). */
  onChooseDestination: ChooseIncidentDestinationHandler;
  /** Exporta el incidente mediante el contrato tipado de `trace-incident`. */
  onExportIncident: ExportIncidentHandler;
  /** Título visible; por defecto «Exportar incidente». */
  heading?: string;
  /** Clase CSS adicional para la raíz `.trace-incident-export`. */
  className?: string;
}
