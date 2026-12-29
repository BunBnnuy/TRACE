import { createRoot, type Root } from "react-dom/client";
import App from "../../src/App";
import { APP_VERSION } from "../../src/config";
import "../../src/styles.css";

const w = window as any;

const results: { passed: number; failed: number; errors: string[]; completed: string[] } = {
  passed: 0,
  failed: 0,
  errors: [],
  completed: [],
};

function assert(condition: unknown, message: string): asserts condition {
  if (!condition) throw new Error(message);
}

function assertEqual<T>(actual: T, expected: T, message: string): void {
  if (actual !== expected) {
    throw new Error(`${message}: se esperaba ${JSON.stringify(expected)} y se obtuvo ${JSON.stringify(actual)}`);
  }
}

function tick(ms = 0): Promise<void> {
  return new Promise((resolve) => window.setTimeout(resolve, ms));
}

function normalize(text: string | null | undefined): string {
  return (text ?? "").replace(/\s+/g, " ").trim();
}

function sidebarVersionText(): string {
  return normalize(document.querySelector(".sidebar__footer span:first-child")?.textContent);
}

function statusVersionText(): string {
  return normalize(document.querySelector(".statusbar__right")?.textContent);
}

async function waitFor<T>(
  predicate: () => T | null | undefined | false,
  message: string,
  timeoutMs = 6000,
): Promise<T> {
  const started = Date.now();
  for (;;) {
    const value = predicate();
    if (value) return value;
    if (Date.now() - started > timeoutMs) {
      throw new Error(
        `Tiempo de espera agotado: ${message}. Sidebar="${sidebarVersionText()}" Status="${statusVersionText()}"`,
      );
    }
    await tick(20);
  }
}

function resetMock(config: Record<string, unknown>): void {
  w.__TRACE_MOCK__ = { ...config };
  w.__TRACE_CALLS__ = [];
  w.__TRACE_VERSION_CALLS__ = [];
  w.__TRACE_CLOSE_HANDLER__ = null;
}

async function mountApp(rootElement: HTMLElement): Promise<Root> {
  const root = createRoot(rootElement);
  root.render(<App />);
  await waitFor(
    () => Boolean(document.querySelector(".sidebar__footer") && document.querySelector(".statusbar__right")),
    "montaje de Sidebar y StatusBar",
  );
  return root;
}

async function dispose(root: Root | null, rootElement: HTMLElement): Promise<void> {
  if (root) {
    try {
      root.unmount();
    } catch {
      // El root ya podía estar desmontado.
    }
  }
  rootElement.innerHTML = "";
  await tick(20);
}

async function testRuntimeVersionWinsOverPublicFallback(): Promise<void> {
  const rootElement = document.getElementById("root");
  assert(rootElement, "contenedor raíz de la prueba");
  resetMock({ isTauri: true, appVersion: "0.1.1" });
  let root: Root | null = null;
  try {
    assertEqual(APP_VERSION, "0.1.0", "el build normal debe seguir siendo 0.1.0");
    root = await mountApp(rootElement);
    await waitFor(
      () =>
        sidebarVersionText() === "TRACE 0.1.1" &&
        statusVersionText() === "TRACE 0.1.1 · Windows",
      "la UI debe mostrar la versión 0.1.1 de getVersion",
    );
    assertEqual(sidebarVersionText(), "TRACE 0.1.1", "versión de la barra lateral");
    assertEqual(statusVersionText(), "TRACE 0.1.1 · Windows", "versión de la barra de estado");
    assert(!sidebarVersionText().includes("0.1.0"), "la barra lateral no debe conservar el hardcode 0.1.0");
    assert(!statusVersionText().includes("0.1.0"), "la barra de estado no debe conservar el hardcode 0.1.0");
    assertEqual(
      (w.__TRACE_VERSION_CALLS__ ?? []).length,
      1,
      "getVersion se debe consultar una vez al montar",
    );
  } finally {
    await dispose(root, rootElement);
  }
}

async function testWebHeadlessFallbackWithoutCallingTauri(): Promise<void> {
  const rootElement = document.getElementById("root");
  assert(rootElement, "contenedor raíz de la prueba");
  resetMock({ isTauri: false, appVersion: "9.9.9" });
  let root: Root | null = null;
  try {
    root = await mountApp(rootElement);
    await tick(120);
    assertEqual(sidebarVersionText(), "TRACE 0.1.0", "fallback web en barra lateral");
    assertEqual(statusVersionText(), "TRACE 0.1.0 · Windows", "fallback web en barra de estado");
    assertEqual(
      (w.__TRACE_VERSION_CALLS__ ?? []).length,
      0,
      "en web/headless no se debe invocar getVersion de Tauri",
    );
    assert(!statusVersionText().includes("9.9.9"), "no se debe mostrar una versión no consultada");
  } finally {
    await dispose(root, rootElement);
  }
}

async function testFallbackWhenGetVersionFailsOrIsEmpty(): Promise<void> {
  const rootElement = document.getElementById("root");
  assert(rootElement, "contenedor raíz de la prueba");
  let root: Root | null = null;
  try {
    resetMock({ isTauri: true, appVersionError: true });
    root = await mountApp(rootElement);
    await waitFor(() => (w.__TRACE_VERSION_CALLS__ ?? []).length === 1, "llamada a getVersion con error");
    await tick(80);
    assertEqual(sidebarVersionText(), "TRACE 0.1.0", "fallback ante error de getVersion en sidebar");
    assertEqual(statusVersionText(), "TRACE 0.1.0 · Windows", "fallback ante error de getVersion en status");
    await dispose(root, rootElement);
    root = null;

    resetMock({ isTauri: true, appVersion: "   " });
    root = await mountApp(rootElement);
    await waitFor(() => (w.__TRACE_VERSION_CALLS__ ?? []).length === 1, "llamada a getVersion vacía");
    await tick(80);
    assertEqual(sidebarVersionText(), "TRACE 0.1.0", "fallback ante versión vacía en sidebar");
    assertEqual(statusVersionText(), "TRACE 0.1.0 · Windows", "fallback ante versión vacía en status");
    await dispose(root, rootElement);
    root = null;

    resetMock({ isTauri: true, appVersion: null });
    root = await mountApp(rootElement);
    await waitFor(() => (w.__TRACE_VERSION_CALLS__ ?? []).length === 1, "llamada a getVersion no textual");
    await tick(80);
    assertEqual(sidebarVersionText(), "TRACE 0.1.0", "fallback ante versión no textual en sidebar");
    assertEqual(statusVersionText(), "TRACE 0.1.0 · Windows", "fallback ante versión no textual en status");
  } finally {
    await dispose(root, rootElement);
  }
}

async function testFallbackTransitionsToRuntimeVersion(): Promise<void> {
  const rootElement = document.getElementById("root");
  assert(rootElement, "contenedor raíz de la prueba");
  let resolveVersion!: (value: string) => void;
  const pending = new Promise<string>((resolve) => {
    resolveVersion = resolve;
  });
  resetMock({ isTauri: true, appVersion: () => pending });
  let root: Root | null = null;
  try {
    root = await mountApp(rootElement);
    assertEqual(sidebarVersionText(), "TRACE 0.1.0", "fallback inicial en sidebar");
    assertEqual(statusVersionText(), "TRACE 0.1.0 · Windows", "fallback inicial en status");
    assertEqual(
      (w.__TRACE_VERSION_CALLS__ ?? []).length,
      1,
      "getVersion inicia una única consulta al montar",
    );
    resolveVersion("0.1.1");
    await waitFor(
      () =>
        sidebarVersionText() === "TRACE 0.1.1" &&
        statusVersionText() === "TRACE 0.1.1 · Windows",
      "actualización de la UI al resolver getVersion",
    );
  } finally {
    await dispose(root, rootElement);
  }
}

async function runTest(name: string, test: () => Promise<void>): Promise<void> {
  try {
    await test();
    results.passed += 1;
    results.completed.push(name);
  } catch (error) {
    results.failed += 1;
    const message = error instanceof Error ? error.message : String(error);
    results.errors.push(`${name}: ${message}`);
  }
}

async function main(): Promise<void> {
  await runTest(
    "getVersion 0.1.1 manda sobre el build normal 0.1.0",
    testRuntimeVersionWinsOverPublicFallback,
  );
  await runTest("Fallback web/headless sin invocar Tauri", testWebHeadlessFallbackWithoutCallingTauri);
  await runTest(
    "Fallback ante error, vacío o valor no textual de getVersion",
    testFallbackWhenGetVersionFailsOrIsEmpty,
  );
  await runTest("Fallback inicial y transición a la versión en ejecución", testFallbackTransitionsToRuntimeVersion);

  const encoded = btoa(
    Array.from(new TextEncoder().encode(JSON.stringify(results)))
      .map((byte) => String.fromCharCode(byte))
      .join(""),
  );
  const output = document.getElementById("test-results");
  if (output) output.textContent = encoded;
}

void main();
