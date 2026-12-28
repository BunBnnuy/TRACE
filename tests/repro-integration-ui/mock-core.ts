// Mock mínimo de @tauri-apps/api/core para la prueba headless del plan de reproducción.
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

function clone(value: unknown): unknown {
  return value === undefined ? undefined : JSON.parse(JSON.stringify(value));
}

function sessionFromToken(token: unknown): string {
  return typeof token === "string" ? token.replace(/^analysis-package-test-/, "") : "";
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
    case "choose_review_bundle":
      if (config.chooseError) throw config.chooseError;
      if (typeof config.chooseHandler === "function") {
        return await config.chooseHandler();
      }
      return config.chooseBundle ? clone(config.chooseBundle) : null;
    case "open_review_exported":
      if (config.exportedError) throw config.exportedError;
      if (!config.exportedBundle) throw "No hay paquete exportado.";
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
      return clone((args as any)?.review);
    case "close_review_bundle":
      if (typeof config.closeReview === "function") {
        return await config.closeReview(args);
      }
      return null;
    case "choose_incident_destination":
      if (config.chooseIncidentError) throw config.chooseIncidentError;
      if (typeof config.chooseIncidentDestination === "function") {
        return await config.chooseIncidentDestination(args);
      }
      return config.incidentDestination ? clone(config.incidentDestination) : null;
    case "export_incident":
      if (config.exportIncidentError) throw config.exportIncidentError;
      if (typeof config.exportIncident === "function") {
        return await config.exportIncident(args);
      }
      return clone(config.incidentResult);
    case "open_saved_application_logs":
      if (typeof config.openSavedLogs === "function") {
        return await config.openSavedLogs(args);
      }
      return config.savedLogs ? clone(config.savedLogs) : null;
    case "choose_log_sources":
    case "preview_application_logs":
      if (typeof config.previewLogs === "function") {
        return await config.previewLogs(args);
      }
      return null;
    case "discard_application_log_preview":
    case "discard_log_source_selection":
      return null;
    case "save_application_log_entries":
      if (typeof config.saveLogs === "function") {
        return await config.saveLogs(args);
      }
      throw { code: "saved_logs_write_failed" };
    case "open_analysis_package":
      if (typeof config.openAnalysisPackage === "function") {
        return await config.openAnalysisPackage(args);
      }
      return {
        session_id: sessionFromToken((args as any)?.token),
        contract_version: "0.3",
        screenshots: [],
        log_entries: [],
      };
    case "get_analysis_providers":
      return [];
    case "prepare_analysis_preview":
    case "run_analysis":
    case "save_analysis_report":
    case "cancel_analysis":
      throw { code: "analysis_provider_unavailable" };
    case "open_reproduction_plan":
      if (config.openReproductionError !== undefined) throw config.openReproductionError;
      if (typeof config.openReproductionPlan === "function") {
        return await config.openReproductionPlan(args);
      }
      return clone(config.reproductionPlan);
    case "save_reproduction_plan":
      if (config.saveReproductionError !== undefined) throw config.saveReproductionError;
      if (typeof config.saveReproductionPlan === "function") {
        return await config.saveReproductionPlan(args);
      }
      return clone(config.publishedReproductionPlan);
    case "discover_cli_tools":
    case "choose_cli_locations":
    case "clear_cli_locations":
      return null;
    default:
      throw `Comando nativo no simulado en la prueba del plan de reproducción: ${command}`;
  }
}
