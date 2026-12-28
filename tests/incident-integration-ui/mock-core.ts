// Mock mínimo de @tauri-apps/api/core para probar la integración sin escritorio.
// Solo se usa desde el runner headless de tests/incident-integration-ui.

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
      if (!config.exportedBundle) {
        throw "No hay ningún paquete exportado disponible para revisar en esta ejecución.";
      }
      return clone(config.exportedBundle);
    case "load_review_screenshot":
      if (config.loadError) throw config.loadError;
      if (typeof config.loadScreenshot === "function") {
        return await config.loadScreenshot(args);
      }
      return { dataUrl: config.pngDataUrl };
    case "save_review":
      if (config.saveError) throw config.saveError;
      if (typeof config.saveReview === "function") {
        return await config.saveReview(args);
      }
      return clone((args as any)?.review);
    case "close_review_bundle":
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
    case "choose_log_sources":
      if (typeof config.chooseLogSources === "function") {
        return await config.chooseLogSources(args);
      }
      return config.logSourceSelection ? clone(config.logSourceSelection) : null;
    case "preview_application_logs":
      if (typeof config.previewLogs === "function") {
        return await config.previewLogs(args);
      }
      throw { code: "preview_not_found" };
    case "discard_application_log_preview":
    case "discard_log_source_selection":
      return null;
    case "save_application_log_entries":
      if (typeof config.saveLogs === "function") {
        return await config.saveLogs(args);
      }
      throw { code: "saved_logs_write_failed" };
    case "open_saved_application_logs":
      if (typeof config.openSavedLogs === "function") {
        return await config.openSavedLogs(args);
      }
      return config.savedLogs ? clone(config.savedLogs) : null;
    case "open_analysis_package":
      if (config.openAnalysisError !== undefined) throw config.openAnalysisError;
      if (typeof config.openAnalysisPackage === "function") {
        return await config.openAnalysisPackage(args);
      }
      if (config.analysisCatalog) return clone(config.analysisCatalog);
      return {
        session_id: String((args as any)?.token ?? "").replace(/^analysis-package-test-/, ""),
        contract_version: "0.2",
        screenshots: [],
        log_entries: [],
      };
    case "get_analysis_providers":
      if (config.providersError !== undefined) throw config.providersError;
      if (typeof config.analysisProviders === "function") {
        return await config.analysisProviders();
      }
      return clone(
        config.providers ?? [
          {
            id: "claude_code",
            name: "Claude Code",
            description: "Proveedor externo simulado para la prueba.",
            externalProcessing: true,
            available: false,
            unavailableReason: "claude_not_detected",
          },
        ],
      );
    case "prepare_analysis_preview":
      if (typeof config.prepareAnalysis === "function") {
        return await config.prepareAnalysis(args);
      }
      throw { code: "analysis_preview_missing" };
    case "run_analysis":
      if (typeof config.runAnalysis === "function") {
        return await config.runAnalysis(args);
      }
      throw { code: "analysis_provider_unavailable" };
    case "cancel_analysis":
      if (typeof config.cancelAnalysis === "function") {
        return await config.cancelAnalysis(args);
      }
      return null;
    case "save_analysis_report":
      if (typeof config.saveAnalysis === "function") {
        return await config.saveAnalysis(args);
      }
      throw { code: "analysis_report_missing" };
    default:
      throw `Comando nativo no simulado en la prueba de integración: ${command}`;
  }
}
