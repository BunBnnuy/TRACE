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
