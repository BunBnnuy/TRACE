// Mock de @tauri-apps/api/window para la prueba headless sin escritorio.
export function getCurrentWindow() {
  return {
    async onCloseRequested(handler: (event: unknown) => void) {
      const w = window as any;
      w.__TRACE_CLOSE_HANDLER__ = handler;
      return () => {
        if (w.__TRACE_CLOSE_HANDLER__ === handler) {
          w.__TRACE_CLOSE_HANDLER__ = null;
        }
      };
    },
  };
}
