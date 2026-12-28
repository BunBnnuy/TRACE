import { createRoot, type Root } from "react-dom/client";
import App from "../../src/App";
import "../../src/styles.css";
import {
  createExportResult,
  createV02BundlePayload,
  createV03BundlePayload,
  V02_BUNDLE_TOKEN,
  V02_SESSION_ID,
  V03_BUNDLE_TOKEN,
  ZIP_SHA,
} from "./fixtures";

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

function tick(ms = 0): Promise<void> {
  return new Promise((resolve) => window.setTimeout(resolve, ms));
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
      const visible =
        (document.querySelector(".review-page")?.textContent ?? document.body.textContent ?? "")
          .replace(/\s+/g, " ")
          .slice(0, 420);
      const commands = (w.__TRACE_CALLS__ ?? [])
        .map((call: any) => call.command)
        .join(",");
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
  if (!context) throw new Error("Canvas 2D no disponible en la prueba");
  context.fillStyle = "#2c5be8";
  context.fillRect(0, 0, 2, 2);
  return canvas.toDataURL("image/png");
}

const PNG_DATA_URL = makePngDataUrl();

function baseConfig(overrides: Record<string, unknown> = {}) {
  return {
    pngDataUrl: PNG_DATA_URL,
    interactionState: {
      phase: "idle",
      destination: null,
      targetTitle: null,
      targetHandle: null,
      targetProcessId: null,
      elapsedMs: 0,
      clicks: 0,
      screenshots: 0,
      initialCaptureAvailable: false,
      notice: null,
      stopReason: null,
      exported: null,
      uiaEnabled: false,
      uiaCaptured: 0,
      uiaDegraded: 0,
    },
    ...overrides,
  };
}

function buttonByText(text: string, scope: ParentNode = document): HTMLButtonElement | null {
  return (
    Array.from(scope.querySelectorAll("button")).find((button) =>
      (button.textContent ?? "").replace(/\s+/g, " ").includes(text),
    ) ?? null
  );
}

async function clickButton(text: string, scope: ParentNode = document): Promise<void> {
  const button = await waitFor(() => buttonByText(text, scope), `botón «${text}»`);
  assert(!button.disabled, `el botón «${text}» no debe estar deshabilitado`);
  button.click();
  await tick(10);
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

function reviewTextareas(): HTMLTextAreaElement[] {
  return Array.from(
    document.querySelectorAll<HTMLTextAreaElement>("textarea.trace-review__textarea"),
  );
}

function incidentRoot(): HTMLElement {
  const root = document.querySelector<HTMLElement>(".trace-incident-export");
  assert(root, "sección de exportación de incidente visible");
  return root;
}

function exportButton(): HTMLButtonElement {
  const button = incidentRoot().querySelector<HTMLButtonElement>(
    ".trace-incident-export__export-actions .trace-incident-export__btn--primary",
  );
  assert(button, "botón Exportar incidente visible");
  return button;
}

function callsFor(command: string): any[] {
  return (w.__TRACE_CALLS__ ?? []).filter((call: any) => call.command === command);
}

async function mountApp(rootElement: HTMLElement): Promise<Root> {
  const root = createRoot(rootElement);
  root.render(<App />);
  await waitFor(
    () => (w.__TRACE_CALLS__ ?? []).some((call: any) => call.command === "list_windows"),
    "montaje inicial de App",
  );
  return root;
}

async function unmount(root: Root, rootElement: HTMLElement): Promise<void> {
  root.unmount();
  await tick(30);
  rootElement.innerHTML = "";
}

async function openReviewPackage(): Promise<void> {
  const nav = await waitFor(
    () =>
      Array.from(document.querySelectorAll<HTMLButtonElement>(".app-nav__item")).find((item) =>
        (item.textContent ?? "").includes("Revisar evidencia"),
      ) ?? null,
    "navegación a Revisar evidencia",
  );
  nav.click();
  await waitFor(() => document.querySelector(".review-page"), "página de revisión");
  await clickButton("Abrir paquete local", document.querySelector(".review-page")!);
  await waitFor(
    () => document.querySelector(".trace-incident-export") && document.querySelector(".trace-review"),
    "revisión y exportación de incidente montadas",
  );
}

async function chooseDestination(): Promise<void> {
  const status = incidentRoot().querySelector<HTMLElement>(
    ".trace-incident-export__destination-status",
  );
  assert(status, "estado de destino visible");
  const chooser = incidentRoot().querySelector<HTMLButtonElement>(
    ".trace-incident-export__destination-row .trace-incident-export__btn",
  );
  assert(chooser, "botón de destino visible");
  chooser.click();
  await waitFor(
    () => status.getAttribute("data-destination-selected") === "true",
    "destino opaco seleccionado",
  );
}

function selectScreenshot(id: string): void {
  const row = incidentRoot().querySelector<HTMLElement>(`li[data-screenshot-id="${id}"]`);
  assert(row, `fila de captura ${id}`);
  const checkbox = row.querySelector<HTMLInputElement>('input[type="checkbox"]');
  assert(checkbox, `checkbox de captura ${id}`);
  assert(!checkbox.disabled, `checkbox de captura ${id} habilitado`);
  if (!checkbox.checked) checkbox.click();
}

function scopeText(element: ParentNode | null): string {
  return (element?.textContent ?? "").replace(/\s+/g, " ");
}

async function testV03ExportFlow(rootElement: HTMLElement): Promise<void> {
  const bundle = createV03BundlePayload();
  const loadCalls: any[] = [];
  const exportCalls: any[] = [];
  w.__TRACE_CALLS__ = [];
  w.__TRACE_MOCK__ = baseConfig({
    chooseBundle: bundle,
    loadScreenshot: async (args: any) => {
      loadCalls.push(args);
      return { dataUrl: PNG_DATA_URL };
    },
    chooseIncidentDestination: () => ({
      destinationId: "destino-opaco-v03",
      displayName: "Salida sintética",
    }),
    exportIncident: async (args: any) => {
      exportCalls.push(args);
      return createExportResult(bundle.session, args.submission.request.selected_screenshots);
    },
  });
  const root = await mountApp(rootElement);
  try {
    await openReviewPackage();
    const panelText = scopeText(incidentRoot());
    assert(panelText.includes(bundle.sessionId), "sesión visible en el panel de exportación");
    assert(panelText.includes("Contrato v0.3"), "contrato v0.3 visible en exportación");
    assert(panelText.includes("Sin revisión guardada"), "ausencia de revisión indicada");
    assert(panelText.includes("Revisión guardada") === false, "no inventa revisión guardada");

    await waitFor(() => loadCalls.length >= 2, "miniaturas solicitadas por ID");
    const catalogIds = new Set(bundle.session.screenshots.map((shot) => shot.id));
    assert(
      loadCalls.every(
        (call) => call.token === bundle.token && catalogIds.has(call.screenshot),
      ),
      "las miniaturas solo se piden por ID del catálogo y token del paquete",
    );
    assert(
      exportButton().disabled,
      "sin destino elegido la exportación debe estar deshabilitada",
    );

    await chooseDestination();
    const chooseCalls = callsFor("choose_incident_destination");
    assert(chooseCalls.length === 1, "un solo diálogo nativo de destino");
    assert(
      chooseCalls[0].args === undefined,
      "choose_incident_destination no recibe rutas ni argumentos",
    );
    const destinationText = scopeText(
      incidentRoot().querySelector(".trace-incident-export__destination-status"),
    );
    assert(destinationText.includes("Salida sintética"), "nombre visible del destino");
    assert(!destinationText.includes("C:\\"), "el destino no muestra rutas");

    assert(
      scopeText(incidentRoot()).includes("Ninguna captura seleccionada"),
      "ninguna captura se selecciona por defecto",
    );
    selectScreenshot("captura-02");
    await waitFor(
      () =>
        scopeText(incidentRoot().querySelector(".trace-incident-export__selection-count")).includes(
          "1 captura seleccionada",
        ),
      "selección explícita de una captura",
    );
    const selectedRows = Array.from(
      incidentRoot().querySelectorAll<HTMLElement>(".trace-incident-export__shot--selected"),
    );
    assert(selectedRows.length === 1, "solo una captura marcada");
    assert(
      selectedRows[0].getAttribute("data-screenshot-id") === "captura-02",
      "la captura marcada es captura-02",
    );
    assert(!exportButton().disabled, "con destino y selección se habilita exportar");
    exportButton().click();
    await waitFor(
      () =>
        incidentRoot().querySelector('[data-export-status="success"]'),
      "exportación exitosa",
    );

    assert(exportCalls.length === 1, "una llamada de exportación");
    const args = exportCalls[0];
    assert(args.token === V03_BUNDLE_TOKEN, "token opaco del paquete enviado al backend");
    assert(
      JSON.stringify(Object.keys(args).sort()) === '["submission","token"]',
      "argumentos de exportación solo con token y submission",
    );
    assert(
      JSON.stringify(Object.keys(args.submission).sort()) ===
        '["destinationId","request","review","sessionId"]',
      "submission con forma exacta del contrato",
    );
    assert(args.submission.sessionId === bundle.sessionId, "sessionId opaco");
    assert(args.submission.destinationId === "destino-opaco-v03", "destinationId opaco");
    assert(args.submission.review === null, "sin revisión guardada se envía null");
    assert(
      JSON.stringify(Object.keys(args.submission.request)) === '["selected_screenshots"]',
      "request solo contiene selected_screenshots",
    );
    assert(
      JSON.stringify(args.submission.request.selected_screenshots) === '["captura-02"]',
      "selección explícita exacta por ID",
    );
    assert(!JSON.stringify(args).includes("C:\\\\"), "sin rutas en la petición");

    const successText = scopeText(
      incidentRoot().querySelector('[data-export-status="success"]'),
    );
    assert(successText.includes("Incidente exportado"), "título de éxito");
    assert(successText.includes(`trace-incident-${bundle.sessionId}.zip`), "ZIP visible");
    assert(successText.includes(ZIP_SHA), "SHA-256 del ZIP visible");
    assert(successText.includes("1 captura incluida"), "recuento de capturas incluidas");
    const resultShots = scopeText(
      incidentRoot().querySelector(".trace-incident-export__result-shots"),
    );
    assert(resultShots.includes("captura-02"), "captura seleccionada en el resultado");
    assert(!resultShots.includes("captura-01"), "captura no seleccionada fuera del resultado");
  } finally {
    await unmount(root, rootElement);
  }
}

async function testV02PendingReviewProtection(rootElement: HTMLElement): Promise<void> {
  const bundle = createV02BundlePayload();
  const saveCalls: any[] = [];
  const exportCalls: any[] = [];
  w.__TRACE_CALLS__ = [];
  w.__TRACE_MOCK__ = baseConfig({
    chooseBundle: bundle,
    loadScreenshot: async () => ({ dataUrl: PNG_DATA_URL }),
    saveReview: async (args: any) => {
      saveCalls.push(args);
      return args.review;
    },
    chooseIncidentDestination: () => ({
      destinationId: "destino-opaco-v02",
      displayName: "Salida v0.2",
    }),
    exportIncident: async (args: any) => {
      exportCalls.push(args);
      return createExportResult(bundle.session, args.submission.request.selected_screenshots);
    },
  });
  const root = await mountApp(rootElement);
  try {
    await openReviewPackage();
    const panelText = scopeText(incidentRoot());
    assert(panelText.includes("Contrato v0.2"), "contrato v0.2 visible");
    assert(panelText.includes("Revisión guardada"), "revisión persistida indicada");
    assert(panelText.includes("1"), "marca de bug persistida contada");
    assert(
      scopeText(incidentRoot().querySelector(".trace-incident-export__review-grid")).includes(
        "Incluido",
      ),
      "esperado persistido resumido",
    );

    await chooseDestination();
    assert(!exportButton().disabled, "exportación habilitada con revisión guardada y destino");

    setNativeValue(reviewTextareas()[0], "Cambio pendiente sin guardar");
    await waitFor(
      () =>
        scopeText(document.querySelector(".trace-review__status")).includes(
          "Cambios sin guardar",
        ),
      "estado sucio de la revisión",
    );
    await waitFor(
      () =>
        scopeText(
          incidentRoot().querySelector(".trace-incident-export__notice--warning"),
        ).includes("Guarda la revisión antes de exportar"),
      "aviso de cambios pendientes en exportación",
    );
    assert(exportButton().disabled, "exportación bloqueada con cambios pendientes");
    assert(
      scopeText(incidentRoot()).includes("Notas pendientes"),
      "chip de notas pendientes visible",
    );
    exportButton().click();
    await tick(40);
    assert(
      callsFor("export_incident").length === 0,
      "no se llama al backend con cambios pendientes",
    );

    await clickButton("Guardar revisión", document.querySelector(".trace-review")!);
    await waitFor(
      () =>
        scopeText(document.querySelector(".trace-review__status")).includes(
          "Revisión guardada",
        ),
      "revisión guardada",
    );
    await waitFor(
      () => scopeText(incidentRoot()).includes("Revisión guardada"),
      "panel de exportación sincronizado con revisión guardada",
    );
    await waitFor(
      () => !incidentRoot().querySelector(".trace-incident-export__notice--warning"),
      "aviso de pendientes retirado",
    );
    await waitFor(() => !exportButton().disabled, "exportación rehabilitada tras guardar");
    assert(saveCalls.length === 1, "una llamada de guardado");
    assert(saveCalls[0].token === V02_BUNDLE_TOKEN, "guardado con token del paquete");
    assert(
      JSON.stringify(Object.keys(saveCalls[0]).sort()) === '["review","token"]',
      "guardado solo con token y review",
    );
    assert(
      saveCalls[0].review.expected === "Cambio pendiente sin guardar",
      "guardado de la revisión editada",
    );

    exportButton().click();
    await waitFor(
      () => incidentRoot().querySelector('[data-export-status="success"]'),
      "exportación v0.2 exitosa",
    );
    const savedExportCalls = callsFor("export_incident").map((call) => call.args);
    assert(savedExportCalls.length === 1, "una llamada de exportación tras guardar");
    const args = savedExportCalls[0];
    assert(args.token === V02_BUNDLE_TOKEN, "token de paquete v0.2");
    assert(args.submission.sessionId === V02_SESSION_ID, "sessionId v0.2");
    assert(args.submission.destinationId === "destino-opaco-v02", "destino opaco v0.2");
    assert(
      JSON.stringify(args.submission.request.selected_screenshots) === "[]",
      "selección vacía explícita válida",
    );
    assert(
      JSON.stringify(args.submission.review) ===
        JSON.stringify({
          sessionId: V02_SESSION_ID,
          expected: "Cambio pendiente sin guardar",
          observed: "Observado persistido",
          bugMarkers: [{ eventIndex: 2, atMs: 1250, note: "nota persistida" }],
        }),
      "revisión persistida vigente enviada al backend",
    );
    const successText = scopeText(
      incidentRoot().querySelector('[data-export-status="success"]'),
    );
    assert(successText.includes("Ninguna (paquete sin PNG)"), "paquete sin PNG indicado");
  } finally {
    await unmount(root, rootElement);
  }
}

async function testSafeErrorsAndInvalidDestination(rootElement: HTMLElement): Promise<void> {
  const bundle = createV03BundlePayload();
  w.__TRACE_CALLS__ = [];
  let destinationMode: "invalid" | "valid" = "invalid";
  w.__TRACE_MOCK__ = baseConfig({
    chooseBundle: bundle,
    loadScreenshot: async () => ({ dataUrl: PNG_DATA_URL }),
    chooseIncidentDestination: () => {
      if (destinationMode === "invalid") {
        return {
          destinationId: "C:\\Users\\secreto\\destino",
          displayName: "C:\\Users\\secreto\\destino",
        };
      }
      return { destinationId: "destino-opaco-seguro", displayName: "Salida segura" };
    },
    exportIncident: () => {
      throw "output_already_exists";
    },
  });
  const root = await mountApp(rootElement);
  try {
    await openReviewPackage();
    const chooser = incidentRoot().querySelector<HTMLButtonElement>(
      ".trace-incident-export__destination-row .trace-incident-export__btn",
    );
    assert(chooser, "botón de destino disponible");
    chooser.click();
    await waitFor(
      () =>
        incidentRoot().querySelector('[data-destination-error="true"]'),
      "error de destino inválido",
    );
    assert(
      scopeText(document.querySelector(".review-page")).includes(
        "El destino recibido no es válido",
      ),
      "mensaje estático de destino inválido",
    );
    assert(
      !scopeText(document.querySelector(".review-page")).includes("secreto"),
      "el destino inválido no filtra la ruta recibida",
    );
    const statusAfterInvalid = incidentRoot().querySelector<HTMLElement>(
      ".trace-incident-export__destination-status",
    );
    assert(
      statusAfterInvalid?.getAttribute("data-destination-selected") === "false",
      "un destino inválido no queda seleccionado",
    );

    destinationMode = "valid";
    chooser.click();
    await waitFor(
      () =>
        incidentRoot()
          .querySelector(".trace-incident-export__destination-status")
          ?.getAttribute("data-destination-selected") === "true",
      "destino válido seleccionado tras reintento",
    );

    exportButton().click();
    await waitFor(
      () => incidentRoot().querySelector('[data-export-status="error"]'),
      "error de exportación con código estático",
    );
    const codedError = incidentRoot().querySelector<HTMLElement>(
      '[data-export-status="error"]',
    );
    assert(
      codedError?.getAttribute("data-error-code") === "output_already_exists",
      "código estático de error de exportación",
    );
    assert(
      scopeText(codedError).includes(
        "Ya existe un paquete o ZIP con el nombre de esta sesión",
      ),
      "copy seguro para output_already_exists",
    );

    w.__TRACE_MOCK__.exportIncident = () => {
      throw new Error("C:\\Users\\secreto\\ruta-que-no-debe-filtrarse");
    };
    exportButton().click();
    await waitFor(
      () =>
        scopeText(incidentRoot().querySelector('[data-export-status="error"]')).includes(
          "No se pudo exportar el incidente. Inténtalo de nuevo.",
        ),
      "error crudo traducido a mensaje genérico",
    );
    const genericError = incidentRoot().querySelector<HTMLElement>(
      '[data-export-status="error"]',
    );
    assert(
      genericError?.getAttribute("data-error-code") === null,
      "un error no tipado no se presenta con código inventado",
    );
    assert(
      !scopeText(document.querySelector(".review-page")).includes("secreto"),
      "ningún error crudo filtra rutas al DOM",
    );
    assert(
      !scopeText(document.querySelector(".review-page")).includes("ruta-que-no-debe-filtrarse"),
      "ningún mensaje crudo del backend llega al DOM",
    );

    w.__TRACE_MOCK__.exportIncident = async () => ({ campoInesperado: true });
    exportButton().click();
    await waitFor(
      () =>
        scopeText(incidentRoot().querySelector('[data-export-status="error"]')).includes(
          "La respuesta de exportación no cumple el contrato de trace-incident",
        ),
      "resultado fuera de contrato rechazado",
    );
    assert(
      !incidentRoot().querySelector('[data-export-status="success"]'),
      "un resultado inválido no se muestra como exitoso",
    );

    w.__TRACE_MOCK__.exportIncident = async (args: any) =>
      createExportResult(bundle.session, args.submission.request.selected_screenshots);
    exportButton().click();
    await waitFor(
      () => incidentRoot().querySelector('[data-export-status="success"]'),
      "reintento válido exitoso",
    );
    const exportCalls = callsFor("export_incident");
    assert(exportCalls.length === 4, "cuatro intentos de exportación registrados");
    for (const call of exportCalls) {
      assert(call.args.token === V03_BUNDLE_TOKEN, "token de paquete en cada intento");
      assert(
        JSON.stringify(Object.keys(call.args).sort()) === '["submission","token"]',
        "petición de exportación sin campos adicionales",
      );
      assert(
        JSON.stringify(Object.keys(call.args.submission).sort()) ===
          '["destinationId","request","review","sessionId"]',
        "submission acotado en cada intento",
      );
      assert(
        JSON.stringify(Object.keys(call.args.submission.request)) ===
          '["selected_screenshots"]',
        "request acotado en cada intento",
      );
      assert(
        call.args.submission.destinationId === "destino-opaco-seguro",
        "solo se envía el destino opaco",
      );
    }
  } finally {
    await unmount(root, rootElement);
  }
}

async function run(): Promise<void> {
  const rootElement = document.getElementById("root");
  assert(rootElement, "contenedor raíz de la prueba");
  const tests: Array<[string, (rootElement: HTMLElement) => Promise<void>]> = [
    ["v0.3: token, miniaturas por ID, selección explícita, destino y exportación", testV03ExportFlow],
    ["v0.2: revisión persistida, bloqueo de cambios pendientes y guardado", testV02PendingReviewProtection],
    ["errores seguros y destino opaco inválido sin filtrar rutas", testSafeErrorsAndInvalidDestination],
  ];
  for (const [name, test] of tests) {
    try {
      await test(rootElement);
      results.passed += 1;
      results.completed.push(name);
    } catch (error) {
      results.failed += 1;
      results.errors.push(`${name}: ${error instanceof Error ? error.message : String(error)}`);
    }
  }
  const output = document.getElementById("test-results");
  if (output) {
    output.textContent = btoa(unescape(encodeURIComponent(JSON.stringify(results))));
  }
  document.title = results.failed === 0 ? "TRACE_INCIDENT_INTEGRATION_UI_OK" : "TRACE_INCIDENT_INTEGRATION_UI_FAIL";
}

void run().catch((error) => {
  results.failed += 1;
  results.errors.push(`Error inesperado: ${error instanceof Error ? error.message : String(error)}`);
  const output = document.getElementById("test-results");
  if (output) {
    output.textContent = btoa(unescape(encodeURIComponent(JSON.stringify(results))));
  }
  document.title = "TRACE_INCIDENT_INTEGRATION_UI_FAIL";
});
