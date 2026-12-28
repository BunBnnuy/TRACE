import type {
  AnalysisRequest,
  AnalysisProvider,
  LogEntryCandidate,
  ScreenshotCandidate,
} from "./contract";

/** Petición vacía: ninguna imagen ni entrada de log seleccionada por defecto. */
export function createEmptyAnalysisRequest(): AnalysisRequest {
  return { selected_screenshots: [], selected_log_entries: [] };
}

/**
 * Construye la petición explícita en el orden de los catálogos, igual que
 * `trace-analysis` al preparar la vista previa.
 */
export function buildAnalysisRequest(
  screenshots: readonly ScreenshotCandidate[],
  logEntries: readonly LogEntryCandidate[],
  selectedScreenshotIds: readonly string[],
  selectedLogEntryIds: readonly string[],
): AnalysisRequest {
  const shotSet = new Set(selectedScreenshotIds);
  const logSet = new Set(selectedLogEntryIds);
  return {
    selected_screenshots: screenshots
      .filter((candidate) => shotSet.has(candidate.screenshot_id))
      .map((candidate) => candidate.screenshot_id),
    selected_log_entries: logEntries
      .filter((candidate) => logSet.has(candidate.entry_id))
      .map((candidate) => candidate.entry_id),
  };
}

/** Firma estable de la selección explícita para comparaciones internas. */
export function analysisRequestSignature(request: AnalysisRequest): string {
  return [
    request.selected_screenshots.join("\u001f"),
    request.selected_log_entries.join("\u001f"),
  ].join("\u001e");
}

/**
 * Identidad completa de sesión, catálogos y proveedores. Si cambia, el
 * componente remonta su espacio de trabajo y descarta selección, vista previa,
 * confirmación y resultados.
 */
export function analysisCatalogIdentity(
  sessionId: string,
  screenshots: readonly ScreenshotCandidate[],
  logEntries: readonly LogEntryCandidate[],
  providers: readonly AnalysisProvider[],
): string {
  return JSON.stringify([
    sessionId,
    screenshots.map((item) => [
      item.screenshot_id,
      item.package_path,
      item.width,
      item.height,
      item.sha256,
      item.bytes,
    ]),
    logEntries.map((item) => [
      item.entry_id,
      item.at_ms,
      item.timestamp_utc,
      item.level,
      item.source_id,
      item.correlated_evidence_count,
    ]),
    providers.map((item) => [
      item.id,
      item.name,
      item.description ?? null,
      item.externalProcessing ?? null,
    ]),
  ]);
}

/** Copia la petición para entregar al anfitrión sin exponer estado interno. */
export function copyAnalysisRequest(request: AnalysisRequest): AnalysisRequest {
  return {
    selected_screenshots: [...request.selected_screenshots],
    selected_log_entries: [...request.selected_log_entries],
  };
}
