// Mock de @tauri-apps/api/window para la prueba headless sin escritorio.
export function getCurrentWindow() {
  return {
    async onCloseRequested(handler: (event: unknown) => void) {
      (window as any).__TRACE_CLOSE_HANDLER__ = handler;
      return () => {
        if ((window as any).__TRACE_CLOSE_HANDLER__ === handler) {
          (window as any).__TRACE_CLOSE_HANDLER__ = null;
        }
      };
    },
  };
}
