import type { ReactNode } from "react";
import { flushSync } from "react-dom";
import { createRoot, type Root } from "react-dom/client";
import { LogReviewPanel } from "../../src/components/LogReviewPanel";
import { ReviewPage } from "../../src/components/ReviewPage";
import type {
  LogPreview,
  LogPreviewQuery,
  SavedApplicationLogs,
} from "../../src/features/logs";
import {
  chooseLogSources,
  discardApplicationLogPreview,
  LogsBridgeError,
  openSavedApplicationLogs,
  previewApplicationLogs,
  saveApplicationLogEntries,
} from "../../src/lib/logs";
import type { OpenedReviewBundle } from "../../src/lib/review";
import { createExactPreview, createProximityPreview } from "../log-preview/fixtures";
import {
  createV02Session,
  createV03Session,
  SYNTHETIC_SESSION_ID,
} from "../review/fixtures";

const w = window as any;
const TOKEN = "review-test-token-1";

interface TestResults {
  passed: number;
  failed: number;
  errors: string[];
  completed: string[];
}

const results: TestResults = { passed: 0, failed: 0, errors: [], completed: [] };

function assert(condition: unknown, message: string): asserts condition {
  if (!condition) throw new Error(message);
}

function assertEqual(actual: unknown, expected: unknown, message: string): void {
  const actualJson = JSON.stringify(actual);
  const expectedJson = JSON.stringify(expected);
  if (actualJson !== expectedJson) {
    throw new Error(`${message}: esperado ${expectedJson}, recibido ${actualJson}`);
  }
}

function assertIncludes(haystack: string, needle: string, message: string): void {
  if (!haystack.includes(needle)) {
    throw new Error(`${message}: no se encontró ${JSON.stringify(needle)}`);
  }
}

function assertNotIncludes(haystack: string, needle: string, message: string): void {
  if (haystack.includes(needle)) {
    throw new Error(`${message}: no debería contener ${JSON.stringify(needle)}`);
  }
}

function normalize(text: string | null | undefined): string {
  return (text ?? "").replace(/\s+/g, " ").trim();
}

function tick(ms = 0): Promise<void> {
  return new Promise((resolve) => window.setTimeout(resolve, ms));
}

async function waitFor<T>(
  predicate: () => T | null | undefined | false,
  message: string,
  timeoutMs = 5000,
): Promise<T> {
  const started = Date.now();
  for (let attempts = 0; ; attempts += 1) {
    const value = predicate();
    if (value) return value;
    if (attempts > 300 || Date.now() - started > timeoutMs) {
      const visible = normalize(document.querySelector(".review-page")?.textContent).slice(0, 520);
      const commands = (w.__LOG_EDITOR_CALLS__ ?? [])
        .map((call: { command: string }) => call.command)
        .join(",");
      throw new Error(
        `Tiempo de espera agotado: ${message}. Visible: ${visible}. Llamadas: ${commands}`,
      );
    }
    await tick(5);
  }
}

function visibleText(container: HTMLElement): string {
  return normalize(container.textContent);
}

function calls(): Array<{ command: string; args: any }> {
  return w.__LOG_EDITOR_CALLS__ ?? [];
}

function callsOf(command: string): Array<{ command: string; args: any }> {
  return calls().filter((call) => call.command === command);
}

function setMock(handlers: Record<string, unknown>): void {
  w.__LOG_EDITOR_MOCK__ = handlers;
  w.__LOG_EDITOR_CALLS__ = [];
}

function clone<T>(value: T): T {
  return JSON.parse(JSON.stringify(value)) as T;
}

function opaquePreview(
  base: LogPreview,
  sessionId: string,
  prefix: string,
): LogPreview {
  const preview = clone(base);
  preview.session_id = sessionId;
  const mapping = new Map<string, string>();
  preview.entries = preview.entries.map((entry, index) => {
    const id = `${prefix}-${index + 1}`;
    mapping.set(entry.entry_id, id);
    return { ...entry, entry_id: id };
  });
  preview.uncertainties = preview.uncertainties.map((uncertainty) => {
    if (!uncertainty.entry_id || !mapping.has(uncertainty.entry_id)) return uncertainty;
    return { ...uncertainty, entry_id: mapping.get(uncertainty.entry_id) };
  });
  return preview;
}

type PreviewQueryInput = {
  sessionId: string;
  minimumLevel: LogPreviewQuery["minimumLevel"];
  proximityWindowMs?: number;
  selectionId?: string;
};

function previewForQuery(
  base: LogPreview,
  query: PreviewQueryInput,
  prefix: string,
): LogPreview {
  const preview = opaquePreview(base, query.sessionId, prefix);
  preview.policy.filters.minimum_level = query.minimumLevel;
  if (query.proximityWindowMs === undefined) {
    delete preview.policy.proximity_window_ms;
  } else {
    preview.policy.proximity_window_ms = query.proximityWindowMs;
  }
  return preview;
}

function makeSaved(
  preview: LogPreview,
  entries: LogPreview["entries"],
): SavedApplicationLogs {
  return {
    savedVersion: "1",
    sessionId: preview.session_id,
    policy: clone(preview.policy),
    entries: clone(entries),
  };
}

function findButton(scope: ParentNode, text: string): HTMLButtonElement | null {
  return (
    Array.from(scope.querySelectorAll("button")).find((button) =>
      normalize(button.textContent).includes(text),
    ) ?? null
  );
}

async function clickButton(scope: ParentNode, text: string): Promise<void> {
  const found = await waitFor(
    () => {
      const candidate = findButton(scope, text);
      return candidate && !candidate.disabled ? candidate : null;
    },
    `botón habilitado «${text}»`,
  );
  found.click();
  await tick(20);
}

function findLabelControl<T extends HTMLElement>(scope: ParentNode, labelText: string): T {
  const labels = Array.from(scope.querySelectorAll("label"));
  for (const label of labels) {
    if (!normalize(label.textContent).includes(labelText)) continue;
    if (label.htmlFor) {
      const target = scope.querySelector<HTMLElement>(`#${CSS.escape(label.htmlFor)}`);
      if (target) return target as T;
    }
    const nested = label.querySelector<HTMLElement>("input, select, textarea");
    if (nested) return nested as T;
  }
  throw new Error(`No se encontró el control de la etiqueta «${labelText}».`);
}

function setInputValue(element: HTMLInputElement, value: string): void {
  const setter = Object.getOwnPropertyDescriptor(HTMLInputElement.prototype, "value")?.set;
  flushSync(() => {
    setter?.call(element, value);
    element.dispatchEvent(new Event("input", { bubbles: true }));
    element.dispatchEvent(new Event("change", { bubbles: true }));
  });
}

function selectOption(element: HTMLSelectElement, value: string): void {
  const setter = Object.getOwnPropertyDescriptor(HTMLSelectElement.prototype, "value")?.set;
  flushSync(() => {
    setter?.call(element, value);
    element.dispatchEvent(new Event("change", { bubbles: true }));
  });
}

function entryCheckbox(container: ParentNode, entryId: string): HTMLInputElement {
  const checkbox = container.querySelector<HTMLInputElement>(
    `input[aria-label="Adjuntar entrada ${entryId}"]`,
  );
  if (!checkbox) throw new Error(`No se encontró la casilla de ${entryId}.`);
  return checkbox;
}

function savedSection(container: ParentNode): HTMLElement {
  const section = container.querySelector<HTMLElement>(".trace-logs-review__saved");
  if (!section) throw new Error("No se encontró la sección de entradas guardadas.");
  return section;
}

function makeBundle(version: "0.2" | "0.3", token = TOKEN): OpenedReviewBundle {
  const session = version === "0.2" ? createV02Session() : createV03Session();
  return {
    token,
    bundleName: `paquete-sintetico-${version}`,
    contractVersion: version,
    sessionId: session.session_id,
    session: session as unknown as OpenedReviewBundle["session"],
    review: null,
  };
}

function deferred<T>() {
  let resolve!: (value: T) => void;
  let reject!: (reason: unknown) => void;
  const promise = new Promise<T>((res, rej) => {
    resolve = res;
    reject = rej;
  });
  return { promise, resolve, reject };
}

interface TestContext {
  container: HTMLElement;
  render: (node: ReactNode) => void;
  unmount: () => Promise<void>;
}

async function runTest(name: string, test: (context: TestContext) => Promise<void>): Promise<void> {
  const container = document.createElement("div");
  const host = document.getElementById("app");
  if (!host) throw new Error("No se encontró el contenedor de pruebas.");
  host.appendChild(container);
  const root: Root = createRoot(container);
  let unmounted = false;
  const unmount = async () => {
    if (unmounted) return;
    unmounted = true;
    root.unmount();
    await tick(30);
  };
  const render = (node: ReactNode) => {
    flushSync(() => {
      root.render(node);
    });
  };
  const originalConfirm = window.confirm;
  try {
    await test({ container, render, unmount });
    results.passed += 1;
    results.completed.push(name);
  } catch (error) {
    results.failed += 1;
    results.errors.push(
      `${name}: ${error instanceof Error ? error.message : String(error)}`,
    );
  } finally {
    window.confirm = originalConfirm;
    try {
      await unmount();
    } catch {
      // La raíz pudo desmontarse ya durante la prueba.
    }
    container.remove();
  }
}

function renderReviewPage(
  render: (node: ReactNode) => void,
  bundle: OpenedReviewBundle,
  onDirtyChange: (dirty: boolean) => void = () => undefined,
): void {
  render(
    <ReviewPage
      bundle={bundle}
      savedReview={null}
      isOpening={false}
      errorMessage={null}
      onOpenLocal={() => undefined}
      onDirtyChange={onDirtyChange}
      loadScreenshot={() => null}
      onPersistReview={() => undefined}
    />,
  );
}

function encodeBase64(text: string): string {
  const bytes = new TextEncoder().encode(text);
  let binary = "";
  for (const byte of bytes) binary += String.fromCharCode(byte);
  return btoa(binary);
}

async function runAll(): Promise<void> {
  await runTest("el puente valida contratos, argumentos y errores sin filtrar rutas", async () => {
    const sessionId = SYNTHETIC_SESSION_ID;
    const token = "review-bridge-1";
    const exactForQuery = (query: PreviewQueryInput) =>
      previewForQuery(createExactPreview(), query, "entry");

    setMock({
      choose_log_sources: { selectionId: "selection-bridge-1", count: 2 },
      preview_application_logs: (args: any) => {
        assertEqual(
          Object.keys(args.request).sort(),
          ["minimumLevel", "proximityWindowMs", "selectionId", "sessionId"],
          "request de vista previa en camelCase",
        );
        return {
          previewId: "preview-bridge-1",
          preview: exactForQuery({
            sessionId: args.request.sessionId,
            selectionId: args.request.selectionId,
            minimumLevel: args.request.minimumLevel,
            proximityWindowMs: args.request.proximityWindowMs,
          }),
        };
      },
      open_saved_application_logs: () => {
        const preview = exactForQuery({
          sessionId,
          minimumLevel: "info",
        });
        return makeSaved(preview, [preview.entries[0]]);
      },
      discard_application_log_preview: null,
    });

    const selection = await chooseLogSources(token, sessionId);
    assertEqual(selection, { selectionId: "selection-bridge-1", count: 2 }, "selección opaca");
    assertEqual(
      Object.keys(calls()[0].args).sort(),
      ["sessionId", "token"],
      "argumentos del selector",
    );

    const previewResult = await previewApplicationLogs(token, {
      sessionId,
      selectionId: "selection-bridge-1",
      minimumLevel: "warning",
      proximityWindowMs: 180,
    });
    assertEqual(previewResult.previewId, "preview-bridge-1", "id opaco de vista previa");
    assertEqual(
      callsOf("preview_application_logs")[0].args.request,
      {
        sessionId,
        selectionId: "selection-bridge-1",
        minimumLevel: "warning",
        proximityWindowMs: 180,
      },
      "petición de vista previa exacta",
    );

    const saved = await openSavedApplicationLogs(token, sessionId);
    assert(saved && saved.entries.length === 1, "reabre una entrada guardada válida");
    assertEqual(
      Object.keys(callsOf("open_saved_application_logs")[0].args).sort(),
      ["sessionId", "token"],
      "argumentos de reapertura",
    );

    await discardApplicationLogPreview(token, sessionId, "preview-bridge-1");
    assertEqual(
      Object.keys(callsOf("discard_application_log_preview")[0].args).sort(),
      ["previewId", "sessionId", "token"],
      "argumentos de descarte de vista previa",
    );

    w.__LOG_EDITOR_MOCK__.choose_log_sources = {
      selectionId: "selection-bridge-1",
      count: 1,
      paths: ["C:\\secreto\\app.log"],
    };
    let invalidSelection: unknown = null;
    try {
      await chooseLogSources(token, sessionId);
    } catch (error) {
      invalidSelection = error;
    }
    assert(
      invalidSelection instanceof LogsBridgeError &&
        invalidSelection.code === "invalid_selection_response",
      "rechaza selección con campos de ruta",
    );
    assertNotIncludes(
      (invalidSelection as Error).message,
      "secreto",
      "el error de selección no filtra la ruta",
    );

    w.__LOG_EDITOR_MOCK__.preview_application_logs = () => ({
      previewId: "preview-bridge-1",
      preview: exactForQuery({
        sessionId,
        minimumLevel: "info",
      }),
      extra: "C:\\secreto\\app.log",
    });
    let extraPreviewError: unknown = null;
    try {
      await previewApplicationLogs(token, {
        sessionId,
        selectionId: "selection-bridge-1",
        minimumLevel: "info",
      });
    } catch (error) {
      extraPreviewError = error;
    }
    assert(
      extraPreviewError instanceof LogsBridgeError &&
        extraPreviewError.code === "invalid_preview_response",
      "rechaza respuesta de vista previa con campos extra",
    );
    assertNotIncludes(
      (extraPreviewError as Error).message,
      "secreto",
      "el error de vista previa no filtra rutas",
    );

    w.__LOG_EDITOR_MOCK__.preview_application_logs = () => ({
      previewId: "preview-bridge-1",
      preview: previewForQuery(
        createExactPreview(),
        { sessionId: "otra-sesion-sintetica", minimumLevel: "info" },
        "entry",
      ),
    });
    let mismatchedSessionError: unknown = null;
    try {
      await previewApplicationLogs(token, {
        sessionId,
        selectionId: "selection-bridge-1",
        minimumLevel: "info",
      });
    } catch (error) {
      mismatchedSessionError = error;
    }
    assert(
      mismatchedSessionError instanceof LogsBridgeError &&
        mismatchedSessionError.code === "invalid_preview_response",
      "rechaza vista previa de otra sesión",
    );

    w.__LOG_EDITOR_MOCK__.preview_application_logs = () => {
      throw {
        code: "preview_not_found",
        message: "C:\\secreto\\app.log",
        path: "C:\\secreto",
      };
    };
    let codedError: unknown = null;
    try {
      await previewApplicationLogs(token, {
        sessionId,
        selectionId: "selection-bridge-1",
        minimumLevel: "info",
      });
    } catch (error) {
      codedError = error;
    }
    assert(
      codedError instanceof LogsBridgeError && codedError.code === "preview_not_found",
      "conserva solo el código estático del backend",
    );
    assertNotIncludes((codedError as Error).message, "secreto", "sin mensaje crudo");

    w.__LOG_EDITOR_MOCK__.preview_application_logs = () => {
      throw { code: "C:\\secreto", message: "C:\\secreto\\app.log" };
    };
    let unknownError: unknown = null;
    try {
      await previewApplicationLogs(token, {
        sessionId,
        selectionId: "selection-bridge-1",
        minimumLevel: "info",
      });
    } catch (error) {
      unknownError = error;
    }
    assert(
      unknownError instanceof LogsBridgeError &&
        unknownError.code === "logs_operation_failed",
      "normaliza códigos desconocidos",
    );
    assertNotIncludes((unknownError as Error).message, "secreto", "sin código crudo");

    const validSavedPreview = exactForQuery({ sessionId, minimumLevel: "info" });
    w.__LOG_EDITOR_MOCK__.open_saved_application_logs = () => ({
      savedVersion: "1",
      sessionId,
      policy: validSavedPreview.policy,
      entries: [{ ...validSavedPreview.entries[0], entry_id: "../secreto" }],
    });
    let invalidSavedError: unknown = null;
    try {
      await openSavedApplicationLogs(token, sessionId);
    } catch (error) {
      invalidSavedError = error;
    }
    assert(
      invalidSavedError instanceof LogsBridgeError &&
        invalidSavedError.code === "invalid_saved_logs_response",
      "rechaza entry_id con forma de ruta al reabrir",
    );
    assertNotIncludes(
      (invalidSavedError as Error).message,
      "secreto",
      "el error de logs guardados no filtra rutas",
    );

    const callsBeforeInvalidSave = calls().length;
    let invalidSaveRequest: unknown = null;
    try {
      await saveApplicationLogEntries(token, sessionId, "preview-bridge-1", ["../secreto"]);
    } catch (error) {
      invalidSaveRequest = error;
    }
    assert(
      invalidSaveRequest instanceof LogsBridgeError &&
        invalidSaveRequest.code === "invalid_logs_request",
      "rechaza IDs de entrada con forma de ruta antes de invocar",
    );
    assertEqual(calls().length, callsBeforeInvalidSave, "no invoca con IDs inválidos");
  });

  await runTest("ReviewPage v0.2 reabre y muestra las entradas guardadas en logs.json", async ({
    container,
    render,
  }) => {
    const bundle = makeBundle("0.2");
    const savedPreview = opaquePreview(
      createExactPreview(),
      bundle.sessionId,
      "entry-saved",
    );
    const savedEntries = [savedPreview.entries[0], savedPreview.entries[1]];
    const savedData = makeSaved(savedPreview, savedEntries);
    setMock({
      open_saved_application_logs: () => savedData,
    });
    renderReviewPage(render, bundle);
    await waitFor(
      () => visibleText(container).includes("Inicio de sesión sintética"),
      "entradas guardadas visibles en ReviewPage v0.2",
    );
    assert(container.querySelector(".trace-review"), "revisión de sesión presente");
    assertIncludes(container.textContent ?? "", "Revisión de logs de aplicación", "panel de logs");
    const saved = savedSection(container);
    assertEqual(
      saved.querySelectorAll(".trace-logs-review__entry").length,
      2,
      "dos entradas guardadas visibles",
    );
    assertIncludes(normalize(saved.textContent), "2 entradas guardadas", "conteo guardado");
    assertIncludes(normalize(saved.textContent), "Guardada", "insignia de entrada guardada");
    assertEqual(
      calls()
        .map((call) => call.command)
        .filter((command) => command !== "load_review_screenshot"),
      ["open_saved_application_logs"],
      "solo se reabre logs.json al montar el panel de logs",
    );
    assertEqual(
      callsOf("open_saved_application_logs")[0].args,
      { token: bundle.token, sessionId: bundle.sessionId },
      "reapertura con token y sesión opacos",
    );
    assertNotIncludes(visibleText(container), "C:\\", "sin rutas visibles");
  });

  await runTest("ReviewPage v0.3 integra el panel de logs aunque logs.json no exista", async ({
    container,
    render,
  }) => {
    const bundle = makeBundle("0.3", "review-test-token-3");
    setMock({
      open_saved_application_logs: null,
    });
    renderReviewPage(render, bundle);
    await waitFor(
      () => visibleText(container).includes("Todavía no hay ninguna selección guardada en logs.json."),
      "estado vacío de logs.json en ReviewPage v0.3",
    );
    const text = visibleText(container);
    assertIncludes(text, "Revisión de sesión", "revisión v0.3 presente");
    assertIncludes(text, "Elegir archivos de log", "selector de logs disponible");
    assertIncludes(text, "Reabrir logs.json", "acción de reapertura disponible");
    assertEqual(
      callsOf("open_saved_application_logs")[0].args.token,
      "review-test-token-3",
      "token de sesión v0.3",
    );
  });

  await runTest(
    "flujo real: selector, filtros, vista previa, selección explícita, guardado y reapertura",
    async ({ container, render }) => {
      let persistedSaved: SavedApplicationLogs | null = null;
      let previewCounter = 0;
      const storedPreviews = new Map<string, LogPreview>();
      setMock({
        open_saved_application_logs: () => persistedSaved,
        choose_log_sources: { selectionId: "selection-flow-1", count: 2 },
        preview_application_logs: (args: any) => {
          previewCounter += 1;
          const previewId = `preview-flow-${previewCounter}`;
          const preview = previewForQuery(
            createProximityPreview(),
            args.request,
            "entry",
          );
          storedPreviews.set(previewId, preview);
          return { previewId, preview };
        },
        save_application_log_entries: (args: any) => {
          const preview = storedPreviews.get(args.request.previewId);
          assert(preview, "la vista previa guardada debe existir");
          const chosen = new Set<string>(args.request.entryIds);
          const entries = preview.entries.filter((entry) => chosen.has(entry.entry_id));
          persistedSaved = makeSaved(preview, entries);
          return persistedSaved;
        },
        discard_application_log_preview: null,
        discard_log_source_selection: null,
      });
      const dirtyChanges: boolean[] = [];
      render(
        <LogReviewPanel
          token={TOKEN}
          sessionId={SYNTHETIC_SESSION_ID}
          onDirtyChange={(dirty) => dirtyChanges.push(dirty)}
        />,
      );
      await waitFor(
        () => visibleText(container).includes("Todavía no hay ninguna selección guardada"),
        "sin logs.json al inicio",
      );
      assertEqual(callsOf("open_saved_application_logs")[0].args, {
        token: TOKEN,
        sessionId: SYNTHETIC_SESSION_ID,
      }, "reapertura inicial");

      await clickButton(container, "Elegir archivos de log");
      await waitFor(
        () => visibleText(container).includes("2 archivos seleccionados"),
        "selección de dos archivos opacos",
      );
      assertEqual(
        callsOf("choose_log_sources")[0].args,
        { token: TOKEN, sessionId: SYNTHETIC_SESSION_ID },
        "selector con token y sesión",
      );

      selectOption(findLabelControl<HTMLSelectElement>(container, "Nivel mínimo"), "warning");
      findLabelControl<HTMLInputElement>(
        container,
        "Activar ventana de proximidad",
      ).click();
      await waitFor(
        () => !findLabelControl<HTMLInputElement>(container, "Ventana (ms)").disabled,
        "proximidad habilitada",
      );
      setInputValue(findLabelControl<HTMLInputElement>(container, "Ventana (ms)"), "180");
      await clickButton(container, "Generar vista previa");
      await waitFor(
        () => visibleText(container).includes("Mostrando 4 de 4 entradas"),
        "vista previa con cuatro entradas",
      );
      const previewCall = callsOf("preview_application_logs")[0];
      assertEqual(
        Object.keys(previewCall.args).sort(),
        ["request", "token"],
        "sobre de vista previa",
      );
      assertEqual(
        previewCall.args.request,
        {
          sessionId: SYNTHETIC_SESSION_ID,
          selectionId: "selection-flow-1",
          minimumLevel: "warning",
          proximityWindowMs: 180,
        },
        "petición con nivel y proximidad",
      );
      assertIncludes(visibleText(container), "Excepción tras clic sintético", "entrada visible");
      assertIncludes(visibleText(container), "Proximidad ±180 ms", "proximidad aplicada");

      const checkboxes = Array.from(
        container.querySelectorAll<HTMLInputElement>(
          '.trace-logs-review__entry input[type="checkbox"]',
        ),
      );
      assertEqual(checkboxes.length, 4, "cuatro casillas de selección");
      assert(
        checkboxes.every((checkbox) => !checkbox.checked),
        "ninguna entrada preseleccionada",
      );

      const eventInput = findLabelControl<HTMLInputElement>(container, "Evento");
      setInputValue(eventInput, "excepcion");
      await waitFor(
        () => visibleText(container).includes("Mostrando 1 de 4 entradas"),
        "filtro local de evento sin tildes",
      );
      setInputValue(eventInput, "");
      await waitFor(
        () => visibleText(container).includes("Mostrando 4 de 4 entradas"),
        "filtro de evento limpio",
      );
      selectOption(findLabelControl<HTMLSelectElement>(container, "Fuente"), "source-02");
      await waitFor(
        () => visibleText(container).includes("Mostrando 2 de 4 entradas"),
        "filtro local por fuente",
      );
      selectOption(findLabelControl<HTMLSelectElement>(container, "Fuente"), "all");
      await waitFor(
        () => visibleText(container).includes("Mostrando 4 de 4 entradas"),
        "filtro de fuente limpio",
      );

      entryCheckbox(container, "entry-3").click();
      entryCheckbox(container, "entry-1").click();
      await waitFor(
        () => visibleText(container).includes("2 entradas seleccionadas"),
        "selección explícita de dos entradas",
      );
      assert(dirtyChanges[dirtyChanges.length - 1], "selección sin guardar marca cambios");

      await clickButton(container, "Guardar selección (2)");
      await waitFor(
        () =>
          visibleText(container).includes("2 entradas guardadas en logs.json.") &&
          dirtyChanges[dirtyChanges.length - 1] === false,
        "confirmación de guardado",
      );
      const saveCall = callsOf("save_application_log_entries")[0];
      assertEqual(
        Object.keys(saveCall.args).sort(),
        ["request", "token"],
        "sobre de guardado",
      );
      assertEqual(
        saveCall.args.request,
        {
          sessionId: SYNTHETIC_SESSION_ID,
          previewId: "preview-flow-1",
          entryIds: ["entry-1", "entry-3"],
        },
        "solo IDs opacos en orden de vista previa",
      );
      await waitFor(() => {
        const saved = savedSection(container);
        return (
          saved.querySelectorAll(".trace-logs-review__entry").length === 2 &&
          normalize(saved.textContent).includes("2 entradas guardadas")
        );
      }, "entradas guardadas visibles tras guardar");
      const savedText = normalize(savedSection(container).textContent);
      assertIncludes(savedText, "Excepción tras clic sintético", "primera entrada guardada");
      assertIncludes(savedText, "Fallo con evidencia exacta", "segunda entrada guardada");
      assertNotIncludes(savedText, "Registro con empate sintético", "no guarda no seleccionadas");
      assertNotIncludes(savedText, "Entrada con muchos candidatos", "no guarda el resto");
      assert(!dirtyChanges[dirtyChanges.length - 1], "guardar limpia el estado sucio");

      await clickButton(container, "Reabrir logs.json");
      await waitFor(
        () => callsOf("open_saved_application_logs").length === 2,
        "segunda reapertura de logs.json",
      );
      await waitFor(
        () =>
          savedSection(container).querySelectorAll(".trace-logs-review__entry").length === 2,
        "entradas guardadas reabiertas",
      );
      assertEqual(
        callsOf("open_saved_application_logs")[1].args,
        { token: TOKEN, sessionId: SYNTHETIC_SESSION_ID },
        "reapertura manual con argumentos opacos",
      );
      assertNotIncludes(visibleText(container), "C:\\", "sin rutas en pantalla");
    },
  );

  await runTest(
    "avisa antes de reemplazar entradas guardadas y de perder selección sin guardar",
    async ({ container, render }) => {
      const initialPreview = previewForQuery(
        createProximityPreview(),
        {
          sessionId: SYNTHETIC_SESSION_ID,
          minimumLevel: "warning",
          proximityWindowMs: 180,
        },
        "entry",
      );
      let persistedSaved = makeSaved(initialPreview, [initialPreview.entries[0]]);
      let previewCounter = 0;
      const storedPreviews = new Map<string, LogPreview>();
      const chooseCalls: any[] = [];
      setMock({
        open_saved_application_logs: (args: any) => {
          assertEqual(args.sessionId, SYNTHETIC_SESSION_ID, "sesión al reabrir");
          return persistedSaved;
        },
        choose_log_sources: (args: any) => {
          chooseCalls.push(args);
          return { selectionId: "selection-guard-1", count: 1 };
        },
        preview_application_logs: (args: any) => {
          previewCounter += 1;
          const previewId = `preview-guard-${previewCounter}`;
          const preview = previewForQuery(
            createProximityPreview(),
            args.request,
            "entry",
          );
          storedPreviews.set(previewId, preview);
          return { previewId, preview };
        },
        save_application_log_entries: (args: any) => {
          const preview = storedPreviews.get(args.request.previewId);
          assert(preview, "vista previa vigente para guardar");
          const chosen = new Set<string>(args.request.entryIds);
          persistedSaved = makeSaved(
            preview,
            preview.entries.filter((entry) => chosen.has(entry.entry_id)),
          );
          return persistedSaved;
        },
        discard_application_log_preview: null,
      });
      const confirmState = { result: false, messages: [] as string[] };
      window.confirm = (message?: string) => {
        confirmState.messages.push(String(message ?? ""));
        return confirmState.result;
      };
      const dirtyChanges: boolean[] = [];
      render(
        <LogReviewPanel
          token={TOKEN}
          sessionId={SYNTHETIC_SESSION_ID}
          onDirtyChange={(dirty) => dirtyChanges.push(dirty)}
        />,
      );
      await waitFor(
        () => visibleText(savedSection(container)).includes("Excepción tras clic sintético"),
        "entrada guardada inicial visible",
      );
      await clickButton(container, "Elegir archivos de log");
      await waitFor(
        () => visibleText(container).includes("1 archivo seleccionado"),
        "fuente seleccionada",
      );
      selectOption(findLabelControl<HTMLSelectElement>(container, "Nivel mínimo"), "warning");
      findLabelControl<HTMLInputElement>(
        container,
        "Activar ventana de proximidad",
      ).click();
      setInputValue(findLabelControl<HTMLInputElement>(container, "Ventana (ms)"), "180");
      await clickButton(container, "Generar vista previa");
      await waitFor(
        () => visibleText(container).includes("Mostrando 4 de 4 entradas"),
        "vista previa cargada",
      );
      entryCheckbox(container, "entry-2").click();
      await waitFor(
        () => visibleText(container).includes("1 entrada seleccionada"),
        "selección distinta de la guardada",
      );

      await clickButton(container, "Guardar selección (1)");
      await tick(30);
      assertEqual(
        callsOf("save_application_log_entries").length,
        0,
        "cancelar la confirmación no guarda",
      );
      assertIncludes(
        confirmState.messages[confirmState.messages.length - 1],
        "reemplazarán",
        "aviso de reemplazo de entradas guardadas",
      );
      assertIncludes(
        normalize(savedSection(container).textContent),
        "Excepción tras clic sintético",
        "conserva la entrada guardada anterior",
      );
      assertNotIncludes(
        normalize(savedSection(container).textContent),
        "Registro con empate sintético",
        "no reemplaza sin confirmar",
      );
      assertIncludes(visibleText(container), "1 entrada seleccionada", "conserva selección");

      confirmState.result = true;
      await clickButton(container, "Guardar selección (1)");
      await waitFor(
        () => callsOf("save_application_log_entries").length === 1,
        "guardado confirmado",
      );
      await waitFor(
        () =>
          normalize(savedSection(container).textContent).includes(
            "Registro con empate sintético",
          ),
        "nueva entrada guardada visible",
      );
      assertEqual(
        savedSection(container).querySelectorAll(".trace-logs-review__entry").length,
        1,
        "sustituye la selección guardada tras confirmar",
      );
      assert(!dirtyChanges[dirtyChanges.length - 1], "guardar deja de marcar cambios sucios");
      await clickButton(container, "Limpiar selección");
      await waitFor(
        () => visibleText(container).includes("Ninguna entrada seleccionada"),
        "selección limpia antes de nueva prueba",
      );

      entryCheckbox(container, "entry-3").click();
      await waitFor(
        () =>
          visibleText(container).includes("1 entrada seleccionada") &&
          dirtyChanges[dirtyChanges.length - 1] === true,
        "selección sin guardar",
      );
      confirmState.result = false;
      const previewCallsBeforeGuards = callsOf("preview_application_logs").length;
      const eventInput = findLabelControl<HTMLInputElement>(container, "Evento");
      setInputValue(eventInput, "fallo");
      await tick(20);
      assertIncludes(
        confirmState.messages[confirmState.messages.length - 1],
        "sin guardar",
        "aviso de selección sin guardar",
      );
      assertEqual(eventInput.value, "", "cancelar conserva el filtro de evento");
      assertIncludes(visibleText(container), "1 entrada seleccionada", "conserva selección");
      const levelSelect = findLabelControl<HTMLSelectElement>(container, "Nivel mínimo");
      selectOption(levelSelect, "error");
      await tick(20);
      assertEqual(levelSelect.value, "warning", "cancelar conserva el nivel configurado");
      await clickButton(container, "Regenerar vista previa");
      await tick(20);
      assertEqual(
        callsOf("preview_application_logs").length,
        previewCallsBeforeGuards,
        "cancelar no regenera la vista previa",
      );
      await clickButton(container, "Cambiar archivos de log");
      await tick(20);
      assertEqual(chooseCalls.length, 1, "cancelar no abre el selector de archivos");

      confirmState.result = true;
      setInputValue(eventInput, "fallo");
      await waitFor(
        () =>
          visibleText(container).includes("Ninguna entrada seleccionada") &&
          visibleText(container).includes("Mostrando 1 de 4 entradas") &&
          dirtyChanges[dirtyChanges.length - 1] === false,
        "confirmar aplica filtro y limpia selección",
      );
      assert(!dirtyChanges[dirtyChanges.length - 1], "sin selección no hay cambios sucios");

      w.__LOG_EDITOR_MOCK__.open_saved_application_logs = () => {
        throw {
          code: "saved_logs_session_mismatch",
          message: "C:\\secreto\\logs.json",
        };
      };
      await clickButton(container, "Reabrir logs.json");
      await waitFor(
        () =>
          visibleText(container).includes(
            "El archivo logs.json pertenece a otra sesión o a una versión distinta de la sesión.",
          ),
        "error estático al reabrir logs.json",
      );
      assertIncludes(
        normalize(savedSection(container).textContent),
        "Registro con empate sintético",
        "conserva entradas visibles si falla la reapertura",
      );
      assertNotIncludes(visibleText(container), "secreto", "sin filtrar la ruta del error");
    },
  );

  await runTest(
    "muestra errores estáticos de selector, vista previa, descarte, guardado y reapertura sin contenido crudo",
    async ({ container, render }) => {
      setMock({
        open_saved_application_logs: () => {
          throw {
            code: "saved_logs_invalid",
            message: "C:\\secreto\\logs.json",
            path: "C:\\secreto",
          };
        },
        choose_log_sources: () => {
          throw {
            code: "log_dialog_unavailable",
            message: "C:\\secreto\\selector.exe",
          };
        },
        preview_application_logs: () => {
          throw {
            code: "too_many_sources",
            selected: 65,
            hard_max: 64,
            message: "C:\\secreto\\app.log",
          };
        },
        save_application_log_entries: () => {
          throw {
            code: "saved_logs_write_failed",
            message: "C:\\secreto\\logs.json",
          };
        },
        discard_application_log_preview: null,
      });
      const confirmMessages: string[] = [];
      window.confirm = (message?: string) => {
        confirmMessages.push(String(message ?? ""));
        return true;
      };
      render(
        <LogReviewPanel token={TOKEN} sessionId={SYNTHETIC_SESSION_ID} />,
      );
      await waitFor(
        () =>
          visibleText(container).includes(
            "El archivo logs.json no tiene un formato válido para reabrir entradas.",
          ),
        "error de reapertura",
      );
      assertNotIncludes(visibleText(container), "secreto", "sin ruta cruda de logs.json");
      assertNotIncludes(visibleText(container), "C:\\", "sin ruta Windows");

      await clickButton(container, "Elegir archivos de log");
      await waitFor(
        () =>
          visibleText(container).includes(
            "No se pudo abrir el selector nativo de archivos de log.",
          ),
        "error de selector",
      );
      assertNotIncludes(visibleText(container), "secreto", "sin ruta del selector");
      assertIncludes(visibleText(container), "Ningún archivo seleccionado", "sin selección");
      assertNotIncludes(
        JSON.stringify(calls().map((call) => call.args)),
        "secreto",
        "las peticiones no llevan rutas",
      );

      w.__LOG_EDITOR_MOCK__.choose_log_sources = {
        selectionId: "selection-error-1",
        count: 1,
      };
      await clickButton(container, "Elegir archivos de log");
      await waitFor(
        () => visibleText(container).includes("1 archivo seleccionado"),
        "selección tras reintento",
      );
      await clickButton(container, "Generar vista previa");
      await waitFor(
        () =>
          visibleText(container).includes(
            "Se seleccionaron más fuentes que el máximo admitido (64).",
          ),
        "error de vista previa",
      );
      assertNotIncludes(visibleText(container), "secreto", "sin ruta de vista previa");

      let validPreviewCalls = 0;
      w.__LOG_EDITOR_MOCK__.preview_application_logs = (args: any) => {
        validPreviewCalls += 1;
        return {
          previewId: `preview-error-${validPreviewCalls}`,
          preview: previewForQuery(createExactPreview(), args.request, "entry"),
        };
      };
      await clickButton(container, "Generar vista previa");
      await waitFor(
        () => visibleText(container).includes("Mostrando 2 de 2 entradas"),
        "vista previa recuperada",
      );
      w.__LOG_EDITOR_MOCK__.discard_application_log_preview = () => {
        throw {
          code: "preview_not_found",
          message: "C:\\secreto\\logs.json",
        };
      };
      await clickButton(container, "Descartar vista previa");
      await waitFor(
        () =>
          visibleText(container).includes(
            "La vista previa ya no está vigente. Genera una nueva antes de continuar.",
          ),
        "error estático al descartar vista previa",
      );
      assertNotIncludes(visibleText(container), "secreto", "sin ruta del error de descarte");
      assertIncludes(visibleText(container), "Mostrando 2 de 2 entradas", "conserva vista previa");
      entryCheckbox(container, "entry-1").click();
      await waitFor(
        () => visibleText(container).includes("1 entrada seleccionada"),
        "entrada seleccionada para guardar",
      );
      await clickButton(container, "Guardar selección (1)");
      await waitFor(
        () =>
          visibleText(container).includes(
            "No se pudo guardar logs.json de forma segura. El archivo anterior se conserva.",
          ),
        "error de guardado",
      );
      assertIncludes(
        confirmMessages[confirmMessages.length - 1],
        "No se pudo comprobar",
        "advierte antes de guardar si no se pudo reabrir logs.json",
      );
      assertNotIncludes(visibleText(container), "secreto", "sin ruta de guardado");
      assertIncludes(visibleText(container), "1 entrada seleccionada", "conserva selección");

      await clickButton(container, "Limpiar selección");
      w.__LOG_EDITOR_MOCK__.preview_application_logs = (args: any) => ({
        previewId: "preview-error-extra",
        preview: previewForQuery(createExactPreview(), args.request, "entry"),
        extra: "C:\\secreto\\app.log",
      });
      await clickButton(container, "Regenerar vista previa");
      await waitFor(
        () =>
          visibleText(container).includes(
            "La vista previa recibida del motor nativo no cumple el contrato de logs.",
          ),
        "error de contrato de respuesta",
      );
      assertNotIncludes(visibleText(container), "secreto", "sin ruta en respuesta inválida");
    },
  );

  await runTest(
    "descarta vista previa, selección de fuentes y limpia recursos al desmontar",
    async ({ container, render, unmount }) => {
      let previewCounter = 0;
      setMock({
        open_saved_application_logs: null,
        choose_log_sources: { selectionId: "selection-discard-1", count: 1 },
        preview_application_logs: (args: any) => {
          previewCounter += 1;
          return {
            previewId: `preview-discard-${previewCounter}`,
            preview: previewForQuery(createExactPreview(), args.request, "entry"),
          };
        },
        discard_application_log_preview: null,
        discard_log_source_selection: null,
      });
      render(
        <LogReviewPanel token={TOKEN} sessionId={SYNTHETIC_SESSION_ID} />,
      );
      await waitFor(
        () => visibleText(container).includes("Todavía no hay ninguna selección guardada"),
        "panel listo",
      );
      await clickButton(container, "Elegir archivos de log");
      await waitFor(
        () => visibleText(container).includes("1 archivo seleccionado"),
        "fuente elegida",
      );
      await clickButton(container, "Generar vista previa");
      await waitFor(
        () => visibleText(container).includes("Mostrando 2 de 2 entradas"),
        "vista previa generada",
      );
      await clickButton(container, "Descartar vista previa");
      await waitFor(
        () => visibleText(container).includes("Sin vista previa todavía"),
        "vista previa descartada",
      );
      assertEqual(
        callsOf("discard_application_log_preview")[0].args,
        {
          token: TOKEN,
          sessionId: SYNTHETIC_SESSION_ID,
          previewId: "preview-discard-1",
        },
        "descarte de vista previa con IDs opacos",
      );
      assertIncludes(visibleText(container), "1 archivo seleccionado", "conserva fuentes");

      await clickButton(container, "Generar vista previa");
      await waitFor(
        () => visibleText(container).includes("Mostrando 2 de 2 entradas"),
        "segunda vista previa",
      );
      await clickButton(container, "Descartar fuentes");
      await waitFor(
        () => visibleText(container).includes("Ningún archivo seleccionado todavía."),
        "fuentes descartadas",
      );
      assertEqual(
        callsOf("discard_log_source_selection")[0].args,
        {
          token: TOKEN,
          sessionId: SYNTHETIC_SESSION_ID,
          selectionId: "selection-discard-1",
        },
        "descarte de selección de fuentes",
      );
      assertIncludes(visibleText(container), "Sin vista previa todavía", "sin vista previa");

      await clickButton(container, "Elegir archivos de log");
      await waitFor(
        () => visibleText(container).includes("1 archivo seleccionado"),
        "fuente para limpieza final",
      );
      await clickButton(container, "Generar vista previa");
      await waitFor(
        () => visibleText(container).includes("Mostrando 2 de 2 entradas"),
        "vista previa para limpieza final",
      );
      await unmount();
      await waitFor(
        () =>
          callsOf("discard_application_log_preview").some(
            (call) => call.args.previewId === "preview-discard-3",
          ) &&
          callsOf("discard_log_source_selection").some(
            (call) => call.args.selectionId === "selection-discard-1",
          ),
        "limpieza de recursos en memoria al desmontar",
      );
    },
  );

  await runTest(
    "descarta respuestas obsoletas de vista previa tras cambiar fuentes o filtros",
    async ({ container, render }) => {
      let chooseCounter = 0;
      const pendingPreviews: Array<ReturnType<typeof deferred<any>>> = [];
      const previewRequests: any[] = [];
      setMock({
        open_saved_application_logs: null,
        choose_log_sources: () => {
          chooseCounter += 1;
          return { selectionId: `selection-race-${chooseCounter}`, count: 1 };
        },
        preview_application_logs: (args: any) => {
          previewRequests.push(args.request);
          const pending = deferred<any>();
          pendingPreviews.push(pending);
          return pending.promise;
        },
        discard_application_log_preview: null,
        discard_log_source_selection: null,
      });
      render(
        <LogReviewPanel token={TOKEN} sessionId={SYNTHETIC_SESSION_ID} />,
      );
      await waitFor(
        () => visibleText(container).includes("Todavía no hay ninguna selección guardada"),
        "panel listo",
      );
      await clickButton(container, "Elegir archivos de log");
      await waitFor(
        () => visibleText(container).includes("1 archivo seleccionado"),
        "primera fuente",
      );
      await clickButton(container, "Generar vista previa");
      await waitFor(() => pendingPreviews.length === 1, "primera petición pendiente");
      await clickButton(container, "Cambiar archivos de log");
      await waitFor(
        () => callsOf("choose_log_sources").length === 2,
        "segunda fuente elegida",
      );
      const firstQuery = previewRequests[0];
      const stalePreview = previewForQuery(createExactPreview(), firstQuery, "stale");
      stalePreview.entries[0].message = "Mensaje obsoleto sintético";
      pendingPreviews[0].resolve({
        previewId: "preview-race-stale-1",
        preview: stalePreview,
      });
      await waitFor(
        () =>
          callsOf("discard_application_log_preview").some(
            (call) => call.args.previewId === "preview-race-stale-1",
          ),
        "descarte de vista previa obsoleta por cambio de fuente",
      );
      assertIncludes(visibleText(container), "Sin vista previa todavía", "no muestra obsoleta");
      assertNotIncludes(visibleText(container), "Mensaje obsoleto sintético", "oculta obsoleta");

      await clickButton(container, "Generar vista previa");
      await waitFor(() => pendingPreviews.length === 2, "segunda petición pendiente");
      const secondQuery = previewRequests[1];
      pendingPreviews[1].resolve({
        previewId: "preview-race-current-2",
        preview: previewForQuery(createExactPreview(), secondQuery, "entry"),
      });
      await waitFor(
        () => visibleText(container).includes("Mostrando 2 de 2 entradas"),
        "vista previa vigente visible",
      );

      await clickButton(container, "Regenerar vista previa");
      await waitFor(() => pendingPreviews.length === 3, "tercera petición pendiente");
      const thirdQuery = previewRequests[2];
      selectOption(findLabelControl<HTMLSelectElement>(container, "Nivel mínimo"), "warning");
      await tick(30);
      const staleFilterPreview = previewForQuery(createExactPreview(), thirdQuery, "stale-filter");
      staleFilterPreview.entries[1].message = "Otro mensaje obsoleto sintético";
      pendingPreviews[2].resolve({
        previewId: "preview-race-stale-2",
        preview: staleFilterPreview,
      });
      await waitFor(
        () =>
          callsOf("discard_application_log_preview").some(
            (call) => call.args.previewId === "preview-race-stale-2",
          ),
        "descarte de vista previa obsoleta por filtro",
      );
      assertNotIncludes(
        visibleText(container),
        "Otro mensaje obsoleto sintético",
        "no aplica vista previa de filtro anterior",
      );
      assertIncludes(
        visibleText(container),
        "Los filtros configurados no coinciden con la vista previa mostrada.",
        "aviso de vista previa obsoleta por filtro",
      );
    },
  );

  const pre = document.getElementById("test-results");
  if (pre) pre.textContent = encodeBase64(JSON.stringify(results));
}

void runAll();
