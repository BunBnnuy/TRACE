import { invoke, isTauri } from "@tauri-apps/api/core";
import {
  HARD_MAX_ENTRIES,
  HARD_MAX_SOURCES,
  isLogLevel,
  isProximityWindowMs,
  validateAppliedLogPolicy,
  validateLogPreview,
  validateLogPreviewEntry,
  type LogPreviewEntry,
} from "../features/logs/contract";
import type {
  LogPreviewQuery,
  LogSourceSelection,
  PreviewApplicationLogsResult,
  SavedApplicationLogs,
} from "../features/logs/integration";
import {
  isOpaqueLogId,
  previewMatchesRequest,
  validateLogSourceSelection,
} from "../features/logs/reviewModel";

export const SAVED_LOGS_VERSION = "1" as const;

const LOGS_ERROR_CODES = new Set([
  "session_not_found",
  "session_mismatch",
  "session_changed",
  "session_invalid",
  "session_task_failed",
  "selection_not_found",
  "preview_not_found",
  "invalid_entry_selection",
  "duplicate_entry_selection",
  "empty_entry_selection",
  "too_many_selected_entries",
  "no_sources",
  "invalid_session_id",
  "invalid_session_window",
  "invalid_limits",
  "too_many_sources",
  "too_many_evidence_events",
  "must_be_positive",
  "exceeds_hard_maximum",
  "saved_logs_invalid",
  "saved_logs_session_mismatch",
  "saved_logs_path_unsafe",
  "saved_logs_too_large",
  "saved_logs_write_failed",
  "log_dialog_unavailable",
  "log_dialog_failed",
  "bridge_unavailable",
  "invalid_logs_request",
  "invalid_selection_response",
  "invalid_preview_response",
  "invalid_saved_logs_response",
  "logs_operation_failed",
]);

/** Error de puente con código estático; nunca conserva mensajes crudos del backend. */
export class LogsBridgeError extends Error {
  readonly code: string;

  constructor(code: string) {
    super("No se pudo completar la operación de logs.");
    this.name = "LogsBridgeError";
    this.code = code;
  }
}

function isRecord(value: unknown): value is Record<string, unknown> {
  return typeof value === "object" && value !== null && !Array.isArray(value);
}

function hasOnlyKeys(
  value: Record<string, unknown>,
  required: readonly string[],
  optional: readonly string[] = [],
): boolean {
  const allowed = new Set([...required, ...optional]);
  for (const key of required) {
    if (!Object.prototype.hasOwnProperty.call(value, key)) return false;
  }
  for (const key of Object.keys(value)) {
    if (!allowed.has(key)) return false;
  }
  return true;
}

function normalizeLogsError(error: unknown, fallbackCode: string): LogsBridgeError {
  if (error instanceof LogsBridgeError) return error;
  if (
    isRecord(error) &&
    typeof error.code === "string" &&
    LOGS_ERROR_CODES.has(error.code)
  ) {
    return new LogsBridgeError(error.code);
  }
  return new LogsBridgeError(fallbackCode);
}

function requireTauri(): void {
  if (!isTauri()) {
    throw new LogsBridgeError("bridge_unavailable");
  }
}

function requireOpaqueId(value: unknown): string {
  if (!isOpaqueLogId(value)) {
    throw new LogsBridgeError("invalid_logs_request");
  }
  return value;
}

function requireSessionId(value: unknown): string {
  if (!isOpaqueLogId(value)) {
    throw new LogsBridgeError("invalid_logs_request");
  }
  return value;
}

function normalizePreviewQuery(query: unknown): LogPreviewQuery {
  if (!isRecord(query)) {
    throw new LogsBridgeError("invalid_logs_request");
  }
  if (!hasOnlyKeys(query, ["sessionId", "selectionId", "minimumLevel"], ["proximityWindowMs"])) {
    throw new LogsBridgeError("invalid_logs_request");
  }
  const sessionId = requireSessionId(query.sessionId);
  const selectionId = requireOpaqueId(query.selectionId);
  if (!isLogLevel(query.minimumLevel)) {
    throw new LogsBridgeError("invalid_logs_request");
  }
  const normalized: LogPreviewQuery = {
    sessionId,
    selectionId,
    minimumLevel: query.minimumLevel,
  };
  if (query.proximityWindowMs !== undefined && query.proximityWindowMs !== null) {
    if (
      typeof query.proximityWindowMs !== "number" ||
      !isProximityWindowMs(query.proximityWindowMs)
    ) {
      throw new LogsBridgeError("invalid_logs_request");
    }
    normalized.proximityWindowMs = query.proximityWindowMs;
  }
  return normalized;
}

function parsePreviewResult(
  raw: unknown,
  query: LogPreviewQuery,
): PreviewApplicationLogsResult {
  if (!isRecord(raw) || !hasOnlyKeys(raw, ["previewId", "preview"])) {
    throw new LogsBridgeError("invalid_preview_response");
  }
  if (!isOpaqueLogId(raw.previewId)) {
    throw new LogsBridgeError("invalid_preview_response");
  }
  let preview;
  try {
    preview = validateLogPreview(raw.preview);
  } catch {
    throw new LogsBridgeError("invalid_preview_response");
  }
  if (
    preview.session_id !== query.sessionId ||
    !previewMatchesRequest(
      preview,
      query.sessionId,
      query.minimumLevel,
      query.proximityWindowMs ?? null,
    )
  ) {
    throw new LogsBridgeError("invalid_preview_response");
  }
  return { previewId: raw.previewId, preview };
}

function parseSavedLogs(raw: unknown, expectedSessionId: string): SavedApplicationLogs {
  if (
    !isRecord(raw) ||
    !hasOnlyKeys(raw, ["savedVersion", "sessionId", "policy", "entries"])
  ) {
    throw new LogsBridgeError("invalid_saved_logs_response");
  }
  if (raw.savedVersion !== SAVED_LOGS_VERSION) {
    throw new LogsBridgeError("invalid_saved_logs_response");
  }
  if (
    typeof raw.sessionId !== "string" ||
    raw.sessionId !== expectedSessionId ||
    !isOpaqueLogId(raw.sessionId)
  ) {
    throw new LogsBridgeError("invalid_saved_logs_response");
  }
  let policy;
  try {
    policy = validateAppliedLogPolicy(raw.policy);
  } catch {
    throw new LogsBridgeError("invalid_saved_logs_response");
  }
  if (
    !Array.isArray(raw.entries) ||
    raw.entries.length === 0 ||
    raw.entries.length > HARD_MAX_ENTRIES ||
    raw.entries.length > policy.limits.max_entries
  ) {
    throw new LogsBridgeError("invalid_saved_logs_response");
  }
  const entries: LogPreviewEntry[] = [];
  const seen = new Set<string>();
  for (const candidate of raw.entries) {
    let entry: LogPreviewEntry;
    try {
      entry = validateLogPreviewEntry(candidate);
    } catch {
      throw new LogsBridgeError("invalid_saved_logs_response");
    }
    if (
      !isOpaqueLogId(entry.entry_id) ||
      seen.has(entry.entry_id) ||
      !/^source-\d{1,4}$/.test(entry.source_id)
    ) {
      throw new LogsBridgeError("invalid_saved_logs_response");
    }
    seen.add(entry.entry_id);
    entries.push(entry);
  }
  return {
    savedVersion: SAVED_LOGS_VERSION,
    sessionId: raw.sessionId,
    policy,
    entries,
  };
}

/** Abre el selector nativo multiarchivo; cancelar devuelve `null` sin rutas. */
export async function chooseLogSources(
  token: string,
  sessionId: string,
): Promise<LogSourceSelection | null> {
  requireTauri();
  const normalizedToken = requireOpaqueId(token);
  const normalizedSessionId = requireSessionId(sessionId);
  try {
    const payload = await invoke<unknown>("choose_log_sources", {
      token: normalizedToken,
      sessionId: normalizedSessionId,
    });
    if (payload === null || payload === undefined) return null;
    const selection = validateLogSourceSelection(payload);
    if (!selection || selection.count > HARD_MAX_SOURCES) {
      throw new LogsBridgeError("invalid_selection_response");
    }
    return selection;
  } catch (error) {
    throw normalizeLogsError(error, "log_dialog_failed");
  }
}

/** Solicita una vista previa saneada y devuelve su ID opaco de caché. */
export async function previewApplicationLogs(
  token: string,
  query: LogPreviewQuery,
): Promise<PreviewApplicationLogsResult> {
  requireTauri();
  const normalizedToken = requireOpaqueId(token);
  const normalizedQuery = normalizePreviewQuery(query);
  const request: Record<string, unknown> = {
    sessionId: normalizedQuery.sessionId,
    selectionId: normalizedQuery.selectionId,
    minimumLevel: normalizedQuery.minimumLevel,
  };
  if (normalizedQuery.proximityWindowMs !== undefined) {
    request.proximityWindowMs = normalizedQuery.proximityWindowMs;
  }
  try {
    const payload = await invoke<unknown>("preview_application_logs", {
      token: normalizedToken,
      request,
    });
    return parsePreviewResult(payload, normalizedQuery);
  } catch (error) {
    throw normalizeLogsError(error, "logs_operation_failed");
  }
}

/** Descarta una vista previa en caché del backend (idempotente). */
export async function discardApplicationLogPreview(
  token: string,
  sessionId: string,
  previewId: string,
): Promise<void> {
  requireTauri();
  const normalizedToken = requireOpaqueId(token);
  const normalizedSessionId = requireSessionId(sessionId);
  const normalizedPreviewId = requireOpaqueId(previewId);
  try {
    await invoke<unknown>("discard_application_log_preview", {
      token: normalizedToken,
      sessionId: normalizedSessionId,
      previewId: normalizedPreviewId,
    });
  } catch (error) {
    throw normalizeLogsError(error, "logs_operation_failed");
  }
}

/** Descarta una selección de fuentes y las vistas previas derivadas. */
export async function discardLogSourceSelection(
  token: string,
  sessionId: string,
  selectionId: string,
): Promise<void> {
  requireTauri();
  const normalizedToken = requireOpaqueId(token);
  const normalizedSessionId = requireSessionId(sessionId);
  const normalizedSelectionId = requireOpaqueId(selectionId);
  try {
    await invoke<unknown>("discard_log_source_selection", {
      token: normalizedToken,
      sessionId: normalizedSessionId,
      selectionId: normalizedSelectionId,
    });
  } catch (error) {
    throw normalizeLogsError(error, "logs_operation_failed");
  }
}

/** Guarda solo los IDs opacos elegidos explícitamente en `logs.json`. */
export async function saveApplicationLogEntries(
  token: string,
  sessionId: string,
  previewId: string,
  entryIds: readonly string[],
): Promise<SavedApplicationLogs> {
  requireTauri();
  const normalizedToken = requireOpaqueId(token);
  const normalizedSessionId = requireSessionId(sessionId);
  const normalizedPreviewId = requireOpaqueId(previewId);
  if (
    !Array.isArray(entryIds) ||
    entryIds.length === 0 ||
    entryIds.length > HARD_MAX_ENTRIES
  ) {
    throw new LogsBridgeError("invalid_logs_request");
  }
  const normalizedEntryIds: string[] = [];
  const seen = new Set<string>();
  for (const entryId of entryIds) {
    if (!isOpaqueLogId(entryId) || seen.has(entryId)) {
      throw new LogsBridgeError("invalid_logs_request");
    }
    seen.add(entryId);
    normalizedEntryIds.push(entryId);
  }
  try {
    const payload = await invoke<unknown>("save_application_log_entries", {
      token: normalizedToken,
      request: {
        sessionId: normalizedSessionId,
        previewId: normalizedPreviewId,
        entryIds: normalizedEntryIds,
      },
    });
    const saved = parseSavedLogs(payload, normalizedSessionId);
    const savedIds = saved.entries.map((entry) => entry.entry_id);
    if (
      savedIds.length !== normalizedEntryIds.length ||
      savedIds.some((id, index) => id !== normalizedEntryIds[index])
    ) {
      throw new LogsBridgeError("invalid_saved_logs_response");
    }
    return saved;
  } catch (error) {
    throw normalizeLogsError(error, "logs_operation_failed");
  }
}

/** Reabre `logs.json` de la sesión abierta; devuelve `null` si aún no existe. */
export async function openSavedApplicationLogs(
  token: string,
  sessionId: string,
): Promise<SavedApplicationLogs | null> {
  requireTauri();
  const normalizedToken = requireOpaqueId(token);
  const normalizedSessionId = requireSessionId(sessionId);
  try {
    const payload = await invoke<unknown>("open_saved_application_logs", {
      token: normalizedToken,
      sessionId: normalizedSessionId,
    });
    if (payload === null) return null;
    return parseSavedLogs(payload, normalizedSessionId);
  } catch (error) {
    throw normalizeLogsError(error, "logs_operation_failed");
  }
}
