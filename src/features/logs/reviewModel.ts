import {
  HARD_MAX_PROXIMITY_WINDOW_MS,
  MIN_PROXIMITY_WINDOW_MS,
  type LogLevel,
  type LogPreview,
  type LogPreviewEntry,
} from "./contract";
import { formatSignedDelta } from "./format";
import type {
  LogPreviewQuery,
  LogSelectedEntries,
  LogSourceSelection,
} from "./integration";

export type ProximityParseResult =
  | { ok: true; value: number }
  | { ok: false; reason: string };

/** Valida la ventana de proximidad opcional como entero entre 1 y 2000 ms. */
export function parseProximityWindowMs(input: string | number): ProximityParseResult {
  if (typeof input === "number") {
    if (!Number.isInteger(input)) {
      return { ok: false, reason: "La ventana de proximidad debe ser un número entero en milisegundos." };
    }
    if (input < MIN_PROXIMITY_WINDOW_MS) {
      return { ok: false, reason: "La ventana de proximidad debe ser mayor que 0 ms." };
    }
    if (input > HARD_MAX_PROXIMITY_WINDOW_MS) {
      return { ok: false, reason: "La ventana de proximidad no puede superar 2000 ms." };
    }
    return { ok: true, value: input };
  }
  const trimmed = input.trim();
  if (!/^\d+$/.test(trimmed)) {
    return {
      ok: false,
      reason: "Introduce un número entero de milisegundos entre 1 y 2000.",
    };
  }
  const value = Number(trimmed);
  if (!Number.isSafeInteger(value) || value < MIN_PROXIMITY_WINDOW_MS) {
    return { ok: false, reason: "La ventana de proximidad debe ser mayor que 0 ms." };
  }
  if (value > HARD_MAX_PROXIMITY_WINDOW_MS) {
    return { ok: false, reason: "La ventana de proximidad no puede superar 2000 ms." };
  }
  return { ok: true, value };
}

export function isPlainRecord(value: unknown): value is Record<string, unknown> {
  return typeof value === "object" && value !== null && !Array.isArray(value);
}

const OPAQUE_ID_RE = /^[A-Za-z0-9][A-Za-z0-9._-]{0,127}$/;
const SOURCE_SELECTION_KEYS = new Set(["selectionId", "selection_id", "count"]);

/** Identificador opaco corto: sin separadores de ruta, `..` ni caracteres peligrosos. */
export function isOpaqueLogId(value: unknown): value is string {
  return (
    typeof value === "string" &&
    OPAQUE_ID_RE.test(value) &&
    !value.includes("..")
  );
}

/**
 * Normaliza la selección devuelta por el anfitrión y rechaza campos
 * desconocidos (incluidas rutas) o identificadores con forma de ruta.
 */
export function validateLogSourceSelection(value: unknown): LogSourceSelection | null {
  if (!isPlainRecord(value)) return null;
  for (const key of Object.keys(value)) {
    if (!SOURCE_SELECTION_KEYS.has(key)) return null;
  }
  const camel = value.selectionId;
  const snake = value.selection_id;
  if (camel !== undefined && snake !== undefined && camel !== snake) return null;
  const rawId = camel !== undefined ? camel : snake;
  if (!isOpaqueLogId(rawId)) return null;
  const count = value.count;
  if (
    typeof count !== "number" ||
    !Number.isInteger(count) ||
    !Number.isSafeInteger(count) ||
    count < 0
  ) {
    return null;
  }
  return { selectionId: rawId, count };
}

export function createLogPreviewQuery(
  sessionId: string,
  selectionId: string,
  minimumLevel: LogLevel,
  proximityWindowMs: number | null,
): LogPreviewQuery {
  const query: LogPreviewQuery = { sessionId, selectionId, minimumLevel };
  if (proximityWindowMs !== null) {
    query.proximityWindowMs = proximityWindowMs;
  }
  return query;
}

export function previewMatchesRequest(
  preview: LogPreview,
  sessionId: string,
  minimumLevel: LogLevel,
  proximityWindowMs: number | null,
): boolean {
  return (
    preview.session_id === sessionId &&
    preview.policy.filters.minimum_level === minimumLevel &&
    (preview.policy.proximity_window_ms ?? null) === proximityWindowMs
  );
}

function hashText(value: string): string {
  let hash = 0x811c9dc5;
  for (let index = 0; index < value.length; index += 1) {
    hash ^= value.charCodeAt(index);
    hash = Math.imul(hash, 0x01000193);
  }
  return (hash >>> 0).toString(36);
}

/** Firma estable y acotada para detectar cambios de la vista previa. */
export function logPreviewSignature(preview: LogPreview): string {
  const limits = preview.policy.limits;
  const summary = preview.summary;
  const entries = preview.entries
    .map((entry) => {
      const evidence = entry.correlated_evidence
        .map(
          (event) =>
            `${event.at_ms}:${event.kind}:${event.delta_ms ?? ""}:${event.match_kind ?? ""}:${
              event.tie ? 1 : 0
            }:${hashText(event.label ?? "")}`,
        )
        .join(",");
      return `${entry.entry_id}@${entry.at_ms}#${entry.source_id}#${entry.level}#${hashText(
        entry.message,
      )}#${entry.anonymized ? 1 : 0}#${entry.message_truncated ? 1 : 0}#${
        entry.correlated_evidence_truncated ? 1 : 0
      }#${evidence}`;
    })
    .join(";");
  const sources = preview.sources
    .map((source) => `${source.source_id}:${source.status.state}:${source.status.state === "processed" ? source.status.truncated : source.status.reason}`)
    .join(";");
  return [
    preview.contract_version,
    preview.session_id,
    preview.session.started_at_utc,
    preview.session.ended_at_utc,
    preview.session.duration_ms,
    preview.policy.filters.minimum_level,
    preview.policy.proximity_window_ms ?? "",
    `${limits.max_bytes_per_file},${limits.max_total_bytes},${limits.max_line_bytes},${limits.max_entries},${limits.max_sources},${limits.max_message_chars}`,
    `${summary.selected_sources},${summary.processed_sources},${summary.skipped_sources},${summary.truncated_sources},${summary.bytes_read},${summary.entries_included},${summary.lines_omitted},${summary.source_omissions},${summary.omitted_total},${summary.anonymized_entries},${summary.correlated_entries},${summary.uncertainty_count}`,
    entries,
    sources,
    preview.omissions.total,
    preview.omissions.details
      .map(
        (detail) =>
          `${detail.source_id}:${detail.line ?? ""}:${detail.reason}`,
      )
      .join(","),
    preview.omissions.details_truncated ? 1 : 0,
    preview.uncertainties
      .map(
        (item) =>
          `${item.kind}:${item.source_id ?? ""}:${item.line ?? ""}:${item.entry_id ?? ""}`,
      )
      .join(","),
  ].join("|");
}

export interface LogSourceOption {
  sourceId: string;
  count: number;
}

/** Fuentes disponibles para el filtro local de vista, en orden del contrato. */
export function collectSourceOptions(preview: LogPreview): LogSourceOption[] {
  const counts = new Map<string, number>();
  const order: string[] = [];
  const ensure = (sourceId: string) => {
    if (!counts.has(sourceId)) {
      counts.set(sourceId, 0);
      order.push(sourceId);
    }
  };
  for (const source of preview.sources) ensure(source.source_id);
  for (const entry of preview.entries) {
    ensure(entry.source_id);
    counts.set(entry.source_id, (counts.get(entry.source_id) ?? 0) + 1);
  }
  return order.map((sourceId) => ({ sourceId, count: counts.get(sourceId) ?? 0 }));
}

function normalizeSearchText(value: string): string {
  return value
    .normalize("NFD")
    .replace(/[\u0300-\u036f]/g, "")
    .toLowerCase();
}

export interface LogEntryFilter {
  /** `null` o `"all"` muestra todas las fuentes. */
  sourceId: string | null;
  query: string;
}

/**
 * Filtro local de vista por fuente y evento (ID, mensaje, marca, nivel o
 * evidencia correlacionada). No modifica la vista previa ni la selección por
 * sí solo; el componente invalida la selección al cambiar estos filtros.
 */
export function filterLogEntries(
  entries: readonly LogPreviewEntry[],
  filter: LogEntryFilter,
): LogPreviewEntry[] {
  const sourceId =
    filter.sourceId && filter.sourceId !== "all" ? filter.sourceId : null;
  const terms = normalizeSearchText(filter.query).split(/\s+/).filter(Boolean);
  return entries.filter((entry) => {
    if (sourceId !== null && entry.source_id !== sourceId) return false;
    if (terms.length === 0) return true;
    const evidenceText = entry.correlated_evidence
      .flatMap((event) => [
        event.kind,
        event.label ?? "",
        event.match_kind ?? "",
        event.delta_ms !== undefined ? formatSignedDelta(event.delta_ms) : "",
        event.tie ? "empate" : "",
      ])
      .join(" ");
    const haystack = normalizeSearchText(
      [
        entry.entry_id,
        entry.message,
        entry.timestamp_utc,
        entry.level,
        entry.original_level,
        entry.source_id,
        String(entry.at_ms),
        evidenceText,
      ].join(" "),
    );
    return terms.every((term) => haystack.includes(term));
  });
}

export interface SelectionSnapshotParams {
  sessionId: string;
  previewId: string | null;
  sourceSelectionId: string | null;
  minimumLevel: LogLevel;
  proximityWindowMs: number | null;
  entries: readonly LogPreviewEntry[];
  selectedIds: ReadonlySet<string>;
}

export function createLogSelectionSnapshot(
  params: SelectionSnapshotParams,
): LogSelectedEntries {
  const selectedEntries = params.entries.filter((entry) =>
    params.selectedIds.has(entry.entry_id),
  );
  return {
    sessionId: params.sessionId,
    previewId: params.previewId,
    selectionId: params.sourceSelectionId,
    minimumLevel: params.minimumLevel,
    proximityWindowMs: params.proximityWindowMs,
    entryIds: selectedEntries.map((entry) => entry.entry_id),
    entries: selectedEntries,
  };
}

export function logSelectionSignature(selection: LogSelectedEntries): string {
  return [
    selection.sessionId,
    selection.previewId ?? "",
    selection.selectionId ?? "",
    selection.minimumLevel,
    selection.proximityWindowMs ?? "",
    selection.entryIds.join(","),
  ].join("|");
}
