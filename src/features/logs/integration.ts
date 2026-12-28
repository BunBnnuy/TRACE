/**
 * Interfaz pública de integración de la revisión de logs de aplicación.
 *
 * El componente no abre diálogos, no lee archivos y nunca recibe ni devuelve
 * rutas: el anfitrión abre el selector nativo, conserva las rutas en el
 * backend y entrega al componente únicamente una selección opaca y la
 * `LogPreview` ya anonimizada y acotada por `trace-logs`.
 */

import type {
  AppliedLogPolicy,
  LogLevel,
  LogPreview,
  LogPreviewEntry,
} from "./contract";

/** Selección opaca devuelta por el anfitrión tras el selector nativo. */
export interface LogSourceSelection {
  /** Identificador opaco de la selección en el backend; nunca una ruta. */
  selectionId: string;
  /** Número de archivos seleccionados (puede ser 0 si se canceló o vació). */
  count: number;
}

/** Petición de vista previa que el componente entrega al anfitrión. */
export interface LogPreviewQuery {
  sessionId: string;
  selectionId: string;
  minimumLevel: LogLevel;
  /** Solo presente si la proximidad está activa; entero 1..2000 ms. */
  proximityWindowMs?: number;
}

/** Selección explícita de entradas lista para adjuntar. */
export interface LogSelectedEntries {
  sessionId: string;
  /** Identificador opaco de la vista previa en caché del backend, si existe. */
  previewId: string | null;
  selectionId: string | null;
  minimumLevel: LogLevel;
  proximityWindowMs: number | null;
  /** IDs en el orden de la vista previa. */
  entryIds: string[];
  /** Entradas completas ya anonimizadas, en el orden de la vista previa. */
  entries: LogPreviewEntry[];
}

/** Resultado de una vista previa con su identificador opaco en caché. */
export interface PreviewApplicationLogsResult {
  previewId: string;
  preview: LogPreview;
}

/** Selección explícita reabierta o guardada en el archivo separado `logs.json`. */
export interface SavedApplicationLogs {
  savedVersion: "1";
  sessionId: string;
  policy: AppliedLogPolicy;
  entries: LogPreviewEntry[];
}

/**
 * Solicita al anfitrión que abra el selector nativo. No recibe rutas.
 * Puede devolver la selección opaca o `null`/`undefined` si se cancela o si el
 * anfitrión actualiza la prop controlada `sourceSelection`.
 */
export type RequestLogSourcesHandler = () =>
  | LogSourceSelection
  | null
  | void
  | Promise<LogSourceSelection | null | void>;

/**
 * Solicita al anfitrión una vista previa generada por `trace-logs`.
 * Puede devolver `LogPreview` o `null`/`undefined` si el anfitrión actualiza la
 * prop controlada `preview` tras completar la llamada al backend.
 */
export type RequestLogPreviewHandler = (
  query: LogPreviewQuery,
) => LogPreview | null | void | Promise<LogPreview | null | void>;

/** Notifica la selección explícita vigente (vacía al invalidarse). */
export type LogSelectionChangeHandler = (selection: LogSelectedEntries) => void;

/**
 * Acción explícita de adjuntar o guardar la selección vigente mediante callback.
 * Devolver `false` cancela la acción sin mostrar aviso de éxito.
 */
export type AttachLogEntriesHandler = (
  selection: LogSelectedEntries,
) => void | boolean | Promise<void | boolean>;

/** Acción explícita de descartar la selección de fuentes y sus derivados. */
export type DiscardLogSourcesHandler = () => void | boolean | Promise<void | boolean>;

/** Acción explícita de descartar la vista previa vigente en el backend. */
export type DiscardLogPreviewHandler = () => void | boolean | Promise<void | boolean>;

export interface LogPreviewReviewProps {
  /** Identificador de la sesión TRACE activa. */
  sessionId: string;
  /**
   * Vista previa controlada por el anfitrión. Si se omite (`undefined`), el
   * componente conserva la vista previa devuelta por `onRequestPreview`.
   */
  preview?: LogPreview | null;
  /** Identificador opaco de la vista previa en caché, incluido en la selección. */
  previewId?: string | null;
  /**
   * Selección de fuentes controlada por el anfitrión. Si se omite
   * (`undefined`), se usa la devuelta por `onRequestSources`.
   */
  sourceSelection?: LogSourceSelection | null;
  /** Callback para pedir el selector nativo; sin rutas en parámetros ni retorno. */
  onRequestSources?: RequestLogSourcesHandler;
  /** Callback para generar la vista previa con nivel y proximidad opcional. */
  onRequestPreview?: RequestLogPreviewHandler;
  /** Callback de cambios de selección explícita de entradas. */
  onSelectionChange?: LogSelectionChangeHandler;
  /** Callback de la acción «Adjuntar selección»; solo se muestra si existe. */
  onAttachEntries?: AttachLogEntriesHandler;
  /** Callback opcional para descartar la selección de fuentes vigente. */
  onDiscardSources?: DiscardLogSourcesHandler;
  /** Callback opcional para descartar la vista previa vigente en el backend. */
  onDiscardPreview?: DiscardLogPreviewHandler;
  /**
   * Confirmación opcional antes de invalidar una selección explícita por
   * cambiar filtros, fuentes, generar otra vista previa o descartar.
   */
  confirmDiscardSelection?: () => boolean;
  /** Texto del botón de acción explícita; por defecto «Adjuntar selección». */
  attachActionLabel?: string;
  /** Texto de confirmación tras completar la acción explícita. */
  attachSuccessMessage?: (entryCount: number) => string;
  /** Nivel mínimo inicial si no lo aporta una vista previa inicial. Por defecto `info`. */
  initialMinimumLevel?: LogLevel;
  /** Proximidad inicial en ms (1..2000) o `null` para modo exacto. */
  initialProximityWindowMs?: number | null;
  /** Título visible. Por defecto «Revisión de logs de aplicación». */
  heading?: string;
  /** Clase adicional para la raíz `.trace-logs-review`. */
  className?: string;
}
