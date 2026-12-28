// Mock de @tauri-apps/api/window para la prueba de UI sin escritorio.
export function getCurrentWindow() {
  return {
    async onCloseRequested(handler) {
      window.__TRACE_CLOSE_HANDLER__ = handler;
      return () => {
        if (window.__TRACE_CLOSE_HANDLER__ === handler) {
          window.__TRACE_CLOSE_HANDLER__ = null;
        }
      };
    },
  };
}
