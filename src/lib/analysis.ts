import { invoke, isTauri } from "@tauri-apps/api/core";
import {
  AnalysisHostError,
  isKnownAnalysisErrorCode,
  validateLogEntryCandidates,
  validateProviders,
  validateScreenshotCandidates,
  type AnalysisProvider,
  type AnalysisRequest,
  type LogEntryCandidate,
  type ScreenshotCandidate,
} from "../features/analysis";
import type { AnalysisSubmission } from "../features/analysis";

export class AnalysisBridgeError extends Error {}

const BRIDGE_UNAVAILABLE =
  "Abre TRACE como aplicación de escritorio para analizar paquetes de incidente locales.";

export interface AnalysisPackageCatalogs {
  sessionId: string;
  contractVersion: "0.2" | "0.3";
  screenshots: ScreenshotCandidate[];
  logEntries: LogEntryCandidate[];
}

export interface AnalysisReportInfo {
  available: boolean;
  session_id: string;
  context_sha256: string;
  manifest_sha256: string;
  markdown_file_name: string;
  json_file_name: string;
  markdown_bytes: number;
  json_bytes: number;
}

export interface AnalysisRunResult {
  response: unknown;
  report: AnalysisReportInfo;
}

export interface PublishedAnalysisReport {
  directory_name: string;
  markdown_file_name: string;
  json_file_name: string;
  markdown_sha256: string;
  json_sha256: string;
  markdown_bytes: number;
  json_bytes: number;
}

type RecordLike = Record<string, unknown>;

function isRecord(value: unknown): value is RecordLike {
  return typeof value === "object" && value !== null && !Array.isArray(value);
}

function hasExactKeys(value: RecordLike, keys: readonly string[]): boolean {
  const own = Object.keys(value);
  return own.length === keys.length && keys.every((key) => Object.prototype.hasOwnProperty.call(value, key));
}

function requireTauri(): void {
  if (!isTauri()) {
    throw new AnalysisBridgeError(BRIDGE_UNAVAILABLE);
  }
}

function normalizeHostError(error: unknown): Error {
  if (error instanceof AnalysisHostError || error instanceof AnalysisBridgeError) {
    return error;
  }
  let code: unknown = null;
  if (typeof error === "string") {
    code = error.trim();
  } else if (isRecord(error) && typeof error.code === "string") {
    code = error.code.trim();
  }
  if (isKnownAnalysisErrorCode(code)) {
    return new AnalysisHostError(code);
  }
  // Nunca se reenvía texto crudo del backend: podría contener rutas o datos.
  return new AnalysisBridgeError(
    "No se pudo completar la operación de análisis. Inténtalo de nuevo.",
  );
}

function abortError(): Error {
  try {
    return new DOMException("Operación cancelada.", "AbortError");
  } catch {
    const error = new Error("Operación cancelada.");
    error.name = "AbortError";
    return error;
  }
}

function expectString(value: unknown, field: string): string {
  if (typeof value !== "string") {
    throw new AnalysisBridgeError(`La respuesta nativa de análisis no es válida (${field}).`);
  }
  return value;
}

function expectInteger(value: unknown, field: string): number {
  if (typeof value !== "number" || !Number.isInteger(value) || value < 0) {
    throw new AnalysisBridgeError(`La respuesta nativa de análisis no es válida (${field}).`);
  }
  return value;
}

function expectSha256(value: unknown, field: string): string {
  const text = expectString(value, field);
  if (!/^[0-9a-f]{64}$/.test(text)) {
    throw new AnalysisBridgeError(`La respuesta nativa de análisis no es válida (${field}).`);
  }
  return text;
}

function parsePackageCatalogs(raw: unknown, expectedSessionId: string): AnalysisPackageCatalogs {
  if (
    !isRecord(raw) ||
    !hasExactKeys(raw, ["session_id", "contract_version", "screenshots", "log_entries"])
  ) {
    throw new AnalysisBridgeError("El backend devolvió catálogos de análisis inesperados.");
  }
  const sessionId = expectString(raw.session_id, "session_id");
  if (sessionId !== expectedSessionId) {
    throw new AnalysisBridgeError("El paquete exportado no coincide con la sesión abierta.");
  }
  if (raw.contract_version !== "0.2" && raw.contract_version !== "0.3") {
    throw new AnalysisBridgeError("La versión de contrato del paquete no está admitida.");
  }
  try {
    return {
      sessionId,
      contractVersion: raw.contract_version,
      screenshots: validateScreenshotCandidates(raw.screenshots),
      logEntries: validateLogEntryCandidates(raw.log_entries),
    };
  } catch {
    throw new AnalysisBridgeError("Los catálogos de análisis recibidos no cumplen el contrato.");
  }
}

function parseReportInfo(raw: unknown): AnalysisReportInfo {
  if (
    !isRecord(raw) ||
    !hasExactKeys(raw, [
      "available",
      "session_id",
      "context_sha256",
      "manifest_sha256",
      "markdown_file_name",
      "json_file_name",
      "markdown_bytes",
      "json_bytes",
    ])
  ) {
    throw new AnalysisBridgeError("El backend devolvió metadatos de informe inesperados.");
  }
  if (typeof raw.available !== "boolean") {
    throw new AnalysisBridgeError("El backend devolvió metadatos de informe inesperados.");
  }
  return {
    available: raw.available,
    session_id: expectString(raw.session_id, "session_id"),
    context_sha256: expectSha256(raw.context_sha256, "context_sha256"),
    manifest_sha256: expectSha256(raw.manifest_sha256, "manifest_sha256"),
    markdown_file_name: expectString(raw.markdown_file_name, "markdown_file_name"),
    json_file_name: expectString(raw.json_file_name, "json_file_name"),
    markdown_bytes: expectInteger(raw.markdown_bytes, "markdown_bytes"),
    json_bytes: expectInteger(raw.json_bytes, "json_bytes"),
  };
}

function parsePublishedReport(raw: unknown): PublishedAnalysisReport {
  if (
    !isRecord(raw) ||
    !hasExactKeys(raw, [
      "directory_name",
      "markdown_file_name",
      "json_file_name",
      "markdown_sha256",
      "json_sha256",
      "markdown_bytes",
      "json_bytes",
    ])
  ) {
    throw new AnalysisBridgeError("El backend devolvió un resultado de guardado inesperado.");
  }
  return {
    directory_name: expectString(raw.directory_name, "directory_name"),
    markdown_file_name: expectString(raw.markdown_file_name, "markdown_file_name"),
    json_file_name: expectString(raw.json_file_name, "json_file_name"),
    markdown_sha256: expectSha256(raw.markdown_sha256, "markdown_sha256"),
    json_sha256: expectSha256(raw.json_sha256, "json_sha256"),
    markdown_bytes: expectInteger(raw.markdown_bytes, "markdown_bytes"),
    json_bytes: expectInteger(raw.json_bytes, "json_bytes"),
  };
}

/** Abre por token el paquete exportado y devuelve catálogos sin rutas. */
export async function openAnalysisPackage(
  token: string,
  expectedSessionId: string,
): Promise<AnalysisPackageCatalogs> {
  requireTauri();
  try {
    const raw = await invoke<unknown>("open_analysis_package", { token });
    return parsePackageCatalogs(raw, expectedSessionId);
  } catch (error) {
    throw normalizeHostError(error);
  }
}

/** Proveedores declarados por el backend con disponibilidad y motivo estático. */
export async function getAnalysisProviders(): Promise<AnalysisProvider[]> {
  requireTauri();
  try {
    const raw = await invoke<unknown>("get_analysis_providers");
    try {
      return validateProviders(raw);
    } catch {
      throw new AnalysisBridgeError("El backend devolvió proveedores inesperados.");
    }
  } catch (error) {
    throw normalizeHostError(error);
  }
}

function copyRequest(request: AnalysisRequest): AnalysisRequest {
  return {
    selected_screenshots: [...request.selected_screenshots],
    selected_log_entries: [...request.selected_log_entries],
  };
}

/** Prepara la vista previa exacta y el backend la conserva por token. */
export async function prepareAnalysisPreview(
  token: string,
  sessionId: string,
  request: AnalysisRequest,
): Promise<unknown> {
  requireTauri();
  let raw: unknown;
  try {
    raw = await invoke<unknown>("prepare_analysis_preview", {
      token,
      submission: {
        sessionId,
        request: copyRequest(request),
      },
    });
  } catch (error) {
    throw normalizeHostError(error);
  }
  if (!isRecord(raw)) {
    throw new AnalysisBridgeError("El backend devolvió una vista previa inesperada.");
  }
  return raw;
}

function copyRunSubmission(submission: AnalysisSubmission): Record<string, unknown> {
  const payload: Record<string, unknown> = {
    sessionId: submission.sessionId,
    providerId: submission.providerId,
    request: copyRequest(submission.request),
    contextJson: submission.contextJson,
  };
  if (submission.model !== undefined) payload.model = submission.model;
  if (submission.effort !== undefined) payload.effort = submission.effort;
  return payload;
}

/** Cancela el trabajo activo del token; best-effort para desmontajes y cierres. */
export async function cancelAnalysis(token: string): Promise<void> {
  if (!isTauri()) return;
  try {
    await invoke("cancel_analysis", { token });
  } catch {
    // La cancelación es cooperativa y el backend también limpia al cerrar sesión.
  }
}

/**
 * Ejecuta el análisis confirmado por token. Si `signal` se aborta, activa el
 * `CancellationToken` del backend mediante `cancel_analysis`.
 */
export async function runAnalysis(
  token: string,
  submission: AnalysisSubmission,
  signal?: AbortSignal,
): Promise<AnalysisRunResult> {
  requireTauri();
  if (signal?.aborted) {
    void cancelAnalysis(token);
    throw abortError();
  }
  const invokePromise = invoke<unknown>("run_analysis", {
    token,
    submission: copyRunSubmission(submission),
  });
  const normalizedPromise = invokePromise
    .then((raw) => {
      if (
        !isRecord(raw) ||
        !hasExactKeys(raw, ["response", "report"]) ||
        !isRecord(raw.response)
      ) {
        throw new AnalysisBridgeError("El backend devolvió un resultado de análisis inesperado.");
      }
      return {
        response: raw.response,
        report: parseReportInfo(raw.report),
      } satisfies AnalysisRunResult;
    })
    .catch((error) => {
      throw normalizeHostError(error);
    });
  // Evita rechazos no observados si la UI abandona la promesa tras cancelar.
  void normalizedPromise.catch(() => {});

  if (!signal) return normalizedPromise;

  return new Promise<AnalysisRunResult>((resolve, reject) => {
    let settled = false;
    const handleAbort = () => {
      if (settled) return;
      settled = true;
      void cancelAnalysis(token);
      reject(abortError());
    };
    signal.addEventListener("abort", handleAbort, { once: true });
    normalizedPromise.then(
      (result) => {
        if (settled) return;
        settled = true;
        signal.removeEventListener("abort", handleAbort);
        resolve(result);
      },
      (error) => {
        if (settled) return;
        settled = true;
        signal.removeEventListener("abort", handleAbort);
        reject(error);
      },
    );
  });
}

/** Guarda explícitamente el informe junto al paquete identificado por token. */
export async function saveAnalysisReport(token: string): Promise<PublishedAnalysisReport> {
  requireTauri();
  try {
    const raw = await invoke<unknown>("save_analysis_report", { token });
    return parsePublishedReport(raw);
  } catch (error) {
    throw normalizeHostError(error);
  }
}
