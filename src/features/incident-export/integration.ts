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
 * 5. Pasar en `savedLogs` únicamente las entradas guardadas y ya saneadas que
 *    devuelve el backend desde `logs.json` para la sesión abierta; el
 *    componente no selecciona ninguna por defecto y ofrece selección por ID.
 * 6. En `onExportIncident`, invocar el comando del backend con la sesión y el
 *    destino opacos, `request.selected_screenshots`,
 *    `request.selected_log_entries` y la revisión normalizada; devolver el
 *    `IncidentExport` real o lanzar un error con `code`.
 */

import type { ReviewableSession } from "../review/contract";
import type { ScreenshotImageLoader } from "../review/integration";
import type { SessionReviewDraft } from "../review/reviewDraft";
import type { SavedApplicationLogs } from "../logs/integration";
import type {
  IncidentDestinationSelection,
  IncidentExportRequest,
  IncidentExportResult,
} from "./contract";

/** Cargador seguro de miniaturas: recibe exclusivamente un ID validado del catálogo. */
export type IncidentThumbnailLoader = ScreenshotImageLoader;

/** Captura completa autorizada para el editor de regiones sensibles. */
export interface IncidentPrivacyScreenshot {
  url: string;
  width: number;
  height: number;
}

/**
 * Cargador del PNG completo para el editor de privacidad. Recibe solo un ID
 * validado del catálogo y devuelve URL y dimensiones reales verificadas.
 */
export type IncidentPrivacyScreenshotLoader = (
  screenshotId: string,
) =>
  | IncidentPrivacyScreenshot
  | null
  | undefined
  | Promise<IncidentPrivacyScreenshot | null | undefined>;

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
   * `true` cuando hay notas o cambios de revisión o de logs sin guardar.
   * Bloquea la exportación para no generar un paquete con datos desactualizados.
   */
  hasPendingReviewChanges?: boolean;
  /**
   * Entradas guardadas en `logs.json` ya saneadas por el backend para la
   * sesión actual. `null`/`undefined` o una lista vacía indica que no hay
   * entradas guardadas y la exportación sin logs sigue disponible.
   */
  savedLogs?: SavedApplicationLogs | null;
  /**
   * Callback seguro de miniaturas por ID de captura validado. Si se omite,
   * las capturas muestran el marcador «Sin vista previa».
   */
  loadScreenshotThumbnail?: IncidentThumbnailLoader;
  /**
   * Cargador del PNG completo y dimensiones reales para el editor de regiones
   * sensibles. Si se omite se reutiliza `loadScreenshotThumbnail` con las
   * dimensiones declaradas en el catálogo.
   */
  loadPrivacyScreenshot?: IncidentPrivacyScreenshotLoader;
  /** Abre el selector nativo de destino (selección opaca). */
  onChooseDestination: ChooseIncidentDestinationHandler;
  /** Exporta el incidente mediante el contrato tipado de `trace-incident`. */
  onExportIncident: ExportIncidentHandler;
  /**
   * Notificación opcional tras validar una exportación exitosa. El anfitrión
   * puede usar `package_token` para habilitar el análisis del paquete.
   */
  onExported?: (result: IncidentExportResult) => void;
  /** Título visible; por defecto «Exportar incidente». */
  heading?: string;
  /** Clase CSS adicional para la raíz `.trace-incident-export`. */
  className?: string;
}
