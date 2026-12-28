import { createRoot, type Root } from "react-dom/client";
import App from "../../src/App";
import {
  CatalogContractError,
  CatalogHostError,
  interactionBlocksReview,
  parseCatalogError,
  replayBlocksReview,
  validateCatalogReference,
  validateCatalogReferences,
  validateProject,
  validateProjectPage,
  validateReferencePage,
  validateRegistration,
  validateUnlinkReceipt,
} from "../../src/features/catalog";
import { idleReplayState } from "../../src/lib/replay";
import "../../src/styles.css";
import { createExportResult, createV03Session } from "../incident-integration-ui/fixtures";
import { makePlanPayload } from "../repro-integration-ui/fixtures";
import {
  PRIVATE_SENTINELS,
  createCatalogBackend,
  createPage,
  createProject,
  createReference,
  defaultProjects,
  defaultReferences,
} from "./fixtures";

interface TestResults {
  passed: number;
  failed: number;
  errors: string[];
  completed: string[];
}

interface InvokeCall {
  command: string;
  args: any;
}

const w = window as any;
const results: TestResults = { passed: 0, failed: 0, errors: [], completed: [] };

function assert(condition: unknown, message: string): asserts condition {
  if (!condition) throw new Error(message);
}

function must<T>(value: T | null | undefined, message: string): T {
  if (value === null || value === undefined) throw new Error(message);
  return value;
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

function clone<T>(value: T): T {
  return JSON.parse(JSON.stringify(value)) as T;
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

function interactionReplayState(phase: "active" | "paused" | "stopping" | "stopped") {
  return { ...idleReplayState(), phase };
}

function calls(command?: string): InvokeCall[] {
  const all: InvokeCall[] = w.__TRACE_CALLS__ ?? [];
  return command ? all.filter((call) => call.command === command) : all;
}

function resetMock(config: Record<string, any> = {}): void {
  w.__TRACE_CALLS__ = [];
  w.__TRACE_MOCK__ = { ...config, pngDataUrl: PNG_DATA_URL };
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

function interactionState(phase: string) {
  return {
    phase,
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
  };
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
      const visible = normalize(document.querySelector(".trace-catalog")?.textContent).slice(0, 600);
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

function assertNoPrivateSentinels(text: string, context: string): void {
  for (const sentinel of PRIVATE_SENTINELS) {
    assert(!text.includes(sentinel), `${context}: no debe aparecer el marcador privado ${sentinel}`);
  }
  assert(!text.includes("C:\\"), `${context}: no debe aparecer una ruta con unidad Windows`);
  assert(!text.includes("\\\\"), `${context}: no debe aparecer una ruta UNC o escapada`);
}

function assertOnlyKeys(args: unknown, expectedKeys: string[], context: string): void {
  assert(
    typeof args === "object" && args !== null && !Array.isArray(args),
    `${context}: los argumentos deben ser un objeto`,
  );
  assertEqual(Object.keys(args as Record<string, unknown>).sort(), [...expectedKeys].sort(), context);
}

function buttonByText(text: string, scope: ParentNode = document): HTMLButtonElement | null {
  return (
    Array.from(scope.querySelectorAll("button")).find((button) =>
      normalize(button.textContent).includes(text),
    ) ?? null
  );
}

async function clickButton(text: string, scope: ParentNode = document): Promise<void> {
  const button = await waitFor(() => {
    const found = buttonByText(text, scope);
    return found && !found.disabled ? found : null;
  }, `botón habilitado «${text}»`);
  button.click();
  await tick(20);
}

function setNativeValue(
  element: HTMLInputElement | HTMLTextAreaElement | HTMLSelectElement,
  value: string,
): void {
  const prototype =
    element instanceof HTMLTextAreaElement
      ? HTMLTextAreaElement.prototype
      : element instanceof HTMLSelectElement
        ? HTMLSelectElement.prototype
        : HTMLInputElement.prototype;
  const setter = Object.getOwnPropertyDescriptor(prototype, "value")?.set;
  assert(setter, "setter nativo de valor");
  setter.call(element, value);
  element.dispatchEvent(new Event("input", { bubbles: true }));
  element.dispatchEvent(new Event("change", { bubbles: true }));
}

function navButton(text: string): HTMLButtonElement | null {
  return (
    Array.from(document.querySelectorAll<HTMLButtonElement>(".app-nav__item")).find((item) =>
      normalize(item.textContent).includes(text),
    ) ?? null
  );
}

async function clickNav(text: string): Promise<void> {
  const nav = await waitFor(() => navButton(text), `navegación «${text}»`);
  nav.click();
  await tick(20);
}

async function mountApp(config: Record<string, any>): Promise<{ root: Root; rootElement: HTMLElement }> {
  resetMock(config);
  const rootElement = document.getElementById("root");
  assert(rootElement, "debe existir #root");
  rootElement.innerHTML = "";
  const root = createRoot(rootElement);
  root.render(<App />);
  await waitFor(
    () => calls().some((call) => call.command === "list_windows"),
    "montaje inicial de App",
  );
  await tick(30);
  return { root, rootElement };
}

async function unmountApp(root: Root, rootElement: HTMLElement): Promise<void> {
  root.unmount();
  await tick(40);
  rootElement.innerHTML = "";
}

async function waitForCatalogIdle(page?: HTMLElement | null): Promise<HTMLElement> {
  return waitFor(() => {
    const current = page ?? document.querySelector<HTMLElement>(".trace-catalog");
    return current && current.isConnected && current.getAttribute("aria-busy") === "false"
      ? current
      : null;
  }, "catálogo ocioso");
}

async function openProjects(): Promise<HTMLElement> {
  await clickNav("Proyectos");
  const page = await waitFor(
    () => document.querySelector<HTMLElement>(".trace-catalog"),
    "página de Proyectos",
  );
  await waitFor(() => page.querySelector(".trace-catalog__project"), "proyectos cargados");
  return waitForCatalogIdle(page);
}

function projectCard(page: ParentNode, name: string): HTMLElement | null {
  return (
    Array.from(page.querySelectorAll<HTMLElement>(".trace-catalog__project")).find(
      (card) => normalize(card.querySelector(".trace-catalog__project-name")?.textContent) === name,
    ) ?? null
  );
}

function referenceCard(page: ParentNode, id: number): HTMLElement | null {
  return page.querySelector<HTMLElement>(`.trace-catalog__reference[data-reference-id="${id}"]`);
}

function liveText(page: ParentNode): string {
  return normalize(page.querySelector(".trace-catalog__live")?.textContent);
}

function alertText(page: ParentNode): string {
  return normalize(page.querySelector('[role="alert"]')?.textContent);
}

async function waitForReferences(page: HTMLElement, count: number): Promise<void> {
  await waitFor(
    () =>
      page.querySelectorAll(".trace-catalog__reference").length === count &&
      page.getAttribute("aria-busy") === "false",
    `referencias visibles (${count})`,
  );
}

function incidentRoot(): HTMLElement {
  const root = document.querySelector<HTMLElement>(".trace-incident-export");
  assert(root, "sección de exportación de incidente visible");
  return root;
}

async function exportCatalogIncident(captureId: string): Promise<void> {
  const row = incidentRoot().querySelector<HTMLElement>(
    `li[data-screenshot-id="${captureId}"]`,
  );
  assert(row, `fila de captura ${captureId} para exportar`);
  const checkbox = row.querySelector<HTMLInputElement>('input[type="checkbox"]');
  assert(checkbox && !checkbox.disabled, `checkbox de captura ${captureId}`);
  if (!checkbox.checked) checkbox.click();
  await tick(20);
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

async function testNavigationSearchPaginationAndReferenceFilters(): Promise<void> {
  const backend = createCatalogBackend();
  const { root, rootElement } = await mountApp({
    backend,
    interactionState: interactionState("idle"),
  });
  try {
    const nav = await waitFor(() => navButton("Proyectos"), "entrada Proyectos en navegación");
    assert(normalize(nav.textContent).includes("Catálogo QA local y referencias"), "descripción de Proyectos");
    const topbarCrumb = buttonByText("Proyectos", document.querySelector(".topbar")!);
    assert(topbarCrumb, "debe existir acceso a Proyectos en la barra superior");

    const page = await openProjects();
    await waitForReferences(page, 3);
    assertEqual(nav.getAttribute("aria-current"), "page", "Proyectos activo en navegación");
    assertEqual(topbarCrumb.getAttribute("aria-current"), "page", "migas de Proyectos activas");
    assert(
      normalize(page.querySelector("h1")?.textContent).includes("Proyectos y referencias"),
      "título visible de la pantalla de Proyectos",
    );
    const intro = normalize(page.querySelector(".trace-catalog__hero")?.textContent);
    for (const phrase of [
      "La base SQLite vive en los datos locales de la aplicación",
      "las rutas privadas solo existen en el backend",
      "no escanea directorios",
      "ni comprueba integridad automáticamente",
    ]) {
      assert(intro.includes(phrase), `la portada debe indicar «${phrase}»`);
    }

    const searchCalls = calls("search_catalog_projects");
    assert(searchCalls.length >= 1, "la carga inicial consulta proyectos");
    const firstSearch = searchCalls[0];
    assertOnlyKeys(firstSearch.args, ["search"], "argumentos de búsqueda de proyectos");
    assertEqual(
      firstSearch.args.search,
      { text: null, status: "active", page: 1, page_size: 5 },
      "búsqueda inicial activa y paginada",
    );

    const firstReferenceCall = calls("list_catalog_references")[0];
    assert(firstReferenceCall, "la carga inicial consulta referencias del proyecto seleccionado");
    assertOnlyKeys(firstReferenceCall.args, ["search"], "argumentos de listado de referencias");
    assertEqual(
      firstReferenceCall.args.search,
      { project_id: 1, text: null, state: "all", page: 1, page_size: 5 },
      "listado inicial de referencias",
    );

    assertEqual(calls("verify_catalog_reference").length, 0, "no verifica referencias al entrar");
    assertEqual(calls("verify_catalog_project_references").length, 0, "no verifica proyecto al entrar");
    assertEqual(calls("verify_all_catalog_references").length, 0, "no verifica todo al entrar");
    assertEqual(calls("choose_and_register_catalog_session").length, 0, "no abre selector de sesión al entrar");
    assertEqual(calls("choose_and_register_catalog_incident").length, 0, "no abre selector de exportado al entrar");
    assertEqual(calls("open_catalog_reference_in_review").length, 0, "no abre revisión al entrar");

    const projectsPanel = must(page.querySelector<HTMLElement>(".trace-catalog__projects-panel"), "panel de proyectos");
    assertEqual(projectsPanel.querySelectorAll(".trace-catalog__project").length, 5, "cinco proyectos en la primera página");
    assert(normalize(projectsPanel.textContent).includes("6 en total"), "contador de proyectos activos");
    assert(
      normalize(projectsPanel.querySelector(".trace-catalog__pager")?.textContent).includes("Página 1 de 2"),
      "paginación de proyectos en página 1 de 2",
    );

    const reference101 = must(referenceCard(page, 101), "referencia verificada 101");
    const reference102 = must(referenceCard(page, 102), "referencia ausente 102");
    const reference103 = must(referenceCard(page, 103), "referencia modificada 103");
    for (const phrase of ["Sesión validada", "Contrato v0.3", "TRACE-20261224-101530", "Verificada"]) {
      assert(normalize(reference101.textContent).includes(phrase), `referencia verificada debe mostrar «${phrase}»`);
    }
    const open101 = buttonByText("Abrir en revisión", reference101);
    assert(open101 && !open101.disabled, "una sesión verificada permite abrir en revisión");
    for (const phrase of ["Ausente", "missing_root", "Sesión validada", "Contrato v0.2"]) {
      assert(normalize(reference102.textContent).includes(phrase), `referencia ausente debe mostrar «${phrase}»`);
    }
    const open102 = buttonByText("Abrir en revisión", reference102);
    assert(open102 && open102.disabled, "una sesión ausente no se abre en revisión");
    for (const phrase of ["Incidente exportado", "Modificada", "manifest_digest_mismatch", "2 entradas"]) {
      assert(normalize(reference103.textContent).includes(phrase), `referencia modificada debe mostrar «${phrase}»`);
    }
    assert(
      !buttonByText("Abrir en revisión", reference103),
      "un paquete exportado no ofrece apertura en revisión",
    );
    assertNoPrivateSentinels(document.body.textContent ?? "", "vista inicial de catálogo");
    assertNoPrivateSentinels(JSON.stringify(calls()), "llamadas iniciales del catálogo");

    const nextProjects = must(
      projectsPanel.querySelector<HTMLButtonElement>('button[aria-label="Página siguiente de proyectos"]'),
      "botón de página siguiente de proyectos",
    );
    assert(!nextProjects.disabled, "siguiente página de proyectos habilitado");
    nextProjects.click();
    await waitFor(
      () => calls("search_catalog_projects").some((call) => call.args?.search?.page === 2),
      "solicitud de página 2 de proyectos",
    );
    await waitForCatalogIdle(page);
    await waitFor(
      () => normalize(projectsPanel.querySelector(".trace-catalog__pager")?.textContent).includes("Página 2 de 2"),
      "indicador de página 2 de 2",
    );
    assertEqual(projectsPanel.querySelectorAll(".trace-catalog__project").length, 1, "un proyecto activo en la página 2");
    assert(projectCard(page, "Seguridad QA"), "Seguridad QA ocupa la página 2 de activos");

    const statusSelect = must(
      page.querySelector<HTMLSelectElement>('select[name="project-status"]'),
      "selector de estado de proyectos",
    );
    setNativeValue(statusSelect, "archived");
    await waitFor(
      () => calls("search_catalog_projects").some((call) => call.args?.search?.status === "archived"),
      "filtro de proyectos archivados",
    );
    await waitForCatalogIdle(page);
    const portalCard = await waitFor(() => projectCard(page, "Portal antiguo"), "proyecto archivado listado");
    await waitFor(() => referenceCard(page, 104), "referencia del proyecto archivado");
    await waitForCatalogIdle(page);
    assert(buttonByText("Restaurar", portalCard), "proyecto archivado ofrece Restaurar");
    assert(buttonByText("Editar", portalCard)?.disabled, "proyecto archivado no permite Editar");
    assert(
      buttonByText("Registrar sesión v0.2/v0.3", page)?.disabled,
      "proyecto archivado no permite registrar sesiones",
    );
    assert(
      buttonByText("Registrar paquete exportado", page)?.disabled,
      "proyecto archivado no permite registrar exportados",
    );
    assert(
      normalize(page.querySelector(".trace-catalog__references-panel")?.textContent).includes(
        "Puedes comprobar y desvincular sus referencias",
      ),
      "nota de proyecto archivado",
    );

    setNativeValue(statusSelect, "active");
    await waitFor(
      () =>
        calls("search_catalog_projects").filter(
          (call) => call.args?.search?.status === "active" && call.args.search.page === 1,
        ).length >= 2,
      "vuelta a proyectos activos",
    );
    await waitForCatalogIdle(page);
    await waitFor(() => referenceCard(page, 101), "referencias de Checkout al volver a activos");
    await waitForCatalogIdle(page);

    const projectSearchInput = must(
      page.querySelector<HTMLInputElement>('input[name="project-search"]'),
      "campo de búsqueda de proyectos",
    );
    setNativeValue(projectSearchInput, "checkout");
    const projectsForm = must(
      page.querySelector<HTMLFormElement>(".trace-catalog__projects-panel form"),
      "formulario de búsqueda de proyectos",
    );
    await clickButton("Buscar", projectsForm);
    await waitFor(
      () =>
        calls("search_catalog_projects").some(
          (call) =>
            call.args?.search?.text === "checkout" &&
            call.args.search.status === "active" &&
            call.args.search.page === 1,
        ),
      "búsqueda por texto de proyectos",
    );
    await waitForCatalogIdle(page);
    await waitFor(
      () =>
        projectsPanel.querySelectorAll(".trace-catalog__project").length === 1 &&
        projectCard(page, "Checkout QA"),
      "resultado filtrado de proyectos",
    );
    await waitFor(() => referenceCard(page, 101), "referencias de Checkout tras buscar");
    await waitForCatalogIdle(page);

    setNativeValue(statusSelect, "all");
    await waitFor(
      () =>
        calls("search_catalog_projects").some(
          (call) =>
            call.args?.search?.text === "checkout" &&
            call.args.search.status === "all" &&
            call.args.search.page === 1,
        ),
      "filtro Todos los proyectos",
    );
    await waitForCatalogIdle(page);

    const referenceStateSelect = must(
      page.querySelector<HTMLSelectElement>('select[name="reference-state"]'),
      "selector de integridad de referencias",
    );
    setNativeValue(referenceStateSelect, "modified");
    await waitFor(
      () =>
        calls("list_catalog_references").some(
          (call) =>
            call.args?.search?.project_id === 1 && call.args.search.state === "modified",
        ),
      "filtro de referencias modificadas",
    );
    await waitFor(
      () =>
        page.querySelectorAll(".trace-catalog__reference").length === 1 &&
        referenceCard(page, 103) &&
        page.getAttribute("aria-busy") === "false",
      "solo la referencia modificada",
    );

    const referenceSearchInput = must(
      page.querySelector<HTMLInputElement>('input[name="reference-search"]'),
      "campo de búsqueda de referencias",
    );
    setNativeValue(referenceSearchInput, "TRACE-2026");
    const referencesForm = must(
      page.querySelector<HTMLFormElement>(".trace-catalog__references-panel form"),
      "formulario de filtros de referencias",
    );
    await clickButton("Filtrar", referencesForm);
    await waitFor(
      () =>
        calls("list_catalog_references").some(
          (call) =>
            call.args?.search?.text === "TRACE-2026" &&
            call.args.search.state === "modified" &&
            call.args.search.project_id === 1,
        ),
      "filtro combinado de referencias",
    );
    await waitFor(
      () =>
        page.getAttribute("aria-busy") === "false" &&
        normalize(page.querySelector(".trace-catalog__references-panel")?.textContent).includes(
          "No hay referencias que coincidan con los filtros",
        ),
      "estado vacío tras filtrar referencias",
    );
    await clickButton("Limpiar", page.querySelector(".trace-catalog__references-panel")!);
    await waitFor(
      () =>
        calls("list_catalog_references").some(
          (call) =>
            call.args?.search?.text === null &&
            call.args.search.state === "all" &&
            call.args.search.project_id === 1,
        ),
      "limpieza de filtros de referencias",
    );
    await waitForReferences(page, 3);
    for (const call of calls("list_catalog_references")) {
      assertOnlyKeys(call.args, ["search"], "listado de referencias sin rutas");
    }
    assertNoPrivateSentinels(document.body.textContent ?? "", "catálogo tras filtros");
  } finally {
    await unmountApp(root, rootElement);
  }
}

async function testCreateEditArchiveRestoreAndSafeErrors(): Promise<void> {
  const backend = createCatalogBackend();
  const { root, rootElement } = await mountApp({
    backend,
    interactionState: interactionState("idle"),
  });
  try {
    const page = await openProjects();
    await waitForReferences(page, 3);

    const setField = (name: string, value: string) => {
      setNativeValue(
        must(page.querySelector<HTMLInputElement>(`input[name="${name}"]`), `campo ${name}`),
        value,
      );
    };
    setField("name", "Pago móvil QA");
    setField("description", "Flujo sintético de pago móvil");
    setField("environment", "iOS 18 QA");
    setField("version", "5.1.0");
    await clickButton("Crear proyecto", page.querySelector(".trace-catalog__form")!);

    await waitFor(() => calls("create_catalog_project").length === 1, "alta de proyecto");
    const createCall = calls("create_catalog_project")[0];
    assertOnlyKeys(createCall.args, ["input"], "alta de proyecto sin rutas");
    assertEqual(
      createCall.args.input,
      {
        name: "Pago móvil QA",
        description: "Flujo sintético de pago móvil",
        environment: "iOS 18 QA",
        version: "5.1.0",
      },
      "entrada de alta de proyecto",
    );
    const createdCard = await waitFor(() => projectCard(page, "Pago móvil QA"), "tarjeta del proyecto creado");
    await waitForCatalogIdle(page);
    assert(normalize(createdCard.textContent).includes("iOS 18 QA"), "entorno creado visible");
    assert(normalize(createdCard.textContent).includes("5.1.0"), "versión creada visible");
    assert(normalize(liveText(page)).includes("Proyecto «Pago móvil QA» creado"), "aviso de alta");
    assert(
      normalize(page.querySelector(".trace-catalog__selected-summary")?.textContent).includes("Pago móvil QA"),
      "el proyecto creado queda seleccionado",
    );
    assert(normalize(createdCard.textContent).includes("Flujo sintético de pago móvil"), "descripción creada visible");

    await clickButton("Editar", must(projectCard(page, "Pago móvil QA"), "tarjeta fresca del proyecto creado"));
    await waitFor(
      () =>
        normalize(
          page.querySelector(".trace-catalog__form")?.closest(".trace-catalog__card")?.querySelector("h2")
            ?.textContent,
        ) === "Editar proyecto",
      "formulario en modo edición",
    );
    assertEqual(
      must(page.querySelector<HTMLInputElement>('input[name="name"]'), "nombre en edición").value,
      "Pago móvil QA",
      "nombre precargado",
    );
    setField("description", "Flujo sintético editado");
    setField("environment", "Android 15 QA");
    setField("version", "5.1.1");
    await clickButton("Guardar cambios", page.querySelector(".trace-catalog__form")!);
    await waitFor(() => calls("update_catalog_project").length === 1, "edición de proyecto");
    const updateCall = calls("update_catalog_project")[0];
    assertOnlyKeys(updateCall.args, ["projectId", "input"], "edición de proyecto sin rutas");
    assertEqual(updateCall.args.projectId, 8, "id del proyecto editado");
    assertEqual(
      updateCall.args.input,
      {
        name: "Pago móvil QA",
        description: "Flujo sintético editado",
        environment: "Android 15 QA",
        version: "5.1.1",
      },
      "entrada de edición",
    );
    await waitForCatalogIdle(page);
    const editedCard = must(projectCard(page, "Pago móvil QA"), "tarjeta tras editar");
    for (const phrase of ["Android 15 QA", "5.1.1", "Flujo sintético editado"]) {
      assert(normalize(editedCard.textContent).includes(phrase), `proyecto editado debe mostrar «${phrase}»`);
    }
    assert(normalize(liveText(page)).includes("actualizado"), "aviso de edición");

    await clickButton("Archivar", must(projectCard(page, "Pago móvil QA"), "tarjeta fresca tras editar"));
    await waitFor(() => calls("archive_catalog_project").length === 1, "archivo de proyecto");
    const archiveCall = calls("archive_catalog_project")[0];
    assertOnlyKeys(archiveCall.args, ["projectId"], "archivo solo envía id");
    assertEqual(archiveCall.args.projectId, 8, "id archivado");
    await waitForCatalogIdle(page);
    await waitFor(() => !projectCard(page, "Pago móvil QA"), "el proyecto archivado sale de activos");
    assert(normalize(liveText(page)).includes("archivado. Sus referencias se conservan"), "aviso de archivo");

    const statusSelect = must(
      page.querySelector<HTMLSelectElement>('select[name="project-status"]'),
      "selector de estado de proyectos",
    );
    setNativeValue(statusSelect, "archived");
    await waitFor(
      () => calls("search_catalog_projects").some((call) => call.args?.search?.status === "archived"),
      "filtro de proyectos archivados",
    );
    await waitForCatalogIdle(page);
    const archivedCard = await waitFor(() => projectCard(page, "Pago móvil QA"), "proyecto archivado listado");
    assert(buttonByText("Restaurar", archivedCard), "acción Restaurar visible");
    assert(buttonByText("Editar", archivedCard)?.disabled, "Editar deshabilitado en archivado");
    assert(buttonByText("Registrar paquete exportado", page)?.disabled, "registro deshabilitado en archivado");

    await clickButton("Restaurar", archivedCard);
    await waitFor(() => calls("unarchive_catalog_project").length === 1, "restauración de proyecto");
    const unarchiveCall = calls("unarchive_catalog_project")[0];
    assertOnlyKeys(unarchiveCall.args, ["projectId"], "restauración solo envía id");
    assertEqual(unarchiveCall.args.projectId, 8, "id restaurado");
    await waitForCatalogIdle(page);
    await waitFor(() => !projectCard(page, "Pago móvil QA"), "el proyecto restaurado sale de archivados");
    assert(normalize(liveText(page)).includes("restaurado y editable"), "aviso de restauración");

    setNativeValue(statusSelect, "active");
    await waitFor(
      () =>
        calls("search_catalog_projects").filter((call) => call.args?.search?.status === "active").length >= 2,
      "vuelta a proyectos activos",
    );
    await waitForCatalogIdle(page);
    const restoredCard = await waitFor(() => projectCard(page, "Pago móvil QA"), "proyecto restaurado en activos");
    assert(!buttonByText("Editar", restoredCard)?.disabled, "Editar habilitado tras restaurar");

    const checkoutCard = must(projectCard(page, "Checkout QA"), "tarjeta Checkout QA");
    await clickButton("Editar", checkoutCard);
    await backend.handle("archive_catalog_project", { projectId: 1 });
    setField("version", "2.4.99");
    await clickButton("Guardar cambios", page.querySelector(".trace-catalog__form")!);
    await waitFor(() => calls("update_catalog_project").length === 2, "intento de edición sobre archivado");
    await waitFor(
      () => alertText(page).includes("project_archived"),
      "error seguro project_archived",
    );
    const alert = alertText(page);
    assert(alert.includes("El proyecto está archivado. Restáuralo para editarlo o registrar paquetes"), "mensaje de archivado");
    assert(alert.includes("puedes seguir comprobando y desvinculando referencias"), "guía de acciones en archivado");
    assertNoPrivateSentinels(alert, "alerta project_archived");
    await clickButton("Restaurar proyecto", must(page.querySelector('[role="alert"]'), "alerta"));
    await waitFor(
      () => calls("unarchive_catalog_project").some((call) => call.args?.projectId === 1),
      "restaurar desde el error project_archived",
    );
    await waitForCatalogIdle(page);
    await waitFor(
      () => !page.querySelector('[role="alert"]') && projectCard(page, "Checkout QA"),
      "proyecto restaurado y alerta limpia",
    );
    assertNoPrivateSentinels(document.body.textContent ?? "", "gestión de proyectos");
  } finally {
    await unmountApp(root, rootElement);
  }
}

async function testRegistrationDedupAndIntegrityStates(): Promise<void> {
  const backend = createCatalogBackend();
  const { root, rootElement } = await mountApp({
    backend,
    interactionState: interactionState("idle"),
  });
  try {
    const page = await openProjects();
    await waitForReferences(page, 3);

    backend.queue("session", { deduplicated: false });
    await clickButton("Registrar sesión v0.2/v0.3", page.querySelector(".trace-catalog__references-panel")!);
    await waitFor(() => calls("choose_and_register_catalog_session").length === 1, "registro de sesión");
    const sessionCall = calls("choose_and_register_catalog_session")[0];
    assertOnlyKeys(sessionCall.args, ["projectId"], "registro de sesión solo envía projectId");
    assertEqual(sessionCall.args.projectId, 1, "proyecto de la sesión");
    await waitForReferences(page, 4);
    await waitFor(
      () => liveText(page).includes("Se registró y validó la sesión validada TRACE-REG-105"),
      "aviso de registro de sesión",
    );
    const registered = must(referenceCard(page, 105), "nueva referencia registrada");
    assert(normalize(registered.textContent).includes("TRACE-REG-105"), "sesión registrada visible");
    assertEqual(registered.dataset.referenceState, "verified", "referencia nueva verificada");
    assertEqual(
      backend.snapshot().projects.find((project) => project.id === 1)?.reference_count,
      4,
      "contador de referencias actualizado tras alta",
    );

    backend.queue("incident", { deduplicated: true });
    await clickButton("Registrar paquete exportado", page.querySelector(".trace-catalog__references-panel")!);
    await waitFor(() => calls("choose_and_register_catalog_incident").length === 1, "registro de exportado");
    const incidentCall = calls("choose_and_register_catalog_incident")[0];
    assertOnlyKeys(incidentCall.args, ["projectId"], "registro de exportado solo envía projectId");
    assertEqual(incidentCall.args.projectId, 1, "proyecto del exportado");
    await waitFor(
      () => liveText(page).includes("El paquete ya estaba vinculado a este proyecto"),
      "aviso de deduplicación",
    );
    assert(liveText(page).includes("reutilizó la referencia existente (deduplicada)"), "detalle de deduplicación");
    await waitForReferences(page, 4);
    assertEqual(
      backend.snapshot().references.filter((reference) => reference.project_id === 1).length,
      4,
      "la deduplicación no crea una fila nueva",
    );

    backend.queue("session", { cancel: true });
    await clickButton("Registrar sesión v0.2/v0.3", page.querySelector(".trace-catalog__references-panel")!);
    await waitFor(
      () => liveText(page).includes("Selección cancelada; no se registró ningún paquete."),
      "cancelación del selector",
    );
    assertEqual(
      backend.snapshot().references.filter((reference) => reference.project_id === 1).length,
      4,
      "cancelar no registra referencias",
    );

    backend.queue("session", {
      error: {
        code: "path_already_linked",
        message: "la ruta ya está vinculada a otra referencia del mismo proyecto",
      },
    });
    await clickButton("Registrar sesión v0.2/v0.3", page.querySelector(".trace-catalog__references-panel")!);
    await waitFor(() => alertText(page).includes("path_already_linked"), "error path_already_linked");
    assert(
      alertText(page).includes("Desvincula primero la referencia anterior antes de volver a registrarla"),
      "mensaje seguro de ruta ya vinculada",
    );
    assertNoPrivateSentinels(alertText(page), "alerta path_already_linked");
    await waitForCatalogIdle(page);

    assertEqual(calls("verify_catalog_reference").length, 0, "registrar no verifica automáticamente");
    assertEqual(calls("verify_catalog_project_references").length, 0, "registrar no verifica el proyecto");
    assertEqual(calls("verify_all_catalog_references").length, 0, "registrar no verifica todo");

    backend.setReferenceState(102, "verified", null);
    const reference102 = must(referenceCard(page, 102), "referencia 102");
    await clickButton("Comprobar", reference102);
    await waitFor(() => calls("verify_catalog_reference").length === 1, "comprobación de una referencia");
    const verifyCall = calls("verify_catalog_reference")[0];
    assertOnlyKeys(verifyCall.args, ["referenceId"], "comprobación de referencia solo envía id");
    assertEqual(verifyCall.args.referenceId, 102, "id de referencia comprobada");
    await waitFor(
      () =>
        referenceCard(page, 102)?.dataset.referenceState === "verified" &&
        page.getAttribute("aria-busy") === "false",
      "referencia 102 actualizada a verificada",
    );
    assert(
      normalize(referenceCard(page, 102)?.textContent).includes("Integridad verificada"),
      "estado verificado visible tras comprobar",
    );
    assert(liveText(page).includes("Integridad comprobada: TRACE-20261223-090000 · Verificada"), "aviso de comprobación");

    backend.setReferenceState(101, "missing", "missing_root");
    backend.setReferenceState(103, "modified", "manifest_digest_mismatch");
    await clickButton("Comprobar proyecto", page.querySelector(".trace-catalog__references-panel")!);
    await waitFor(() => calls("verify_catalog_project_references").length === 1, "comprobación de proyecto");
    assertOnlyKeys(
      calls("verify_catalog_project_references")[0].args,
      ["projectId"],
      "comprobación de proyecto solo envía projectId",
    );
    await waitFor(
      () =>
        referenceCard(page, 101)?.dataset.referenceState === "missing" &&
        referenceCard(page, 103)?.dataset.referenceState === "modified" &&
        page.getAttribute("aria-busy") === "false",
      "estados de integridad actualizados en lote",
    );
    assert(
      liveText(page).includes("Proyecto comprobado: 4 referencias · 2 verificadas · 1 ausente · 1 modificada."),
      "resumen de comprobación de proyecto",
    );
    assert(normalize(referenceCard(page, 101)?.textContent).includes("missing_root"), "motivo de ausencia visible");
    assert(
      normalize(referenceCard(page, 103)?.textContent).includes("manifest_digest_mismatch"),
      "motivo de modificación visible",
    );

    backend.setReferenceState(101, "verified", null);
    backend.setReferenceState(103, "verified", null);
    backend.setReferenceState(105, "verified", null);
    await clickButton("Comprobar todo", page.querySelector(".trace-catalog__references-panel")!);
    await waitFor(() => calls("verify_all_catalog_references").length === 1, "comprobación global");
    assert(calls("verify_all_catalog_references")[0].args === undefined, "comprobar todo no envía argumentos");
    await waitFor(
      () =>
        referenceCard(page, 101)?.dataset.referenceState === "verified" &&
        referenceCard(page, 103)?.dataset.referenceState === "verified" &&
        page.getAttribute("aria-busy") === "false",
      "referencias verificadas tras comprobar todo",
    );
    assert(
      liveText(page).includes("Comprobación completa: 5 referencias · 5 verificadas · 0 ausentes · 0 modificadas."),
      "resumen de comprobación global",
    );
    assertNoPrivateSentinels(JSON.stringify(calls()), "llamadas de registro e integridad");
    assertNoPrivateSentinels(document.body.textContent ?? "", "vista tras integridad");
  } finally {
    await unmountApp(root, rootElement);
  }
}

async function testUnlinkWarningKeepsOriginals(): Promise<void> {
  const backend = createCatalogBackend();
  const { root, rootElement } = await mountApp({
    backend,
    interactionState: interactionState("idle"),
  });
  try {
    const page = await openProjects();
    await waitForReferences(page, 3);

    await clickButton("Desvincular", must(referenceCard(page, 101), "referencia 101"));
    const dialog = await waitFor(
      () => document.querySelector<HTMLElement>('[role="alertdialog"]'),
      "diálogo de confirmación de desvinculación",
    );
    const warning = normalize(dialog.textContent);
    for (const phrase of [
      "Desvincular referencia",
      "Solo se quitará esta referencia del catálogo",
      "El paquete original no se borrará ni modificará",
      "los archivos y directorios del disco quedan intactos",
      "TRACE-20261224-101530",
      "Sesión validada",
    ]) {
      assert(warning.includes(phrase), `el aviso de desvinculación debe incluir «${phrase}»`);
    }
    await clickButton("Cancelar", dialog);
    await waitFor(() => !document.querySelector('[role="alertdialog"]'), "cierre del aviso al cancelar");
    assertEqual(calls("unlink_catalog_reference").length, 0, "cancelar no desvincula");
    assert(referenceCard(page, 101), "la referencia sigue tras cancelar");

    await clickButton("Desvincular", must(referenceCard(page, 101), "referencia 101"));
    const dialogAgain = await waitFor(
      () => document.querySelector<HTMLElement>('[role="alertdialog"]'),
      "segundo aviso de desvinculación",
    );
    await clickButton("Confirmar desvinculación", dialogAgain);
    await waitFor(() => calls("unlink_catalog_reference").length === 1, "desvinculación confirmada");
    const unlinkCall = calls("unlink_catalog_reference")[0];
    assertOnlyKeys(unlinkCall.args, ["referenceId"], "desvinculación solo envía referenceId");
    assertEqual(unlinkCall.args.referenceId, 101, "id desvinculado");
    await waitFor(() => !document.querySelector('[role="alertdialog"]'), "cierre del aviso al confirmar");
    await waitForReferences(page, 2);
    assert(!referenceCard(page, 101), "la referencia 101 ya no aparece");
    assert(referenceCard(page, 102) && referenceCard(page, 103), "las demás referencias se conservan");
    assert(
      liveText(page).includes(
        "Referencia TRACE-20261224-101530 desvinculada del catálogo. Los archivos originales se conservan intactos y no se modificaron.",
      ),
      "aviso de desvinculación sin borrado",
    );
    const countFacts = Array.from(
      page.querySelectorAll<HTMLElement>(".trace-catalog__selected-summary .trace-catalog__facts div"),
    ).find((item) => normalize(item.querySelector("dt")?.textContent) === "Referencias");
    assertEqual(normalize(countFacts?.querySelector("dd")?.textContent), "2", "contador del proyecto tras desvincular");
    assertEqual(
      backend.snapshot().references.map((reference) => reference.id),
      [102, 103, 104],
      "solo se elimina la referencia del catálogo",
    );
    assertNoPrivateSentinels(JSON.stringify(calls("unlink_catalog_reference")), "llamada de desvinculación");
  } finally {
    await unmountApp(root, rootElement);
  }
}

async function testOpenVerifiedSessionRespectsPendingChanges(): Promise<void> {
  const backend = createCatalogBackend();
  const confirmCalls: string[] = [];
  let confirmResult = true;
  const originalConfirm = window.confirm;
  window.confirm = (message?: string) => {
    confirmCalls.push(String(message ?? ""));
    return confirmResult;
  };
  const { root, rootElement } = await mountApp({
    backend,
    interactionState: interactionState("idle"),
  });
  try {
    let page = await openProjects();
    await waitForReferences(page, 3);
    await clickButton("Abrir en revisión", must(referenceCard(page, 101), "referencia 101"));
    await waitFor(() => document.querySelector(".review-page"), "pantalla de revisión");
    await waitFor(
      () =>
        Array.from(document.querySelectorAll(".trace-review__eyebrow")).some((node) =>
          normalize(node.textContent).includes("TRACE · Revisión v0.3"),
        ),
      "sesión v0.3 abierta en revisión",
    );
    assertEqual(calls("open_catalog_reference_in_review").length, 1, "una llamada de apertura");
    const openCall = calls("open_catalog_reference_in_review")[0];
    assertOnlyKeys(openCall.args, ["referenceId"], "apertura de revisión solo envía referenceId");
    assertEqual(openCall.args.referenceId, 101, "id de referencia abierto");
    assert(
      normalize(document.body.textContent).includes("TRACE-20261224-101530"),
      "la revisión muestra la sesión verificada",
    );
    assertNoPrivateSentinels(document.body.textContent ?? "", "revisión abierta desde catálogo");
    assertNoPrivateSentinels(JSON.stringify(calls()), "llamadas al abrir revisión");

    const textareas = Array.from(
      document.querySelectorAll<HTMLTextAreaElement>("textarea.trace-review__textarea"),
    );
    assert(textareas.length >= 2, "editores de revisión disponibles");
    setNativeValue(textareas[1], "cambio pendiente sintético QA");
    await waitFor(() => document.querySelector(".app-nav__dirty"), "indicador de cambios sin guardar");
    assert(normalize(document.querySelector(".app-nav__dirty")?.textContent).includes("Sin guardar"), "aviso sin guardar");

    confirmResult = false;
    const searchesBefore = calls("search_catalog_projects").length;
    await clickNav("Proyectos");
    await waitFor(() => confirmCalls.length === 1, "confirmación al salir de revisión sucia");
    assert(
      confirmCalls[0].includes("Hay cambios sin guardar en la revisión"),
      "la confirmación advierte de cambios pendientes",
    );
    assert(document.querySelector(".trace-review"), "al cancelar se conserva la revisión abierta");
    assertEqual(
      Array.from(document.querySelectorAll<HTMLTextAreaElement>("textarea.trace-review__textarea"))[1]?.value,
      "cambio pendiente sintético QA",
      "los cambios pendientes no se pierden al cancelar",
    );
    assert(!document.querySelector(".trace-catalog"), "no se navega si se cancela la confirmación");
    assertEqual(calls("search_catalog_projects").length, searchesBefore, "no consulta catálogo si se cancela");

    confirmResult = true;
    await clickNav("Proyectos");
    await waitFor(() => confirmCalls.length === 2, "segunda confirmación al descartar cambios");
    page = await waitFor(() => document.querySelector<HTMLElement>(".trace-catalog"), "vuelta al catálogo");
    assert(!document.querySelector(".trace-review"), "la revisión se desmonta tras confirmar");
    await waitFor(() => page.querySelector(".trace-catalog__project"), "proyectos recargados");
    await waitForCatalogIdle(page);
    await waitForReferences(page, 3);
    assert(!document.querySelector(".app-nav__dirty"), "sin cambios pendientes tras confirmar");

    await clickButton("Abrir en revisión", must(referenceCard(page, 101), "referencia 101 de nuevo"));
    await waitFor(() => calls("open_catalog_reference_in_review").length === 2, "segunda apertura de revisión");
    await waitFor(() => document.querySelector(".review-page"), "revisión reabierta");
    await waitFor(
      () =>
        Array.from(document.querySelectorAll(".trace-review__eyebrow")).some((node) =>
          normalize(node.textContent).includes("TRACE · Revisión v0.3"),
        ),
      "sesión v0.3 reabierta",
    );
    await tick(30);
    assertEqual(confirmCalls.length, 2, "sin cambios pendientes no hace falta confirmar");
    assert(!document.querySelector(".app-nav__dirty"), "la nueva revisión parte sin cambios pendientes");
    const freshTextareas = Array.from(
      document.querySelectorAll<HTMLTextAreaElement>("textarea.trace-review__textarea"),
    );
    assert(freshTextareas.length >= 2, "editores de la nueva revisión");
    assertEqual(freshTextareas[1].value, "", "el cambio pendiente anterior no reaparece");
  } finally {
    window.confirm = originalConfirm;
    await unmountApp(root, rootElement);
  }
}

async function testRecordingGuardAndStaleIntegrityErrors(): Promise<void> {
  for (const phase of ["active", "paused", "stopping"] as const) {
    const backend = createCatalogBackend();
    const { root, rootElement } = await mountApp({
      backend,
      interactionState: interactionState(phase),
      replayState: idleReplayState(),
    });
    try {
      const page = await openProjects();
      await waitForReferences(page, 3);
      const noteElement = must(
        page.querySelector<HTMLElement>(".trace-catalog__recording-note"),
        `nota de bloqueo manual en fase ${phase}`,
      );
      assertEqual(noteElement.dataset.captureBlock, "manual", `origen manual en fase ${phase}`);
      const note = normalize(noteElement.textContent);
      assert(note.includes("Hay una sesión manual grabando o en pausa"), `nota de bloqueo en fase ${phase}`);
      assert(note.includes("Detén la sesión antes de abrir otra sesión verificada en revisión"), `guía en fase ${phase}`);
      const open101 = buttonByText("Abrir en revisión", must(referenceCard(page, 101), "referencia 101"));
      assert(open101 && open101.disabled, `Abrir en revisión deshabilitado en fase ${phase}`);
      assert(
        normalize(referenceCard(page, 101)?.textContent).includes(
          "Apertura bloqueada mientras haya una sesión manual o una captura retroactiva en curso",
        ),
        `nota en tarjeta durante fase ${phase}`,
      );
      assertEqual(calls("open_catalog_reference_in_review").length, 0, `no intenta abrir en fase ${phase}`);
      assert(
        !buttonByText("Registrar sesión v0.2/v0.3", page)?.disabled,
        "el registro explícito sigue disponible durante la grabación",
      );
      assert(
        !buttonByText("Comprobar", must(referenceCard(page, 101), "referencia 101"))?.disabled,
        "la comprobación manual sigue disponible durante la grabación",
      );
    } finally {
      await unmountApp(root, rootElement);
    }
  }

  for (const phase of ["active", "paused", "stopping"] as const) {
    const backend = createCatalogBackend();
    const { root, rootElement } = await mountApp({
      backend,
      interactionState: interactionState("idle"),
      replayState: interactionReplayState(phase),
    });
    try {
      const page = await openProjects();
      await waitForReferences(page, 3);
      const noteElement = must(
        page.querySelector<HTMLElement>(".trace-catalog__recording-note"),
        `nota de bloqueo retroactivo en fase ${phase}`,
      );
      assertEqual(noteElement.dataset.captureBlock, "replay", `origen retroactivo en fase ${phase}`);
      const note = normalize(noteElement.textContent);
      assert(
        note.includes("Hay una captura retroactiva en curso"),
        `nota de captura retroactiva en fase ${phase}`,
      );
      assert(
        note.includes("Detenla antes de abrir una sesión verificada en revisión"),
        `guía retroactiva en fase ${phase}`,
      );
      const open101 = buttonByText("Abrir en revisión", must(referenceCard(page, 101), "referencia 101"));
      assert(open101 && open101.disabled, `Abrir en revisión deshabilitado durante replay ${phase}`);
      assertEqual(
        open101.getAttribute("title"),
        "Detén la captura retroactiva en curso antes de abrir otra sesión en revisión",
        `título de bloqueo retroactivo en fase ${phase}`,
      );
      assert(
        normalize(referenceCard(page, 101)?.textContent).includes(
          "Apertura bloqueada mientras haya una sesión manual o una captura retroactiva en curso",
        ),
        `nota de tarjeta durante replay ${phase}`,
      );
      assertEqual(
        calls("open_catalog_reference_in_review").length,
        0,
        `no intenta abrir sesión de catálogo durante replay ${phase}`,
      );
      assert(
        !buttonByText("Registrar sesión v0.2/v0.3", page)?.disabled,
        "el registro explícito sigue disponible durante la captura retroactiva",
      );
      assertNoPrivateSentinels(document.body.textContent ?? "", `bloqueo retroactivo ${phase}`);
    } finally {
      await unmountApp(root, rootElement);
    }
  }

  const staleBackend = createCatalogBackend();
  const stale = await mountApp({
    backend: staleBackend,
    interactionState: interactionState("idle"),
  });
  try {
    const page = await openProjects();
    await waitForReferences(page, 3);
    staleBackend.setReferenceState(101, "modified", "package_digest_mismatch");
    await clickButton("Abrir en revisión", must(referenceCard(page, 101), "referencia 101"));
    await waitFor(() => calls("open_catalog_reference_in_review").length === 1, "intento de apertura obsoleta");
    await waitFor(() => alertText(page).includes("reference_not_verified"), "error reference_not_verified");
    assert(
      alertText(page).includes("La referencia no supera la verificación de integridad y no se puede abrir en revisión"),
      "mensaje seguro de integridad",
    );
    assert(!document.querySelector(".review-page"), "no se abre la revisión si falla la verificación");
    await waitFor(
      () =>
        referenceCard(page, 101)?.dataset.referenceState === "modified" &&
        page.getAttribute("aria-busy") === "false",
      "referencia marcada como modificada tras el intento",
    );
    assert(buttonByText("Abrir en revisión", must(referenceCard(page, 101), "referencia 101"))?.disabled, "la referencia modificada queda bloqueada");
    assert(normalize(referenceCard(page, 101)?.textContent).includes("package_digest_mismatch"), "motivo visible");
    assertNoPrivateSentinels(document.body.textContent ?? "", "error de integridad");
  } finally {
    await unmountApp(stale.root, stale.rootElement);
  }

  const hostileBackend = createCatalogBackend();
  hostileBackend.setOpenReviewError({
    code: "reference_not_verified",
    message: "La referencia no supera la verificación de integridad.",
    path: PRIVATE_SENTINELS[1],
    private_root: PRIVATE_SENTINELS[1],
  });
  const hostile = await mountApp({
    backend: hostileBackend,
    interactionState: interactionState("idle"),
  });
  try {
    const page = await openProjects();
    await waitForReferences(page, 3);
    await clickButton("Abrir en revisión", must(referenceCard(page, 101), "referencia 101"));
    await waitFor(() => alertText(page).includes("native_bridge_error"), "error seguro ante DTO hostil");
    const alert = alertText(page);
    assert(!alert.includes("reference_not_verified"), "un error con campos extra no se muestra como DTO válido");
    assert(
      alert.includes("No se pudo abrir la sesión verificada en revisión."),
      "mensaje estático ante error hostil",
    );
    assertNoPrivateSentinels(document.body.textContent ?? "", "error hostil de apertura");
    assertNoPrivateSentinels(JSON.stringify(calls()), "llamadas de error hostil");
  } finally {
    await unmountApp(hostile.root, hostile.rootElement);
  }
}

function assertContractError(action: () => unknown, message: string): void {
  let threw = false;
  try {
    action();
  } catch (error) {
    threw = true;
    assert(error instanceof CatalogContractError, `${message}: debe lanzar CatalogContractError`);
  }
  assert(threw, message);
}

function testContractValidatorsAndFormatting(): void {
  const project = createProject();
  const reference = createReference();
  assertEqual(validateProject(project).id, 1, "proyecto válido");
  assertEqual(validateCatalogReference(reference).id, 101, "referencia válida");
  assertEqual(
    validateCatalogReferences([reference, createReference({ id: 202 })]).length,
    2,
    "lista de referencias válida",
  );
  assertEqual(
    validateProjectPage(createPage(defaultProjects().slice(0, 5), 1, 5, 7)).total_pages,
    2,
    "página de proyectos válida",
  );
  const pageWithRefs = createPage(defaultReferences().slice(0, 2), 1, 2, 4);
  assertEqual(validateReferencePage(pageWithRefs).total_pages, 2, "página de referencias válida");
  assertEqual(
    validateRegistration({ reference, deduplicated: true }).deduplicated,
    true,
    "registro válido",
  );
  assertEqual(
    validateUnlinkReceipt({
      reference_id: 101,
      project_id: 1,
      kind: "validated_session_package",
      session_id: reference.session_id,
      originals_preserved: true,
    }).originals_preserved,
    true,
    "recibo de desvinculación válido",
  );

  assertContractError(
    () => validateProject({ ...project, private_root: PRIVATE_SENTINELS[1] }),
    "proyecto con ruta privada rechazado",
  );
  assertContractError(
    () => validateCatalogReference({ ...reference, path: PRIVATE_SENTINELS[1] }),
    "referencia con ruta privada rechazada",
  );
  assertContractError(
    () => validateCatalogReference(createReference({ state: "modified", state_reason: null })),
    "estado modificado sin motivo rechazado",
  );
  assertContractError(
    () =>
      validateProjectPage(
        { ...createPage(defaultProjects().slice(0, 5), 1, 5, 7), route: "C:\\privada" },
      ),
    "página con campo extra rechazada",
  );
  assertContractError(
    () => validateReferencePage({ ...pageWithRefs, total_pages: 99 }),
    "paginación incoherente rechazada",
  );
  assertContractError(
    () =>
      validateRegistration({
        reference,
        deduplicated: false,
        private_root: PRIVATE_SENTINELS[1],
      }),
    "registro con ruta privada rechazado",
  );
  assertContractError(
    () =>
      validateUnlinkReceipt({
        reference_id: 101,
        project_id: 1,
        kind: "validated_session_package",
        session_id: reference.session_id,
        originals_preserved: false,
      }),
    "recibo que afirma borrar originales rechazado",
  );

  const parsed = parseCatalogError({
    code: "reference_not_verified",
    message: "La referencia no supera la verificación de integridad.",
  });
  assert(parsed instanceof CatalogHostError, "DTO de error válido aceptado");
  assertEqual(parsed?.code, "reference_not_verified", "código del error");
  assert(!(parsed instanceof CatalogContractError), "no es error de contrato");
  assert(
    parseCatalogError({
      code: "reference_not_verified",
      message: "mensaje",
      private_root: PRIVATE_SENTINELS[1],
    }) === null,
    "DTO de error con campos extra rechazado",
  );
  assert(parseCatalogError(PRIVATE_SENTINELS[0]) === null, "texto crudo con ruta rechazado");
  assert(parseCatalogError({ code: "Bad Code", message: "x" }) === null, "código no ASCII rechazado");
  assert(
    parseCatalogError({ code: "reference_not_found", message: "x".repeat(501) }) === null,
    "mensaje excesivo rechazado",
  );

  assert(interactionBlocksReview("active"), "active bloquea revisión");
  assert(interactionBlocksReview("paused"), "paused bloquea revisión");
  assert(interactionBlocksReview("stopping"), "stopping bloquea revisión");
  assert(!interactionBlocksReview("idle"), "idle no bloquea revisión");
  assert(!interactionBlocksReview("stopped"), "stopped no bloquea revisión");
  assert(!interactionBlocksReview("exported"), "exported no bloquea revisión");
  assert(replayBlocksReview("active"), "replay active bloquea revisión");
  assert(replayBlocksReview("paused"), "replay paused bloquea revisión");
  assert(replayBlocksReview("stopping"), "replay stopping bloquea revisión");
  assert(!replayBlocksReview("idle"), "replay idle no bloquea revisión");
  assert(!replayBlocksReview("stopped"), "replay stopped no bloquea revisión");
}

async function testChangingCatalogSessionDoesNotReuseAnalysisOrPlans(): Promise<void> {
  const sessionA = "TRACE-CATALOG-SESION-A";
  const sessionB = "TRACE-CATALOG-SESION-B";
  const tokenA = `analysis-package-test-${sessionA}`;
  const tokenB = `analysis-package-test-${sessionB}`;
  const backend = createCatalogBackend({
    references: [
      ...defaultReferences(),
      createReference({
        id: 106,
        project_id: 1,
        kind: "validated_session_package",
        contract_version: "0.3",
        session_id: sessionB,
        state: "verified",
        package_sha256: "1".repeat(64),
      }),
    ],
  });
  backend.queueReviewSession(sessionA);
  backend.queueReviewSession(sessionB);

  const analysisOpens: any[] = [];
  const planOpens: any[] = [];
  const pendingAnalysis = new Map<string, ReturnType<typeof deferred<any>>>();
  const pendingPlan = new Map<string, ReturnType<typeof deferred<any>>>();

  const { root, rootElement } = await mountApp({
    backend,
    interactionState: interactionState("idle"),
    replayState: idleReplayState(),
    chooseIncidentDestination: {
      destinationId: "destino-catalogo-sintetico",
      displayName: "Salida sintética del catálogo",
    },
    exportIncident: async (args: any) =>
      createExportResult(
        createV03Session(args.submission.sessionId),
        args.submission.request.selected_screenshots,
        [],
      ),
    openAnalysisPackage: (args: any) => {
      analysisOpens.push(clone(args));
      const sessionId = String(args.token).replace(/^analysis-package-test-/, "");
      const pending = deferred<any>();
      pendingAnalysis.set(sessionId, pending);
      return pending.promise;
    },
    get_analysis_providers: async () => [],
    openReproductionPlan: (args: any) => {
      planOpens.push(clone(args));
      const pending = deferred<any>();
      pendingPlan.set(args.submission.sessionId, pending);
      return pending.promise;
    },
  });

  try {
    const pageA = await openProjects();
    await waitForReferences(pageA, 4);
    await clickButton("Abrir en revisión", must(referenceCard(pageA, 101), "referencia de sesión A"));
    await waitFor(
      () => normalize(document.querySelector(".review-bundle-meta")?.textContent).includes(sessionA),
      "sesión A abierta en revisión desde el catálogo",
    );
    await waitFor(
      () =>
        document.querySelector(".trace-incident-export") &&
        document.querySelector(".trace-review") &&
        document.querySelector(".trace-logs-review"),
      "revisión A con exportación, notas y logs",
    );

    await exportCatalogIncident("captura-01");
    await waitFor(
      () => pendingAnalysis.has(sessionA) && pendingPlan.has(sessionA),
      "análisis y plan de la sesión A solicitados",
    );
    assertEqual(analysisOpens.length, 1, "una consulta de análisis para A");
    assertEqual(planOpens.length, 1, "una consulta de plan para A");
    assertEqual(analysisOpens[0], { token: tokenA }, "análisis A solo por token opaco");
    assertEqual(planOpens[0].token, tokenA, "plan A con token de A");
    assertEqual(planOpens[0].submission.sessionId, sessionA, "plan A con sesión A");
    assertEqual(
      Object.keys(planOpens[0]).sort(),
      ["submission", "token"],
      "consulta de plan A sin rutas ni campos extra",
    );

    pendingAnalysis.get(sessionA)!.resolve({
      session_id: sessionA,
      contract_version: "0.3",
      screenshots: [],
      log_entries: [],
    });
    pendingPlan.get(sessionA)!.resolve(clone(makePlanPayload(sessionA)));
    await waitFor(
      () =>
        document.querySelector(".analysis-section") &&
        !document.querySelector('.analysis-section [data-role="analysis-loading"]') &&
        !document.querySelector('.analysis-section [data-role="analysis-load-error"]'),
      "análisis de A cargado",
    );
    const planA = await waitFor(
      () => document.querySelector<HTMLElement>('[data-role="reproduction-plan"]'),
      "plan de reproducción de A visible",
    );
    assertEqual(planA.getAttribute("data-session-id"), sessionA, "plan visible vinculado a A");
    assert(normalize(planA.textContent).includes(sessionA), "sesión A visible en su plan");

    await clickNav("Proyectos");
    const pageB = await openProjects();
    await waitForReferences(pageB, 4);
    assertEqual(calls("close_review_bundle").length, 0, "A sigue abierta hasta abrir otra sesión");

    await clickButton("Abrir en revisión", must(referenceCard(pageB, 106), "referencia de sesión B"));
    await waitFor(
      () => calls("open_catalog_reference_in_review").length === 2,
      "segunda apertura desde el catálogo",
    );
    await waitFor(
      () => normalize(document.querySelector(".review-bundle-meta")?.textContent).includes(sessionB),
      "sesión B abierta en revisión desde el catálogo",
    );
    await waitFor(
      () => calls("close_review_bundle").some((call) => call.args?.token === "token-catalogo-v03-1"),
      "cierre de la sesión A al abrir B",
    );
    assert(
      calls("cancel_analysis").some((call) => call.args?.token === tokenA),
      "se cancela el análisis de la exportación de A",
    );
    assert(
      calls("cancel_analysis").some((call) => call.args?.token === "token-catalogo-v03-1"),
      "se cancela el trabajo asociado a la revisión A",
    );
    await waitFor(
      () =>
        document.querySelector(`.trace-incident-export[data-session-id="${sessionB}"]`) &&
        !document.querySelector(".analysis-section") &&
        !document.querySelector('[data-role="reproduction-section"]') &&
        !document.querySelector('[data-role="reproduction-plan"]') &&
        !document.querySelector('[data-role="reproduction-stale-selection"]'),
      "B sin análisis, plan ni avisos heredados de A",
    );
    assertEqual(analysisOpens.length, 1, "B no reutiliza la consulta de análisis de A");
    assertEqual(planOpens.length, 1, "B no reutiliza la consulta de plan de A");
    assert(
      !document.body.textContent?.includes("Plan de reproducción del incidente"),
      "no queda el plan de A antes de exportar B",
    );

    await exportCatalogIncident("captura-01");
    await waitFor(
      () => pendingAnalysis.has(sessionB) && pendingPlan.has(sessionB),
      "análisis y plan de la sesión B solicitados",
    );
    assertEqual(analysisOpens.length, 2, "análisis de B consultado tras exportar B");
    assertEqual(planOpens.length, 2, "plan de B consultado tras exportar B");
    assertEqual(analysisOpens[1], { token: tokenB }, "análisis B con token nuevo de B");
    assertEqual(planOpens[1].token, tokenB, "plan B con token de B");
    assertEqual(planOpens[1].submission.sessionId, sessionB, "plan B con sesión B");
    assert(
      planOpens[1].token !== planOpens[0].token,
      "el paquete exportado de B no comparte token con el de A",
    );

    pendingAnalysis.get(sessionB)!.resolve({
      session_id: sessionB,
      contract_version: "0.3",
      screenshots: [],
      log_entries: [],
    });
    pendingPlan.get(sessionB)!.resolve(clone(makePlanPayload(sessionB)));
    await waitFor(
      () =>
        document.querySelector(".analysis-section") &&
        !document.querySelector('.analysis-section [data-role="analysis-loading"]') &&
        !document.querySelector('.analysis-section [data-role="analysis-load-error"]'),
      "análisis de B cargado",
    );
    const planB = await waitFor(
      () =>
        document.querySelector<HTMLElement>(
          `[data-role="reproduction-plan"][data-session-id="${sessionB}"]`,
        ),
      "plan de reproducción de B visible",
    );
    const planBText = normalize(planB.textContent);
    assert(planBText.includes(sessionB), "sesión B visible en su plan");
    assert(!planBText.includes(sessionA), "el plan de B no contiene restos de A");
    assertEqual(
      document.querySelectorAll('[data-role="reproduction-plan"]').length,
      1,
      "solo hay un plan vigente",
    );
    assertEqual(analysisOpens.length, 2, "no se repite el análisis de B tras cargar");
    assertEqual(planOpens.length, 2, "no se repite el plan de B tras cargar");
    assertNoPrivateSentinels(document.body.textContent ?? "", "cambio de sesión A a B");
  } finally {
    await unmountApp(root, rootElement);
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
  await runTest(
    "Proyectos accesible en español, búsqueda, paginación y filtros de referencias",
    testNavigationSearchPaginationAndReferenceFilters,
  );
  await runTest(
    "Alta, edición de entorno/versión, archivo, restauración y errores seguros",
    testCreateEditArchiveRestoreAndSafeErrors,
  );
  await runTest(
    "Registro explícito, deduplicación, cancelación e integridad manual",
    testRegistrationDedupAndIntegrityStates,
  );
  await runTest(
    "Desvinculación con aviso explícito sin borrar originales",
    testUnlinkWarningKeepsOriginals,
  );
  await runTest(
    "Abrir sesión verificada en revisión respetando cambios pendientes",
    testOpenVerifiedSessionRespectsPendingChanges,
  );
  await runTest(
    "Bloqueo por grabación manual o retroactiva, integridad obsoleta y DTO hostil",
    testRecordingGuardAndStaleIntegrityErrors,
  );
  await runTest(
    "Cambiar de sesión desde el catálogo no reutiliza análisis ni planes anteriores",
    testChangingCatalogSessionDoesNotReuseAnalysisOrPlans,
  );
  await runTest(
    "Contrato TypeScript, validadores estrictos y errores seguros",
    testContractValidatorsAndFormatting,
  );

  const encoded = btoa(
    Array.from(new TextEncoder().encode(JSON.stringify(results)))
      .map((byte) => String.fromCharCode(byte))
      .join(""),
  );
  const output = document.getElementById("test-results");
  if (output) output.textContent = encoded;
}

void main();
