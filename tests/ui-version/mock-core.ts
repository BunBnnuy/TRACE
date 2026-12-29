// Mock mínimo de @tauri-apps/api/core para la regresión de versión en UI.
// Solo se usa desde tests/ui-version/run-ui-version-tests.mjs (Vite lo sustituye por alias).

export function isTauri() {
  return (window as any).__TRACE_MOCK__?.isTauri !== false;
}

const idleInteractionState = () => ({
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
});

const idleReplayState = () => ({
  phase: "idle",
  targetTitle: null,
  targetHandle: null,
  targetProcessId: null,
  elapsedMs: 0,
  uiaEnabled: false,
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
});

function clone(value: unknown): unknown {
  return value === undefined ? undefined : JSON.parse(JSON.stringify(value));
}

export async function invoke(command: string, args?: unknown): Promise<unknown> {
  const w = window as any;
  const calls = (w.__TRACE_CALLS__ ??= []);
  calls.push({ command, args: clone(args) });
  const config = (w.__TRACE_MOCK__ ??= {});

  switch (command) {
    case "list_windows":
      return [];
    case "get_interaction_session_state":
      return clone(config.interactionState ?? idleInteractionState());
    case "get_replay_state":
      return clone(config.replayState ?? idleReplayState());
    default:
      throw `Comando nativo no simulado en la prueba de versión UI: ${command}`;
  }
}
