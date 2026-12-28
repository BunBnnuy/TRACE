import { createRoot, type Root } from "react-dom/client";
import App from "../../src/App";
import {
  CLI_DISCOVERY_CONTRACT_VERSION,
  CLI_TOOLS,
  CliDiscoveryContractError,
  CliDiscoveryHostError,
  CliDiscoveryPanel,
  DIAGNOSTIC_CODES,
  TOOL_STATUS_LABELS,
  candidateKindLabel,
  cliToolLabel,
  describeCliDiscoveryError,
  describeDiagnostic,
  formatLocationRef,
  parseCliDiscoveryError,
  parseDiscoveryReport,
  validateCliLocationCount,
  type DiscoveryDiagnostic,
  type DiscoveryReport,
} from "../../src/features/cli-discovery";
import "../../src/styles.css";
import {
  PRIVATE_SENTINELS,
  createHostileReportWithPaths,
  createInitialReport,
  createRefreshedReport,
} from "./fixtures";

interface TestResults {
  passed: number;
  failed: number;
  errors: string[];
  completed: string[];
}

interface InvokeCall {
  command: string;
  args: unknown;
}

const w = window as any;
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

function normalize(text: string | null | undefined): string {
  return (text ?? "").replace(/\s+/g, " ").trim();
}

function tick(ms = 0): Promise<void> {
  return new Promise((resolve) => window.setTimeout(resolve, ms));
}

function cloneJson<T>(value: T): T {
  return JSON.parse(JSON.stringify(value)) as T;
}

function calls(command?: string): InvokeCall[] {
  const all: InvokeCall[] = w.__TRACE_CALLS__ ?? [];
  return command ? all.filter((call) => call.command === command) : all;
}

function resetMock(config: Record<string, any> = {}): void {
  w.__TRACE_CALLS__ = [];
  w.__TRACE_MOCK__ = { ...config };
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
      const visible = normalize(document.querySelector(".trace-cli-discovery")?.textContent).slice(
        0,
        420,
      );
      const commands = calls()
        .map((call) => call.command)
        .join(",");
      throw new Error(
        `Tiempo de espera agotado: ${message}. Llamadas: ${commands}. Visible: ${visible}`,
      );
    }
    await tick(20);
  }
}

function noPathArgs(args: unknown, message: string): void {
  if (args === undefined || args === null) return;
  assert(
    typeof args === "object" && !Array.isArray(args),
    `${message}: los argumentos deben ser un objeto o estar ausentes`,
  );
  assertEqual(Object.keys(args as Record<string, unknown>), [], `${message}: no debe recibir rutas`);
}

function buttonByText(text: string, scope: ParentNode = document): HTMLButtonElement | null {
  return (
    Array.from(scope.querySelectorAll("button")).find((button) =>
      normalize(button.textContent).includes(text),
    ) ?? null
  );
}

async function clickButton(text: string, scope: ParentNode = document): Promise<void> {
  const button = await waitFor(() => buttonByText(text, scope), `botón «${text}»`);
  assert(!button.disabled, `el botón «${text}» no debe estar deshabilitado`);
  button.click();
  await tick(15);
}

async function clickNav(text: string): Promise<void> {
  const button = await waitFor(
    () =>
      Array.from(document.querySelectorAll<HTMLButtonElement>(".app-nav__item")).find((item) =>
        normalize(item.textContent).includes(text),
      ) ?? null,
    `navegación «${text}»`,
  );
  button.click();
  await tick(15);
}

function panelElement(): HTMLElement | null {
  return document.querySelector<HTMLElement>(".trace-cli-discovery");
}

function panelText(): string {
  return normalize(panelElement()?.textContent);
}

function summaryValue(label: string): string {
  const items = Array.from(
    document.querySelectorAll<HTMLElement>(".trace-cli-discovery__summary-item"),
  );
  const item = items.find((candidate) => normalize(candidate.querySelector("dt")?.textContent) === label);
  return normalize(item?.querySelector("dd")?.textContent);
}

function assertNoPrivateSentinels(text: string, context: string): void {
  for (const sentinel of PRIVATE_SENTINELS) {
    assert(!text.includes(sentinel), `${context}: no debe aparecer la ruta privada ${sentinel}`);
  }
  assert(!text.includes("C:\\"), `${context}: no debe aparecer una ruta con unidad Windows`);
  assert(!text.includes("\\\\"), `${context}: no debe aparecer una ruta UNC o escapada`);
}

async function mountApp(): Promise<{ root: Root; rootElement: HTMLElement }> {
  const rootElement = document.getElementById("root");
  assert(rootElement, "debe existir #root");
  rootElement.innerHTML = "";
  const root = createRoot(rootElement);
  root.render(<App />);
  await waitFor(
    () => calls().some((call) => call.command === "list_windows"),
    "montaje inicial de App",
  );
  await tick(20);
  return { root, rootElement };
}

async function unmountRoot(root: Root, rootElement: HTMLElement): Promise<void> {
  root.unmount();
  await tick(40);
  rootElement.innerHTML = "";
}

async function openSettings(rootElement: HTMLElement): Promise<HTMLElement> {
  await clickNav("Configuración");
  const panel = await waitFor(() => panelElement(), "panel de detección local");
  assert(
    normalize(panel.querySelector("h2")?.textContent).includes("Detección local de CLIs de IA"),
    "el panel debe mostrar su título en español",
  );
  assert(rootElement.contains(panel), "el panel debe estar dentro de la vista de Configuración");
  return panel;
}

async function testConfigurationEntryAndNoAutomaticDiscovery(): Promise<void> {
  resetMock();
  const { root, rootElement } = await mountApp();
  try {
    const nav = await waitFor(
      () =>
        Array.from(document.querySelectorAll<HTMLButtonElement>(".app-nav__item")).find((item) =>
          normalize(item.textContent).includes("Configuración"),
        ) ?? null,
      "entrada Configuración en la navegación lateral",
    );
    assert(normalize(nav.textContent).includes("Detección local de CLIs"), "descripción de Configuración");
    const topbarCrumb = buttonByText("Configuración", document.querySelector(".topbar")!);
    assert(topbarCrumb, "debe existir acceso a Configuración en la barra superior");

    const panel = await openSettings(rootElement);
    assertEqual(nav.getAttribute("aria-current"), "page", "Configuración debe ser la vista activa");
    assertEqual(topbarCrumb.getAttribute("aria-current"), "page", "migas de Configuración activas");
    assertEqual(calls("discover_cli_tools").length, 0, "no debe detectar automáticamente");
    assertEqual(calls("choose_cli_locations").length, 0, "no debe abrir el selector automáticamente");
    assertEqual(calls("clear_cli_locations").length, 0, "no debe limpiar antes de interactuar");

    const labelledBy = panel.getAttribute("aria-labelledby");
    assert(labelledBy, "el panel debe declarar aria-labelledby");
    assert(
      normalize(document.getElementById(labelledBy)?.textContent).includes(
        "Detección local de CLIs de IA",
      ),
      "aria-labelledby debe apuntar al título del panel",
    );
    assertEqual(panel.getAttribute("aria-busy"), "false", "el panel inicia sin estar ocupado");

    const detect = buttonByText("Detectar con PATH", panel);
    assert(detect && !detect.disabled, "el botón de detección explícita debe estar habilitado");
    const text = panelText();
    for (const phrase of [
      "Detección no equivale a capacidades verificadas",
      "Detectado en disco",
      "No confirma que la herramienta funcione",
      "TRACE no ejecuta el candidato",
      "No lee credenciales",
      "No invoca modelos",
      "ni realiza peticiones de red",
      "clasificación por extensión",
      "Las rutas privadas permanecen en el backend",
      "Aún no se ha ejecutado ninguna detección",
      "Sin ubicaciones opcionales",
      "La detección nunca se inicia automáticamente al abrir este panel.",
      "Sin ejecución · sin red",
    ]) {
      assert(text.includes(phrase), `el estado inicial debe incluir «${phrase}»`);
    }
    assert(!text.toLowerCase().includes("disponible"), "el panel no debe hablar de disponibilidad");
    assert(!text.includes("Resultados de la última detección"), "no debe haber informe inicial");
    const status = panel.querySelector('[role="status"]');
    assert(status, "debe existir una región de estado accesible");
    assert(
      normalize(status.textContent).includes("Sin detección ejecutada todavía."),
      "el estado inicial debe anunciarse sin detección",
    );
    assertNoPrivateSentinels(text, "estado inicial");

    await clickNav("Nueva sesión");
    await waitFor(() => !panelElement(), "salida de Configuración");
    await waitFor(
      () => calls("clear_cli_locations").length >= 1,
      "limpieza del estado privado al salir de Configuración",
    );
    const cleanupCall = calls("clear_cli_locations")[0];
    noPathArgs(cleanupCall.args, "limpieza al salir");
  } finally {
    await unmountRoot(root, rootElement);
  }
}

async function testExplicitDetectionAndRefresh(): Promise<void> {
  resetMock({ discoverReport: createInitialReport() });
  const { root, rootElement } = await mountApp();
  try {
    const panel = await openSettings(rootElement);
    await clickButton("Detectar con PATH", panel);
    await waitFor(
      () => buttonByText("Refrescar detección", panel) && panel.querySelectorAll(".trace-cli-discovery__provider").length === 4,
      "resultado de la detección explícita",
    );

    assertEqual(calls("discover_cli_tools").length, 1, "una acción explícita ejecuta una detección");
    noPathArgs(calls("discover_cli_tools")[0].args, "detección");
    const providers = Array.from(
      panel.querySelectorAll<HTMLElement>(".trace-cli-discovery__provider"),
    );
    assertEqual(
      providers.map((provider) => provider.dataset.tool),
      ["codex", "opencode", "claude_code", "gemini_cli"],
      "orden canónico de proveedores",
    );

    const codexText = normalize(providers[0].textContent);
    for (const phrase of [
      "Codex",
      "Detectado en disco",
      "codex-01",
      "codex-02",
      "Ejecutable",
      "Shim",
      ".exe",
      ".cmd",
      "PATH (entrada 1)",
      "Ubicación explícita 1",
      "Seleccionado por precedencia",
      "También referenciado desde Ubicación explícita 1",
      "Clasificado como ejecutable solo por su extensión (.exe o .com)",
      "no se abrió, interpretó ni ejecutó",
    ]) {
      assert(codexText.includes(phrase), `Codex debe mostrar «${phrase}»`);
    }

    const opencodeText = normalize(providers[1].textContent);
    assert(opencodeText.includes("OpenCode"), "proveedor OpenCode");
    assert(opencodeText.includes("Shim"), "candidato shim de OpenCode");
    assert(opencodeText.includes("Ubicación explícita 2"), "origen explícito de OpenCode");
    assert(opencodeText.includes("opencode-01"), "id de OpenCode");

    const claudeText = normalize(providers[2].textContent);
    assert(claudeText.includes("Claude Code"), "proveedor Claude Code");
    assert(
      claudeText.includes("No encontrado en las ubicaciones revisadas"),
      "estado no encontrado de Claude Code",
    );
    assert(
      claudeText.includes("No se encontró ningún candidato de Claude Code"),
      "mensaje de ausencia de Claude Code",
    );

    const geminiText = normalize(providers[3].textContent);
    assert(geminiText.includes("Gemini CLI"), "proveedor Gemini CLI");
    assert(geminiText.includes("PATH (entrada 3)"), "origen PATH de Gemini CLI");
    assert(geminiText.includes("Ejecutable") && geminiText.includes(".com"), "ejecutable de Gemini CLI");

    assertEqual(summaryValue("Detectados en disco"), "3", "resumen de detectados");
    assertEqual(summaryValue("No encontrados"), "1", "resumen de no encontrados");
    assertEqual(summaryValue("Candidatos únicos"), "4", "resumen de candidatos");
    assertEqual(summaryValue("Referencias duplicadas"), "1", "resumen de duplicados");
    assertEqual(summaryValue("Avisos y omisiones"), "5", "resumen de diagnósticos");

    const extensions = Array.from(
      panel.querySelectorAll<HTMLElement>(".trace-cli-discovery__extension-item"),
    ).map((item) => normalize(item.textContent));
    assertEqual(
      extensions,
      [".com Ejecutable", ".exe Ejecutable", ".cmd Shim", ".ps1 Shim"],
      "extensiones efectivas con su clase",
    );

    const diagnosticItems = Array.from(
      panel.querySelectorAll<HTMLElement>(".trace-cli-discovery__diagnostic-item"),
    );
    assertEqual(diagnosticItems.length, 5, "deben mostrarse los cinco diagnósticos");
    assertEqual(
      diagnosticItems.map((item) => normalize(item.querySelector("code")?.textContent)),
      [
        "path_entry_relative",
        "path_entry_non_local",
        "explicit_file_unsupported_extension",
        "candidate_reparse_point",
        "duplicate_location",
      ],
      "códigos de diagnóstico",
    );

    const detectedText = panelText();
    for (const phrase of [
      "Detección completada: 3 proveedores con candidatos en disco y 1 sin candidatos.",
      "PATH (entrada 2) se omitió: es una ruta relativa",
      "PATH (entrada 4) se omitió: apunta a una ubicación de red",
      "Ubicación explícita 1 se omitió: el nombre corresponde a Claude Code",
      "Candidato Codex.cmd en Ubicación explícita 2: es un enlace simbólico o punto de unión",
      "Origen duplicado: Ubicación explícita 3 ya estaba representado por PATH (entrada 1)",
      "Las capacidades de cada herramienta siguen sin verificar.",
    ]) {
      assert(detectedText.includes(phrase), `el informe debe incluir «${phrase}»`);
    }
    const lower = detectedText.toLowerCase();
    for (const forbidden of [
      "disponible",
      "listo para",
      "instalado",
      "autenticado",
      "conectado",
      "modelos disponibles",
      "visión disponible",
    ]) {
      assert(!lower.includes(forbidden), `el informe no debe afirmar «${forbidden}»`);
    }
    assertNoPrivateSentinels(detectedText, "informe inicial");
    assertNoPrivateSentinels(document.body.textContent ?? "", "DOM tras detectar");

    w.__TRACE_MOCK__.discoverReport = createRefreshedReport();
    await clickButton("Refrescar detección", panel);
    await waitFor(
      () =>
        panelText().includes("Ninguna extensión efectiva") &&
        panelText().includes("Detección completada: 2 proveedores con candidatos en disco y 2 sin candidatos."),
      "actualización tras refrescar",
    );
    assertEqual(calls("discover_cli_tools").length, 2, "refrescar ejecuta otra detección explícita");
    const refreshedText = panelText();
    assert(refreshedText.includes("PATHEXT no incluía extensiones admitidas"), "diagnóstico global");
    assert(!refreshedText.includes("Origen duplicado"), "el informe anterior debe reemplazarse");
    assertEqual(
      summaryValue("Detectados en disco"),
      "2",
      "resumen actualizado de detectados",
    );
    assertEqual(
      Array.from(panel.querySelectorAll<HTMLElement>(".trace-cli-discovery__diagnostic-item")).length,
      1,
      "un solo diagnóstico tras refrescar",
    );
    assertNoPrivateSentinels(refreshedText, "informe refrescado");
  } finally {
    await unmountRoot(root, rootElement);
  }
}

async function testNativePickerCountsAndCancellation(): Promise<void> {
  let filesCancelled = false;
  resetMock({
    discoverReport: createInitialReport(),
    choose: async (args: { mode: string }) => {
      if (args.mode === "folders") return { count: 1 };
      return filesCancelled ? null : { count: 2 };
    },
  });
  const { root, rootElement } = await mountApp();
  try {
    const panel = await openSettings(rootElement);
    await clickButton("Añadir carpeta…", panel);
    await waitFor(() => panelText().includes("1 de 64 en memoria"), "conteo tras añadir carpeta");
    assertEqual(calls("discover_cli_tools").length, 0, "añadir una ubicación no detecta por sí solo");
    assert(
      panelText().includes("Ubicaciones opcionales en memoria: 1. Pulsa la detección para incluirlas."),
      "aviso tras añadir carpeta",
    );

    await clickButton("Añadir archivo…", panel);
    await waitFor(() => panelText().includes("2 de 64 en memoria"), "conteo tras añadir archivo");
    const chooseCalls = calls("choose_cli_locations");
    assertEqual(chooseCalls.map((call) => call.args), [{ mode: "folders" }, { mode: "files" }], "modos enviados al selector nativo");
    for (const call of chooseCalls) {
      const args = call.args as Record<string, unknown>;
      assertEqual(Object.keys(args), ["mode"], "el selector solo recibe el modo");
      assert(args.mode === "files" || args.mode === "folders", "modo permitido");
    }

    assert(buttonByText("Quitar ubicaciones", panel), "debe ofrecerse quitar ubicaciones cuando hay alguna");
    await clickButton("Detectar con PATH", panel);
    await waitFor(() => panelText().includes("Resultados de la última detección"), "detección con ubicaciones opcionales");
    noPathArgs(calls("discover_cli_tools")[0].args, "detección con ubicaciones opcionales");
    assert(panelText().includes("2 de 64 en memoria"), "las ubicaciones siguen contadas tras detectar");

    filesCancelled = true;
    await clickButton("Añadir archivo…", panel);
    await waitFor(() => panelText().includes("Selección cancelada; no se añadieron ubicaciones."), "cancelación del selector");
    assert(panelText().includes("2 de 64 en memoria"), "cancelar no cambia el conteo");
    assert(panelText().includes("Resultados de la última detección"), "cancelar conserva el informe vigente");

    await clickButton("Quitar ubicaciones", panel);
    await waitFor(
      () => panelText().includes("Sin ubicaciones opcionales") && panelText().includes("Aún no se ha ejecutado ninguna detección."),
      "limpieza explícita de ubicaciones",
    );
    const clearCalls = calls("clear_cli_locations");
    assertEqual(clearCalls.length, 1, "una limpieza explícita");
    noPathArgs(clearCalls[0].args, "limpieza explícita");
    assert(
      panelText().includes("El informe anterior también se descartó."),
      "quitar ubicaciones descarta el informe anterior",
    );

    w.__TRACE_MOCK__.chooseError = {
      code: "explicit_location_limit_reached",
      supplied: 65,
      max: 64,
    };
    await clickButton("Añadir carpeta…", panel);
    const alert = await waitFor(() => panel.querySelector('[role="alert"]'), "alerta de límite");
    const alertText = normalize(alert.textContent);
    assert(alertText.includes("La selección supera el máximo de ubicaciones explícitas"), "mensaje de límite");
    assert(alertText.includes("se recibieron 65 y el máximo admitido es 64"), "contadores del límite");
    assertNoPrivateSentinels(alertText, "alerta de límite");
    assert(panelText().includes("Sin ubicaciones opcionales"), "un error no altera el conteo");
    delete w.__TRACE_MOCK__.chooseError;

    for (const call of calls()) {
      if (!call.command.endsWith("_cli_tools") && !call.command.includes("cli_locations")) continue;
      if (call.command === "choose_cli_locations") {
        const args = call.args as Record<string, unknown>;
        assertEqual(Object.keys(args), ["mode"], "solo modo en choose_cli_locations");
      } else {
        noPathArgs(call.args, call.command);
      }
    }
  } finally {
    await unmountRoot(root, rootElement);
  }
}

async function testStaticErrorsAndHostilePayloads(): Promise<void> {
  resetMock({
    discoverError: { code: "too_many_path_entries", supplied: 300, max: 256 },
  });
  const { root, rootElement } = await mountApp();
  try {
    const panel = await openSettings(rootElement);
    await clickButton("Detectar con PATH", panel);
    const alert = await waitFor(() => panel.querySelector<HTMLElement>('[role="alert"]'), "alerta de error estático");
    let alertText = normalize(alert.textContent);
    assert(alertText.includes("PATH contiene demasiadas entradas"), "error de límite de PATH");
    assert(alertText.includes("se recibieron 300 y el máximo admitido es 256"), "contadores de PATH");
    assertNoPrivateSentinels(alertText, "alerta de límite de PATH");
    assert(panelText().includes("Aún no se ha ejecutado ninguna detección."), "sin informe tras el error");

    w.__TRACE_MOCK__.discoverError = undefined;
    w.__TRACE_MOCK__.discover = () => {
      throw `Error crudo ${PRIVATE_SENTINELS[0]} ${PRIVATE_SENTINELS[3]}`;
    };
    await clickButton("Detectar con PATH", panel);
    await waitFor(
      () => calls("discover_cli_tools").length === 2 && !buttonByText("Detectando…", panel),
      "segundo intento con error crudo",
    );
    alertText = normalize(panel.querySelector('[role="alert"]')?.textContent);
    assert(alertText.includes("contrato v0.1"), "un error crudo se convierte en error estático");
    assert(!alertText.includes("Error crudo"), "no debe mostrarse el texto crudo");
    assertNoPrivateSentinels(panelText(), "panel tras error crudo");

    w.__TRACE_MOCK__.discover = async () => createHostileReportWithPaths();
    await clickButton("Detectar con PATH", panel);
    await waitFor(
      () => calls("discover_cli_tools").length === 3 && !buttonByText("Detectando…", panel),
      "tercer intento con informe que incluye rutas",
    );
    alertText = normalize(panel.querySelector('[role="alert"]')?.textContent);
    assert(alertText.includes("No se mostraron datos."), "el informe con campos de ruta debe rechazarse");
    assertEqual(panel.querySelectorAll(".trace-cli-discovery__provider").length, 0, "no se pinta el informe rechazado");
    assert(!panelText().includes("Resultados de la última detección"), "no debe haber resultados del payload hostil");
    assertNoPrivateSentinels(document.body.textContent ?? "", "DOM tras payload hostil");

    w.__TRACE_MOCK__.discover = () => createInitialReport();
    await clickButton("Detectar con PATH", panel);
    await waitFor(() => panelText().includes("Resultados de la última detección"), "informe válido posterior");
    assertNoPrivateSentinels(panelText(), "informe válido");

    w.__TRACE_MOCK__.discover = () => {
      throw { code: "codigo_desconocido", path: PRIVATE_SENTINELS[0] };
    };
    await clickButton("Refrescar detección", panel);
    await waitFor(
      () => calls("discover_cli_tools").length === 5 && !buttonByText("Detectando…", panel),
      "error desconocido al refrescar",
    );
    alertText = normalize(panel.querySelector('[role="alert"]')?.textContent);
    assert(alertText.includes("contrato v0.1"), "error desconocido seguro");
    assert(panelText().includes("Resultados de la última detección"), "un refresco fallido conserva el informe anterior");
    assertNoPrivateSentinels(document.body.textContent ?? "", "DOM tras error desconocido");
  } finally {
    await unmountRoot(root, rootElement);
  }
}

function testContractAndFormatting(): void {
  assertEqual(CLI_DISCOVERY_CONTRACT_VERSION, "0.1", "versión del contrato");
  assertEqual(CLI_TOOLS.join(","), "codex,opencode,claude_code,gemini_cli", "orden canónico de herramientas");
  assertEqual(candidateKindLabel("executable"), "Ejecutable", "etiqueta ejecutable");
  assertEqual(candidateKindLabel("shim"), "Shim", "etiqueta shim");
  assertEqual(TOOL_STATUS_LABELS.detected, "Detectado en disco", "etiqueta detectado");
  assertEqual(
    TOOL_STATUS_LABELS.not_found,
    "No encontrado en las ubicaciones revisadas",
    "etiqueta no encontrado",
  );
  assertEqual(cliToolLabel("claude_code"), "Claude Code", "etiqueta de proveedor");
  assertEqual(
    formatLocationRef({ source: "path_entry", index: 0 }),
    "PATH (entrada 1)",
    "origen PATH en base uno",
  );
  assertEqual(
    formatLocationRef({ source: "explicit_location", index: 1 }),
    "Ubicación explícita 2",
    "origen explícito en base uno",
  );
  assert(!TOOL_STATUS_LABELS.detected.toLowerCase().includes("disponible"), "detectado no es disponible");

  const initial = createInitialReport();
  const parsed = parseDiscoveryReport(initial);
  assertEqual(parsed.tools[0].candidates[0].candidate_id, "codex-01", "parseo de candidato");
  assertEqual(parsed.tools[0].candidates[0].duplicate_origins?.length, 1, "parseo de orígenes duplicados");
  assertEqual(parseDiscoveryReport(JSON.stringify(initial)).tools.length, 4, "parseo desde texto JSON");

  const hostile = createHostileReportWithPaths();
  let rejected = false;
  try {
    parseDiscoveryReport(hostile);
  } catch (error) {
    rejected = error instanceof CliDiscoveryContractError;
    if (error instanceof Error) {
      assertNoPrivateSentinels(error.message, "error de contrato");
    }
  }
  assert(rejected, "el validador debe rechazar campos de ruta adicionales");

  const wrongOrder = cloneJson(initial);
  wrongOrder.tools = [wrongOrder.tools[1], wrongOrder.tools[0], wrongOrder.tools[2], wrongOrder.tools[3]];
  let orderRejected = false;
  try {
    parseDiscoveryReport(wrongOrder);
  } catch (error) {
    orderRejected = error instanceof CliDiscoveryContractError;
  }
  assert(orderRejected, "el validador debe exigir el orden canónico de proveedores");

  const invalidSelected = cloneJson(initial);
  invalidSelected.tools[0].candidates[1].selected = true;
  let selectionRejected = false;
  try {
    parseDiscoveryReport(invalidSelected);
  } catch (error) {
    selectionRejected = error instanceof CliDiscoveryContractError;
  }
  assert(selectionRejected, "el validador debe exigir un único candidato seleccionado");

  const invalidNotFound = cloneJson(initial);
  invalidNotFound.tools[2].selected_candidate_id = "claude_code-01";
  let notFoundRejected = false;
  try {
    parseDiscoveryReport(invalidNotFound);
  } catch (error) {
    notFoundRejected = error instanceof CliDiscoveryContractError;
  }
  assert(notFoundRejected, "un proveedor no encontrado no puede tener candidato seleccionado");

  assertEqual(validateCliLocationCount({ count: 2 }), { count: 2 }, "conteo válido");
  for (const badCount of [
    { count: 65 },
    { count: -1 },
    { count: 1, path: PRIVATE_SENTINELS[0] },
    { count: "1" },
  ]) {
    let countRejected = false;
    try {
      validateCliLocationCount(badCount);
    } catch (error) {
      countRejected = error instanceof CliDiscoveryContractError;
    }
    assert(countRejected, "conteo inválido rechazado");
  }

  assertEqual(
    parseCliDiscoveryError({ code: "too_many_path_entries", supplied: 300, max: 256 }),
    { code: "too_many_path_entries", supplied: 300, max: 256 },
    "error estático con contadores",
  );
  assertEqual(
    parseCliDiscoveryError({ code: "native_location_picker_failed" }),
    { code: "native_location_picker_failed" },
    "error estático sin contadores",
  );
  assertEqual(
    parseCliDiscoveryError({ code: "too_many_path_entries", supplied: 300, max: 256, path: "x" }),
    null,
    "un error con campos extra no se acepta",
  );
  assertEqual(parseCliDiscoveryError("texto crudo"), null, "un texto crudo no es un error estático");
  assertEqual(parseCliDiscoveryError({ code: "desconocido" }), null, "código desconocido rechazado");

  const diagnostics: DiscoveryDiagnostic[] = [
    { code: "path_environment_missing" },
    { code: "no_supported_path_extensions" },
    { code: "path_entry_relative", entry_index: 0 },
    { code: "path_entry_non_local", entry_index: 0 },
    { code: "path_entry_invalid", entry_index: 0 },
    { code: "path_entry_not_found", entry_index: 0 },
    { code: "path_entry_not_directory", entry_index: 0 },
    { code: "path_entry_reparse_point", entry_index: 0 },
    { code: "path_entry_unreadable", entry_index: 0 },
    { code: "explicit_location_relative", location_index: 0 },
    { code: "explicit_location_non_local", location_index: 0 },
    { code: "explicit_location_invalid", location_index: 0 },
    { code: "explicit_location_not_found", location_index: 0 },
    { code: "explicit_location_reparse_point", location_index: 0 },
    { code: "explicit_location_unreadable", location_index: 0 },
    { code: "explicit_file_not_regular", location_index: 0 },
    { code: "explicit_file_unsupported_name", location_index: 0 },
    { code: "explicit_file_unsupported_extension", location_index: 0, tool: "codex" },
    {
      code: "duplicate_location",
      source: { source: "explicit_location", index: 1 },
      related: { source: "path_entry", index: 0 },
    },
    {
      code: "candidate_not_regular_file",
      tool: "codex",
      extension: ".exe",
      source: { source: "path_entry", index: 0 },
    },
    {
      code: "candidate_reparse_point",
      tool: "codex",
      extension: ".exe",
      source: { source: "path_entry", index: 0 },
    },
    {
      code: "candidate_unreadable",
      tool: "codex",
      extension: ".exe",
      source: { source: "path_entry", index: 0 },
    },
  ];
  assertEqual(DIAGNOSTIC_CODES.length, diagnostics.length, "catálogo completo de diagnósticos");
  assertEqual(
    diagnostics.map((diagnostic) => diagnostic.code).join(","),
    DIAGNOSTIC_CODES.join(","),
    "códigos de diagnóstico en el mismo orden",
  );
  for (const diagnostic of diagnostics) {
    const description = describeDiagnostic(diagnostic);
    assert(description.length > 20, `descripción no vacía para ${diagnostic.code}`);
    assert(!description.includes("\\") && !description.includes("C:"), `sin rutas para ${diagnostic.code}`);
  }

  const errorSamples: Record<string, unknown> = {
    too_many_path_entries: { code: "too_many_path_entries", supplied: 300, max: 256 },
    too_many_explicit_locations: { code: "too_many_explicit_locations", supplied: 65, max: 64 },
    too_many_path_ext_entries: { code: "too_many_path_ext_entries", supplied: 65, max: 64 },
    explicit_location_limit_reached: { code: "explicit_location_limit_reached", supplied: 65, max: 64 },
    native_location_picker_unavailable: { code: "native_location_picker_unavailable" },
    native_location_picker_failed: { code: "native_location_picker_failed" },
    discovery_task_failed: { code: "discovery_task_failed" },
    native_bridge_unavailable: { code: "native_bridge_unavailable" },
  };
  for (const [code, sample] of Object.entries(errorSamples)) {
    const message = describeCliDiscoveryError(sample, "respaldo");
    assert(message !== "respaldo" && message.length > 15, `mensaje estático para ${code}`);
  }
  assertEqual(
    describeCliDiscoveryError(new CliDiscoveryHostError("discovery_task_failed"), "respaldo"),
    "La detección local se interrumpió de forma inesperada. Vuelve a intentarlo.",
    "error del anfitrión traducido",
  );
  assertEqual(
    describeCliDiscoveryError(PRIVATE_SENTINELS[0], "respaldo estático"),
    "respaldo estático",
    "un texto crudo usa el respaldo sin mostrarse",
  );
  assertEqual(
    describeCliDiscoveryError({ code: "too_many_path_entries", supplied: 2, max: 1, path: "x" }, "respaldo estático"),
    "respaldo estático",
    "un error con campos extra usa el respaldo",
  );
}

async function testBusyStateAndUnmountRelease(): Promise<void> {
  const rootElement = document.getElementById("root");
  assert(rootElement, "debe existir #root");
  rootElement.innerHTML = "";
  const root = createRoot(rootElement);
  const pending: { resolve: ((report: DiscoveryReport) => void) | null } = { resolve: null };
  let discoverCalls = 0;
  let releaseCalls = 0;
  root.render(
    <CliDiscoveryPanel
      onDiscoverCliTools={() => {
        discoverCalls += 1;
        return new Promise<DiscoveryReport>((resolve) => {
          pending.resolve = resolve;
        });
      }}
      onChooseCliLocations={() => ({ count: 0 })}
      onClearCliLocations={() => ({ count: 0 })}
      onRelease={() => {
        releaseCalls += 1;
      }}
    />,
  );
  const panel = await waitFor(() => panelElement(), "panel aislado");
  try {
    const detect = await waitFor(() => buttonByText("Detectar con PATH", panel), "botón detectar aislado");
    detect.click();
    await waitFor(
      () =>
        panel.getAttribute("aria-busy") === "true" &&
        buttonByText("Detectando…", panel)?.disabled === true,
      "estado ocupado accesible durante la detección",
    );
    assertEqual(discoverCalls, 1, "solo una detección en curso");
    const addFolder = buttonByText("Añadir carpeta…", panel);
    assert(addFolder?.disabled, "las demás acciones se deshabilitan durante la detección");
    assert(
      normalize(panel.querySelector('[role="status"]')?.textContent).includes(
        "Detección local en curso",
      ),
      "la región de estado anuncia el trabajo en curso",
    );
    detect.click();
    await tick(10);
    assertEqual(discoverCalls, 1, "un clic en el botón deshabilitado no duplica la detección");

    pending.resolve?.(createInitialReport());
    await waitFor(() => buttonByText("Refrescar detección", panel), "fin de la primera detección");
    assertEqual(panel.getAttribute("aria-busy"), "false", "el panel deja de estar ocupado");
    assert(
      normalize(panel.querySelector('[role="status"]')?.textContent).includes("Detección completada"),
      "estado anunciado al completar",
    );

    await clickButton("Refrescar detección", panel);
    await waitFor(() => panel.getAttribute("aria-busy") === "true", "segundo trabajo pendiente");
    assertEqual(discoverCalls, 2, "segunda detección iniciada");
    root.unmount();
    await tick(20);
    assertEqual(releaseCalls, 1, "el desmontaje libera el estado del backend");
    pending.resolve?.(createRefreshedReport());
    await tick(30);
    rootElement.innerHTML = "";
  } catch (error) {
    try {
      root.unmount();
    } catch {
      // El root ya podría estar desmontado.
    }
    rootElement.innerHTML = "";
    throw error;
  }
}

async function runTest(name: string, test: () => void | Promise<void>): Promise<void> {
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
  await runTest("Configuración accesible y sin detección automática", testConfigurationEntryAndNoAutomaticDiscovery);
  await runTest("Detección explícita, proveedores, orígenes, clases y refresco", testExplicitDetectionAndRefresh);
  await runTest("Selector nativo, conteos, cancelación y limpieza", testNativePickerCountsAndCancellation);
  await runTest("Errores estáticos y rechazo de respuestas hostiles", testStaticErrorsAndHostilePayloads);
  await runTest("Contrato TypeScript, validadores y textos seguros", testContractAndFormatting);
  await runTest("Estado ocupado accesible y liberación al desmontar", testBusyStateAndUnmountRelease);

  const encoded = btoa(
    Array.from(new TextEncoder().encode(JSON.stringify(results)))
      .map((byte) => String.fromCharCode(byte))
      .join(""),
  );
  const output = document.getElementById("test-results");
  if (output) output.textContent = encoded;
}

void main();
