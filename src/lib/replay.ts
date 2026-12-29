import { invoke, isTauri } from "@tauri-apps/api/core";
import type {
  MarkReplayRequest,
  ReplayFormState,
  ReplayPhase,
  ReplayState,
  SaveReplaySnapshotRequest,
  StartReplayRequest,
  UpdateReplayOptionsRequest,
} from "../types";

export class NativeReplayError extends Error {}

const BRIDGE_UNAVAILABLE_MESSAGE =
  "No hay conexión con el motor nativo. Abre TRACE como aplicación de escritorio para usar la captura retroactiva.";

const VALID_PHASES: readonly ReplayPhase[] = [
  "idle",
  "active",
  "paused",
  "stopping",
  "stopped",
];

export function parseBoundedInteger(
  raw: string,
  min: number,
  max: number,
  label: string,
): number {
  const trimmed = raw.trim();
  if (!/^-?\d+$/.test(trimmed)) {
    throw new NativeReplayError(`${label} debe ser un número entero.`);
  }
  const value = Number(trimmed);
  if (!Number.isSafeInteger(value) || value < min || value > max) {
    throw new NativeReplayError(`${label} debe estar entre ${min} y ${max}.`);
  }
  return value;
}

export function defaultReplayForm(): ReplayFormState {
  return {
    retentionSeconds: "120",
    maxTotalMb: "64",
    maxScreenshots: "60",
    hotkey: "Ctrl+Alt+B",
    label: "Bug marcado",
    postContextMs: "3000",
    uiaEnabled: false,
    recoverUnmarkedOnClose: false,
  };
}

export function idleReplayState(): ReplayState {
  return {
    phase: "idle",
    targetTitle: null,
    targetHandle: null,
    targetProcessId: null,
    elapsedMs: 0,
    uiaEnabled: false,
    recoverUnmarkedOnClose: false,
    uiaCaptured: 0,
    uiaDegraded: 0,
    clicks: 0,
    label: "Bug marcado",
    postContextMs: 3000,
    config: {
      durationMs: 120000,
      maxBytes: 64 * 1024 * 1024,
      maxScreenshotBytes: 8 * 1024 * 1024,
      maxScreenshots: 60,
      maxEvents: 2000,
      maxPostContextMs: 60000,
    },
    stats: {
      liveEvents: 0,
      liveScreenshots: 0,
      livePngBytes: 0,
      pendingEvents: 0,
      pendingScreenshots: 0,
      pendingPngBytes: 0,
      retainedEvents: 0,
      retainedScreenshots: 0,
      retainedPngBytes: 0,
    },
    hotkey: {
      configured: "Ctrl+Alt+B",
      registered: false,
      conflict: false,
      message: null,
    },
    pending: null,
    stopReason: null,
    notice: null,
    exported: null,
  };
}

function normalizeError(error: unknown, fallback: string): NativeReplayError {
  if (error instanceof NativeReplayError) {
    return error;
  }
  if (typeof error === "string" && error.trim().length > 0) {
    return new NativeReplayError(error.trim());
  }
  return new NativeReplayError(fallback);
}

function ensureState(payload: unknown): ReplayState {
  if (
    !payload ||
    typeof payload !== "object" ||
    !VALID_PHASES.includes((payload as ReplayState).phase) ||
    !(payload as ReplayState).config ||
    !(payload as ReplayState).stats ||
    !(payload as ReplayState).hotkey
  ) {
    throw new NativeReplayError("El motor nativo devolvió un estado retroactivo inesperado.");
  }
  const state = payload as ReplayState;
  return {
    ...state,
    recoverUnmarkedOnClose: state.recoverUnmarkedOnClose === true,
    pending:
      state.pending === null || state.pending === undefined
        ? null
        : {
            ...state.pending,
            recoveredOnClose: state.pending.recoveredOnClose === true,
          },
  };
}

async function callReplay(
  command: string,
  args: Record<string, unknown> | undefined,
  fallback: string,
): Promise<ReplayState> {
  if (!isTauri()) {
    throw new NativeReplayError(BRIDGE_UNAVAILABLE_MESSAGE);
  }
  try {
    const payload = await invoke<unknown>(command, args);
    return ensureState(payload);
  } catch (error) {
    throw normalizeError(error, fallback);
  }
}

export async function getReplayState(): Promise<ReplayState> {
  return callReplay(
    "get_replay_state",
    undefined,
    "No se pudo consultar el estado de la captura retroactiva.",
  );
}

export async function startReplaySession(
  request: StartReplayRequest,
): Promise<ReplayState> {
  return callReplay(
    "start_replay_session",
    { request },
    "No se pudo activar la captura retroactiva. No se inició la observación.",
  );
}

export async function pauseReplaySession(): Promise<ReplayState> {
  return callReplay(
    "pause_replay_session",
    undefined,
    "No se pudo pausar la captura retroactiva.",
  );
}

export async function resumeReplaySession(): Promise<ReplayState> {
  return callReplay(
    "resume_replay_session",
    undefined,
    "No se pudo reanudar la captura retroactiva.",
  );
}

export async function stopReplaySession(): Promise<ReplayState> {
  return callReplay(
    "stop_replay_session",
    undefined,
    "No se pudo detener la captura retroactiva.",
  );
}

export async function discardReplaySession(): Promise<ReplayState> {
  return callReplay(
    "discard_replay_session",
    undefined,
    "No se pudo descartar la captura retroactiva.",
  );
}

export async function discardReplayPending(): Promise<ReplayState> {
  return callReplay(
    "discard_replay_pending",
    undefined,
    "No se pudo descartar la instantánea pendiente.",
  );
}

export async function markReplayBug(request: MarkReplayRequest): Promise<ReplayState> {
  return callReplay(
    "mark_replay_bug",
    { request },
    "No se pudo marcar el bug en la captura retroactiva.",
  );
}

export async function updateReplayOptions(
  request: UpdateReplayOptionsRequest,
): Promise<ReplayState> {
  return callReplay(
    "update_replay_options",
    { request },
    "No se pudo actualizar la configuración de la captura retroactiva.",
  );
}

export async function saveReplaySnapshot(
  request: SaveReplaySnapshotRequest,
): Promise<ReplayState> {
  return callReplay(
    "save_replay_snapshot",
    { request },
    "No se pudo guardar el paquete retroactivo. La instantánea sigue disponible.",
  );
}
