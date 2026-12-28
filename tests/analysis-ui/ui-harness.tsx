import { createRoot, type Root } from "react-dom/client";
import {
  ANALYSIS_ERROR_CODES,
  ANALYSIS_ERROR_MESSAGES,
  ANALYSIS_INPUT_SCHEMA,
  ANALYSIS_INPUT_SCHEMA_VERSION,
  ANALYSIS_OMISSION_CODES,
  ANALYSIS_RESPONSE_SCHEMA,
  MAX_CONTEXT_JSON_BYTES,
  MAX_RESPONSE_BYTES,
  MAX_RESPONSE_CITATIONS,
  MAX_RESPONSE_FINDINGS,
  MAX_RESPONSE_LIMITATIONS,
  MAX_RESPONSE_LIMITATION_CHARS,
  MAX_RESPONSE_STATEMENT_CHARS,
  MAX_RESPONSE_SUMMARY_CHARS,
  MAX_SELECTED_IMAGES,
  MAX_SELECTED_LOG_ENTRIES,
  MAX_UNTRUSTED_TEXT_CHARS,
  AnalysisContractError,
  AnalysisHostError,
  AnalysisPreview,
  createEmptyAnalysisRequest,
  describeAnalysisContractError,
  describeAnalysisError,
  extractAnalysisErrorCode,
  isValidRelativePngPath,
  isValidUtcTimestamp,
  validateAnalysisPreview,
  validateAnalysisRequest,
  validateAnalysisResponse,
  validateLogEntryCandidates,
  validateProviders,
  validateScreenshotCandidates,
} from "../../src/features/analysis";
import type {
  AnalysisEvidenceNavigation,
  AnalysisPreviewData,
  AnalysisPreviewProps,
  AnalysisRequest,
  AnalysisSubmission,
  LogEntryCandidate,
  ModelResponse,
  ScreenshotCandidate,
} from "../../src/features/analysis";
import {
  LOG_10,
  LOG_12,
  LOGS,
  PRIVATE_SENTINELS,
  PROVIDERS,
  PROVIDER_EXTERNAL,
  PROVIDER_LOCAL,
  PROVIDER_UNKNOWN,
  SESSION_ID,
  SHOT_01,
  SHOT_02,
  SHOT_03,
  SHOTS,
  makeInvalidCitationResponse,
  makePreviewData,
  makeValidResponse,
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

function assertEqual<T>(actual: T, expected: T, message: string): void {
  if (actual !== expected) {
    throw new Error(
      `${message}: esperado ${JSON.stringify(expected)}, recibido ${JSON.stringify(actual)}`,
    );
  }
}

function assertDeepEqual(actual: unknown, expected: unknown, message: string): void {
  const a = JSON.stringify(actual);
  const b = JSON.stringify(expected);
  if (a !== b) throw new Error(`${message}: esperado ${b}, recibido ${a}`);
}

function tick(ms = 0): Promise<void> {
  return new Promise((resolve) => window.setTimeout(resolve, ms));
}

function clone<T>(value: T): T {
  return JSON.parse(JSON.stringify(value)) as T;
}

function cleanText(value: string | null | undefined): string {
  return (value ?? "").replace(/\s+/g, " ").trim();
}

function scopeText(scope: ParentNode): string {
  return cleanText(scope.textContent);
}

function queryText(scope: ParentNode, selector: string): string {
  return cleanText(scope.querySelector<HTMLElement>(selector)?.textContent);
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
  timeoutMs = 6000,
): Promise<T> {
  const started = Date.now();
  for (;;) {
    const value = predicate();
    if (value) return value;
    if (Date.now() - started > timeoutMs) {
      const visible = cleanText(
        document.querySelector(".trace-analysis")?.textContent ??
          document.body.textContent ??
          "",
      ).slice(0, 620);
      throw new Error(`Tiempo de espera agotado: ${message}. Visible: ${visible}`);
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

function captureContractError(fn: () => unknown): AnalysisContractError {
  try {
    fn();
  } catch (error) {
    if (error instanceof AnalysisContractError) return error;
    throw new Error(
      `Se esperaba AnalysisContractError y se recibió ${error instanceof Error ? error.name : typeof error}`,
    );
  }
  throw new Error("Se esperaba AnalysisContractError y no se lanzó");
}

interface MountedAnalysis {
  container: HTMLElement;
  render: (props: AnalysisPreviewProps) => Promise<void>;
  unmount: () => Promise<void>;
}

async function mountAnalysis(props: AnalysisPreviewProps): Promise<MountedAnalysis> {
  const host = requireElement<HTMLElement>(document, "#root", "Contenedor raíz");
  const container = document.createElement("div");
  host.appendChild(container);
  const root: Root = createRoot(container);
  root.render(<AnalysisPreview {...props} />);
  await tick(25);
  return {
    container,
    render: async (nextProps) => {
      root.render(<AnalysisPreview {...nextProps} />);
      await tick(25);
    },
    unmount: async () => {
      root.unmount();
      await tick(25);
      container.remove();
    },
  };
}

function baseProps(overrides: Partial<AnalysisPreviewProps> = {}): AnalysisPreviewProps {
  return {
    sessionId: SESSION_ID,
    screenshots: SHOTS,
    logEntries: LOGS,
    providers: PROVIDERS,
    onPreparePreview: (request) => makePreviewData(request),
    onRunAnalysis: (submission) => makeValidResponse(submission.request),
    ...overrides,
  };
}

function shotCheckbox(container: ParentNode, id: string): HTMLInputElement {
  return requireElement<HTMLInputElement>(
    container,
    `li[data-screenshot-id="${id}"] input[type="checkbox"]`,
    `Checkbox de captura ${id}`,
  );
}

function logCheckbox(container: ParentNode, id: string): HTMLInputElement {
  return requireElement<HTMLInputElement>(
    container,
    `li[data-log-entry-id="${id}"] input[type="checkbox"]`,
    `Checkbox de log ${id}`,
  );
}

function confirmCheckbox(container: ParentNode): HTMLInputElement {
  return requireElement<HTMLInputElement>(
    container,
    'input[data-role="confirm-checkbox"]',
    "Checkbox de confirmación",
  );
}

function providerSelect(container: ParentNode): HTMLSelectElement {
  return requireElement<HTMLSelectElement>(
    container,
    'select[data-role="provider-select"]',
    "Selector de proveedor",
  );
}

function actionButton(container: ParentNode, action: string): HTMLButtonElement {
  return requireElement<HTMLButtonElement>(
    container,
    `[data-action="${action}"]`,
    `Botón de acción ${action}`,
  );
}

async function setCheckbox(
  input: HTMLInputElement,
  checked: boolean,
  message: string,
): Promise<void> {
  if (input.checked !== checked) {
    input.click();
    await tick(16);
  }
  await waitFor(() => input.checked === checked, message);
}

async function setShotChecked(
  container: ParentNode,
  id: string,
  checked: boolean,
): Promise<void> {
  await setCheckbox(
    shotCheckbox(container, id),
    checked,
    `estado ${String(checked)} de la captura ${id}`,
  );
}

async function setLogChecked(
  container: ParentNode,
  id: string,
  checked: boolean,
): Promise<void> {
  await setCheckbox(
    logCheckbox(container, id),
    checked,
    `estado ${String(checked)} del log ${id}`,
  );
}

async function setConfirmChecked(
  container: ParentNode,
  checked: boolean,
): Promise<void> {
  await setCheckbox(
    confirmCheckbox(container),
    checked,
    `estado ${String(checked)} de la confirmación`,
  );
}

async function selectProvider(container: ParentNode, id: string): Promise<void> {
  const select = providerSelect(container);
  const setter = Object.getOwnPropertyDescriptor(
    HTMLSelectElement.prototype,
    "value",
  )?.set;
  if (setter) setter.call(select, id);
  else select.value = id;
  select.dispatchEvent(new Event("change", { bubbles: true }));
  await tick(20);
  await waitFor(
    () => providerSelect(container).value === id,
    `proveedor seleccionado ${id}`,
  );
}

function noticeText(container: ParentNode): string {
  return cleanText(query<HTMLElement>(container, '[data-role="notice"]')?.textContent);
}

function collectBrowserCss(): { selectors: string[]; keyframes: string[] } {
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
  return { selectors, keyframes };
}

/* 1. Contrato, validadores, errores y CSS ---------------------------------- */

async function testContractValidatorsAndScopedCss(): Promise<void> {
  assertEqual(ANALYSIS_INPUT_SCHEMA, "trace-analysis-model-input", "esquema de contexto");
  assertEqual(ANALYSIS_INPUT_SCHEMA_VERSION, "1", "versión de contexto");
  assertEqual(ANALYSIS_RESPONSE_SCHEMA, "trace-analysis-response", "esquema de respuesta");
  assertEqual(MAX_SELECTED_IMAGES, 16, "máximo de imágenes");
  assertEqual(MAX_SELECTED_LOG_ENTRIES, 32, "máximo de logs");
  assertEqual(MAX_CONTEXT_JSON_BYTES, 1024 * 1024, "máximo de contexto");
  assertEqual(MAX_RESPONSE_BYTES, 64 * 1024, "máximo de respuesta");
  assertEqual(MAX_RESPONSE_SUMMARY_CHARS, 4000, "máximo de resumen");
  assertEqual(MAX_RESPONSE_FINDINGS, 32, "máximo de hallazgos");
  assertEqual(MAX_RESPONSE_STATEMENT_CHARS, 1000, "máximo de enunciado");
  assertEqual(MAX_RESPONSE_CITATIONS, 8, "máximo de citas");
  assertEqual(MAX_RESPONSE_LIMITATIONS, 16, "máximo de limitaciones");
  assertEqual(MAX_RESPONSE_LIMITATION_CHARS, 500, "máximo de limitación");
  assertEqual(MAX_UNTRUSTED_TEXT_CHARS, 384, "máximo de texto no confiable");
  assertEqual(ANALYSIS_OMISSION_CODES.length, 6, "códigos de omisión");
  assertDeepEqual(createEmptyAnalysisRequest(), {
    selected_screenshots: [],
    selected_log_entries: [],
  }, "petición vacía por defecto");

  assert(isValidRelativePngPath("screenshots/01-inicio.png"), "ruta PNG válida");
  for (const invalid of [
    "../fuera.png",
    "/absoluta.png",
    "screenshots\\01.png",
    "C:/captura.png",
    "screenshots/CON.png",
    "screenshots/.oculta.png",
    "screenshots/01.png.exe",
  ]) {
    assert(!isValidRelativePngPath(invalid), `ruta PNG inválida rechazada: ${invalid}`);
  }
  assert(isValidUtcTimestamp("2026-12-28T10:00:01.250Z"), "timestamp UTC válido");
  for (const invalid of [
    "2026-12-28T10:00:01",
    "2026-12-28T10:00:01+00:00",
    "2026-02-29T10:00:01Z",
    "2026-12-28T24:00:01Z",
    "2026-12-28T10:00:01.1234567890Z",
  ]) {
    assert(!isValidUtcTimestamp(invalid), `timestamp inválido rechazado: ${invalid}`);
  }

  const request: AnalysisRequest = {
    selected_screenshots: [SHOT_02],
    selected_log_entries: [LOG_12, LOG_10],
  };
  const preview = makePreviewData(request);
  const validated = validateAnalysisPreview(preview, {
    sessionId: SESSION_ID,
    screenshots: SHOTS,
    logEntries: LOGS,
    request,
  });
  assertEqual(validated.context_json, preview.context_json, "vista previa válida conserva el texto exacto");
  assertEqual(
    validated.context.observations.images[0]?.screenshot_id,
    SHOT_02,
    "imagen seleccionada",
  );
  assertDeepEqual(
    validated.context.observations.logs.map((item) => item.entry_id),
    [LOG_10, LOG_12],
    "logs en orden de catálogo",
  );

  const wrongSelection = captureContractError(() =>
    validateAnalysisPreview(preview, {
      sessionId: SESSION_ID,
      screenshots: SHOTS,
      logEntries: LOGS,
      request: createEmptyAnalysisRequest(),
    }),
  );
  assert(
    wrongSelection.path === "context.observations.images",
    `selección distinta rechazada (${wrongSelection.path})`,
  );

  const pretty = clone(preview);
  pretty.context_json = JSON.stringify(pretty.context, null, 2);
  const prettyError = captureContractError(() =>
    validateAnalysisPreview(pretty, {
      sessionId: SESSION_ID,
      screenshots: SHOTS,
      logEntries: LOGS,
      request,
    }),
  );
  assertEqual(prettyError.path, "context_json", "context_json reformateado rechazado");

  const extraField = clone(preview) as unknown as {
    context: Record<string, unknown>;
    context_json: string;
    selected_images: unknown[];
  };
  extraField.context[PRIVATE_SENTINELS[0]] = "no permitido";
  extraField.context_json = JSON.stringify(extraField.context);
  const extraError = captureContractError(() =>
    validateAnalysisPreview(extraField, {
      sessionId: SESSION_ID,
      screenshots: SHOTS,
      logEntries: LOGS,
      request,
    }),
  );
  assertEqual(extraError.path, "context", "campo desconocido rechazado sin repetir nombre ni valor");
  assert(
    !extraError.message.includes("PersonaPrivada") &&
      !extraError.message.includes("token-secreto"),
    "el error no repite la propiedad desconocida",
  );

  const mismatchImages = clone(preview);
  mismatchImages.selected_images[0]!.width += 1;
  const imageError = captureContractError(() =>
    validateAnalysisPreview(mismatchImages, {
      sessionId: SESSION_ID,
      screenshots: SHOTS,
      logEntries: LOGS,
      request,
    }),
  );
  assertEqual(imageError.path, "selected_images", "selected_images incoherente rechazado");

  const truncated = clone(preview);
  const untrusted = truncated.context.untrusted_data[0]!;
  untrusted.truncated = true;
  truncated.context_json = JSON.stringify(truncated.context);
  const truncatedError = captureContractError(() =>
    validateAnalysisPreview(truncated, {
      sessionId: SESSION_ID,
      screenshots: SHOTS,
      logEntries: LOGS,
      request,
    }),
  );
  assert(
    truncatedError.path === "context.untrusted_data[0].truncated",
    "truncamiento incoherente rechazado",
  );

  const wrongSession = clone(preview);
  wrongSession.context.facts.session_id = "TRACE-OTRA-99";
  wrongSession.context_json = JSON.stringify(wrongSession.context);
  const sessionError = captureContractError(() =>
    validateAnalysisPreview(wrongSession, {
      sessionId: SESSION_ID,
      screenshots: SHOTS,
      logEntries: LOGS,
      request,
    }),
  );
  assertEqual(sessionError.path, "context.facts.session_id", "sesión ajena rechazada");

  const logsScreenshotAsMarkdown = [
    { ...SHOTS[0]!, package_path: "../PersonaPrivada/secreto.png" },
  ];
  const pathError = captureContractError(() => validateScreenshotCandidates(logsScreenshotAsMarkdown));
  assertEqual(pathError.path, "screenshots[0].package_path", "ruta insegura en catálogo");
  assert(!pathError.message.includes("PersonaPrivada"), "el error de ruta no repite el valor");
  const duplicateShots = captureContractError(() =>
    validateScreenshotCandidates([SHOTS[0], SHOTS[0]]),
  );
  assertEqual(duplicateShots.path, "screenshots[1].screenshot_id", "captura duplicada");
  const badLogs = captureContractError(() =>
    validateLogEntryCandidates([{ ...LOGS[0]!, message: "no debe existir" }]),
  );
  assertEqual(badLogs.path, "logEntries[0]", "log con campo desconocido");
  assert(!badLogs.message.includes("message"), "el error no repite la propiedad desconocida");
  const duplicateProvider = captureContractError(() =>
    validateProviders([PROVIDERS[0], PROVIDERS[0]]),
  );
  assertEqual(duplicateProvider.path, "providers[1].id", "proveedor duplicado");

  const requestErrors: Array<[unknown, string]> = [
    [
      { selected_screenshots: [SHOT_01, SHOT_01], selected_log_entries: [] },
      "request.selected_screenshots[1]",
    ],
    [
      { selected_screenshots: ["no-existe"], selected_log_entries: [] },
      "request.selected_screenshots[0]",
    ],
    [
      { selected_screenshots: [], selected_log_entries: ["../ruta"] },
      "request.selected_log_entries[0]",
    ],
  ];
  for (const [invalidRequest, expectedPath] of requestErrors) {
    const error = captureContractError(() =>
      validateAnalysisRequest(invalidRequest, SHOTS, LOGS),
    );
    assertEqual(error.path, expectedPath, "petición inválida rechazada");
  }

  const validResponse = makeValidResponse(request);
  const checkedResponse = validateAnalysisResponse(validResponse, preview.context.evidence_index);
  assertEqual(checkedResponse.findings.length, 3, "respuesta válida");
  const checkedFromJson = validateAnalysisResponse(
    JSON.stringify(validResponse),
    preview.context.evidence_index,
  );
  assertEqual(checkedFromJson.summary, validResponse.summary, "respuesta JSON válida");

  const unknownCitation = clone(validResponse);
  unknownCitation.findings[0]!.evidence_ids[0] = "event:step-999999-secreto";
  const citationError = captureContractError(() =>
    validateAnalysisResponse(unknownCitation, preview.context.evidence_index),
  );
  assertEqual(citationError.path, "respuesta.findings[0].evidence_ids[0]", "cita inventada");
  assert(!citationError.message.includes("step-999999"), "el error no repite el ID inventado");

  const duplicateCitation = clone(validResponse);
  duplicateCitation.findings[0]!.evidence_ids.push("event:step-000003");
  const duplicateError = captureContractError(() =>
    validateAnalysisResponse(duplicateCitation, preview.context.evidence_index),
  );
  assertEqual(
    duplicateError.reason,
    "cita duplicada dentro del hallazgo",
    "cita duplicada rechazada",
  );

  const annotationOnly = clone(validResponse);
  annotationOnly.findings[0] = {
    statement: "Observación basada solo en anotación.",
    kind: "observation",
    evidence_ids: ["annotation:expected"],
  };
  const annotationError = captureContractError(() =>
    validateAnalysisResponse(annotationOnly, preview.context.evidence_index),
  );
  assertEqual(
    annotationError.path,
    "respuesta.findings[0].evidence_ids",
    "observación solo con anotaciones rechazada",
  );

  const extraResponse = { ...clone(validResponse), extra: true };
  const responseExtraError = captureContractError(() =>
    validateAnalysisResponse(extraResponse, preview.context.evidence_index),
  );
  assertEqual(responseExtraError.path, "respuesta", "campo extra en respuesta");
  assert(!responseExtraError.message.includes("extra"), "el error no repite la propiedad extra");

  const emptyFindings = { summary: "x", findings: [], limitations: [] };
  assertEqual(
    captureContractError(() =>
      validateAnalysisResponse(emptyFindings, preview.context.evidence_index),
    ).path,
    "respuesta.findings",
    "hallazgos vacíos rechazados",
  );
  const tooManyCitations = clone(validResponse);
  tooManyCitations.findings[0]!.evidence_ids = Array.from(
    { length: MAX_RESPONSE_CITATIONS + 1 },
    () => "event:step-000003",
  );
  assertEqual(
    captureContractError(() =>
      validateAnalysisResponse(tooManyCitations, preview.context.evidence_index),
    ).path,
    "respuesta.findings[0].evidence_ids",
    "demasiadas citas rechazadas",
  );
  const tooManyFindings = clone(validResponse);
  tooManyFindings.findings = Array.from({ length: MAX_RESPONSE_FINDINGS + 1 }, () => ({
    statement: "Hallazgo",
    kind: "hypothesis" as const,
    evidence_ids: ["event:step-000003"],
  }));
  assertEqual(
    captureContractError(() =>
      validateAnalysisResponse(tooManyFindings, preview.context.evidence_index),
    ).path,
    "respuesta.findings",
    "demasiados hallazgos rechazados",
  );
  const tooManyLimitations = clone(validResponse);
  tooManyLimitations.limitations = Array.from(
    { length: MAX_RESPONSE_LIMITATIONS + 1 },
    () => "Limitación",
  );
  assertEqual(
    captureContractError(() =>
      validateAnalysisResponse(tooManyLimitations, preview.context.evidence_index),
    ).path,
    "respuesta.limitations",
    "demasiadas limitaciones rechazadas",
  );
  const badJsonError = captureContractError(() =>
    validateAnalysisResponse("{no es json", preview.context.evidence_index),
  );
  assertEqual(badJsonError.path, "respuesta", "JSON de respuesta inválido");
  const badKind = clone(validResponse);
  (badKind.findings[0] as { kind: string }).kind = "verdad_absoluta";
  assertEqual(
    captureContractError(() =>
      validateAnalysisResponse(badKind, preview.context.evidence_index),
    ).path,
    "respuesta.findings[0].kind",
    "tipo de hallazgo inválido",
  );
  const emptySummary = clone(validResponse);
  emptySummary.summary = "   ";
  assertEqual(
    captureContractError(() =>
      validateAnalysisResponse(emptySummary, preview.context.evidence_index),
    ).path,
    "respuesta.summary",
    "resumen vacío rechazado",
  );

  for (const code of ANALYSIS_ERROR_CODES) {
    assert(
      typeof ANALYSIS_ERROR_MESSAGES[code] === "string" &&
        ANALYSIS_ERROR_MESSAGES[code].length > 10,
      `mensaje estático para ${code}`,
    );
  }
  assertEqual(
    extractAnalysisErrorCode(new AnalysisHostError("unknown_evidence_id")),
    "unknown_evidence_id",
    "código de error tipado",
  );
  assertEqual(
    extractAnalysisErrorCode({ code: "invalid_selected_log" }),
    "invalid_selected_log",
    "código de error serializado",
  );
  assertEqual(
    extractAnalysisErrorCode(new Error(PRIVATE_SENTINELS[0])),
    null,
    "error genérico sin código",
  );
  assertEqual(
    describeAnalysisError(
      { code: "context_limit_exceeded", message: PRIVATE_SENTINELS[0] },
      "respaldo",
    ),
    ANALYSIS_ERROR_MESSAGES.context_limit_exceeded,
    "copy estático sin mensaje crudo",
  );
  assertEqual(
    describeAnalysisError(new Error(PRIVATE_SENTINELS[0]), "Respaldo estático"),
    "Respaldo estático",
    "respaldo sin mensaje crudo",
  );
  const customContractError = new AnalysisContractError("campo", "motivo");
  assertEqual(
    describeAnalysisContractError(customContractError),
    "campo: motivo",
    "descripción de error de contrato",
  );

  const css = collectBrowserCss();
  assert(css.selectors.length >= 40, `CSS acotado cargado (${css.selectors.length} selectores)`);
  for (const selector of css.selectors) {
    assert(
      selector.startsWith(".trace-analysis"),
      `Selector CSS fuera de ámbito: ${selector}`,
    );
  }
  assert(css.keyframes.length === 1, "Animación local declarada");
  for (const name of css.keyframes) {
    assert(name.startsWith("trace-analysis-"), `Keyframes sin prefijo local: ${name}`);
  }
}

/* 2. Estado inicial, proveedor y advertencia ------------------------------- */

async function testInitialStateAndProviderWarning(): Promise<void> {
  let prepareCalls = 0;
  let runCalls = 0;
  const mounted = await mountAnalysis(
    baseProps({
      onPreparePreview: (request) => {
        prepareCalls += 1;
        return makePreviewData(request);
      },
      onRunAnalysis: (submission) => {
        runCalls += 1;
        return makeValidResponse(submission.request);
      },
    }),
  );
  try {
    const { container } = mounted;
    const root = requireElement<HTMLElement>(container, ".trace-analysis");
    assertEqual(
      queryText(container, "h2"),
      "Vista previa del análisis",
      "título por defecto",
    );
    assert(root.textContent?.includes("no conecta modelos") || root.textContent?.includes("ni envía nada"), "copy de alcance");

    const shotBoxes = queryAll<HTMLInputElement>(container, 'input[data-role="screenshot-checkbox"]');
    const logBoxes = queryAll<HTMLInputElement>(container, 'input[data-role="log-checkbox"]');
    assertEqual(shotBoxes.length, SHOTS.length, "checkboxes de capturas");
    assertEqual(logBoxes.length, LOGS.length, "checkboxes de logs");
    assert(shotBoxes.every((box) => !box.checked && !box.disabled), "imágenes vacías por defecto");
    assert(logBoxes.every((box) => !box.checked && !box.disabled), "logs vacíos por defecto");
    assertEqual(
      cleanText(query<HTMLElement>(container, '[data-role="images-count"]')?.textContent),
      "0 / 16 seleccionadas",
      "contador de imágenes",
    );
    assertEqual(
      cleanText(query<HTMLElement>(container, '[data-role="logs-count"]')?.textContent),
      "0 / 32 seleccionadas",
      "contador de logs",
    );

    const select = providerSelect(container);
    assertEqual(select.value, "", "proveedor sin selección implícita");
    const options = queryAll<HTMLOptionElement>(select, "option");
    assertEqual(options.length, PROVIDERS.length + 1, "opciones de proveedor");
    assertEqual(options[0]?.textContent, "Selecciona un proveedor…", "placeholder de proveedor");
    const status = requireElement<HTMLElement>(container, '[data-role="provider-status"]');
    assertIncludesText(status, "Sin proveedor seleccionado");
    assertIncludesText(status, "Elige un proveedor");

    const warning = requireElement<HTMLElement>(container, '[data-role="external-warning"]');
    assertEqual(warning.getAttribute("role"), "note", "advertencia con rol note");
    const warningText = scopeText(warning);
    assert(warningText.includes("Posible procesamiento externo"), "título de advertencia externa");
    assert(warningText.includes("pueden salir de este equipo"), "advertencia de salida de datos");
    assert(warningText.includes("no ejecuta ningún modelo"), "advertencia de no ejecución");

    assertEqual(
      scopeText(actionButton(container, "prepare-preview")),
      "Preparar vista previa",
      "acción de preparación",
    );
    assert(!actionButton(container, "prepare-preview").disabled, "preparar habilitado al inicio");
    assert(actionButton(container, "clear-selection").disabled, "quitar selección deshabilitado");
    const confirm = confirmCheckbox(container);
    assert(!confirm.checked && confirm.disabled, "confirmación deshabilitada sin vista previa");
    assert(actionButton(container, "run-analysis").disabled, "solicitar análisis deshabilitado");
    assertEqual(query(container, '[data-role="preview"]'), null, "sin vista previa inicial");
    assertEqual(query(container, '[data-role="exact-share-text"]'), null, "sin texto exacto inicial");
    assertEqual(query(container, ".trace-analysis__results"), null, "sin resultados iniciales");
    assertEqual(
      cleanText(query<HTMLElement>(container, '[data-role="confirmation-state"]')?.textContent),
      "Sin confirmación",
      "estado de confirmación inicial",
    );
    assertEqual(prepareCalls, 0, "no se prepara automáticamente");
    assertEqual(runCalls, 0, "no se ejecuta automáticamente");

    await selectProvider(container, PROVIDER_EXTERNAL);
    assertIncludesText(
      requireElement<HTMLElement>(container, '[data-role="provider-status"]'),
      "Procesamiento externo declarado",
    );
    await selectProvider(container, PROVIDER_LOCAL);
    assertIncludesText(
      requireElement<HTMLElement>(container, '[data-role="provider-status"]'),
      "Procesamiento local declarado",
    );
    await selectProvider(container, PROVIDER_UNKNOWN);
    assertIncludesText(
      requireElement<HTMLElement>(container, '[data-role="provider-status"]'),
      "Destino de procesamiento no declarado",
    );
    assertEqual(prepareCalls, 0, "elegir proveedor no prepara vista previa");
    assertEqual(runCalls, 0, "elegir proveedor no ejecuta análisis");

    await mounted.render(
      baseProps({
        heading: "Revisión previa de análisis",
        className: "clase-adicional",
        onPreparePreview: () => {
          prepareCalls += 1;
          return makePreviewData(createEmptyRequest());
        },
        onRunAnalysis: () => {
          runCalls += 1;
          return makeValidResponse(createEmptyRequest());
        },
      }),
    );
    assertEqual(
      queryText(container, "h2"),
      "Revisión previa de análisis",
      "título personalizado",
    );
    assert(
      requireElement<HTMLElement>(container, ".trace-analysis").classList.contains("clase-adicional"),
      "className adicional en la raíz",
    );
  } finally {
    await mounted.unmount();
  }
}

function createEmptyRequest(): AnalysisRequest {
  return { selected_screenshots: [], selected_log_entries: [] };
}

function assertIncludesText(scope: ParentNode, expected: string): void {
  const text = scopeText(scope);
  assert(
    text.includes(expected),
    `Se esperaba encontrar "${expected}" en: ${text.slice(0, 320)}`,
  );
}

/* 3. Flujo principal, texto exacto, omisiones, resultados y citas ---------- */

async function testExplicitSelectionPreviewConfirmationAndResults(): Promise<void> {
  const prepareCalls: Array<{ request: AnalysisRequest; signal: AbortSignal }> = [];
  const runCalls: Array<{ submission: AnalysisSubmission; signal: AbortSignal }> = [];
  const navCalls: AnalysisEvidenceNavigation[] = [];
  let returnedPreview: AnalysisPreviewData | null = null;

  const mounted = await mountAnalysis(
    baseProps({
      onPreparePreview: (request, options) => {
        prepareCalls.push({ request: clone(request), signal: options.signal });
        returnedPreview = makePreviewData(request);
        return returnedPreview;
      },
      onRunAnalysis: (submission, options) => {
        runCalls.push({ submission: clone(submission), signal: options.signal });
        return makeValidResponse(submission.request);
      },
      onNavigateEvidence: (navigation) => {
        navCalls.push(navigation);
      },
    }),
  );
  try {
    const { container } = mounted;
    await selectProvider(container, PROVIDER_EXTERNAL);
    await setShotChecked(container, SHOT_02, true);
    await setShotChecked(container, SHOT_01, true);
    await setLogChecked(container, LOG_12, true);
    await setLogChecked(container, LOG_10, true);
    assertEqual(prepareCalls.length, 0, "la selección no prepara automáticamente");

    actionButton(container, "prepare-preview").click();
    const previewNode = await waitFor(
      () => query<HTMLElement>(container, '[data-role="preview"]'),
      "vista previa tras preparar",
    );
    assert(previewNode, "vista previa visible");
    assertEqual(prepareCalls.length, 1, "una llamada de preparación");
    const firstPrepare = prepareCalls[0]!;
    assert(firstPrepare.signal instanceof AbortSignal, "signal de preparación tipado");
    assert(!firstPrepare.signal.aborted, "signal de preparación vigente no abortado");
    const expectedRequest: AnalysisRequest = {
      selected_screenshots: [SHOT_01, SHOT_02],
      selected_log_entries: [LOG_10, LOG_12],
    };
    assertDeepEqual(firstPrepare.request, expectedRequest, "petición en orden de catálogo");
    assertEqual(runCalls.length, 0, "preparar no ejecuta análisis");

    const exactText = requireElement<HTMLElement>(
      container,
      '[data-role="exact-share-text"]',
    );
    const returned = returnedPreview as AnalysisPreviewData | null;
    assert(returned !== null, "vista previa devuelta");
    const expectedPreview = makePreviewData(expectedRequest);
    assertEqual(expectedPreview.context_json, returned.context_json, "fixture determinista");
    assertEqual(exactText.textContent, expectedPreview.context_json, "texto exacto sin alteraciones");
    assertEqual(
      exactText.tagName,
      "PRE",
      "texto exacto en bloque pre",
    );
    assert(exactText.textContent?.startsWith('{"schema":"trace-analysis-model-input"'), "JSON compacto");
    assertIncludesText(
      requireElement<HTMLElement>(container, ".trace-analysis__exact-help"),
      "context_json",
    );

    const attachments = queryAll<HTMLElement>(container, "[data-attachment-id]");
    assertDeepEqual(
      attachments.map((item) => item.getAttribute("data-attachment-id")),
      [SHOT_01, SHOT_02],
      "imágenes adjuntas en el orden de la vista previa",
    );
    assertIncludesText(attachments[0]!, "screenshots/01-inicio.png");
    assertIncludesText(attachments[1]!, SHOTS[1]!.sha256);

    const omissionNodes = queryAll<HTMLElement>(container, "[data-omission-code]");
    assertDeepEqual(
      omissionNodes.map((item) => item.getAttribute("data-omission-code")),
      [
        "images_not_selected_for_model",
        "logs_not_selected_for_model",
        "timeline_events_omitted",
        "log_correlations_omitted",
        "untrusted_text_truncated",
      ],
      "omisiones declaradas visibles",
    );
    assertIncludesText(
      requireElement<HTMLElement>(container, '[data-omission-code="images_not_selected_for_model"]'),
      "Imágenes no seleccionadas",
    );
    assertIncludesText(
      requireElement<HTMLElement>(container, '[data-omission-code="images_not_selected_for_model"]'),
      "Capturas exportadas no seleccionadas",
    );
    assertIncludesText(
      requireElement<HTMLElement>(container, '[data-omission-code="log_correlations_omitted"]'),
      "2",
    );
    assertIncludesText(
      requireElement<HTMLElement>(container, ".trace-analysis__untrusted-banner"),
      "8 textos libres",
    );
    assertIncludesText(
      requireElement<HTMLElement>(container, ".trace-analysis__untrusted-banner"),
      "untrusted_data",
    );

    const confirm = confirmCheckbox(container);
    assert(!confirm.disabled, "confirmación habilitada tras vista previa");
    assert(!confirm.checked, "confirmación no se marca sola");
    assert(actionButton(container, "run-analysis").disabled, "solicitar deshabilitado sin confirmar");
    assertIncludesText(
      requireElement<HTMLElement>(container, '[data-role="notice"]'),
      "Vista previa lista",
    );
    assertEqual(
      scopeText(actionButton(container, "prepare-preview")),
      "Regenerar vista previa",
      "acción de regenerar",
    );

    await setConfirmChecked(container, true);
    assertEqual(
      cleanText(query<HTMLElement>(container, '[data-role="confirmation-state"]')?.textContent),
      "Confirmación vigente",
      "confirmación vigente",
    );
    assert(!actionButton(container, "run-analysis").disabled, "solicitar habilitado al confirmar");
    assertEqual(runCalls.length, 0, "confirmar no ejecuta análisis");

    actionButton(container, "run-analysis").click();
    const resultNode = await waitFor(
      () => query<HTMLElement>(container, ".trace-analysis__results"),
      "resultados visibles",
    );
    assertEqual(runCalls.length, 1, "una llamada de análisis");
    const firstRun = runCalls[0]!;
    assert(firstRun.signal instanceof AbortSignal, "signal de análisis tipado");
    assert(!firstRun.signal.aborted, "signal de análisis vigente");
    assertDeepEqual(
      firstRun.submission,
      {
        sessionId: SESSION_ID,
        providerId: PROVIDER_EXTERNAL,
        request: expectedRequest,
        contextJson: expectedPreview.context_json,
      },
      "submission exacta confirmada",
    );
    assertIncludesText(resultNode, "Proveedor externo sintético");
    assertIncludesText(resultNode, makeValidResponse(expectedRequest).summary);
    assertIncludesText(resultNode, "Observación");
    assertIncludesText(resultNode, "Informe del tester");
    assertIncludesText(resultNode, "Hipótesis");
    assertIncludesText(resultNode, "Citas validadas");
    assertIncludesText(
      requireElement<HTMLElement>(container, '[data-role="notice"]'),
      "Análisis completado",
    );

    const citationButtons = queryAll<HTMLButtonElement>(container, ".trace-analysis__citation");
    assertEqual(citationButtons.length, 6, "citas renderizadas como botones navegables");
    const knownEvidenceIds = new Set(
      expectedPreview.context.evidence_index.map((entry) => entry.evidence_id),
    );
    for (const button of citationButtons) {
      const evidenceId = button.getAttribute("data-evidence-id");
      assert(evidenceId && knownEvidenceIds.has(evidenceId), `cita validada ${evidenceId ?? ""}`);
      assertEqual(button.getAttribute("aria-pressed"), "false", "cita no activa al inicio");
    }
    assertEqual(
      query(container, ".trace-analysis__evidence-placeholder") !== null,
      true,
      "panel de evidencia vacío antes de navegar",
    );

    const imageCitation = requireElement<HTMLButtonElement>(
      container,
      `li[data-finding-index="0"] .trace-analysis__citation[data-evidence-id="image:${SHOT_02}"]`,
    );
    imageCitation.click();
    const imageDetail = await waitFor(
      () => query<HTMLElement>(container, `[data-evidence-detail="image:${SHOT_02}"]`),
      "detalle de imagen citada",
    );
    assertIncludesText(imageDetail, "Ruta relativa del paquete");
    assertIncludesText(imageDetail, "screenshots/02-despues.png");
    assertIncludesText(imageDetail, "1.280 × 720 px");
    assertIncludesText(imageDetail, SHOTS[1]!.sha256);
    assertIncludesText(imageDetail, "Cita del hallazgo");
    assertEqual(document.activeElement, imageDetail, "foco en la evidencia navegada");
    assertEqual(imageCitation.getAttribute("aria-pressed"), "true", "cita de imagen activa");
    assertDeepEqual(
      navCalls[0],
      {
        evidence_id: `image:${SHOT_02}`,
        kind: "image",
        source_ref: SHOT_02,
        trust: "structured_observation",
        findingIndex: 0,
        citationIndex: 1,
      },
      "notificación de navegación de imagen",
    );

    const logCitation = requireElement<HTMLButtonElement>(
      container,
      `li[data-finding-index="2"] .trace-analysis__citation[data-evidence-id="log:${LOG_10}"]`,
    );
    logCitation.click();
    const logDetail = await waitFor(
      () => query<HTMLElement>(container, `[data-evidence-detail="log:${LOG_10}"]`),
      "detalle de log citado",
    );
    assertIncludesText(logDetail, "Entrada de log seleccionada");
    assertIncludesText(logDetail, "2026-12-28T10:00:01.250Z");
    assertIncludesText(logDetail, "source-01");
    assertIncludesText(logDetail, "WARN");
    assertIncludesText(logDetail, "Datos no confiables asociados");
    assertIncludesText(logDetail, "untrusted_data");
    assertIncludesText(logDetail, "correlated_evidence[0].label");
    assertIncludesText(logDetail, "Advertencia sintética: clic cerca del botón Guardar");
    assertIncludesText(logDetail, "Inicio correlacionado sintético");
    assertIncludesText(logDetail, "no implican causalidad");
    assertEqual(
      queryAll(logDetail, ".trace-analysis__correlations li").length,
      8,
      "correlaciones visibles en el detalle",
    );
    assertEqual(imageCitation.getAttribute("aria-pressed"), "false", "cita anterior desactivada");
    assertEqual(logCitation.getAttribute("aria-pressed"), "true", "cita de log activa");
    assertDeepEqual(
      navCalls[1],
      {
        evidence_id: `log:${LOG_10}`,
        kind: "log_entry",
        source_ref: LOG_10,
        trust: "structured_observation",
        findingIndex: 2,
        citationIndex: 2,
      },
      "notificación de navegación de log",
    );

    const annotationCitation = requireElement<HTMLButtonElement>(
      container,
      'li[data-finding-index="1"] .trace-analysis__citation[data-evidence-id="annotation:expected"]',
    );
    annotationCitation.click();
    const annotationDetail = await waitFor(
      () => query<HTMLElement>(container, '[data-evidence-detail="annotation:expected"]'),
      "detalle de anotación citada",
    );
    assertIncludesText(annotationDetail, "El botón Guardar debía conservar los cambios del formulario.");
    assertIncludesText(annotationDetail, "Dato no confiable");
    assert(!annotationDetail.textContent?.includes("Evento estructurado"), "anotación sin evento estructurado");
    assertDeepEqual(
      navCalls[2],
      {
        evidence_id: "annotation:expected",
        kind: "tester_annotation",
        source_ref: "expected",
        trust: "untrusted_data",
        findingIndex: 1,
        citationIndex: 0,
      },
      "notificación de navegación de anotación",
    );

    const eventCitation = requireElement<HTMLButtonElement>(
      container,
      'li[data-finding-index="0"] .trace-analysis__citation[data-evidence-id="event:step-000003"]',
    );
    eventCitation.click();
    const eventDetail = await waitFor(
      () => query<HTMLElement>(container, '[data-evidence-detail="event:step-000003"]'),
      "detalle de evento citado",
    );
    assertIncludesText(eventDetail, "Evento estructurado");
    assertIncludesText(eventDetail, "step-000003");
    assertIncludesText(eventDetail, "Izquierdo");
    assertIncludesText(eventDetail, "(320, 240) de 1.280 × 720 px");
    assertIncludesText(eventDetail, "Captura vinculada");
    assertIncludesText(eventDetail, "linked");
    assertIncludesText(eventDetail, SHOT_02);
    assertIncludesText(eventDetail, "750 ms");
    assertIncludesText(eventDetail, "El tester marcó el bug: no se guardó el formulario.");
    assertEqual(eventCitation.getAttribute("aria-pressed"), "true", "cita de evento activa");
    assertDeepEqual(
      navCalls[3],
      {
        evidence_id: "event:step-000003",
        kind: "timeline_event",
        source_ref: "step-000003",
        trust: "structured_observation",
        findingIndex: 0,
        citationIndex: 0,
      },
      "notificación de navegación de evento",
    );
    assertEqual(navCalls.length, 4, "una notificación por navegación");
  } finally {
    await mounted.unmount();
  }
}

/* 4. Invalidación de confirmación por cambios ------------------------------- */

async function testConfirmationInvalidationAndCatalogRemount(): Promise<void> {
  let prepareCalls = 0;
  let runCalls = 0;
  const props = baseProps({
    onPreparePreview: (request) => {
      prepareCalls += 1;
      return makePreviewData(request);
    },
    onRunAnalysis: (submission) => {
      runCalls += 1;
      return makeValidResponse(submission.request);
    },
  });
  const mounted = await mountAnalysis(props);
  try {
    const { container } = mounted;
    const prepareAndConfirm = async (): Promise<void> => {
      actionButton(container, "prepare-preview").click();
      await waitFor(
        () => query<HTMLElement>(container, '[data-role="preview"]'),
        "vista previa para confirmar",
      );
      await setConfirmChecked(container, true);
      assert(confirmCheckbox(container).checked, "confirmación marcada");
    };
    const prepareConfirmAndRun = async (): Promise<void> => {
      await prepareAndConfirm();
      actionButton(container, "run-analysis").click();
      await waitFor(
        () => query<HTMLElement>(container, ".trace-analysis__results"),
        "resultados antes de invalidar",
      );
    };

    await selectProvider(container, PROVIDER_EXTERNAL);
    await setShotChecked(container, SHOT_02, true);
    await setLogChecked(container, LOG_10, true);
    await prepareConfirmAndRun();

    await setLogChecked(container, LOG_10, false);
    assertEqual(query(container, '[data-role="preview"]'), null, "cambio de log descarta vista previa");
    assertEqual(query(container, '[data-role="exact-share-text"]'), null, "cambio de log descarta texto exacto");
    assertEqual(query(container, ".trace-analysis__results"), null, "cambio de log descarta resultados");
    const confirm = confirmCheckbox(container);
    assert(!confirm.checked && confirm.disabled, "cambio de log invalida confirmación");
    assert(actionButton(container, "run-analysis").disabled, "cambio de log bloquea solicitud");
    const logNotice = noticeText(container);
    assert(logNotice.includes("La selección de logs cambió"), "aviso de cambio de logs");
    assert(logNotice.includes("confirmación") && logNotice.includes("resultados"), "aviso de invalidación");

    await setLogChecked(container, LOG_10, true);
    assertEqual(query(container, '[data-role="preview"]'), null, "volver a marcar no restaura vista previa");
    assert(!confirmCheckbox(container).checked, "volver a marcar no restaura confirmación");
    await prepareAndConfirm();
    const callsBeforeProviderChange = prepareCalls;

    await selectProvider(container, PROVIDER_LOCAL);
    assertEqual(query(container, '[data-role="preview"]'), null, "cambio de proveedor descarta vista previa");
    assertEqual(query(container, ".trace-analysis__results"), null, "cambio de proveedor descarta resultados");
    assert(
      !confirmCheckbox(container).checked && confirmCheckbox(container).disabled,
      "cambio de proveedor invalida confirmación",
    );
    const providerNotice = noticeText(container);
    assert(providerNotice.includes("El proveedor cambió"), "aviso de cambio de proveedor");
    assert(providerNotice.includes("Vuelve a preparar"), "aviso pide nueva vista previa");
    assertEqual(prepareCalls, callsBeforeProviderChange, "cambio de proveedor no prepara automáticamente");

    await prepareAndConfirm();
    actionButton(container, "clear-selection").click();
    await tick(25);
    assertEqual(shotCheckbox(container, SHOT_02).checked, false, "quitar selección limpia imagen");
    assertEqual(logCheckbox(container, LOG_10).checked, false, "quitar selección limpia log");
    assertEqual(query(container, '[data-role="preview"]'), null, "quitar selección descarta vista previa");
    assert(!confirmCheckbox(container).checked, "quitar selección invalida confirmación");
    assert(noticeText(container).includes("Se quitó la selección"), "aviso de quitar selección");

    await selectProvider(container, PROVIDER_EXTERNAL);
    await setShotChecked(container, SHOT_02, true);
    await setLogChecked(container, LOG_10, true);
    await prepareConfirmAndRun();
    const callsBeforeCatalogChange = prepareCalls;
    const runsBeforeCatalogChange = runCalls;
    await mounted.render({
      ...props,
      screenshots: SHOTS.map((item) =>
        item.screenshot_id === SHOT_02 ? { ...item, width: 1920 } : item,
      ),
    });
    assertEqual(shotCheckbox(container, SHOT_02).checked, false, "catálogo nuevo reinicia selección");
    assertEqual(providerSelect(container).value, "", "catálogo nuevo reinicia proveedor");
    assertEqual(query(container, '[data-role="preview"]'), null, "catálogo nuevo descarta vista previa");
    assertEqual(query(container, ".trace-analysis__results"), null, "catálogo nuevo descarta resultados");
    assertEqual(confirmCheckbox(container).checked, false, "catálogo nuevo invalida confirmación");
    assert(confirmCheckbox(container).disabled, "confirmación deshabilitada tras remontar");
    assertEqual(prepareCalls, callsBeforeCatalogChange, "remontar no prepara automáticamente");
    assertEqual(runCalls, runsBeforeCatalogChange, "remontar no ejecuta automáticamente");

    await mounted.render({ ...props, sessionId: "TRACE-ANALISIS-03" });
    assertEqual(shotCheckbox(container, SHOT_02).checked, false, "sesión nueva sin selección");
    assertEqual(query(container, ".trace-analysis__results"), null, "sesión nueva sin resultados");
  } finally {
    await mounted.unmount();
  }
}

/* 5. Cancelación de trabajo y respuestas tardías ---------------------------- */

async function testCancellationAndStaleResponses(): Promise<void> {
  const prepareRequests: AnalysisRequest[] = [];
  const prepareSignals: AbortSignal[] = [];
  const pendingPreparations: Array<Deferred<AnalysisPreviewData>> = [];
  let prepareImmediate = false;
  const runSubmissions: AnalysisSubmission[] = [];
  const runSignals: AbortSignal[] = [];
  const pendingRuns: Array<Deferred<ModelResponse>> = [];
  let runImmediate = false;

  const mounted = await mountAnalysis(
    baseProps({
      onPreparePreview: (request, options) => {
        prepareRequests.push(clone(request));
        prepareSignals.push(options.signal);
        if (prepareImmediate) return makePreviewData(request);
        const pending = deferred<AnalysisPreviewData>();
        pendingPreparations.push(pending);
        return pending.promise;
      },
      onRunAnalysis: (submission, options) => {
        runSubmissions.push(clone(submission));
        runSignals.push(options.signal);
        if (runImmediate) return makeValidResponse(submission.request);
        const pending = deferred<ModelResponse>();
        pendingRuns.push(pending);
        return pending.promise;
      },
    }),
  );
  try {
    const { container } = mounted;
    await selectProvider(container, PROVIDER_EXTERNAL);
    await setShotChecked(container, SHOT_01, true);
    await setLogChecked(container, LOG_10, true);

    actionButton(container, "prepare-preview").click();
    await waitFor(
      () => query<HTMLElement>(container, '[data-role="preparing-status"]'),
      "estado preparando",
    );
    assertEqual(pendingPreparations.length, 1, "preparación pendiente");
    assert(actionButton(container, "prepare-preview").disabled, "preparar bloqueado mientras trabaja");
    assertEqual(query(container, '[data-action="cancel-prepare"]') !== null, true, "cancelar preparación visible");

    actionButton(container, "cancel-prepare").click();
    await waitFor(
      () => query(container, '[data-action="cancel-prepare"]') === null,
      "cancelar preparación cierra estado ocupado",
    );
    assert(prepareSignals[0]!.aborted, "signal de preparación abortado al cancelar");
    assertEqual(query(container, '[data-role="preview"]'), null, "cancelar no deja vista previa");
    assert(noticeText(container).includes("Preparación cancelada"), "aviso de preparación cancelada");

    pendingPreparations[0]!.resolve(makePreviewData(prepareRequests[0]!));
    await tick(35);
    assertEqual(query(container, '[data-role="preview"]'), null, "respuesta tardía cancelada se ignora");
    assert(noticeText(container).includes("Preparación cancelada"), "aviso cancelado se conserva");

    actionButton(container, "prepare-preview").click();
    await waitFor(() => pendingPreparations.length === 2, "segunda preparación pendiente");
    pendingPreparations[1]!.resolve(makePreviewData(prepareRequests[1]!));
    const preview = await waitFor(
      () => query<HTMLElement>(container, '[data-role="preview"]'),
      "vista previa de la segunda preparación",
    );
    assert(preview, "vista previa tras reintento");
    assert(!prepareSignals[1]!.aborted, "signal de reintento no abortado");
    assert(!confirmCheckbox(container).checked && !confirmCheckbox(container).disabled, "confirmación limpia y disponible");
    assertEqual(
      requireElement<HTMLElement>(container, '[data-role="exact-share-text"]').textContent,
      makePreviewData(prepareRequests[1]!).context_json,
      "texto exacto del reintento",
    );

    actionButton(container, "prepare-preview").click();
    await waitFor(() => pendingPreparations.length === 3, "tercera preparación pendiente");
    await setShotChecked(container, SHOT_01, false);
    assert(prepareSignals[2]!.aborted, "cambiar datos aborta preparación en curso");
    assertEqual(query(container, '[data-role="preparing-status"]'), null, "sin estado preparando tras cambiar datos");
    assertEqual(query(container, '[data-role="preview"]'), null, "sin vista previa tras cambiar datos");
    assert(noticeText(container).includes("La selección de imágenes cambió"), "aviso de selección cambiada");
    pendingPreparations[2]!.resolve(makePreviewData(prepareRequests[2]!));
    await tick(35);
    assertEqual(query(container, '[data-role="preview"]'), null, "respuesta obsoleta no pisa selección nueva");

    await setShotChecked(container, SHOT_01, true);
    prepareImmediate = true;
    actionButton(container, "prepare-preview").click();
    await waitFor(
      () => query<HTMLElement>(container, '[data-role="preview"]'),
      "vista previa inmediata para análisis",
    );
    assertEqual(prepareImmediate, true, "preparación inmediata activa");
    await setConfirmChecked(container, true);

    actionButton(container, "run-analysis").click();
    await waitFor(
      () => query<HTMLElement>(container, '[data-role="analyzing-status"]'),
      "estado analizando",
    );
    assertEqual(pendingRuns.length, 1, "análisis pendiente");
    assert(actionButton(container, "run-analysis").disabled, "solicitar bloqueado mientras analiza");
    assertEqual(query(container, '[data-action="cancel-analysis"]') !== null, true, "cancelar análisis visible");
    const firstRun = runSubmissions[0]!;
    assertDeepEqual(
      firstRun.request,
      { selected_screenshots: [SHOT_01], selected_log_entries: [LOG_10] },
      "petición de análisis vigente",
    );
    assertEqual(firstRun.providerId, PROVIDER_EXTERNAL, "proveedor de análisis vigente");
    assert(!runSignals[0]!.aborted, "signal de análisis vigente");

    actionButton(container, "cancel-analysis").click();
    await waitFor(
      () => query(container, '[data-action="cancel-analysis"]') === null,
      "cancelar análisis cierra estado ocupado",
    );
    assert(runSignals[0]!.aborted, "signal de análisis abortado al cancelar");
    assert(!confirmCheckbox(container).checked, "cancelar análisis restablece confirmación");
    assert(actionButton(container, "run-analysis").disabled, "solicitar deshabilitado tras cancelar");
    assertEqual(query(container, ".trace-analysis__results"), null, "cancelar no muestra resultados");
    assert(noticeText(container).includes("Análisis cancelado"), "aviso de análisis cancelado");

    pendingRuns[0]!.resolve(makeValidResponse(firstRun.request));
    await tick(40);
    assertEqual(query(container, ".trace-analysis__results"), null, "resultado tardío cancelado se ignora");
    assert(!confirmCheckbox(container).checked, "resultado tardío no restaura confirmación");
    assert(noticeText(container).includes("Análisis cancelado"), "aviso de cancelación se conserva");

    await setConfirmChecked(container, true);
    runImmediate = true;
    actionButton(container, "run-analysis").click();
    const resultsNode = await waitFor(
      () => query<HTMLElement>(container, ".trace-analysis__results"),
      "resultados tras reintento de análisis",
    );
    assert(resultsNode, "resultados visibles tras reintento");
    assertEqual(runSubmissions.length, 2, "dos solicitudes de análisis");
    assert(!runSignals[1]!.aborted, "segundo signal de análisis no abortado");
    assertIncludesText(resultsNode, makeValidResponse(firstRun.request).summary);
  } finally {
    await mounted.unmount();
  }
}

/* 6. Errores estáticos, respuesta inválida y JSON crudo válido -------------- */

async function testHostErrorsAndValidatedResults(): Promise<void> {
  type PrepareMode = "invalid-preview" | "host-code" | "host-secret" | "valid";
  type RunMode = "invalid-citation" | "host-code" | "host-secret" | "valid-json";
  let prepareMode: PrepareMode = "invalid-preview";
  let runMode: RunMode = "invalid-citation";
  let previewData: AnalysisPreviewData | null = null;
  let prepareCalls = 0;
  let runCalls = 0;

  const mounted = await mountAnalysis(
    baseProps({
      onPreparePreview: (request) => {
        prepareCalls += 1;
        if (prepareMode === "host-code") {
          throw new AnalysisHostError("unknown_selected_image");
        }
        if (prepareMode === "host-secret") {
          throw new Error(PRIVATE_SENTINELS[0]);
        }
        const data = makePreviewData(request);
        if (prepareMode === "invalid-preview") {
          data.context.facts.session_id = "TRACE-OTRA-99";
          data.context.untrusted_data[0]!.text = PRIVATE_SENTINELS[0];
          data.context_json = JSON.stringify(data.context);
        }
        previewData = data;
        return data;
      },
      onRunAnalysis: (submission) => {
        runCalls += 1;
        if (runMode === "host-code") {
          const error = new AnalysisHostError("unknown_evidence_id");
          error.message = PRIVATE_SENTINELS[0];
          throw error;
        }
        if (runMode === "host-secret") {
          throw new Error(PRIVATE_SENTINELS.join(" | "));
        }
        if (runMode === "invalid-citation") {
          return makeInvalidCitationResponse() as ModelResponse;
        }
        return JSON.stringify(makeValidResponse(submission.request));
      },
    }),
  );
  try {
    const { container } = mounted;
    const request: AnalysisRequest = {
      selected_screenshots: [SHOT_02],
      selected_log_entries: [LOG_10],
    };
    await selectProvider(container, PROVIDER_EXTERNAL);
    await setShotChecked(container, SHOT_02, true);
    await setLogChecked(container, LOG_10, true);

    actionButton(container, "prepare-preview").click();
    const invalidPreviewError = await waitFor(
      () => query<HTMLElement>(container, '[data-role="prepare-error"]'),
      "error de vista previa inválida",
    );
    assertEqual(invalidPreviewError.getAttribute("role"), "alert", "error de preparación con rol alert");
    assertIncludesText(invalidPreviewError, "no cumple el contrato de trace-analysis");
    assertIncludesText(invalidPreviewError, "context.facts.session_id");
    for (const sentinel of PRIVATE_SENTINELS) {
      assert(
        !(container.textContent ?? "").includes(sentinel),
        `sin fuga de dato crudo en vista previa inválida: ${sentinel}`,
      );
    }
    assertEqual(query(container, '[data-role="preview"]'), null, "vista previa inválida no se muestra");
    assert(confirmCheckbox(container).disabled, "confirmación bloqueada tras vista previa inválida");

    prepareMode = "host-code";
    actionButton(container, "prepare-preview").click();
    await waitFor(
      () =>
        queryText(container, '[data-role="prepare-error"]').includes(
          "no existe en el catálogo",
        ),
      "error estático de código de anfitrión",
    );
    assertEqual(
      queryText(container, '[data-role="prepare-error"]'),
      ANALYSIS_ERROR_MESSAGES.unknown_selected_image,
      "copy estático por código",
    );

    prepareMode = "host-secret";
    actionButton(container, "prepare-preview").click();
    await waitFor(
      () =>
        queryText(container, '[data-role="prepare-error"]').includes(
          "No se pudo preparar la vista previa",
        ),
      "error genérico de preparación",
    );
    for (const sentinel of PRIVATE_SENTINELS) {
      assert(
        !(container.textContent ?? "").includes(sentinel),
        `sin fuga de mensaje crudo de preparación: ${sentinel}`,
      );
    }

    prepareMode = "valid";
    actionButton(container, "prepare-preview").click();
    await waitFor(
      () => query<HTMLElement>(container, '[data-role="preview"]'),
      "vista previa válida tras errores",
    );
    assert(prepareCalls >= 4 && previewData, "preparaciones ejecutadas");
    await setConfirmChecked(container, true);

    actionButton(container, "run-analysis").click();
    const invalidResultError = await waitFor(
      () => query<HTMLElement>(container, '[data-role="analysis-error"]'),
      "error de respuesta inválida",
    );
    assertEqual(invalidResultError.getAttribute("role"), "alert", "error de análisis con rol alert");
    assertIncludesText(invalidResultError, "No se muestran resultados");
    assertIncludesText(invalidResultError, "respuesta.findings[0].evidence_ids[0]");
    assertEqual(query(container, ".trace-analysis__results"), null, "respuesta inválida no muestra resultados");
    assertEqual(queryAll(container, ".trace-analysis__citation").length, 0, "respuesta inválida no crea citas");
    assert(
      !(container.textContent ?? "").includes("step-999999"),
      "el ID inventado no se muestra en la interfaz",
    );
    assert(!actionButton(container, "run-analysis").disabled, "se puede reintentar tras respuesta inválida");

    runMode = "host-code";
    actionButton(container, "run-analysis").click();
    await waitFor(
      () =>
        queryText(container, '[data-role="analysis-error"]').includes(
          "cita evidencia que no existe en la vista previa",
        ),
      "error estático de citas del anfitrión",
    );
    assertEqual(query(container, ".trace-analysis__results"), null, "error de anfitrión no muestra resultados");
    for (const sentinel of PRIVATE_SENTINELS) {
      assert(
        !(container.textContent ?? "").includes(sentinel),
        `sin fuga de mensaje crudo de análisis: ${sentinel}`,
      );
    }

    runMode = "host-secret";
    actionButton(container, "run-analysis").click();
    await waitFor(
      () =>
        queryText(container, '[data-role="analysis-error"]').includes(
          "No se pudo completar el análisis",
        ),
      "error genérico de análisis",
    );
    for (const sentinel of PRIVATE_SENTINELS) {
      assert(
        !(container.textContent ?? "").includes(sentinel),
        `sin fuga de error genérico de análisis: ${sentinel}`,
      );
    }
    assertEqual(query(container, ".trace-analysis__results"), null, "error genérico no muestra resultados");

    runMode = "valid-json";
    actionButton(container, "run-analysis").click();
    const resultsNode = await waitFor(
      () => query<HTMLElement>(container, ".trace-analysis__results"),
      "resultados desde texto JSON validado",
    );
    assertIncludesText(resultsNode, makeValidResponse(request).summary);
    assert(queryAll(container, ".trace-analysis__citation").length > 0, "citas navegables tras JSON válido");
    assertEqual(runCalls, 4, "cuatro intentos de análisis");
    assertEqual(prepareCalls, 4, "cuatro intentos de preparación");
  } finally {
    await mounted.unmount();
  }
}

/* 7. Límites de selección, catálogos vacíos y error fatal ------------------ */

function makeManyScreenshots(): ScreenshotCandidate[] {
  return Array.from({ length: MAX_SELECTED_IMAGES + 1 }, (_, index) => {
    const id =
      index === 0
        ? SHOT_01
        : index === 1
          ? SHOT_02
          : index === 2
            ? SHOT_03
            : `shot-extra-${String(index).padStart(2, "0")}`;
    const hash = String(index).padStart(2, "0").repeat(32);
    return {
      screenshot_id: id,
      package_path: `screenshots/${String(index + 1).padStart(2, "0")}-extra.png`,
      width: 1280,
      height: 720,
      sha256: hash,
      bytes: 1_000 + index,
    };
  });
}

function makeManyLogs(): LogEntryCandidate[] {
  const base = [...LOGS];
  for (let index = base.length; index < MAX_SELECTED_LOG_ENTRIES + 1; index += 1) {
    base.push({
      entry_id: `entry-${String(50 + index)}-${"d".repeat(16)}`,
      at_ms: 4_000 + index * 10,
      timestamp_utc: `2026-12-28T10:01:${String(index).padStart(2, "0")}.000Z`,
      level: index % 2 === 0 ? "info" : "debug",
      source_id: "source-01",
      correlated_evidence_count: 0,
    });
  }
  return base;
}

async function testSelectionLimitsAndEmptyState(): Promise<void> {
  const manyShots = makeManyScreenshots();
  const manyLogs = makeManyLogs();
  assertEqual(manyShots.length, 17, "catálogo sintético de 17 imágenes");
  assertEqual(manyLogs.length, 33, "catálogo sintético de 33 logs");
  const calls: AnalysisRequest[] = [];
  const limitMounted = await mountAnalysis(
    baseProps({
      screenshots: manyShots,
      logEntries: manyLogs,
      onPreparePreview: (request) => {
        calls.push(clone(request));
        return makePreviewData(request, { screenshots: manyShots, logEntries: manyLogs });
      },
    }),
  );
  try {
    const { container } = limitMounted;
    for (let index = 0; index < MAX_SELECTED_IMAGES; index += 1) {
      await setShotChecked(container, manyShots[index]!.screenshot_id, true);
    }
    const seventeenth = shotCheckbox(container, manyShots[MAX_SELECTED_IMAGES]!.screenshot_id);
    assert(seventeenth.disabled, "captura 17 deshabilitada al alcanzar el límite");
    assertEqual(
      cleanText(query<HTMLElement>(container, '[data-role="images-count"]')?.textContent),
      "16 / 16 seleccionadas",
      "contador en el límite de imágenes",
    );
    assertIncludesText(
      requireElement<HTMLElement>(container, ".trace-analysis__catalog-column"),
      "Límite de 16 imágenes alcanzado",
    );
    seventeenth.click();
    await tick(15);
    assertEqual(
      cleanText(query<HTMLElement>(container, '[data-role="images-count"]')?.textContent),
      "16 / 16 seleccionadas",
      "la captura 17 no se selecciona",
    );

    for (let index = 0; index < MAX_SELECTED_LOG_ENTRIES; index += 1) {
      await setLogChecked(container, manyLogs[index]!.entry_id, true);
    }
    const thirtyThird = logCheckbox(container, manyLogs[MAX_SELECTED_LOG_ENTRIES]!.entry_id);
    assert(thirtyThird.disabled, "log 33 deshabilitado al alcanzar el límite");
    assertEqual(
      cleanText(query<HTMLElement>(container, '[data-role="logs-count"]')?.textContent),
      "32 / 32 seleccionadas",
      "contador en el límite de logs",
    );
    assertIncludesText(
      requireElement<HTMLElement>(container, ".trace-analysis__catalog-column:nth-child(2)"),
      "Límite de 32 entradas alcanzado",
    );

    actionButton(container, "prepare-preview").click();
    await waitFor(
      () => query<HTMLElement>(container, '[data-role="preview"]'),
      "vista previa en los límites",
    );
    assertEqual(calls.length, 1, "preparación con selección máxima");
    const request = calls[0]!;
    assertEqual(request.selected_screenshots.length, MAX_SELECTED_IMAGES, "16 imágenes solicitadas");
    assertEqual(request.selected_log_entries.length, MAX_SELECTED_LOG_ENTRIES, "32 logs solicitados");
    assertDeepEqual(
      request.selected_screenshots,
      manyShots.slice(0, MAX_SELECTED_IMAGES).map((item) => item.screenshot_id),
      "imágenes en orden de catálogo",
    );
    assertEqual(queryAll(container, "[data-attachment-id]").length, 16, "16 adjuntos visibles");
    assertEqual(
      requireElement<HTMLElement>(container, '[data-role="exact-share-text"]').textContent,
      makePreviewData(request, { screenshots: manyShots, logEntries: manyLogs }).context_json,
      "texto exacto en el límite",
    );
    assertIncludesText(
      requireElement<HTMLElement>(container, '[data-omission-code="images_not_selected_for_model"]'),
      "1",
    );
    assertIncludesText(
      requireElement<HTMLElement>(container, '[data-omission-code="logs_not_selected_for_model"]'),
      "1",
    );
  } finally {
    await limitMounted.unmount();
  }

  let emptyPrepareCalls = 0;
  let emptyRunCalls = 0;
  const emptyMounted = await mountAnalysis({
    sessionId: SESSION_ID,
    screenshots: [],
    logEntries: [],
    providers: [],
    onPreparePreview: (request) => {
      emptyPrepareCalls += 1;
      return makePreviewData(request, { screenshots: [], logEntries: [] });
    },
    onRunAnalysis: () => {
      emptyRunCalls += 1;
      return makeValidResponse(createEmptyRequest());
    },
  });
  try {
    const { container } = emptyMounted;
    const emptyTexts = queryAll<HTMLElement>(container, ".trace-analysis__empty").map(scopeText);
    assert(
      emptyTexts.some((text) => text.includes("no contiene capturas exportadas")) &&
        emptyTexts.some((text) => text.includes("no tiene entradas de log filtradas")),
      "estados vacíos de catálogos",
    );
    const select = providerSelect(container);
    assert(select.disabled, "selector de proveedor deshabilitado sin proveedores");
    assertEqual(select.options[0]?.textContent, "Sin proveedores configurados", "opción sin proveedores");
    assertIncludesText(
      requireElement<HTMLElement>(container, '[data-role="provider-status"]'),
      "Sin proveedor seleccionado",
    );
    assertEqual(query(container, '[data-role="external-warning"]') !== null, true, "advertencia visible sin proveedores");

    actionButton(container, "prepare-preview").click();
    await waitFor(
      () => query<HTMLElement>(container, '[data-role="preview"]'),
      "vista previa sin catálogos",
    );
    assertEqual(emptyPrepareCalls, 1, "preparación sin catálogos");
    assertIncludesText(
      requireElement<HTMLElement>(container, '[data-role="preview"]'),
      "No hay imágenes seleccionadas",
    );
    const omissionCodes = queryAll<HTMLElement>(container, "[data-omission-code]").map((item) =>
      item.getAttribute("data-omission-code"),
    );
    assertDeepEqual(
      omissionCodes,
      ["filtered_logs_absent", "timeline_events_omitted"],
      "omisiones sin logs filtrados",
    );
    assertIncludesText(
      requireElement<HTMLElement>(container, '[data-omission-code="filtered_logs_absent"]'),
      "Logs filtrados ausentes en el paquete",
    );
    const confirm = confirmCheckbox(container);
    assert(!confirm.disabled, "confirmación habilitada aunque no haya proveedores");
    await setConfirmChecked(container, true);
    const emptyRunButton = actionButton(container, "run-analysis");
    assert(emptyRunButton.disabled, "sin proveedor no se puede solicitar análisis");
    const runHelpId = emptyRunButton.getAttribute("aria-describedby");
    assert(runHelpId, "ayuda de solicitud referenciada");
    const runHelp = document.getElementById(runHelpId);
    assert(runHelp, "ayuda de solicitud presente");
    assertIncludesText(runHelp, "Elige un proveedor para poder solicitar el análisis.");
    assertEqual(emptyRunCalls, 0, "no se ejecuta análisis sin proveedor");
  } finally {
    await emptyMounted.unmount();
  }

  let invalidPrepareCalls = 0;
  let invalidRunCalls = 0;
  const invalidShots = [
    { ...SHOTS[0]!, package_path: "../PersonaPrivada/captura.png" },
  ];
  const fatalMounted = await mountAnalysis(
    baseProps({
      screenshots: invalidShots,
      heading: "Preparación de análisis",
      className: "clase-fatal",
      onPreparePreview: () => {
        invalidPrepareCalls += 1;
        return makePreviewData(createEmptyRequest());
      },
      onRunAnalysis: () => {
        invalidRunCalls += 1;
        return makeValidResponse(createEmptyRequest());
      },
    }),
  );
  try {
    const { container } = fatalMounted;
    const root = requireElement<HTMLElement>(container, ".trace-analysis");
    assert(root.classList.contains("clase-fatal"), "className se aplica en el error fatal");
    const fatal = requireElement<HTMLElement>(container, ".trace-analysis__fatal");
    assertEqual(fatal.getAttribute("role"), "alert", "error fatal con rol alert");
    assertIncludesText(fatal, "Preparación de análisis");
    assertIncludesText(fatal, "No se puede preparar la vista previa del análisis");
    assertIncludesText(fatal, "screenshots[0].package_path");
    assertIncludesText(fatal, "ruta PNG relativa segura");
    assert(!fatal.textContent?.includes("PersonaPrivada"), "el error fatal no repite la ruta cruda");
    assertEqual(queryAll(container, "button").length, 0, "sin botones en error fatal");
    assertEqual(queryAll(container, "input").length, 0, "sin checkboxes en error fatal");
    assertEqual(queryAll(container, "select").length, 0, "sin selector en error fatal");
    assertEqual(invalidPrepareCalls, 0, "sin callback de preparación en error fatal");
    assertEqual(invalidRunCalls, 0, "sin callback de análisis en error fatal");
  } finally {
    await fatalMounted.unmount();
  }

  const invalidSessionMounted = await mountAnalysis(
    baseProps({ sessionId: "../sesion-invalida" }),
  );
  try {
    assertIncludesText(
      requireElement<HTMLElement>(invalidSessionMounted.container, ".trace-analysis__fatal"),
      "sessionId",
    );
    assertEqual(
      queryAll(invalidSessionMounted.container, "input").length,
      0,
      "sesión inválida sin controles",
    );
  } finally {
    await invalidSessionMounted.unmount();
  }
}

async function run(): Promise<void> {
  const tests: Array<[string, () => Promise<void>]> = [
    ["contrato real, validadores, errores y CSS acotado", testContractValidatorsAndScopedCss],
    ["estado inicial vacío, proveedor y advertencia externa", testInitialStateAndProviderWarning],
    [
      "selección explícita, texto exacto, omisiones, confirmación, resultados y citas navegables",
      testExplicitSelectionPreviewConfirmationAndResults,
    ],
    ["confirmación invalidada al cambiar datos y remontaje de catálogo", testConfirmationInvalidationAndCatalogRemount],
    ["cancelación de preparación/análisis y respuestas tardías", testCancellationAndStaleResponses],
    ["errores estáticos del anfitrión, respuesta inválida y JSON válido", testHostErrorsAndValidatedResults],
    ["límites de selección, catálogos vacíos y error fatal", testSelectionLimitsAndEmptyState],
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
    results.failed === 0 ? "TRACE_ANALYSIS_UI_OK" : "TRACE_ANALYSIS_UI_FAIL";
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
  document.title = "TRACE_ANALYSIS_UI_FAIL";
});
