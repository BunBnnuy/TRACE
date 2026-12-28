import { createRoot, type Root } from "react-dom/client";
import {
  MAX_IMAGE_DIMENSION,
  MAX_REGIONS,
  PRIVACY_CONFIRM_ERROR_MESSAGE,
  PRIVACY_LIMIT_MESSAGE,
  PrivacyContractError,
  PrivacyRegionsEditor,
  clampRectOutward,
  clientToImagePoint,
  createCenteredRegion,
  formatRegionCount,
  imageRectFromPoints,
  isPixelRegionInsideImage,
  isValidImageUrl,
  isValidScreenshotId,
  moveRegionRect,
  normalizePrivacySuggestions,
  resizeRegionRect,
  updateRegionField,
  validatePrivacyScreenshot,
  type ImagePoint,
  type PixelRegion,
  type PrivacyRegionConfirmation,
  type PrivacyRegionsEditorProps,
  type PrivacyScreenshot,
  type PrivacySuggestedRegion,
  type RegionField,
} from "../../src/features/privacy";
import {
  CALLBACK_SECRET_SENTINEL,
  IMAGE_HEIGHT,
  IMAGE_URL,
  IMAGE_URL_2,
  IMAGE_WIDTH,
  SCREENSHOT,
  SCREENSHOT_2,
  SHOT_ID,
  SHOT_ID_2,
  SUGGESTIONS,
  SUGGESTIONS_2,
  makeManySuggestions,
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

function assertIncludesText(scope: ParentNode, expected: string): void {
  const text = scopeText(scope);
  assert(
    text.includes(expected),
    `Se esperaba encontrar "${expected}" en: ${text.slice(0, 360)}`,
  );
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
  timeoutMs = 8000,
): Promise<T> {
  const started = Date.now();
  for (;;) {
    const value = predicate();
    if (value) return value;
    if (Date.now() - started > timeoutMs) {
      const visible = cleanText(
        document.querySelector(".trace-privacy")?.textContent ??
          document.body.textContent ??
          "",
      ).slice(0, 620);
      throw new Error(`Tiempo de espera agotado: ${message}. Visible: ${visible}`);
    }
    await tick(15);
  }
}

function captureContractError(fn: () => unknown): PrivacyContractError {
  try {
    fn();
  } catch (error) {
    if (error instanceof PrivacyContractError) return error;
    throw new Error(
      `Se esperaba PrivacyContractError y se recibió ${error instanceof Error ? error.name : typeof error}`,
    );
  }
  throw new Error("Se esperaba PrivacyContractError y no se lanzó");
}

interface MountedEditor {
  container: HTMLElement;
  render: (props: PrivacyRegionsEditorProps) => Promise<void>;
  unmount: () => Promise<void>;
}

async function mountEditor(
  props: PrivacyRegionsEditorProps,
  width = 620,
): Promise<MountedEditor> {
  const host = requireElement<HTMLElement>(document, "#root", "Contenedor raíz");
  const container = document.createElement("div");
  container.style.width = `${width}px`;
  container.style.maxWidth = "100%";
  host.appendChild(container);
  const root: Root = createRoot(container);
  root.render(<PrivacyRegionsEditor {...props} />);
  await tick(35);
  return {
    container,
    render: async (nextProps) => {
      root.render(<PrivacyRegionsEditor {...nextProps} />);
      await tick(35);
    },
    unmount: async () => {
      root.unmount();
      await tick(25);
      container.remove();
    },
  };
}

function baseProps(
  overrides: Partial<PrivacyRegionsEditorProps> = {},
): PrivacyRegionsEditorProps {
  return {
    screenshot: SCREENSHOT,
    suggestions: SUGGESTIONS,
    onConfirmRegions: () => {},
    ...overrides,
  };
}

function actionButton(container: ParentNode, action: string): HTMLButtonElement {
  return requireElement<HTMLButtonElement>(
    container,
    `[data-action="${action}"]`,
    `Botón de acción ${action}`,
  );
}

function confirmCheckbox(container: ParentNode): HTMLInputElement {
  return requireElement<HTMLInputElement>(
    container,
    '[data-role="confirm-checkbox"]',
    "Checkbox de confirmación",
  );
}

function regionRows(container: ParentNode): HTMLElement[] {
  return queryAll<HTMLElement>(container, '[data-role="regions-list"] > li');
}

function regionRow(container: ParentNode, index: number): HTMLElement {
  return requireElement<HTMLElement>(
    container,
    `li[data-region-index="${index}"]`,
    `Fila de región ${index}`,
  );
}

function regionFieldInput(
  container: ParentNode,
  index: number,
  field: RegionField,
): HTMLInputElement {
  return requireElement<HTMLInputElement>(
    regionRow(container, index),
    `input[data-field="${field}"]`,
    `Campo ${field} de región ${index}`,
  );
}

function regionFields(container: ParentNode, index: number): PixelRegion {
  return {
    x: Number(regionFieldInput(container, index, "x").value),
    y: Number(regionFieldInput(container, index, "y").value),
    width: Number(regionFieldInput(container, index, "width").value),
    height: Number(regionFieldInput(container, index, "height").value),
  };
}

function regionBlocks(container: ParentNode): HTMLElement[] {
  return queryAll<HTMLElement>(container, '[data-role="region-block"]');
}

function suggestionRows(container: ParentNode): HTMLElement[] {
  return queryAll<HTMLElement>(
    container,
    '[data-role="suggestions-list"] > li',
  );
}

function setNativeInputValue(input: HTMLInputElement, value: string): void {
  const setter = Object.getOwnPropertyDescriptor(
    HTMLInputElement.prototype,
    "value",
  )?.set;
  if (setter) setter.call(input, value);
  else input.value = value;
  input.dispatchEvent(new Event("input", { bubbles: true }));
}

async function setRegionField(
  container: ParentNode,
  index: number,
  field: RegionField,
  value: string | number,
): Promise<void> {
  const input = regionFieldInput(container, index, field);
  setNativeInputValue(input, String(value));
  await tick(25);
}

async function clickAction(container: ParentNode, action: string): Promise<void> {
  const button = actionButton(container, action);
  button.click();
  await tick(25);
}

async function setConfirmChecked(
  container: ParentNode,
  checked: boolean,
): Promise<void> {
  const box = confirmCheckbox(container);
  if (box.checked !== checked) {
    box.click();
    await tick(20);
  }
  await waitFor(
    () => confirmCheckbox(container).checked === checked,
    `estado ${String(checked)} de la confirmación`,
  );
}

async function confirmRegions(container: ParentNode): Promise<void> {
  await setConfirmChecked(container, true);
  const button = actionButton(container, "confirm-regions");
  assert(!button.disabled, "botón de confirmación habilitado tras marcar la casilla");
  button.click();
  await tick(25);
}

function dispatchPointer(
  target: EventTarget,
  type: string,
  init: PointerEventInit,
): void {
  target.dispatchEvent(
    new PointerEvent(type, {
      bubbles: true,
      cancelable: true,
      pointerId: 1,
      pointerType: "mouse",
      isPrimary: true,
      ...init,
    }),
  );
}

async function dragOnCanvas(
  container: ParentNode,
  screenshot: PrivacyScreenshot,
  start: ImagePoint,
  end: ImagePoint,
  pointerId = 1,
): Promise<void> {
  const stage = requireElement<HTMLElement>(container, '[data-role="canvas"]');
  const rect = stage.getBoundingClientRect();
  assert(rect.width > 0 && rect.height > 0, "lienzo con tamaño visible");
  const toClient = (point: ImagePoint): { clientX: number; clientY: number } => ({
    clientX: rect.left + (point.x / screenshot.width) * rect.width,
    clientY: rect.top + (point.y / screenshot.height) * rect.height,
  });
  const startClient = toClient(start);
  const endClient = toClient(end);
  dispatchPointer(stage, "pointerdown", {
    pointerId,
    button: 0,
    buttons: 1,
    ...startClient,
  });
  await tick(25);
  dispatchPointer(stage, "pointermove", {
    pointerId,
    button: -1,
    buttons: 1,
    ...endClient,
  });
  await tick(15);
  dispatchPointer(stage, "pointerup", {
    pointerId,
    button: 0,
    buttons: 0,
    ...endClient,
  });
  await tick(30);
}

async function pressCanvasKey(
  container: ParentNode,
  key: string,
  options: {
    shiftKey?: boolean;
    altKey?: boolean;
    ctrlKey?: boolean;
    metaKey?: boolean;
  } = {},
): Promise<void> {
  const stage = requireElement<HTMLElement>(container, '[data-role="canvas"]');
  stage.focus();
  const event = new KeyboardEvent("keydown", {
    key,
    bubbles: true,
    cancelable: true,
    ...options,
  });
  stage.dispatchEvent(event);
  await tick(20);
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
      } else if (
        typeof CSSKeyframesRule !== "undefined" &&
        rule instanceof CSSKeyframesRule
      ) {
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

/* 1. Contrato, coordenadas, helpers y CSS acotado --------------------------- */

async function testContractCoordinatesAndScopedCss(): Promise<void> {
  assertEqual(MAX_REGIONS, 1024, "máximo de regiones de trace-privacy");
  assertEqual(MAX_IMAGE_DIMENSION, 32_768, "dimensión máxima de trace-privacy");
  assertDeepEqual(
    validatePrivacyScreenshot(SCREENSHOT),
    SCREENSHOT,
    "captura válida normalizada",
  );
  assertEqual(
    validatePrivacyScreenshot({ ...SCREENSHOT, extra: "ignorado" }).id,
    SHOT_ID,
    "campos extra ignorados en la captura",
  );
  assert(isValidScreenshotId("shot-privacidad-01"), "id de captura válido");
  for (const invalid of ["", "../PersonaPrivada", "con espacio", "a".repeat(65)]) {
    assert(!isValidScreenshotId(invalid), `id inválido rechazado: ${invalid}`);
  }
  assert(isValidImageUrl(IMAGE_URL), "data URL de imagen válida");
  assert(
    isValidImageUrl(`data:image/png;base64,${"A".repeat(4 * 1024 * 1024)}`),
    "data URL de una captura de varios MiB válida",
  );
  for (const invalid of ["", "   ", "data:image/png;base64,AA\nBB"]) {
    assert(!isValidImageUrl(invalid), "URL de imagen inválida rechazada");
  }

  const badId = captureContractError(() =>
    validatePrivacyScreenshot({ ...SCREENSHOT, id: "../PersonaPrivada" }),
  );
  assertEqual(badId.path, "screenshot.id", "ruta de id inválido");
  assert(
    !badId.message.includes("PersonaPrivada"),
    "el error de id no repite el valor crudo",
  );
  assertEqual(
    captureContractError(() =>
      validatePrivacyScreenshot({ ...SCREENSHOT, imageUrl: "" }),
    ).path,
    "screenshot.imageUrl",
    "ruta de URL inválida",
  );
  assertEqual(
    captureContractError(() =>
      validatePrivacyScreenshot({ ...SCREENSHOT, width: 0 }),
    ).path,
    "screenshot.width",
    "ruta de ancho inválido",
  );
  assertEqual(
    captureContractError(() =>
      validatePrivacyScreenshot({ ...SCREENSHOT, height: MAX_IMAGE_DIMENSION + 1 }),
    ).path,
    "screenshot.height",
    "ruta de alto excesivo",
  );
  assertEqual(
    captureContractError(() => validatePrivacyScreenshot(null)).path,
    "screenshot",
    "captura no objeto rechazada",
  );
  assertEqual(
    captureContractError(() =>
      normalizePrivacySuggestions("no-es-lista", IMAGE_WIDTH, IMAGE_HEIGHT),
    ).path,
    "suggestions",
    "sugerencias no lista rechazadas",
  );

  assertDeepEqual(
    clampRectOutward(10.2, 20.4, 100.1, 30.3, 1280, 720),
    { x: 10, y: 20, width: 101, height: 31 },
    "redondeo hacia fuera de rectángulo",
  );
  assertDeepEqual(
    clampRectOutward(-10, -5, 30, 20, 1280, 720),
    { x: 0, y: 0, width: 20, height: 15 },
    "recorte por borde superior izquierdo",
  );
  assertDeepEqual(
    clampRectOutward(1270, 700, 50, 50, 1280, 720),
    { x: 1270, y: 700, width: 10, height: 20 },
    "recorte por borde inferior derecho",
  );
  assertEqual(
    clampRectOutward(1300, 800, 10, 10, 1280, 720),
    null,
    "rectángulo totalmente fuera se descarta",
  );
  assertEqual(
    clampRectOutward(10, 10, 0, 10, 1280, 720),
    null,
    "rectángulo de ancho cero se descarta",
  );
  const edge = clampRectOutward(1279, 719, 1, 1, 1280, 720);
  assert(edge && isPixelRegionInsideImage(edge, 1280, 720), "borde semiabierto válido");
  assertDeepEqual(edge, { x: 1279, y: 719, width: 1, height: 1 }, "último píxel");
  assert(
    isPixelRegionInsideImage({ x: 1080, y: 620, width: 200, height: 100 }, 1280, 720),
    "límite derecho e inferior exactos permitidos",
  );
  assert(
    !isPixelRegionInsideImage({ x: 1081, y: 620, width: 200, height: 100 }, 1280, 720),
    "desborde derecho rechazado",
  );

  assertDeepEqual(
    imageRectFromPoints({ x: 201.25, y: 80.75 }, { x: 512.5, y: 241.25 }, 1280, 720),
    { x: 201, y: 80, width: 312, height: 162 },
    "rectángulo desde puntos fraccionarios",
  );
  assertDeepEqual(
    imageRectFromPoints({ x: 512.5, y: 241.25 }, { x: 201.25, y: 80.75 }, 1280, 720),
    { x: 201, y: 80, width: 312, height: 162 },
    "rectángulo invertido normalizado",
  );
  assertDeepEqual(
    imageRectFromPoints({ x: -50, y: -20 }, { x: 2000, y: 1000 }, 1280, 720),
    { x: 0, y: 0, width: 1280, height: 720 },
    "recorte de extremos fuera de imagen",
  );
  assertEqual(
    imageRectFromPoints({ x: 1500, y: 900 }, { x: 1600, y: 1000 }, 1280, 720),
    null,
    "arrastre totalmente fuera no crea región",
  );
  assertEqual(
    imageRectFromPoints({ x: 50, y: 50 }, { x: 50, y: 50 }, 1280, 720),
    null,
    "arrastre vacío no crea región",
  );

  const stage = { left: 100, top: 50, width: 640, height: 360 };
  assertDeepEqual(
    clientToImagePoint(420, 230, stage, 1280, 720),
    { x: 640, y: 360 },
    "conversión de pantalla escalada a píxeles",
  );
  assertDeepEqual(
    clientToImagePoint(-100, -100, stage, 1280, 720),
    { x: 0, y: 0 },
    "recorte de punto negativo",
  );
  assertDeepEqual(
    clientToImagePoint(2000, 2000, stage, 1280, 720),
    { x: 1280, y: 720 },
    "recorte de punto más allá del borde",
  );
  assertDeepEqual(
    clientToImagePoint(10, 10, { left: 0, top: 0, width: 0, height: 0 }, 1280, 720),
    { x: 0, y: 0 },
    "lienzo sin tamaño no divide por cero",
  );

  const normalized = normalizePrivacySuggestions(
    [
      SUGGESTIONS[0],
      { label: "Control parcial sintético", x: 1260, y: 700, width: 100, height: 50 },
      { x: "malo", y: 0, width: 10, height: 10 },
      { x: 0, y: 0, width: 0, height: 10 },
      { x: -50, y: -20, width: 30, height: 10 },
      {
        label: "  Etiqueta\u0000   con espacios largos  ",
        x: 0.2,
        y: 0.8,
        width: 10.1,
        height: 10.2,
      },
    ],
    IMAGE_WIDTH,
    IMAGE_HEIGHT,
  );
  assertEqual(normalized.ignored, 3, "sugerencias inválidas contadas");
  assertEqual(normalized.suggestions.length, 3, "sugerencias válidas normalizadas");
  assertDeepEqual(
    normalized.suggestions[0]?.rect,
    { x: 100, y: 120, width: 240, height: 32 },
    "sugerencia exacta conservada",
  );
  assertDeepEqual(
    normalized.suggestions[1]?.rect,
    { x: 1260, y: 700, width: 20, height: 20 },
    "sugerencia parcial recortada a la imagen",
  );
  assertDeepEqual(
    normalized.suggestions[2]?.rect,
    { x: 0, y: 0, width: 11, height: 11 },
    "sugerencia fraccionaria redondeada hacia fuera",
  );
  assertEqual(
    normalized.suggestions[2]?.label,
    "Etiqueta con espacios largos",
    "etiqueta de sugerencia saneada",
  );
  assertDeepEqual(
    normalizePrivacySuggestions(undefined, IMAGE_WIDTH, IMAGE_HEIGHT),
    { suggestions: [], ignored: 0 },
    "sugerencias opcionales ausentes",
  );

  assertDeepEqual(
    createCenteredRegion(1280, 720),
    { x: 480, y: 270, width: 320, height: 180 },
    "región centrada por defecto",
  );
  assertDeepEqual(
    createCenteredRegion(1, 1),
    { x: 0, y: 0, width: 1, height: 1 },
    "región centrada mínima",
  );
  const baseRect: PixelRegion = { x: 100, y: 100, width: 200, height: 100 };
  assertEqual(
    updateRegionField(baseRect, "x", 2000, 1280, 720).x,
    1080,
    "campo X acotado al borde derecho",
  );
  assertEqual(
    updateRegionField(baseRect, "x", -5, 1280, 720).x,
    0,
    "campo X acotado al borde izquierdo",
  );
  assertEqual(
    updateRegionField(baseRect, "width", 5000, 1280, 720).width,
    1180,
    "campo Ancho acotado a la imagen",
  );
  assertEqual(
    updateRegionField(baseRect, "width", 0, 1280, 720).width,
    1,
    "campo Ancho mínimo 1 px",
  );
  assertEqual(
    updateRegionField(baseRect, "height", 9999, 1280, 720).height,
    620,
    "campo Alto acotado a la imagen",
  );
  assertEqual(
    updateRegionField(baseRect, "y", Number.NaN, 1280, 720).y,
    100,
    "valor no finito no altera el campo",
  );
  assertDeepEqual(
    moveRegionRect(baseRect, -1000, 1000, 1280, 720),
    { x: 0, y: 620, width: 200, height: 100 },
    "movimiento acotado a la imagen",
  );
  assertDeepEqual(
    resizeRegionRect(baseRect, 5000, -5000, 1280, 720),
    { x: 100, y: 100, width: 1180, height: 1 },
    "redimensionado acotado a la imagen",
  );

  const css = collectBrowserCss();
  assert(
    css.selectors.length >= 40,
    `CSS acotado cargado (${css.selectors.length} selectores)`,
  );
  for (const selector of css.selectors) {
    assert(
      selector.startsWith(".trace-privacy"),
      `Selector CSS fuera de ámbito: ${selector}`,
    );
  }
  for (const keyframe of css.keyframes) {
    assert(
      keyframe.startsWith("trace-privacy-"),
      `Keyframes sin prefijo local: ${keyframe}`,
    );
  }
}

/* 2. Estado inicial, copia y accesibilidad ---------------------------------- */

async function testInitialStateCopyAndAccessibility(): Promise<void> {
  const calls: PrivacyRegionConfirmation[] = [];
  const mounted = await mountEditor(
    baseProps({
      onConfirmRegions: (confirmation) => {
        calls.push(clone(confirmation));
      },
    }),
  );
  try {
    const { container } = mounted;
    const root = requireElement<HTMLElement>(container, ".trace-privacy");
    assertEqual(
      queryText(container, "h2"),
      "Regiones sensibles de la captura",
      "título por defecto",
    );
    assertIncludesText(root, "no usa red");
    const note = requireElement<HTMLElement>(container, '[data-role="privacy-note"]');
    assertEqual(note.getAttribute("role"), "note", "nota de privacidad con rol note");
    assertIncludesText(note, "El original se conserva");
    assertIncludesText(note, "la copia ocultada la genera el backend");
    assertIncludesText(note, "trace-privacy");

    assertEqual(
      queryText(container, '[data-role="regions-count"]'),
      formatRegionCount(0),
      "contador inicial de regiones",
    );
    assertEqual(regionBlocks(container).length, 0, "sin bloques opacos iniciales");
    assert(
      requireElement(container, '[data-role="regions-empty"]'),
      "estado vacío de regiones",
    );
    assertEqual(query(container, '[data-role="regions-list"]'), null, "sin lista inicial");

    const suggestions = suggestionRows(container);
    assertEqual(suggestions.length, SUGGESTIONS.length, "sugerencias visibles");
    assert(
      suggestions.every((item) => item.getAttribute("data-accepted") === "false"),
      "sugerencias pendientes al inicio",
    );
    assertIncludesText(suggestions[0]!, "Campo sintético de usuario");
    assertIncludesText(suggestions[0]!, "(100, 120) · 240 × 32 px");
    assertIncludesText(suggestions[1]!, "(1000, 680) · 280 × 40 px");
    const acceptAll = actionButton(container, "accept-all-suggestions");
    assert(!acceptAll.disabled, "aceptar todas habilitado al inicio");

    assert(!actionButton(container, "add-region").disabled, "añadir región habilitado");
    assert(actionButton(container, "undo").disabled, "deshacer deshabilitado al inicio");
    const confirmBox = confirmCheckbox(container);
    assert(!confirmBox.checked && !confirmBox.disabled, "casilla de confirmación disponible");
    assert(actionButton(container, "confirm-regions").disabled, "confirmar deshabilitado al inicio");
    assertEqual(
      scopeText(requireElement(container, '[data-role="confirmation-state"]')),
      "Sin confirmación",
      "estado de confirmación inicial",
    );
    assertEqual(query(container, '[data-role="confirm-error"]'), null, "sin error de confirmación");
    assertEqual(calls.length, 0, "no se llama al callback automáticamente");

    const stage = requireElement<HTMLElement>(container, '[data-role="canvas"]');
    assertEqual(stage.getAttribute("role"), "application", "lienzo con rol application");
    assertEqual(stage.getAttribute("tabindex"), "0", "lienzo enfocable por teclado");
    const stageLabel = stage.getAttribute("aria-label") ?? "";
    assert(
      stageLabel.includes(SHOT_ID) && stageLabel.includes("1280 × 720 px"),
      "etiqueta ARIA del lienzo",
    );
    const helpId = stage.getAttribute("aria-describedby");
    assert(helpId, "ayuda del lienzo referenciada");
    const help = document.getElementById(helpId);
    assert(help, "ayuda del lienzo presente");
    assertIncludesText(help, "Alt + flechas");
    assertIncludesText(help, "Ctrl+Z");

    const image = requireElement<HTMLImageElement>(container, ".trace-privacy__image");
    assertEqual(image.getAttribute("src"), IMAGE_URL, "URL de imagen resuelta usada tal cual");
    const alt = image.getAttribute("alt") ?? "";
    assert(alt.includes(SHOT_ID) && alt.includes("1280 × 720 px"), "alt de la captura");
    const stageRect = stage.getBoundingClientRect();
    assert(stageRect.width > 200 && stageRect.height > 100, "lienzo renderizado con tamaño");
    assert(
      Math.abs(stageRect.height - stageRect.width * (IMAGE_HEIGHT / IMAGE_WIDTH)) < 2.5,
      "relación de aspecto del lienzo",
    );

    let otherCalls = 0;
    await mounted.render(
      baseProps({
        heading: "Revisión de regiones",
        className: "clase-adicional",
        suggestions: [],
        onConfirmRegions: () => {
          otherCalls += 1;
        },
      }),
    );
    assertEqual(queryText(container, "h2"), "Revisión de regiones", "título personalizado");
    assert(
      requireElement(container, ".trace-privacy").classList.contains("clase-adicional"),
      "className adicional en la raíz",
    );
    assertIncludesText(
      requireElement(container, '[data-role="suggestions-empty"]'),
      "El anfitrión no ha aportado sugerencias",
    );
    assertEqual(otherCalls, 0, "sin callback al cambiar props no sensibles");
  } finally {
    await mounted.unmount();
  }
}

/* 3. Dibujo escalado, recorte y vista previa opaca -------------------------- */

async function testScaledDrawingClippingAndOpaquePreview(): Promise<void> {
  const calls: PrivacyRegionConfirmation[] = [];
  const mounted = await mountEditor(
    baseProps({
      onConfirmRegions: (confirmation) => {
        calls.push(clone(confirmation));
      },
    }),
  );
  try {
    const { container } = mounted;
    const stage = requireElement<HTMLElement>(container, '[data-role="canvas"]');
    const stageRect = stage.getBoundingClientRect();
    assert(
      stageRect.width < IMAGE_WIDTH / 2,
      `el lienzo debe estar escalado (${stageRect.width} px para ${IMAGE_WIDTH} px)`,
    );
    assert(stageRect.width > 300, "lienzo con ancho razonable");

    await dragOnCanvas(
      container,
      SCREENSHOT,
      { x: 201.25, y: 80.75 },
      { x: 512.5, y: 241.25 },
    );
    assertDeepEqual(
      regionFields(container, 0),
      { x: 201, y: 80, width: 312, height: 162 },
      "dibujo con escala redondeado hacia fuera",
    );
    assertEqual(
      queryText(container, '[data-role="regions-count"]'),
      formatRegionCount(1),
      "contador tras dibujar",
    );
    assertEqual(regionBlocks(container).length, 1, "un bloque opaco de región");
    const block = requireElement<HTMLElement>(container, '[data-role="region-block"]');
    const blockRect = block.getBoundingClientRect();
    const expectedLeft = stageRect.left + (201 / IMAGE_WIDTH) * stageRect.width;
    const expectedWidth = (312 / IMAGE_WIDTH) * stageRect.width;
    assert(Math.abs(blockRect.left - expectedLeft) < 1.5, "posición escalada del bloque");
    assert(Math.abs(blockRect.width - expectedWidth) < 1.5, "ancho escalado del bloque");
    const blockStyle = window.getComputedStyle(block);
    assert(
      /^rgb\(/.test(blockStyle.backgroundColor),
      `fondo sólido opaco (${blockStyle.backgroundColor})`,
    );
    assert(!blockStyle.backgroundColor.includes("rgba"), "sin transparencia en la región");
    assertEqual(blockStyle.opacity, "1", "opacidad completa de la región");
    assertEqual(blockStyle.filter, "none", "sin desenfoque en la región");
    assertEqual(
      requireElement(
        container,
        'li[data-region-index="0"] [data-action="select-region"]',
      ).getAttribute("aria-pressed"),
      "true",
      "región recién dibujada seleccionada",
    );
    assertEqual(query(container, '[data-role="region-draft"]'), null, "borrador retirado");

    await dragOnCanvas(
      container,
      SCREENSHOT,
      { x: 1200, y: 650 },
      { x: 1500, y: 900 },
    );
    assertDeepEqual(
      regionFields(container, 1),
      { x: 1200, y: 650, width: 80, height: 70 },
      "recorte al borde inferior derecho de la imagen",
    );

    await dragOnCanvas(
      container,
      SCREENSHOT,
      { x: 600, y: 400 },
      { x: 500, y: 300 },
    );
    assertDeepEqual(
      regionFields(container, 2),
      { x: 500, y: 300, width: 100, height: 100 },
      "arrastre en sentido inverso normalizado",
    );

    await dragOnCanvas(
      container,
      SCREENSHOT,
      { x: 300, y: 300 },
      { x: 300, y: 300 },
    );
    assertEqual(regionBlocks(container).length, 3, "clic sin arrastre no crea región");
    assertEqual(regionRows(container).length, 3, "tres regiones listadas");

    await confirmRegions(container);
    assertEqual(calls.length, 1, "una sola confirmación");
    assertDeepEqual(
      calls[0],
      {
        screenshotId: SHOT_ID,
        imageWidth: IMAGE_WIDTH,
        imageHeight: IMAGE_HEIGHT,
        regions: [
          { x: 201, y: 80, width: 312, height: 162 },
          { x: 1200, y: 650, width: 80, height: 70 },
          { x: 500, y: 300, width: 100, height: 100 },
        ],
      },
      "regiones dibujadas confirmadas en píxeles",
    );
  } finally {
    await mounted.unmount();
  }
}

/* 4. Teclado, campos numéricos y deshacer ----------------------------------- */

async function testKeyboardNumericFieldsAndUndo(): Promise<void> {
  const calls: PrivacyRegionConfirmation[] = [];
  const mounted = await mountEditor(
    baseProps({
      onConfirmRegions: (confirmation) => {
        calls.push(clone(confirmation));
      },
    }),
  );
  try {
    const { container } = mounted;
    assert(actionButton(container, "undo").disabled, "deshacer deshabilitado sin historial");

    await clickAction(container, "add-region");
    assertDeepEqual(
      regionFields(container, 0),
      { x: 480, y: 270, width: 320, height: 180 },
      "región creada con teclado desde el botón",
    );
    assert(!actionButton(container, "undo").disabled, "deshacer habilitado tras añadir");

    await pressCanvasKey(container, "z", { ctrlKey: true });
    assertEqual(regionBlocks(container).length, 0, "Ctrl+Z deshace la creación");
    assert(actionButton(container, "undo").disabled, "deshacer deshabilitado tras vaciar historial");
    assertIncludesText(requireElement(container, '[data-role="notice"]'), "Cambio deshecho");

    await clickAction(container, "add-region");
    assertDeepEqual(
      regionFields(container, 0),
      { x: 480, y: 270, width: 320, height: 180 },
      "región recreada en el centro",
    );

    await pressCanvasKey(container, "ArrowRight");
    assertEqual(regionFields(container, 0).x, 481, "flecha derecha mueve 1 px");
    await pressCanvasKey(container, "ArrowDown", { shiftKey: true });
    assertEqual(regionFields(container, 0).y, 280, "Mayús+flecha mueve 10 px");
    await pressCanvasKey(container, "ArrowRight", { altKey: true });
    assertEqual(regionFields(container, 0).width, 321, "Alt+flecha amplía ancho 1 px");
    await pressCanvasKey(container, "ArrowLeft", { altKey: true, shiftKey: true });
    assertEqual(regionFields(container, 0).width, 311, "Alt+Mayús+flecha reduce ancho 10 px");
    await pressCanvasKey(container, "ArrowDown", { altKey: true });
    assertEqual(regionFields(container, 0).height, 181, "Alt+flecha amplía alto 1 px");
    await pressCanvasKey(container, "ArrowUp", { altKey: true, shiftKey: true });
    assertDeepEqual(
      regionFields(container, 0),
      { x: 481, y: 280, width: 311, height: 171 },
      "ajustes de teclado acumulados",
    );
    assertIncludesText(
      requireElement(container, '[data-role="notice"]'),
      "redimensionada",
    );

    await confirmRegions(container);
    assertEqual(calls.length, 1, "confirmación con ajustes de teclado");
    assertDeepEqual(
      calls[0]?.regions,
      [{ x: 481, y: 280, width: 311, height: 171 }],
      "regiones confirmadas tras teclado",
    );
    assertEqual(
      scopeText(requireElement(container, '[data-role="confirmation-state"]')),
      "Confirmación vigente",
      "confirmación vigente tras confirmar",
    );
    assert(confirmCheckbox(container).disabled, "casilla bloqueada con confirmación vigente");
    assert(actionButton(container, "confirm-regions").disabled, "confirmar bloqueado tras confirmar");

    await pressCanvasKey(container, "ArrowLeft");
    assertEqual(regionFields(container, 0).x, 480, "movimiento tras confirmar");
    assertEqual(calls.length, 1, "cambiar región no vuelve a llamar al callback");
    assertEqual(
      scopeText(requireElement(container, '[data-role="confirmation-state"]')),
      "Sin confirmación",
      "confirmación invalidada por teclado",
    );
    const invalidatedNotice = scopeText(requireElement(container, '[data-role="notice"]'));
    assert(invalidatedNotice.includes("invalidada"), "aviso de invalidación por teclado");
    assert(!confirmCheckbox(container).checked, "casilla desmarcada al invalidar");
    assert(!confirmCheckbox(container).disabled, "casilla disponible de nuevo");
    assert(actionButton(container, "confirm-regions").disabled, "confirmar bloqueado al invalidar");

    for (let index = 0; index < 50; index += 1) {
      await pressCanvasKey(container, "ArrowLeft", { shiftKey: true });
    }
    assertEqual(regionFields(container, 0).x, 0, "movimiento acotado al borde izquierdo");

    await confirmRegions(container);
    assertEqual(calls.length, 2, "segunda confirmación tras teclado");
    assertDeepEqual(
      calls[1]?.regions,
      [{ x: 0, y: 280, width: 311, height: 171 }],
      "regiones confirmadas con X en cero",
    );

    await setRegionField(container, 0, "width", 500);
    assertDeepEqual(
      regionFields(container, 0),
      { x: 0, y: 280, width: 500, height: 171 },
      "campo numérico Ancho actualizado",
    );
    assertEqual(calls.length, 2, "editar con campos no confirma automáticamente");
    assertIncludesText(
      requireElement(container, '[data-role="notice"]'),
      "invalidada",
    );
    assertEqual(
      scopeText(requireElement(container, '[data-role="confirmation-state"]')),
      "Sin confirmación",
      "edición numérica invalida la confirmación",
    );

    await setRegionField(container, 0, "x", 9999);
    assertEqual(regionFields(container, 0).x, 780, "campo X acotado en la interfaz");
    await setRegionField(container, 0, "y", -5);
    assertEqual(regionFields(container, 0).y, 0, "campo Y negativo acotado a cero");
    await setRegionField(container, 0, "height", 1000);
    assertEqual(regionFields(container, 0).height, 720, "campo Alto acotado en la interfaz");
    await setRegionField(container, 0, "width", 0);
    assertDeepEqual(
      regionFields(container, 0),
      { x: 780, y: 0, width: 1, height: 720 },
      "campos numéricos acotados a la imagen",
    );

    const xInput = regionFieldInput(container, 0, "x");
    setNativeInputValue(xInput, "abc");
    await tick(25);
    assertEqual(regionFields(container, 0).x, 780, "valor no numérico ignorado");
    assertEqual(regionFieldInput(container, 0, "x").value, "780", "entrada controlada restaurada");

    await confirmRegions(container);
    assertEqual(calls.length, 3, "tercera confirmación tras campos numéricos");
    assertDeepEqual(
      calls[2]?.regions,
      [{ x: 780, y: 0, width: 1, height: 720 }],
      "región ajustada con campos confirmada",
    );

    await pressCanvasKey(container, "Delete");
    assertEqual(regionBlocks(container).length, 0, "Supr elimina la región seleccionada");
    assertEqual(regionRows(container).length, 0, "lista vacía tras eliminar");
    assertIncludesText(requireElement(container, '[data-role="notice"]'), "eliminada");
    assertIncludesText(requireElement(container, '[data-role="notice"]'), "invalidada");
    assertEqual(calls.length, 3, "eliminar no vuelve a llamar al callback");
    assertEqual(
      scopeText(requireElement(container, '[data-role="confirmation-state"]')),
      "Sin confirmación",
      "eliminar invalida la confirmación",
    );
    assert(!actionButton(container, "undo").disabled, "deshacer disponible tras eliminar");

    await clickAction(container, "undo");
    assertDeepEqual(
      regionFields(container, 0),
      { x: 780, y: 0, width: 1, height: 720 },
      "deshacer restaura la región eliminada",
    );
    await clickAction(container, "undo");
    assertDeepEqual(
      regionFields(container, 0),
      { x: 780, y: 0, width: 500, height: 720 },
      "segundo deshacer revierte el último cambio numérico",
    );
  } finally {
    await mounted.unmount();
  }
}

/* 5. Sugerencias UIA, recorte, aceptar todas y deshacer --------------------- */

async function testSuggestionsAcceptUndoAndClipping(): Promise<void> {
  const customSuggestions: PrivacySuggestedRegion[] = [
    SUGGESTIONS[0]!,
    { label: "Control parcial sintético", x: 1260, y: 700, width: 100, height: 50 },
    { label: "Control fuera de imagen", x: 2000, y: 2000, width: 20, height: 20 },
    { label: "Control de ancho cero", x: 10, y: 10, width: 0, height: 10 },
    {
      label: "  Etiqueta\u0000   con espacios   largos  ",
      x: 0.2,
      y: 0.8,
      width: 10.1,
      height: 10.2,
    },
  ];
  const calls: PrivacyRegionConfirmation[] = [];
  const mounted = await mountEditor(
    baseProps({
      suggestions: customSuggestions,
      onConfirmRegions: (confirmation) => {
        calls.push(clone(confirmation));
      },
    }),
  );
  try {
    const { container } = mounted;
    const suggestions = suggestionRows(container);
    assertEqual(suggestions.length, 3, "solo sugerencias válidas listadas");
    assertEqual(suggestions[0]?.getAttribute("data-suggestion-key"), "suggestion-0", "clave de sugerencia 0");
    assertEqual(suggestions[1]?.getAttribute("data-suggestion-key"), "suggestion-1", "clave de sugerencia parcial");
    assertEqual(suggestions[2]?.getAttribute("data-suggestion-key"), "suggestion-4", "clave de sugerencia fraccionaria");
    assertIncludesText(
      requireElement(container, '[data-role="ignored-suggestions"]'),
      "Se ignoraron 2 sugerencias",
    );
    assertIncludesText(suggestions[1]!, "(1260, 700) · 20 × 20 px");
    assertIncludesText(suggestions[2]!, "Etiqueta con espacios largos");
    assertIncludesText(suggestions[2]!, "(0, 0) · 11 × 11 px");

    const firstAccept = requireElement<HTMLButtonElement>(
      suggestions[0]!,
      '[data-action="accept-suggestion"]',
    );
    firstAccept.click();
    await tick(25);
    assertDeepEqual(
      regionFields(container, 0),
      { x: 100, y: 120, width: 240, height: 32 },
      "sugerencia individual aceptada con píxeles exactos",
    );
    assertEqual(
      requireElement(container, 'li[data-region-index="0"]').getAttribute("data-source"),
      "uia",
      "región de sugerencia marcada como UIA",
    );
    assertIncludesText(regionRow(container, 0), "Sugerencia UIA");
    assertEqual(
      suggestionRows(container)[0]?.getAttribute("data-accepted"),
      "true",
      "sugerencia marcada como aceptada",
    );
    const acceptedButton = requireElement<HTMLButtonElement>(
      suggestionRows(container)[0]!,
      '[data-action="accept-suggestion"]',
    );
    assert(acceptedButton.disabled, "botón de sugerencia aceptada deshabilitado");
    assertIncludesText(acceptedButton, "Aceptada");
    assertEqual(suggestionRows(container)[1]?.getAttribute("data-accepted"), "false", "otras sugerencias siguen pendientes");
    assertEqual(queryAll(container, '[data-role="suggestions-list"] > li').length, 3, "lista de sugerencias intacta");

    await clickAction(container, "accept-all-suggestions");
    assertEqual(regionRows(container).length, 3, "aceptar todas añade las pendientes");
    assertDeepEqual(
      regionFields(container, 1),
      { x: 1260, y: 700, width: 20, height: 20 },
      "sugerencia parcial recortada al aceptar",
    );
    assertDeepEqual(
      regionFields(container, 2),
      { x: 0, y: 0, width: 11, height: 11 },
      "sugerencia fraccionaria redondeada al aceptar",
    );
    assert(
      suggestionRows(container).every((item) => item.getAttribute("data-accepted") === "true"),
      "todas las sugerencias aceptadas",
    );
    assert(actionButton(container, "accept-all-suggestions").disabled, "aceptar todas deshabilitado");
    assertIncludesText(
      requireElement(container, '[data-role="notice"]'),
      "Se aceptaron 2 sugerencias como regiones",
    );

    await confirmRegions(container);
    assertEqual(calls.length, 1, "confirmación de sugerencias aceptadas");
    assertDeepEqual(
      calls[0]?.regions,
      [
        { x: 100, y: 120, width: 240, height: 32 },
        { x: 1260, y: 700, width: 20, height: 20 },
        { x: 0, y: 0, width: 11, height: 11 },
      ],
      "regiones de sugerencias confirmadas en píxeles",
    );

    await clickAction(container, "undo");
    assertEqual(regionRows(container).length, 1, "deshacer revierte aceptar todas");
    assertDeepEqual(
      regionFields(container, 0),
      { x: 100, y: 120, width: 240, height: 32 },
      "deshacer conserva la sugerencia aceptada individualmente",
    );
    assertEqual(
      suggestionRows(container)[1]?.getAttribute("data-accepted"),
      "false",
      "sugerencia revertida vuelve a estar pendiente",
    );
    assert(
      !requireElement<HTMLButtonElement>(
        suggestionRows(container)[1]!,
        '[data-action="accept-suggestion"]',
      ).disabled,
      "botón de sugerencia revertida habilitado",
    );
    assertEqual(
      scopeText(requireElement(container, '[data-role="confirmation-state"]')),
      "Sin confirmación",
      "deshacer invalida la confirmación",
    );
    assertIncludesText(requireElement(container, '[data-role="notice"]'), "invalidada");

    await clickAction(container, "undo");
    assertEqual(regionRows(container).length, 0, "segundo deshacer quita la sugerencia individual");
    assert(
      suggestionRows(container).every((item) => item.getAttribute("data-accepted") === "false"),
      "todas las sugerencias pendientes tras deshacer todo",
    );
    assert(actionButton(container, "undo").disabled, "sin más historial que deshacer");
    assertEqual(calls.length, 1, "deshacer no confirma ni llama al callback");
  } finally {
    await mounted.unmount();
  }
}

/* 6. Límite máximo de 1024 regiones ----------------------------------------- */

async function testRegionLimitAndLimitAfterUndo(): Promise<void> {
  const manySuggestions = makeManySuggestions(MAX_REGIONS + 3);
  const calls: PrivacyRegionConfirmation[] = [];
  const mounted = await mountEditor(
    baseProps({
      suggestions: manySuggestions,
      onConfirmRegions: (confirmation) => {
        calls.push(clone(confirmation));
      },
    }),
  );
  try {
    const { container } = mounted;
    assertEqual(suggestionRows(container).length, MAX_REGIONS + 3, "sugerencias sobre el límite listadas");
    assertEqual(
      queryText(container, '[data-role="regions-count"]'),
      formatRegionCount(0),
      "contador inicial con muchas sugerencias",
    );

    actionButton(container, "accept-all-suggestions").click();
    await waitFor(
      () => regionRows(container).length === MAX_REGIONS,
      "se alcanzan exactamente 1024 regiones",
      15000,
    );
    assertEqual(
      queryText(container, '[data-role="regions-count"]'),
      `1024 / 1024 regiones`,
      "contador en el límite máximo",
    );
    assertEqual(regionBlocks(container).length, MAX_REGIONS, "1024 bloques opacos");
    assertEqual(
      queryAll(container, '[data-role="suggestions-list"] > li[data-accepted="true"]').length,
      MAX_REGIONS,
      "1024 sugerencias aceptadas",
    );
    const pendingRows = queryAll<HTMLElement>(
      container,
      '[data-role="suggestions-list"] > li[data-accepted="false"]',
    );
    assertEqual(pendingRows.length, 3, "3 sugerencias quedan pendientes por el límite");
    for (const row of pendingRows) {
      assert(
        requireElement<HTMLButtonElement>(row, '[data-action="accept-suggestion"]').disabled,
        "sugerencia pendiente deshabilitada en el límite",
      );
    }
    assert(actionButton(container, "accept-all-suggestions").disabled, "aceptar todas deshabilitado en el límite");
    assert(actionButton(container, "add-region").disabled, "añadir región deshabilitado en el límite");
    assert(!actionButton(container, "undo").disabled, "deshacer habilitado tras llenar el límite");
    const limitNotice = scopeText(requireElement(container, '[data-role="notice"]'));
    assert(limitNotice.includes("1024 de 1027"), "aviso indica aceptación parcial");
    assert(limitNotice.includes("límite de 1024 regiones"), "aviso menciona el límite");
    assertIncludesText(
      requireElement(container, ".trace-privacy__region-item"),
      "Región 1",
    );

    const stage = requireElement<HTMLElement>(container, '[data-role="canvas"]');
    dispatchPointer(stage, "pointerdown", {
      pointerId: 7,
      button: 0,
      buttons: 1,
      clientX: stage.getBoundingClientRect().left + 20,
      clientY: stage.getBoundingClientRect().top + 20,
    });
    await tick(30);
    assertEqual(regionBlocks(container).length, MAX_REGIONS, "dibujar en el límite no añade regiones");
    assertEqual(
      scopeText(requireElement(container, '[data-role="notice"]')),
      PRIVACY_LIMIT_MESSAGE,
      "dibujar en el límite muestra aviso de límite",
    );

    await confirmRegions(container);
    assertEqual(calls.length, 1, "confirmación con 1024 regiones");
    assertEqual(calls[0]?.regions.length, MAX_REGIONS, "callback recibe 1024 regiones");
    assertDeepEqual(
      calls[0]?.regions[0],
      {
        x: manySuggestions[0]!.x,
        y: manySuggestions[0]!.y,
        width: manySuggestions[0]!.width,
        height: manySuggestions[0]!.height,
      },
      "primera región en el orden de las sugerencias",
    );
    assertDeepEqual(
      calls[0]?.regions[MAX_REGIONS - 1],
      {
        x: manySuggestions[MAX_REGIONS - 1]!.x,
        y: manySuggestions[MAX_REGIONS - 1]!.y,
        width: manySuggestions[MAX_REGIONS - 1]!.width,
        height: manySuggestions[MAX_REGIONS - 1]!.height,
      },
      "última región aceptada dentro del límite",
    );
    assert(
      calls[0]!.regions.every((region) =>
        isPixelRegionInsideImage(region, IMAGE_WIDTH, IMAGE_HEIGHT),
      ),
      "todas las regiones confirmadas están dentro de la imagen",
    );

    actionButton(container, "undo").click();
    await waitFor(
      () => regionRows(container).length === 0,
      "deshacer vacía por completo el lote de sugerencias",
      15000,
    );
    assertEqual(
      queryText(container, '[data-role="regions-count"]'),
      formatRegionCount(0),
      "contador vuelve a cero tras deshacer",
    );
    assertEqual(
      queryAll(container, '[data-role="suggestions-list"] > li[data-accepted="true"]').length,
      0,
      "las 1027 sugerencias vuelven a estar pendientes",
    );
    assert(!actionButton(container, "add-region").disabled, "añadir región rehabilitado tras deshacer");
    assert(!actionButton(container, "accept-all-suggestions").disabled, "aceptar todas rehabilitado tras deshacer");
    assertEqual(
      scopeText(requireElement(container, '[data-role="confirmation-state"]')),
      "Sin confirmación",
      "deshacer invalida la confirmación en el límite",
    );
    assert(!confirmCheckbox(container).checked, "casilla desmarcada tras deshacer en el límite");
    assertIncludesText(requireElement(container, '[data-role="notice"]'), "invalidada");
    assertEqual(calls.length, 1, "deshacer no vuelve a llamar al callback");
  } finally {
    await mounted.unmount();
  }
}

/* 7. Invalidación de confirmación y cambio de captura ----------------------- */

async function testConfirmationInvalidationAndCaptureReset(): Promise<void> {
  const calls: PrivacyRegionConfirmation[] = [];
  const props = baseProps({
    onConfirmRegions: (confirmation) => {
      calls.push(clone(confirmation));
      if (confirmation.regions.length > 0) {
        confirmation.regions[0]!.x = 999;
      }
      confirmation.regions.push({ x: 0, y: 0, width: 1, height: 1 });
    },
  });
  const mounted = await mountEditor(props);
  try {
    const { container } = mounted;
    await clickAction(container, "add-region");
    await setRegionField(container, 0, "x", 10);
    await setRegionField(container, 0, "y", 20);
    await setRegionField(container, 0, "width", 30);
    await setRegionField(container, 0, "height", 40);
    assertDeepEqual(
      regionFields(container, 0),
      { x: 10, y: 20, width: 30, height: 40 },
      "región ajustada antes de confirmar",
    );

    await confirmRegions(container);
    assertEqual(calls.length, 1, "confirmación entrega regiones al callback");
    assertDeepEqual(
      calls[0],
      {
        screenshotId: SHOT_ID,
        imageWidth: IMAGE_WIDTH,
        imageHeight: IMAGE_HEIGHT,
        regions: [{ x: 10, y: 20, width: 30, height: 40 }],
      },
      "payload exacto de confirmación",
    );
    assertDeepEqual(
      regionFields(container, 0),
      { x: 10, y: 20, width: 30, height: 40 },
      "mutar el objeto entregado no altera el estado interno",
    );
    assertEqual(
      scopeText(requireElement(container, '[data-role="confirmation-state"]')),
      "Confirmación vigente",
      "confirmación vigente tras entregar",
    );
    assert(confirmCheckbox(container).checked && confirmCheckbox(container).disabled, "casilla confirmada bloqueada");
    assert(actionButton(container, "confirm-regions").disabled, "no se puede reconfirmar sin cambios");
    assertIncludesText(requireElement(container, '[data-role="notice"]'), "Regiones confirmadas");

    const selectButton = requireElement<HTMLButtonElement>(
      regionRow(container, 0),
      '[data-action="select-region"]',
    );
    selectButton.click();
    await tick(20);
    assertEqual(
      scopeText(requireElement(container, '[data-role="confirmation-state"]')),
      "Confirmación vigente",
      "seleccionar una región no invalida la confirmación",
    );

    await setRegionField(container, 0, "x", 11);
    assertEqual(calls.length, 1, "cambiar la región no confirma de nuevo");
    assertEqual(
      scopeText(requireElement(container, '[data-role="confirmation-state"]')),
      "Sin confirmación",
      "cambio numérico invalida la confirmación",
    );
    assert(!confirmCheckbox(container).checked && !confirmCheckbox(container).disabled, "casilla desmarcada y disponible");
    assert(actionButton(container, "confirm-regions").disabled, "confirmar bloqueado tras invalidar");
    assertIncludesText(requireElement(container, '[data-role="notice"]'), "invalidada");

    await confirmRegions(container);
    assertEqual(calls.length, 2, "segunda confirmación tras revisar el cambio");
    assertDeepEqual(
      calls[1],
      {
        screenshotId: SHOT_ID,
        imageWidth: IMAGE_WIDTH,
        imageHeight: IMAGE_HEIGHT,
        regions: [{ x: 11, y: 20, width: 30, height: 40 }],
      },
      "segunda confirmación con el valor revisado",
    );
    assertDeepEqual(
      regionFields(container, 0),
      { x: 11, y: 20, width: 30, height: 40 },
      "estado interno intacto tras mutar la segunda confirmación",
    );

    const deleteButton = requireElement<HTMLButtonElement>(
      regionRow(container, 0),
      '[data-action="delete-region"]',
    );
    deleteButton.click();
    await tick(25);
    assertEqual(regionBlocks(container).length, 0, "eliminar región la quita de la vista previa");
    assertEqual(
      scopeText(requireElement(container, '[data-role="confirmation-state"]')),
      "Sin confirmación",
      "eliminar invalida la confirmación",
    );
    assertEqual(calls.length, 2, "eliminar no confirma");
    assertIncludesText(requireElement(container, '[data-role="notice"]'), "invalidada");

    await clickAction(container, "undo");
    assertDeepEqual(
      regionFields(container, 0),
      { x: 11, y: 20, width: 30, height: 40 },
      "deshacer restaura la región eliminada",
    );
    assertEqual(
      scopeText(requireElement(container, '[data-role="confirmation-state"]')),
      "Sin confirmación",
      "deshacer no restaura una confirmación invalidada",
    );
    assert(!confirmCheckbox(container).checked, "casilla sigue desmarcada tras deshacer");
    assertEqual(calls.length, 2, "deshacer no confirma");

    await confirmRegions(container);
    assertEqual(calls.length, 3, "tercera confirmación antes de dibujar");

    await dragOnCanvas(
      container,
      SCREENSHOT,
      { x: 100, y: 100 },
      { x: 200, y: 200 },
    );
    assertEqual(regionBlocks(container).length, 2, "dibujar añade una segunda región");
    assertDeepEqual(
      regionFields(container, 1),
      { x: 100, y: 100, width: 100, height: 100 },
      "segunda región dibujada en píxeles",
    );
    assertEqual(calls.length, 3, "dibujar no confirma automáticamente");
    assertEqual(
      scopeText(requireElement(container, '[data-role="confirmation-state"]')),
      "Sin confirmación",
      "dibujar invalida la confirmación",
    );
    assert(!confirmCheckbox(container).checked, "casilla desmarcada por dibujo");
    assertIncludesText(requireElement(container, '[data-role="notice"]'), "invalidada");

    await confirmRegions(container);
    assertEqual(calls.length, 4, "cuarta confirmación con dos regiones");
    assertEqual(calls[3]?.regions.length, 2, "callback recibe dos regiones");

    await mounted.render({
      ...props,
      screenshot: { ...SCREENSHOT },
      suggestions: SUGGESTIONS.map((item) => ({ ...item })),
      onConfirmRegions: props.onConfirmRegions,
    });
    assertEqual(regionBlocks(container).length, 2, "re-render con misma captura conserva regiones");
    assertEqual(
      scopeText(requireElement(container, '[data-role="confirmation-state"]')),
      "Confirmación vigente",
      "re-render con misma captura conserva confirmación",
    );
    assertEqual(calls.length, 4, "re-render no confirma");

    await mounted.render(
      baseProps({
        screenshot: SCREENSHOT_2,
        suggestions: SUGGESTIONS_2,
        onConfirmRegions: props.onConfirmRegions,
      }),
    );
    assertEqual(
      queryText(container, '[data-role="regions-count"]'),
      formatRegionCount(0),
      "cambiar de captura reinicia regiones",
    );
    assertEqual(regionBlocks(container).length, 0, "captura nueva sin bloques opacos");
    assertEqual(query(container, '[data-role="regions-list"]'), null, "captura nueva sin lista de regiones");
    assert(requireElement(container, '[data-role="regions-empty"]'), "captura nueva con estado vacío");
    assert(actionButton(container, "undo").disabled, "captura nueva sin historial");
    assert(!actionButton(container, "add-region").disabled, "captura nueva permite añadir");
    assert(!confirmCheckbox(container).checked && !confirmCheckbox(container).disabled, "captura nueva sin confirmación");
    assert(actionButton(container, "confirm-regions").disabled, "captura nueva no puede confirmar sin casilla");
    assertEqual(
      scopeText(requireElement(container, '[data-role="confirmation-state"]')),
      "Sin confirmación",
      "estado de confirmación reiniciado",
    );
    assertEqual(scopeText(requireElement(container, '[data-role="notice"]')), "", "aviso reiniciado");
    const image = requireElement<HTMLImageElement>(container, ".trace-privacy__image");
    assertEqual(image.getAttribute("src"), IMAGE_URL_2, "nueva URL de imagen");
    const alt = image.getAttribute("alt") ?? "";
    assert(alt.includes(SHOT_ID_2) && alt.includes("800 × 600 px"), "nuevo alt de captura");
    const newSuggestions = suggestionRows(container);
    assertEqual(newSuggestions.length, 1, "sugerencias de la nueva captura");
    assertIncludesText(newSuggestions[0]!, "Campo sintético B");
    assert(!actionButton(container, "accept-all-suggestions").disabled, "aceptar todas disponible en captura nueva");
    assertEqual(calls.length, 4, "cambiar de captura no llama al callback");

    await clickAction(container, "add-region");
    assertDeepEqual(
      regionFields(container, 0),
      { x: 300, y: 225, width: 200, height: 150 },
      "región centrada en la nueva captura",
    );
    await mounted.render(
      baseProps({
        screenshot: { ...SCREENSHOT_2, width: 1024, height: 768 },
        suggestions: SUGGESTIONS_2,
        onConfirmRegions: props.onConfirmRegions,
      }),
    );
    assertEqual(
      queryText(container, '[data-role="regions-count"]'),
      formatRegionCount(0),
      "cambiar dimensiones de la misma captura también reinicia",
    );
    assertEqual(regionBlocks(container).length, 0, "sin regiones tras cambiar dimensiones");
    assertEqual(calls.length, 4, "cambio de dimensiones no confirma");
  } finally {
    await mounted.unmount();
  }
}

/* 8. Props inválidas y errores del callback --------------------------------- */

async function testFatalPropsAndCallbackErrors(): Promise<void> {
  let calls = 0;
  const invalidIdMounted = await mountEditor(
    baseProps({
      screenshot: { ...SCREENSHOT, id: "../captura-privada" },
      className: "clase-fatal",
      onConfirmRegions: () => {
        calls += 1;
      },
    }),
  );
  try {
    const { container } = invalidIdMounted;
    const root = requireElement<HTMLElement>(container, ".trace-privacy");
    assert(root.classList.contains("clase-fatal"), "className se aplica en el error fatal");
    const fatal = requireElement<HTMLElement>(container, '[data-role="fatal"]');
    assertEqual(fatal.getAttribute("role"), "alert", "error fatal con rol alert");
    assertIncludesText(fatal, "No se puede preparar el editor de regiones sensibles");
    assertIncludesText(fatal, "screenshot.id");
    assertIncludesText(fatal, "identificador de captura válido");
    assert(!fatal.textContent?.includes("../captura-privada"), "el error fatal no repite el valor crudo");
    assertEqual(queryAll(container, "button").length, 0, "sin botones en error fatal");
    assertEqual(queryAll(container, "input").length, 0, "sin entradas en error fatal");
    assertEqual(calls, 0, "sin callback en error fatal");
  } finally {
    await invalidIdMounted.unmount();
  }

  const invalidDimsMounted = await mountEditor(
    baseProps({
      screenshot: { ...SCREENSHOT, width: 0 },
      heading: "Revisión fallida",
    }),
  );
  try {
    const { container } = invalidDimsMounted;
    assertEqual(queryText(container, "h2"), "Revisión fallida", "título personalizado en error fatal");
    const fatal = requireElement<HTMLElement>(container, '[data-role="fatal"]');
    assertIncludesText(fatal, "screenshot.width");
    assertIncludesText(fatal, "entero entre 1 y 32768");
    assertEqual(queryAll(container, "button").length, 0, "sin controles con dimensiones inválidas");
  } finally {
    await invalidDimsMounted.unmount();
  }

  const invalidSuggestionsMounted = await mountEditor(
    baseProps({
      suggestions: "no-es-lista" as unknown as PrivacySuggestedRegion[],
    }),
  );
  try {
    const fatal = requireElement<HTMLElement>(
      invalidSuggestionsMounted.container,
      '[data-role="fatal"]',
    );
    assertIncludesText(fatal, "suggestions");
    assertIncludesText(fatal, "debe ser una lista");
    assert(!fatal.textContent?.includes("no-es-lista"), "el error no repite el valor crudo de sugerencias");
  } finally {
    await invalidSuggestionsMounted.unmount();
  }

  let shouldThrow = true;
  const callbackCalls: PrivacyRegionConfirmation[] = [];
  const callbackMounted = await mountEditor(
    baseProps({
      onConfirmRegions: (confirmation) => {
        callbackCalls.push(clone(confirmation));
        if (shouldThrow) throw new Error(CALLBACK_SECRET_SENTINEL);
      },
    }),
  );
  try {
    const { container } = callbackMounted;
    await clickAction(container, "add-region");
    await confirmRegions(container);
    assertEqual(callbackCalls.length, 1, "callback invocado antes de fallar");
    const errorAlert = requireElement<HTMLElement>(container, '[data-role="confirm-error"]');
    assertEqual(errorAlert.getAttribute("role"), "alert", "error de confirmación con rol alert");
    assertEqual(scopeText(errorAlert), PRIVACY_CONFIRM_ERROR_MESSAGE, "mensaje estático de error de confirmación");
    assert(!container.textContent?.includes(CALLBACK_SECRET_SENTINEL), "sin fuga del mensaje crudo del callback");
    assertEqual(
      scopeText(requireElement(container, '[data-role="confirmation-state"]')),
      "Sin confirmación",
      "un callback fallido no deja confirmación vigente",
    );
    assert(confirmCheckbox(container).checked && !confirmCheckbox(container).disabled, "la casilla sigue marcada para reintentar");
    assert(!actionButton(container, "confirm-regions").disabled, "se puede reintentar la confirmación");

    shouldThrow = false;
    actionButton(container, "confirm-regions").click();
    await tick(25);
    assertEqual(callbackCalls.length, 2, "reintento de confirmación");
    assertEqual(query(container, '[data-role="confirm-error"]'), null, "error retirado tras reintento");
    assertEqual(
      scopeText(requireElement(container, '[data-role="confirmation-state"]')),
      "Confirmación vigente",
      "confirmación vigente tras reintento correcto",
    );
    assertIncludesText(requireElement(container, '[data-role="notice"]'), "Regiones confirmadas");
    assert(!container.textContent?.includes(CALLBACK_SECRET_SENTINEL), "sin fuga tras reintento");
  } finally {
    await callbackMounted.unmount();
  }
}

async function run(): Promise<void> {
  const tests: Array<[string, () => Promise<void>]> = [
    ["contrato, coordenadas, helpers y CSS acotado", testContractCoordinatesAndScopedCss],
    ["estado inicial, copia de privacidad y accesibilidad", testInitialStateCopyAndAccessibility],
    ["dibujo con escala, recorte y vista previa opaca", testScaledDrawingClippingAndOpaquePreview],
    ["teclado, campos numéricos y deshacer", testKeyboardNumericFieldsAndUndo],
    ["sugerencias UIA, recorte, aceptar todas y deshacer", testSuggestionsAcceptUndoAndClipping],
    ["límite máximo de 1024 regiones y deshacer", testRegionLimitAndLimitAfterUndo],
    ["invalidación de confirmación y cambio de captura", testConfirmationInvalidationAndCaptureReset],
    ["props inválidas y errores del callback", testFatalPropsAndCallbackErrors],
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
    results.failed === 0 ? "TRACE_PRIVACY_UI_OK" : "TRACE_PRIVACY_UI_FAIL";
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
  document.title = "TRACE_PRIVACY_UI_FAIL";
});
