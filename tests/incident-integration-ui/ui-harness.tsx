import { createRoot, type Root } from "react-dom/client";
import App from "../../src/App";
import "../../src/styles.css";
import type {
  LogPreview,
  LogPreviewQuery,
  SavedApplicationLogs,
} from "../../src/features/logs";
import type { IncidentExportedLogEntry } from "../../src/features/incident-export";
import { createExactPreview } from "../log-preview/fixtures";
import {
  createExportResult,
  createV02BundlePayload,
  createV03BundlePayload,
  V02_BUNDLE_TOKEN,
  V02_SESSION_ID,
  V03_BUNDLE_TOKEN,
  V03_SESSION_ID,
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
    () =>
      document.querySelector(".trace-incident-export") &&
      document.querySelector(".trace-review") &&
      document.querySelector(".trace-logs-review"),
    "revisión, logs y exportación de incidente montados",
  );
}

function logRoot(): HTMLElement {
  const root = document.querySelector<HTMLElement>(
    ".trace-logs-review:not(.trace-logs-review__saved-shell)",
  );
  assert(root, "panel de logs de aplicación visible");
  return root;
}

function logText(): string {
  return Array.from(document.querySelectorAll(".trace-logs-review"))
    .map((node) => scopeText(node))
    .join(" ");
}

function logEntryCheckbox(entryId: string): HTMLInputElement {
  const checkbox = logRoot().querySelector<HTMLInputElement>(
    `input[aria-label="Adjuntar entrada ${entryId}"]`,
  );
  assert(checkbox, `casilla de entrada de log ${entryId}`);
  return checkbox;
}

function cloneValue<T>(value: T): T {
  return JSON.parse(JSON.stringify(value)) as T;
}

function previewForQuery(
  base: LogPreview,
  query: LogPreviewQuery,
  prefix: string,
): LogPreview {
  const preview = cloneValue(base);
  preview.session_id = query.sessionId;
  preview.policy.filters.minimum_level = query.minimumLevel;
  if (query.proximityWindowMs === undefined) {
    delete preview.policy.proximity_window_ms;
  } else {
    preview.policy.proximity_window_ms = query.proximityWindowMs;
  }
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

function savedLogsFromPreview(
  preview: LogPreview,
  entries: LogPreview["entries"],
): SavedApplicationLogs {
  return {
    savedVersion: "1",
    sessionId: preview.session_id,
    policy: cloneValue(preview.policy),
    entries: cloneValue(entries),
  };
}

function exportedLogEntriesFor(
  selectedIds: readonly string[],
  saved: SavedApplicationLogs | null,
): IncidentExportedLogEntry[] {
  if (!saved) return [];
  const chosen = new Set(selectedIds);
  return saved.entries
    .filter((entry) => chosen.has(entry.entry_id))
    .map((entry) => ({
      entry_id: entry.entry_id,
      at_ms: entry.at_ms,
      timestamp_utc: entry.timestamp_utc,
      level: entry.level,
      source_id: entry.source_id,
      correlated_evidence_count: entry.correlated_evidence.length,
    }));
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
      return createExportResult(bundle.session, args.submission.request.selected_screenshots, []);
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
      JSON.stringify(Object.keys(args.submission.request)) ===
        '["selected_screenshots","selected_log_entries"]',
      "request contiene capturas y selección opcional de logs",
    );
    assert(
      JSON.stringify(args.submission.request.selected_screenshots) === '["captura-02"]',
      "selección explícita exacta por ID",
    );
    assert(
      JSON.stringify(args.submission.request.selected_log_entries) === "[]",
      "sin selección de logs por defecto",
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
      return createExportResult(bundle.session, args.submission.request.selected_screenshots, []);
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
      JSON.stringify(args.submission.request.selected_log_entries) === "[]",
      "sin selección de logs explícita",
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
      createExportResult(bundle.session, args.submission.request.selected_screenshots, []);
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
          '["selected_screenshots","selected_log_entries"]',
        "request acotado en cada intento",
      );
      assert(
        JSON.stringify(call.args.submission.request.selected_log_entries) === "[]",
        "sin logs en intentos sin selección",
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

async function testCombinedPanelsPendingAndUnblock(rootElement: HTMLElement): Promise<void> {
  const bundle = createV02BundlePayload();
  let savedLogs: SavedApplicationLogs | null = null;
  let previewCounter = 0;
  const storedPreviews = new Map<string, LogPreview>();
  w.__TRACE_CALLS__ = [];
  w.__TRACE_MOCK__ = baseConfig({
    chooseBundle: bundle,
    loadScreenshot: async () => ({ dataUrl: PNG_DATA_URL }),
    saveReview: async (args: any) => args.review,
    chooseIncidentDestination: () => ({
      destinationId: "destino-combinado-v02",
      displayName: "Salida combinada",
    }),
    exportIncident: async (args: any) =>
      createExportResult(
        bundle.session,
        args.submission.request.selected_screenshots,
        exportedLogEntriesFor(args.submission.request.selected_log_entries, savedLogs),
      ),
    openSavedLogs: () => savedLogs,
    chooseLogSources: () => ({ selectionId: "selection-combinada-1", count: 1 }),
    previewLogs: (args: any) => {
      previewCounter += 1;
      const previewId = `preview-combinada-${previewCounter}`;
      const preview = previewForQuery(createExactPreview(), args.request, "entry");
      storedPreviews.set(previewId, preview);
      return { previewId, preview };
    },
    saveLogs: (args: any) => {
      const preview = storedPreviews.get(args.request.previewId);
      assert(preview, "vista previa vigente para guardar logs");
      const chosen = new Set<string>(args.request.entryIds);
      savedLogs = savedLogsFromPreview(
        preview,
        preview.entries.filter((entry) => chosen.has(entry.entry_id)),
      );
      return savedLogs;
    },
  });
  const root = await mountApp(rootElement);
  try {
    await openReviewPackage();
    await waitFor(
      () =>
        logText().includes(
          "Todavía no hay ninguna selección guardada en logs.json.",
        ),
      "panel de logs cargado en la sesión abierta",
    );
    await waitFor(
      () => callsFor("open_saved_application_logs").length === 1,
      "reapertura de logs.json solicitada",
    );

    const pageText = scopeText(document.querySelector(".review-page"));
    assert(document.querySelector(".trace-review"), "panel de revisión de sesión visible");
    assert(document.querySelector(".trace-logs-review"), "panel de logs visible");
    assert(document.querySelector(".trace-incident-export"), "panel de exportación visible");
    assert(pageText.includes("Revisión de sesión"), "título de revisión de sesión visible");
    assert(pageText.includes("Revisión de logs de aplicación"), "título de logs visible");
    assert(pageText.includes("Exportar incidente"), "título de exportación visible");
    assert(pageText.includes("El paquete no incluye logs"), "exclusión de logs anunciada");

    await chooseDestination();
    await waitFor(() => !exportButton().disabled, "exportación habilitada sin cambios pendientes");
    assert(
      scopeText(incidentRoot()).includes("Ninguna captura seleccionada"),
      "ninguna captura se selecciona por defecto",
    );

    setNativeValue(reviewTextareas()[0], "Nota pendiente combinada");
    await waitFor(
      () =>
        scopeText(document.querySelector(".trace-review__status")).includes(
          "Cambios sin guardar",
        ),
      "nota pendiente marcada",
    );
    await waitFor(
      () =>
        exportButton().disabled &&
        incidentRoot().querySelector(".trace-incident-export__notice--warning"),
      "exportación bloqueada por nota pendiente",
    );
    await waitFor(
      () => document.querySelector(".app-nav__dirty"),
      "indicador global sucio por nota",
    );
    exportButton().click();
    await tick(40);
    assert(callsFor("export_incident").length === 0, "no se exporta con nota pendiente");
    await clickButton("Descartar cambios", document.querySelector(".trace-review")!);
    await waitFor(
      () =>
        !exportButton().disabled &&
        !incidentRoot().querySelector(".trace-incident-export__notice--warning"),
      "exportación desbloqueada al descartar nota",
    );
    await waitFor(
      () => !document.querySelector(".app-nav__dirty"),
      "indicador global limpio tras descartar nota",
    );
    assert(
      reviewTextareas()[0].value === "Esperado persistido",
      "descarte restaura la nota guardada",
    );

    setNativeValue(reviewTextareas()[0], "Nota guardada combinada");
    await waitFor(
      () =>
        scopeText(document.querySelector(".trace-review__status")).includes(
          "Cambios sin guardar",
        ),
      "segunda nota pendiente",
    );
    await waitFor(() => exportButton().disabled, "exportación bloqueada por segunda nota");
    await clickButton("Guardar revisión", document.querySelector(".trace-review")!);
    await waitFor(
      () =>
        scopeText(document.querySelector(".trace-review__status")).includes(
          "Revisión guardada",
        ),
      "nota guardada",
    );
    await waitFor(
      () => !exportButton().disabled,
      "exportación desbloqueada al guardar nota",
    );
    assert(callsFor("save_review").length === 1, "un guardado de revisión");
    assert(
      callsFor("save_review")[0].args.review.expected === "Nota guardada combinada",
      "revisión guardada enviada al backend",
    );

    await clickButton("Elegir archivos de log", logRoot());
    await waitFor(
      () => logText().includes("1 archivo seleccionado"),
      "archivo de log seleccionado",
    );
    await clickButton("Generar vista previa", logRoot());
    await waitFor(
      () => logText().includes("Mostrando 2 de 2 entradas"),
      "vista previa de logs visible",
    );
    const logCheckboxes = Array.from(
      logRoot().querySelectorAll<HTMLInputElement>(
        '.trace-logs-review__entry input[type="checkbox"]',
      ),
    );
    assert(logCheckboxes.length === 2, "dos entradas de log disponibles");
    assert(
      logCheckboxes.every((checkbox) => !checkbox.checked),
      "ninguna entrada de log preseleccionada por defecto",
    );
    assert(
      !exportButton().disabled,
      "la vista previa sin selección no bloquea la exportación",
    );

    logEntryCheckbox("entry-1").click();
    await waitFor(
      () =>
        logText().includes("1 entrada seleccionada") &&
        document.querySelector(".app-nav__dirty"),
      "selección de log pendiente marcada",
    );
    await waitFor(
      () =>
        exportButton().disabled &&
        incidentRoot().querySelector(".trace-incident-export__notice--warning"),
      "exportación bloqueada por selección de logs",
    );
    exportButton().click();
    await tick(40);
    assert(
      callsFor("export_incident").length === 0,
      "no se exporta con selección de logs pendiente",
    );

    await clickButton("Guardar selección (1)", logRoot());
    await waitFor(
      () =>
        !exportButton().disabled &&
        !incidentRoot().querySelector(".trace-incident-export__notice--warning"),
      "exportación desbloqueada al guardar selección de logs",
    );
    await waitFor(
      () => !document.querySelector(".app-nav__dirty"),
      "indicador global limpio tras guardar logs",
    );
    const logSaveCalls = callsFor("save_application_log_entries");
    assert(logSaveCalls.length === 1, "un guardado de logs");
    assert(
      JSON.stringify(logSaveCalls[0].args.request.entryIds) === '["entry-1"]',
      "selección explícita de log guardada",
    );

    logEntryCheckbox("entry-2").click();
    await waitFor(
      () =>
        logText().includes("2 entradas seleccionadas") &&
        exportButton().disabled,
      "segunda selección de logs pendiente",
    );
    await clickButton("Limpiar selección", logRoot());
    await waitFor(
      () =>
        !exportButton().disabled &&
        logText().includes("Ninguna entrada seleccionada"),
      "exportación desbloqueada al limpiar selección de logs",
    );
    await waitFor(
      () => !document.querySelector(".app-nav__dirty"),
      "indicador global limpio tras limpiar logs",
    );

    exportButton().click();
    await waitFor(
      () => incidentRoot().querySelector('[data-export-status="success"]'),
      "exportación combinada exitosa",
    );
    const exportCalls = callsFor("export_incident");
    assert(exportCalls.length === 1, "una exportación final");
    const submission = exportCalls[0].args.submission;
    assert(
      JSON.stringify(Object.keys(submission).sort()) ===
        '["destinationId","request","review","sessionId"]',
      "submission de exportación acotado",
    );
    assert(
      JSON.stringify(Object.keys(submission.request)) ===
        '["selected_screenshots","selected_log_entries"]',
      "request contiene capturas y selección opcional de logs",
    );
    assert(
      JSON.stringify(submission.request.selected_screenshots) === "[]",
      "exportación sin capturas por defecto",
    );
    assert(
      JSON.stringify(submission.request.selected_log_entries) === "[]",
      "exportación sin entradas de log seleccionadas por defecto",
    );
    assert(
      submission.review.expected === "Nota guardada combinada",
      "revisión guardada viaja al exportar",
    );
    assert(
      !JSON.stringify(exportCalls[0].args).includes("C:\\\\"),
      "sin rutas en la petición de exportación",
    );
  } finally {
    await unmount(root, rootElement);
  }
}

async function testCombinedSessionChangeAndDiscard(rootElement: HTMLElement): Promise<void> {
  const first = createV02BundlePayload();
  const second = createV03BundlePayload();
  let chooseCount = 0;
  let previewCounter = 0;
  const confirmMessages: string[] = [];
  const confirmState = { result: false };
  const originalConfirm = window.confirm;
  window.confirm = (message?: string) => {
    confirmMessages.push(String(message ?? ""));
    return confirmState.result;
  };
  w.__TRACE_CALLS__ = [];
  w.__TRACE_MOCK__ = baseConfig({
    chooseHandler: async () => (chooseCount++ === 0 ? first : second),
    loadScreenshot: async () => ({ dataUrl: PNG_DATA_URL }),
    chooseIncidentDestination: () => ({
      destinationId: "destino-cambio-sesion",
      displayName: "Salida cambio",
    }),
    openSavedLogs: () => null,
    chooseLogSources: () => ({ selectionId: "selection-cambio-1", count: 1 }),
    previewLogs: (args: any) => {
      previewCounter += 1;
      return {
        previewId: `preview-cambio-${previewCounter}`,
        preview: previewForQuery(createExactPreview(), args.request, "entry"),
      };
    },
  });
  const root = await mountApp(rootElement);
  try {
    await openReviewPackage();
    await waitFor(
      () => callsFor("open_saved_application_logs").length === 1,
      "logs de primera sesión abiertos",
    );
    await chooseDestination();
    await waitFor(() => !exportButton().disabled, "exportación inicial habilitada");
    await clickButton("Elegir archivos de log", logRoot());
    await waitFor(
      () => logText().includes("1 archivo seleccionado"),
      "fuente de log elegida",
    );
    await clickButton("Generar vista previa", logRoot());
    await waitFor(
      () => logText().includes("Mostrando 2 de 2 entradas"),
      "vista previa de primera sesión",
    );
    logEntryCheckbox("entry-1").click();
    await waitFor(
      () => exportButton().disabled && document.querySelector(".app-nav__dirty"),
      "selección de logs pendiente bloquea y marca global",
    );

    await clickButton("Abrir otro paquete local", document.querySelector(".review-page")!);
    await waitFor(
      () => confirmMessages.length === 1,
      "confirmación de descarte por selección de logs",
    );
    assert(
      confirmMessages[0].includes("cambios sin guardar"),
      "confirmación de cambios combinados",
    );
    assert(
      callsFor("choose_review_bundle").length === 1,
      "cancelar no abre otro paquete",
    );
    assert(
      scopeText(incidentRoot()).includes(V02_SESSION_ID),
      "primera sesión conservada tras cancelar",
    );
    assert(exportButton().disabled, "bloqueo conservado tras cancelar descarte");

    confirmState.result = true;
    await clickButton("Abrir otro paquete local", document.querySelector(".review-page")!);
    await waitFor(
      () =>
        scopeText(incidentRoot()).includes(V03_SESSION_ID) &&
        callsFor("choose_review_bundle").length === 2,
      "segunda sesión abierta tras confirmar descarte",
    );
    assert(confirmMessages.length === 2, "segunda confirmación de descarte");
    await waitFor(
      () =>
        callsFor("open_saved_application_logs").some(
          (call) => call.args.token === V03_BUNDLE_TOKEN,
        ),
      "logs de segunda sesión solicitados con su token",
    );
    await waitFor(
      () => !document.querySelector(".app-nav__dirty"),
      "estado global limpio en la segunda sesión",
    );
    assert(
      !incidentRoot().querySelector(".trace-incident-export__notice--warning"),
      "segunda sesión sin bloqueo heredado",
    );
    assert(
      logText().includes("Ningún archivo seleccionado todavía."),
      "panel de logs reiniciado",
    );
    assert(
      scopeText(incidentRoot()).includes("Contrato v0.3"),
      "exportación actualizada a v0.3",
    );
    await chooseDestination();
    await waitFor(
      () => !exportButton().disabled,
      "exportación de segunda sesión habilitada sin residuos",
    );
    assert(
      callsFor("export_incident").length === 0,
      "sin exportaciones accidentales al cambiar de sesión",
    );
  } finally {
    window.confirm = originalConfirm;
    await unmount(root, rootElement);
  }
}

function incidentLogSection(): HTMLElement {
  const section = incidentRoot().querySelector<HTMLElement>(
    '[data-incident-logs-section="true"]',
  );
  assert(section, "sección de logs guardados en exportación");
  return section;
}

function savedLogCheckbox(entryId: string): HTMLInputElement {
  const checkbox = incidentLogSection().querySelector<HTMLInputElement>(
    `li[data-log-entry-id="${entryId}"] input[type="checkbox"]`,
  );
  assert(checkbox, `casilla de log guardado ${entryId}`);
  return checkbox;
}

function savedLogsForSession(sessionId: string, prefix: string): SavedApplicationLogs {
  const preview = previewForQuery(
    createExactPreview(),
    { sessionId, selectionId: "selection-fixture", minimumLevel: "info" },
    prefix,
  );
  return savedLogsFromPreview(preview, preview.entries);
}

async function testSavedLogsNoSelectionAndPartialSelection(
  rootElement: HTMLElement,
): Promise<void> {
  const bundle = createV02BundlePayload();
  const savedLogs = savedLogsForSession(V02_SESSION_ID, "entry");
  const exportCalls: any[] = [];
  w.__TRACE_CALLS__ = [];
  w.__TRACE_MOCK__ = baseConfig({
    chooseBundle: bundle,
    loadScreenshot: async () => ({ dataUrl: PNG_DATA_URL }),
    openSavedLogs: () => savedLogs,
    chooseIncidentDestination: () => ({
      destinationId: "destino-logs-parcial",
      displayName: "Salida logs parcial",
    }),
    exportIncident: async (args: any) => {
      exportCalls.push(args);
      return createExportResult(
        bundle.session,
        args.submission.request.selected_screenshots,
        exportedLogEntriesFor(args.submission.request.selected_log_entries, savedLogs),
      );
    },
  });
  const root = await mountApp(rootElement);
  try {
    await openReviewPackage();
    await waitFor(
      () =>
        incidentLogSection().querySelectorAll("li[data-log-entry-id]").length === 2,
      "entradas guardadas visibles en exportación",
    );
    const logSection = incidentLogSection();
    const boxes = Array.from(
      logSection.querySelectorAll<HTMLInputElement>(
        'li[data-log-entry-id] input[type="checkbox"]',
      ),
    );
    assert(boxes.length === 2, "dos entradas guardadas listadas");
    assert(
      boxes.every((checkbox) => !checkbox.checked),
      "ninguna entrada de log seleccionada por defecto",
    );
    assert(
      scopeText(logSection).includes("Ninguna entrada de log seleccionada"),
      "contador de logs vacío por defecto",
    );
    assert(
      scopeText(logSection).includes("Aviso sintético password=[REDACTADO]"),
      "solo se muestra el mensaje guardado y saneado",
    );
    assert(
      scopeText(logSection).includes("filtered-logs.json") &&
        scopeText(logSection).includes("LOG_REFERENCES.md"),
      "se anuncian los artefactos de logs solo al seleccionar",
    );

    await chooseDestination();
    await waitFor(
      () => !exportButton().disabled,
      "exportación sin logs habilitada con destino",
    );
    exportButton().click();
    await waitFor(
      () => incidentRoot().querySelector('[data-export-status="success"]'),
      "exportación sin logs por defecto",
    );
    assert(exportCalls.length === 1, "una exportación sin logs por defecto");
    const firstSubmission = exportCalls[0].submission;
    assert(
      JSON.stringify(firstSubmission.request) ===
        JSON.stringify({ selected_screenshots: [], selected_log_entries: [] }),
      "sin selección se conserva la exportación sin logs",
    );
    let successText = scopeText(
      incidentRoot().querySelector('[data-export-status="success"]'),
    );
    assert(
      successText.includes("Ninguno (paquete sin logs)"),
      "el éxito indica paquete sin logs",
    );

    savedLogCheckbox("entry-2").click();
    await waitFor(
      () =>
        scopeText(incidentLogSection()).includes(
          "1 entrada de log seleccionada de 2",
        ),
      "selección parcial de una de dos entradas",
    );
    await waitFor(
      () => !incidentRoot().querySelector('[data-export-status="success"]'),
      "el éxito se limpia al seleccionar una entrada de log",
    );
    exportButton().click();
    await waitFor(
      () => incidentRoot().querySelector('[data-export-status="success"]'),
      "exportación parcial de logs exitosa",
    );
    const totalAfterPartial = exportCalls.length as number;
    assert(totalAfterPartial === 2, "segunda exportación con logs");
    const secondArgs = exportCalls[1];
    const secondSubmission = secondArgs.submission;
    assert(secondSubmission.sessionId === V02_SESSION_ID, "sesión opaca en envío");
    assert(
      JSON.stringify(secondSubmission.request) ===
        JSON.stringify({
          selected_screenshots: [],
          selected_log_entries: ["entry-2"],
        }),
      "solo se envía la entrada elegida por ID",
    );
    assert(
      !JSON.stringify(secondSubmission).includes("Aviso sintético") &&
        !JSON.stringify(secondSubmission).includes("password="),
      "la petición no transporte mensajes de logs",
    );
    assert(
      !JSON.stringify(secondArgs).includes("C:\\\\") &&
        !JSON.stringify(secondArgs).includes("logs.json"),
      "sin rutas ni logs.json en la petición",
    );
    successText = scopeText(
      incidentRoot().querySelector('[data-export-status="success"]'),
    );
    assert(
      successText.includes("1 entrada de log incluida"),
      "el éxito indica una entrada de log incluida",
    );
    const resultLogs = scopeText(
      incidentRoot().querySelector(".trace-incident-export__result-logs"),
    );
    assert(resultLogs.includes("entry-2"), "resultado muestra la entrada elegida");
    assert(!resultLogs.includes("entry-1"), "resultado omite la entrada no elegida");
  } finally {
    await unmount(root, rootElement);
  }
}

async function testSavedLogsReplacementInvalidatesSelection(
  rootElement: HTMLElement,
): Promise<void> {
  const bundle = createV02BundlePayload();
  const originalConfirm = window.confirm;
  window.confirm = () => true;
  let savedLogs: SavedApplicationLogs | null = savedLogsForSession(
    V02_SESSION_ID,
    "viejo",
  );
  let previewCounter = 0;
  const storedPreviews = new Map<string, LogPreview>();
  const exportCalls: any[] = [];
  w.__TRACE_CALLS__ = [];
  w.__TRACE_MOCK__ = baseConfig({
    chooseBundle: bundle,
    loadScreenshot: async () => ({ dataUrl: PNG_DATA_URL }),
    openSavedLogs: () => savedLogs,
    chooseIncidentDestination: () => ({
      destinationId: "destino-logs-reemplazo",
      displayName: "Salida reemplazo",
    }),
    chooseLogSources: () => ({ selectionId: "selection-reemplazo-1", count: 1 }),
    previewLogs: (args: any) => {
      previewCounter += 1;
      const previewId = `preview-reemplazo-${previewCounter}`;
      const preview = previewForQuery(createExactPreview(), args.request, "nuevo");
      storedPreviews.set(previewId, preview);
      return { previewId, preview };
    },
    saveLogs: (args: any) => {
      const preview = storedPreviews.get(args.request.previewId);
      assert(preview, "vista previa vigente para reemplazar logs");
      const chosen = new Set<string>(args.request.entryIds);
      savedLogs = savedLogsFromPreview(
        preview,
        preview.entries.filter((entry) => chosen.has(entry.entry_id)),
      );
      return savedLogs;
    },
    exportIncident: async (args: any) => {
      exportCalls.push(args);
      return createExportResult(
        bundle.session,
        args.submission.request.selected_screenshots,
        exportedLogEntriesFor(args.submission.request.selected_log_entries, savedLogs),
      );
    },
  });
  const root = await mountApp(rootElement);
  try {
    await openReviewPackage();
    await waitFor(
      () =>
        incidentLogSection().querySelector(
          'li[data-log-entry-id="viejo-1"] input[type="checkbox"]',
        ),
      "entrada guardada inicial visible",
    );
    await chooseDestination();
    savedLogCheckbox("viejo-1").click();
    await waitFor(
      () =>
        scopeText(incidentLogSection()).includes(
          "1 entrada de log seleccionada de 2",
        ),
      "selección inicial de log guardado",
    );
    assert(!exportButton().disabled, "exportación habilitada con selección inicial");

    await clickButton("Elegir archivos de log", logRoot());
    await waitFor(
      () => logText().includes("1 archivo seleccionado"),
      "fuente de reemplazo elegida",
    );
    await clickButton("Generar vista previa", logRoot());
    await waitFor(
      () => logText().includes("Mostrando 2 de 2 entradas"),
      "vista previa de reemplazo",
    );
    logEntryCheckbox("nuevo-1").click();
    await waitFor(
      () =>
        exportButton().disabled &&
        incidentRoot().querySelector(".trace-incident-export__notice--warning"),
      "selección de logs pendiente bloquea exportación",
    );
    await clickButton("Guardar selección (1)", logRoot());
    await waitFor(
      () =>
        incidentLogSection().querySelector('[data-log-selection-stale="true"]'),
      "reemplazo de logs.json invalida la selección anterior",
    );
    await waitFor(
      () => !document.querySelector(".app-nav__dirty"),
      "estado global limpio tras guardar reemplazo",
    );
    assert(
      scopeText(incidentLogSection()).includes("obsoleta"),
      "aviso explícito de selección obsoleta",
    );
    assert(
      !incidentLogSection().querySelector('li[data-log-entry-id="viejo-1"]'),
      "entrada anterior ya no se muestra",
    );
    const replacementCheckbox = savedLogCheckbox("nuevo-1");
    assert(!replacementCheckbox.checked, "nueva entrada no queda preseleccionada");
    assert(replacementCheckbox.disabled, "casilla bloqueada mientras la selección es obsoleta");
    assert(exportButton().disabled, "exportación bloqueada ante selección obsoleta");
    exportButton().click();
    await tick(40);
    assert(exportCalls.length === 0, "no se exporta con selección obsoleta");

    await clickButton("Quitar selección", incidentLogSection());
    await waitFor(
      () => !incidentLogSection().querySelector('[data-log-selection-stale="true"]'),
      "selección obsoleta descartada",
    );
    await waitFor(
      () => !exportButton().disabled,
      "exportación rehabilitada tras descartar selección obsoleta",
    );
    savedLogCheckbox("nuevo-1").click();
    await waitFor(
      () =>
        scopeText(incidentLogSection()).includes(
          "1 entrada de log seleccionada de 1",
        ),
      "nueva entrada guardada seleccionada",
    );
    exportButton().click();
    await waitFor(
      () => incidentRoot().querySelector('[data-export-status="success"]'),
      "exportación con logs reemplazados exitosa",
    );
    const totalAfterReplacement = exportCalls.length as number;
    assert(totalAfterReplacement === 1, "una exportación tras reemplazo");
    const submission = exportCalls[0].submission;
    assert(
      JSON.stringify(submission.request.selected_log_entries) === '["nuevo-1"]',
      "solo se exporta la entrada del reemplazo",
    );
    const successText = scopeText(
      incidentRoot().querySelector('[data-export-status="success"]'),
    );
    assert(successText.includes("1 entrada de log incluida"), "una entrada incluida");
    const resultLogs = scopeText(
      incidentRoot().querySelector(".trace-incident-export__result-logs"),
    );
    assert(resultLogs.includes("nuevo-1"), "resultado con entrada nueva");
    assert(!resultLogs.includes("viejo-1"), "resultado sin entrada obsoleta");
  } finally {
    window.confirm = originalConfirm;
    await unmount(root, rootElement);
  }
}

async function testSavedLogsBackendErrors(
  rootElement: HTMLElement,
): Promise<void> {
  const bundle = createV02BundlePayload();
  const savedLogs = savedLogsForSession(V02_SESSION_ID, "entry");
  let exportMode: "error" | "ok" = "error";
  const exportCalls: any[] = [];
  w.__TRACE_CALLS__ = [];
  w.__TRACE_MOCK__ = baseConfig({
    chooseBundle: bundle,
    loadScreenshot: async () => ({ dataUrl: PNG_DATA_URL }),
    openSavedLogs: () => savedLogs,
    chooseIncidentDestination: () => ({
      destinationId: "destino-logs-err-backend",
      displayName: "Salida error backend",
    }),
    exportIncident: async (args: any) => {
      exportCalls.push(args);
      if (exportMode === "error") {
        throw {
          code: "unknown_selected_log_entry",
          message: "C:\\Users\\secreto\\logs.json",
        };
      }
      return createExportResult(
        bundle.session,
        args.submission.request.selected_screenshots,
        exportedLogEntriesFor(args.submission.request.selected_log_entries, savedLogs),
      );
    },
  });
  const root = await mountApp(rootElement);
  try {
    await openReviewPackage();
    await waitFor(
      () =>
        incidentLogSection().querySelector(
          'li[data-log-entry-id="entry-1"] input[type="checkbox"]',
        ),
      "entrada guardada válida visible",
    );
    await chooseDestination();
    savedLogCheckbox("entry-1").click();
    await waitFor(
      () => scopeText(incidentLogSection()).includes("1 entrada de log seleccionada"),
      "entrada guardada seleccionada antes del error",
    );
    exportButton().click();
    await waitFor(
      () => incidentRoot().querySelector('[data-export-status="error"]'),
      "error de entrada desconocida en backend",
    );
    const codedError = incidentRoot().querySelector<HTMLElement>(
      '[data-export-status="error"]',
    );
    assert(
      codedError?.getAttribute("data-error-code") === "unknown_selected_log_entry",
      "código estático de entrada de log desconocida",
    );
    assert(
      scopeText(codedError).includes("ya no existe en logs.json"),
      "copy seguro para entrada de log desconocida",
    );
    assert(
      !scopeText(incidentRoot()).includes("secreto"),
      "el error de backend no filtra rutas",
    );
    assert(!incidentRoot().querySelector('[data-export-status="success"]'), "sin éxito tras error");

    exportMode = "ok";
    exportButton().click();
    await waitFor(
      () => incidentRoot().querySelector('[data-export-status="success"]'),
      "reintento exitoso tras error de logs",
    );
    const totalAfterRetry = exportCalls.length as number;
    assert(totalAfterRetry === 2, "dos intentos de exportación con logs");
    assert(
      JSON.stringify(exportCalls[1].submission.request.selected_log_entries) ===
        '["entry-1"]',
      "reintento con la entrada elegida",
    );
  } finally {
    await unmount(root, rootElement);
  }
}

async function testPrivacyRegionsFlowAndExportError(rootElement: HTMLElement): Promise<void> {
  const bundle = createV03BundlePayload();
  const exportCalls: any[] = [];
  let exportMode: "error" | "ok" = "error";
  w.__TRACE_CALLS__ = [];
  w.__TRACE_MOCK__ = baseConfig({
    chooseBundle: bundle,
    loadScreenshot: async () => ({
      dataUrl: PNG_DATA_URL,
      width: 4,
      height: 4,
      sha256: "ab".repeat(32),
      integrity: "verified",
    }),
    chooseIncidentDestination: () => ({
      destinationId: "destino-opaco-privacidad",
      displayName: "Salida privacidad",
    }),
    exportIncident: async (args: any) => {
      exportCalls.push(args);
      if (exportMode === "error") {
        throw { code: "privacy_redaction_failed" };
      }
      const base = createExportResult(
        bundle.session,
        args.submission.request.selected_screenshots,
        [],
      );
      return {
        ...base,
        selected_screenshots: base.selected_screenshots.map((shot) => ({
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
  });
  const root = await mountApp(rootElement);
  try {
    await openReviewPackage();
    await chooseDestination();
    selectScreenshot("captura-02");
    await waitFor(
      () =>
        scopeText(incidentRoot().querySelector(".trace-incident-export__selection-count")).includes(
          "1 captura seleccionada",
        ),
      "captura seleccionada para privacidad",
    );
    const editButton = incidentRoot().querySelector<HTMLButtonElement>(
      'li[data-screenshot-id="captura-02"] [data-action="edit-privacy"]',
    );
    assert(editButton, "botón de regiones sensibles de la captura seleccionada");
    editButton.click();
    await waitFor(
      () =>
        incidentRoot().querySelector(
          '[data-role="privacy-panel"] .trace-privacy [data-role="canvas"]',
        ),
      "editor de regiones sensibles integrado en el panel real",
    );
    const privacyEditor = incidentRoot().querySelector<HTMLElement>(
      '[data-role="privacy-panel"] .trace-privacy',
    );
    assert(privacyEditor, "editor de privacidad visible");
    const addRegion = privacyEditor.querySelector<HTMLButtonElement>(
      '[data-action="add-region"]',
    );
    assert(addRegion, "botón añadir región");
    addRegion.click();
    await waitFor(
      () =>
        incidentRoot().querySelector(
          'li[data-screenshot-id="captura-02"] [data-privacy-status="pending"]',
        ),
      "región marcada sin confirmar",
    );
    assert(exportButton().disabled, "exportación bloqueada con región sin confirmar");

    const confirmCheckbox = privacyEditor.querySelector<HTMLInputElement>(
      '[data-role="confirm-checkbox"]',
    );
    assert(confirmCheckbox, "casilla de confirmación de regiones");
    confirmCheckbox.click();
    await tick(20);
    const confirmButton = privacyEditor.querySelector<HTMLButtonElement>(
      '[data-action="confirm-regions"]',
    );
    assert(confirmButton && !confirmButton.disabled, "botón confirmar regiones habilitado");
    confirmButton.click();
    await waitFor(
      () =>
        incidentRoot().querySelector(
          'li[data-screenshot-id="captura-02"] [data-privacy-status="confirmed"]',
        ) && !exportButton().disabled,
      "regiones confirmadas y exportación habilitada",
    );

    exportButton().click();
    await waitFor(
      () => incidentRoot().querySelector('[data-export-status="error"]'),
      "error de privacidad mostrado en el flujo real",
    );
    const errorBox = incidentRoot().querySelector<HTMLElement>(
      '[data-export-status="error"]',
    );
    assert(
      errorBox?.getAttribute("data-error-code") === "privacy_redaction_failed",
      "código estático privacy_redaction_failed",
    );
    assert(
      scopeText(errorBox).includes(
        "La exportación se bloqueó y no se incluyó el PNG original",
      ),
      "copy de bloqueo sin fallback al original",
    );
    assert(
      !incidentRoot().querySelector('[data-export-status="success"]'),
      "sin éxito tras error de privacidad",
    );
    assert(exportCalls.length === 1, "una llamada fallida al backend");
    assert(
      JSON.stringify(exportCalls[0].submission.request.privacy_regions) ===
        JSON.stringify([
          {
            screenshot_id: "captura-02",
            regions: [{ x: 1, y: 1, width: 1, height: 1 }],
          },
        ]),
      "regiones confirmadas viajan al backend Tauri",
    );

    exportMode = "ok";
    exportButton().click();
    await waitFor(
      () => incidentRoot().querySelector('[data-export-status="success"]'),
      "exportación con derivado censurado exitosa",
    );
    const totalAfterRetry = exportCalls.length as number;
    assert(totalAfterRetry === 2, "reintento de exportación");
    assert(
      JSON.stringify(exportCalls[1].submission.request.privacy_regions) ===
        JSON.stringify([
          {
            screenshot_id: "captura-02",
            regions: [{ x: 1, y: 1, width: 1, height: 1 }],
          },
        ]),
      "regiones enviadas por ID en el reintento",
    );
    assert(
      incidentRoot().querySelector(
        '[data-export-status="success"] [data-privacy-applied="true"]',
      ),
      "resultado marca la captura con derivado censurado",
    );
    await waitFor(
      () => document.querySelector(".analysis-section"),
      "sección de análisis abierta tras exportar",
    );
    assert(
      !JSON.stringify(exportCalls[1]).includes("C:\\\\"),
      "sin rutas en la petición con regiones",
    );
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
    [
      "conjunto: ambos paneles visibles, bloqueo combinado y desbloqueo al guardar o descartar",
      testCombinedPanelsPendingAndUnblock,
    ],
    [
      "conjunto: cambio de sesión con logs pendientes, confirmación, descarte y reinicio",
      testCombinedSessionChangeAndDiscard,
    ],
    [
      "logs guardados: sin selección y selección parcial por ID en el paquete",
      testSavedLogsNoSelectionAndPartialSelection,
    ],
    [
      "logs guardados: reemplazo invalida selección obsoleta y bloquea exportación",
      testSavedLogsReplacementInvalidatesSelection,
    ],
    [
      "logs guardados: error de backend se muestra con código estático y permite reintento",
      testSavedLogsBackendErrors,
    ],
    [
      "privacidad: regiones por PNG, confirmación, error bloqueante y análisis",
      testPrivacyRegionsFlowAndExportError,
    ],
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
