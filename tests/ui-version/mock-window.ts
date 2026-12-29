// Mock de @tauri-apps/api/window para la regresión de versión en UI.
export function getCurrentWindow() {
  return {
    async onCloseRequested(handler: (event: { preventDefault: () => void }) => void) {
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
