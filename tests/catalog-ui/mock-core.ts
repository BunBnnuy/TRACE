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
    case "get_replay_state":
      return clone(config.replayState ?? idleReplayState());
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
    case "choose_incident_destination":
      return config.chooseIncidentDestination
        ? clone(config.chooseIncidentDestination)
        : null;
    case "export_incident":
      if (typeof config.exportIncident === "function") {
        return await config.exportIncident(args);
      }
      throw { code: "incident_export_failed" };
    case "open_analysis_package":
      if (typeof config.openAnalysisPackage === "function") {
        return await config.openAnalysisPackage(args);
      }
      return {
        session_id: String((args as any)?.token ?? "").replace(
          /^analysis-package-test-/,
          "",
        ),
        contract_version: "0.3",
        screenshots: [],
        log_entries: [],
      };
    case "get_analysis_providers":
      return typeof config.analysisProviders === "function"
        ? await config.analysisProviders()
        : clone(config.analysisProviders ?? []);
    case "prepare_analysis_preview":
      throw { code: "analysis_preview_missing" };
    case "run_analysis":
      throw { code: "analysis_provider_unavailable" };
    case "cancel_analysis":
      return null;
    case "save_analysis_report":
      throw { code: "analysis_report_missing" };
    case "open_reproduction_plan":
      if (typeof config.openReproductionPlan === "function") {
        return await config.openReproductionPlan(args);
      }
      throw { code: "reproduction_task_failed" };
    case "save_reproduction_plan":
      if (typeof config.saveReproductionPlan === "function") {
        return await config.saveReproductionPlan(args);
      }
      throw { code: "reproduction_task_failed" };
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
