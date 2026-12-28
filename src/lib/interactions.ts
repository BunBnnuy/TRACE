import { invoke, isTauri } from "@tauri-apps/api/core";
import type {
  InteractionPhase,
  InteractionState,
  StartInteractionRequest,
} from "../types";

export class NativeInteractionError extends Error {}

const BRIDGE_UNAVAILABLE_MESSAGE =
  "No hay conexión con el motor nativo. Abre TRACE como aplicación de escritorio para usar la sesión manual.";

const VALID_PHASES: readonly InteractionPhase[] = [
  "idle",
  "active",
  "paused",
  "stopping",
  "stopped",
  "exported",
];

export function idleInteractionState(): InteractionState {
  return {
    phase: "idle",
    destination: null,
    targetTitle: null,
    targetHandle: null,
    targetProcessId: null,
    elapsedMs: 0,
    clicks: 0,
    screenshots: 0,
    initialCaptureAvailable: false,
    notice: null,
    stopReason: null,
    exported: null,
    uiaEnabled: false,
    uiaCaptured: 0,
    uiaDegraded: 0,
  };
}

function normalizeError(error: unknown, fallback: string): NativeInteractionError {
  if (error instanceof NativeInteractionError) {
    return error;
  }
  if (typeof error === "string" && error.trim().length > 0) {
    return new NativeInteractionError(error.trim());
  }
  return new NativeInteractionError(fallback);
}

function ensureState(payload: unknown): InteractionState {
  if (
    !payload ||
    typeof payload !== "object" ||
    !VALID_PHASES.includes((payload as InteractionState).phase)
  ) {
    throw new NativeInteractionError("El motor nativo devolvió un estado de sesión inesperado.");
  }
  return payload as InteractionState;
}

async function callInteraction(
  command: string,
  args: Record<string, unknown> | undefined,
  fallback: string,
): Promise<InteractionState> {
  if (!isTauri()) {
    throw new NativeInteractionError(BRIDGE_UNAVAILABLE_MESSAGE);
  }
  try {
    const payload = await invoke<unknown>(command, args);
    return ensureState(payload);
  } catch (error) {
    throw normalizeError(error, fallback);
  }
}

export async function getInteractionState(): Promise<InteractionState> {
  return callInteraction(
    "get_interaction_session_state",
    undefined,
    "No se pudo consultar el estado de la sesión manual.",
  );
}

export async function startInteractionSession(
  request: StartInteractionRequest,
): Promise<InteractionState> {
  return callInteraction(
    "start_interaction_session",
    { request },
    "No se pudo iniciar la sesión manual. No se inició la observación.",
  );
}

export async function pauseInteractionSession(): Promise<InteractionState> {
  return callInteraction(
    "pause_interaction_session",
    undefined,
    "No se pudo pausar la sesión manual.",
  );
}

export async function resumeInteractionSession(): Promise<InteractionState> {
  return callInteraction(
    "resume_interaction_session",
    undefined,
    "No se pudo reanudar la sesión manual.",
  );
}

export async function stopInteractionSession(): Promise<InteractionState> {
  return callInteraction(
    "stop_interaction_session",
    undefined,
    "No se pudo detener la sesión manual.",
  );
}

export async function exportInteractionSession(): Promise<InteractionState> {
  return callInteraction(
    "export_interaction_session",
    undefined,
    "No se pudo exportar la sesión manual. No se guardó ningún archivo.",
  );
}

export async function discardInteractionSession(): Promise<InteractionState> {
  return callInteraction(
    "discard_interaction_session",
    undefined,
    "No se pudo descartar la sesión manual.",
  );
}
