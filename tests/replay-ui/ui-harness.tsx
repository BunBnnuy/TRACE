import { createRoot, type Root } from "react-dom/client";
import App from "../../src/App";
import { idleReplayState } from "../../src/lib/replay";
import "../../src/styles.css";
import { createV03BundlePayload } from "../review/fixtures";

type AnyRecord = Record<string, any>;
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

function clone<T>(value: T): T {
  return JSON.parse(JSON.stringify(value));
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
      const card = document.querySelector(".replay-card")?.textContent ?? "";
      const alerts = Array.from(document.querySelectorAll('[role="alert"]'))
        .map((node) => node.textContent ?? "")
        .join(" | ");
      const commands = (w.__TRACE_CALLS__ ?? []).map((call: any) => call.command).join(",");
      throw new Error(
        `Tiempo de espera agotado: ${message}. Alertas: ${alerts}. Llamadas: ${commands}. Tarjeta: ${card
          .replace(/\s+/g, " ")
          .slice(0, 360)}`,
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

function idleInteraction() {
  return {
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
  };
}

const WINDOWS = [
  {
    handle: "0x1001",
    title: "Bloc sintético",
    processId: 4201,
    processName: "bloc-sintetico.exe",
    isMinimized: false,
    isForeground: true,
    width: 800,
    height: 600,
  },
  {
    handle: "0x2002",
    title: "Calculadora sintética",
    processId: 4202,
    processName: "calc-sintetica.exe",
    isMinimized: false,
    isForeground: false,
    width: 420,
    height: 360,
  },
];

function mergeReplay(base: AnyRecord, overrides: AnyRecord = {}): AnyRecord {
  return {
    ...base,
    ...overrides,
    config: { ...base.config, ...(overrides.config ?? {}) },
    stats: { ...base.stats, ...(overrides.stats ?? {}) },
    hotkey: { ...base.hotkey, ...(overrides.hotkey ?? {}) },
  };
}

function activeReplay(overrides: AnyRecord = {}): AnyRecord {
  const base = idleReplayState();
  return mergeReplay(base, {
    phase: "active",
    targetTitle: "Bloc sintético",
    targetHandle: "0x1001",
    targetProcessId: 4201,
    elapsedMs: 1200,
    clicks: 1,
    stats: {
      liveEvents: 4,
      liveScreenshots: 2,
      livePngBytes: 4096,
      pendingEvents: 0,
      pendingScreenshots: 0,
      pendingPngBytes: 0,
      retainedEvents: 4,
      retainedScreenshots: 2,
      retainedPngBytes: 4096,
    },
    hotkey: {
      configured: "Ctrl+Alt+B",
      registered: true,
      conflict: false,
      message: null,
    },
    ...overrides,
  });
}

function pendingView(overrides: AnyRecord = {}): AnyRecord {
  return {
    snapshotId: "snapshot-000001",
    sessionId: "replay-000001",
    label: "Fallo al guardar",
    markedAtMs: 3200,
    postContextMs: 1500,
    deadlineAtMs: 4700,
    contextOpen: true,
    capturedPostContextMs: null,
    unsavedSnapshot: false,
    ...overrides,
  };
}

function exportResult(overrides: AnyRecord = {}): AnyRecord {
  return {
    bundleDirectory: "C:\\sintetico\\TRACE-20261228-100000",
    sessionId: "replay-000001",
    snapshotId: "snapshot-000001",
    contractVersion: "0.3",
    sessionJsonPath: "C:\\sintetico\\TRACE-20261228-100000\\session.json",
    sessionMarkdownPath: "C:\\sintetico\\TRACE-20261228-100000\\session.md",
    screenshotCount: 2,
    clickCount: 1,
    eventCount: 7,
    markedAtMs: 3200,
    endedAtMs: 4700,
    postContextRequestedMs: 1500,
    postContextCapturedMs: 1500,
    capturedAt: "2026-12-28T10:00:00.000Z",
    ...overrides,
  };
}

function calls(): AnyRecord[] {
  return (w.__TRACE_CALLS__ ??= []);
}

function callsOf(command: string): AnyRecord[] {
  return calls().filter((call) => call.command === command);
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
  await tick(15);
}

function replayCard(): HTMLElement {
  const card = document.querySelector<HTMLElement>(".replay-card");
  if (!card) throw new Error("No existe la tarjeta de captura retroactiva");
  return card;
}

function replayField(labelText: string): HTMLInputElement {
  const labels = Array.from(replayCard().querySelectorAll<HTMLLabelElement>("label.replay-field"));
  const label = labels.find((item) =>
    (item.querySelector(".capture-field__label")?.textContent ?? "").includes(labelText),
  );
  if (!label) throw new Error(`No existe el campo «${labelText}»`);
  const input = label.querySelector<HTMLInputElement>("input");
  if (!input) throw new Error(`El campo «${labelText}» no tiene input`);
  return input;
}

function replayUiaCheckbox(): HTMLInputElement {
  const labels = Array.from(replayCard().querySelectorAll<HTMLLabelElement>("label"));
  const label = labels.find((item) =>
    (item.textContent ?? "").includes("UI Automation (opcional, opt-in)"),
  );
  if (!label) throw new Error("No existe el checkbox UIA retroactivo");
  const input = label.querySelector<HTMLInputElement>('input[type="checkbox"]');
  if (!input) throw new Error("El checkbox UIA retroactivo no tiene input");
  return input;
}

function replayRecoveryCheckbox(): HTMLInputElement {
  const labels = Array.from(replayCard().querySelectorAll<HTMLLabelElement>("label"));
  const label = labels.find((item) =>
    (item.textContent ?? "").includes("Recuperar historial sin marcar"),
  );
  if (!label) throw new Error("No existe el checkbox de recuperación al cierre");
  const input = label.querySelector<HTMLInputElement>('input[type="checkbox"]');
  if (!input) throw new Error("El checkbox de recuperación al cierre no tiene input");
  return input;
}

function recoveredCloseState(overrides: AnyRecord = {}): AnyRecord {
  return mergeReplay(activeReplay({ recoverUnmarkedOnClose: true }), {
    phase: "stopped",
    stopReason: "target_closed",
    elapsedMs: 3400,
    notice:
      "Cierre detectado: se conservó en memoria una instantánea acotada del historial sin marcar. Puedes guardarla o descartarla explícitamente; no se escribió nada automáticamente.",
    pending: pendingView({
      label: "Cierre detectado",
      postContextMs: 0,
      deadlineAtMs: null,
      contextOpen: false,
      capturedPostContextMs: 0,
      unsavedSnapshot: true,
      recoveredOnClose: true,
    }),
    hotkey: {
      configured: "Ctrl+Alt+B",
      registered: false,
      conflict: false,
      message: null,
    },
    ...overrides,
  });
}

function setInput(element: HTMLInputElement, value: string): void {
  const setter = Object.getOwnPropertyDescriptor(HTMLInputElement.prototype, "value")?.set;
  assert(setter, "setter nativo de input");
  setter.call(element, value);
  element.dispatchEvent(new Event("input", { bubbles: true }));
  element.dispatchEvent(new Event("change", { bubbles: true }));
}

async function selectWindow(title: string): Promise<void> {
  const row = await waitFor(
    () =>
      Array.from(document.querySelectorAll<HTMLButtonElement>(".window-row")).find((button) =>
        (button.textContent ?? "").includes(title),
      ) ?? null,
    `fila de ventana «${title}»`,
  );
  assert(!row.disabled, `la fila «${title}» debe estar habilitada`);
  row.click();
  await tick(20);
}

async function mountApp(rootElement: HTMLElement): Promise<Root> {
  const root = createRoot(rootElement);
  root.render(<App />);
  await waitFor(
    () => calls().some((call) => call.command === "list_windows"),
    "montaje inicial de App",
  );
  await waitFor(() => calls().some((call) => call.command === "get_replay_state"), "estado retroactivo inicial");
  return root;
}

async function unmount(root: Root, rootElement: HTMLElement): Promise<void> {
  root.unmount();
  await tick(40);
  rootElement.innerHTML = "";
}

async function testStartMarkCancelSaveAndReview(rootElement: HTMLElement): Promise<void> {
  const mock: AnyRecord = {
    windows: WINDOWS,
    interactionState: idleInteraction(),
    replayState: idleReplayState(),
    captureDestination: null,
    pngDataUrl: PNG_DATA_URL,
    exportedBundle: createV03BundlePayload(),
  };
  w.__TRACE_CALLS__ = [];
  w.__TRACE_MOCK__ = mock;
  const root = await mountApp(rootElement);
  try {
    await waitFor(() => document.querySelectorAll(".window-row").length === 2, "ventanas sintéticas");
    await selectWindow("Bloc sintético");
    assert(
      !calls().some((call) =>
        [
          "start_replay_session",
          "mark_replay_bug",
          "save_replay_snapshot",
          "pause_replay_session",
        ].includes(call.command),
      ),
      "no debe haber recolección ni acciones retroactivas antes de activar",
    );
    assert(
      !buttonByText("Activar captura retroactiva", replayCard())?.disabled,
      "debe poder activarse con una ventana seleccionada",
    );

    setInput(replayField("Retención (segundos)"), "0");
    await clickButton("Activar captura retroactiva", replayCard());
    await waitFor(
      () => replayCard().textContent?.includes("La retención (segundos) debe estar entre 1 y 600."),
      "validación local de retención",
    );
    assert(callsOf("start_replay_session").length === 0, "no debe invocar start con retención inválida");

    setInput(replayField("Retención (segundos)"), "30");
    setInput(replayField("Memoria máxima (MiB)"), "16");
    setInput(replayField("Máximo de capturas"), "10");
    setInput(replayField("Contexto posterior (ms)"), "1500");
    setInput(replayField("Etiqueta del bug"), "Fallo al guardar");
    setInput(replayField("Atajo global"), "Ctrl+Shift+B");
    replayUiaCheckbox().click();
    await tick(20);

    mock.startReplay = async (args: AnyRecord) => {
      const request = args.request;
      assert(request.handle === "0x1001", "handle enviado al backend");
      assert(request.processId === 4201, "PID enviado al backend");
      assert(request.retentionSeconds === 30, "retención configurable");
      assert(request.maxTotalMb === 16, "límite de memoria configurable");
      assert(request.maxScreenshots === 10, "límite de capturas configurable");
      assert(request.uiaEnabled === true, "UIA opt-in enviado");
      assert(request.hotkey === "Ctrl+Shift+B", "atajo configurado enviado");
      assert(request.label === "Fallo al guardar", "etiqueta enviada");
      assert(request.postContextMs === 1500, "contexto posterior enviado");
      mock.replayState = activeReplay({
        uiaEnabled: true,
        label: "Fallo al guardar",
        postContextMs: 1500,
        clicks: 0,
        stats: {
          liveEvents: 1,
          liveScreenshots: 1,
          livePngBytes: 2048,
          pendingEvents: 0,
          pendingScreenshots: 0,
          pendingPngBytes: 0,
          retainedEvents: 1,
          retainedScreenshots: 1,
          retainedPngBytes: 2048,
        },
        config: {
          durationMs: 30000,
          maxBytes: 16 * 1024 * 1024,
          maxScreenshotBytes: 8 * 1024 * 1024,
          maxScreenshots: 10,
          maxEvents: 2000,
          maxPostContextMs: 60000,
        },
        hotkey: {
          configured: "Ctrl+Shift+B",
          registered: true,
          conflict: false,
          message: null,
        },
      });
      return clone(mock.replayState);
    };

    await clickButton("Activar captura retroactiva", replayCard());
    await waitFor(
      () => replayCard().textContent?.includes("Captura retroactiva grabando · indicador visible"),
      "indicador visible de captura activa",
    );
    assert(callsOf("start_replay_session").length === 1, "start_replay_session una vez");
    assert(replayCard().dataset.replayPhase === "active", "tarjeta en fase active");
    assert(
      buttonByText("Iniciar sesión manual")?.disabled === true,
      "la sesión manual debe quedar bloqueada por exclusión mutua",
    );
    assert(
      buttonByText("Capturar y exportar")?.disabled === true,
      "la captura puntual debe quedar bloqueada durante retroactiva",
    );
    assert(
      replayCard().textContent?.includes("Límite real: 16.0 MiB · 10 capturas"),
      "debe mostrar los límites reales configurados",
    );
    const markButton = await waitFor(
      () => buttonByText("Marcar bug", replayCard()),
      "botón Marcar bug durante activación",
    );
    assert(!markButton.disabled, "Marcar bug debe estar habilitado sin pendiente");

    mock.markReplay = async (args: AnyRecord) => {
      assert(args.request.label === "Fallo al guardar", "etiqueta de marcado");
      assert(args.request.postContextMs === 1500, "contexto posterior de marcado");
      mock.replayState = mergeReplay(mock.replayState, {
        pending: pendingView({ label: args.request.label, postContextMs: args.request.postContextMs }),
        stats: {
          ...mock.replayState.stats,
          retainedEvents: 6,
          pendingEvents: 2,
          pendingScreenshots: 1,
          pendingPngBytes: 2048,
        },
      });
      return clone(mock.replayState);
    };

    await clickButton("Marcar bug", replayCard());
    await waitFor(() => replayCard().textContent?.includes("Instantánea pendiente"), "pendiente visible");
    assert(callsOf("mark_replay_bug").length === 1, "mark_replay_bug llamado una vez");
    assert(
      replayCard().textContent?.includes("Marca: Fallo al guardar") &&
        replayCard().textContent?.includes("contexto posterior 1500 ms"),
      "debe mostrar etiqueta y contexto del pendiente",
    );
    assert(
      buttonByText("Bug pendiente de guardar", replayCard())?.disabled === true,
      "no debe permitirse un segundo marcador pendiente",
    );

    mock.captureDestination = null;
    await clickButton("Guardar paquete", replayCard());
    await waitFor(
      () => replayCard().textContent?.includes("Cancelaste el selector de carpeta"),
      "aviso de cancelación del selector",
    );
    assert(callsOf("choose_capture_destination").length === 1, "selector nativo abierto una vez");
    assert(callsOf("save_replay_snapshot").length === 0, "cancelar no debe guardar ni consumir el pendiente");
    assert(
      replayCard().textContent?.includes("Instantánea pendiente"),
      "la instantánea debe permanecer tras cancelar",
    );

    mock.captureDestination = "C:\\sintetico\\destino";
    mock.saveReplay = async (args: AnyRecord) => {
      assert(args.request.destination === "C:\\sintetico\\destino", "destino elegido enviado");
      mock.replayState = mergeReplay(mock.replayState, {
        pending: null,
        exported: exportResult(),
        stats: {
          ...mock.replayState.stats,
          pendingEvents: 0,
          pendingScreenshots: 0,
          pendingPngBytes: 0,
          retainedEvents: 4,
          retainedScreenshots: 1,
          retainedPngBytes: 2048,
        },
      });
      return clone(mock.replayState);
    };

    await clickButton("Guardar paquete", replayCard());
    await waitFor(
      () => replayCard().textContent?.includes("Paquete retroactivo guardado"),
      "éxito de guardado voluntario",
    );
    assert(callsOf("choose_capture_destination").length === 2, "segundo intento abre selector");
    assert(callsOf("save_replay_snapshot").length === 1, "save_replay_snapshot una vez");
    assert(!replayCard().querySelector(".replay-pending"), "el pendiente se consume tras guardar");
    assert(
      replayCard().textContent?.includes("C:\\sintetico\\TRACE-20261228-100000") &&
        replayCard().textContent?.includes("v0.3 · 1 clics · 2 capturas"),
      "debe mostrar el paquete v0.3 exportado",
    );

    await clickButton("Revisar evidencia retroactiva", replayCard());
    await waitFor(() => document.querySelector(".review-page"), "vista de revisión abierta");
    await waitFor(
      () =>
        Array.from(document.querySelectorAll(".trace-review__eyebrow")).some((node) =>
          (node.textContent ?? "").includes("TRACE · Revisión v0.3"),
        ),
      "revisión v0.3 del paquete retroactivo",
    );
    assert(callsOf("open_review_exported").length === 1, "revisión usa el último paquete exportado");
  } finally {
    await unmount(root, rootElement);
  }
}

async function testPauseResumeOptionsTargetChangeAndDiscard(rootElement: HTMLElement): Promise<void> {
  const mock: AnyRecord = {
    windows: WINDOWS,
    interactionState: idleInteraction(),
    replayState: activeReplay(),
    pngDataUrl: PNG_DATA_URL,
  };
  w.__TRACE_CALLS__ = [];
  w.__TRACE_MOCK__ = mock;
  const root = await mountApp(rootElement);
  try {
    await waitFor(() => document.querySelectorAll(".window-row").length === 2, "ventanas sintéticas");
    await waitFor(
      () => replayCard().textContent?.includes("Captura retroactiva grabando · indicador visible"),
      "estado activo inicial",
    );
    assert(
      replayCard().textContent?.includes("Atajo activo: Ctrl+Alt+B"),
      "atajo activo visible durante grabación",
    );

    mock.pauseReplay = async () => {
      mock.replayState = mergeReplay(mock.replayState, {
        phase: "paused",
        elapsedMs: 1800,
        hotkey: { ...mock.replayState.hotkey, registered: false, conflict: false, message: null },
      });
      return clone(mock.replayState);
    };
    await clickButton("Pausar captura", replayCard());
    await waitFor(
      () => replayCard().textContent?.includes("Captura retroactiva en pausa · indicador visible"),
      "estado en pausa",
    );
    assert(callsOf("pause_replay_session").length === 1, "pause_replay_session llamado");
    assert(
      replayCard().textContent?.includes("Atajo inactivo durante la pausa"),
      "atajo desregistrado en pausa",
    );
    assert(
      !replayCard().textContent?.includes("Marcar bug"),
      "no debe ofrecerse marcar bug en pausa",
    );

    mock.resumeReplay = async () => {
      mock.replayState = mergeReplay(mock.replayState, {
        phase: "active",
        elapsedMs: 2200,
        hotkey: { ...mock.replayState.hotkey, registered: true, conflict: false, message: null },
      });
      return clone(mock.replayState);
    };
    await clickButton("Reanudar captura", replayCard());
    await waitFor(
      () => replayCard().textContent?.includes("Captura retroactiva grabando · indicador visible"),
      "reanudación activa",
    );
    assert(callsOf("resume_replay_session").length === 1, "resume_replay_session llamado");
    assert(
      replayCard().textContent?.includes("Atajo activo: Ctrl+Alt+B"),
      "atajo registrado de nuevo al reanudar",
    );

    mock.updateReplay = async (args: AnyRecord) => {
      const request = args.request;
      if (request.hotkey === "Ctrl+Alt+X") {
        throw "Ese atajo ya está en uso por otra aplicación. Se mantiene el atajo anterior.";
      }
      assert(request.label === "Guardado lento", "etiqueta actualizada");
      assert(request.postContextMs === 2500, "contexto posterior actualizado");
      assert(request.hotkey === "Ctrl+Shift+K", "atajo actualizado");
      mock.replayState = mergeReplay(mock.replayState, {
        label: request.label,
        postContextMs: request.postContextMs,
        hotkey: {
          configured: "Ctrl+Shift+K",
          registered: true,
          conflict: false,
          message: null,
        },
      });
      return clone(mock.replayState);
    };

    setInput(replayField("Etiqueta del bug"), "Guardado lento");
    setInput(replayField("Contexto posterior (ms)"), "2500");
    setInput(replayField("Atajo global"), "Ctrl+Alt+X");
    await clickButton("Aplicar ajustes", replayCard());
    await waitFor(
      () => replayCard().textContent?.includes("ya está en uso por otra aplicación"),
      "conflicto de atajo mostrado",
    );
    assert(replayField("Atajo global").value === "Ctrl+Alt+B", "el atajo anterior se conserva");
    assert(replayField("Etiqueta del bug").value === "Bug marcado", "la etiqueta vuelve al valor vigente");

    setInput(replayField("Etiqueta del bug"), "Guardado lento");
    setInput(replayField("Contexto posterior (ms)"), "2500");
    setInput(replayField("Atajo global"), "Ctrl+Shift+K");
    const updatesBefore = callsOf("update_replay_options").length;
    await clickButton("Aplicar ajustes", replayCard());
    await waitFor(
      () => callsOf("update_replay_options").length === updatesBefore + 1,
      "segunda actualización de opciones",
    );
    await waitFor(
      () => replayCard().textContent?.includes("Atajo activo: Ctrl+Shift+K"),
      "nuevo atajo activo visible",
    );
    assert(
      replayCard().textContent?.includes("Marca:") === false ||
        replayCard().textContent?.includes("Instantánea pendiente") === false,
      "sin pendiente todavía",
    );

    mock.replayState = mergeReplay(mock.replayState, {
      clicks: 2,
      pending: pendingView({
        label: "Guardado lento",
        postContextMs: 2500,
        deadlineAtMs: 5700,
      }),
    });
    mock.markReplay = async () => clone(mock.replayState);
    await clickButton("Marcar bug", replayCard());
    await waitFor(() => replayCard().textContent?.includes("Instantánea pendiente"), "pendiente antes del cambio de objetivo");

    mock.stopReplay = async () => {
      mock.replayState = mergeReplay(mock.replayState, {
        phase: "stopped",
        stopReason: "target_changed",
        hotkey: { ...mock.replayState.hotkey, registered: false, conflict: false, message: null },
      });
      return clone(mock.replayState);
    };

    await selectWindow("Calculadora sintética");
    await waitFor(() => callsOf("stop_replay_session").length === 1, "stop al cambiar de objetivo");
    await waitFor(
      () => replayCard().textContent?.includes("Captura detenida al cambiar de objetivo"),
      "aviso de cambio de objetivo",
    );
    assert(replayCard().dataset.replayPhase === "stopped", "estado detenido tras cambiar objetivo");
    assert(
      replayCard().textContent?.includes("Instantánea pendiente"),
      "la instantánea no se pierde al detener por cambio de objetivo",
    );
    assert(
      buttonByText("Iniciar sesión manual")?.disabled === true,
      "la captura detenida con pendiente sigue bloqueando la sesión manual",
    );
    const rows = Array.from(document.querySelectorAll<HTMLButtonElement>(".window-row"));
    assert(
      rows.find((row) => (row.textContent ?? "").includes("Calculadora sintética"))?.getAttribute("aria-pressed") === "true",
      "la nueva ventana queda seleccionada tras detener la captura",
    );

    mock.discardReplay = async () => {
      mock.replayState = idleReplayState();
      return clone(mock.replayState);
    };
    await clickButton("Descartar sesión y volver a iniciar", replayCard());
    await waitFor(() => callsOf("discard_replay_session").length === 1, "descarte de sesión detenida");
    await waitFor(() => replayCard().dataset.replayPhase === "idle", "vuelta a idle");
    assert(
      !buttonByText("Activar captura retroactiva", replayCard())?.disabled,
      "puede iniciarse otra captura con la nueva ventana seleccionada",
    );
  } finally {
    await unmount(root, rootElement);
  }
}

async function testMutualExclusionAndExternalTargetClosed(rootElement: HTMLElement): Promise<void> {
  const mock: AnyRecord = {
    windows: WINDOWS,
    interactionState: {
      ...idleInteraction(),
      phase: "active",
      destination: "C:\\sintetico\\manual",
      targetTitle: "Bloc sintético",
      targetHandle: "0x1001",
      targetProcessId: 4201,
    },
    replayState: idleReplayState(),
    pngDataUrl: PNG_DATA_URL,
  };
  w.__TRACE_CALLS__ = [];
  w.__TRACE_MOCK__ = mock;
  let root = await mountApp(rootElement);
  try {
    await waitFor(() => document.querySelectorAll(".window-row").length === 2, "ventanas sintéticas");
    await waitFor(
      () => replayCard().textContent?.includes("La sesión manual está abierta"),
      "aviso de exclusión mutua con sesión manual",
    );
    assert(
      buttonByText("Activar captura retroactiva", replayCard())?.disabled === true,
      "no debe poder activarse retroactiva durante sesión manual",
    );
    assert(
      callsOf("start_replay_session").length === 0,
      "no debe intentar activar retroactiva con manual abierta",
    );
  } finally {
    await unmount(root, rootElement);
  }

  let pollCount = 0;
  const stoppedWithPending = mergeReplay(activeReplay(), {
    phase: "stopped",
    stopReason: "target_closed",
    elapsedMs: 3400,
    pending: pendingView({ contextOpen: false, capturedPostContextMs: 0 }),
    hotkey: { configured: "Ctrl+Alt+B", registered: false, conflict: false, message: null },
  });
  const mockStopped: AnyRecord = {
    windows: WINDOWS,
    interactionState: idleInteraction(),
    replayState: activeReplay(),
    pngDataUrl: PNG_DATA_URL,
    getReplayState: async () => {
      pollCount += 1;
      if (pollCount >= 3) {
        mockStopped.replayState = clone(stoppedWithPending);
        return clone(stoppedWithPending);
      }
      return clone(mockStopped.replayState);
    },
  };
  w.__TRACE_CALLS__ = [];
  w.__TRACE_MOCK__ = mockStopped;
  root = await mountApp(rootElement);
  try {
    await waitFor(
      () => replayCard().textContent?.includes("Captura retroactiva grabando · indicador visible"),
      "estado activo antes del cierre externo",
    );
    await waitFor(
      () =>
        replayCard().textContent?.includes(
          "Captura detenida: la ventana objetivo se cerró.",
        ),
      "estado detenido por cierre de objetivo desde el backend",
    );
    await waitFor(
      () => replayCard().textContent?.includes("Instantánea pendiente"),
      "instantánea conservada tras cierre de objetivo",
    );
    assert(
      buttonByText("Guardar paquete", replayCard()) !== null,
      "el paquete aún puede guardarse tras el cierre",
    );
  } finally {
    await unmount(root, rootElement);
  }
}

async function testHotkeyConflictKeepsMarkButton(rootElement: HTMLElement): Promise<void> {
  const mock: AnyRecord = {
    windows: WINDOWS,
    interactionState: idleInteraction(),
    replayState: idleReplayState(),
    pngDataUrl: PNG_DATA_URL,
  };
  w.__TRACE_CALLS__ = [];
  w.__TRACE_MOCK__ = mock;
  const root = await mountApp(rootElement);
  try {
    await waitFor(() => document.querySelectorAll(".window-row").length === 2, "ventanas sintéticas");
    await selectWindow("Bloc sintético");
    mock.startReplay = async () => {
      mock.replayState = activeReplay({
        hotkey: {
          configured: "Ctrl+Alt+B",
          registered: false,
          conflict: true,
          message:
            "El atajo ya está en uso por otra aplicación. No se modificó su registro; usa el botón Marcar bug o elige otro atajo.",
        },
        notice:
          "El atajo elegido está ocupado por otra aplicación. La captura sigue activa y puedes marcar con el botón.",
      });
      return clone(mock.replayState);
    };
    await clickButton("Activar captura retroactiva", replayCard());
    await waitFor(
      () => replayCard().textContent?.includes("Atajo en conflicto: Ctrl+Alt+B"),
      "atajo en conflicto visible",
    );
    assert(
      replayCard().textContent?.includes("ya está en uso por otra aplicación"),
      "explicación de conflicto visible",
    );
    assert(
      replayCard().textContent?.includes("registrado solo mientras graba") === false,
      "no debe afirmar atajo activo si hubo conflicto",
    );
    const markButton = await waitFor(() => buttonByText("Marcar bug", replayCard()), "botón marcar tras conflicto");
    assert(!markButton.disabled, "el botón Marcar bug sigue disponible tras conflicto de atajo");

    mock.markReplay = async (args: AnyRecord) => {
      mock.replayState = mergeReplay(mock.replayState, {
        pending: pendingView({
          label: args.request.label ?? "Bug marcado",
          postContextMs: args.request.postContextMs ?? 3000,
        }),
      });
      return clone(mock.replayState);
    };
    await clickButton("Marcar bug", replayCard());
    await waitFor(() => callsOf("mark_replay_bug").length === 1, "marcado por botón tras conflicto");
    await waitFor(() => replayCard().textContent?.includes("Instantánea pendiente"), "pendiente creado por botón");
  } finally {
    await unmount(root, rootElement);
  }
}

async function testMarkButtonScrollAndHitTesting(rootElement: HTMLElement): Promise<void> {
  const mock: AnyRecord = {
    windows: WINDOWS,
    interactionState: idleInteraction(),
    replayState: idleReplayState(),
    pngDataUrl: PNG_DATA_URL,
  };
  w.__TRACE_CALLS__ = [];
  w.__TRACE_MOCK__ = mock;
  const root = await mountApp(rootElement);
  try {
    await waitFor(() => document.querySelectorAll(".window-row").length === 2, "ventanas sintéticas para layout");
    await selectWindow(WINDOWS[0].title);
    mock.startReplay = async () => {
      mock.replayState = activeReplay({
        uiaEnabled: true,
        label: "Bug sintetico replay",
        postContextMs: 1000,
        clicks: 4,
      });
      return clone(mock.replayState);
    };
    await clickButton("Activar captura retroactiva", replayCard());
    await waitFor(
      () => replayCard().textContent?.includes("Captura retroactiva grabando"),
      "captura activa para probar scroll y hit testing",
    );
    const markButton = await waitFor(
      () => buttonByText("Marcar bug", replayCard()),
      "botón Marcar bug para probar scroll y hit testing",
    );

    const content = document.querySelector<HTMLElement>(".content");
    const statusbar = document.querySelector<HTMLElement>(".statusbar");
    const topbar = document.querySelector<HTMLElement>(".topbar");
    assert(content && statusbar && topbar, "deben existir content, statusbar y topbar");
    const contentOverflow = getComputedStyle(content).overflowY;
    assert(
      contentOverflow === "auto" || contentOverflow === "scroll",
      `.content debe ser el contenedor de scroll, recibió overflow-y=${contentOverflow}`,
    );
    const statusPosition = getComputedStyle(statusbar).position;
    assert(
      statusPosition !== "fixed" && statusPosition !== "sticky" && statusPosition !== "absolute",
      `la statusbar no debe superponerse al contenido; position=${statusPosition}`,
    );

    const topbarRect = topbar.getBoundingClientRect();
    const contentRect = content.getBoundingClientRect();
    const statusbarRect = statusbar.getBoundingClientRect();
    assert(
      contentRect.width > 0 && contentRect.height > 0,
      `el viewport de contenido debe tener tamaño real: ${contentRect.width}x${contentRect.height}`,
    );
    assert(
      contentRect.top >= topbarRect.bottom - 1,
      `topbar y content no deben solaparse: topbar.bottom=${topbarRect.bottom}, content.top=${contentRect.top}`,
    );
    assert(
      contentRect.bottom <= statusbarRect.top + 0.5,
      `content y statusbar no deben solaparse: content.bottom=${contentRect.bottom}, statusbar.top=${statusbarRect.top}`,
    );
    assert(
      content.scrollHeight > content.clientHeight,
      `la vista activa debe requerir scroll normal: scrollHeight=${content.scrollHeight}, clientHeight=${content.clientHeight}`,
    );

    content.scrollTop = 0;
    await tick(40);
    let markRect = markButton.getBoundingClientRect();
    assert(
      markRect.width > 0 && markRect.height > 0,
      `Marcar bug debe tener rect real: ${markRect.width}x${markRect.height}`,
    );
    assert(
      markRect.bottom > contentRect.bottom,
      `Marcar bug debe empezar fuera del viewport para reproducir el scroll de la ronda: bottom=${markRect.bottom}, content.bottom=${contentRect.bottom}`,
    );

    // Reproduce el estado de la ronda: solo la franja superior del botón queda
    // dentro del viewport de scroll; el centro geométrico cae bajo la statusbar.
    const partialVisiblePx = 9;
    content.scrollTop = Math.max(
      0,
      content.scrollTop + markRect.top - (contentRect.bottom - partialVisiblePx),
    );
    await tick(40);
    markRect = markButton.getBoundingClientRect();
    assert(
      markRect.top < contentRect.bottom - 0.5 && markRect.bottom > contentRect.bottom + 0.5,
      `el botón debe quedar recortado parcialmente: top=${markRect.top}, bottom=${markRect.bottom}, content.bottom=${contentRect.bottom}`,
    );
    assert(
      markRect.bottom > statusbarRect.top,
      `el rect del botón recortado se extiende sobre la franja de statusbar: bottom=${markRect.bottom}, statusbar.top=${statusbarRect.top}`,
    );
    const clippedCenter = {
      x: markRect.left + markRect.width / 2,
      y: markRect.top + markRect.height / 2,
    };
    const clippedHit = document.elementFromPoint(clippedCenter.x, clippedCenter.y);
    assert(
      clippedHit !== null && !markButton.contains(clippedHit),
      "con el botón parcialmente recortado, su centro no debe ser golpeable (recorte normal del scroll)",
    );

    // El scroll normal debe poder dejar el botón completamente dentro del
    // viewport de contenido y por encima de la statusbar.
    content.scrollTop = Math.min(
      content.scrollHeight - content.clientHeight,
      content.scrollTop + Math.ceil(markRect.bottom - (contentRect.bottom - 16)),
    );
    await tick(40);
    markRect = markButton.getBoundingClientRect();
    assert(
      markRect.top >= contentRect.top - 0.5 && markRect.bottom <= contentRect.bottom + 0.5,
      `Marcar bug debe quedar completamente visible tras scroll: top=${markRect.top}, bottom=${markRect.bottom}, content=${contentRect.top}-${contentRect.bottom}`,
    );
    assert(
      markRect.bottom <= statusbarRect.top + 0.5,
      `Marcar bug no debe quedar bajo la statusbar tras scroll: bottom=${markRect.bottom}, statusbar.top=${statusbarRect.top}`,
    );

    markButton.focus();
    await tick(20);
    assert(document.activeElement === markButton, "Marcar bug debe poder recibir foco");
    markRect = markButton.getBoundingClientRect();
    assert(
      markRect.top >= contentRect.top - 0.5 && markRect.bottom <= contentRect.bottom + 0.5,
      "el foco no debe sacar a Marcar bug del viewport visible",
    );

    const hitPoints = [
      { x: markRect.left + markRect.width / 2, y: markRect.top + markRect.height / 2 },
      { x: markRect.left + 4, y: markRect.top + 4 },
      { x: markRect.right - 4, y: markRect.bottom - 4 },
    ];
    for (const point of hitPoints) {
      const hit = document.elementFromPoint(point.x, point.y);
      assert(
        hit !== null && markButton.contains(hit),
        `hit testing debe alcanzar Marcar bug en (${point.x}, ${point.y})`,
      );
    }

    let markedByHit = false;
    mock.markReplay = async () => {
      markedByHit = true;
      mock.replayState = mergeReplay(mock.replayState, {
        pending: pendingView({ label: "Bug sintetico replay", postContextMs: 1000 }),
      });
      return clone(mock.replayState);
    };
    const centerPoint = hitPoints[0];
    const centerHit = document.elementFromPoint(centerPoint.x, centerPoint.y);
    assert(centerHit instanceof HTMLElement && markButton.contains(centerHit), "hit testing del centro");
    centerHit.click();
    await waitFor(
      () => markedByHit && callsOf("mark_replay_bug").length === 1,
      "Marcar bug debe activarse mediante el elemento realmente golpeado",
    );
  } finally {
    await unmount(root, rootElement);
  }
}

async function testCloseRecoveryOptInSaveAndResetPerSession(rootElement: HTMLElement): Promise<void> {
  const legacyIdle = idleReplayState();
  delete (legacyIdle as AnyRecord).recoverUnmarkedOnClose;
  const mock: AnyRecord = {
    windows: WINDOWS,
    interactionState: idleInteraction(),
    replayState: legacyIdle,
    pngDataUrl: PNG_DATA_URL,
    exportedBundle: createV03BundlePayload(),
  };
  w.__TRACE_CALLS__ = [];
  w.__TRACE_MOCK__ = mock;
  const root = await mountApp(rootElement);
  try {
    await waitFor(() => document.querySelectorAll(".window-row").length === 2, "ventanas sintéticas");
    await selectWindow("Bloc sintético");
    let checkbox = replayRecoveryCheckbox();
    assert(!checkbox.checked, "recuperación al cierre desactivada por defecto");
    assert(!checkbox.disabled, "recuperación editable antes de activar");
    const initialText = replayCard().textContent ?? "";
    assert(
      initialText.includes("historial no marcado se descarta y se pierde"),
      "debe explicar en español que se pierde el historial no marcado",
    );
    assert(
      initialText.includes("Cierre detectado") &&
        initialText.includes("No se aplica a pausa") &&
        initialText.includes("parada manual") &&
        initialText.includes("cierre de TRACE"),
      "la ayuda debe describir el alcance y los casos excluidos",
    );

    mock.startReplay = async (args: AnyRecord) => {
      assert(
        args.request.recoverUnmarkedOnClose === true,
        "la opción explícita opt-in debe enviarse al backend",
      );
      mock.replayState = activeReplay({ recoverUnmarkedOnClose: true });
      return clone(mock.replayState);
    };
    checkbox.click();
    await tick(20);
    assert(checkbox.checked, "la casilla debe reflejar la opción marcada");
    await clickButton("Activar captura retroactiva", replayCard());
    await waitFor(
      () => replayCard().textContent?.includes("Captura retroactiva grabando"),
      "captura activa con recuperación opt-in",
    );
    assert(callsOf("start_replay_session").length === 1, "start_replay_session una vez");
    checkbox = replayRecoveryCheckbox();
    assert(checkbox.checked, "durante la captura debe mostrarse el opt-in de la sesión");
    assert(checkbox.disabled, "la opción debe quedar bloqueada durante la captura");

    const stopped = recoveredCloseState();
    mock.getReplayState = async () => clone(stopped);
    await waitFor(
      () => replayCard().textContent?.includes("Instantánea recuperada por cierre"),
      "instantánea recuperada visible tras cierre del objetivo",
    );
    const recoveredText = replayCard().textContent ?? "";
    assert(
      recoveredText.includes("Captura detenida: la ventana objetivo se cerró.") &&
        recoveredText.includes("Marca: Cierre detectado") &&
        recoveredText.includes("contexto posterior 0 ms") &&
        recoveredText.includes("(capturado 0 ms)"),
      "debe mostrarse la etiqueta Cierre detectado y el contexto posterior cero",
    );
    assert(
      recoveredText.includes("se conservó en memoria") &&
        recoveredText.includes("no se escribió nada automáticamente") &&
        recoveredText.includes(
          "La instantánea se conservó en memoria porque se detectó el cierre del objetivo",
        ),
      "debe explicarse la recuperación en memoria y la ausencia de escritura automática",
    );
    assert(
      !recoveredText.includes("Marca: Fallo al guardar"),
      "no debe mostrar la etiqueta de bug por defecto en la recuperación",
    );
    assert(buttonByText("Guardar paquete", replayCard()) !== null, "guardado explícito disponible");
    assert(buttonByText("Descartar captura", replayCard()) !== null, "descarte explícito disponible");
    assert(!buttonByText("Marcar bug", replayCard()), "no debe ofrecerse marcar tras el cierre");
    checkbox = replayRecoveryCheckbox();
    assert(checkbox.checked && checkbox.disabled, "opción bloqueada y visible tras el cierre");

    mock.captureDestination = "C:\\sintetico\\recuperada";
    mock.saveReplay = async (args: AnyRecord) => {
      assert(
        args.request.destination === "C:\\sintetico\\recuperada",
        "destino explícito enviado al guardar la recuperada",
      );
      mock.replayState = mergeReplay(mock.replayState, {
        pending: null,
        notice: null,
        exported: exportResult({
          bundleDirectory: "C:\\sintetico\\recuperada\\TRACE-20261228-100500",
          postContextRequestedMs: 0,
          postContextCapturedMs: 0,
          markedAtMs: 3400,
          endedAtMs: 3400,
        }),
      });
      return clone(mock.replayState);
    };
    await clickButton("Guardar paquete", replayCard());
    await waitFor(
      () => replayCard().textContent?.includes("Paquete retroactivo guardado"),
      "guardado voluntario de instantánea recuperada",
    );
    assert(callsOf("save_replay_snapshot").length === 1, "save_replay_snapshot una vez");
    assert(
      callsOf("choose_capture_destination").length === 1,
      "el selector de destino se abre una vez al guardar la recuperada",
    );
    assert(
      !replayCard().querySelector(".replay-pending"),
      "el pendiente recuperado se consume solo tras guardar",
    );
    assert(
      !replayCard().textContent?.includes("Cierre detectado: se conservó en memoria"),
      "el aviso de recuperación se limpia al guardar",
    );

    mock.discardReplay = async () => {
      mock.replayState = idleReplayState();
      return clone(mock.replayState);
    };
    await clickButton("Descartar sesión y volver a iniciar", replayCard());
    await waitFor(() => replayCard().dataset.replayPhase === "idle", "vuelta a idle tras guardar");
    checkbox = replayRecoveryCheckbox();
    await waitFor(
      () => !checkbox.disabled && !checkbox.checked,
      "la opción vuelve a desactivarse para la siguiente sesión",
    );

    mock.startReplay = async (args: AnyRecord) => {
      assert(
        args.request.recoverUnmarkedOnClose === false,
        "una sesión nueva no hereda el opt-in de la anterior",
      );
      mock.replayState = activeReplay({ recoverUnmarkedOnClose: false });
      return clone(mock.replayState);
    };
    await clickButton("Activar captura retroactiva", replayCard());
    await waitFor(
      () => callsOf("start_replay_session").length === 2,
      "segunda activación con opción reiniciada",
    );
    checkbox = replayRecoveryCheckbox();
    assert(checkbox.disabled && !checkbox.checked, "la segunda sesión queda sin recuperación");
  } finally {
    await unmount(root, rootElement);
  }
}

async function testCloseRecoveryDiscardDefaultAndLegacyState(rootElement: HTMLElement): Promise<void> {
  const mockDiscard: AnyRecord = {
    windows: WINDOWS,
    interactionState: idleInteraction(),
    replayState: recoveredCloseState(),
    pngDataUrl: PNG_DATA_URL,
  };
  w.__TRACE_CALLS__ = [];
  w.__TRACE_MOCK__ = mockDiscard;
  let root = await mountApp(rootElement);
  try {
    await waitFor(
      () => replayCard().textContent?.includes("Instantánea recuperada por cierre"),
      "instantánea recuperada para descartar",
    );
    assert(
      replayCard().textContent?.includes("Marca: Cierre detectado"),
      "la recuperada debe etiquetarse como Cierre detectado",
    );
    mockDiscard.discardReplayPending = async () => {
      mockDiscard.replayState = mergeReplay(mockDiscard.replayState, {
        pending: null,
        notice: null,
      });
      return clone(mockDiscard.replayState);
    };
    await clickButton("Descartar captura", replayCard());
    await waitFor(
      () => callsOf("discard_replay_pending").length === 1,
      "descarte explícito de la instantánea recuperada",
    );
    await waitFor(
      () => !replayCard().querySelector(".replay-pending"),
      "pendiente recuperado eliminado tras descartar",
    );
    assert(callsOf("save_replay_snapshot").length === 0, "descartar no debe guardar archivos");
    const afterDiscard = replayCard().textContent ?? "";
    assert(
      !afterDiscard.includes("Cierre detectado: se conservó en memoria") &&
        !afterDiscard.includes("Instantánea recuperada por cierre"),
      "el aviso y el pendiente recuperado desaparecen al descartar",
    );
    assert(
      buttonByText("Descartar sesión y volver a iniciar", replayCard()) !== null,
      "queda el descarte de sesión tras descartar el pendiente",
    );
    const checkbox = replayRecoveryCheckbox();
    assert(checkbox.checked && checkbox.disabled, "la opción de la sesión sigue bloqueada");
  } finally {
    await unmount(root, rootElement);
  }

  const defaultStopped = mergeReplay(activeReplay({ recoverUnmarkedOnClose: false }), {
    phase: "stopped",
    stopReason: "target_closed",
    elapsedMs: 3400,
    pending: null,
    notice: null,
    hotkey: { configured: "Ctrl+Alt+B", registered: false, conflict: false, message: null },
    stats: {
      liveEvents: 0,
      liveScreenshots: 0,
      livePngBytes: 0,
      pendingEvents: 0,
      pendingScreenshots: 0,
      pendingPngBytes: 0,
      retainedEvents: 0,
      retainedScreenshots: 0,
      retainedPngBytes: 0,
    },
  });
  const mockDefault: AnyRecord = {
    windows: WINDOWS,
    interactionState: idleInteraction(),
    replayState: activeReplay({ recoverUnmarkedOnClose: false }),
    pngDataUrl: PNG_DATA_URL,
  };
  w.__TRACE_CALLS__ = [];
  w.__TRACE_MOCK__ = mockDefault;
  root = await mountApp(rootElement);
  try {
    await waitFor(
      () => replayCard().textContent?.includes("Captura retroactiva grabando"),
      "captura activa sin recuperación",
    );
    let checkbox = replayRecoveryCheckbox();
    assert(checkbox.disabled && !checkbox.checked, "opción desactivada durante captura por defecto");
    mockDefault.getReplayState = async () => clone(defaultStopped);
    await waitFor(
      () => replayCard().textContent?.includes("Captura detenida: la ventana objetivo se cerró."),
      "cierre sin recuperación por defecto",
    );
    const stoppedText = replayCard().textContent ?? "";
    assert(
      !stoppedText.includes("Instantánea recuperada por cierre") &&
        !stoppedText.includes("Instantánea pendiente"),
      "sin opt-in no debe aparecer instantánea recuperada",
    );
    assert(
      buttonByText("Guardar paquete", replayCard()) === null &&
        buttonByText("Descartar captura", replayCard()) === null,
      "sin opt-in no hay controles de guardado o descarte de pendiente",
    );
    assert(
      buttonByText("Descartar sesión y volver a iniciar", replayCard()) !== null,
      "solo queda descartar la sesión tras la pérdida por defecto",
    );
    checkbox = replayRecoveryCheckbox();
    assert(checkbox.disabled && !checkbox.checked, "la opción permanece desactivada tras el descarte");
  } finally {
    await unmount(root, rootElement);
  }

  const legacyPendingBase = pendingView({ label: "Marca heredada" });
  delete (legacyPendingBase as AnyRecord).recoveredOnClose;
  const legacyState = mergeReplay(activeReplay(), {
    phase: "stopped",
    stopReason: "target_closed",
    elapsedMs: 2500,
    pending: legacyPendingBase,
    notice: null,
    hotkey: { configured: "Ctrl+Alt+B", registered: false, conflict: false, message: null },
  });
  delete (legacyState as AnyRecord).recoverUnmarkedOnClose;
  const mockLegacy: AnyRecord = {
    windows: WINDOWS,
    interactionState: idleInteraction(),
    replayState: legacyState,
    pngDataUrl: PNG_DATA_URL,
  };
  w.__TRACE_CALLS__ = [];
  w.__TRACE_MOCK__ = mockLegacy;
  root = await mountApp(rootElement);
  try {
    await waitFor(
      () => replayCard().textContent?.includes("Instantánea pendiente"),
      "estado y pendiente antiguos normalizados sin recuperación",
    );
    const legacyText = replayCard().textContent ?? "";
    assert(
      legacyText.includes("Marca: Marca heredada") &&
        !legacyText.includes("Instantánea recuperada por cierre"),
      "un pendiente antiguo no debe mostrarse como recuperado",
    );
    const checkbox = replayRecoveryCheckbox();
    assert(checkbox.disabled && !checkbox.checked, "un estado antiguo carece de opt-in");
  } finally {
    await unmount(root, rootElement);
  }
}

async function run(): Promise<void> {
  const rootElement = document.getElementById("root");
  if (!rootElement) throw new Error("No existe #root");

  const viewportMatch = window.location.search.match(/[?&]viewport=(\d+)x(\d+)/);
  if (viewportMatch) {
    const expectedWidth = Number(viewportMatch[1]);
    const expectedHeight = Number(viewportMatch[2]);
    if (window.innerWidth !== expectedWidth || window.innerHeight !== expectedHeight) {
      throw new Error(
        `Viewport headless inesperado: ${window.innerWidth}x${window.innerHeight}; esperado ${expectedWidth}x${expectedHeight}`,
      );
    }
  }

  const tests: Array<[string, (root: HTMLElement) => Promise<void>]> = [
    ["inicio, marcado, cancelación del selector, guardado y revisión", testStartMarkCancelSaveAndReview],
    ["pausa, reanudación, opciones, cambio de objetivo y descarte", testPauseResumeOptionsTargetChangeAndDiscard],
    ["exclusión mutua y cierre externo del objetivo", testMutualExclusionAndExternalTargetClosed],
    ["conflicto de atajo sin bloquear el botón de marcado", testHotkeyConflictKeepsMarkButton],
    ["scroll normal y hit testing de Marcar bug en ventana de ronda y mínima", testMarkButtonScrollAndHitTesting],
    ["recuperación opt-in al cierre: opción, bloqueo, guardado y reinicio por sesión", testCloseRecoveryOptInSaveAndResetPerSession],
    ["recuperación al cierre: descarte, pérdida por defecto y estado antiguo", testCloseRecoveryDiscardDefaultAndLegacyState],
  ];
  for (const [name, test] of tests) {
    try {
      await test(rootElement);
      results.passed += 1;
      results.completed.push(name);
    } catch (error) {
      results.failed += 1;
      const message = error instanceof Error ? `${name}: ${error.message}` : `${name}: ${String(error)}`;
      results.errors.push(message);
    }
  }
  const output = document.getElementById("test-results");
  if (output) output.textContent = btoa(unescape(encodeURIComponent(JSON.stringify(results))));
}

void run().catch((error) => {
  results.failed += 1;
  results.errors.push(error instanceof Error ? error.stack ?? error.message : String(error));
  const output = document.getElementById("test-results");
  if (output) output.textContent = btoa(unescape(encodeURIComponent(JSON.stringify(results))));
});
