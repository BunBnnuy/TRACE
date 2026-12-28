import { createRoot, type Root } from "react-dom/client";
import App from "../../src/App";
import "../../src/styles.css";
import {
  createExportedInteractionState,
  createV02BundlePayload,
  createV03BundlePayload,
} from "./fixtures";
import { createExactPreview } from "../log-preview/fixtures";

type AnyFunction = (...args: any[]) => any;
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
  timeoutMs = 5000,
): Promise<T> {
  const started = Date.now();
  for (;;) {
    const value = predicate();
    if (value) return value;
    if (Date.now() - started > timeoutMs) {
      const visible = (document.querySelector(".review-page")?.textContent ?? document.body.textContent ?? "")
        .replace(/\s+/g, " ")
        .slice(0, 320);
      const alert = document.querySelector(".review-page__alert")?.textContent ?? "";
      const commands = (w.__TRACE_CALLS__ ?? []).map((call: any) => call.command).join(",");
      throw new Error(
        `Tiempo de espera agotado: ${message}. Alert: ${alert}. Llamadas: ${commands}. Visible: ${visible}`,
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

async function clickNav(text: string): Promise<void> {
  const button = await waitFor(
    () =>
      Array.from(document.querySelectorAll<HTMLButtonElement>(".app-nav__item")).find((item) =>
        (item.textContent ?? "").includes(text),
      ) ?? null,
    `navegación «${text}»`,
  );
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

function detailText(): string {
  return (document.querySelector(".trace-review__detail")?.textContent ?? "").replace(/\s+/g, " ");
}

function selectEvent(index: number): HTMLButtonElement {
  const button = document.querySelector<HTMLButtonElement>(
    `button[data-event-index="${index}"]`,
  );
  if (!button) throw new Error(`No existe el evento ${index} en la línea temporal`);
  button.click();
  return button;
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

async function testV03LocalFlow(rootElement: HTMLElement): Promise<void> {
  const loaderCalls: any[] = [];
  const saveCalls: any[] = [];
  w.__TRACE_CALLS__ = [];
  w.__TRACE_MOCK__ = baseConfig({
    chooseBundle: createV03BundlePayload(),
    loadScreenshot: async (args: any) => {
      loaderCalls.push(args);
      return { dataUrl: PNG_DATA_URL };
    },
    saveReview: async (args: any) => {
      saveCalls.push(args);
      return { ...args.review };
    },
  });
  const root = await mountApp(rootElement);
  try {
    const reviewNav = await waitFor(
      () =>
        Array.from(document.querySelectorAll<HTMLButtonElement>(".app-nav__item")).find((item) =>
          (item.textContent ?? "").includes("Revisar evidencia"),
        ) ?? null,
      "acceso visible de revisión en navegación lateral",
    );
    assert(reviewNav, "debe existir navegación a Revisar evidencia");
    const topbarReview = buttonByText("Revisión de sesión", document.querySelector(".topbar")!);
    assert(topbarReview, "debe existir acceso a revisión en la barra superior");
    reviewNav.click();

    await waitFor(
      () => document.querySelector(".review-page"),
      "página de revisión local",
    );
    assert(
      !w.__TRACE_CALLS__.some((call: any) => call.command === "choose_review_bundle"),
      "entrar a revisión no debe abrir el selector automáticamente",
    );
    await clickButton("Abrir paquete local", document.querySelector(".review-page")!);
    const reviewTitle = await waitFor(
      () =>
        Array.from(document.querySelectorAll(".trace-review__eyebrow")).find((node) =>
          (node.textContent ?? "").includes("TRACE · Revisión v0.3"),
        ),
      "cabecera v0.3",
    );
    assert(reviewTitle, "cabecera v0.3 visible");
    const chooseCall = w.__TRACE_CALLS__.find(
      (call: any) => call.command === "choose_review_bundle",
    );
    assert(chooseCall, "debe invocar choose_review_bundle");
    assert(
      chooseCall.args === undefined,
      "choose_review_bundle no debe recibir rutas ni argumentos del frontend",
    );
    assert(
      document.body.textContent?.includes("1 capturadas · 1 degradadas"),
      "debe mostrar contadores UIA capturadas/degradadas",
    );

    selectEvent(3);
    await waitFor(
      () => detailText().includes("Observación UIA · Capturado"),
      "detalle UIA capturado",
    );
    const capturedDetail = detailText();
    for (const expectedText of [
      "Button",
      "btnSave",
      "Guardar cambios",
      "x=0, y=0 · 3×2 px",
      "Habilitado",
      "Con foco",
      "Seleccionado",
      "Marcado",
      "Expandido",
      "Solo lectura",
    ]) {
      assert(capturedDetail.includes(expectedText), `detalle UIA debe incluir «${expectedText}»`);
    }

    selectEvent(2);
    await waitFor(
      () => detailText().includes("Antes") && detailText().includes("Después"),
      "detalle de clic con fotos",
    );
    await waitFor(
      () =>
        document.querySelectorAll(".trace-review__detail img").length === 2 &&
        Array.from(document.querySelectorAll<HTMLImageElement>(".trace-review__detail img")).every(
          (image) => image.getAttribute("src")?.startsWith("data:image/png;base64,"),
        ),
      "dos fotos por ID cargadas",
    );
    assert(loaderCalls.length > 0, "el loader debe haberse invocado");
    for (const call of loaderCalls) {
      assert(call.token === "token-v03-sintetico", "token correcto en carga de captura");
      assert(
        typeof call.screenshot === "string" && call.screenshot.startsWith("captura-"),
        "solo se envían IDs de captura",
      );
      assert(
        !Object.keys(call).some((key) => key.toLowerCase().includes("path")),
        "la carga de captura no debe incluir rutas",
      );
    }
    const screenshotLoadCalls = w.__TRACE_CALLS__.filter(
      (call: any) => call.command === "load_review_screenshot",
    );
    assert(
      screenshotLoadCalls.every(
        (call: any) => JSON.stringify(Object.keys(call.args).sort()) === '["screenshot","token"]',
      ),
      "load_review_screenshot solo envía token e ID",
    );

    selectEvent(6);
    await waitFor(
      () => detailText().includes("Observación UIA · Tiempo agotado"),
      "detalle UIA degradado",
    );
    const degradedDetail = detailText();
    assert(
      degradedDetail.includes("Observación UIA agotada por tiempo"),
      "debe explicar el estado degradado timeout",
    );
    assert(
      degradedDetail.includes("Sin control asociado"),
      "el estado degradado no debe presentar control",
    );
    assert(!degradedDetail.includes("btnSave"), "no debe reutilizar el control de otro clic");

    const textareas = reviewTextareas();
    assert(textareas.length === 2, "deben existir esperado y observado");
    setNativeValue(textareas[0], "Esperado sintético\nsegunda línea");
    setNativeValue(textareas[1], "Observado sintético");
    await waitFor(
      () =>
        document.querySelector(".trace-review__status")?.textContent?.includes(
          "Cambios sin guardar",
        ),
      "estado sucio tras editar",
    );
    await waitFor(() => document.querySelector(".app-nav__dirty"), "indicador de cambios sin guardar");

    selectEvent(2);
    await waitFor(() => buttonByText("Marcar como bug"), "botón marcar bug");
    await clickButton("Marcar como bug");
    const noteInput = await waitFor(
      () => document.querySelector<HTMLInputElement>(".trace-review__bug-note input"),
      "nota de bug",
    );
    setNativeValue(noteInput, "nota sintética");
    await tick(30);

    await clickButton("Guardar revisión");
    await waitFor(() => saveCalls.length === 1, "llamada save_review");
    await waitFor(
      () => document.querySelector(".trace-review__status")?.textContent?.includes("Revisión guardada"),
      "estado guardado",
    );
    const saveCall = saveCalls[0];
    assert(
      JSON.stringify(Object.keys(saveCall).sort()) === '["review","token"]',
      "save_review solo envía token y revisión",
    );
    assert(saveCall.token === "token-v03-sintetico", "token correcto al guardar");
    assert(saveCall.review.sessionId === "TRACE-20261224-101530", "sessionId en revisión");
    assert(saveCall.review.expected === "Esperado sintético\nsegunda línea", "esperado persistido");
    assert(saveCall.review.observed === "Observado sintético", "observado persistido");
    assert(saveCall.review.bugMarkers.length === 1, "una marca de bug persistida");
    assert(
      saveCall.review.bugMarkers[0].eventIndex === 2 &&
        saveCall.review.bugMarkers[0].atMs === 1250 &&
        saveCall.review.bugMarkers[0].note === "nota sintética",
      "datos de marca de bug correctos",
    );
    assert(
      !JSON.stringify(saveCall).includes("path"),
      "la revisión guardada no incluye rutas",
    );
    await waitFor(() => !document.querySelector(".app-nav__dirty"), "indicador sucio limpio");

    await clickNav("Nueva sesión");
    await waitFor(
      () => document.querySelector("#page-title"),
      "vuelta al espacio de trabajo",
    );
    await clickButton("Revisión de sesión", document.querySelector(".topbar")!);
    await waitFor(
      () => document.querySelector(".trace-review__eyebrow")?.textContent?.includes("v0.3"),
      "reapertura de la vista de revisión",
    );
    await waitFor(() => reviewTextareas().length === 2, "editor reabierto");
    const reopened = reviewTextareas();
    assert(reopened[0].value === "Esperado sintético\nsegunda línea", "esperado conservado al volver");
    assert(reopened[1].value === "Observado sintético", "observado conservado al volver");
    assert(
      document.querySelector('button[data-event-index="2"]')?.className.includes("--bug"),
      "marca de bug conservada al volver",
    );
  } finally {
    await unmount(root, rootElement);
  }
}

async function testV02ExportFlowAndErrors(rootElement: HTMLElement): Promise<void> {
  const loaderCalls: any[] = [];
  const saveCalls: any[] = [];
  const attempts = new Map<string, number>();
  let saveShouldFail = false;
  w.__TRACE_CALLS__ = [];
  w.__TRACE_MOCK__ = baseConfig({
    interactionState: createExportedInteractionState(),
    exportedBundle: createV02BundlePayload(),
    loadScreenshot: async (args: any) => {
      loaderCalls.push(args);
      const count = (attempts.get(args.screenshot) ?? 0) + 1;
      attempts.set(args.screenshot, count);
      if (args.screenshot === "captura-01" && count === 1) {
        throw new Error("fallo sintético de captura");
      }
      return { dataUrl: PNG_DATA_URL };
    },
    saveReview: async (args: any) => {
      saveCalls.push(args);
      if (saveShouldFail) throw new Error("fallo sintético de guardado");
      return { ...args.review };
    },
  });
  const root = await mountApp(rootElement);
  try {
    await clickButton("Revisar evidencia exportada");
    await waitFor(
      () =>
        Array.from(document.querySelectorAll(".trace-review__eyebrow")).some((node) =>
          (node.textContent ?? "").includes("TRACE · Revisión v0.2"),
        ),
      "revisión v0.2 tras exportar",
    );
    const exportedCall = w.__TRACE_CALLS__.find(
      (call: any) => call.command === "open_review_exported",
    );
    assert(exportedCall, "debe abrir el último export con comando backend");
    assert(
      exportedCall.args === undefined,
      "open_review_exported no debe recibir rutas del frontend",
    );
    assert(
      !document.body.textContent?.includes("Observaciones UIA"),
      "v0.2 no debe mostrar metadatos UIA",
    );
    await waitFor(() => reviewTextareas().length === 2, "editor v0.2");
    assert(reviewTextareas()[0].value === "Guardado previo", "review existente cargado");

    selectEvent(1);
    await waitFor(
      () => document.querySelector(".trace-review__shot-placeholder--error"),
      "error de carga de captura",
    );
    await waitFor(
      () => document.body.textContent?.includes("Reintentar"),
      "botón reintentar",
    );
    await clickButton("Reintentar", document.querySelector(".trace-review__detail")!);
    await waitFor(
      () =>
        document.querySelectorAll(".trace-review__detail img").length === 1 &&
        document.querySelector(".trace-review__detail img")?.getAttribute("src")?.startsWith(
          "data:image/png;base64,",
        ),
      "captura recuperada tras reintento",
    );
    assert(
      loaderCalls.filter((call) => call.screenshot === "captura-01").length >= 2,
      "el reintento debe volver a pedir la captura",
    );
    for (const call of loaderCalls) {
      assert(call.token === "token-v02-sintetico", "token v0.2 en carga de captura");
      assert(
        JSON.stringify(Object.keys(call).sort()) === '["screenshot","token"]',
        "carga de captura sin rutas",
      );
    }

    setNativeValue(reviewTextareas()[1], "cambio sin guardar");
    await waitFor(() => document.querySelector(".app-nav__dirty"), "estado sucio en v0.2");
    let confirmResult = false;
    let confirmCalls = 0;
    window.confirm = () => {
      confirmCalls += 1;
      return confirmResult;
    };
    const closeHandler = await waitFor(
      () => (typeof w.__TRACE_CLOSE_HANDLER__ === "function" ? w.__TRACE_CLOSE_HANDLER__ : null),
      "protección de cierre con cambios sin guardar",
    );
    const blockedClose = {
      prevented: false,
      preventDefault() {
        this.prevented = true;
      },
    };
    await closeHandler(blockedClose);
    assert(blockedClose.prevented, "cerrar con cambios sin guardar debe bloquearse si se cancela");
    const allowedClose = {
      prevented: false,
      preventDefault() {
        this.prevented = true;
      },
    };
    confirmResult = true;
    await closeHandler(allowedClose);
    assert(!allowedClose.prevented, "cerrar debe permitirse si se confirma el descarte");
    confirmCalls = 0;
    confirmResult = false;
    await clickNav("Nueva sesión");
    await tick(40);
    assert(document.querySelector(".trace-review"), "cancelar confirmación debe mantener revisión");
    assert(
      reviewTextareas()[1].value === "cambio sin guardar",
      "cancelar no debe perder la edición",
    );
    assert(confirmCalls === 1, "debe pedir confirmación una vez");
    confirmResult = true;
    await clickNav("Nueva sesión");
    await waitFor(() => document.querySelector("#page-title"), "salida tras confirmar descarte");
    assert(confirmCalls === 2, "debe pedir confirmación de nuevo");
    await clickNav("Revisar evidencia");
    await waitFor(() => reviewTextareas().length === 2, "revisión remontada");
    assert(
      reviewTextareas()[1].value === "",
      "al descartar se restaura la última revisión guardada",
    );

    setNativeValue(reviewTextareas()[0], "intento con error");
    await waitFor(() => document.querySelector(".app-nav__dirty"), "sucio antes de error");
    saveShouldFail = true;
    await clickButton("Guardar revisión");
    await waitFor(
      () =>
        document.querySelector(".trace-review__alert")?.textContent?.includes(
          "No se pudo guardar la revisión",
        ),
      "alerta de error de guardado",
    );
    assert(
      reviewTextareas()[0].value === "intento con error",
      "un error de guardado conserva los cambios",
    );
    assert(saveCalls.length === 1, "primer intento de guardado");
    saveShouldFail = false;
    await clickButton("Guardar revisión");
    await waitFor(
      () => document.querySelector(".trace-review__status")?.textContent?.includes("Revisión guardada"),
      "guardado correcto tras reintento",
    );
    assert(saveCalls.length === 2, "segundo intento de guardado");
    assert(saveCalls[1].review.expected === "intento con error", "revisión reintentada");
    assert(
      JSON.stringify(Object.keys(saveCalls[1]).sort()) === '["review","token"]',
      "guardado solo con token y revisión",
    );

    const invalidBundle = createV03BundlePayload();
    const invalidObservation = invalidBundle.session.events[3] as any;
    delete invalidObservation.event.control;
    w.__TRACE_MOCK__.chooseHandler = async () => invalidBundle;
    await clickButton("Abrir otro paquete local", document.querySelector(".review-page")!);
    await waitFor(
      () => document.querySelector(".review-page__alert")?.textContent?.includes("contrato local"),
      "alerta de contrato inválido",
    );
    assert(document.querySelector(".trace-review"), "un paquete inválido no reemplaza al actual");
  } finally {
    await unmount(root, rootElement);
  }
}

async function testSettingsNavigationRespectsPendingEdits(
  rootElement: HTMLElement,
): Promise<void> {
  const originalConfirm = window.confirm;
  const confirmMessages: string[] = [];
  let confirmResult = false;
  try {
    w.__TRACE_CALLS__ = [];
    w.__TRACE_MOCK__ = baseConfig({
      chooseBundle: createV03BundlePayload(),
      logSourceSelection: { selectionId: "selection-nav-1", count: 2 },
      previewLogs: (args: any) => {
        const preview = createExactPreview();
        preview.session_id = args.request.sessionId;
        return { previewId: "preview-nav-1", preview };
      },
    });
    const root = await mountApp(rootElement);
    try {
      await clickNav("Revisar evidencia");
      await waitFor(() => document.querySelector(".review-page"), "vista de revisión");
      await clickButton("Abrir paquete local", document.querySelector(".review-page")!);
      await waitFor(
        () =>
          reviewTextareas().length === 2 &&
          buttonByText("Elegir archivos de log", document.querySelector(".review-page")!),
        "revisión y panel de logs listos",
      );
      window.confirm = (message?: string) => {
        confirmMessages.push(String(message ?? ""));
        return confirmResult;
      };

      setNativeValue(reviewTextareas()[1], "observación pendiente sin guardar");
      await waitFor(
        () => document.querySelector(".app-nav__dirty"),
        "indicador de revisión pendiente",
      );
      confirmResult = false;
      confirmMessages.length = 0;
      const crumb = await waitFor(
        () => buttonByText("Configuración", document.querySelector(".topbar")!),
        "miga Configuración",
      );
      crumb.click();
      await tick(30);
      assert(document.querySelector(".review-page"), "cancelar desde miga conserva la revisión");
      assert(
        !document.querySelector("#settings-page-title"),
        "no debe abrir Configuración al cancelar la edición de notas",
      );
      assert(
        confirmMessages.length === 1 &&
          confirmMessages[0].includes("cambios sin guardar en la revisión"),
        "confirmación de descarte de notas",
      );
      assert(
        reviewTextareas()[1].value === "observación pendiente sin guardar",
        "la nota pendiente permanece intacta al cancelar",
      );
      assert(
        document.querySelector(".app-nav__dirty"),
        "el indicador sucio permanece al cancelar",
      );

      confirmResult = true;
      await clickNav("Configuración");
      await waitFor(
        () => document.querySelector("#settings-page-title"),
        "Configuración tras confirmar notas",
      );
      assert(confirmMessages.length === 2, "segunda confirmación al salir con notas");
      assert(!document.querySelector(".trace-review"), "revisión desmontada tras confirmar notas");
      assert(!document.querySelector(".app-nav__dirty"), "sin cambios pendientes tras descartar");
      assert(
        !w.__TRACE_CALLS__.some((call: any) => call.command === "clear_cli_locations"),
        "la limpieza CLI se realiza al salir de Configuración, no al entrar",
      );

      await clickNav("Nueva sesión");
      await waitFor(() => document.querySelector("#page-title"), "salida de Configuración");
      await waitFor(
        () => w.__TRACE_CALLS__.some((call: any) => call.command === "clear_cli_locations"),
        "limpieza CLI al salir de Configuración",
      );

      await clickNav("Revisar evidencia");
      await waitFor(
        () =>
          document.querySelector(".trace-review") &&
          buttonByText("Elegir archivos de log", document.querySelector(".review-page")!),
        "revisión remontada",
      );
      await clickButton("Elegir archivos de log", document.querySelector(".review-page")!);
      await waitFor(
        () =>
          (document.querySelector(".review-page")?.textContent ?? "").includes(
            "2 archivos seleccionados",
          ),
        "selección de fuentes de logs",
      );
      await clickButton("Generar vista previa", document.querySelector(".review-page")!);
      await waitFor(
        () =>
          (document.querySelector(".review-page")?.textContent ?? "").includes(
            "Mostrando 2 de 2 entradas",
          ),
        "vista previa de logs",
      );
      const logCheckbox = await waitFor(
        () =>
          document.querySelector<HTMLInputElement>(
            'input[aria-label="Adjuntar entrada log-000001"]',
          ),
        "casilla de entrada de log",
      );
      logCheckbox.click();
      await waitFor(
        () =>
          (document.querySelector(".review-page")?.textContent ?? "").includes(
            "1 entrada seleccionada",
          ) && document.querySelector(".app-nav__dirty"),
        "selección de log pendiente",
      );
      assert(reviewTextareas()[1].value === "", "las notas parten limpias tras el descarte");

      confirmResult = false;
      confirmMessages.length = 0;
      await clickNav("Configuración");
      await tick(30);
      assert(
        document.querySelector(".review-page"),
        "cancelar desde lateral conserva la revisión con logs pendientes",
      );
      assert(
        !document.querySelector("#settings-page-title"),
        "no debe abrir Configuración al cancelar logs pendientes",
      );
      assert(
        confirmMessages.length === 1 &&
          confirmMessages[0].includes("cambios sin guardar en la revisión"),
        "confirmación de descarte de logs",
      );
      assert(logCheckbox.checked, "la selección de log permanece intacta al cancelar");
      assert(
        (document.querySelector(".review-page")?.textContent ?? "").includes(
          "1 entrada seleccionada",
        ),
        "el contador de logs permanece intacto al cancelar",
      );

      confirmResult = true;
      const confirmCrumb = await waitFor(
        () => buttonByText("Configuración", document.querySelector(".topbar")!),
        "miga Configuración con logs pendientes",
      );
      confirmCrumb.click();
      await waitFor(
        () => document.querySelector("#settings-page-title"),
        "Configuración tras confirmar logs",
      );
      assert(confirmMessages.length === 2, "segunda confirmación al salir con logs");
      assert(!document.querySelector(".trace-review"), "revisión desmontada tras confirmar logs");
      assert(!document.querySelector(".app-nav__dirty"), "estado sucio limpio tras confirmar logs");
      await waitFor(
        () =>
          w.__TRACE_CALLS__.some(
            (call: any) => call.command === "discard_application_log_preview",
          ),
        "limpieza de vista previa de logs al desmontar",
      );
      await waitFor(
        () =>
          w.__TRACE_CALLS__.some(
            (call: any) => call.command === "discard_log_source_selection",
          ),
        "limpieza de selección de logs al desmontar",
      );
      const previewCall = w.__TRACE_CALLS__.find(
        (call: any) => call.command === "preview_application_logs",
      );
      assert(
        previewCall &&
          previewCall.args.token === "token-v03-sintetico" &&
          previewCall.args.request.sessionId === "TRACE-20261224-101530",
        "vista previa de logs con argumentos opacos",
      );
    } finally {
      await unmount(root, rootElement);
    }
  } finally {
    window.confirm = originalConfirm;
  }
}

async function run(): Promise<void> {
  const rootElement = document.getElementById("root");
  assert(rootElement, "contenedor raíz de la prueba");
  const tests: Array<[string, (rootElement: HTMLElement) => Promise<void>]> = [
    ["v0.3 por selector local, UIA, fotos, edición y guardado", testV03LocalFlow],
    ["v0.2 tras exportar, errores de captura/guardado y protección sin guardar", testV02ExportFlowAndErrors],
    [
      "navegar a Configuración respeta edición pendiente de notas y logs",
      testSettingsNavigationRespectsPendingEdits,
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
  document.title = results.failed === 0 ? "TRACE_REVIEW_UI_OK" : "TRACE_REVIEW_UI_FAIL";
}

void run().catch((error) => {
  results.failed += 1;
  results.errors.push(`Error inesperado: ${error instanceof Error ? error.message : String(error)}`);
  const output = document.getElementById("test-results");
  if (output) {
    output.textContent = btoa(unescape(encodeURIComponent(JSON.stringify(results))));
  }
  document.title = "TRACE_REVIEW_UI_FAIL";
});
