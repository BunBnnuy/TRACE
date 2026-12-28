import { createRoot, type Root } from "react-dom/client";
import {
  AGENT_INSTRUCTIONS_FILE,
  BUG_REPORT_FILE,
  FILTERED_LOGS_FILE,
  INCIDENT_ERROR_CODES,
  INCIDENT_ERROR_MESSAGES,
  INCIDENT_FIXED_DOCUMENTS,
  LOG_REFERENCES_FILE,
  MANIFEST_FILE,
  MANIFEST_SCHEMA,
  MANIFEST_VERSION,
  MAX_DECODED_PNG_BYTES,
  MAX_LOG_ENTRY_ID_CHARS,
  MAX_REVIEW_JSON_BYTES,
  MAX_REVIEW_MARKERS,
  MAX_SCREENSHOT_BYTES,
  MAX_SELECTED_LOG_ENTRIES,
  MAX_SELECTED_SCREENSHOTS,
  MAX_SESSION_JSON_BYTES,
  MAX_TOTAL_SCREENSHOT_BYTES,
  PACKAGE_SCHEMA,
  REPRODUCTION_FILE,
  REVIEW_BUG_NOTE_MAX_CHARS,
  REVIEW_VERSION,
  STEPS_FILE,
  STEPS_SCHEMA,
  STEPS_SCHEMA_VERSION,
  IncidentContractError,
  IncidentExport,
  IncidentExportHostError,
  describeIncidentExportError,
  extractIncidentErrorCode,
  normalizeIncidentReview,
  orderedSelectedScreenshotIds,
  summarizeIncidentReview,
  validateIncidentDestination,
  validateIncidentExportResult,
} from "../../src/features/incident-export";
import type {
  ChooseIncidentDestinationHandler,
  ExportIncidentHandler,
  IncidentDestinationSelection,
  IncidentErrorCode,
  IncidentExportedLogEntry,
  IncidentExportProps,
  IncidentExportResult,
  IncidentExportSubmission,
  IncidentThumbnailLoader,
} from "../../src/features/incident-export";
import type {
  LogPreviewEntry,
  SavedApplicationLogs,
} from "../../src/features/logs";
import {
  validateInteractionSession,
  type InteractionSessionV02,
  type ReviewableSession,
} from "../../src/features/review/contract";
import type { SessionReviewDraft } from "../../src/features/review/reviewDraft";
import {
  SHA_D,
  SHA_E,
  SYNTHETIC_SESSION_ID,
  ZIP_SHA,
  createSyntheticReview,
  createThumbnailSession,
  createV02Session,
  createV03Session,
  createSessionWithShots,
  makeIncidentExportResult,
} from "./fixtures";

const results: {
  passed: number;
  failed: number;
  errors: string[];
  completed: string[];
} = {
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

function cleanText(value: string | null | undefined): string {
  return (value ?? "").replace(/\s+/g, " ").trim();
}

function scopeText(scope: ParentNode): string {
  return cleanText(scope.textContent);
}

function query<T extends Element>(scope: ParentNode, selector: string): T | null {
  return scope.querySelector<T>(selector);
}

function queryAll<T extends Element>(scope: ParentNode, selector: string): T[] {
  return Array.from(scope.querySelectorAll<T>(selector));
}

function requireElement<T extends Element>(
  scope: ParentNode,
  selector: string,
  message?: string,
): T {
  const element = query<T>(scope, selector);
  assert(element, message ?? `Elemento requerido: ${selector}`);
  return element;
}

async function waitFor<T>(
  predicate: () => T | null | undefined | false,
  message: string,
  timeoutMs = 5000,
): Promise<T> {
  const started = Date.now();
  for (;;) {
    const value = predicate();
    if (value) return value;
    if (Date.now() - started > timeoutMs) {
      const visible = cleanText(
        document.querySelector(".trace-incident-export")?.textContent ??
          document.body.textContent ??
          "",
      ).slice(0, 460);
      throw new Error(
        `Tiempo de espera agotado: ${message}. Visible: ${visible}`,
      );
    }
    await tick(15);
  }
}

interface Deferred<T> {
  promise: Promise<T>;
  resolve: (value: T) => void;
  reject: (reason?: unknown) => void;
}

function deferred<T>(): Deferred<T> {
  let resolve!: (value: T) => void;
  let reject!: (reason?: unknown) => void;
  const promise = new Promise<T>((res, rej) => {
    resolve = res;
    reject = rej;
  });
  return { promise, resolve, reject };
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

interface MountedView {
  container: HTMLElement;
  render: (props: IncidentExportProps) => Promise<void>;
  unmount: () => Promise<void>;
}

async function mountIncidentExport(props: IncidentExportProps): Promise<MountedView> {
  const host = requireElement<HTMLElement>(document, "#root", "Contenedor raíz");
  const container = document.createElement("div");
  host.appendChild(container);
  const root: Root = createRoot(container);
  root.render(<IncidentExport {...props} />);
  await tick(25);
  return {
    container,
    render: async (nextProps) => {
      root.render(<IncidentExport {...nextProps} />);
      await tick(25);
    },
    unmount: async () => {
      root.unmount();
      await tick(25);
      container.remove();
    },
  };
}

function checkboxFor(container: ParentNode, id: string): HTMLInputElement {
  return requireElement<HTMLInputElement>(
    container,
    `li[data-screenshot-id="${id}"] input[type="checkbox"]`,
    `Checkbox de la captura ${id}`,
  );
}

async function setShotChecked(
  container: ParentNode,
  id: string,
  checked: boolean,
): Promise<void> {
  const input = checkboxFor(container, id);
  if (input.checked !== checked) {
    input.click();
    await tick(20);
  }
  await waitFor(
    () => checkboxFor(container, id).checked === checked,
    `estado ${checked} de la captura ${id}`,
  );
}

function selectionCount(container: ParentNode): string {
  return cleanText(
    query<HTMLElement>(container, ".trace-incident-export__selection-count")?.textContent,
  );
}

function destinationButton(container: ParentNode): HTMLButtonElement {
  return requireElement<HTMLButtonElement>(
    container,
    ".trace-incident-export__destination-row .trace-incident-export__btn",
  );
}

function destinationStatus(container: ParentNode): HTMLElement {
  return requireElement<HTMLElement>(
    container,
    ".trace-incident-export__destination-status",
  );
}

function exportButton(container: ParentNode): HTMLButtonElement {
  return requireElement<HTMLButtonElement>(
    container,
    ".trace-incident-export__export-actions .trace-incident-export__btn--primary",
  );
}

function successNotice(container: ParentNode): HTMLElement | null {
  return query<HTMLElement>(container, '[data-export-status="success"]');
}

function exportErrorNotice(container: ParentNode): HTMLElement | null {
  return query<HTMLElement>(container, '[data-export-status="error"]');
}

function destinationErrorNotice(container: ParentNode): HTMLElement | null {
  return query<HTMLElement>(container, '[data-destination-error="true"]');
}

function definitionMap(list: Element): Record<string, string> {
  const result: Record<string, string> = {};
  for (const dt of queryAll<HTMLElement>(list, "dt")) {
    const dd = dt.nextElementSibling;
    result[cleanText(dt.textContent)] = cleanText(dd?.textContent);
  }
  return result;
}

function expectThrows(fn: () => unknown, expectedField?: string): IncidentContractError {
  let thrown: unknown = null;
  try {
    fn();
  } catch (error) {
    thrown = error;
  }
  assert(thrown instanceof IncidentContractError, "Debe lanzar IncidentContractError");
  if (expectedField) {
    assert(
      thrown.message.includes(expectedField),
      `El error de contrato debe mencionar «${expectedField}»: ${thrown.message}`,
    );
  }
  return thrown;
}

function clone<T>(value: T): T {
  return JSON.parse(JSON.stringify(value)) as T;
}

function listLength(list: readonly unknown[]): number {
  return list.length;
}

function makeSavedLogs(
  sessionId: string,
  entries: LogPreviewEntry[],
): SavedApplicationLogs {
  return {
    savedVersion: "1",
    sessionId,
    policy: {
      filters: { minimum_level: "info" },
      limits: {
        max_bytes_per_file: 2 * 1024 * 1024,
        max_total_bytes: 8 * 1024 * 1024,
        max_line_bytes: 16 * 1024,
        max_entries: 2_000,
        max_sources: 16,
        max_message_chars: 2_000,
      },
    },
    entries,
  };
}

function makeLogEntry(
  entryId: string,
  overrides: Partial<LogPreviewEntry> = {},
): LogPreviewEntry {
  return {
    entry_id: entryId,
    at_ms: 100,
    timestamp_utc: "2026-12-28T10:00:01.000Z",
    timestamp_offset_minutes: 0,
    level: "info",
    original_level: "INFO",
    source_id: "source-01",
    message: `Mensaje saneado ${entryId}`,
    anonymized: false,
    message_truncated: false,
    correlated_evidence: [],
    ...overrides,
  };
}

function exportedLogEntry(entry: LogPreviewEntry): IncidentExportedLogEntry {
  return {
    entry_id: entry.entry_id,
    at_ms: entry.at_ms,
    timestamp_utc: entry.timestamp_utc,
    level: entry.level,
    source_id: entry.source_id,
    correlated_evidence_count: entry.correlated_evidence.length,
  };
}

function logSection(container: ParentNode): HTMLElement {
  return requireElement<HTMLElement>(container, '[data-incident-logs-section="true"]');
}

function logCheckbox(container: ParentNode, entryId: string): HTMLInputElement {
  return requireElement<HTMLInputElement>(
    container,
    `li[data-log-entry-id="${entryId}"] input[type="checkbox"]`,
    `Casilla de log guardado ${entryId}`,
  );
}

function logSelectionCount(container: ParentNode): string {
  return cleanText(
    query<HTMLElement>(
      logSection(container),
      ".trace-incident-export__selection-count",
    )?.textContent,
  );
}

function makeBaseCallbacks(session: ReviewableSession) {
  const chooseCalls: unknown[][] = [];
  const exportCalls: IncidentExportSubmission[] = [];
  const loaderCalls: unknown[][] = [];
  const loader = ((...args: unknown[]) => {
    loaderCalls.push(args);
    return { url: PNG_DATA_URL };
  }) as IncidentThumbnailLoader;
  const onChooseDestination = ((...args: unknown[]) => {
    chooseCalls.push(args);
    return { destinationId: "destino-base", displayName: "Destino base" };
  }) as ChooseIncidentDestinationHandler;
  const onExportIncident: ExportIncidentHandler = (submission) => {
    exportCalls.push(clone(submission));
    return makeIncidentExportResult(session, submission.request.selected_screenshots);
  };
  return {
    chooseCalls,
    exportCalls,
    loaderCalls,
    loader,
    onChooseDestination,
    onExportIncident,
  };
}

async function testInitialSummaryAndWarning(): Promise<void> {
  const session = createV02Session();
  const review = createSyntheticReview(session.session_id);
  const callbacks = makeBaseCallbacks(session);
  const mounted = await mountIncidentExport({
    session,
    review,
    loadScreenshotThumbnail: callbacks.loader,
    onChooseDestination: callbacks.onChooseDestination,
    onExportIncident: callbacks.onExportIncident,
  });
  try {
    const root = requireElement<HTMLElement>(mounted.container, ".trace-incident-export");
    assert(
      root.getAttribute("data-session-id") === session.session_id,
      "La raíz debe identificar la sesión",
    );
    const heading = requireElement<HTMLElement>(mounted.container, "h2");
    assert(
      cleanText(heading.textContent) === "Exportar incidente",
      "Título por defecto en español",
    );
    const labelledBy = root.getAttribute("aria-labelledby");
    assert(labelledBy && document.getElementById(labelledBy) === heading, "aria-labelledby raíz");
    for (const section of queryAll<HTMLElement>(
      mounted.container,
      "section[aria-labelledby]",
    )) {
      const id = section.getAttribute("aria-labelledby");
      assert(id && document.getElementById(id), `aria-labelledby válido: ${id}`);
    }
    assert(scopeText(root).includes("TRACE · Exportación de incidente"), "Eyebrow visible");
    const chips = queryAll<HTMLElement>(mounted.container, ".trace-incident-export__chip").map(
      (chip) => scopeText(chip),
    );
    assert(chips.some((chip) => chip.includes(session.session_id)), "Chip de sesión");
    assert(chips.some((chip) => chip.includes("Contrato v0.2")), "Chip de contrato");
    assert(chips.some((chip) => chip === "Revisión guardada"), "Chip de revisión");

    const checkboxes = queryAll<HTMLInputElement>(
      mounted.container,
      'li[data-screenshot-id] input[type="checkbox"]',
    );
    assert(checkboxes.length === 3, "Debe haber tres checkboxes de captura");
    assert(checkboxes.every((checkbox) => !checkbox.checked), "Ninguna captura marcada por defecto");
    for (const screenshot of session.screenshots) {
      const checkbox = checkboxFor(mounted.container, screenshot.id);
      const label = checkbox.closest("label");
      assert(
        label &&
          cleanText(label.textContent).includes(`Incluir captura ${screenshot.id}`),
        `Etiqueta accesible para ${screenshot.id}`,
      );
    }
    assert(
      selectionCount(mounted.container) === "Ninguna captura seleccionada",
      "Contador de selección vacío inicial",
    );

    const pageText = scopeText(mounted.container);
    const docFiles = queryAll<HTMLElement>(
      mounted.container,
      ".trace-incident-export__doc-list code",
    ).map((code) => cleanText(code.textContent));
    assert(
      JSON.stringify(docFiles) ===
        JSON.stringify([
          BUG_REPORT_FILE,
          REPRODUCTION_FILE,
          AGENT_INSTRUCTIONS_FILE,
          STEPS_FILE,
          MANIFEST_FILE,
        ]),
      "Resumen de documentos fijos en orden",
    );
    assert(
      pageText.includes(`trace-incident-${session.session_id}/`),
      "Nombre de carpeta del paquete",
    );
    assert(
      pageText.includes(`trace-incident-${session.session_id}.zip`),
      "Nombre del ZIP",
    );
    assert(pageText.includes("No declara compatibilidad con JUMP"), "Sin promesa de JUMP");
    assert(
      pageText.includes("Ninguna captura no seleccionada se incluye en el paquete"),
      "Sin capturas no seleccionadas",
    );
    assert(
      pageText.includes("El paquete no incluye logs por defecto"),
      "Aviso explícito sobre logs por defecto",
    );
    assert(
      pageText.includes("Ninguna entrada de log seleccionada"),
      "Sin selección de logs por defecto",
    );

    const warning = requireElement<HTMLElement>(
      mounted.container,
      ".trace-incident-export__warning",
    );
    assert(warning.getAttribute("role") === "note", "Advertencia con rol note");
    const warningText = scopeText(warning);
    for (const expected of [
      "Advertencia sobre metadatos y texto",
      "Metadatos en PNG",
      "bytes originales",
      "Texto libre",
      "redacción automática es heurística",
      "no firman ni autentican",
    ]) {
      assert(warningText.includes(expected), `Advertencia debe incluir «${expected}»`);
    }

    const reviewGrid = definitionMap(
      requireElement(mounted.container, ".trace-incident-export__review-grid"),
    );
    assert(reviewGrid["Resultado esperado"] === "Incluido", "Esperado incluido");
    assert(reviewGrid["Resultado observado"] === "Incluido", "Observado incluido");
    assert(reviewGrid["Marcas de bug"] === "2", "Dos marcas de bug");
    assert(reviewGrid["Notas de bug"] === "1", "Una nota de bug");

    assert(
      scopeText(destinationStatus(mounted.container)).includes(
        "Ningún destino elegido todavía.",
      ),
      "Estado inicial sin destino",
    );
    assert(exportButton(mounted.container).disabled, "Exportar deshabilitado sin destino");
    assert(!destinationButton(mounted.container).disabled, "Selector de destino disponible");
    assert(callbacks.chooseCalls.length === 0, "No se abre el selector automáticamente");
    assert(callbacks.exportCalls.length === 0, "No se exporta automáticamente");

    await waitFor(() => callbacks.loaderCalls.length === 3, "Tres miniaturas solicitadas");
    assert(
      callbacks.loaderCalls.every(
        (args) => args.length === 1 && typeof args[0] === "string",
      ),
      "El loader de miniaturas recibe solo el ID",
    );
    const loadedIds = callbacks.loaderCalls.map((args) => args[0] as string).sort();
    assert(
      JSON.stringify(loadedIds) === JSON.stringify(["cap-a", "cap-b", "cap-c"]),
      "Solo se piden IDs del catálogo",
    );
    assert(
      !callbacks.loaderCalls
        .flat()
        .some(
          (arg) =>
            typeof arg === "string" && (arg.includes("capturas/") || arg.includes(".png")),
        ),
      "El loader nunca recibe rutas",
    );
    await waitFor(
      () => queryAll(mounted.container, ".trace-incident-export__thumb-img").length === 3,
      "Tres miniaturas visibles",
    );
    const imageA = requireElement<HTMLImageElement>(
      mounted.container,
      'li[data-screenshot-id="cap-a"] img',
    );
    assert(imageA.getAttribute("src") === PNG_DATA_URL, "Miniatura con URL del loader");
    assert(imageA.alt === "Captura A sintética", "Alt desde la leyenda del catálogo");
    assert(
      !pageText.includes("notas o cambios de revisión pendientes"),
      "Sin aviso de notas pendientes cuando no aplica",
    );
  } finally {
    await mounted.unmount();
  }
}

async function testSecureThumbnails(): Promise<void> {
  const session = createThumbnailSession();
  const calls: unknown[][] = [];
  const attempts: Record<string, number> = {};
  const loader = ((...args: unknown[]) => {
    calls.push(args);
    const id = args[0] as string;
    attempts[id] = (attempts[id] ?? 0) + 1;
    if (id === "cap-a") return { url: PNG_DATA_URL, alt: "Miniatura A" };
    if (id === "cap-b") return null;
    if (id === "cap-c") {
      if (attempts[id] === 1) throw new Error("fallo sintético de miniatura");
      return { url: PNG_DATA_URL };
    }
    if (id === "cap-d") return { url: "   " };
    return null;
  }) as IncidentThumbnailLoader;
  const onChooseDestination: ChooseIncidentDestinationHandler = () => null;
  const onExportIncident: ExportIncidentHandler = () => {
    throw new Error("La exportación no debe invocarse en esta prueba");
  };

  const mounted = await mountIncidentExport({
    session,
    loadScreenshotThumbnail: loader,
    onChooseDestination,
    onExportIncident,
  });
  try {
    const shot = (id: string): HTMLElement =>
      requireElement<HTMLElement>(mounted.container, `li[data-screenshot-id="${id}"]`);
    const capA = shot("cap-a");
    const capB = shot("cap-b");
    const capC = shot("cap-c");
    const capD = shot("cap-d");

    await waitFor(() => query<HTMLImageElement>(capA, "img"), "Miniatura cap-a");
    const imgA = requireElement<HTMLImageElement>(capA, "img");
    assert(imgA.getAttribute("src") === PNG_DATA_URL, "URL de cap-a");
    assert(imgA.alt === "Miniatura A", "Alt opcional del loader");

    await waitFor(
      () =>
        requireElement(capB, ".trace-incident-export__thumb-well").getAttribute(
          "data-thumb-state",
        ) === "missing",
      "Miniatura cap-b ausente",
    );
    assert(scopeText(capB).includes("Captura no disponible"), "Texto de captura no disponible");

    await waitFor(
      () =>
        requireElement(capC, ".trace-incident-export__thumb-well").getAttribute(
          "data-thumb-state",
        ) === "error",
      "Error inicial de cap-c",
    );
    assert(
      scopeText(capC).includes("No se pudo cargar la miniatura"),
      "Texto de error de miniatura",
    );
    const retryC = requireElement<HTMLButtonElement>(capC, "button");
    assert(cleanText(retryC.textContent) === "Reintentar", "Botón Reintentar");
    assert(
      (retryC.getAttribute("aria-label") ?? "").includes("cap-c"),
      "Nombre accesible de reintento con ID",
    );
    retryC.click();
    await tick(25);
    await waitFor(() => query<HTMLImageElement>(capC, "img"), "cap-c recuperada");
    assert(attempts["cap-c"] === 2, "Reintento vuelve a pedir la miniatura");

    await waitFor(
      () =>
        requireElement(capD, ".trace-incident-export__thumb-well").getAttribute(
          "data-thumb-state",
        ) === "error",
      "URL vacía de cap-d tratada como error",
    );
    assert(
      calls.every((args) => args.length === 1 && typeof args[0] === "string"),
      "Llamadas de miniatura solo con un ID",
    );
    const allowedIds = new Set(["cap-a", "cap-b", "cap-c", "cap-d"]);
    assert(
      calls.every((args) => allowedIds.has(args[0] as string)),
      "Llamadas de miniatura solo con IDs del catálogo",
    );
    assert(
      !calls.flat().some((arg) => typeof arg === "string" && arg.includes("capturas/")),
      "Sin rutas en las llamadas de miniatura",
    );

    imgA.dispatchEvent(new Event("error", { bubbles: true }));
    await tick(25);
    await waitFor(
      () =>
        requireElement(capA, ".trace-incident-export__thumb-well").getAttribute(
          "data-thumb-state",
        ) === "error",
      "Error de carga de imagen cap-a",
    );
    const retryA = requireElement<HTMLButtonElement>(capA, "button");
    retryA.click();
    await tick(25);
    await waitFor(() => query<HTMLImageElement>(capA, "img"), "cap-a recuperada tras error");
    assert(attempts["cap-a"] === 2, "Reintento tras onError");
  } finally {
    await mounted.unmount();
  }

  const mountedNoLoader = await mountIncidentExport({
    session,
    onChooseDestination: () => null,
    onExportIncident: () => makeIncidentExportResult(session, []),
  });
  try {
    await waitFor(
      () =>
        queryAll(
          mountedNoLoader.container,
          'li[data-screenshot-id] .trace-incident-export__thumb-well[data-thumb-state="unconfigured"]',
        ).length === 4,
      "Cuatro marcadores sin loader",
    );
    assert(
      queryAll(mountedNoLoader.container, ".trace-incident-export__shot img").length === 0,
      "Sin loader no se inventan imágenes",
    );
    assert(
      queryAll(mountedNoLoader.container, "li[data-screenshot-id]").every((item) =>
        scopeText(item).includes("Sin vista previa"),
      ),
      "Marcador Sin vista previa en todas las capturas",
    );
  } finally {
    await mountedNoLoader.unmount();
  }
}

async function testSelectionDestinationAndExport(): Promise<void> {
  const session = createV02Session();
  const review = createSyntheticReview(session.session_id);
  const chooser = deferred<IncidentDestinationSelection>();
  const chooseCalls: unknown[][] = [];
  const exportCalls: IncidentExportSubmission[] = [];
  const exportDeferreds: Deferred<IncidentExportResult>[] = [];
  const loaderCalls: unknown[][] = [];
  const loader = ((...args: unknown[]) => {
    loaderCalls.push(args);
    return { url: PNG_DATA_URL };
  }) as IncidentThumbnailLoader;
  const onChooseDestination = ((...args: unknown[]) => {
    chooseCalls.push(args);
    return chooser.promise;
  }) as ChooseIncidentDestinationHandler;
  const onExportIncident: ExportIncidentHandler = (submission) => {
    exportCalls.push(clone(submission));
    const pending = deferred<IncidentExportResult>();
    exportDeferreds.push(pending);
    return pending.promise;
  };

  const mounted = await mountIncidentExport({
    session,
    review,
    loadScreenshotThumbnail: loader,
    onChooseDestination,
    onExportIncident,
  });
  try {
    await waitFor(() => loaderCalls.length === 3, "Miniaturas cargadas");
    await setShotChecked(mounted.container, "cap-a", true);
    assert(
      selectionCount(mounted.container) === "1 captura seleccionada de 3",
      "Una captura seleccionada",
    );
    await setShotChecked(mounted.container, "cap-b", true);
    assert(
      selectionCount(mounted.container) === "2 capturas seleccionadas de 3",
      "Dos capturas seleccionadas",
    );
    await setShotChecked(mounted.container, "cap-c", true);
    assert(
      selectionCount(mounted.container) === "3 capturas seleccionadas de 3",
      "Tres capturas seleccionadas",
    );
    await setShotChecked(mounted.container, "cap-c", false);
    assert(
      selectionCount(mounted.container) === "2 capturas seleccionadas de 3",
      "Vuelta a dos capturas seleccionadas",
    );
    assert(
      queryAll(mounted.container, ".trace-incident-export__shot--selected").length === 2,
      "Dos tarjetas marcadas visualmente",
    );

    const destButton = destinationButton(mounted.container);
    destButton.click();
    await tick(15);
    await waitFor(
      () =>
        destButton.disabled &&
        destButton.getAttribute("aria-busy") === "true" &&
        cleanText(destButton.textContent) === "Abriendo selector…",
      "Estado ocupado del selector nativo",
    );
    assert(chooseCalls.length === 1 && chooseCalls[0].length === 0, "Selector sin argumentos");
    assert(exportButton(mounted.container).disabled, "No se exporta mientras se elige destino");

    chooser.resolve({ destinationId: "destino-opaco-7", displayName: "Salida sintética" });
    await tick(20);
    await waitFor(
      () =>
        destinationStatus(mounted.container).getAttribute("data-destination-selected") ===
        "true",
      "Destino seleccionado",
    );
    const statusText = scopeText(destinationStatus(mounted.container));
    assert(statusText.includes("Salida sintética"), "Nombre visible del destino");
    assert(statusText.includes("selección opaca sin rutas"), "Marca de selección opaca");
    assert(!scopeText(mounted.container).includes("destino-opaco-7"), "No se muestra el ID opaco");
    const exportBtn = exportButton(mounted.container);
    assert(!exportBtn.disabled, "Exportar habilitado con destino");

    exportBtn.click();
    await waitFor(() => exportCalls.length === 1, "Callback de exportación invocado");
    await waitFor(
      () =>
        exportButton(mounted.container).disabled &&
        exportButton(mounted.container).getAttribute("aria-busy") === "true" &&
        cleanText(exportButton(mounted.container).textContent) === "Exportando incidente…",
      "Estado ocupado de exportación",
    );
    assert(
      queryAll<HTMLInputElement>(
        mounted.container,
        'li[data-screenshot-id] input[type="checkbox"]',
      ).every((checkbox) => checkbox.disabled),
      "Checkboxes bloqueados durante la exportación",
    );
    assert(destinationButton(mounted.container).disabled, "Destino bloqueado durante la exportación");

    const submission = exportCalls[0];
    assert(
      JSON.stringify(Object.keys(submission).sort()) ===
        JSON.stringify(["destinationId", "request", "review", "sessionId"]),
      "Forma tipada de la petición de exportación",
    );
    assert(submission.sessionId === session.session_id, "sessionId en la petición");
    assert(submission.destinationId === "destino-opaco-7", "destinationId opaco en la petición");
    assert(
      JSON.stringify(Object.keys(submission.request)) ===
        JSON.stringify(["selected_screenshots", "selected_log_entries"]),
      "Solicitud equivalente a IncidentExportRequest",
    );
    assert(
      JSON.stringify(submission.request.selected_screenshots) ===
        JSON.stringify(["cap-b", "cap-a"]),
      "Selección explícita en orden del catálogo",
    );
    assert(
      JSON.stringify(submission.request.selected_log_entries) === JSON.stringify([]),
      "Sin selección de logs por defecto en la petición",
    );
    assert(
      !JSON.stringify(submission).includes("capturas/") &&
        !JSON.stringify(submission).includes("C:\\"),
      "La petición no contiene rutas",
    );
    const expectedReview: SessionReviewDraft = {
      sessionId: session.session_id,
      expected: "Esperado sintético\nsegunda línea",
      observed: "Observado sintético",
      bugMarkers: [
        { eventIndex: 1, atMs: 0, note: "nota sintética" },
        { eventIndex: 3, atMs: 100, note: "" },
      ],
    };
    assert(
      JSON.stringify(submission.review) === JSON.stringify(expectedReview),
      "Revisión normalizada y ordenada en la petición",
    );

    exportDeferreds[0].resolve(makeIncidentExportResult(session, ["cap-b", "cap-a"]));
    await tick(20);
    const success = await waitFor(
      () => successNotice(mounted.container),
      "Estado de éxito de exportación",
    );
    assert(success.getAttribute("role") === "status", "Éxito con rol status");
    const successText = scopeText(success);
    assert(successText.includes("Incidente exportado"), "Título de éxito");
    assert(
      successText.includes(`trace-incident-${session.session_id}`),
      "Nombre de carpeta en el éxito",
    );
    assert(
      successText.includes(`trace-incident-${session.session_id}.zip`),
      "Nombre de ZIP en el éxito",
    );
    assert(successText.includes(ZIP_SHA), "SHA-256 del ZIP visible");
    assert(successText.includes("2 capturas incluidas"), "Conteo de capturas incluidas");
    assert(successText.includes("cap-b") && successText.includes("capturas/02-b.png"), "Captura incluida listada");
    assert(!successText.includes("C:\\host\\salida"), "No se muestran rutas locales del host");
    assert(!exportButton(mounted.container).disabled, "Exportar disponible tras éxito");

    const clearButton = queryAll<HTMLButtonElement>(
      mounted.container,
      ".trace-incident-export__selection-actions button",
    ).find((button) => cleanText(button.textContent) === "Quitar selección");
    assert(clearButton, "Botón Quitar selección");
    clearButton.click();
    await tick(20);
    await waitFor(
      () => selectionCount(mounted.container) === "Ninguna captura seleccionada",
      "Selección vacía tras limpiar",
    );
    await waitFor(
      () => !successNotice(mounted.container),
      "El éxito se limpia al cambiar la selección",
    );
    assert(!exportButton(mounted.container).disabled, "Exportar disponible con selección vacía");

    exportButton(mounted.container).click();
    await waitFor(() => exportCalls.length === 2, "Segunda exportación sin PNG");
    assert(
      JSON.stringify(exportCalls[1].request.selected_screenshots) === JSON.stringify([]),
      "Selección vacía válida en la petición",
    );
    assert(
      JSON.stringify(exportCalls[1].request.selected_log_entries) === JSON.stringify([]),
      "Selección de logs vacía en la petición",
    );
    exportDeferreds[1].resolve(makeIncidentExportResult(session, []));
    await tick(20);
    const emptySuccess = await waitFor(
      () => successNotice(mounted.container),
      "Éxito con paquete sin PNG",
    );
    assert(
      scopeText(emptySuccess).includes("Ninguna (paquete sin PNG)"),
      "Éxito indica paquete sin PNG",
    );
    assert(!scopeText(emptySuccess).includes("C:\\host\\salida"), "Sin rutas locales en éxito vacío");

    await setShotChecked(mounted.container, "cap-a", true);
    await waitFor(
      () => !successNotice(mounted.container),
      "El éxito se limpia al cambiar la selección otra vez",
    );
    assert(
      selectionCount(mounted.container) === "1 captura seleccionada de 3",
      "Selección actualizada tras éxito",
    );
  } finally {
    await mounted.unmount();
  }
}

async function testPendingNotesAndReviewMismatch(): Promise<void> {
  const session = createV02Session();
  const review = createSyntheticReview(session.session_id);
  const exportCalls: IncidentExportSubmission[] = [];
  const onChooseDestination: ChooseIncidentDestinationHandler = () => ({
    destinationId: "destino-pendiente",
    displayName: "Destino P",
  });
  const onExportIncident: ExportIncidentHandler = (submission) => {
    exportCalls.push(clone(submission));
    return makeIncidentExportResult(session, submission.request.selected_screenshots);
  };
  const baseProps: IncidentExportProps = {
    session,
    review,
    hasPendingReviewChanges: true,
    loadScreenshotThumbnail: () => ({ url: PNG_DATA_URL }),
    onChooseDestination,
    onExportIncident,
  };
  const mounted = await mountIncidentExport(baseProps);
  try {
    const pendingNotice = await waitFor(
      () => query<HTMLElement>(mounted.container, ".trace-incident-export__notice--warning"),
      "Aviso de notas pendientes",
    );
    assert(pendingNotice.getAttribute("role") === "alert", "Aviso de pendientes con rol alert");
    assert(
      scopeText(pendingNotice).includes("notas o cambios de revisión pendientes de guardar"),
      "Copy de notas pendientes",
    );
    assert(
      queryAll(mounted.container, ".trace-incident-export__chip").some(
        (chip) => scopeText(chip) === "Notas pendientes",
      ),
      "Chip de notas pendientes",
    );
    const destinationBtn = destinationButton(mounted.container);
    destinationBtn.click();
    await waitFor(
      () =>
        destinationStatus(mounted.container).getAttribute("data-destination-selected") ===
        "true",
      "Destino elegido durante pendientes",
    );
    const exportBtn = exportButton(mounted.container);
    assert(exportBtn.disabled, "Exportar bloqueado con notas pendientes");
    const describedBy = exportBtn.getAttribute("aria-describedby") ?? "";
    assert(
      pendingNotice.id && describedBy.split(" ").includes(pendingNotice.id),
      "El botón de exportar referencia el aviso de pendientes",
    );
    assert(
      scopeText(
        requireElement(mounted.container, ".trace-incident-export__export-actions .trace-incident-export__field-help"),
      ).includes("Exportación bloqueada: guarda primero la revisión"),
      "Ayuda de bloqueo por notas pendientes",
    );
    exportBtn.click();
    await tick(20);
    assert(listLength(exportCalls) === 0, "No se exporta con notas pendientes");

    await mounted.render({ ...baseProps, hasPendingReviewChanges: false });
    await waitFor(
      () => !query(mounted.container, ".trace-incident-export__notice--warning"),
      "Aviso de pendientes desaparece",
    );
    await waitFor(
      () =>
        destinationStatus(mounted.container).getAttribute("data-destination-selected") ===
        "true",
      "El destino se conserva al guardar notas",
    );
    assert(!exportButton(mounted.container).disabled, "Exportar habilitado tras guardar");
    exportButton(mounted.container).click();
    await waitFor(() => exportCalls.length === 1, "Exportación tras guardar notas");
    await waitFor(() => successNotice(mounted.container), "Éxito tras guardar notas");

    await mounted.render({ ...baseProps, hasPendingReviewChanges: true });
    await waitFor(
      () => query(mounted.container, ".trace-incident-export__notice--warning"),
      "Aviso de pendientes reaparece",
    );
    await waitFor(
      () => !successNotice(mounted.container),
      "El éxito anterior se invalida al volver a pendientes",
    );
    assert(exportButton(mounted.container).disabled, "Exportar se bloquea de nuevo");
    exportButton(mounted.container).click();
    await tick(20);
    assert(listLength(exportCalls) === 1, "Sigue sin exportarse con pendientes");

    const foreignReview: SessionReviewDraft = {
      ...createSyntheticReview("TRACE-OTRA-SESSION-0001"),
    };
    await mounted.render({
      ...baseProps,
      hasPendingReviewChanges: false,
      review: foreignReview,
    });
    const reviewAlert = await waitFor(
      () => query<HTMLElement>(mounted.container, ".trace-incident-export__alert--inline"),
      "Alerta de revisión ajena",
    );
    assert(
      scopeText(reviewAlert).includes("La revisión recibida no pertenece a la sesión actual"),
      "Mensaje de revisión ajena",
    );
    assert(
      queryAll(mounted.container, ".trace-incident-export__chip").some(
        (chip) => scopeText(chip) === "Revisión no válida",
      ),
      "Chip de revisión no válida",
    );
    const blockedBtn = exportButton(mounted.container);
    assert(blockedBtn.disabled, "Exportar bloqueado con revisión ajena");
    assert(
      reviewAlert.id &&
        (blockedBtn.getAttribute("aria-describedby") ?? "").split(" ").includes(reviewAlert.id),
      "El botón de exportar referencia el error de revisión",
    );
    blockedBtn.click();
    await tick(20);
    assert(listLength(exportCalls) === 1, "No se exporta con revisión ajena");

    await mounted.render({ ...baseProps, hasPendingReviewChanges: false });
    await waitFor(
      () => !query(mounted.container, ".trace-incident-export__alert--inline"),
      "La revisión válida limpia la alerta",
    );
    assert(!exportButton(mounted.container).disabled, "Exportar se rehabilita con revisión válida");
  } finally {
    await mounted.unmount();
  }
}

async function testDestinationAndExportErrors(): Promise<void> {
  const session = createV03Session();
  type ChooseMode = "cancel" | "throw" | "invalid" | "invalidPath" | "valid";
  let chooseMode: ChooseMode = "cancel";
  const chooseCalls: unknown[][] = [];
  const onChooseDestination = ((...args: unknown[]) => {
    chooseCalls.push(args);
    if (chooseMode === "cancel") return null;
    if (chooseMode === "throw") throw new Error("C:\\ruta\\secreta del host");
    if (chooseMode === "invalid") {
      return { destinationId: "" } as unknown as IncidentDestinationSelection;
    }
    if (chooseMode === "invalidPath") {
      return {
        destinationId: "C:\\Users\\secreto",
        displayName: "C:\\Users\\secreto",
      } as unknown as IncidentDestinationSelection;
    }
    return { destinationId: "dst-1", displayName: "Destino 1" };
  }) as ChooseIncidentDestinationHandler;

  type ExportMode =
    | { kind: "reject"; error: unknown }
    | { kind: "resolve"; result: unknown }
    | { kind: "hostError"; code: IncidentErrorCode };
  let exportMode: ExportMode = { kind: "resolve", result: null };
  const exportCalls: IncidentExportSubmission[] = [];
  const onExportIncident = ((submission: IncidentExportSubmission) => {
    exportCalls.push(clone(submission));
    if (exportMode.kind === "reject") return Promise.reject(exportMode.error);
    if (exportMode.kind === "resolve") {
      return Promise.resolve(exportMode.result as IncidentExportResult);
    }
    return Promise.reject(new IncidentExportHostError(exportMode.code));
  }) as ExportIncidentHandler;

  const mounted = await mountIncidentExport({
    session,
    loadScreenshotThumbnail: () => ({ url: PNG_DATA_URL }),
    onChooseDestination,
    onExportIncident,
  });
  try {
    const pageText = scopeText(mounted.container);
    assert(pageText.includes("Contrato v0.3"), "Contrato v0.3 visible");
    assert(
      pageText.includes(
        "Sin revisión guardada: el paquete registrará esta ausencia como incertidumbre.",
      ),
      "Resumen sin revisión guardada",
    );
    assert(
      queryAll(mounted.container, ".trace-incident-export__chip").some(
        (chip) => scopeText(chip) === "Sin revisión guardada",
      ),
      "Chip sin revisión guardada",
    );

    chooseMode = "cancel";
    destinationButton(mounted.container).click();
    await tick(30);
    await waitFor(
      () =>
        !destinationButton(mounted.container).disabled &&
        cleanText(destinationButton(mounted.container).textContent) === "Elegir destino…",
      "Selector cancelado",
    );
    assert(
      scopeText(destinationStatus(mounted.container)).includes(
        "Ningún destino elegido todavía.",
      ),
      "Cancelar mantiene sin destino",
    );
    assert(!destinationErrorNotice(mounted.container), "Cancelar no muestra error");

    chooseMode = "throw";
    destinationButton(mounted.container).click();
    await tick(30);
    const destError = await waitFor(
      () => destinationErrorNotice(mounted.container),
      `Error del selector nativo (botón: ${cleanText(destinationButton(mounted.container).textContent)}, deshabilitado: ${destinationButton(mounted.container).disabled})`,
    );
    const destErrorText = scopeText(destError);
    assert(
      destErrorText.includes("No se pudo abrir el selector nativo de destino. Inténtalo de nuevo."),
      "Mensaje estático de error de destino",
    );
    assert(!destErrorText.includes("secreta"), "No se filtra el mensaje crudo del selector");
    assert(
      scopeText(destinationStatus(mounted.container)).includes(
        "Ningún destino elegido todavía.",
      ),
      "Error del selector no elige destino",
    );

    for (const mode of ["invalid", "invalidPath"] as const) {
      chooseMode = mode;
      destinationButton(mounted.container).click();
      await tick(30);
      await waitFor(
        () =>
          scopeText(destinationErrorNotice(mounted.container) ?? document.createElement("div")).includes(
            "El destino recibido no es válido. Elige una carpeta local con el selector nativo.",
          ),
        `Destino inválido (${mode})`,
      );
      await waitFor(
        () =>
          !destinationButton(mounted.container).disabled &&
          cleanText(destinationButton(mounted.container).textContent) === "Elegir destino…",
        `Selector disponible tras destino inválido (${mode})`,
      );
      assert(
        scopeText(destinationStatus(mounted.container)).includes(
          "Ningún destino elegido todavía.",
        ),
        "Un destino inválido no se acepta",
      );
      assert(exportButton(mounted.container).disabled, "Sin destino válido no se exporta");
    }

    chooseMode = "valid";
    destinationButton(mounted.container).click();
    await tick(30);
    await waitFor(
      () =>
        destinationStatus(mounted.container).getAttribute("data-destination-selected") ===
        "true",
      "Destino válido aceptado",
    );
    assert(!destinationErrorNotice(mounted.container), "El error de destino se limpia al elegir");
    assert(
      scopeText(destinationStatus(mounted.container)).includes("Destino 1"),
      "Nombre del destino válido",
    );
    assert(!exportButton(mounted.container).disabled, "Exportar habilitado con destino válido");

    exportMode = { kind: "reject", error: new Error("C:\\ruta\\secreta token=abc") };
    exportButton(mounted.container).click();
    await waitFor(() => exportCalls.length === 1, "Primer intento de exportación");
    const rawError = await waitFor(
      () => exportErrorNotice(mounted.container),
      "Error crudo de exportación",
    );
    const rawErrorText = scopeText(rawError);
    assert(
      rawErrorText.includes("No se pudo exportar el incidente. Inténtalo de nuevo."),
      "Mensaje estático ante error desconocido",
    );
    assert(!rawErrorText.includes("secreta") && !rawErrorText.includes("token"), "Sin fuga de error crudo");
    assert(!rawError.getAttribute("data-error-code"), "Error desconocido sin código");
    assert(!successNotice(mounted.container), "Error no muestra éxito");
    assert(!exportButton(mounted.container).disabled, "Reintento disponible tras error");

    exportMode = {
      kind: "reject",
      error: { code: "output_already_exists", message: "C:\\ruta\\secreta" },
    };
    exportButton(mounted.container).click();
    await waitFor(() => exportCalls.length === 2, "Segundo intento de exportación");
    await waitFor(
      () =>
        scopeText(exportErrorNotice(mounted.container) ?? document.createElement("div")).includes(
          "Ya existe un paquete o ZIP con el nombre de esta sesión en el destino. Elige otro destino; no se sobrescribe nada.",
        ),
      "Error de salida existente",
    );
    const alreadyError = requireElement<HTMLElement>(mounted.container, '[data-export-status="error"]');
    assert(
      alreadyError.getAttribute("data-error-code") === "output_already_exists",
      "Código output_already_exists",
    );
    assert(!scopeText(alreadyError).includes("secreta"), "Código conocido no filtra mensaje crudo");

    exportMode = { kind: "hostError", code: "png_sha256_mismatch" };
    exportButton(mounted.container).click();
    await waitFor(() => exportCalls.length === 3, "Tercer intento de exportación");
    await waitFor(
      () =>
        scopeText(exportErrorNotice(mounted.container) ?? document.createElement("div")).includes(
          "El SHA-256 de un PNG seleccionado no coincide con el catálogo de la sesión.",
        ),
      "Error tipado de SHA-256",
    );
    assert(
      requireElement(mounted.container, '[data-export-status="error"]').getAttribute(
        "data-error-code",
      ) === "png_sha256_mismatch",
      "Código png_sha256_mismatch",
    );

    const validResult = makeIncidentExportResult(session, []);
    exportMode = {
      kind: "resolve",
      result: { ...validResult, session_id: "OTRA-SESION-000000" },
    };
    exportButton(mounted.container).click();
    await waitFor(() => exportCalls.length === 4, "Cuarto intento de exportación");
    await waitFor(
      () =>
        scopeText(exportErrorNotice(mounted.container) ?? document.createElement("div")).includes(
          "La respuesta de exportación no cumple el contrato de trace-incident. No se muestra como completada.",
        ),
      "Resultado inválido rechazado",
    );
    assert(!successNotice(mounted.container), "Resultado inválido no muestra éxito");

    exportMode = { kind: "resolve", result: validResult };
    exportButton(mounted.container).click();
    await waitFor(() => exportCalls.length === 5, "Quinto intento de exportación");
    const success = await waitFor(
      () => successNotice(mounted.container),
      "Éxito tras errores",
    );
    assert(scopeText(success).includes("Incidente exportado"), "Éxito tras reintento válido");
    assert(!exportErrorNotice(mounted.container), "El éxito limpia el error");

    assert(chooseCalls.every((args) => args.length === 0), "Selector nativo sin argumentos");
    assert(exportCalls.every((call) => call.destinationId === "dst-1"), "Destino opaco enviado");
    assert(
      exportCalls.every(
        (call) =>
          JSON.stringify(call.request.selected_screenshots) === JSON.stringify([]) &&
          JSON.stringify(call.request.selected_log_entries) === JSON.stringify([]) &&
          call.review === null,
      ),
      "Peticiones vacías con revisión nula",
    );
  } finally {
    await mounted.unmount();
  }
}

async function testSessionInvalidationAndStaleAsync(): Promise<void> {
  const sessionA = createV02Session({
    sessionId: "TRACE-20261228-100001",
    title: "Sesión A",
    capturedAt: "2026-12-28T10:00:01.000Z",
  });
  const sessionB = createV03Session({
    sessionId: "TRACE-20261228-100002",
    title: "Sesión B",
    capturedAt: "2026-12-28T10:00:02.000Z",
    screenshots: [
      {
        id: "otra-01",
        path: "capturas/otra-01.png",
        caption: "Captura otra 1",
        width: 4,
        height: 4,
        sha256: SHA_D,
      },
      {
        id: "otra-02",
        path: "capturas/otra-02.png",
        caption: "Captura otra 2",
        width: 4,
        height: 4,
        sha256: SHA_E,
      },
    ],
  });
  const sessionC = createSessionWithShots("TRACE-20261228-100003", [
    {
      id: "gamma-01",
      path: "capturas/gamma-01.png",
      caption: "Captura gamma",
      sha256: SHA_D,
    },
  ]);
  const sessionD = createSessionWithShots("TRACE-20261228-100004", [
    {
      id: "delta-01",
      path: "capturas/delta-01.png",
      caption: "Captura delta",
      sha256: SHA_E,
    },
  ]);
  const sessionDChanged: InteractionSessionV02 = {
    ...createSessionWithShots(sessionD.session_id, [
      {
        id: "delta-02",
        path: "capturas/delta-02.png",
        caption: "Captura delta cambiada",
        sha256: SHA_D,
      },
    ]),
    title: "Sesión D cambiada",
    captured_at: "2026-12-28T20:00:00.000Z",
  };

  const loaderCalls: unknown[][] = [];
  const loader = ((...args: unknown[]) => {
    loaderCalls.push(args);
    return { url: PNG_DATA_URL };
  }) as IncidentThumbnailLoader;
  const chooseCalls: unknown[][] = [];
  const chooseDeferreds: Deferred<IncidentDestinationSelection>[] = [];
  const onChooseDestination = ((...args: unknown[]) => {
    chooseCalls.push(args);
    const pending = deferred<IncidentDestinationSelection>();
    chooseDeferreds.push(pending);
    return pending.promise;
  }) as ChooseIncidentDestinationHandler;
  const exportCalls: IncidentExportSubmission[] = [];
  const exportDeferreds: Deferred<IncidentExportResult>[] = [];
  const onExportIncident: ExportIncidentHandler = (submission) => {
    exportCalls.push(clone(submission));
    const pending = deferred<IncidentExportResult>();
    exportDeferreds.push(pending);
    return pending.promise;
  };
  const propsFor = (
    session: ReviewableSession,
    overrides: Partial<IncidentExportProps> = {},
  ): IncidentExportProps => ({
    session,
    review: null,
    loadScreenshotThumbnail: loader,
    onChooseDestination,
    onExportIncident,
    ...overrides,
  });

  const mounted = await mountIncidentExport(propsFor(sessionA));
  try {
    await waitFor(() => loaderCalls.length === 3, "Miniaturas de sesión A");
    await setShotChecked(mounted.container, "cap-a", true);
    destinationButton(mounted.container).click();
    await waitFor(() => chooseDeferreds.length === 1, "Selector de destino A");
    chooseDeferreds[0].resolve({ destinationId: "destino-a", displayName: "Destino A" });
    await waitFor(
      () =>
        destinationStatus(mounted.container).getAttribute("data-destination-selected") ===
        "true",
      "Destino A elegido",
    );
    exportButton(mounted.container).click();
    await waitFor(() => exportCalls.length === 1, "Exportación A iniciada");
    exportDeferreds[0].resolve(makeIncidentExportResult(sessionA, ["cap-a"]));
    const successA = await waitFor(
      () => successNotice(mounted.container),
      "Éxito de sesión A",
    );
    assert(scopeText(successA).includes("cap-a"), "Éxito A con su captura");

    await mounted.render(propsFor(sessionB));
    await waitFor(
      () =>
        requireElement<HTMLElement>(mounted.container, ".trace-incident-export").getAttribute(
          "data-session-id",
        ) === sessionB.session_id,
      "Cambio a sesión B",
    );
    const textB = scopeText(mounted.container);
    assert(textB.includes("Contrato v0.3"), "Contrato B visible");
    assert(!textB.includes(sessionA.session_id), "Sin residuos de la sesión A");
    const boxesB = queryAll<HTMLInputElement>(
      mounted.container,
      'li[data-screenshot-id] input[type="checkbox"]',
    );
    assert(boxesB.length === 2 && boxesB.every((checkbox) => !checkbox.checked), "Selección B vacía");
    assert(
      selectionCount(mounted.container) === "Ninguna captura seleccionada",
      "Contador B vacío",
    );
    assert(
      scopeText(destinationStatus(mounted.container)).includes(
        "Ningún destino elegido todavía.",
      ),
      "Destino se invalida al cambiar de sesión",
    );
    assert(exportButton(mounted.container).disabled, "Exportar deshabilitado en B");
    assert(!successNotice(mounted.container), "Sin éxito residual de A");
    const listB = queryAll<HTMLElement>(mounted.container, "li[data-screenshot-id]").map((item) =>
      item.getAttribute("data-screenshot-id"),
    );
    assert(
      JSON.stringify(listB) === JSON.stringify(["otra-01", "otra-02"]),
      "Catálogo B renderizado",
    );
    await waitFor(
      () =>
        loaderCalls.some((args) => args[0] === "otra-01") &&
        loaderCalls.some((args) => args[0] === "otra-02"),
      "Miniaturas de B solicitadas",
    );

    destinationButton(mounted.container).click();
    await waitFor(() => chooseDeferreds.length === 2, "Selector de destino B");
    await mounted.render(propsFor(sessionC));
    await waitFor(
      () =>
        requireElement<HTMLElement>(mounted.container, ".trace-incident-export").getAttribute(
          "data-session-id",
        ) === sessionC.session_id,
      "Cambio a sesión C",
    );
    chooseDeferreds[1].resolve({
      destinationId: "destino-b-obsoleto",
      displayName: "Destino B obsoleto",
    });
    await tick(40);
    assert(
      scopeText(destinationStatus(mounted.container)).includes(
        "Ningún destino elegido todavía.",
      ),
      "Respuesta de destino obsoleta ignorada tras cambiar de sesión",
    );
    assert(exportButton(mounted.container).disabled, "C sigue sin destino");

    destinationButton(mounted.container).click();
    await waitFor(() => chooseDeferreds.length === 3, "Selector de destino C");
    chooseDeferreds[2].resolve({ destinationId: "destino-c", displayName: "Destino C" });
    await waitFor(
      () =>
        destinationStatus(mounted.container).getAttribute("data-destination-selected") ===
        "true",
      "Destino C elegido",
    );
    exportButton(mounted.container).click();
    await waitFor(() => exportCalls.length === 2, "Exportación C iniciada");
    assert(exportCalls[1].sessionId === sessionC.session_id, "Petición de exportación de C");
    await mounted.render(propsFor(sessionD));
    await waitFor(
      () =>
        requireElement<HTMLElement>(mounted.container, ".trace-incident-export").getAttribute(
          "data-session-id",
        ) === sessionD.session_id,
      "Cambio a sesión D",
    );
    exportDeferreds[1].resolve(makeIncidentExportResult(sessionC, []));
    await tick(40);
    assert(!successNotice(mounted.container), "Éxito obsoleto de C ignorado en D");
    assert(!exportErrorNotice(mounted.container), "Sin error residual en D");
    assert(
      scopeText(destinationStatus(mounted.container)).includes(
        "Ningún destino elegido todavía.",
      ),
      "Destino de C no contamina D",
    );
    assert(exportButton(mounted.container).disabled, "Exportar deshabilitado en D");
    assert(
      !scopeText(mounted.container).includes(`trace-incident-${sessionC.session_id}`),
      "Sin nombres de paquete de C en D",
    );

    destinationButton(mounted.container).click();
    await waitFor(() => chooseDeferreds.length === 4, "Selector de destino D");
    chooseDeferreds[3].resolve({ destinationId: "destino-d", displayName: "Destino D" });
    await waitFor(
      () =>
        destinationStatus(mounted.container).getAttribute("data-destination-selected") ===
        "true",
      "Destino D elegido",
    );
    await mounted.render(propsFor(sessionDChanged));
    await waitFor(
      () => scopeText(mounted.container).includes("Sesión D cambiada"),
      "Misma sesión con contenido nuevo se invalida",
    );
    assert(
      scopeText(destinationStatus(mounted.container)).includes(
        "Ningún destino elegido todavía.",
      ),
      "El destino se invalida al cambiar el contenido de la sesión",
    );
    assert(
      selectionCount(mounted.container) === "Ninguna captura seleccionada",
      "La selección se invalida con el contenido nuevo",
    );
    assert(exportButton(mounted.container).disabled, "Exportar deshabilitado con contenido nuevo");
    const listDChanged = queryAll<HTMLElement>(mounted.container, "li[data-screenshot-id]").map(
      (item) => item.getAttribute("data-screenshot-id"),
    );
    assert(
      JSON.stringify(listDChanged) === JSON.stringify(["delta-02"]),
      "Catálogo nuevo renderizado",
    );
    assert(chooseCalls.every((args) => args.length === 0), "Selector sin argumentos en todo el flujo");
  } finally {
    await mounted.unmount();
  }
}

async function testContractValidatorsAndScopedCss(): Promise<void> {
  const session = createV02Session();
  const v03 = createV03Session();
  assert(
    validateInteractionSession(session).session_id === SYNTHETIC_SESSION_ID,
    "Sesión v0.2 sintética válida",
  );
  assert(validateInteractionSession(v03).contract_version === "0.3", "Sesión v0.3 sintética válida");

  assert(MAX_SELECTED_SCREENSHOTS === 500, "Límite de capturas");
  assert(MAX_SESSION_JSON_BYTES === 32 * 1024 * 1024, "Límite session.json");
  assert(MAX_REVIEW_JSON_BYTES === 8 * 1024 * 1024, "Límite review.json");
  assert(MAX_SCREENSHOT_BYTES === 32 * 1024 * 1024, "Límite por PNG");
  assert(MAX_TOTAL_SCREENSHOT_BYTES === 128 * 1024 * 1024, "Límite agregado PNG");
  assert(MAX_DECODED_PNG_BYTES === 128 * 1024 * 1024, "Límite de decodificación PNG");
  assert(MAX_REVIEW_MARKERS === 10_000, "Límite de marcas");
  assert(REVIEW_BUG_NOTE_MAX_CHARS === 280, "Límite de nota");
  assert(REVIEW_VERSION === "1", "Versión de review");
  assert(BUG_REPORT_FILE === "BUG_REPORT.md", "BUG_REPORT.md");
  assert(REPRODUCTION_FILE === "REPRODUCTION.md", "REPRODUCTION.md");
  assert(AGENT_INSTRUCTIONS_FILE === "AGENT_INSTRUCTIONS.md", "AGENT_INSTRUCTIONS.md");
  assert(STEPS_FILE === "steps.json", "steps.json");
  assert(MANIFEST_FILE === "manifest.json", "manifest.json");
  assert(FILTERED_LOGS_FILE === "filtered-logs.json", "filtered-logs.json");
  assert(LOG_REFERENCES_FILE === "LOG_REFERENCES.md", "LOG_REFERENCES.md");
  assert(MAX_SELECTED_LOG_ENTRIES === 10_000, "Límite de entradas de log");
  assert(MAX_LOG_ENTRY_ID_CHARS === 128, "Longitud máxima de ID de log");
  assert(STEPS_SCHEMA === "trace-incident-steps", "Esquema de pasos");
  assert(STEPS_SCHEMA_VERSION === "1", "Versión de pasos");
  assert(MANIFEST_SCHEMA === "trace-incident-manifest", "Esquema de manifiesto");
  assert(MANIFEST_VERSION === "1", "Versión de manifiesto");
  assert(PACKAGE_SCHEMA === "trace-incident-package", "Esquema de paquete");
  assert(
    JSON.stringify(INCIDENT_FIXED_DOCUMENTS.map((document) => document.file)) ===
      JSON.stringify([
        BUG_REPORT_FILE,
        REPRODUCTION_FILE,
        AGENT_INSTRUCTIONS_FILE,
        STEPS_FILE,
        MANIFEST_FILE,
      ]),
    "Documentos fijos del resumen",
  );

  assert(INCIDENT_ERROR_CODES.length === 37, "37 códigos de error de IncidentError");
  for (const code of INCIDENT_ERROR_CODES) {
    const message = INCIDENT_ERROR_MESSAGES[code];
    assert(typeof message === "string" && message.length > 10, `Mensaje para ${code}`);
    assert(
      describeIncidentExportError({ code }, "respaldo") === message,
      `describeIncidentExportError para ${code}`,
    );
  }
  assert(
    describeIncidentExportError({ code: "desconocido" }, "respaldo") === "respaldo",
    "Código desconocido usa respaldo",
  );
  assert(
    describeIncidentExportError(new Error("C:\\ruta\\secreta"), "respaldo") === "respaldo",
    "Error genérico no se muestra crudo",
  );
  assert(
    describeIncidentExportError(new IncidentExportHostError("invalid_png"), "respaldo") ===
      INCIDENT_ERROR_MESSAGES.invalid_png,
    "IncidentExportHostError se traduce por código",
  );
  assert(extractIncidentErrorCode({ code: "io_error" }) === "io_error", "Extrae código conocido");
  assert(extractIncidentErrorCode({ code: "otro" }) === null, "Ignora código desconocido");
  assert(extractIncidentErrorCode(null) === null, "Ignora errores no objeto");

  assert(
    JSON.stringify(validateIncidentDestination({ destinationId: " dst-1 ", displayName: " Salida " })) ===
      JSON.stringify({ destinationId: "dst-1", displayName: "Salida" }),
    "Destino válido normalizado",
  );
  const bareDestination = validateIncidentDestination({ destinationId: "dst" });
  assert(
    bareDestination !== null &&
      bareDestination.destinationId === "dst" &&
      !("displayName" in bareDestination),
    "Destino sin nombre visible",
  );
  const blankName = validateIncidentDestination({ destinationId: "dst", displayName: "   " });
  assert(
    blankName !== null && !("displayName" in blankName),
    "Nombre visible vacío se omite",
  );
  for (const invalid of [
    null,
    [],
    {},
    { destinationId: "" },
    { destinationId: 5 },
    { destinationId: "a/b" },
    { destinationId: "C:\\Users\\x" },
    { destinationId: "dst", displayName: "C:\\Users\\x" },
    { destinationId: "dst", extra: true },
  ]) {
    assert(
      validateIncidentDestination(invalid) === null,
      `Destino inválido rechazado: ${JSON.stringify(invalid)}`,
    );
  }

  const validResult = makeIncidentExportResult(session, ["cap-b", "cap-a"]);
  const normalizedResult = validateIncidentExportResult(validResult, {
    session,
    selectedScreenshotIds: ["cap-a", "cap-b"],
  });
  assert(
    JSON.stringify(normalizedResult.selected_screenshots.map((shot) => shot.screenshot_id)) ===
      JSON.stringify(["cap-b", "cap-a"]),
    "Resultado validado conserva el orden del catálogo",
  );
  assert(
    validateIncidentExportResult(validResult).zip_sha256 === ZIP_SHA,
    "Resultado válido sin expectativa",
  );
  assert(
    validateIncidentExportResult(makeIncidentExportResult(session, []), {
      session,
      selectedScreenshotIds: [],
    }).selected_screenshots.length === 0,
    "Selección vacía válida en resultado",
  );
  expectThrows(() => validateIncidentExportResult({ ...validResult, extra: true }), "extra");
  expectThrows(
    () => validateIncidentExportResult({ ...validResult, package_dir_name: "otro" }),
    "package_dir_name",
  );
  expectThrows(
    () => validateIncidentExportResult({ ...validResult, zip_file_name: "otro.zip" }),
    "zip_file_name",
  );
  expectThrows(
    () => validateIncidentExportResult({ ...validResult, zip_sha256: "AA".repeat(32) }),
    "zip_sha256",
  );
  expectThrows(
    () =>
      validateIncidentExportResult({
        ...validResult,
        selected_screenshots: validResult.selected_screenshots.map((shot) => ({
          ...shot,
          package_path: "../fuera.png",
        })),
      }),
    "package_path",
  );
  expectThrows(
    () =>
      validateIncidentExportResult({
        ...validResult,
        selected_screenshots: validResult.selected_screenshots.map((shot) => ({
          ...shot,
          extra: true,
        })),
      }),
    "extra",
  );
  const otherSession = createV03Session();
  expectThrows(
    () =>
      validateIncidentExportResult(makeIncidentExportResult(otherSession, []), {
        session,
        selectedScreenshotIds: [],
      }),
    "session_id",
  );
  const swappedResult = clone(validResult);
  swappedResult.selected_screenshots.reverse();
  expectThrows(
    () =>
      validateIncidentExportResult(swappedResult, {
        session,
        selectedScreenshotIds: ["cap-b", "cap-a"],
      }),
    "screenshot_id",
  );
  expectThrows(
    () =>
      validateIncidentExportResult(validResult, {
        session,
        selectedScreenshotIds: ["cap-b"],
      }),
    "selected_screenshots",
  );
  expectThrows(
    () =>
      validateIncidentExportResult(validResult, {
        session,
        selectedScreenshotIds: ["cap-a", "cap-inexistente"],
      }),
    "selectedScreenshotIds",
  );
  expectThrows(
    () =>
      validateIncidentExportResult(validResult, {
        session,
        selectedScreenshotIds: ["cap-a", "cap-a"],
      }),
    "selectedScreenshotIds",
  );
  const badDimensions = clone(validResult);
  badDimensions.selected_screenshots[0].width = 99;
  expectThrows(
    () =>
      validateIncidentExportResult(badDimensions, {
        session,
        selectedScreenshotIds: ["cap-b", "cap-a"],
      }),
    "width",
  );
  const badSha = clone(validResult);
  badSha.selected_screenshots[0].sha256 = "00".repeat(32);
  expectThrows(
    () =>
      validateIncidentExportResult(badSha, {
        session,
        selectedScreenshotIds: ["cap-b", "cap-a"],
      }),
    "sha256",
  );

  const privacyRegions = [
    {
      screenshot_id: "cap-b",
      regions: [{ x: 1, y: 1, width: 2, height: 2 }],
    },
  ];
  const unredactedResult = makeIncidentExportResult(session, ["cap-b"]);
  expectThrows(
    () =>
      validateIncidentExportResult(unredactedResult, {
        session,
        selectedScreenshotIds: ["cap-b"],
        privacyRegions,
      }),
    "sha256",
  );
  const derivativeResult = clone(unredactedResult);
  derivativeResult.selected_screenshots[0].sha256 = "99".repeat(32);
  const validatedPrivacy = validateIncidentExportResult(derivativeResult, {
    session,
    selectedScreenshotIds: ["cap-b"],
    privacyRegions,
  });
  assert(
    validatedPrivacy.selected_screenshots[0]?.sha256 === "99".repeat(32),
    "Resultado con derivado censurado acepta SHA-256 distinto al original",
  );
  expectThrows(
    () =>
      validateIncidentExportResult(derivativeResult, {
        session,
        selectedScreenshotIds: ["cap-b"],
        privacyRegions: [
          {
            screenshot_id: "cap-a",
            regions: [{ x: 1, y: 1, width: 2, height: 2 }],
          },
        ],
      }),
    "privacyRegions[0].screenshot_id",
  );

  const logEntryA = makeLogEntry("log-entry-a", {
    at_ms: 1_250,
    timestamp_utc: "2026-12-28T10:00:02.250Z",
    correlated_evidence: [
      { at_ms: 1_250, kind: "action", label: "Clic saneado" },
    ],
  });
  const logEntryB = makeLogEntry("log-entry-b", {
    at_ms: 2_500,
    timestamp_utc: "2026-12-28T10:00:03.500Z",
    level: "error",
    original_level: "ERROR",
    source_id: "source-02",
    message: "Fallo saneado",
    anonymized: true,
    message_truncated: true,
  });
  const resultWithLogs = makeIncidentExportResult(session, [], {
    selectedLogEntries: [logEntryA, logEntryB].map(exportedLogEntry),
  });
  const validatedLogs = validateIncidentExportResult(resultWithLogs, {
    session,
    selectedScreenshotIds: [],
    selectedLogEntries: [logEntryA, logEntryB],
  });
  assert(
    JSON.stringify(validatedLogs.selected_log_entries) ===
      JSON.stringify([exportedLogEntry(logEntryA), exportedLogEntry(logEntryB)]),
    "Resultado con entradas de log validadas en orden guardado",
  );
  const withoutSelectedLogs = clone(validResult) as unknown as Record<string, unknown>;
  delete withoutSelectedLogs.selected_log_entries;
  expectThrows(
    () => validateIncidentExportResult(withoutSelectedLogs),
    "selected_log_entries",
  );
  expectThrows(
    () =>
      validateIncidentExportResult(
        {
          ...resultWithLogs,
          selected_log_entries: resultWithLogs.selected_log_entries.map((entry) => ({
            ...entry,
            extra: true,
          })),
        },
        {
          session,
          selectedScreenshotIds: [],
          selectedLogEntries: [logEntryA, logEntryB],
        },
      ),
    "extra",
  );
  expectThrows(
    () =>
      validateIncidentExportResult({
        ...resultWithLogs,
        selected_log_entries: resultWithLogs.selected_log_entries.map((entry) => ({
          ...entry,
          entry_id: "../logs.json",
        })),
      }),
    "entry_id",
  );
  expectThrows(
    () =>
      validateIncidentExportResult({
        ...resultWithLogs,
        selected_log_entries: resultWithLogs.selected_log_entries.map((entry) => ({
          ...entry,
          timestamp_utc: "2026-12-28T10:00:02",
        })),
      }),
    "timestamp_utc",
  );
  expectThrows(
    () =>
      validateIncidentExportResult({
        ...resultWithLogs,
        selected_log_entries: resultWithLogs.selected_log_entries.map((entry) => ({
          ...entry,
          level: "fatal",
        })),
      }),
    "level",
  );
  expectThrows(
    () =>
      validateIncidentExportResult({
        ...resultWithLogs,
        selected_log_entries: resultWithLogs.selected_log_entries.map((entry) => ({
          ...entry,
          source_id: "app.log",
        })),
      }),
    "source_id",
  );
  expectThrows(
    () =>
      validateIncidentExportResult(
        {
          ...resultWithLogs,
          selected_log_entries: [...resultWithLogs.selected_log_entries].reverse(),
        },
        {
          session,
          selectedScreenshotIds: [],
          selectedLogEntries: [logEntryA, logEntryB],
        },
      ),
    "entry_id",
  );
  expectThrows(
    () =>
      validateIncidentExportResult(resultWithLogs, {
        session,
        selectedScreenshotIds: [],
        selectedLogEntries: [logEntryA],
      }),
    "selected_log_entries",
  );
  expectThrows(
    () =>
      validateIncidentExportResult(resultWithLogs, {
        session,
        selectedScreenshotIds: [],
      }),
    "selected_log_entries",
  );
  const badCorrelationCount = clone(resultWithLogs);
  badCorrelationCount.selected_log_entries[0].correlated_evidence_count = 0;
  expectThrows(
    () =>
      validateIncidentExportResult(badCorrelationCount, {
        session,
        selectedScreenshotIds: [],
        selectedLogEntries: [logEntryA, logEntryB],
      }),
    "correlated_evidence_count",
  );

  const absentReview = normalizeIncidentReview(null, session);
  assert(absentReview.review === null && absentReview.error === null, "Revisión nula válida");
  const foreign = normalizeIncidentReview(
    createSyntheticReview("TRACE-OTRA-000001"),
    session,
  );
  assert(
    foreign.review === null && foreign.error?.includes("no pertenece a la sesión actual"),
    "Revisión de otra sesión rechazada",
  );
  const normalized = normalizeIncidentReview(createSyntheticReview(session.session_id), session);
  assert(
    normalized.error === null &&
      normalized.review !== null &&
      JSON.stringify(normalized.review.bugMarkers.map((marker) => marker.eventIndex)) ===
        JSON.stringify([1, 3]),
    "Marcas normalizadas y ordenadas con normalizeReviewDraft",
  );
  const summary = summarizeIncidentReview(normalized.review);
  assert(
    summary.hasExpected &&
      summary.hasObserved &&
      summary.markerCount === 2 &&
      summary.noteCount === 1,
    "Resumen de revisión",
  );
  assert(
    JSON.stringify(orderedSelectedScreenshotIds(session.screenshots, ["cap-c", "cap-b", "cap-x"])) ===
      JSON.stringify(["cap-b", "cap-c"]),
    "Selección ordenada por catálogo e ignorando IDs ajenos",
  );

  await tick(20);
  const selectors: string[] = [];
  const keyframes: string[] = [];
  const collectRules = (rules: CSSRuleList): void => {
    for (const rule of Array.from(rules)) {
      if (rule instanceof CSSStyleRule) {
        for (const part of rule.selectorText.split(",")) {
          selectors.push(part.trim());
        }
      } else if (typeof CSSKeyframesRule !== "undefined" && rule instanceof CSSKeyframesRule) {
        keyframes.push(rule.name);
      } else {
        const grouping = rule as CSSRule & { cssRules?: CSSRuleList };
        if (grouping.cssRules) collectRules(grouping.cssRules);
      }
    }
  };
  for (const sheet of Array.from(document.styleSheets)) {
    let rules: CSSRuleList | null = null;
    try {
      rules = sheet.cssRules;
    } catch {
      rules = null;
    }
    if (rules) collectRules(rules);
  }
  assert(selectors.length >= 20, `CSS acotado cargado (${selectors.length} selectores)`);
  for (const selector of selectors) {
    assert(
      selector.startsWith(".trace-incident-export") ||
        selector.startsWith(".trace-privacy"),
      `Selector CSS fuera de ámbito: ${selector}`,
    );
  }
  assert(keyframes.length === 1, "Animación local declarada");
  for (const name of keyframes) {
    assert(
      name.startsWith("trace-incident-export-"),
      `Keyframes sin prefijo local: ${name}`,
    );
  }
}

async function testInvalidSessionFatal(): Promise<void> {
  const invalidSession = {
    ...createV02Session(),
    contract_version: "0.1",
  } as unknown as ReviewableSession;
  let loaderCalls = 0;
  let chooseCalls = 0;
  let exportCalls = 0;
  const mounted = await mountIncidentExport({
    session: invalidSession,
    heading: "Exportar incidente revisado",
    className: "clase-extra",
    loadScreenshotThumbnail: () => {
      loaderCalls += 1;
      return { url: PNG_DATA_URL };
    },
    onChooseDestination: () => {
      chooseCalls += 1;
      return null;
    },
    onExportIncident: () => {
      exportCalls += 1;
      return makeIncidentExportResult(createV02Session(), []);
    },
  });
  try {
    const root = requireElement<HTMLElement>(mounted.container, ".trace-incident-export");
    assert(root.classList.contains("clase-extra"), "className se aplica en el error fatal");
    const fatal = requireElement<HTMLElement>(
      mounted.container,
      ".trace-incident-export__fatal",
    );
    assert(fatal.getAttribute("role") === "alert", "Error fatal con rol alert");
    const fatalText = scopeText(fatal);
    assert(
      fatalText.includes("Exportar incidente revisado"),
      "Título personalizado en error fatal",
    );
    assert(
      fatalText.includes("No se puede preparar la exportación"),
      "Mensaje de error fatal",
    );
    assert(fatalText.includes("contract_version"), "Ruta de contrato en error fatal");
    assert(
      fatalText.includes("contrato local v0.2/v0.3"),
      "Explicación de contrato en error fatal",
    );
    assert(queryAll(mounted.container, "button").length === 0, "Sin acciones en error fatal");
    assert(queryAll(mounted.container, "input").length === 0, "Sin checkboxes en error fatal");
    assert(loaderCalls === 0 && chooseCalls === 0 && exportCalls === 0, "Sin callbacks en error fatal");
  } finally {
    await mounted.unmount();
  }
}

async function testSavedLogsPartialAndNoSelection(): Promise<void> {
  const session = createV02Session();
  const entries = [
    makeLogEntry("log-a", { at_ms: 100, timestamp_utc: "2026-12-28T10:00:01.000Z" }),
    makeLogEntry("log-b", {
      at_ms: 1_250,
      timestamp_utc: "2026-12-28T10:00:02.250Z",
      level: "error",
      original_level: "ERROR",
      source_id: "source-02",
      message: "Fallo saneado password=[REDACTADO]",
      anonymized: true,
      message_truncated: true,
      correlated_evidence: [{ at_ms: 1_250, kind: "action", label: "Clic" }],
    }),
    makeLogEntry("log-c", {
      at_ms: 2_500,
      timestamp_utc: "2026-12-28T10:00:03.500Z",
      level: "warning",
      original_level: "WARN",
      message: "Aviso guardado final",
    }),
  ];
  const savedLogs = makeSavedLogs(session.session_id, entries);
  const exportCalls: IncidentExportSubmission[] = [];
  const onExportIncident: ExportIncidentHandler = (submission) => {
    exportCalls.push(clone(submission));
    const chosen = new Set(submission.request.selected_log_entries);
    return makeIncidentExportResult(session, [], {
      selectedLogEntries: entries
        .filter((entry) => chosen.has(entry.entry_id))
        .map(exportedLogEntry),
    });
  };
  const mounted = await mountIncidentExport({
    session,
    savedLogs,
    loadScreenshotThumbnail: () => ({ url: PNG_DATA_URL }),
    onChooseDestination: () => ({
      destinationId: "destino-logs-ui",
      displayName: "Destino logs UI",
    }),
    onExportIncident,
  });
  try {
    const section = logSection(mounted.container);
    assert(
      queryAll(section, "li[data-log-entry-id]").length === 3,
      "tres entradas guardadas visibles",
    );
    assert(
      queryAll<HTMLInputElement>(section, 'li[data-log-entry-id] input[type="checkbox"]').every(
        (checkbox) => !checkbox.checked,
      ),
      "ninguna entrada de log seleccionada por defecto",
    );
    assert(
      logSelectionCount(mounted.container) === "Ninguna entrada de log seleccionada",
      "contador de logs vacío por defecto",
    );
    const sectionText = scopeText(section);
    assert(
      sectionText.includes("Fallo saneado password=[REDACTADO]"),
      "mensaje guardado saneado visible",
    );
    assert(sectionText.includes("Anonimizada"), "marca de anonimización visible");
    assert(sectionText.includes("Mensaje recortado"), "marca de mensaje recortado visible");
    assert(sectionText.includes("source-02"), "fuente opaca visible");
    const summaryText = scopeText(mounted.container);
    assert(
      summaryText.includes(FILTERED_LOGS_FILE) &&
        summaryText.includes(LOG_REFERENCES_FILE),
      "resumen nombra los archivos de logs condicionales",
    );

    destinationButton(mounted.container).click();
    await waitFor(
      () =>
        destinationStatus(mounted.container).getAttribute("data-destination-selected") ===
        "true",
      "destino elegido para logs",
    );
    assert(!exportButton(mounted.container).disabled, "exportar habilitado sin logs");
    exportButton(mounted.container).click();
    await waitFor(() => exportCalls.length === 1, "exportación sin logs");
    const first = exportCalls[0];
    assert(
      JSON.stringify(Object.keys(first.request)) ===
        JSON.stringify(["selected_screenshots", "selected_log_entries"]),
      "petición con ambos campos de selección",
    );
    assert(
      JSON.stringify(first.request) ===
        JSON.stringify({ selected_screenshots: [], selected_log_entries: [] }),
      "sin selección no se envían logs",
    );
    const emptySuccess = await waitFor(
      () => successNotice(mounted.container),
      "éxito sin logs",
    );
    assert(
      scopeText(emptySuccess).includes("Ninguno (paquete sin logs)"),
      "éxito indica ausencia de logs",
    );

    // Selección parcial en orden guardado aunque se marque en orden inverso.
    logCheckbox(mounted.container, "log-c").click();
    await tick(20);
    logCheckbox(mounted.container, "log-a").click();
    await waitFor(
      () =>
        logSelectionCount(mounted.container) ===
        "2 entradas de log seleccionadas de 3",
      "dos de tres entradas seleccionadas",
    );
    await waitFor(() => !successNotice(mounted.container), "el éxito se limpia al seleccionar logs");
    exportButton(mounted.container).click();
    await waitFor(() => exportCalls.length === 2, "segunda exportación con logs parciales");
    assert(
      JSON.stringify(exportCalls[1].request) ===
        JSON.stringify({
          selected_screenshots: [],
          selected_log_entries: ["log-a", "log-c"],
        }),
      "solo se exportan las entradas elegidas en orden guardado",
    );
    const logSuccess = await waitFor(
      () => successNotice(mounted.container),
      "éxito con logs parciales",
    );
    assert(
      scopeText(logSuccess).includes("2 entradas de log incluidas"),
      "éxito indica dos entradas incluidas",
    );
    const resultLogs = scopeText(
      requireElement(mounted.container, ".trace-incident-export__result-logs"),
    );
    assert(resultLogs.includes("log-a") && resultLogs.includes("log-c"), "resultado lista elegidas");
    assert(!resultLogs.includes("log-b"), "resultado omite entrada no elegida");

    const selectAllLogs = queryAll<HTMLButtonElement>(
      logSection(mounted.container),
      ".trace-incident-export__selection-actions button",
    ).find((button) => cleanText(button.textContent) === "Seleccionar todas");
    assert(selectAllLogs, "botón Seleccionar todas de logs");
    selectAllLogs.click();
    await waitFor(
      () =>
        logSelectionCount(mounted.container) ===
        "3 entradas de log seleccionadas de 3",
      "selección de todas las entradas guardadas",
    );
    const clearLogs = queryAll<HTMLButtonElement>(
      logSection(mounted.container),
      ".trace-incident-export__selection-actions button",
    ).find((button) => cleanText(button.textContent) === "Quitar selección");
    assert(clearLogs, "botón Quitar selección de logs");
    clearLogs.click();
    await waitFor(
      () =>
        logSelectionCount(mounted.container) ===
        "Ninguna entrada de log seleccionada",
      "selección de logs vacía tras limpiar",
    );
  } finally {
    await mounted.unmount();
  }
}

async function testSavedLogsInvalidationStaleAndErrors(): Promise<void> {
  const sessionA = createV02Session();
  const sessionB = createV03Session();
  const entriesA = [
    makeLogEntry("log-a", { message: "Mensaje A saneado" }),
    makeLogEntry("log-b", { message: "Mensaje B saneado" }),
  ];
  const entriesB = [
    makeLogEntry("log-new-1", { message: "Mensaje nuevo 1 saneado" }),
    makeLogEntry("log-new-2", { message: "Mensaje nuevo 2 saneado" }),
  ];
  const entriesSessionB = [
    makeLogEntry("log-b-session", { message: "Mensaje sesión B saneado" }),
  ];
  const savedLogsA = makeSavedLogs(sessionA.session_id, entriesA);
  const savedLogsB = makeSavedLogs(sessionA.session_id, entriesB);
  const savedLogsSessionB = makeSavedLogs(sessionB.session_id, entriesSessionB);

  let currentSession: ReviewableSession = sessionA;
  let currentSavedLogs = savedLogsA;
  let exportMode: "ok" | "host-error" | "bad-result" = "ok";
  const exportCalls: IncidentExportSubmission[] = [];
  const onExportIncident: ExportIncidentHandler = (submission) => {
    exportCalls.push(clone(submission));
    if (exportMode === "host-error") {
      throw new IncidentExportHostError("saved_logs_session_mismatch");
    }
    if (exportMode === "bad-result") {
      return makeIncidentExportResult(currentSession, [], { selectedLogEntries: [] });
    }
    const chosen = new Set(submission.request.selected_log_entries);
    return makeIncidentExportResult(currentSession, [], {
      selectedLogEntries: currentSavedLogs.entries
        .filter((entry) => chosen.has(entry.entry_id))
        .map(exportedLogEntry),
    });
  };
  const propsFor = (
    session: ReviewableSession,
    savedLogs: SavedApplicationLogs | null,
    overrides: Partial<IncidentExportProps> = {},
  ): IncidentExportProps => ({
    session,
    savedLogs,
    loadScreenshotThumbnail: () => ({ url: PNG_DATA_URL }),
    onChooseDestination: () => ({
      destinationId: "destino-logs-invalido",
      displayName: "Destino logs",
    }),
    onExportIncident,
    ...overrides,
  });

  const mounted = await mountIncidentExport(propsFor(sessionA, savedLogsA));
  try {
    destinationButton(mounted.container).click();
    await waitFor(
      () =>
        destinationStatus(mounted.container).getAttribute("data-destination-selected") ===
        "true",
      "destino elegido antes de reemplazar logs",
    );
    logCheckbox(mounted.container, "log-a").click();
    await waitFor(
      () => logSelectionCount(mounted.container) === "1 entrada de log seleccionada de 2",
      "selección inicial de log",
    );

    // Reemplazo de logs: la selección anterior queda obsoleta y bloquea.
    currentSavedLogs = savedLogsB;
    await mounted.render(propsFor(sessionA, savedLogsB));
    await waitFor(
      () => query<HTMLElement>(mounted.container, '[data-log-selection-stale="true"]'),
      "aviso de selección obsoleta tras cambiar logs",
    );
    const staleNotice = requireElement<HTMLElement>(
      mounted.container,
      '[data-log-selection-stale="true"]',
    );
    assert(scopeText(staleNotice).includes("obsoleta"), "copy de selección obsoleta");
    assert(
      logSelectionCount(mounted.container) === "Ninguna entrada de log seleccionada",
      "contador de logs invalidado",
    );
    const newCheckbox = logCheckbox(mounted.container, "log-new-2");
    assert(!newCheckbox.checked, "nueva entrada no aparece marcada");
    assert(newCheckbox.disabled, "nueva entrada bloqueada mientras la selección es obsoleta");
    assert(exportButton(mounted.container).disabled, "exportación bloqueada por selección obsoleta");
    exportButton(mounted.container).click();
    await tick(20);
    assert(exportCalls.length === 0, "no se exporta con selección obsoleta");

    const staleClear = queryAll<HTMLButtonElement>(
      logSection(mounted.container),
      ".trace-incident-export__selection-actions button",
    ).find((button) => cleanText(button.textContent) === "Quitar selección");
    assert(staleClear && !staleClear.disabled, "botón para descartar selección obsoleta");
    staleClear.click();
    await waitFor(
      () => !query(mounted.container, '[data-log-selection-stale="true"]'),
      "aviso obsoleto retirado",
    );
    assert(!exportButton(mounted.container).disabled, "exportación rehabilitada sin selección");

    // Errores del backend y resultado incoherente con la selección.
    logCheckbox(mounted.container, "log-new-2").click();
    await waitFor(
      () => logSelectionCount(mounted.container) === "1 entrada de log seleccionada de 2",
      "entrada nueva seleccionada",
    );
    exportMode = "host-error";
    exportButton(mounted.container).click();
    await waitFor(
      () => exportErrorNotice(mounted.container),
      "error tipado de logs en backend",
    );
    const hostError = requireElement<HTMLElement>(
      mounted.container,
      '[data-export-status="error"]',
    );
    assert(
      hostError.getAttribute("data-error-code") === "saved_logs_session_mismatch",
      "código estático de logs de otra sesión",
    );
    assert(
      scopeText(hostError).includes("pertenecen a otra sesión"),
      "copy estático de logs de otra sesión",
    );
    exportMode = "bad-result";
    exportButton(mounted.container).click();
    await waitFor(
      () =>
        scopeText(exportErrorNotice(mounted.container) ?? document.createElement("div")).includes(
          "La respuesta de exportación no cumple el contrato de trace-incident",
        ),
      "resultado sin las entradas elegidas rechazado",
    );
    assert(!successNotice(mounted.container), "resultado inválido no marca éxito");
    exportMode = "ok";
    exportButton(mounted.container).click();
    await waitFor(() => successNotice(mounted.container), "reintento válido con logs nuevos");
    assert(
      JSON.stringify(exportCalls[2].request.selected_log_entries) === '["log-new-2"]',
      "solo la entrada nueva se envía al reintento",
    );

    // Logs guardados de otra sesión o inválidos bloquean sin mostrarse.
    await mounted.render(
      propsFor(sessionA, {
        ...savedLogsB,
        sessionId: sessionB.session_id,
      }),
    );
    const invalidAlert = await waitFor(
      () => query<HTMLElement>(mounted.container, '[data-saved-logs-error="true"]'),
      "alerta de logs de otra sesión en el componente",
    );
    assert(
      scopeText(invalidAlert).includes("pertenecen a otra sesión"),
      "mensaje de sesión ajena en logs",
    );
    assert(
      !logSection(mounted.container).querySelector("li[data-log-entry-id]"),
      "no se muestran entradas de logs ajenos",
    );
    assert(exportButton(mounted.container).disabled, "exportación bloqueada con logs ajenos");

    await mounted.render(
      propsFor(sessionA, makeSavedLogs(sessionA.session_id, [
        makeLogEntry("log-malo", { source_id: "app.log" }),
      ])),
    );
    const malformedAlert = await waitFor(
      () => query<HTMLElement>(mounted.container, '[data-saved-logs-error="true"]'),
      "alerta de entradas guardadas mal formadas",
    );
    assert(
      scopeText(malformedAlert).includes("no son válidas para esta sesión"),
      "entradas no saneadas o inválidas rechazadas",
    );
    assert(
      !logSection(mounted.container).querySelector("li[data-log-entry-id]"),
      "no se muestran entradas inválidas",
    );

    // Cambio de sesión reinicia la selección y el destino.
    currentSession = sessionB;
    currentSavedLogs = savedLogsSessionB;
    await mounted.render(propsFor(sessionB, savedLogsSessionB));
    await waitFor(
      () =>
        requireElement<HTMLElement>(mounted.container, ".trace-incident-export").getAttribute(
          "data-session-id",
        ) === sessionB.session_id,
      "cambio a sesión B en exportación",
    );
    assert(
      scopeText(destinationStatus(mounted.container)).includes(
        "Ningún destino elegido todavía.",
      ),
      "destino invalidado al cambiar de sesión",
    );
    assert(
      logSelectionCount(mounted.container) === "Ninguna entrada de log seleccionada",
      "selección de logs reiniciada al cambiar de sesión",
    );
    assert(!query(mounted.container, '[data-log-selection-stale="true"]'), "sin obsoletos en sesión B");
    assert(!query(mounted.container, '[data-saved-logs-error="true"]'), "sin alertas en sesión B");
    assert(
      logSection(mounted.container).querySelector('li[data-log-entry-id="log-b-session"]'),
      "entradas guardadas de sesión B visibles",
    );
    assert(
      !logSection(mounted.container).querySelector('li[data-log-entry-id="log-new-2"]'),
      "entradas de sesión A no contaminan B",
    );
  } finally {
    await mounted.unmount();
  }
}

async function testPrivacyRegionsPerScreenshotInvalidationAndErrors(): Promise<void> {
  const session = createV02Session();
  const exportCalls: IncidentExportSubmission[] = [];
  const privacyLoads: string[] = [];
  let mode: "error" | "ok" = "error";
  const onExportIncident: ExportIncidentHandler = (submission) => {
    exportCalls.push(clone(submission));
    if (mode === "error") {
      throw { code: "privacy_redaction_failed" };
    }
    const base = makeIncidentExportResult(session, submission.request.selected_screenshots);
    return {
      ...base,
      selected_screenshots: base.selected_screenshots.map((shot) => ({
        ...shot,
        sha256: submission.request.privacy_regions?.some(
          (entry) => entry.screenshot_id === shot.screenshot_id && entry.regions.length > 0,
        )
          ? "99".repeat(32)
          : shot.sha256,
      })),
    };
  };
  const mounted = await mountIncidentExport({
    session,
    loadScreenshotThumbnail: () => ({ url: PNG_DATA_URL }),
    loadPrivacyScreenshot: (screenshotId) => {
      privacyLoads.push(screenshotId);
      return { url: PNG_DATA_URL, width: 4, height: 4 };
    },
    onChooseDestination: () => ({
      destinationId: "destino-privacidad",
      displayName: "Salida privacidad",
    }),
    onExportIncident,
  });
  try {
    const row = (id: string) =>
      requireElement<HTMLElement>(
        mounted.container,
        `li[data-screenshot-id="${id}"]`,
        `Fila de captura ${id}`,
      );
    const panel = () =>
      requireElement<HTMLElement>(mounted.container, '[data-role="privacy-panel"]');

    destinationButton(mounted.container).click();
    await waitFor(
      () =>
        destinationStatus(mounted.container).getAttribute("data-destination-selected") ===
        "true",
      "destino opaco elegido",
    );
    assert(
      !row("cap-a").querySelector('[data-action="edit-privacy"]'),
      "Una captura no seleccionada no ofrece editor de privacidad",
    );
    await setShotChecked(mounted.container, "cap-a", true);
    await waitFor(
      () => row("cap-a").querySelector('[data-action="edit-privacy"]'),
      "botón de regiones sensibles en captura seleccionada",
    );
    assert(!exportButton(mounted.container).disabled, "exportar habilitado sin regiones");
    requireElement<HTMLButtonElement>(row("cap-a"), '[data-action="edit-privacy"]').click();
    await waitFor(
      () =>
        query<HTMLElement>(
          mounted.container,
          '[data-role="privacy-panel"] .trace-privacy [data-role="canvas"]',
        ),
      "editor de regiones sensibles cargado",
    );
    assert(
      privacyLoads.length === 1 && privacyLoads[0] === "cap-a",
      "el cargador completo recibe solo el ID del catálogo",
    );

    requireElement<HTMLButtonElement>(
      panel(),
      '.trace-privacy [data-action="add-region"]',
    ).click();
    await waitFor(
      () => query<HTMLElement>(panel(), ".trace-privacy [data-role='regions-list'] li"),
      "región marcada en la captura seleccionada",
    );
    await waitFor(
      () => row("cap-a").querySelector('[data-privacy-status="pending"]'),
      "estado pendiente de confirmación visible",
    );
    assert(
      exportButton(mounted.container).disabled,
      "exportación bloqueada con regiones sin confirmar",
    );
    assert(
      scopeText(incidentRootOrContainer(mounted.container)).includes(
        "regiones sensibles sin confirmar",
      ),
      "aviso de bloqueo por regiones sin confirmar",
    );

    const checkbox = requireElement<HTMLInputElement>(
      panel(),
      '[data-role="confirm-checkbox"]',
    );
    checkbox.click();
    await tick(20);
    requireElement<HTMLButtonElement>(
      panel(),
      '.trace-privacy [data-action="confirm-regions"]',
    ).click();
    await waitFor(
      () =>
        row("cap-a").querySelector('[data-privacy-status="confirmed"]') &&
        scopeText(panel()).includes("Confirmación vigente"),
      "región confirmada para la captura",
    );
    assert(!exportButton(mounted.container).disabled, "exportar habilitado tras confirmar");

    exportButton(mounted.container).click();
    await waitFor(
      () => exportErrorNotice(mounted.container),
      "error de privacidad del backend",
    );
    assert(
      exportErrorNotice(mounted.container)?.getAttribute("data-error-code") ===
        "privacy_redaction_failed",
      "código estático de error de privacidad",
    );
    assert(
      scopeText(exportErrorNotice(mounted.container)!).includes(
        "La exportación se bloqueó y no se incluyó el PNG original",
      ),
      "copy seguro de bloqueo sin fallback al original",
    );
    assert(!successNotice(mounted.container), "sin éxito tras error de privacidad");
    assert(exportCalls.length === 1, "una llamada fallida de exportación");

    mode = "ok";
    exportButton(mounted.container).click();
    await waitFor(
      () => successNotice(mounted.container),
      "exportación con derivado censurado exitosa",
    );
    const totalAfterRetry = exportCalls.length as number;
    assert(totalAfterRetry === 2, "reintento con derivado");
    const request = exportCalls[1]!.request;
    assert(
      JSON.stringify(request.privacy_regions) ===
        JSON.stringify([
          {
            screenshot_id: "cap-a",
            regions: [{ x: 1, y: 1, width: 1, height: 1 }],
          },
        ]),
      "la petición incluye las regiones confirmadas por captura",
    );
    assert(
      JSON.stringify(request.selected_screenshots) === '["cap-a"]' &&
        JSON.stringify(request.selected_log_entries) === "[]",
      "selección explícita conservada junto a regiones",
    );
    const success = successNotice(mounted.container);
    const appliedShot = requireElement<HTMLElement>(
      success!,
      '[data-privacy-applied="true"]',
    );
    assert(
      scopeText(appliedShot).includes("derivado censurado sin metadatos"),
      "resultado marca el derivado censurado",
    );

    // Editar tras confirmar invalida la confirmación y bloquea de nuevo.
    requireElement<HTMLButtonElement>(
      panel(),
      '.trace-privacy [data-action="add-region"]',
    ).click();
    await waitFor(
      () => row("cap-a").querySelector('[data-privacy-status="pending"]'),
      "edición invalida la confirmación y vuelve a pendiente",
    );
    assert(exportButton(mounted.container).disabled, "edición bloquea exportación");
    assert(
      scopeText(requireElement<HTMLElement>(mounted.container, '[data-role="privacy-notice"]')).includes(
        "invalidada",
      ),
      "aviso explícito de confirmación invalidada",
    );
    assert(!successNotice(mounted.container), "éxito anterior descartado al invalidar");

    // Reconfirmar y después deseleccionar la captura invalida la selección.
    const checkbox2 = requireElement<HTMLInputElement>(
      panel(),
      '[data-role="confirm-checkbox"]',
    );
    if (!checkbox2.checked) {
      checkbox2.click();
      await tick(20);
    }
    requireElement<HTMLButtonElement>(
      panel(),
      '.trace-privacy [data-action="confirm-regions"]',
    ).click();
    await waitFor(
      () => row("cap-a").querySelector('[data-privacy-status="confirmed"]'),
      "segunda confirmación vigente",
    );
    await setShotChecked(mounted.container, "cap-a", false);
    await waitFor(
      () => !query(mounted.container, '[data-role="privacy-panel"]'),
      "editor cerrado al deseleccionar la captura",
    );
    assert(
      scopeText(requireElement<HTMLElement>(mounted.container, '[data-role="privacy-notice"]')).includes(
        "invalidaron",
      ),
      "aviso de invalidación por deselección",
    );
    assert(!exportButton(mounted.container).disabled, "exportar habilitado sin captura");
    exportButton(mounted.container).click();
    await waitFor(
      () => successNotice(mounted.container),
      "exportación sin selección tras invalidar",
    );
    const totalAfterInvalidating = exportCalls.length as number;
    assert(totalAfterInvalidating === 3, "exportación tras invalidar selección");
    const finalRequest = exportCalls[2]!.request;
    assert(
      !("privacy_regions" in finalRequest),
      "una región obsoleta no se envía tras deseleccionar",
    );
    assert(
      JSON.stringify(finalRequest.selected_screenshots) === "[]",
      "selección vacía tras deseleccionar",
    );
  } finally {
    await mounted.unmount();
  }
}

function incidentRootOrContainer(container: ParentNode): HTMLElement {
  return requireElement<HTMLElement>(container, ".trace-incident-export");
}

async function testPrivacyLoaderErrorBlocksUntilRetry(): Promise<void> {
  const session = createV02Session();
  let attempts = 0;
  const mounted = await mountIncidentExport({
    session,
    loadScreenshotThumbnail: () => ({ url: PNG_DATA_URL }),
    loadPrivacyScreenshot: async () => {
      attempts += 1;
      if (attempts === 1) throw new Error("fallo sintético de carga");
      return { url: PNG_DATA_URL, width: 4, height: 4 };
    },
    onChooseDestination: () => ({
      destinationId: "destino-error-carga",
      displayName: "Salida error carga",
    }),
    onExportIncident: () => makeIncidentExportResult(session, []),
  });
  try {
    destinationButton(mounted.container).click();
    await waitFor(
      () =>
        destinationStatus(mounted.container).getAttribute("data-destination-selected") ===
        "true",
      "destino elegido para error de carga",
    );
    await setShotChecked(mounted.container, "cap-a", true);
    requireElement<HTMLButtonElement>(
      mounted.container,
      'li[data-screenshot-id="cap-a"] [data-action="edit-privacy"]',
    ).click();
    await waitFor(
      () => query<HTMLElement>(mounted.container, '[data-role="privacy-load-error"]'),
      "error de carga del editor de privacidad",
    );
    assert(
      exportButton(mounted.container).disabled,
      "error de privacidad bloquea la exportación",
    );
    assert(
      scopeText(requireElement<HTMLElement>(mounted.container, '[data-role="privacy-block"]')).includes(
        "Exportación bloqueada por privacidad",
      ),
      "aviso de bloqueo por error de privacidad",
    );
    requireElement<HTMLButtonElement>(
      mounted.container,
      '[data-action="retry-privacy"]',
    ).click();
    await waitFor(
      () =>
        query<HTMLElement>(
          mounted.container,
          '[data-role="privacy-panel"] .trace-privacy [data-role="canvas"]',
        ),
      "editor recuperado tras reintento",
    );
    await waitFor(
      () => !exportButton(mounted.container).disabled,
      "exportación rehabilitada tras cargar la captura",
    );
    assert(attempts === 2, "dos intentos de carga del PNG para privacidad");
  } finally {
    await mounted.unmount();
  }
}

async function run(): Promise<void> {
  const tests: Array<[string, () => Promise<void>]> = [
    ["estado inicial, resumen de documentos y advertencia", testInitialSummaryAndWarning],
    ["miniaturas seguras por ID: ausente, error y reintento; sin loader", testSecureThumbnails],
    [
      "selección explícita, destino nativo, exportación tipada y éxito",
      testSelectionDestinationAndExport,
    ],
    ["bloqueo por notas pendientes y revisión ajena", testPendingNotesAndReviewMismatch],
    ["errores de destino y exportación, reintento y resultado inválido", testDestinationAndExportErrors],
    ["invalidación al cambiar de sesión y respuestas asíncronas obsoletas", testSessionInvalidationAndStaleAsync],
    ["contrato, validadores y CSS acotado", testContractValidatorsAndScopedCss],
    ["sesión inválida: error fatal sin callbacks", testInvalidSessionFatal],
    [
      "logs guardados: sin selección por defecto y selección parcial por ID",
      testSavedLogsPartialAndNoSelection,
    ],
    [
      "logs guardados: reemplazo, selección obsoleta, errores y cambio de sesión",
      testSavedLogsInvalidationStaleAndErrors,
    ],
    [
      "privacidad: regiones por PNG, confirmación, error bloqueante e invalidación",
      testPrivacyRegionsPerScreenshotInvalidationAndErrors,
    ],
    [
      "privacidad: error de carga bloquea exportación hasta reintento",
      testPrivacyLoaderErrorBlocksUntilRetry,
    ],
  ];
  for (const [name, test] of tests) {
    try {
      await test();
      results.passed += 1;
      results.completed.push(name);
    } catch (error) {
      results.failed += 1;
      results.errors.push(
        `${name}: ${error instanceof Error ? error.message : String(error)}`,
      );
    }
  }
  const output = document.getElementById("test-results");
  if (output) {
    output.textContent = btoa(unescape(encodeURIComponent(JSON.stringify(results))));
  }
  document.title =
    results.failed === 0 ? "TRACE_INCIDENT_EXPORT_UI_OK" : "TRACE_INCIDENT_EXPORT_UI_FAIL";
}

void run().catch((error: unknown) => {
  results.failed += 1;
  results.errors.push(
    `Error inesperado: ${error instanceof Error ? error.message : String(error)}`,
  );
  const output = document.getElementById("test-results");
  if (output) {
    output.textContent = btoa(unescape(encodeURIComponent(JSON.stringify(results))));
  }
  document.title = "TRACE_INCIDENT_EXPORT_UI_FAIL";
});
