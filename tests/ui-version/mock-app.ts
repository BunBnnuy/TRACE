// Mock de @tauri-apps/api/app para la regresión de versión en UI.
// Solo se usa desde tests/ui-version/run-ui-version-tests.mjs (Vite lo sustituye por alias).

export async function getVersion(): Promise<string> {
  const w = window as any;
  const config = (w.__TRACE_MOCK__ ??= {});
  const calls = (w.__TRACE_VERSION_CALLS__ ??= []);
  calls.push({ at: Date.now() });

  if (config.appVersionError) {
    throw config.appVersionError === true
      ? new Error("getVersion no disponible en la prueba")
      : config.appVersionError;
  }
  if (typeof config.appVersion === "function") {
    return await config.appVersion();
  }
  if (config.appVersion !== undefined) {
    return config.appVersion;
  }
  return "0.1.0";
}
