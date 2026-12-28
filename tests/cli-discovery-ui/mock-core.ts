// Mock mínimo de @tauri-apps/api/core para la prueba headless de Configuración.
// Solo se usa desde tests/cli-discovery-ui/run-cli-discovery-ui-tests.mjs.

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

export async function invoke(command: string, args?: unknown): Promise<unknown> {
  const calls = ((window as any).__TRACE_CALLS__ ??= []);
  calls.push({ command, args: clone(args) });
  const config = ((window as any).__TRACE_MOCK__ ??= {});

  switch (command) {
    case "list_windows":
      return [];
    case "get_interaction_session_state":
      return clone(config.interactionState ?? idleInteractionState());
    case "discover_cli_tools":
      if (typeof config.discover === "function") {
        return await config.discover(args);
      }
      if (config.discoverError !== undefined) {
        throw config.discoverError;
      }
      return clone(config.discoverReport);
    case "choose_cli_locations":
      if (config.chooseError !== undefined) {
        throw config.chooseError;
      }
      if (typeof config.choose === "function") {
        return await config.choose(args);
      }
      return clone(config.chooseResult ?? null);
    case "clear_cli_locations":
      if (config.clearError !== undefined) {
        throw config.clearError;
      }
      if (typeof config.clear === "function") {
        return await config.clear(args);
      }
      return clone(config.clearResult ?? { count: 0 });
    default:
      throw `Comando nativo no simulado en la prueba de UI: ${command}`;
  }
}
