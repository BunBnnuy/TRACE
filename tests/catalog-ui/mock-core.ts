// Mock mínimo de @tauri-apps/api/core para la prueba headless del catálogo.
// Solo se usa desde tests/catalog-ui/run-catalog-ui-tests.mjs.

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

function clone(value: unknown) {
  return value === undefined ? undefined : JSON.parse(JSON.stringify(value));
}

export async function invoke(command: string, args?: unknown) {
  const w = window as any;
  const calls = (w.__TRACE_CALLS__ ??= []);
  calls.push({ command, args: clone(args) });
  const config = (w.__TRACE_MOCK__ ??= {});

  if (config.backend && command.includes("catalog")) {
    return await config.backend.handle(command, args);
  }

  switch (command) {
    case "list_windows":
      return [];
    case "get_interaction_session_state":
      return clone(config.interactionState ?? idleInteractionState());
    case "choose_review_bundle":
      if (config.chooseError) throw config.chooseError;
      return config.chooseBundle ? clone(config.chooseBundle) : null;
    case "open_review_exported":
      if (config.exportedError) throw config.exportedError;
      if (!config.exportedBundle) {
        throw "No hay ningún paquete exportado disponible para revisar en esta ejecución.";
      }
      return clone(config.exportedBundle);
    case "load_review_screenshot":
      if (typeof config.loadScreenshot === "function") {
        return await config.loadScreenshot(args);
      }
      return { dataUrl: config.pngDataUrl };
    case "save_review":
      if (typeof config.saveReview === "function") {
        return await config.saveReview(args);
      }
      return (args as any).review;
    case "close_review_bundle":
      return null;
    case "choose_log_sources":
      return config.logSourceSelection ? clone(config.logSourceSelection) : null;
    case "preview_application_logs":
      throw { code: "preview_not_found" };
    case "discard_application_log_preview":
    case "discard_log_source_selection":
      return null;
    case "save_application_log_entries":
      throw { code: "saved_logs_write_failed" };
    case "open_saved_application_logs":
      return config.savedLogs ? clone(config.savedLogs) : null;
    case "discover_cli_tools":
      return config.discoverReport ? clone(config.discoverReport) : null;
    case "choose_cli_locations":
      return config.chooseLocationsResult ? clone(config.chooseLocationsResult) : null;
    case "clear_cli_locations":
      return { count: 0 };
    default:
      throw `Comando nativo no simulado en la prueba de UI del catálogo: ${command}`;
  }
}
