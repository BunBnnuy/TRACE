// Mock mínimo de @tauri-apps/api/core para la prueba headless de captura
// retroactiva. No instala hooks, no consulta ventanas reales ni toca el escritorio.

export function isTauri() {
  return true;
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
});

function clone(value: unknown) {
  return value === undefined ? undefined : JSON.parse(JSON.stringify(value));
}

async function maybeInvoke(config: any, key: string, args: any, fallback: unknown) {
  if (typeof config[key] === "function") {
    return await config[key](args);
  }
  return clone(fallback);
}

export async function invoke(command: string, args: any) {
  const calls = ((window as any).__TRACE_CALLS__ ??= []);
  calls.push({ command, args: clone(args) });
  const config = ((window as any).__TRACE_MOCK__ ??= {});
  switch (command) {
    case "list_windows":
      return clone(config.windows ?? []);
    case "get_interaction_session_state":
      return clone(config.interactionState ?? idleInteractionState());
    case "get_replay_state":
      return maybeInvoke(config, "getReplayState", args, config.replayState ?? idleReplayState());
    case "start_replay_session":
      return maybeInvoke(config, "startReplay", args, config.replayState ?? idleReplayState());
    case "pause_replay_session":
      return maybeInvoke(config, "pauseReplay", args, config.replayState ?? idleReplayState());
    case "resume_replay_session":
      return maybeInvoke(config, "resumeReplay", args, config.replayState ?? idleReplayState());
    case "stop_replay_session":
      return maybeInvoke(config, "stopReplay", args, config.replayState ?? idleReplayState());
    case "discard_replay_session":
      return maybeInvoke(config, "discardReplay", args, idleReplayState());
    case "discard_replay_pending":
      return maybeInvoke(config, "discardReplayPending", args, config.replayState ?? idleReplayState());
    case "mark_replay_bug":
      return maybeInvoke(config, "markReplay", args, config.replayState ?? idleReplayState());
    case "update_replay_options":
      return maybeInvoke(config, "updateReplay", args, config.replayState ?? idleReplayState());
    case "save_replay_snapshot":
      return maybeInvoke(config, "saveReplay", args, config.replayState ?? idleReplayState());
    case "choose_capture_destination":
      if (config.chooseCaptureDestinationError !== undefined) {
        throw config.chooseCaptureDestinationError;
      }
      if (typeof config.chooseCaptureDestination === "function") {
        return await config.chooseCaptureDestination();
      }
      return config.captureDestination ?? null;
    case "start_interaction_session":
    case "pause_interaction_session":
    case "resume_interaction_session":
    case "stop_interaction_session":
    case "export_interaction_session":
    case "discard_interaction_session":
      return maybeInvoke(config, command, args, config.interactionState ?? idleInteractionState());
    case "choose_review_bundle":
      return null;
    case "open_review_exported":
      if (typeof config.openReviewExported === "function") {
        return await config.openReviewExported();
      }
      if (!config.exportedBundle) {
        throw "No hay ningún paquete exportado disponible para revisar en esta ejecución.";
      }
      return clone(config.exportedBundle);
    case "load_review_screenshot":
      return { dataUrl: config.pngDataUrl, width: 2, height: 2, sha256: "0".repeat(64), integrity: "verified" };
    case "save_review":
      return clone(args.review);
    case "close_review_bundle":
    case "cancel_analysis":
      return null;
    default:
      throw `Comando nativo no simulado en la prueba retroactiva: ${command}`;
  }
}
