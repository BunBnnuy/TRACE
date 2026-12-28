import { invoke, isTauri } from "@tauri-apps/api/core";
import {
  INCIDENT_ERROR_CODES,
  IncidentExportHostError,
  type IncidentDestinationSelection,
  type IncidentErrorCode,
  type IncidentExportResult,
} from "../features/incident-export/contract";
import type { IncidentExportSubmission } from "../features/incident-export/integration";

export class IncidentBridgeError extends Error {}

const BRIDGE_UNAVAILABLE_MESSAGE =
  "Abre TRACE como aplicación de escritorio para exportar paquetes de incidente locales.";

function isIncidentErrorCode(value: unknown): value is IncidentErrorCode {
  return (
    typeof value === "string" &&
    (INCIDENT_ERROR_CODES as readonly string[]).includes(value)
  );
}

function requireTauri(): void {
  if (!isTauri()) {
    throw new IncidentBridgeError(BRIDGE_UNAVAILABLE_MESSAGE);
  }
}

function normalizeExportError(error: unknown): Error {
  if (error instanceof IncidentExportHostError) return error;
  let code: unknown = null;
  if (typeof error === "string") {
    code = error.trim();
  } else if (typeof error === "object" && error !== null) {
    const candidate = (error as { code?: unknown }).code;
    if (typeof candidate === "string") code = candidate.trim();
  }
  if (isIncidentErrorCode(code)) {
    return new IncidentExportHostError(code);
  }
  // Nunca se reenvía un mensaje crudo del backend: podría contener rutas.
  return new IncidentBridgeError("No se pudo exportar el incidente. Inténtalo de nuevo.");
}

function copySubmissionForBackend(submission: IncidentExportSubmission) {
  const review = submission.review
    ? {
        sessionId: submission.review.sessionId,
        expected: submission.review.expected,
        observed: submission.review.observed,
        bugMarkers: submission.review.bugMarkers.map((marker) => ({
          eventIndex: marker.eventIndex,
          atMs: marker.atMs,
          note: marker.note,
        })),
      }
    : null;
  const request: Record<string, unknown> = {
    selected_screenshots: [...submission.request.selected_screenshots],
    selected_log_entries: [...submission.request.selected_log_entries],
  };
  const privacyRegions = submission.request.privacy_regions;
  if (privacyRegions && privacyRegions.length > 0) {
    request.privacy_regions = privacyRegions.map((entry) => ({
      screenshot_id: entry.screenshot_id,
      regions: entry.regions.map((region) => ({
        x: region.x,
        y: region.y,
        width: region.width,
        height: region.height,
      })),
    }));
  }
  return {
    sessionId: submission.sessionId,
    destinationId: submission.destinationId,
    request,
    review,
  };
}

/** Abre el selector nativo de destino y devuelve solo la selección opaca. */
export async function chooseIncidentDestination(): Promise<IncidentDestinationSelection | null> {
  requireTauri();
  let payload: unknown;
  try {
    payload = await invoke<unknown>("choose_incident_destination");
  } catch {
    throw new IncidentBridgeError(
      "No se pudo abrir el selector nativo de destino. Inténtalo de nuevo.",
    );
  }
  if (payload === null || payload === undefined) return null;
  // `IncidentExport` valida la forma y rechaza cualquier ruta recibida.
  return payload as IncidentDestinationSelection;
}

/**
 * Exporta el incidente mediante el backend Tauri con tokens opacos.
 *
 * El resultado se devuelve sin validar aquí para que `IncidentExport` aplique
 * la validación estricta contra la sesión y la selección explícita.
 */
export async function exportIncident(
  token: string,
  submission: IncidentExportSubmission,
): Promise<IncidentExportResult> {
  requireTauri();
  if (
    typeof token !== "string" ||
    token.trim().length === 0 ||
    token.length > 120 ||
    /[\u0000-\u001f\u007f-\u009f]/.test(token)
  ) {
    throw new IncidentExportHostError("invalid_source_root");
  }
  let raw: unknown;
  try {
    raw = await invoke<unknown>("export_incident", {
      token,
      submission: copySubmissionForBackend(submission),
    });
  } catch (error) {
    throw normalizeExportError(error);
  }
  return raw as IncidentExportResult;
}
