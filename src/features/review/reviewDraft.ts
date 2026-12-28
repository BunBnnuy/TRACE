/**
 * Borrador de revisión de una sesión v0.2.
 *
 * El contrato v0.2 (`InteractionSession`) rechaza campos desconocidos y no
 * tiene un campo `outcome`. Por eso esperado/observado y las marcas de bug
 * viven en este modelo aparte, que el anfitrión persiste mediante callback sin
 * modificar `session.json`.
 */

import type { InteractionSessionV02 } from "./contract";
import { CONTRACT_LONG_TEXT_MAX_CHARS } from "./contract";

/** Máximo de caracteres (puntos de código) para esperado y observado. */
export const REVIEW_TEXT_MAX_CHARS = CONTRACT_LONG_TEXT_MAX_CHARS;
/** Máximo de caracteres para la nota breve de una marca de bug. */
export const REVIEW_BUG_NOTE_MAX_CHARS = 280;

/** Marca de bug asociada a un evento concreto de la línea temporal. */
export interface ReviewBugMarker {
  /** Índice basado en cero dentro de `session.events`. */
  eventIndex: number;
  /** `at_ms` del evento cuando se creó la marca; ancla la marca a la sesión. */
  atMs: number;
  /** Nota breve opcional de una sola línea. */
  note: string;
}

/** Borrador completo de revisión, independiente del JSON v0.2 exportado. */
export interface SessionReviewDraft {
  /** Identificador de la sesión v0.2 a la que pertenece este borrador. */
  sessionId: string;
  /** Resultado esperado según el revisor. Puede estar vacío mientras se edita. */
  expected: string;
  /** Resultado observado según el revisor. Puede estar vacío mientras se edita. */
  observed: string;
  /** Marcas de bug ordenadas por `eventIndex`, sin eventos duplicados. */
  bugMarkers: ReviewBugMarker[];
}

const DISALLOWED_MULTILINE_CONTROLS = /[\u0000-\u0008\u000B\u000C\u000E-\u001F\u007F-\u009F]/g;
const ANY_CONTROL_RUN = /[\u0000-\u001F\u007F-\u009F]+/g;

function takeCodePoints(value: string, maxChars: number): string {
  if (maxChars <= 0) return "";
  let result = "";
  let count = 0;
  for (const char of value) {
    if (count >= maxChars) break;
    result += char;
    count += 1;
  }
  return result;
}

/** Cuenta caracteres Unicode como lo hace el contrato Rust (`chars()`). */
export function countReviewChars(value: string): number {
  return Array.from(value).length;
}

/**
 * Sanea una entrada de texto multilínea: elimina controles no permitidos por
 * el contrato (conserva `\n`, `\r` y `\t`) y recorta a `maxChars`.
 */
export function sanitizeReviewTextInput(
  value: string,
  maxChars: number = REVIEW_TEXT_MAX_CHARS,
): string {
  return takeCodePoints(value.replace(DISALLOWED_MULTILINE_CONTROLS, ""), maxChars);
}

/**
 * Sanea una nota de una línea: convierte controles y saltos en espacios y
 * recorta a `maxChars`. No recorta espacios extremos para no interferir al
 * teclear; la normalización de borradores persistentes sí aplica `trim()`.
 */
export function sanitizeReviewNoteInput(
  value: string,
  maxChars: number = REVIEW_BUG_NOTE_MAX_CHARS,
): string {
  return takeCodePoints(value.replace(ANY_CONTROL_RUN, " "), maxChars);
}

/** Crea un borrador vacío para la sesión indicada. */
export function createEmptyReviewDraft(sessionId: string): SessionReviewDraft {
  return { sessionId, expected: "", observed: "", bugMarkers: [] };
}

/** Copia profunda de un borrador válido. */
export function copyReviewDraft(review: SessionReviewDraft): SessionReviewDraft {
  return {
    sessionId: review.sessionId,
    expected: review.expected,
    observed: review.observed,
    bugMarkers: review.bugMarkers.map((marker) => ({
      eventIndex: marker.eventIndex,
      atMs: marker.atMs,
      note: marker.note,
    })),
  };
}

/**
 * Normaliza una revisión recibida del anfitrión contra la sesión actual.
 * - Si `sessionId` no coincide, devuelve un borrador vacío.
 * - Descarta marcas cuyo índice no existe o cuyo `atMs` ya no coincide.
 * - Elimina duplicados (gana la última marca) y ordena por `eventIndex`.
 * - Sanea controles y recorta textos a los máximos de la interfaz.
 */
export function normalizeReviewDraft(
  review: SessionReviewDraft | null | undefined,
  session: InteractionSessionV02,
): SessionReviewDraft {
  const empty = createEmptyReviewDraft(session.session_id);
  if (!review || typeof review !== "object") return empty;
  if (review.sessionId !== session.session_id) return empty;

  const expected =
    typeof review.expected === "string"
      ? sanitizeReviewTextInput(review.expected, REVIEW_TEXT_MAX_CHARS)
      : "";
  const observed =
    typeof review.observed === "string"
      ? sanitizeReviewTextInput(review.observed, REVIEW_TEXT_MAX_CHARS)
      : "";

  const markers = new Map<number, ReviewBugMarker>();
  if (Array.isArray(review.bugMarkers)) {
    for (const candidate of review.bugMarkers) {
      if (!candidate || typeof candidate !== "object") continue;
      const { eventIndex, atMs } = candidate;
      if (!Number.isInteger(eventIndex) || typeof atMs !== "number") continue;
      const event = session.events[eventIndex];
      if (!event || event.at_ms !== atMs) continue;
      const note =
        typeof candidate.note === "string"
          ? sanitizeReviewNoteInput(candidate.note, REVIEW_BUG_NOTE_MAX_CHARS).trim()
          : "";
      markers.set(eventIndex, { eventIndex, atMs, note });
    }
  }

  return {
    sessionId: session.session_id,
    expected,
    observed,
    bugMarkers: [...markers.values()].sort((a, b) => a.eventIndex - b.eventIndex),
  };
}

/** Firma canónica para comparar borradores (estado sucio y sincronización). */
export function reviewDraftSignature(review: SessionReviewDraft): string {
  return JSON.stringify({
    sessionId: review.sessionId,
    expected: review.expected,
    observed: review.observed,
    bugMarkers: [...review.bugMarkers]
      .sort((a, b) => a.eventIndex - b.eventIndex)
      .map((marker) => ({
        eventIndex: marker.eventIndex,
        atMs: marker.atMs,
        note: marker.note,
      })),
  });
}

/** Añade una marca de bug al evento si no estaba marcado; conserva su nota. */
export function markEventAsBug(
  review: SessionReviewDraft,
  eventIndex: number,
  atMs: number,
): SessionReviewDraft {
  if (review.bugMarkers.some((marker) => marker.eventIndex === eventIndex)) return review;
  return {
    ...review,
    bugMarkers: [...review.bugMarkers, { eventIndex, atMs, note: "" }].sort(
      (a, b) => a.eventIndex - b.eventIndex,
    ),
  };
}

/** Quita la marca de bug del evento indicado. */
export function unmarkEventAsBug(
  review: SessionReviewDraft,
  eventIndex: number,
): SessionReviewDraft {
  if (!review.bugMarkers.some((marker) => marker.eventIndex === eventIndex)) return review;
  return {
    ...review,
    bugMarkers: review.bugMarkers.filter((marker) => marker.eventIndex !== eventIndex),
  };
}

/** Actualiza la nota de una marca existente; ignora eventos sin marca. */
export function setBugMarkerNote(
  review: SessionReviewDraft,
  eventIndex: number,
  note: string,
): SessionReviewDraft {
  if (!review.bugMarkers.some((marker) => marker.eventIndex === eventIndex)) return review;
  const sanitized = sanitizeReviewNoteInput(note, REVIEW_BUG_NOTE_MAX_CHARS);
  return {
    ...review,
    bugMarkers: review.bugMarkers.map((marker) =>
      marker.eventIndex === eventIndex ? { ...marker, note: sanitized } : marker,
    ),
  };
}
