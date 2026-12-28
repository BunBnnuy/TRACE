import { createRoot, type Root } from "react-dom/client";
import App from "../../src/App";
import "../../src/styles.css";
import { REPRODUCTION_ERROR_MESSAGES } from "../../src/features/reproduction-plan";
import {
  createExportResult,
  createV03Session,
} from "../incident-integration-ui/fixtures";
import {
  PRIVATE_NAME,
  PRIVATE_SENTINEL,
  REPRO_SESSION_ID,
  REPRO_SESSION_ID_B,
  XSS_MARKER,
  makePlanPayload,
  makePublished,
} from "./fixtures";

const w = window as any;

const results: { passed: number; failed: number; errors: string[]; completed: string[] } = {
  passed: 0,
  failed: 0,
  errors: [],
  completed: [],
};

const LOAD_FALLBACK =
  "No se pudo consultar el plan de reproducción del paquete exportado. Inténtalo de nuevo.";
const SAVE_FALLBACK =
  "No se pudo guardar el plan de reproducción junto al paquete. Inténtalo de nuevo.";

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

function deferred<T>() {
  let resolve!: (value: T) => void;
  let reject!: (reason?: unknown) => void;
  const promise = new Promise<T>((res, rej) => {
    resolve = res;
    reject = rej;
  });
  return { promise, resolve, reject };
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
        document.querySelector(".review-page")?.textContent ?? document.body.textContent,
      ).slice(0, 900);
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

function incidentRoot(): HTMLElement {
  const root = document.querySelector<HTMLElement>(".trace-incident-export");
  assert(root, "sección de exportación visible");
  return root;
}

function reproRoot(): HTMLElement | null {
  return document.querySelector<HTMLElement>('[data-role="reproduction-plan"]');
}

function sessionFromExportToken(token: string): string {
  return token.replace(/^analysis-package-test-/, "");
}

function makeBundle(sessionId: string = REPRO_SESSION_ID, token = `bundle-${sessionId}`) {
  return {
    token,
    bundleName: `trace-incident-${sessionId}`,
    contractVersion: "0.3",
    sessionId,
    session: createV03Session(sessionId),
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
      destinationId: "destino-opaco-repro",
      displayName: "Salida sintética de reproducción",
    }),
    exportIncident: async (args: any) =>
      createExportResult(
        createV03Session(args.submission.sessionId),
        args.submission.request.selected_screenshots,
        [],
      ),
    openReproductionPlan: (args: any) =>
      clone(makePlanPayload(sessionFromExportToken(args.token))),
    saveReproductionPlan: (args: any) =>
      clone(makePublished(sessionFromExportToken(args.token))),
    ...overrides,
  };
}

async function mountApp(): Promise<{ root: Root; rootElement: HTMLElement }> {
  const rootElement = document.getElementById("root");
  assert(rootElement, "debe existir #root");
  rootElement.innerHTML = "";
  const root = createRoot(rootElement);
  root.render(<App />);
  await waitFor(() => callsFor("list_windows").length >= 1, "montaje inicial de App");
  await tick(20);
  return { root, rootElement };
}

async function unmountApp(root: Root, rootElement: HTMLElement): Promise<void> {
  root.unmount();
  await tick(40);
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

function selectCapture(id: string): void {
  const row = incidentRoot().querySelector<HTMLElement>(`li[data-screenshot-id="${id}"]`);
  assert(row, `fila de captura ${id}`);
  const checkbox = row.querySelector<HTMLInputElement>('input[type="checkbox"]');
  assert(checkbox && !checkbox.disabled, `checkbox de captura ${id}`);
  if (!checkbox.checked) checkbox.click();
}

async function chooseDestination(): Promise<void> {
  const chooser = incidentRoot().querySelector<HTMLButtonElement>(
    ".trace-incident-export__destination-row .trace-incident-export__btn",
  );
  assert(chooser, "botón de destino de exportación");
  chooser.click();
  await waitFor(
    () =>
      incidentRoot()
        .querySelector(".trace-incident-export__destination-status")
        ?.getAttribute("data-destination-selected") === "true",
    "destino de exportación seleccionado",
  );
}

async function clickExport(): Promise<void> {
  const exportButton = incidentRoot().querySelector<HTMLButtonElement>(
    ".trace-incident-export__export-actions .trace-incident-export__btn--primary",
  );
  assert(exportButton && !exportButton.disabled, "botón Exportar incidente habilitado");
  exportButton.click();
  await waitFor(
    () => incidentRoot().querySelector('[data-export-status="success"]'),
    "exportación de incidente exitosa",
  );
}

async function openReviewAndExport(captureId = "captura-01"): Promise<void> {
  await openReview();
  selectCapture(captureId);
  await tick(20);
  await chooseDestination();
  await clickExport();
}

function assertNoHostPaths(value: unknown, context: string): void {
  const text = JSON.stringify(value);
  assert(!text.includes("C:\\\\"), `${context}: no debe contener rutas Windows`);
  assert(!text.includes("C:\\"), `${context}: no debe contener rutas Windows`);
  assert(
    !/package_dir|zip_path|destinationId|outputPath|PersonaPrivada|secreto-123/.test(text),
    `${context}: sin rutas ni secretos`,
  );
}

/* 1. Flujo completo: exportar -> consultar plan -> guardar ------------------ */
async function testFullPlanFlowAndAccessibility(): Promise<void> {
  const openArgs: any[] = [];
  const saveArgs: any[] = [];
  w.__TRACE_CALLS__ = [];
  w.__TRACE_MOCK__ = baseConfig({
    openReproductionPlan: async (args: any) => {
      openArgs.push(clone(args));
      return clone(makePlanPayload(sessionFromExportToken(args.token)));
    },
    saveReproductionPlan: async (args: any) => {
      saveArgs.push(clone(args));
      return clone(makePublished(sessionFromExportToken(args.token)));
    },
  });
  const { root, rootElement } = await mountApp();
  try {
    await openReviewAndExport("captura-01");
    const planSection = await waitFor(() => reproRoot(), "plan de reproducción visible");
    assertEqual(openArgs.length, 1, "una consulta de plan");
    assertEqual(
      openArgs[0].token,
      `analysis-package-test-${REPRO_SESSION_ID}`,
      "token opaco del paquete exportado",
    );
    assertEqual(
      JSON.stringify(openArgs[0].submission),
      JSON.stringify({
        sessionId: REPRO_SESSION_ID,
        selectedScreenshots: ["captura-01"],
        selectedLogEntries: [],
      }),
      "selección vigente exacta enviada al consultar",
    );
    assert(
      Object.keys(openArgs[0]).sort().join(",") === "submission,token",
      "la consulta solo contiene token y submission",
    );
    assert(
      Object.keys(openArgs[0].submission).sort().join(",") ===
        "selectedLogEntries,selectedScreenshots,sessionId",
      "la submission no contiene rutas ni campos arbitrarios",
    );
    assertNoHostPaths(openArgs[0], "argumentos de consulta");

    // Cabecera, objetivo, pasos, comprobación final e incertidumbres.
    const heading = planSection.querySelector<HTMLElement>("h2");
    assert(heading && heading.id, "título h2 del plan con id");
    assertEqual(
      planSection.getAttribute("aria-labelledby"),
      heading!.id,
      "la sección referencia su título",
    );
    const headings = Array.from(planSection.querySelectorAll("h3")).map((node) =>
      normalize(node.textContent),
    );
    for (const expected of [
      "Guardar Markdown y JSON junto al paquete",
      "Objetivo de la ventana y política declarativa",
      "Pasos ordenados (6)",
      "Objetivo y comprobación final",
      "Incertidumbres (3)",
      "Omisiones y límites aplicados (1)",
    ]) {
      assert(headings.includes(expected), `sección visible: ${expected}`);
    }
    const planText = normalize(planSection.textContent);
    assert(
      planText.includes("No ejecuta JUMP ni acciones del escritorio") &&
        planText.includes("no declara compatibilidad automática con JUMP"),
      "aviso explícito sobre JUMP y compatibilidad",
    );
    assert(planText.includes("No ejecutado"), "ejecución declarada como no ejecutada");
    assert(planText.includes("selección manual obligatoria"), "objetivo manual visible");
    assert(planText.includes("1280×720 px"), "geometría del objetivo visible");
    assert(planText.includes("Localizador UIA preferente"), "localizador UIA visible");
    assert(planText.includes("Alternativa por coordenadas relativas"), "alternativa visible");
    assert(planText.includes("Espera sugerida tras el paso"), "espera sugerida visible");
    assert(planText.includes("Nota de bug del tester"), "nota no confiable visible");
    assert(
      planText.includes("La ventana objetivo no se registra en steps.json; exige selección manual."),
      "incertidumbre de ventana traducida",
    );
    assert(
      planText.includes("declarative_steps_not_executed"),
      "código de incertidumbre visible",
    );
    assert(
      planText.includes("El botón debía guardar"),
      "resultado esperado visible",
    );

    // Accesibilidad semántica básica.
    const stepsList = planSection.querySelector<HTMLOListElement>("ol.repro-steps");
    assert(stepsList, "lista ordenada de pasos");
    assertEqual(stepsList!.children.length, 6, "seis pasos listados");
    assert(
      Array.from(stepsList!.children).every((item) => item.tagName === "LI"),
      "cada paso es un elemento de lista",
    );
    assertEqual(
      stepsList!.querySelectorAll('[data-step-status="automatable"]').length,
      1,
      "estado automatizable visible",
    );
    assert(
      stepsList!.querySelector('[data-step-order="3"]')?.textContent?.includes("Paso 3"),
      "orden del paso visible",
    );
    const uncertaintiesList = planSection.querySelector<HTMLUListElement>(
      'ul[aria-label="Incertidumbres del plan"]',
    );
    assert(uncertaintiesList, "lista de incertidumbres accesible");
    assertEqual(uncertaintiesList!.children.length, 3, "tres incertidumbres listadas");

    // Textos capturados: se muestran literales, sin interpretarse como HTML.
    const untrustedNodes = Array.from(planSection.querySelectorAll<HTMLElement>(".repro-untrusted"));
    assert(untrustedNodes.length >= 4, "textos no confiables marcados");
    assert(
      untrustedNodes.every((node) => node.getAttribute("data-trust") === "untrusted_data"),
      "marca de dato no confiable",
    );
    assert(
      untrustedNodes.some((node) => (node.textContent ?? "").includes(`<img src=x onerror="${XSS_MARKER}=1">`)),
      "HTML capturado se muestra como texto literal",
    );
    assertEqual(planSection.querySelectorAll("script, img, b").length, 0, "sin HTML inyectado");
    assertEqual(w.__XSS__, undefined, "el marcador de inyección no se ejecutó");

    // Guardado explícito, sin rutas.
    const saveButton = planSection.querySelector<HTMLButtonElement>(
      'button[data-action="save-reproduction-plan"]',
    );
    assert(saveButton && !saveButton.disabled, "botón de guardar plan habilitado");
    assertEqual(saveButton!.type, "button", "botón de guardar tipo button");
    assertEqual(saveArgs.length, 0, "no se guarda nada automáticamente");
    assertEqual(planSection.querySelector('[data-role="repro-saved"]'), null, "sin estado guardado previo");
    saveButton!.click();
    const saved = await waitFor(
      () => planSection.querySelector('[data-role="repro-saved"]'),
      "confirmación de plan guardado",
    );
    assertEqual(saveArgs.length, 1, "un guardado explícito");
    assertEqual(
      JSON.stringify(saveArgs[0]),
      JSON.stringify(openArgs[0]),
      "guardar reutiliza token y selección vigente",
    );
    assertNoHostPaths(saveArgs[0], "argumentos de guardado");
    assertEqual(saved.getAttribute("role"), "status", "resultado de guardado anunciado");
    const savedText = normalize(saved.textContent);
    assert(savedText.includes(`trace-repro-${REPRO_SESSION_ID}`), "carpeta nueva visible");
    assert(
      savedText.includes("reproduction-plan.md") && savedText.includes("reproduction-plan.json"),
      "nombres de archivos visibles",
    );
    assert(savedText.includes("c".repeat(64)) && savedText.includes("d".repeat(64)), "hashes visibles");
    assertEqual(
      planSection.querySelector('button[data-action="save-reproduction-plan"]'),
      null,
      "el botón desaparece tras guardar",
    );
    const pageText = normalize(document.querySelector(".review-page")?.textContent);
    assert(!pageText.includes("C:\\"), "ninguna ruta local en el DOM");
    assert(!pageText.includes(PRIVATE_NAME), "ningún dato privado en el DOM");
  } finally {
    await unmountApp(root, rootElement);
  }
}

/* 2. Cambio de selección: invalida el plan, ignora respuestas tardías y permite re-exportar */
async function testSelectionChangeInvalidatesAndReexports(): Promise<void> {
  const openArgs: any[] = [];
  const firstOpen = deferred<any>();
  w.__TRACE_CALLS__ = [];
  w.__TRACE_MOCK__ = baseConfig({
    openReproductionPlan: (args: any) => {
      openArgs.push(clone(args));
      if (openArgs.length === 1) return firstOpen.promise;
      return Promise.resolve(clone(makePlanPayload(sessionFromExportToken(args.token))));
    },
  });
  const { root, rootElement } = await mountApp();
  try {
    await openReviewAndExport("captura-01");
    const loading = await waitFor(
      () => document.querySelector('[data-role="repro-loading"]'),
      "estado de carga del plan",
    );
    assertEqual(loading.getAttribute("role"), "status", "carga anunciada como estado");
    const loadingSection = loading.closest<HTMLElement>('[data-role="reproduction-section"]');
    assert(loadingSection && loadingSection.getAttribute("aria-busy") === "true", "sección ocupada durante la carga");
    assertEqual(openArgs.length, 1, "consulta inicial del plan");
    assertEqual(
      JSON.stringify(openArgs[0].submission.selectedScreenshots),
      JSON.stringify(["captura-01"]),
      "selección inicial enviada",
    );

    // Cambiar la selección antes de que llegue la respuesta invalida la vista.
    selectCapture("captura-02");
    const stale = await waitFor(
      () => document.querySelector('[data-role="reproduction-stale-selection"]'),
      "aviso de selección obsoleta",
    );
    assert(
      normalize(stale.textContent).includes("La selección de capturas o logs cambió") &&
        normalize(stale.textContent).includes("exporta de nuevo"),
      "aviso de selección obsoleta en español",
    );
    assertEqual(reproRoot(), null, "el plan anterior deja de mostrarse");
    assertEqual(
      document.querySelector(".analysis-section"),
      null,
      "el análisis anterior también deja de mostrarse",
    );
    assertEqual(buttonByText("Guardar plan junto al paquete"), null, "no se puede guardar el plan obsoleto");

    // La respuesta tardía de la consulta inicial no debe reaparecer.
    firstOpen.resolve(clone(makePlanPayload(REPRO_SESSION_ID)));
    await tick(60);
    assertEqual(reproRoot(), null, "respuesta tardía ignorada tras cambiar selección");
    assert(document.querySelector('[data-role="reproduction-stale-selection"]'), "sigue el aviso obsoleto");
    assertEqual(openArgs.length, 1, "no se consulta mientras la selección está obsoleta");

    // Re-exportar con la nueva selección vuelve a habilitar la consulta vigente.
    await tick(20);
    await clickExport();
    const planSection = await waitFor(() => reproRoot(), "plan de la nueva exportación");
    await waitFor(() => openArgs.length === 2, "segunda consulta de plan");
    assertEqual(
      JSON.stringify(openArgs[1].submission.selectedScreenshots),
      JSON.stringify(["captura-01", "captura-02"]),
      "nueva selección vigente enviada",
    );
    assert(
      normalize(planSection.textContent).includes("Pasos ordenados (6)"),
      "plan vigente renderizado tras re-exportar",
    );
    assertEqual(
      document.querySelector('[data-role="reproduction-stale-selection"]'),
      null,
      "el aviso obsoleto desaparece",
    );
  } finally {
    await unmountApp(root, rootElement);
  }
}

/* 3. Cambio de sesión: ignora respuestas de la sesión anterior y usa el token nuevo */
async function testSessionChangeCancelsPreviousPlan(): Promise<void> {
  const bundleA = makeBundle(REPRO_SESSION_ID, "bundle-repro-sesion-a");
  const bundleB = makeBundle(REPRO_SESSION_ID_B, "bundle-repro-sesion-b");
  const queue = [bundleA, bundleB];
  const pending = new Map<string, ReturnType<typeof deferred<any>>>();
  const openArgs: any[] = [];
  w.__TRACE_CALLS__ = [];
  w.__TRACE_MOCK__ = baseConfig({
    bundle: bundleA,
    chooseHandler: async () => queue.shift() ?? null,
    openReproductionPlan: (args: any) => {
      openArgs.push(clone(args));
      const sessionId = sessionFromExportToken(args.token);
      const pendingOpen = deferred<any>();
      pending.set(sessionId, pendingOpen);
      return pendingOpen.promise;
    },
  });
  const { root, rootElement } = await mountApp();
  try {
    await openReviewAndExport("captura-01");
    await waitFor(() => pending.has(REPRO_SESSION_ID), "consulta pendiente de sesión A");
    assertEqual(openArgs.length, 1, "consulta de sesión A");
    assert(
      document.querySelector('[data-role="repro-loading"]'),
      "carga de sesión A visible antes de cambiar",
    );

    await clickButton("Abrir otro paquete local", document.querySelector(".review-page")!);
    await waitFor(
      () =>
        callsFor("close_review_bundle").some((call) => call.args.token === bundleA.token),
      "cierre de la sesión A",
    );
    await waitFor(
      () => document.querySelector(`.trace-incident-export[data-session-id="${REPRO_SESSION_ID_B}"]`),
      "sesión B abierta",
    );
    await waitFor(
      () => !document.querySelector('[data-role="reproduction-section"]'),
      "plan de sesión A desmontado",
    );
    assertEqual(reproRoot(), null, "sin plan de sesión A tras cambiar");

    // Respuesta tardía de A: no debe mostrarse en la sesión B.
    pending.get(REPRO_SESSION_ID)!.resolve(clone(makePlanPayload(REPRO_SESSION_ID)));
    await tick(70);
    assertEqual(reproRoot(), null, "respuesta tardía de sesión A ignorada");
    assertEqual(openArgs.length, 1, "no se consulta el plan de B antes de exportar");

    // Exportar en B usa un token nuevo y la selección de B.
    selectCapture("captura-02");
    await tick(20);
    await chooseDestination();
    await clickExport();
    await waitFor(() => pending.has(REPRO_SESSION_ID_B), "consulta pendiente de sesión B");
    assertEqual(openArgs.length, 2, "consulta de sesión B");
    assertEqual(
      openArgs[1].token,
      `analysis-package-test-${REPRO_SESSION_ID_B}`,
      "token opaco de sesión B",
    );
    assertEqual(openArgs[1].submission.sessionId, REPRO_SESSION_ID_B, "sesión B en submission");
    assertEqual(
      JSON.stringify(openArgs[1].submission.selectedScreenshots),
      JSON.stringify(["captura-02"]),
      "selección de sesión B",
    );
    pending.get(REPRO_SESSION_ID_B)!.resolve(clone(makePlanPayload(REPRO_SESSION_ID_B)));
    const planSection = await waitFor(() => reproRoot(), "plan de sesión B visible");
    await waitFor(
      () => reproRoot()?.getAttribute("data-session-id") === REPRO_SESSION_ID_B,
      "plan vinculado a sesión B",
    );
    assert(
      normalize(planSection.textContent).includes(REPRO_SESSION_ID_B),
      "sesión B visible en el plan",
    );
    assert(
      !normalize(planSection.textContent).includes(REPRO_SESSION_ID),
      "ningún resto de sesión A en el plan",
    );
  } finally {
    await unmountApp(root, rootElement);
  }
}

/* 4. Errores seguros: códigos estáticos, fallback y respuestas malformadas --- */
async function testSafeErrors(): Promise<void> {
  // 4a. Error estático de integridad al consultar.
  w.__TRACE_CALLS__ = [];
  w.__TRACE_MOCK__ = baseConfig({
    openReproductionError: { code: "manifest_sha256_mismatch" },
  });
  let mounted = await mountApp();
  try {
    await openReviewAndExport("captura-01");
    const errorBox = await waitFor(
      () => document.querySelector('[data-role="repro-load-error"]'),
      "error de integridad visible",
    );
    assertEqual(
      normalize(errorBox.textContent),
      REPRODUCTION_ERROR_MESSAGES.manifest_sha256_mismatch,
      "copy estático de error de integridad",
    );
    assertEqual(reproRoot(), null, "sin plan tras error de integridad");
    assertEqual(buttonByText("Guardar plan junto al paquete"), null, "sin acción de guardado tras error");
  } finally {
    await unmountApp(mounted.root, mounted.rootElement);
  }

  // 4b. Error crudo del host: nunca se reenvía al DOM.
  w.__TRACE_CALLS__ = [];
  w.__TRACE_MOCK__ = baseConfig({
    openReproductionError: `${PRIVATE_SENTINEL} fallo-crudo`,
  });
  mounted = await mountApp();
  try {
    await openReviewAndExport("captura-01");
    const errorBox = await waitFor(
      () => document.querySelector('[data-role="repro-load-error"]'),
      "fallback de error de carga visible",
    );
    assertEqual(normalize(errorBox.textContent), LOAD_FALLBACK, "fallback seguro de consulta");
    const body = document.body.textContent ?? "";
    assert(!body.includes(PRIVATE_NAME) && !body.includes("secreto-123") && !body.includes("C:\\"), "sin ruta cruda en el DOM");
  } finally {
    await unmountApp(mounted.root, mounted.rootElement);
  }

  // 4c. Respuesta con bandera de ejecución insegura: se rechaza por contrato.
  w.__TRACE_CALLS__ = [];
  w.__TRACE_MOCK__ = baseConfig({
    openReproductionPlan: () => {
      const payload = clone(makePlanPayload(REPRO_SESSION_ID));
      (payload.plan.execution as any).auto_execute = true;
      return payload;
    },
  });
  mounted = await mountApp();
  try {
    await openReviewAndExport("captura-01");
    const errorBox = await waitFor(
      () => document.querySelector('[data-role="repro-load-error"]'),
      "error de contrato visible",
    );
    assertEqual(normalize(errorBox.textContent), LOAD_FALLBACK, "respuesta insegura rechazada sin mostrarse");
    assertEqual(reproRoot(), null, "no se muestra un plan con auto_execute=true");
    assertEqual(buttonByText("Guardar plan junto al paquete"), null, "no se ofrece guardar respuesta inválida");
  } finally {
    await unmountApp(mounted.root, mounted.rootElement);
  }

  // 4d. Error estático al guardar y luego error crudo: ambos seguros, sin sobrescritura.
  w.__TRACE_CALLS__ = [];
  w.__TRACE_MOCK__ = baseConfig({
    saveReproductionError: { code: "output_already_exists" },
  });
  mounted = await mountApp();
  try {
    await openReviewAndExport("captura-01");
    const planSection = await waitFor(() => reproRoot(), "plan visible antes de guardar");
    const saveButton = planSection.querySelector<HTMLButtonElement>(
      'button[data-action="save-reproduction-plan"]',
    );
    assert(saveButton && !saveButton.disabled, "guardar disponible antes del error");
    saveButton!.click();
    const saveError = await waitFor(
      () => planSection.querySelector('[data-role="repro-save-error"]'),
      "error de guardado visible",
    );
    assertEqual(
      normalize(saveError.textContent),
      REPRODUCTION_ERROR_MESSAGES.output_already_exists,
      "copy estático de salida existente",
    );
    assertEqual(planSection.querySelector('[data-role="repro-saved"]'), null, "sin confirmación falsa de guardado");
    assert(
      planSection.querySelector('button[data-action="save-reproduction-plan"]'),
      "el botón sigue disponible tras error",
    );

    w.__TRACE_MOCK__.saveReproductionError = `${PRIVATE_SENTINEL} fallo-guardado`;
    const retryButton = planSection.querySelector<HTMLButtonElement>(
      'button[data-action="save-reproduction-plan"]',
    );
    assert(retryButton && !retryButton.disabled, "reintento de guardado disponible");
    retryButton!.click();
    await waitFor(
      () =>
        normalize(planSection.querySelector('[data-role="repro-save-error"]')?.textContent) ===
        SAVE_FALLBACK,
      "fallback seguro de guardado",
    );
    const body = document.body.textContent ?? "";
    assert(!body.includes(PRIVATE_NAME) && !body.includes("secreto-123") && !body.includes("C:\\"), "sin ruta cruda tras error de guardado");
  } finally {
    await unmountApp(mounted.root, mounted.rootElement);
  }
}

/* 5. Guardado en curso, publicación malformada y confirmación explícita ------ */
async function testSavePendingAndMalformedPublication(): Promise<void> {
  const saveArgs: any[] = [];
  const pendingSave = deferred<any>();
  w.__TRACE_CALLS__ = [];
  w.__TRACE_MOCK__ = baseConfig({
    saveReproductionPlan: (args: any) => {
      saveArgs.push(clone(args));
      if (saveArgs.length === 1) {
        return { ...clone(makePublished(sessionFromExportToken(args.token))), directory_name: "../escape" };
      }
      return pendingSave.promise;
    },
  });
  const { root, rootElement } = await mountApp();
  try {
    await openReviewAndExport("captura-01");
    const planSection = await waitFor(() => reproRoot(), "plan visible");
    const firstButton = planSection.querySelector<HTMLButtonElement>(
      'button[data-action="save-reproduction-plan"]',
    );
    assert(firstButton && !firstButton.disabled, "primer guardado habilitado");
    firstButton!.click();
    await waitFor(
      () =>
        normalize(planSection.querySelector('[data-role="repro-save-error"]')?.textContent) ===
        SAVE_FALLBACK,
      "publicación con ruta arbitraria rechazada",
    );
    assertEqual(planSection.querySelector('[data-role="repro-saved"]'), null, "no se confirma salida inválida");
    assert(
      !normalize(document.body.textContent).includes("../escape"),
      "no se muestra una ruta arbitraria del backend",
    );

    const pendingButton = planSection.querySelector<HTMLButtonElement>(
      'button[data-action="save-reproduction-plan"]',
    );
    assert(pendingButton && !pendingButton.disabled, "segundo guardado habilitado");
    pendingButton!.click();
    await waitFor(
      () =>
        planSection.querySelector<HTMLButtonElement>('button[data-action="save-reproduction-plan"]')
          ?.disabled === true,
      "botón deshabilitado mientras guarda",
    );
    const busyButton = planSection.querySelector<HTMLButtonElement>(
      'button[data-action="save-reproduction-plan"]',
    );
    assertEqual(busyButton!.getAttribute("aria-busy"), "true", "aria-busy durante guardado");
    assert(normalize(busyButton!.textContent).includes("Guardando plan"), "texto de guardado en curso");
    assertEqual(saveArgs.length, 2, "dos intentos explícitos de guardado");
    assertEqual(
      JSON.stringify(saveArgs[1]),
      JSON.stringify(saveArgs[0]),
      "los reintentos usan el mismo token y selección",
    );
    assertNoHostPaths(saveArgs[1], "argumentos de guardado en curso");

    pendingSave.resolve(clone(makePublished(REPRO_SESSION_ID)));
    const saved = await waitFor(
      () => planSection.querySelector('[data-role="repro-saved"]'),
      "confirmación de guardado visible",
    );
    assertEqual(saved.getAttribute("role"), "status", "confirmación anunciada");
    const text = normalize(saved.textContent);
    assert(text.includes(`trace-repro-${REPRO_SESSION_ID}`), "carpeta publicada visible");
    assert(text.includes("reproduction-plan.md") && text.includes("reproduction-plan.json"), "documentos publicados visibles");
    assertEqual(planSection.querySelector('[data-role="repro-save-error"]'), null, "sin error tras guardar");
    assertEqual(
      planSection.querySelector('button[data-action="save-reproduction-plan"]'),
      null,
      "no se repite el guardado tras completarlo",
    );
  } finally {
    await unmountApp(root, rootElement);
  }
}

function setNativeInputValue(input: HTMLInputElement, value: string): void {
  const setter = Object.getOwnPropertyDescriptor(HTMLInputElement.prototype, "value")?.set;
  assert(setter, "setter nativo de input");
  setter.call(input, value);
  input.dispatchEvent(new Event("input", { bubbles: true }));
  input.dispatchEvent(new Event("change", { bubbles: true }));
}

/* 6. Editar regiones sensibles sin cambiar ID invalida plan y análisis ----- */
async function testPrivacyRegionEditInvalidatesPlanAndAnalysis(): Promise<void> {
  const openArgs: any[] = [];
  const saveArgs: any[] = [];
  const exportArgs: any[] = [];
  w.__TRACE_CALLS__ = [];
  w.__TRACE_MOCK__ = baseConfig({
    loadScreenshot: () => ({
      dataUrl: PNG_DATA_URL,
      width: 4,
      height: 4,
      sha256: "ab".repeat(32),
      integrity: "verified",
    }),
    exportIncident: async (args: any) => {
      exportArgs.push(clone(args));
      const base = createExportResult(
        createV03Session(args.submission.sessionId),
        args.submission.request.selected_screenshots,
        [],
      );
      return {
        ...base,
        selected_screenshots: base.selected_screenshots.map((shot: any) => ({
          ...shot,
          sha256: args.submission.request.privacy_regions?.some(
            (entry: any) =>
              entry.screenshot_id === shot.screenshot_id && entry.regions.length > 0,
          )
            ? "99".repeat(32)
            : shot.sha256,
        })),
      };
    },
    openReproductionPlan: async (args: any) => {
      openArgs.push(clone(args));
      return clone(makePlanPayload(sessionFromExportToken(args.token)));
    },
    saveReproductionPlan: async (args: any) => {
      saveArgs.push(clone(args));
      return clone(makePublished(sessionFromExportToken(args.token)));
    },
  });
  const { root, rootElement } = await mountApp();
  try {
    await openReviewAndExport("captura-01");
    await waitFor(() => reproRoot(), "plan inicial");
    await waitFor(() => document.querySelector(".analysis-section"), "análisis inicial");
    assertEqual(openArgs.length, 1, "consulta inicial del plan");

    const editButton = incidentRoot().querySelector<HTMLButtonElement>(
      'li[data-screenshot-id="captura-01"] [data-action="edit-privacy"]',
    );
    assert(editButton, "botón de regiones sensibles de la captura seleccionada");
    editButton!.click();
    await waitFor(
      () =>
        incidentRoot().querySelector(
          '[data-role="privacy-panel"] .trace-privacy [data-role="canvas"]',
        ),
      "editor de regiones sensibles listo",
    );
    const panel = () =>
      incidentRoot().querySelector<HTMLElement>('[data-role="privacy-panel"]')!;

    const addRegion = panel().querySelector<HTMLButtonElement>(
      '.trace-privacy [data-action="add-region"]',
    );
    assert(addRegion, "botón añadir región");
    addRegion!.click();
    await waitFor(
      () =>
        incidentRoot().querySelector(
          'li[data-screenshot-id="captura-01"] [data-privacy-status="pending"]',
        ),
      "región pendiente de confirmar",
    );
    await waitFor(
      () => document.querySelector('[data-role="reproduction-stale-selection"]'),
      "edición de región invalida plan y análisis",
    );
    assertEqual(reproRoot(), null, "plan oculto al editar región");
    assertEqual(document.querySelector(".analysis-section"), null, "análisis oculto al editar región");
    assertEqual(openArgs.length, 1, "sin consultas de plan mientras la selección es obsoleta");

    const checkbox = panel().querySelector<HTMLInputElement>(
      '[data-role="confirm-checkbox"]',
    );
    assert(checkbox, "casilla de confirmación de regiones");
    if (!checkbox!.checked) {
      checkbox!.click();
      await tick(20);
    }
    const confirm = panel().querySelector<HTMLButtonElement>(
      '.trace-privacy [data-action="confirm-regions"]',
    );
    assert(confirm && !confirm.disabled, "confirmar regiones habilitado");
    confirm!.click();
    await waitFor(
      () =>
        incidentRoot().querySelector(
          'li[data-screenshot-id="captura-01"] [data-privacy-status="confirmed"]',
        ),
      "región confirmada",
    );
    assert(
      document.querySelector('[data-role="reproduction-stale-selection"]'),
      "la confirmación no reactiva el plan sin reexportar",
    );
    assertEqual(reproRoot(), null, "sin plan vigente antes de reexportar");

    await clickExport();
    await waitFor(() => openArgs.length === 2, "segunda consulta de plan tras reexportar");
    await waitFor(() => reproRoot(), "plan visible tras reexportar con región");
    await waitFor(
      () => document.querySelector(".analysis-section"),
      "análisis visible tras reexportar con región",
    );
    assertEqual(
      JSON.stringify(exportArgs[1].submission.request.privacy_regions),
      JSON.stringify([{ screenshot_id: "captura-01", regions: [{ x: 1, y: 1, width: 1, height: 1 }] }]),
      "región confirmada viaja en la exportación",
    );
    assertEqual(
      JSON.stringify(openArgs[1].submission),
      JSON.stringify({
        sessionId: REPRO_SESSION_ID,
        selectedScreenshots: ["captura-01"],
        selectedLogEntries: [],
      }),
      "la consulta del plan revalida solo IDs de selección",
    );
    assertEqual(
      document.querySelector('[data-role="reproduction-stale-selection"]'),
      null,
      "el aviso obsoleto desaparece tras reexportar",
    );

    const xInput = panel().querySelector<HTMLInputElement>(
      '.trace-privacy [data-field="x"]',
    );
    assert(xInput, "campo X de la región");
    assertEqual(xInput!.value, "1", "X inicial centrada");
    setNativeInputValue(xInput!, "0");
    await waitFor(
      () => document.querySelector('[data-role="reproduction-stale-selection"]'),
      "editar coordenada sin cambiar ID invalida plan y análisis",
    );
    assertEqual(reproRoot(), null, "plan oculto al editar coordenada");
    assertEqual(
      document.querySelector(".analysis-section"),
      null,
      "análisis oculto al editar coordenada",
    );
    assertEqual(openArgs.length, 2, "sin nueva consulta con la coordenada editada");

    const checkbox2 = panel().querySelector<HTMLInputElement>(
      '[data-role="confirm-checkbox"]',
    );
    assert(checkbox2, "casilla de reconfirmación");
    if (!checkbox2!.checked) {
      checkbox2!.click();
      await tick(20);
    }
    const confirm2 = panel().querySelector<HTMLButtonElement>(
      '.trace-privacy [data-action="confirm-regions"]',
    );
    assert(confirm2 && !confirm2.disabled, "reconfirmar región editada");
    confirm2!.click();
    await waitFor(
      () =>
        incidentRoot().querySelector(
          'li[data-screenshot-id="captura-01"] [data-privacy-status="confirmed"]',
        ),
      "región editada reconfirmada",
    );
    await clickExport();
    await waitFor(() => openArgs.length === 3, "tercera consulta tras nueva exportación");
    await waitFor(() => reproRoot(), "plan de la región editada");
    assertEqual(
      exportArgs[2].submission.request.privacy_regions[0].regions[0].x,
      0,
      "coordenada editada enviada al backend",
    );

    const saveButton = reproRoot()!.querySelector<HTMLButtonElement>(
      'button[data-action="save-reproduction-plan"]',
    );
    assert(saveButton && !saveButton.disabled, "guardar plan del paquete vigente");
    saveButton!.click();
    await waitFor(
      () => reproRoot()!.querySelector('[data-role="repro-saved"]'),
      "confirmación de plan guardado",
    );
    assertEqual(saveArgs.length, 1, "un guardado explícito");
    assertEqual(
      JSON.stringify(saveArgs[0]),
      JSON.stringify(openArgs[2]),
      "guardar reutiliza token y selección vigentes",
    );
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
  await runTest("Flujo completo de plan, accesibilidad y guardado", testFullPlanFlowAndAccessibility);
  await runTest("Cambio de selección invalida y re-exporta el plan", testSelectionChangeInvalidatesAndReexports);
  await runTest(
    "Editar regiones sensibles sin cambiar ID invalida plan y análisis",
    testPrivacyRegionEditInvalidatesPlanAndAnalysis,
  );
  await runTest("Cambio de sesión ignora respuestas anteriores", testSessionChangeCancelsPreviousPlan);
  await runTest("Errores seguros y respuestas inválidas", testSafeErrors);
  await runTest("Guardado en curso y publicación malformada", testSavePendingAndMalformedPublication);
  const pre = document.getElementById("test-results");
  if (pre) {
    pre.textContent = btoa(unescape(encodeURIComponent(JSON.stringify(results))));
  }
}

void main();
