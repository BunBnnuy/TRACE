// Plantilla para una única llamada MCP de JUMP: execute({ code, timeoutMs: 60000 }).
// Sustituye runDir por el directorio real preparado para la corrida.
// Usa exclusivamente APIs públicas documentadas de JUMP:
// launch, focus, uia.find, uia.click, wait, waitForElement, waitForWindowClosed y screenshot.
// No se ejecutó durante la preparación offline (no se lanzó GUI ni se controló el escritorio).

const runDir = "C:\\trace-jump-repro\\run-01";
const appPath = runDir + "\\bin\\TraceJumpReproSynthetic.exe";
const windowTitle = "TRACE-JUMP-REPRO-SOLICITUD";
const steps = [
  { role: "checkbox", name: "Adjuntar comprobante" },
  { role: "checkbox", name: "Revisar direcci\u00f3n" },
  { role: "checkbox", name: "Aceptar condiciones" },
  { role: "button", name: "Registrar comprobaci\u00f3n" }
];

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
  await jump.focus(windowId);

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
    await jump.uia.click(found.found.id);
    await jump.wait(350);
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
    await jump.uia.click(closeButton.found.id);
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
