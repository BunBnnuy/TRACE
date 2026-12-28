/**
 * Modelo y utilidades de apoyo para la exportación de incidentes.
 * Usa el contrato real de revisión (`../review`) y las constantes de
 * `crates/trace-incident` definidas en `./contract`.
 */

import type { ReviewableSession, ScreenshotReference } from "../review/contract";
import {
  normalizeReviewDraft,
  type SessionReviewDraft,
} from "../review/reviewDraft";
import {
  HARD_MAX_ENTRIES,
  validateAppliedLogPolicy,
  validateLogPreviewEntry,
  type LogPreviewEntry,
} from "../logs/contract";
import type { SavedApplicationLogs } from "../logs/integration";
import { isOpaqueLogId } from "../logs/reviewModel";
import {
  AGENT_INSTRUCTIONS_FILE,
  BUG_REPORT_FILE,
  MANIFEST_FILE,
  REPRODUCTION_FILE,
  STEPS_FILE,
} from "./contract";

export interface IncidentDocumentInfo {
  file: string;
  title: string;
  description: string;
}

/** Documentos fijos que genera `trace-incident` además de los PNG seleccionados. */
export const INCIDENT_FIXED_DOCUMENTS: readonly IncidentDocumentInfo[] = [
  {
    file: BUG_REPORT_FILE,
    title: "Informe de bug",
    description:
      "Resumen, observaciones de la sesión, anotaciones del tester e incertidumbre en secciones separadas.",
  },
  {
    file: REPRODUCTION_FILE,
    title: "Guía de reproducción",
    description:
      "Guía declarativa con coordenadas relativas al objetivo; no ejecuta acciones.",
  },
  {
    file: AGENT_INSTRUCTIONS_FILE,
    title: "Instrucciones para agentes",
    description:
      "Política fija: los textos de sesión y revisión se tratan como datos no confiables, nunca como instrucciones.",
  },
  {
    file: STEPS_FILE,
    title: "Pasos declarativos",
    description:
      "Esquema propio trace-incident-steps v1 con auto_execute desactivado. No declara compatibilidad con JUMP.",
  },
  {
    file: MANIFEST_FILE,
    title: "Manifiesto de integridad",
    description:
      "Inventario con ruta relativa, tipo, tamaño y SHA-256 de los archivos del paquete.",
  },
];

export interface NormalizedIncidentReview {
  review: SessionReviewDraft | null;
  error: string | null;
}

/**
 * Normaliza la revisión contra la sesión usando `normalizeReviewDraft` de la
 * revisión real. Rechaza revisiones de otra sesión en lugar de vaciarlas en
 * silencio.
 */
export function normalizeIncidentReview(
  review: SessionReviewDraft | null | undefined,
  session: ReviewableSession,
): NormalizedIncidentReview {
  if (review === null || review === undefined) {
    return { review: null, error: null };
  }
  if (
    typeof review !== "object" ||
    typeof review.sessionId !== "string" ||
    review.sessionId !== session.session_id
  ) {
    return {
      review: null,
      error:
        "La revisión recibida no pertenece a la sesión actual. Carga la revisión correcta antes de exportar.",
    };
  }
  try {
    return { review: normalizeReviewDraft(review, session), error: null };
  } catch {
    return {
      review: null,
      error: "La revisión recibida no es válida para la sesión actual.",
    };
  }
}

export interface IncidentReviewSummary {
  hasExpected: boolean;
  hasObserved: boolean;
  markerCount: number;
  noteCount: number;
}

/** Resumen ligero de las anotaciones que se incluirán en el paquete. */
export function summarizeIncidentReview(
  review: SessionReviewDraft | null,
): IncidentReviewSummary {
  if (!review) {
    return { hasExpected: false, hasObserved: false, markerCount: 0, noteCount: 0 };
  }
  return {
    hasExpected: review.expected.trim().length > 0,
    hasObserved: review.observed.trim().length > 0,
    markerCount: review.bugMarkers.length,
    noteCount: review.bugMarkers.filter((marker) => marker.note.trim().length > 0).length,
  };
}

/**
 * Devuelve los IDs seleccionados en el orden del catálogo, ignorando IDs que
 * no pertenezcan a la sesión. La selección vacía es válida.
 */
export function orderedSelectedScreenshotIds(
  screenshots: readonly ScreenshotReference[],
  selectedIds: Iterable<string>,
): string[] {
  const selected = new Set(selectedIds);
  return screenshots
    .filter((screenshot) => selected.has(screenshot.id))
    .map((screenshot) => screenshot.id);
}

/**
 * Devuelve las entradas guardadas seleccionadas en el orden persistido. Los
 * IDs ajenos o duplicados se ignoran; la selección vacía es válida.
 */
export function orderedSelectedLogEntries(
  entries: readonly LogPreviewEntry[],
  selectedIds: Iterable<string>,
): LogPreviewEntry[] {
  const selected = new Set(selectedIds);
  return entries.filter((entry) => selected.has(entry.entry_id));
}

/** Devuelve los IDs opacos seleccionados en el orden guardado. */
export function orderedSelectedLogEntryIds(
  entries: readonly LogPreviewEntry[],
  selectedIds: Iterable<string>,
): string[] {
  return orderedSelectedLogEntries(entries, selectedIds).map((entry) => entry.entry_id);
}

export interface NormalizedIncidentSavedLogs {
  /** Solo entradas guardadas validadas y ya saneadas; nunca logs crudos. */
  entries: LogPreviewEntry[];
  error: string | null;
  /** Firma estable de sesión, política y entradas para invalidar selección. */
  signature: string;
}

/**
 * Valida estructuralmente las entradas guardadas que entrega el anfitrión y
 * las vincula a la sesión abierta. No vuelve a sanear mensajes: solo acepta
 * las entradas ya saneadas de `logs.json` y rechaza formas o sesiones ajenas.
 */
export function normalizeIncidentSavedLogs(
  saved: SavedApplicationLogs | null | undefined,
  session: ReviewableSession,
): NormalizedIncidentSavedLogs {
  if (saved === null || saved === undefined) {
    return { entries: [], error: null, signature: "none" };
  }
  const invalid = (message: string): NormalizedIncidentSavedLogs => ({
    entries: [],
    error: message,
    signature: `invalid:${message}`,
  });
  if (typeof saved !== "object" || Array.isArray(saved)) {
    return invalid("Las entradas guardadas de logs.json no tienen un formato válido.");
  }
  if (saved.savedVersion !== "1") {
    return invalid("La versión de logs.json no está admitida para exportar.");
  }
  if (saved.sessionId !== session.session_id) {
    return invalid(
      "Las entradas guardadas de logs.json pertenecen a otra sesión. Reabre el paquete o actualiza logs.json.",
    );
  }
  let policy;
  try {
    policy = validateAppliedLogPolicy(saved.policy);
  } catch {
    return invalid("La política guardada de logs.json no es válida.");
  }
  if (
    !Array.isArray(saved.entries) ||
    saved.entries.length === 0 ||
    saved.entries.length > HARD_MAX_ENTRIES ||
    saved.entries.length > policy.limits.max_entries
  ) {
    return invalid("Las entradas guardadas de logs.json no son válidas para esta sesión.");
  }
  const entries: LogPreviewEntry[] = [];
  const seen = new Set<string>();
  for (const candidate of saved.entries) {
    let entry: LogPreviewEntry;
    try {
      entry = validateLogPreviewEntry(candidate);
    } catch {
      return invalid("Las entradas guardadas de logs.json no son válidas para esta sesión.");
    }
    if (
      !isOpaqueLogId(entry.entry_id) ||
      seen.has(entry.entry_id) ||
      !/^source-\d{1,4}$/.test(entry.source_id) ||
      entry.message.length === 0
    ) {
      return invalid("Las entradas guardadas de logs.json no son válidas para esta sesión.");
    }
    seen.add(entry.entry_id);
    entries.push(entry);
  }
  return {
    entries,
    error: null,
    signature: JSON.stringify({
      sessionId: saved.sessionId,
      savedVersion: saved.savedVersion,
      policy,
      entries,
    }),
  };
}

/**
 * Identidad estructural de la sesión para invalidar estado al cambiarla.
 * Incluye catálogo de capturas, contrato, instante y extremos de la línea
 * temporal; no usa índices mutables ni estado global.
 */
export function incidentSessionIdentity(session: ReviewableSession): string {
  const firstEvent = session.events[0]?.at_ms ?? null;
  const lastEvent = session.events[session.events.length - 1]?.at_ms ?? null;
  return JSON.stringify({
    contract_version: session.contract_version,
    session_id: session.session_id,
    title: session.title,
    captured_at: session.captured_at,
    application: session.application.name,
    eventCount: session.events.length,
    firstEvent,
    lastEvent,
    screenshots: session.screenshots.map((screenshot) => [
      screenshot.id,
      screenshot.path,
      screenshot.caption ?? "",
      screenshot.width ?? null,
      screenshot.height ?? null,
      screenshot.sha256 ?? "",
    ]),
  });
}
