// Plantilla para una única llamada MCP de JUMP: execute({ code, timeoutMs: 60000 }).
// Sustituye runDir por el directorio real preparado para la corrida.
// Usa exclusivamente APIs públicas documentadas de JUMP:
// launch, focus, waitForFocus, state, uia.find, click, wait, waitForElement,
// waitForWindowClosed y screenshot.
// La ronda gráfica usó los pasos conocidos de este caso, no una prueba ciega.
// Antes de cada clic físico (incluido Cerrar ventana) valida el rectángulo del
// control contra la ventana, comprueba el primer plano inmediatamente antes del
// clic y no pulsa si el foco se perdió.

const runDir = "C:\\trace-jump-repro\\run-01";
const appPath = runDir + "\\bin\\TraceJumpReproSynthetic.exe";
const windowTitle = "TRACE-JUMP-REPRO-SOLICITUD";
const steps = [
  { role: "checkbox", name: "Adjuntar comprobante" },
  { role: "checkbox", name: "Revisar direcci\u00f3n" },
  { role: "checkbox", name: "Aceptar condiciones" },
  { role: "button", name: "Registrar comprobaci\u00f3n" }
];

function validRect(rect) {
  return !!rect &&
    typeof rect === "object" &&
    Number.isFinite(rect.x) &&
    Number.isFinite(rect.y) &&
    Number.isFinite(rect.width) &&
    Number.isFinite(rect.height) &&
    rect.width > 0 &&
    rect.height > 0;
}

function clickPointFor(element, windowRect, label) {
  if (!validRect(windowRect)) {
    throw new Error("Rectángulo de ventana inválido antes de " + label);
  }
  const rect = element && element.rect;
  if (!validRect(rect)) {
    throw new Error("Rectángulo de control inválido para " + label);
  }
  if (
    rect.x < windowRect.x ||
    rect.y < windowRect.y ||
    rect.x + rect.width > windowRect.x + windowRect.width ||
    rect.y + rect.height > windowRect.y + windowRect.height
  ) {
    throw new Error("El rectángulo del control queda fuera de la ventana para " + label);
  }
  const x = Math.round(rect.x + rect.width / 2);
  const y = Math.round(rect.y + rect.height / 2);
  if (
    x < windowRect.x ||
    x >= windowRect.x + windowRect.width ||
    y < windowRect.y ||
    y >= windowRect.y + windowRect.height
  ) {
    throw new Error("El centro del control queda fuera de la ventana para " + label);
  }
  return { x: x, y: y };
}

async function clickIfFocused(windowId, windowRect, element, label) {
  const point = clickPointFor(element, windowRect, label);
  const current = await jump.state();
  if (!current.foreground || current.foreground.id !== windowId) {
    throw new Error("La ventana sintética perdió el primer plano antes de " + label);
  }
  await jump.click(point.x, point.y, {
    screen: true,
    button: "left",
    count: 1,
    holdMs: 80
  });
  return point;
}

async function runMode(mode) {
  const resultPath = runDir + "\\results\\" + mode + ".json";
  const launch = await jump.launch(appPath, {
    args: "--mode " + mode + " --result \"" + resultPath + "\"",
    waitForWindow: { title: windowTitle },
    timeoutMs: 15000
  });
  if (!launch.found || !launch.window) {
    throw new Error("No se abrió la ventana sintética para el modo " + mode);
  }
  const windowId = launch.window.id;
  const windowRect = launch.window.rect;
  if (!validRect(windowRect)) {
    throw new Error("La ventana sintética no expuso un rectángulo válido para el modo " + mode);
  }
  await jump.focus(windowId);
  const focus = await jump.waitForFocus({ id: windowId }, { timeoutMs: 5000 });
  if (!focus.focused || focus.focused.id !== windowId) {
    throw new Error("La ventana sintética no quedó en primer plano para el modo " + mode);
  }
  await jump.wait(300);

  const initial = await jump.waitForElement({
    window: windowId,
    role: "button",
    name: "Confirmar env\u00edo",
    enabled: false,
    timeoutMs: 5000
  });
  if (!initial.found) {
    throw new Error("Confirmar envío no estaba deshabilitado al inicio en modo " + mode);
  }

  for (const step of steps) {
    const found = await jump.uia.find({
      window: windowId,
      role: step.role,
      name: step.name
    });
    if (!found.found) {
      throw new Error("No se encontró el control: " + step.name);
    }
    if (!found.found.enabled) {
      throw new Error("El control está deshabilitado: " + step.name);
    }
    await clickIfFocused(windowId, windowRect, found.found, "el control " + step.name);
    await jump.wait(600);
  }

  const registered = await jump.waitForElement({
    window: windowId,
    role: "text",
    name: "Comprobación registrada",
    timeoutMs: 5000
  });
  if (!registered.found) {
    throw new Error("La app no confirmó el registro de la comprobación en modo " + mode);
  }

  const confirm = await jump.uia.find({
    window: windowId,
    role: "button",
    name: "Confirmar env\u00edo"
  });
  const requirements = await jump.uia.find({
    window: windowId,
    role: "text",
    name: "Requisitos completos"
  });
  const shot = await jump.screenshot({ window: windowId });

  const closeButton = await jump.uia.find({
    window: windowId,
    role: "button",
    name: "Cerrar ventana"
  });
  let closed = false;
  if (closeButton.found) {
    await clickIfFocused(windowId, windowRect, closeButton.found, "Cerrar ventana");
    const closeResult = await jump.waitForWindowClosed(windowId, { timeoutMs: 5000 });
    closed = !!closeResult.closed;
  }

  return {
    mode: mode,
    clickedSteps: steps.map(function (step) { return step.name; }),
    initialConfirmEnabled: initial.found.enabled,
    confirmEnabledAfterSequence: confirm.found ? confirm.found.enabled : null,
    requirementsText: requirements.found ? requirements.found.name : null,
    screenshot: { width: shot.width, height: shot.height, mime: shot.mime, jpegBytes: shot.jpegBytes },
    windowClosed: closed
  };
}

const buggy = await runMode("buggy");
const fixed = await runMode("fixed");
return { buggy: buggy, fixed: fixed };
