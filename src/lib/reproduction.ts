import { invoke, isTauri } from "@tauri-apps/api/core";
import {
  ReproductionHostError,
  copyReproductionSelection,
  isKnownReproductionErrorCode,
  validatePublishedReproductionPlan,
  validateReproductionPlanPayload,
  type PublishedReproductionPlan,
  type ReproductionPlanPayload,
  type ReproductionSelection,
} from "../features/reproduction-plan";

export class ReproductionBridgeError extends Error {}

const BRIDGE_UNAVAILABLE =
  "Abre TRACE como aplicación de escritorio para consultar el plan de reproducción de un paquete exportado.";
const INVALID_RESPONSE =
  "La respuesta nativa del plan de reproducción no es válida. No se muestra como un plan verificado.";
const GENERIC_OPERATION_ERROR =
  "No se pudo completar la operación del plan de reproducción. Inténtalo de nuevo.";

type RecordLike = Record<string, unknown>;

function isRecord(value: unknown): value is RecordLike {
  return typeof value === "object" && value !== null && !Array.isArray(value);
}

function requireTauri(): void {
  if (!isTauri()) {
    throw new ReproductionBridgeError(BRIDGE_UNAVAILABLE);
  }
}

function validToken(token: string): boolean {
  return (
    typeof token === "string" &&
    token.trim().length > 0 &&
    token.length <= 120 &&
    !/[\u0000-\u001f\u007f-\u009f]/.test(token)
  );
}

function normalizeHostError(error: unknown): Error {
  if (error instanceof ReproductionHostError || error instanceof ReproductionBridgeError) {
    return error;
  }
  const candidate =
    typeof error === "string"
      ? error.trim()
      : isRecord(error) && typeof error.code === "string"
        ? error.code.trim()
        : null;
  if (isKnownReproductionErrorCode(candidate)) {
    return new ReproductionHostError(candidate);
  }
  // Nunca se reenvía texto crudo del backend: podría contener rutas o datos.
  return new ReproductionBridgeError(GENERIC_OPERATION_ERROR);
}

function buildSubmission(
  sessionId: string,
  selection: ReproductionSelection,
): {
  sessionId: string;
  selectedScreenshots: string[];
  selectedLogEntries: string[];
} {
  if (
    typeof sessionId !== "string" ||
    sessionId.trim().length === 0 ||
    sessionId.length > 64 ||
    /[\u0000-\u001f\u007f-\u009f]/.test(sessionId)
  ) {
    throw new ReproductionHostError("reproduction_session_mismatch");
  }
  try {
    const copy = copyReproductionSelection(selection);
    return {
      sessionId,
      selectedScreenshots: copy.selectedScreenshots,
      selectedLogEntries: copy.selectedLogEntries,
    };
  } catch {
    throw new ReproductionBridgeError(
      "La selección actual no es válida para consultar el plan de reproducción.",
    );
  }
}

/**
 * Consulta por token el plan de reproducción del paquete exportado. El
 * backend valida integridad, sesión y selección vigente; aquí solo se valida
 * defensivamente la forma de la respuesta antes de mostrarla.
 */
export async function openReproductionPlan(
  token: string,
  sessionId: string,
  selection: ReproductionSelection,
): Promise<ReproductionPlanPayload> {
  requireTauri();
  if (!validToken(token)) {
    throw new ReproductionHostError("invalid_analysis_token");
  }
  const submission = buildSubmission(sessionId, selection);
  let raw: unknown;
  try {
    raw = await invoke<unknown>("open_reproduction_plan", { token, submission });
  } catch (error) {
    throw normalizeHostError(error);
  }
  try {
    return validateReproductionPlanPayload(raw, sessionId);
  } catch {
    throw new ReproductionBridgeError(INVALID_RESPONSE);
  }
}

/**
 * Guarda explícitamente Markdown y JSON junto al paquete exportado. Solo
 * envía el token opaco y la selección vigente; nunca una ruta de destino.
 */
export async function saveReproductionPlan(
  token: string,
  sessionId: string,
  selection: ReproductionSelection,
): Promise<PublishedReproductionPlan> {
  requireTauri();
  if (!validToken(token)) {
    throw new ReproductionHostError("invalid_analysis_token");
  }
  const submission = buildSubmission(sessionId, selection);
  let raw: unknown;
  try {
    raw = await invoke<unknown>("save_reproduction_plan", { token, submission });
  } catch (error) {
    throw normalizeHostError(error);
  }
  try {
    return validatePublishedReproductionPlan(raw, sessionId);
  } catch {
    throw new ReproductionBridgeError(INVALID_RESPONSE);
  }
}
