import { createRoot, type Root } from "react-dom/client";
import App from "../../src/App";
import "../../src/styles.css";
import { ANALYSIS_ERROR_MESSAGES } from "../../src/features/analysis";
import {
  LOGS,
  LOG_10,
  SHOTS,
  SHOT_01,
  SESSION_ID,
  makePreviewData,
  makeValidResponse,
} from "../analysis-ui/fixtures";
import {
  ZIP_SHA,
  createExportResult,
  createV02Session,
} from "../incident-integration-ui/fixtures";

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
    throw new Error(
      `${message}: esperado ${JSON.stringify(expected)}, recibido ${JSON.stringify(actual)}`,
    );
  }
}

function tick(ms = 0): Promise<void> {
  return new Promise((resolve) => window.setTimeout(resolve, ms));
}

function clone<T>(value: T): T {
  return JSON.parse(JSON.stringify(value)) as T;
}

function normalize(text: string | null | undefined): string {
  return (text ?? "").replace(/\s+/g, " ").trim();
}

function callsFor(command: string): any[] {
  return (w.__TRACE_CALLS__ ?? []).filter((call: any) => call.command === command);
}

async function waitFor<T>(
  predicate: () => T | null | undefined | false,
  message: string,
  timeoutMs = 8000,
): Promise<T> {
  const started = Date.now();
  for (;;) {
    const value = predicate();
    if (value) return value;
    if (Date.now() - started > timeoutMs) {
      const visible = normalize(
        document.querySelector(".analysis-section")?.textContent ??
          document.querySelector(".review-page")?.textContent ??
          document.body.textContent,
      ).slice(0, 700);
      const commands = (w.__TRACE_CALLS__ ?? []).map((call: any) => call.command).join(",");
      throw new Error(
        `Tiempo de espera agotado: ${message}. Llamadas: ${commands}. Visible: ${visible}`,
      );
    }
    await tick(20);
  }
}

function makePngDataUrl(): string {
  const canvas = document.createElement("canvas");
  canvas.width = 2;
  canvas.height = 2;
  const context = canvas.getContext("2d");
  if (!context) throw new Error("Canvas 2D no disponible");
  context.fillStyle = "#2c5be8";
  context.fillRect(0, 0, 2, 2);
  return canvas.toDataURL("image/png");
}

const PNG_DATA_URL = makePngDataUrl();

function buttonByText(text: string, scope: ParentNode = document): HTMLButtonElement | null {
  return (
    Array.from(scope.querySelectorAll("button")).find((button) =>
      normalize(button.textContent).includes(text),
    ) ?? null
  );
}

async function clickButton(text: string, scope: ParentNode = document): Promise<HTMLButtonElement> {
  const button = await waitFor(() => buttonByText(text, scope), `botón "${text}"`);
  assert(!button.disabled, `el botón "${text}" no debe estar deshabilitado`);
  button.click();
  await tick(20);
  return button;
}

async function clickNav(text: string): Promise<void> {
  const button = await waitFor(
    () =>
      Array.from(document.querySelectorAll<HTMLButtonElement>(".app-nav__item")).find((item) =>
        normalize(item.textContent).includes(text),
      ) ?? null,
    `navegación "${text}"`,
  );
  button.click();
  await tick(20);
}

function setNativeValue(element: HTMLInputElement | HTMLTextAreaElement, value: string): void {
  const prototype =
    element instanceof HTMLTextAreaElement
      ? HTMLTextAreaElement.prototype
      : HTMLInputElement.prototype;
  const setter = Object.getOwnPropertyDescriptor(prototype, "value")?.set;
  assert(setter, "setter nativo de valor");
  setter.call(element, value);
  element.dispatchEvent(new Event("input", { bubbles: true }));
  element.dispatchEvent(new Event("change", { bubbles: true }));
}

function setSelectValue(element: HTMLSelectElement, value: string): void {
  const setter = Object.getOwnPropertyDescriptor(HTMLSelectElement.prototype, "value")?.set;
  assert(setter, "setter nativo de select");
  setter.call(element, value);
  element.dispatchEvent(new Event("change", { bubbles: true }));
}

function analysisRoot(): HTMLElement {
  const root = document.querySelector<HTMLElement>(".analysis-section");
  assert(root, "sección de análisis visible");
  return root;
}

function incidentRoot(): HTMLElement {
  const root = document.querySelector<HTMLElement>(".trace-incident-export");
  assert(root, "sección de exportación visible");
  return root;
}

function catalog() {
  return {
    session_id: SESSION_ID,
    contract_version: "0.2",
    screenshots: clone(SHOTS),
    log_entries: clone(LOGS),
  };
}

function providers(available = true) {
  return [
    {
      id: "claude_code",
      name: "Claude Code",
      description: "Ejecuta Claude Code CLI con opciones restringidas.",
      externalProcessing: true,
      available,
      ...(available ? {} : { unavailableReason: "claude_not_detected" }),
    },
    {
      id: "codex",
      name: "Codex CLI",
      description: "Codex CLI está bloqueado en esta versión.",
      externalProcessing: true,
      available: false,
      unavailableReason: "restricted_mode_unavailable",
    },
    {
      id: "opencode",
      name: "OpenCode",
      description: "OpenCode no tiene adaptador habilitado.",
      externalProcessing: true,
      available: false,
      unavailableReason: "provider_not_supported",
    },
  ];
}

function reportInfo() {
  return {
    available: true,
    session_id: SESSION_ID,
    context_sha256: "a".repeat(64),
    manifest_sha256: "b".repeat(64),
    markdown_file_name: "AI_ANALYSIS.md",
    json_file_name: "ai-analysis.json",
    markdown_bytes: 1200,
    json_bytes: 2400,
  };
}

function published() {
  return {
    directory_name: `trace-report-${SESSION_ID}`,
    markdown_file_name: "AI_ANALYSIS.md",
    json_file_name: "ai-analysis.json",
    markdown_sha256: "c".repeat(64),
    json_sha256: "d".repeat(64),
    markdown_bytes: 1200,
    json_bytes: 2400,
  };
}

function makeBundle(sessionId = SESSION_ID, token = "token-analisis-sintetico") {
  return {
    token,
    bundleName: `trace-incident-${sessionId}`,
    contractVersion: "0.2",
    sessionId,
    session: createV02Session(sessionId),
    review: null,
  };
}

function baseConfig(overrides: Record<string, unknown> = {}) {
  const bundle = (overrides.bundle as any) ?? makeBundle();
  return {
    pngDataUrl: PNG_DATA_URL,
    chooseBundle: bundle,
    loadScreenshot: () => ({ dataUrl: PNG_DATA_URL }),
    chooseIncidentDestination: () => ({
      destinationId: "destino-opaco-analisis",
      displayName: "Salida de análisis",
    }),
    exportIncident: async (args: any) =>
      createExportResult(bundle.session, args.submission.request.selected_screenshots, []),
    analysisCatalog: catalog(),
    analysisProviders: providers(true),
    prepareAnalysis: (args: any) => makePreviewData(args.submission.request),
    runAnalysis: (args: any) => ({
      response: makeValidResponse(args.submission.request),
      report: reportInfo(),
    }),
    saveAnalysis: () => published(),
    ...overrides,
  };
}

async function mountApp(): Promise<{ root: Root; rootElement: HTMLElement }> {
  const rootElement = document.getElementById("root");
  assert(rootElement, "debe existir #root");
  rootElement.innerHTML = "";
  const root = createRoot(rootElement);
  root.render(<App />);
  await waitFor(
    () => callsFor("list_windows").length >= 1,
    "montaje inicial de App",
  );
  await tick(20);
  return { root, rootElement };
}

async function unmountApp(root: Root, rootElement: HTMLElement): Promise<void> {
  root.unmount();
  await tick(50);
  rootElement.innerHTML = "";
}

async function openReview(): Promise<void> {
  await clickNav("Revisar evidencia");
  await waitFor(() => document.querySelector(".review-page"), "página de revisión");
  await clickButton("Abrir paquete local", document.querySelector(".review-page")!);
  await waitFor(
    () =>
      document.querySelector(".trace-incident-export") &&
      document.querySelector(".trace-review") &&
      document.querySelector(".trace-logs-review"),
    "revisión, logs y exportación montados",
  );
}

async function exportIncident(): Promise<void> {
  const chooser = incidentRoot().querySelector<HTMLButtonElement>(
    ".trace-incident-export__destination-row .trace-incident-export__btn",
  );
  assert(chooser, "botón de destino");
  chooser.click();
  await waitFor(
    () =>
      incidentRoot()
        .querySelector(".trace-incident-export__destination-status")
        ?.getAttribute("data-destination-selected") === "true",
    "destino seleccionado",
  );
  const row = incidentRoot().querySelector<HTMLElement>('li[data-screenshot-id="captura-01"]');
  assert(row, "fila de captura de exportación");
  const checkbox = row.querySelector<HTMLInputElement>('input[type="checkbox"]');
  assert(checkbox, "checkbox de captura de exportación");
  if (!checkbox.checked) checkbox.click();
  await tick(20);
  const exportButton = incidentRoot().querySelector<HTMLButtonElement>(
    ".trace-incident-export__export-actions .trace-incident-export__btn--primary",
  );
  assert(exportButton && !exportButton.disabled, "botón de exportar habilitado");
  exportButton.click();
  await waitFor(
    () => incidentRoot().querySelector('[data-export-status="success"]'),
    "exportación exitosa",
  );
  await waitFor(() => document.querySelector(".analysis-section"), "sección de análisis");
  await waitFor(
    () => analysisRoot().querySelector('[data-role="provider-select"]'),
    "catálogos y proveedores cargados",
  );
}

function selectAnalysisScreenshot(id: string): void {
  const row = analysisRoot().querySelector<HTMLElement>(`li[data-screenshot-id="${id}"]`);
  assert(row, `fila de captura de análisis ${id}`);
  const checkbox = row.querySelector<HTMLInputElement>('input[data-role="screenshot-checkbox"]');
  assert(checkbox && !checkbox.disabled, `checkbox de captura ${id}`);
  if (!checkbox.checked) checkbox.click();
}

function selectAnalysisLog(id: string): void {
  const row = analysisRoot().querySelector<HTMLElement>(`li[data-log-entry-id="${id}"]`);
  assert(row, `fila de log de análisis ${id}`);
  const checkbox = row.querySelector<HTMLInputElement>('input[data-role="log-checkbox"]');
  assert(checkbox && !checkbox.disabled, `checkbox de log ${id}`);
  if (!checkbox.checked) checkbox.click();
}

function selectProvider(id: string): void {
  const select = analysisRoot().querySelector<HTMLSelectElement>('[data-role="provider-select"]');
  assert(select, "selector de proveedor");
  setSelectValue(select, id);
}

async function prepareAndConfirm(): Promise<void> {
  const prepare = analysisRoot().querySelector<HTMLButtonElement>(
    'button[data-action="prepare-preview"]',
  );
  assert(prepare && !prepare.disabled, "botón de preparar vista previa");
  prepare.click();
  await waitFor(
    () => analysisRoot().querySelector('[data-role="preview"]'),
    "vista previa lista",
  );
  const confirm = analysisRoot().querySelector<HTMLInputElement>(
    'input[data-role="confirm-checkbox"]',
  );
  assert(confirm && !confirm.disabled, "confirmación habilitada");
  if (!confirm.checked) confirm.click();
  await tick(20);
}

function assertNoPathsIn(value: unknown, context: string): void {
  const text = JSON.stringify(value);
  assert(!text.includes("C:\\\\"), `${context}: no debe contener rutas Windows`);
  assert(!text.includes("C:\\"), `${context}: no debe contener rutas Windows`);
  assert(!/package_dir|zip_path|PersonaPrivada|secreto-123/.test(text), `${context}: sin rutas ni secretos`);
}

/* 1. Flujo completo exportar -> analizar -> guardar informe ----------------- */
async function testFullIntegrationFlow(): Promise<void> {
  const exportArgs: any[] = [];
  const prepareArgs: any[] = [];
  const runArgs: any[] = [];
  const saveArgs: any[] = [];
  w.__TRACE_CALLS__ = [];
  w.__TRACE_MOCK__ = baseConfig({
    exportIncident: async (args: any) => {
      exportArgs.push(clone(args));
      return createExportResult(
        createV02Session(SESSION_ID),
        args.submission.request.selected_screenshots,
        [],
        ZIP_SHA,
      );
    },
    prepareAnalysis: async (args: any) => {
      prepareArgs.push(clone(args));
      return makePreviewData(args.submission.request);
    },
    runAnalysis: async (args: any) => {
      runArgs.push(clone(args));
      return {
        response: makeValidResponse(args.submission.request),
        report: reportInfo(),
      };
    },
    saveAnalysis: async (args: any) => {
      saveArgs.push(clone(args));
      return published();
    },
  });
  const { root, rootElement } = await mountApp();
  try {
    await openReview();
    await exportIncident();
    assertEqual(exportArgs.length, 1, "una exportación");

    const openCalls = callsFor("open_analysis_package");
    assertEqual(openCalls.length, 1, "catálogos abiertos por token");
    assertEqual(openCalls[0].args.token, `analysis-package-test-${SESSION_ID}`, "token opaco de exportación");
    assertNoPathsIn(openCalls[0].args, "argumentos de apertura");
    assertEqual(callsFor("get_analysis_providers").length, 1, "proveedores consultados");

    const select = analysisRoot().querySelector<HTMLSelectElement>('[data-role="provider-select"]');
    assert(select, "selector de proveedor");
    const options = Array.from(select.options);
    const claude = options.find((option) => option.value === "claude_code");
    const codex = options.find((option) => option.value === "codex");
    const opencode = options.find((option) => option.value === "opencode");
    assert(claude && !claude.disabled && claude.textContent === "Claude Code", "Claude disponible");
    assert(codex && codex.disabled, "Codex no disponible");
    assert(normalize(codex.textContent).includes("No disponible"), "motivo visible de Codex");
    assert(
      normalize(codex.textContent).includes(
        ANALYSIS_ERROR_MESSAGES.restricted_mode_unavailable,
      ),
      "motivo traducido de Codex",
    );
    assert(opencode && opencode.disabled, "OpenCode no disponible");
    assert(
      normalize(opencode.textContent).includes(ANALYSIS_ERROR_MESSAGES.provider_not_supported),
      "motivo traducido de OpenCode",
    );

    selectProvider("claude_code");
    await waitFor(
      () => normalize(analysisRoot().textContent).includes("Claude Code"),
      "proveedor Claude seleccionado",
    );
    const warning = analysisRoot().querySelector('[data-role="external-warning"]');
    assert(warning && normalize(warning.textContent).includes("Posible procesamiento externo"), "aviso externo");
    const status = analysisRoot().querySelector('[data-role="provider-status"]');
    assert(status && normalize(status.textContent).includes("Procesamiento externo declarado"), "Claude declarado externo");

    selectAnalysisScreenshot(SHOT_01);
    selectAnalysisLog(LOG_10);
    const modelInput = analysisRoot().querySelector<HTMLInputElement>('[data-role="model-input"]');
    const effortSelect = analysisRoot().querySelector<HTMLSelectElement>('[data-role="effort-select"]');
    assert(modelInput && effortSelect, "campos de modelo y esfuerzo");
    setNativeValue(modelInput, "sonnet");
    setSelectValue(effortSelect, "high");
    await tick(20);

    await prepareAndConfirm();
    assertEqual(prepareArgs.length, 1, "una vista previa preparada");
    assertEqual(prepareArgs[0].token, `analysis-package-test-${SESSION_ID}`, "token en preparar");
    assertEqual(
      JSON.stringify(prepareArgs[0].submission.request),
      JSON.stringify({ selected_screenshots: [SHOT_01], selected_log_entries: [LOG_10] }),
      "selección explícita exacta enviada al backend",
    );
    assert(
      Object.keys(prepareArgs[0].submission).sort().join(",") === "request,sessionId",
      "submission de preparar acotada",
    );
    assertNoPathsIn(prepareArgs[0], "argumentos de preparar vista previa");
    const exact = analysisRoot().querySelector<HTMLElement>('[data-role="exact-share-text"]');
    assert(exact && exact.textContent?.startsWith('{"schema":"trace-analysis-model-input"'), "texto exacto presente");

    const runButton = analysisRoot().querySelector<HTMLButtonElement>('button[data-action="run-analysis"]');
    assert(runButton && !runButton.disabled, "solicitar análisis habilitado");
    runButton.click();
    await waitFor(
      () => analysisRoot().querySelector(".trace-analysis__results"),
      "resultados del análisis visibles",
    );
    assertEqual(runArgs.length, 1, "una ejecución");
    assertEqual(runArgs[0].token, `analysis-package-test-${SESSION_ID}`, "token en ejecución");
    assertEqual(runArgs[0].submission.providerId, "claude_code", "proveedor confirmado");
    assertEqual(runArgs[0].submission.model, "sonnet", "modelo opcional enviado");
    assertEqual(runArgs[0].submission.effort, "high", "esfuerzo opcional enviado");
    assertEqual(runArgs[0].submission.contextJson, exact?.textContent, "contextJson exacto confirmado");
    assertNoPathsIn(runArgs[0], "argumentos de ejecución");

    const resultsText = normalize(analysisRoot().textContent);
    assert(
      resultsText.includes("La evidencia seleccionada respalda una observación"),
      "resumen renderizado con AnalysisPreview",
    );
    const reportPanel = await waitFor(
      () => analysisRoot().querySelector('[data-role="analysis-report"]'),
      "panel de informe visible",
    );
    assert(normalize(reportPanel.textContent).includes("AI_ANALYSIS.md"), "informe mencionado");
    assertEqual(saveArgs.length, 0, "el informe no se guarda automáticamente");
    const saveButton = analysisRoot().querySelector<HTMLButtonElement>(
      'button[data-action="save-analysis-report"]',
    );
    assert(saveButton && !saveButton.disabled, "acción explícita de guardar informe");
    saveButton.click();
    const saved = await waitFor(
      () => analysisRoot().querySelector('[data-role="analysis-report-saved"]'),
      "informe guardado",
    );
    assertEqual(saveArgs.length, 1, "un guardado explícito");
    assert(
      JSON.stringify(saveArgs[0]) === JSON.stringify({ token: `analysis-package-test-${SESSION_ID}` }),
      "guardar informe solo recibe el token",
    );
    const savedText = normalize(saved.textContent);
    assert(savedText.includes(`trace-report-${SESSION_ID}`), "carpeta del informe visible");
    assert(savedText.includes("AI_ANALYSIS.md") && savedText.includes("ai-analysis.json"), "archivos del informe");
    const bodyText = normalize(document.querySelector(".review-page")?.textContent);
    assert(!bodyText.includes("C:\\"), "ninguna ruta en el DOM");
    assert(!bodyText.includes("PersonaPrivada"), "ningún secreto en el DOM");
  } finally {
    await unmountApp(root, rootElement);
  }
}

/* 2. Proveedores no disponibles, errores estáticos y contrato de error ------ */
async function testUnavailableProvidersAndStaticErrors(): Promise<void> {
  const prepareArgs: any[] = [];
  w.__TRACE_CALLS__ = [];
  w.__TRACE_MOCK__ = baseConfig({
    analysisProviders: providers(false),
    prepareError: undefined,
    prepareAnalysis: async (args: any) => {
      prepareArgs.push(clone(args));
      return makePreviewData(args.submission.request);
    },
  });
  const { root, rootElement } = await mountApp();
  try {
    await openReview();
    await exportIncident();
    const select = analysisRoot().querySelector<HTMLSelectElement>('[data-role="provider-select"]');
    assert(select, "selector de proveedor");
    const options = Array.from(select.options);
    const claude = options.find((option) => option.value === "claude_code");
    assert(claude && claude.disabled, "Claude no disponible sin ejecutable");
    assert(
      normalize(claude.textContent).includes(ANALYSIS_ERROR_MESSAGES.claude_not_detected),
      "motivo de Claude traducido",
    );
    selectProvider("claude_code");
    await tick(20);
    assertEqual(select.value, "", "no se puede seleccionar un proveedor no disponible");

    // Preparar sigue disponible aunque no haya proveedor; error estático.
    w.__TRACE_MOCK__.prepareError = { code: "unknown_selected_log" };
    const prepareButton = analysisRoot().querySelector<HTMLButtonElement>(
      'button[data-action="prepare-preview"]',
    );
    assert(prepareButton && !prepareButton.disabled, "preparar disponible");
    prepareButton.click();
    const prepareError = await waitFor(
      () => analysisRoot().querySelector('[data-role="prepare-error"]'),
      "error de preparación visible",
    );
    assertEqual(
      normalize(prepareError.textContent),
      ANALYSIS_ERROR_MESSAGES.unknown_selected_log,
      "copy estático de error de preparación",
    );
    assertEqual(prepareArgs.length, 0, "el error no llega al callback");

    // Error crudo del anfitrión: nunca se filtra al DOM.
    w.__TRACE_MOCK__.prepareError = "C:\\Users\\PersonaPrivada\\secreto-123 fallo-crudo";
    prepareButton.click();
    await waitFor(
      () =>
        normalize(analysisRoot().querySelector('[data-role="prepare-error"]')?.textContent).includes(
          "No se pudo preparar la vista previa",
        ),
      "fallback genérico de preparación",
    );
    assert(!normalize(document.body.textContent).includes("PersonaPrivada"), "sin fuga cruda");
  } finally {
    await unmountApp(root, rootElement);
  }
}

/* 3. Errores de ejecución y de guardado del informe ------------------------- */
async function testRunAndSaveErrors(): Promise<void> {
  w.__TRACE_CALLS__ = [];
  w.__TRACE_MOCK__ = baseConfig({
    runError: { code: "invalid_model" },
  });
  const { root, rootElement } = await mountApp();
  try {
    await openReview();
    await exportIncident();
    selectProvider("claude_code");
    await prepareAndConfirm();
    const runButton = analysisRoot().querySelector<HTMLButtonElement>(
      'button[data-action="run-analysis"]',
    );
    assert(runButton && !runButton.disabled, "solicitar análisis habilitado");
    runButton.click();
    const runError = await waitFor(
      () => analysisRoot().querySelector('[data-role="analysis-error"]'),
      "error de análisis visible",
    );
    assertEqual(
      normalize(runError.textContent),
      ANALYSIS_ERROR_MESSAGES.invalid_model,
      "copy estático de invalid_model",
    );
    assertEqual(analysisRoot().querySelector(".trace-analysis__results"), null, "sin resultados tras error");

    // Error crudo de ejecución: mensaje genérico sin rutas.
    w.__TRACE_MOCK__.runError = "C:\\Users\\PersonaPrivada\\secreto-123";
    runButton.click();
    await waitFor(
      () =>
        normalize(analysisRoot().querySelector('[data-role="analysis-error"]')?.textContent).includes(
          "No se pudo completar el análisis",
        ),
      "fallback genérico de ejecución",
    );
    assert(!normalize(document.body.textContent).includes("PersonaPrivada"), "sin ruta cruda");

    // Éxito y error estático al guardar el informe.
    delete w.__TRACE_MOCK__.runError;
    runButton.click();
    await waitFor(
      () => analysisRoot().querySelector(".trace-analysis__results"),
      "resultado válido tras corregir",
    );
    w.__TRACE_MOCK__.saveError = { code: "destination_already_exists" };
    const saveButton = await waitFor(
      () => analysisRoot().querySelector<HTMLButtonElement>('button[data-action="save-analysis-report"]'),
      "botón de guardar informe",
    );
    saveButton.click();
    const saveError = await waitFor(
      () => analysisRoot().querySelector('[data-role="analysis-report-error"]'),
      "error de guardado visible",
    );
    assertEqual(
      normalize(saveError.textContent),
      ANALYSIS_ERROR_MESSAGES.destination_already_exists,
      "copy estático de guardado",
    );
  } finally {
    await unmountApp(root, rootElement);
  }
}

/* 4. Cancelación desde UI y cambio de sesión -------------------------------- */
function deferred<T>() {
  let resolve!: (value: T) => void;
  let reject!: (reason?: unknown) => void;
  const promise = new Promise<T>((res, rej) => {
    resolve = res;
    reject = rej;
  });
  return { promise, resolve, reject };
}

async function testCancellationAndSessionChange(): Promise<void> {
  let pendingRun: any = null;
  let runCount = 0;
  const firstBundle = makeBundle(SESSION_ID, "token-sesion-uno");
  const secondSession = "TRACE-ANALISIS-OTRA";
  const secondBundle = makeBundle(secondSession, "token-sesion-dos");
  let bundleQueue = [firstBundle, secondBundle];
  w.__TRACE_CALLS__ = [];
  w.__TRACE_MOCK__ = baseConfig({
    bundle: firstBundle,
    chooseHandler: async () => bundleQueue.shift() ?? null,
    analysisCatalog: catalog(),
    openAnalysisPackage: async (args: any) => {
      const sessionId =
        args.token === "analysis-package-test-TRACE-ANALISIS-OTRA"
          ? secondSession
          : SESSION_ID;
      return {
        session_id: sessionId,
        contract_version: "0.2",
        screenshots: clone(SHOTS),
        log_entries: clone(LOGS),
      };
    },
    runAnalysis: async (args: any) => {
      runCount += 1;
      pendingRun = deferred<any>();
      w.__TRACE_PENDING_RUN_ARGS__ = clone(args);
      return await pendingRun.promise;
    },
  });
  const { root, rootElement } = await mountApp();
  try {
    await openReview();
    await exportIncident();
    selectProvider("claude_code");
    await prepareAndConfirm();
    const runButton = analysisRoot().querySelector<HTMLButtonElement>(
      'button[data-action="run-analysis"]',
    );
    assert(runButton && !runButton.disabled, "solicitar análisis habilitado");
    runButton.click();
    await waitFor(
      () => analysisRoot().querySelector('[data-role="analyzing-status"]'),
      "análisis en curso visible",
    );
    assertEqual(callsFor("cancel_analysis").length, 0, "sin cancelación previa");

    const cancelButton = analysisRoot().querySelector<HTMLButtonElement>(
      'button[data-action="cancel-analysis"]',
    );
    assert(cancelButton, "botón de cancelar análisis");
    cancelButton.click();
    await waitFor(
      () => callsFor("cancel_analysis").length === 1,
      "cancelación enviada al backend",
    );
    const cancelCall = callsFor("cancel_analysis")[0];
    assertEqual(
      cancelCall.args.token,
      `analysis-package-test-${SESSION_ID}`,
      "cancelación con token opaco del paquete",
    );
    assertNoPathsIn(cancelCall.args, "argumentos de cancelación");
    await waitFor(
      () => !analysisRoot().querySelector('[data-role="analyzing-status"]'),
      "estado de análisis cancelado",
    );
    assert(
      normalize(analysisRoot().querySelector('[data-role="notice"]')?.textContent).includes(
        "Análisis cancelado",
      ),
      "aviso de cancelación visible",
    );
    pendingRun?.resolve({
      response: makeValidResponse({
        selected_screenshots: [SHOT_01],
        selected_log_entries: [LOG_10],
      }),
      report: reportInfo(),
    });
    await tick(60);
    assertEqual(
      analysisRoot().querySelector(".trace-analysis__results"),
      null,
      "respuesta tardía ignorada tras cancelar",
    );

    // Segundo intento en curso y cambio de sesión: debe cancelar el trabajo.
    const confirm = analysisRoot().querySelector<HTMLInputElement>(
      'input[data-role="confirm-checkbox"]',
    );
    assert(confirm && !confirm.disabled, "confirmación disponible de nuevo");
    if (!confirm.checked) confirm.click();
    await tick(20);
    runButton.click();
    await waitFor(
      () => analysisRoot().querySelector('[data-role="analyzing-status"]'),
      "segundo análisis en curso",
    );
    assertEqual(runCount, 2, "dos ejecuciones solicitadas");
    await clickButton("Abrir otro paquete local", document.querySelector(".review-page")!);
    await waitFor(
      () => callsFor("close_review_bundle").length >= 1,
      "cierre de la sesión anterior",
    );
    assert(
      callsFor("close_review_bundle").some(
        (call) => call.args.token === firstBundle.token,
      ),
      "cierre con token de la sesión anterior",
    );
    await waitFor(
      () =>
        callsFor("cancel_analysis").some(
          (call) => call.args.token === `analysis-package-test-${SESSION_ID}`,
        ),
      "cancelación por cambio de sesión",
    );
    await waitFor(
      () => normalize(incidentRoot().textContent).includes(secondSession),
      "segunda sesión abierta",
    );
    pendingRun?.resolve({
      response: makeValidResponse({
        selected_screenshots: [],
        selected_log_entries: [],
      }),
      report: reportInfo(),
    });
    await tick(50);
  } finally {
    await unmountApp(root, rootElement);
  }
}

async function runTest(name: string, fn: () => Promise<void>): Promise<void> {
  try {
    await fn();
    results.passed += 1;
    results.completed.push(name);
  } catch (error) {
    results.failed += 1;
    results.errors.push(`${name}: ${error instanceof Error ? error.message : String(error)}`);
  }
}

async function main(): Promise<void> {
  await runTest("Flujo completo exportar, analizar y guardar informe", testFullIntegrationFlow);
  await runTest("Proveedores no disponibles y errores estáticos", testUnavailableProvidersAndStaticErrors);
  await runTest("Errores de ejecución y guardado del informe", testRunAndSaveErrors);
  await runTest("Cancelación desde UI y cambio de sesión", testCancellationAndSessionChange);
  const pre = document.getElementById("test-results");
  if (pre) {
    pre.textContent = btoa(
      unescape(encodeURIComponent(JSON.stringify(results))),
    );
  }
}

void main();
