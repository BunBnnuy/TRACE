import type { ReactNode } from "react";
import { flushSync } from "react-dom";
import { createRoot, type Root } from "react-dom/client";
import {
  LogPreviewContractError,
  LogPreviewReview,
  createLogPreviewQuery,
  filterLogEntries,
  logPreviewSignature,
  parseLogPreview,
  parseProximityWindowMs,
  validateLogSourceSelection,
  type LogPreview,
  type LogPreviewQuery,
  type LogPreviewReviewProps,
  type LogSelectedEntries,
  type LogSourceSelection,
} from "../../src/features/logs";
import {
  createExactPreview,
  createMalformedPreview,
  createProximityPreview,
} from "./fixtures";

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
  timeoutMs = 4000,
): Promise<T> {
  const started = Date.now();
  for (;;) {
    const value = predicate();
    if (value) return value;
    if (Date.now() - started > timeoutMs) {
      const visible = normalize(document.querySelector(".trace-logs-review")?.textContent).slice(
        0,
        420,
      );
      throw new Error(`Tiempo de espera agotado: ${message}. Visible: ${visible}`);
    }
    await tick(10);
  }
}

function visibleText(container: HTMLElement): string {
  return normalize(container.textContent);
}

function findButton(container: HTMLElement, text: string): HTMLButtonElement | null {
  return (
    Array.from(container.querySelectorAll("button")).find((button) =>
      normalize(button.textContent).includes(text),
    ) ?? null
  );
}

function button(container: HTMLElement, text: string): HTMLButtonElement {
  const found = findButton(container, text);
  if (!found) throw new Error(`No se encontró el botón «${text}».`);
  return found;
}

async function clickButton(container: HTMLElement, text: string): Promise<void> {
  const found = await waitFor(
    () => {
      const candidate = findButton(container, text);
      return candidate && !candidate.disabled ? candidate : null;
    },
    `botón habilitado «${text}»`,
  );
  found.click();
  await tick(10);
}

function findLabelControl<T extends HTMLElement>(container: HTMLElement, labelText: string): T {
  const labels = Array.from(container.querySelectorAll("label"));
  for (const label of labels) {
    if (!normalize(label.textContent).includes(labelText)) continue;
    if (label.htmlFor) {
      const target = container.querySelector<HTMLElement>(
        `#${CSS.escape(label.htmlFor)}`,
      );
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

function entryCheckbox(container: HTMLElement, entryId: string): HTMLInputElement {
  const checkbox = container.querySelector<HTMLInputElement>(
    `input[aria-label="Adjuntar entrada ${entryId}"]`,
  );
  if (!checkbox) throw new Error(`No se encontró la casilla de ${entryId}.`);
  return checkbox;
}

function allEntryCheckboxes(container: HTMLElement): HTMLInputElement[] {
  return Array.from(
    container.querySelectorAll<HTMLInputElement>(
      '.trace-logs-review__entry input[type="checkbox"]',
    ),
  );
}

function entryArticleText(container: HTMLElement, entryId: string): string {
  const article = Array.from(
    container.querySelectorAll<HTMLElement>(".trace-logs-review__entry"),
  ).find(
    (element) =>
      element.querySelector(".trace-logs-review__entry-id")?.textContent?.trim() === entryId,
  );
  if (!article) throw new Error(`No se encontró la entrada ${entryId}.`);
  return visibleText(article);
}

interface TestContext {
  container: HTMLElement;
  render: (node: ReactNode) => void;
}

async function runTest(name: string, test: (context: TestContext) => Promise<void>): Promise<void> {
  const container = document.createElement("div");
  const host = document.getElementById("app");
  if (!host) throw new Error("No se encontró el contenedor de pruebas.");
  host.appendChild(container);
  const root: Root = createRoot(container);
  const render = (node: ReactNode) => {
    flushSync(() => {
      root.render(node);
    });
  };
  try {
    await test({ container, render });
    results.passed += 1;
    results.completed.push(name);
  } catch (error) {
    results.failed += 1;
    results.errors.push(
      `${name}: ${error instanceof Error ? error.message : String(error)}`,
    );
  } finally {
    try {
      root.unmount();
    } catch {
      // La raíz puede haberse desmontado ya; la prueba continúa.
    }
    container.remove();
  }
}

function encodeBase64(text: string): string {
  const bytes = new TextEncoder().encode(text);
  let binary = "";
  for (const byte of bytes) binary += String.fromCharCode(byte);
  return btoa(binary);
}

const SOURCE_SELECTION_1: LogSourceSelection = {
  selectionId: "seleccion-sintetica-01",
  count: 3,
};

const SOURCE_SELECTION_2: LogSourceSelection = {
  selectionId: "seleccion-sintetica-02",
  count: 1,
};

async function runAll(): Promise<void> {
  await runTest("helpers contractuales y de filtrado", async () => {
    const exact = createExactPreview();
    const proximity = createProximityPreview();
    assertEqual(parseLogPreview(exact).entries.length, 2, "preview exacta válida");
    assertEqual(
      parseLogPreview(JSON.stringify(proximity)).entries.length,
      4,
      "preview de proximidad válida desde JSON",
    );
    let malformedError: unknown = null;
    try {
      parseLogPreview(createMalformedPreview());
    } catch (error) {
      malformedError = error;
    }
    assert(
      malformedError instanceof LogPreviewContractError,
      "la preview mal formada debe lanzar error de contrato",
    );
    assertEqual(malformedError.path, "entries[0].level", "ruta del error de contrato");

    const withUnknown = { ...exact, extra: true };
    let unknownError: unknown = null;
    try {
      parseLogPreview(withUnknown);
    } catch (error) {
      unknownError = error;
    }
    assert(unknownError instanceof LogPreviewContractError, "rechaza campos desconocidos");
    assertEqual(unknownError.path, "extra", "ruta del campo desconocido");

    assert(parseProximityWindowMs("").ok === false, "rechaza ventana vacía");
    assert(parseProximityWindowMs("0").ok === false, "rechaza 0 ms");
    assert(parseProximityWindowMs("2001").ok === false, "rechaza 2001 ms");
    assert(parseProximityWindowMs("1.5").ok === false, "rechaza decimales");
    assertEqual(parseProximityWindowMs("1"), { ok: true, value: 1 }, "acepta 1 ms");
    assertEqual(parseProximityWindowMs("2000"), { ok: true, value: 2000 }, "acepta 2000 ms");
    assertEqual(parseProximityWindowMs(180), { ok: true, value: 180 }, "acepta número 180");

    assertEqual(
      validateLogSourceSelection({ selectionId: "sel-01", count: 2 }),
      { selectionId: "sel-01", count: 2 },
      "selección camelCase válida",
    );
    assertEqual(
      validateLogSourceSelection({ selection_id: "sel-02", count: 1 }),
      { selectionId: "sel-02", count: 1 },
      "selección snake_case válida",
    );
    assert(
      validateLogSourceSelection({
        selectionId: "sel-01",
        count: 1,
        paths: ["C:\\secreto\\app.log"],
      }) === null,
      "rechaza campos de rutas en la selección",
    );
    assert(
      validateLogSourceSelection({ selectionId: "C:\\secreto", count: 1 }) === null,
      "rechaza identificadores con forma de ruta",
    );

    assertEqual(
      filterLogEntries(proximity.entries, { sourceId: "source-02", query: "" }).map(
        (entry) => entry.entry_id,
      ),
      ["log-000003", "log-000004"],
      "filtro por fuente",
    );
    assertEqual(
      filterLogEntries(proximity.entries, { sourceId: null, query: "excepcion" }).map(
        (entry) => entry.entry_id,
      ),
      ["log-000001"],
      "filtro de evento sin tildes",
    );
    assertEqual(
      filterLogEntries(proximity.entries, { sourceId: null, query: "captura" }).map(
        (entry) => entry.entry_id,
      ),
      ["log-000002"],
      "filtro por etiqueta de evidencia",
    );
    assertEqual(
      filterLogEntries(proximity.entries, { sourceId: null, query: "exact" }).map(
        (entry) => entry.entry_id,
      ),
      ["log-000003"],
      "filtro por coincidencia exacta",
    );

    assertEqual(
      createLogPreviewQuery("sesion", "sel", "info", null),
      { sessionId: "sesion", selectionId: "sel", minimumLevel: "info" },
      "petición exacta sin proximidad",
    );
    assertEqual(
      createLogPreviewQuery("sesion", "sel", "warning", 180),
      {
        sessionId: "sesion",
        selectionId: "sel",
        minimumLevel: "warning",
        proximityWindowMs: 180,
      },
      "petición con proximidad",
    );

    const clone = JSON.parse(JSON.stringify(exact)) as LogPreview;
    assertEqual(
      logPreviewSignature(exact),
      logPreviewSignature(clone),
      "firma estable para copia idéntica",
    );
    clone.entries[0].message = "Mensaje distinto sintético";
    assert(
      logPreviewSignature(exact) !== logPreviewSignature(clone),
      "la firma cambia con el contenido de las entradas",
    );
  });

  await runTest("sin vista previa no inventa datos", async ({ container, render }) => {
    const selectionCalls: LogSelectedEntries[] = [];
    render(
      <LogPreviewReview
        sessionId="sesion-logs-sintetica-01"
        onRequestSources={() => null}
        onRequestPreview={() => null}
        onSelectionChange={(selection) => selectionCalls.push(selection)}
      />,
    );
    await waitFor(() => selectionCalls.length > 0, "callback inicial de selección");
    assertEqual(selectionCalls[0].entryIds, [], "selección inicial vacía");
    assertEqual(selectionCalls[0].entries, [], "sin entradas seleccionadas al inicio");
    const text = visibleText(container);
    assertIncludes(text, "Revisión de logs de aplicación", "título por defecto");
    assertIncludes(text, "Sin vista previa todavía", "estado vacío");
    assertEqual(
      container.querySelectorAll(".trace-logs-review__entry").length,
      0,
      "no debe haber entradas ficticias",
    );
    assertEqual(
      allEntryCheckboxes(container).length,
      0,
      "no hay casillas sin vista previa",
    );
    assert(!button(container, "Elegir archivos de log").disabled, "selector disponible");
    assert(button(container, "Generar vista previa").disabled, "preview deshabilitada sin selección");
    assertNotIncludes(text, "C:\\", "sin rutas visibles");
  });

  await runTest("selector nativo por callback sin rutas", async ({ container, render }) => {
    const sourceArgs: unknown[][] = [];
    let calls = 0;
    render(
      <LogPreviewReview
        sessionId="sesion-logs-sintetica-01"
        onRequestSources={async (...args: unknown[]) => {
          sourceArgs.push(args);
          calls += 1;
          return { selectionId: "seleccion-sintetica-01", count: 2 };
        }}
        onRequestPreview={() => null}
        onSelectionChange={() => undefined}
      />,
    );
    await clickButton(container, "Elegir archivos de log");
    await waitFor(
      () => visibleText(container).includes("2 archivos seleccionados"),
      "estado de selección opaca",
    );
    assertEqual(calls, 1, "una llamada al selector");
    assertEqual(sourceArgs[0].length, 0, "el callback no recibe rutas ni argumentos");
    assertNotIncludes(
      visibleText(container),
      "seleccion-sintetica-01",
      "no se expone el id opaco innecesariamente",
    );
    assert(
      !button(container, "Generar vista previa").disabled,
      "la vista previa se habilita con selección",
    );
  });

  await runTest("selección inválida con rutas se rechaza sin mostrarla", async ({ container, render }) => {
    render(
      <LogPreviewReview
        sessionId="sesion-logs-sintetica-01"
        onRequestSources={() =>
          ({
            selectionId: "seleccion-sintetica-01",
            count: 1,
            paths: ["C:\\secreto\\app.log"],
          }) as unknown as LogSourceSelection
        }
        onRequestPreview={() => null}
        onSelectionChange={() => undefined}
      />,
    );
    await clickButton(container, "Elegir archivos de log");
    await waitFor(
      () => visibleText(container).includes("La selección recibida no es válida"),
      "aviso de selección inválida",
    );
    const text = visibleText(container);
    assertNotIncludes(text, "secreto", "no filtra la ruta del objeto rechazado");
    assertNotIncludes(text, "app.log", "no filtra nombres del objeto rechazado");
    assertIncludes(text, "Ningún archivo seleccionado todavía", "conserva estado vacío");
    assert(button(container, "Generar vista previa").disabled, "sin selección válida");
  });

  await runTest("configura nivel, valida proximidad y solicita la vista previa", async ({ container, render }) => {
    const previewCalls: LogPreviewQuery[] = [];
    const sessionId = "sesion-logs-sintetica-02";
    render(
      <LogPreviewReview
        sessionId={sessionId}
        onRequestSources={() => ({ selectionId: "seleccion-sintetica-01", count: 2 })}
        onRequestPreview={(query) => {
          previewCalls.push(query);
          if (query.proximityWindowMs !== undefined) return createProximityPreview();
          const exact = createExactPreview();
          exact.session_id = query.sessionId;
          exact.policy.filters.minimum_level = query.minimumLevel;
          return exact;
        }}
        onSelectionChange={() => undefined}
      />,
    );
    await clickButton(container, "Elegir archivos de log");
    selectOption(findLabelControl<HTMLSelectElement>(container, "Nivel mínimo"), "warning");
    const proxToggle = findLabelControl<HTMLInputElement>(
      container,
      "Activar ventana de proximidad",
    );
    const windowInput = findLabelControl<HTMLInputElement>(container, "Ventana (ms)");
    assert(windowInput.disabled, "la ventana está deshabilitada en modo exacto");
    assertEqual(windowInput.value, "250", "valor por defecto de proximidad al activar");
    proxToggle.click();
    await waitFor(
      () => !findLabelControl<HTMLInputElement>(container, "Ventana (ms)").disabled,
      "campo de ventana habilitado",
    );
    setInputValue(windowInput, "0");
    assertIncludes(visibleText(container), "mayor que 0 ms", "error de 0 ms");
    await clickButton(container, "Generar vista previa");
    await tick(20);
    assertEqual(previewCalls.length, 0, "no se solicita preview con 0 ms");
    setInputValue(windowInput, "2001");
    assertIncludes(visibleText(container), "no puede superar 2000 ms", "error de 2001 ms");
    await clickButton(container, "Generar vista previa");
    await tick(20);
    assertEqual(previewCalls.length, 0, "no se solicita preview con 2001 ms");
    setInputValue(windowInput, "180");
    assertNotIncludes(visibleText(container), "no puede superar 2000 ms", "error de rango limpio");
    await clickButton(container, "Generar vista previa");
    await waitFor(() => previewCalls.length === 1, "primera petición de vista previa");
    assertEqual(
      previewCalls[0],
      {
        sessionId,
        selectionId: "seleccion-sintetica-01",
        minimumLevel: "warning",
        proximityWindowMs: 180,
      },
      "query con nivel y proximidad",
    );
    await waitFor(
      () => visibleText(container).includes("Excepción tras clic sintético"),
      "preview de proximidad visible",
    );

    findLabelControl<HTMLInputElement>(container, "Activar ventana de proximidad").click();
    await waitFor(
      () =>
        visibleText(container).includes(
          "Los filtros configurados no coinciden con la vista previa mostrada.",
        ),
      "aviso de vista previa obsoleta por filtros",
    );
    assert(entryCheckbox(container, "log-000001").disabled, "casillas bloqueadas si está obsoleta");
    await clickButton(container, "Regenerar vista previa");
    await waitFor(() => previewCalls.length === 2, "segunda petición de vista previa");
    const second = previewCalls[1];
    assert(
      !Object.prototype.hasOwnProperty.call(second, "proximityWindowMs"),
      "el modo exacto omite proximityWindowMs",
    );
    assertEqual(second.minimumLevel, "warning", "nivel mínimo conservado");
    await waitFor(
      () =>
        !visibleText(container).includes(
          "Los filtros configurados no coinciden con la vista previa mostrada.",
        ),
      "preview exacta vigente",
    );
    await waitFor(
      () => visibleText(container).includes("Inicio de sesión sintética"),
      "entradas de la preview exacta",
    );
  });

  await runTest("preview con delta firmado, empates, truncamientos y filtros locales", async ({ container, render }) => {
    const selectionCalls: LogSelectedEntries[] = [];
    const attachCalls: LogSelectedEntries[] = [];
    render(
      <LogPreviewReview
        sessionId="sesion-logs-sintetica-02"
        preview={createProximityPreview()}
        previewId="preview-sintetica-07"
        sourceSelection={SOURCE_SELECTION_1}
        onSelectionChange={(selection) => selectionCalls.push(selection)}
        onAttachEntries={async (selection) => {
          attachCalls.push(selection);
        }}
      />,
    );
    await waitFor(
      () => visibleText(container).includes("Mostrando 4 de 4 entradas"),
      "preview de proximidad cargada",
    );
    const text = visibleText(container);
    for (const expected of [
      "Proximidad ±180 ms (sin causalidad)",
      "Coincidencia exacta",
      "Proximidad temporal",
      "-180 ms",
      "+180 ms",
      "0 ms",
      "evento posterior a la entrada",
      "evento anterior a la entrada",
      "mismo instante que la entrada",
      "Empate a distancia mínima",
      "Evidencia de proximidad truncada",
      "Anonimizada",
      "Mensaje recortado",
      "Etiqueta recortada",
      "Fuente truncada",
      "512 B sin examinar",
      "Omitida",
      "La lista de detalles está truncada",
      "Presupuesto total agotado",
      "Límite de entradas alcanzado",
      "Detalles de omisión truncados",
      "Marca con submilisegundos",
      "Nivel normalizado",
      "Desplazamiento horario inusual",
    ]) {
      assertIncludes(text, expected, `texto de la vista previa: ${expected}`);
    }
    const checkboxes = allEntryCheckboxes(container);
    assertEqual(checkboxes.length, 4, "cuatro entradas renderizadas");
    assert(
      checkboxes.every((checkbox) => !checkbox.checked && !checkbox.disabled),
      "ninguna entrada preseleccionada",
    );

    selectOption(findLabelControl<HTMLSelectElement>(container, "Fuente"), "source-02");
    await waitFor(
      () => visibleText(container).includes("Mostrando 2 de 4 entradas"),
      "filtro local por fuente",
    );
    assertNotIncludes(
      visibleText(container),
      "Excepción tras clic sintético",
      "entrada de otra fuente oculta",
    );
    const eventInput = findLabelControl<HTMLInputElement>(container, "Evento");
    setInputValue(eventInput, "marcador");
    await waitFor(
      () => visibleText(container).includes("Mostrando 1 de 4 entradas"),
      "filtro local por evento",
    );
    assertIncludes(
      entryArticleText(container, "log-000003"),
      "Fallo con evidencia exacta",
      "entrada filtrada por tipo de evidencia",
    );
    setInputValue(eventInput, "no-existe-sintetico");
    await waitFor(
      () => visibleText(container).includes("Ninguna entrada coincide con el filtro de vista actual."),
      "estado sin coincidencias locales",
    );
    await clickButton(container, "Limpiar filtros de vista");
    await waitFor(
      () => visibleText(container).includes("Mostrando 4 de 4 entradas"),
      "filtros locales limpiados",
    );

    setInputValue(findLabelControl<HTMLInputElement>(container, "Evento"), "excepcion");
    await waitFor(
      () => visibleText(container).includes("Mostrando 1 de 4 entradas"),
      "filtro local sin tildes",
    );
    assertIncludes(visibleText(container), "Excepción tras clic sintético", "entrada encontrada");
    setInputValue(findLabelControl<HTMLInputElement>(container, "Evento"), "");
    await waitFor(
      () => visibleText(container).includes("Mostrando 4 de 4 entradas"),
      "búsqueda de evento vacía",
    );

    const first = entryCheckbox(container, "log-000001");
    assert(!first.checked, "selección vacía por defecto");
    first.click();
    await waitFor(
      () => selectionCalls.some((selection) => selection.entryIds.length === 1),
      "callback de selección explícita",
    );
    const latest = selectionCalls[selectionCalls.length - 1];
    assertEqual(latest.entryIds, ["log-000001"], "id explícito seleccionado");
    assertEqual(latest.entries.length, 1, "entrada completa en el callback");
    assertEqual(latest.sessionId, "sesion-logs-sintetica-02", "sesión en la selección");
    assertEqual(latest.previewId, "preview-sintetica-07", "previewId opaco en la selección");
    assertEqual(latest.selectionId, "seleccion-sintetica-01", "selectionId en la selección");
    assertEqual(latest.minimumLevel, "warning", "nivel en la selección");
    assertEqual(latest.proximityWindowMs, 180, "proximidad en la selección");
    await waitFor(
      () => visibleText(container).includes("1 entrada seleccionada"),
      "resumen de selección actualizado",
    );
    await clickButton(container, "Adjuntar selección (1)");
    await waitFor(() => attachCalls.length === 1, "callback de adjuntar");
    assertEqual(attachCalls[0].entryIds, ["log-000001"], "entrada adjuntada");
    await waitFor(
      () => visibleText(container).includes("Selección de 1 entrada enviada para adjuntar."),
      "confirmación de adjunto",
    );
  });

  await runTest("selección explícita se invalida al cambiar filtros, fuentes y sesión", async ({ container, render }) => {
    const preview = createExactPreview();
    const selectionCalls: LogSelectedEntries[] = [];
    const baseProps: LogPreviewReviewProps = {
      sessionId: "sesion-logs-sintetica-01",
      preview,
      previewId: "pv-sintetica-01",
      sourceSelection: SOURCE_SELECTION_1,
      onRequestPreview: () => null,
      onSelectionChange: (selection) => selectionCalls.push(selection),
    };
    const renderWith = (overrides: Partial<LogPreviewReviewProps> = {}) => {
      render(<LogPreviewReview {...baseProps} {...overrides} />);
    };
    renderWith();
    await waitFor(
      () => visibleText(container).includes("Mostrando 2 de 2 entradas"),
      "preview exacta cargada",
    );

    entryCheckbox(container, "log-000002").click();
    await waitFor(
      () => visibleText(container).includes("1 entrada seleccionada"),
      "primera selección",
    );
    entryCheckbox(container, "log-000001").click();
    await waitFor(
      () => visibleText(container).includes("2 entradas seleccionadas"),
      "segunda selección",
    );
    let latest = selectionCalls[selectionCalls.length - 1];
    assertEqual(
      latest.entryIds,
      ["log-000001", "log-000002"],
      "orden de selección según la vista previa",
    );

    selectOption(findLabelControl<HTMLSelectElement>(container, "Nivel mínimo"), "warning");
    await waitFor(
      () => visibleText(container).includes("Ninguna entrada seleccionada"),
      "selección limpiada al cambiar nivel",
    );
    latest = selectionCalls[selectionCalls.length - 1];
    assertEqual(latest.entryIds, [], "callback vacío al cambiar nivel");
    assertEqual(latest.entries.length, 0, "sin entradas en selección vacía");
    assertEqual(latest.minimumLevel, "warning", "nivel nuevo notificado");
    await waitFor(
      () =>
        visibleText(container).includes(
          "Los filtros configurados no coinciden con la vista previa mostrada.",
        ),
      "preview obsoleta tras nivel",
    );
    assert(
      allEntryCheckboxes(container).every((checkbox) => checkbox.disabled && !checkbox.checked),
      "casillas deshabilitadas y vacías con filtro cambiado",
    );

    selectOption(findLabelControl<HTMLSelectElement>(container, "Nivel mínimo"), "info");
    await waitFor(
      () =>
        !visibleText(container).includes(
          "Los filtros configurados no coinciden con la vista previa mostrada.",
        ),
      "preview vigente al restaurar nivel",
    );
    assert(
      allEntryCheckboxes(container).every((checkbox) => !checkbox.disabled && !checkbox.checked),
      "la selección antigua no revive",
    );

    entryCheckbox(container, "log-000001").click();
    await waitFor(
      () => visibleText(container).includes("1 entrada seleccionada"),
      "selección antes de proximidad",
    );
    findLabelControl<HTMLInputElement>(container, "Activar ventana de proximidad").click();
    await waitFor(
      () => visibleText(container).includes("Ninguna entrada seleccionada"),
      "selección limpiada al activar proximidad",
    );
    findLabelControl<HTMLInputElement>(container, "Activar ventana de proximidad").click();
    await waitFor(
      () =>
        !visibleText(container).includes(
          "Los filtros configurados no coinciden con la vista previa mostrada.",
        ),
      "preview vigente tras desactivar proximidad",
    );

    entryCheckbox(container, "log-000001").click();
    await waitFor(
      () => visibleText(container).includes("1 entrada seleccionada"),
      "selección antes de filtro de fuente",
    );
    selectOption(findLabelControl<HTMLSelectElement>(container, "Fuente"), "source-01");
    await waitFor(
      () => visibleText(container).includes("Ninguna entrada seleccionada"),
      "selección limpiada al filtrar por fuente",
    );
    entryCheckbox(container, "log-000001").click();
    await waitFor(
      () => visibleText(container).includes("1 entrada seleccionada"),
      "selección antes de búsqueda de evento",
    );
    setInputValue(findLabelControl<HTMLInputElement>(container, "Evento"), "aviso");
    await waitFor(
      () => visibleText(container).includes("Ninguna entrada seleccionada"),
      "selección limpiada al buscar evento",
    );
    assertIncludes(
      visibleText(container),
      "Mostrando 1 de 2 entradas",
      "filtro local de evento aplicado",
    );
    setInputValue(findLabelControl<HTMLInputElement>(container, "Evento"), "");
    await waitFor(
      () => visibleText(container).includes("Mostrando 2 de 2 entradas"),
      "búsqueda de evento limpiada",
    );

    entryCheckbox(container, "log-000002").click();
    await waitFor(
      () => visibleText(container).includes("1 entrada seleccionada"),
      "selección antes de cambiar sesión",
    );
    renderWith({ sessionId: "sesion-logs-sintetica-02" });
    await waitFor(
      () => visibleText(container).includes("La vista previa pertenece a otra sesión."),
      "aviso de sesión distinta",
    );
    assertEqual(
      container.querySelectorAll(".trace-logs-review__entry").length,
      0,
      "entradas ocultas de otra sesión",
    );
    latest = selectionCalls[selectionCalls.length - 1];
    assertEqual(latest.entryIds, [], "selección vacía al cambiar sesión");
    assertEqual(latest.sessionId, "sesion-logs-sintetica-02", "sesión nueva en callback");
    assertEqual(latest.entries.length, 0, "sin entradas asociadas a otra sesión");

    renderWith({
      sessionId: "sesion-logs-sintetica-01",
      sourceSelection: SOURCE_SELECTION_2,
    });
    await waitFor(
      () =>
        visibleText(container).includes(
          "La selección de fuentes cambió respecto a la vista previa.",
        ),
      "aviso de selección de fuentes obsoleta",
    );
    assertEqual(
      container.querySelectorAll(".trace-logs-review__entry").length,
      2,
      "preview visible pero bloqueada",
    );
    assert(
      allEntryCheckboxes(container).every((checkbox) => checkbox.disabled && !checkbox.checked),
      "casillas bloqueadas al cambiar selección de fuentes",
    );

    const clonedPreview = JSON.parse(JSON.stringify(preview)) as LogPreview;
    renderWith({
      sessionId: "sesion-logs-sintetica-01",
      preview: clonedPreview,
      sourceSelection: SOURCE_SELECTION_2,
    });
    await waitFor(
      () =>
        !visibleText(container).includes(
          "La selección de fuentes cambió respecto a la vista previa.",
        ),
      "nueva preview aceptada para la selección actual",
    );
    assert(
      allEntryCheckboxes(container).every((checkbox) => !checkbox.disabled && !checkbox.checked),
      "nueva preview queda seleccionable y vacía",
    );
  });

  await runTest("error de callback de adjunto no filtra contenido crudo", async ({ container, render }) => {
    let calls = 0;
    render(
      <LogPreviewReview
        sessionId="sesion-logs-sintetica-01"
        preview={createExactPreview()}
        sourceSelection={SOURCE_SELECTION_1}
        onSelectionChange={() => undefined}
        onAttachEntries={async () => {
          calls += 1;
          if (calls === 1) {
            throw Object.assign(new Error("C:\\secreto\\app.log"), {
              code: "too_many_sources",
            });
          }
        }}
      />,
    );
    await waitFor(
      () => visibleText(container).includes("Mostrando 2 de 2 entradas"),
      "preview exacta",
    );
    entryCheckbox(container, "log-000001").click();
    await waitFor(
      () => visibleText(container).includes("1 entrada seleccionada"),
      "selección lista para adjuntar",
    );
    await clickButton(container, "Adjuntar selección (1)");
    await waitFor(
      () =>
        visibleText(container).includes(
          "Se seleccionaron más fuentes que el máximo admitido (64).",
        ),
      "error estático del callback",
    );
    const text = visibleText(container);
    assertNotIncludes(text, "secreto", "no filtra la ruta del error crudo");
    assertNotIncludes(text, "C:\\", "no filtra rutas del error crudo");
    assertIncludes(text, "1 entrada seleccionada", "conserva la selección tras el error");
    await clickButton(container, "Adjuntar selección (1)");
    await waitFor(
      () => visibleText(container).includes("Selección de 1 entrada enviada para adjuntar."),
      "reintento de adjunto correcto",
    );
    assertEqual(calls, 2, "dos intentos de adjunto");
  });

  await runTest("vista previa inválida no se renderiza ni permite selección", async ({ container, render }) => {
    render(
      <LogPreviewReview
        sessionId="sesion-logs-sintetica-01"
        preview={createMalformedPreview() as LogPreview}
        sourceSelection={SOURCE_SELECTION_1}
        onSelectionChange={() => undefined}
      />,
    );
    await waitFor(
      () => visibleText(container).includes("No se puede mostrar la vista previa"),
      "error de contrato visible",
    );
    const text = visibleText(container);
    assertIncludes(text, "entries[0].level", "ruta estructural del error");
    assertEqual(
      container.querySelectorAll(".trace-logs-review__entry").length,
      0,
      "sin entradas de una preview inválida",
    );
    assertEqual(
      allEntryCheckboxes(container).length,
      0,
      "sin casillas de una preview inválida",
    );
  });

  const pre = document.getElementById("test-results");
  if (pre) pre.textContent = encodeBase64(JSON.stringify(results));
}

void runAll();
