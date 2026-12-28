/**
 * Interfaz pública de integración de la revisión de sesión TRACE v0.2.
 *
 * La siguiente fase debe:
 * 1. Cargar y validar `session.json` con `parseInteractionSessionV02`.
 * 2. Resolver capturas con `loadScreenshot(id)` solo para IDs presentes en el
 *    catálogo validado; el anfitrión controla el acceso al bundle y las URLs.
 * 3. Cargar la revisión persistida (si existe) y pasarla como `initialReview`.
 * 4. Persistir el borrador recibido en `onPersistReview`, fuera de `session.json`.
 */

import type { InteractionSessionV02 } from "./contract";
import type { SessionReviewDraft } from "./reviewDraft";

/** Recurso de imagen ya autorizado por el anfitrión para un ID del catálogo. */
export interface ReviewImageResource {
  /** URL utilizable en `<img src>`: object URL, data URL o URL local autorizada. */
  url: string;
  /** Texto alternativo opcional; si falta se usa el caption del catálogo. */
  alt?: string;
}

/**
 * Carga una captura por ID validado contra `session.screenshots`.
 * Devolver `null`/`undefined` indica que la captura no está disponible; un
 * rechazo o una URL vacía se muestran como error con opción de reintentar.
 */
export type ScreenshotImageLoader = (
  screenshotId: string,
) =>
  | ReviewImageResource
  | null
  | undefined
  | Promise<ReviewImageResource | null | undefined>;

/** Persiste el borrador completo de revisión; puede ser síncrono o asíncrono. */
export type PersistReviewHandler = (review: SessionReviewDraft) => void | Promise<void>;

export interface SessionReviewProps {
  /**
   * Sesión v0.2. Se recomienda obtenerla con `parseInteractionSessionV02`;
   * el componente vuelve a validarla defensivamente antes de montar la UI.
   */
  session: InteractionSessionV02;
  /** Revisión persistida previamente para esta sesión; si falta, borrador vacío. */
  initialReview?: SessionReviewDraft | null;
  /**
   * Resolver de imágenes por ID de captura validado. Si se omite, las capturas
   * muestran un marcador de «sin vista previa» y nunca se inventan imágenes.
   */
  loadScreenshot?: ScreenshotImageLoader;
  /** Callback obligatorio de persistencia; se invoca al pulsar «Guardar revisión». */
  onPersistReview: PersistReviewHandler;
  /** Título visible del componente. Por defecto: «Revisión de sesión». */
  heading?: string;
  /** Clase CSS adicional para el contenedor raíz. */
  className?: string;
  /** Índice inicial (0-based) del evento seleccionado; se acota a la línea temporal. */
  initialEventIndex?: number;
  /** Notifica cambios en el estado «hay cambios sin guardar» para la navegación del anfitrión. */
  onDirtyChange?: (isDirty: boolean) => void;
}
