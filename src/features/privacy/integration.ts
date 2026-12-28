/**
 * Interfaz pública de integración del editor de regiones sensibles TRACE.
 *
 * El componente no importa Tauri, no usa red, no lee archivos, no usa
 * almacenamiento del navegador y no modifica la captura original. El anfitrión
 * aporta:
 *
 * - `screenshot`: identificador, URL de imagen ya resuelta y dimensiones
 *   reales en píxeles.
 * - `suggestions`: opcionalmente, rectángulos de controles UIA en píxeles
 *   relativos a la imagen con origen arriba a la izquierda y límites
 *   semiabiertos `[x, x + width) × [y, y + height)`.
 * - `onConfirmRegions`: callback tipado que recibe las regiones confirmadas
 *   en píxeles. Cualquier cambio en las regiones invalida la confirmación.
 */

import type {
  PixelRegion,
  PrivacyRegionConfirmation,
  PrivacyScreenshot,
  PrivacySuggestedRegion,
} from "./contract";

/** Estado interno resumido que el editor notifica al anfitrión. */
export interface PrivacyEditorSnapshot {
  screenshotId: string;
  regions: PixelRegion[];
  confirmed: boolean;
}

/** Notifica cambios de regiones o de vigencia de la confirmación. */
export type PrivacyEditorStateHandler = (snapshot: PrivacyEditorSnapshot) => void;

/**
 * Entrega las regiones confirmadas en píxeles de la imagen. El anfitrión puede
 * usar `trace-privacy` en el backend para generar la copia ocultada sin
 * modificar el PNG original.
 */
export type ConfirmPrivacyRegionsHandler = (
  confirmation: PrivacyRegionConfirmation,
) => void;

export interface PrivacyRegionsEditorProps {
  /** Captura que se va a revisar; si cambia, se reinicia todo el estado. */
  screenshot: PrivacyScreenshot;
  /**
   * Rectángulos sugeridos de controles UIA en píxeles relativos a la imagen.
   * Se redondean hacia fuera y se recortan a la imagen al normalizarlos.
   */
  suggestions?: readonly PrivacySuggestedRegion[];
  /** Callback invocado solo tras la confirmación explícita del usuario. */
  onConfirmRegions: ConfirmPrivacyRegionsHandler;
  /** Regiones iniciales opcionales al remontar el editor para una captura. */
  initialRegions?: readonly PixelRegion[];
  /** Indica si las regiones iniciales ya tenían una confirmación vigente. */
  initiallyConfirmed?: boolean;
  /** Notificación opcional de cambios internos para invalidar estado del anfitrión. */
  onStateChange?: PrivacyEditorStateHandler;
  /** Título visible; por defecto «Regiones sensibles de la captura». */
  heading?: string;
  /** Clase CSS adicional para la raíz `.trace-privacy`. */
  className?: string;
}
