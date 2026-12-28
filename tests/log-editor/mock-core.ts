// Mock mínimo de @tauri-apps/api/core para la integración de logs sin escritorio.
// Solo lo usa tests/log-editor/run-log-editor-tests.mjs mediante alias de Vite.

export function isTauri(): boolean {
  return true;
}

function clone<T>(value: T): T {
  return value === undefined
    ? value
    : (JSON.parse(JSON.stringify(value)) as T);
}

interface MockWindow extends Window {
  __LOG_EDITOR_CALLS__?: Array<{ command: string; args: unknown }>;
  __LOG_EDITOR_MOCK__?: Record<
    string,
    unknown | ((args: unknown) => unknown | Promise<unknown>)
  >;
}

export async function invoke(command: string, args?: unknown): Promise<unknown> {
  const mockWindow = window as MockWindow;
  const calls = (mockWindow.__LOG_EDITOR_CALLS__ ??= []);
  calls.push({ command, args: clone(args) });
  const handlers = (mockWindow.__LOG_EDITOR_MOCK__ ??= {});
  const handler = handlers[command];
  if (handler === undefined) {
    throw { code: "logs_operation_failed" };
  }
  if (typeof handler === "function") {
    return await handler(clone(args));
  }
  return clone(handler);
}
