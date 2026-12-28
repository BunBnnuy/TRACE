/**
 * Contrato local TRACE v0.2 (sesiones manuales de interacción).
 *
 * Los tipos y la validación de este archivo reflejan la forma serializada por
 * `crates/trace-evidence/src/interaction.rs` (etiquetas `snake_case`, campos
 * opcionales omitidos y rechazo de campos desconocidos). La validación es
 * defensiva y de solo lectura: no modifica la sesión ni escribe archivos.
 *
 * Límite conocido: no replica la detección heurística de secretos
 * (`has_sensitive_content` / `filter_text`) del crate Rust; el anfitrión debe
 * validar y sanejar con `trace-evidence` antes de persistir o exportar.
 */

export const INTERACTION_CONTRACT_VERSION = "0.2" as const;
export const MAX_EVENTS = 10_000;
export const MAX_SCREENSHOTS = 500;
export const MAX_IMAGE_DIMENSION = 32_768;
export const MAX_UI_NODES = 500;

const MAX_IDENTIFIER_CHARS = 64;
const MAX_TITLE_CHARS = 200;
const MAX_FIELD_CHARS = 240;
const MAX_LABEL_CHARS = 400;
const MAX_LONG_TEXT_CHARS = 4_000;
const MAX_RELATIVE_PNG_PATH_CHARS = 240;
const MAX_PNG_SEGMENTS = 16;
const MAX_PNG_SEGMENT_CHARS = 80;

export const LOG_LEVELS = ["debug", "info", "warning", "error"] as const;
export type LogLevel = (typeof LOG_LEVELS)[number];

export const POINTER_BUTTONS = ["left", "right"] as const;
export type PointerButton = (typeof POINTER_BUTTONS)[number];

export const CLICK_HITS = ["target", "child"] as const;
export type ClickHit = (typeof CLICK_HITS)[number];

export const MARKER_KINDS = ["start", "step", "checkpoint", "anomaly", "end"] as const;
export type MarkerKind = (typeof MARKER_KINDS)[number];

export const AFTER_CAPTURE_STATUSES = [
  "linked",
  "ambiguous_overlap",
  "paused",
  "window_changed",
  "capture_failed",
  "stopped",
  "target_closed",
  "limit_reached",
] as const;
export type AfterCaptureStatus = (typeof AFTER_CAPTURE_STATUSES)[number];

export interface WindowsEnvironment {
  os_version: string;
  os_build?: string;
  locale?: string;
  display_scale_percent?: number;
}

export interface TargetApplication {
  name: string;
  version?: string;
  executable?: string;
}

export interface CapturePolicy {
  minimum_log_level: LogLevel;
  max_uia_nodes: number;
  redact_secrets: true;
}

export interface InteractionPolicy {
  buttons: ["left", "right"];
  target_scope: "target_and_children";
  relative_coordinates: true;
  collects_keyboard: false;
  collects_text: false;
  collects_clipboard: false;
  collects_pointer_path: false;
}

export interface ScreenshotReference {
  id: string;
  path: string;
  caption?: string;
  width?: number;
  height?: number;
  sha256?: string;
}

export interface AfterCaptureInfo {
  status: AfterCaptureStatus;
  screenshot_id?: string;
  captured_at_ms?: number;
}

export interface MarkerEvent {
  type: "marker";
  kind: MarkerKind;
  label: string;
}

export interface ClickEvent {
  type: "click";
  button: PointerButton;
  x: number;
  y: number;
  target_width: number;
  target_height: number;
  hit: ClickHit;
  before_screenshot_id?: string;
  after_capture: AfterCaptureInfo;
}

export interface ScreenshotEvent {
  type: "screenshot";
  screenshot_id: string;
}

export type InteractionEventKind = MarkerEvent | ClickEvent | ScreenshotEvent;

export interface InteractionTimelineEvent {
  at_ms: number;
  event: InteractionEventKind;
}

export interface InteractionSessionV02 {
  contract_version: "0.2";
  session_id: string;
  title: string;
  captured_at: string;
  environment: WindowsEnvironment;
  application: TargetApplication;
  capture_policy: CapturePolicy;
  interaction_policy: InteractionPolicy;
  screenshots: ScreenshotReference[];
  events: InteractionTimelineEvent[];
}

/** Error de contrato con ruta estructural y motivo estático (sin valores libres). */
export class ReviewContractError extends Error {
  readonly path: string;
  readonly reason: string;

  constructor(path: string, reason: string) {
    super(path ? `${path}: ${reason}` : reason);
    this.name = "ReviewContractError";
    this.path = path;
    this.reason = reason;
  }
}

type RecordLike = Record<string, unknown>;

function fail(path: string, reason: string): never {
  throw new ReviewContractError(path, reason);
}

function joinPath(base: string, key: string): string {
  return base ? `${base}.${key}` : key;
}

function isRecord(value: unknown): value is RecordLike {
  return typeof value === "object" && value !== null && !Array.isArray(value);
}

function expectRecord(value: unknown, path: string): RecordLike {
  if (!isRecord(value)) fail(path || "sesión", "debe ser un objeto");
  return value;
}

function hasOwn(obj: RecordLike, key: string): boolean {
  return Object.prototype.hasOwnProperty.call(obj, key);
}

function hasDefined(obj: RecordLike, key: string): boolean {
  return hasOwn(obj, key) && obj[key] !== undefined;
}

function assertAllowedKeys(
  obj: RecordLike,
  path: string,
  required: readonly string[],
  optional: readonly string[] = [],
): void {
  for (const key of required) {
    if (!hasDefined(obj, key)) fail(joinPath(path, key), "campo obligatorio ausente");
  }
  const allowed = new Set<string>([...required, ...optional]);
  for (const key of Object.keys(obj)) {
    if (!allowed.has(key)) {
      fail(joinPath(path, key), "campo no permitido por el contrato v0.2");
    }
  }
}

function expectString(value: unknown, path: string): string {
  if (typeof value !== "string") fail(path, "debe ser texto");
  return value;
}

function expectLiteral<T extends boolean | string>(value: unknown, expected: T, path: string): T {
  if (value !== expected) fail(path, `debe ser ${JSON.stringify(expected)}`);
  return expected;
}

function expectEnum<T extends string>(value: unknown, allowed: readonly T[], path: string): T {
  if (typeof value !== "string" || !(allowed as readonly string[]).includes(value)) {
    fail(path, "valor no permitido por el contrato v0.2");
  }
  return value as T;
}

function expectInteger(value: unknown, path: string, min: number, max: number): number {
  if (typeof value !== "number" || !Number.isInteger(value)) fail(path, "debe ser un entero");
  if (!Number.isSafeInteger(value) || value < min || value > max) {
    fail(path, `debe estar entre ${min} y ${max}`);
  }
  return value;
}

function parseAtMs(value: unknown, path: string): number {
  if (
    typeof value !== "number" ||
    !Number.isInteger(value) ||
    !Number.isSafeInteger(value) ||
    value < 0
  ) {
    fail(path, "debe ser un entero no negativo dentro del rango seguro de JavaScript");
  }
  return value;
}

function codePointLength(value: string): number {
  return Array.from(value).length;
}

function validateText(
  value: string,
  path: string,
  maxChars: number,
  allowNewlines: boolean,
): void {
  if (value.trim().length === 0) fail(path, "no puede estar vacío");
  if (codePointLength(value) > maxChars) {
    fail(path, `no puede superar ${maxChars} caracteres`);
  }
  for (const char of value) {
    if (allowNewlines && (char === "\n" || char === "\r" || char === "\t")) continue;
    const code = char.codePointAt(0) ?? 0;
    if (code < 0x20 || (code >= 0x7f && code <= 0x9f)) {
      fail(
        path,
        allowNewlines
          ? "contiene un carácter de control no permitido"
          : "debe ser texto de una sola línea",
      );
    }
  }
}

function readText(
  obj: RecordLike,
  key: string,
  path: string,
  maxChars: number,
  allowNewlines: boolean,
): string {
  const fieldPath = joinPath(path, key);
  const value = expectString(obj[key], fieldPath);
  validateText(value, fieldPath, maxChars, allowNewlines);
  return value;
}

function readOptionalText(
  obj: RecordLike,
  key: string,
  path: string,
  maxChars: number,
  allowNewlines: boolean,
): string | undefined {
  if (!hasDefined(obj, key)) return undefined;
  return readText(obj, key, path, maxChars, allowNewlines);
}

const IDENTIFIER_RE = /^[A-Za-z0-9][A-Za-z0-9._-]{0,63}$/;

function expectIdentifier(value: unknown, path: string): string {
  const text = expectString(value, path);
  if (!IDENTIFIER_RE.test(text) || text.length > MAX_IDENTIFIER_CHARS) {
    fail(path, "no es un identificador válido del contrato v0.2");
  }
  return text;
}

const TIMESTAMP_RE = /^(\d{4})-(\d{2})-(\d{2})T(\d{2}):(\d{2}):(\d{2})(?:\.\d{1,9})?Z$/;

function expectTimestamp(value: unknown, path: string): string {
  const text = expectString(value, path);
  const match = TIMESTAMP_RE.exec(text);
  if (!match) fail(path, "debe ser un instante UTC RFC 3339 canónico");
  const year = Number(match[1]);
  const month = Number(match[2]);
  const day = Number(match[3]);
  const hour = Number(match[4]);
  const minute = Number(match[5]);
  const second = Number(match[6]);
  const leap = year % 4 === 0 && (year % 100 !== 0 || year % 400 === 0);
  let maxDay = 0;
  switch (month) {
    case 1:
    case 3:
    case 5:
    case 7:
    case 8:
    case 10:
    case 12:
      maxDay = 31;
      break;
    case 4:
    case 6:
    case 9:
    case 11:
      maxDay = 30;
      break;
    case 2:
      maxDay = leap ? 29 : 28;
      break;
    default:
      fail(path, "debe ser un instante UTC RFC 3339 canónico");
  }
  if (hour > 23 || minute > 59 || second > 59 || day < 1 || day > maxDay) {
    fail(path, "debe ser un instante UTC RFC 3339 canónico");
  }
  return text;
}

const RESERVED_WINDOWS_NAME_RE = /^(?:CON|PRN|AUX|NUL|COM[1-9]|LPT[1-9])$/i;

function expectRelativePngPath(value: unknown, path: string): string {
  const text = expectString(value, path);
  if (text.length === 0 || text.length > MAX_RELATIVE_PNG_PATH_CHARS) {
    fail(path, "ruta PNG relativa fuera de longitud");
  }
  if (!/^[\x20-\x7e]+$/.test(text)) fail(path, "la ruta PNG debe ser ASCII imprimible");
  if (text.startsWith("/")) fail(path, "la ruta PNG no puede ser absoluta");
  if (text.includes("\\")) fail(path, "la ruta PNG no puede contener barra invertida");
  if (text.includes(":")) fail(path, "la ruta PNG no puede contener dos puntos");
  if (text.includes("//")) fail(path, "la ruta PNG no puede contener segmentos vacíos");
  const segments = text.split("/");
  if (segments.length > MAX_PNG_SEGMENTS) fail(path, "la ruta PNG tiene demasiados segmentos");
  for (const segment of segments) {
    if (segment.length === 0) fail(path, "la ruta PNG no puede contener segmentos vacíos");
    if (segment.length > MAX_PNG_SEGMENT_CHARS) {
      fail(path, "un segmento de la ruta PNG es demasiado largo");
    }
    if (segment.startsWith(".") || segment.endsWith(".")) {
      fail(path, "un segmento de la ruta PNG no puede empezar ni terminar por punto");
    }
    if (!/^[A-Za-z0-9][A-Za-z0-9._-]*$/.test(segment)) {
      fail(path, "un segmento de la ruta PNG contiene caracteres no permitidos");
    }
    const stem = segment.split(".")[0];
    if (RESERVED_WINDOWS_NAME_RE.test(stem)) {
      fail(path, "la ruta PNG usa un nombre reservado de Windows");
    }
  }
  if (!text.endsWith(".png")) fail(path, "la ruta PNG debe terminar exactamente en .png minúscula");
  return text;
}

function expectSha256(value: unknown, path: string): string {
  const text = expectString(value, path);
  if (!/^[0-9a-f]{64}$/.test(text)) {
    fail(path, "debe ser un SHA-256 de 64 dígitos hexadecimales en minúscula");
  }
  return text;
}

function parseEnvironment(value: unknown, path: string): WindowsEnvironment {
  const obj = expectRecord(value, path);
  assertAllowedKeys(obj, path, ["os_version"], [
    "os_build",
    "locale",
    "display_scale_percent",
  ]);
  const os_version = readText(obj, "os_version", path, MAX_FIELD_CHARS, false);
  const os_build = readOptionalText(obj, "os_build", path, MAX_FIELD_CHARS, false);
  const locale = readOptionalText(obj, "locale", path, MAX_FIELD_CHARS, false);
  let display_scale_percent: number | undefined;
  if (hasDefined(obj, "display_scale_percent")) {
    display_scale_percent = expectInteger(
      obj.display_scale_percent,
      joinPath(path, "display_scale_percent"),
      25,
      500,
    );
  }
  const result: WindowsEnvironment = { os_version };
  if (os_build !== undefined) result.os_build = os_build;
  if (locale !== undefined) result.locale = locale;
  if (display_scale_percent !== undefined) {
    result.display_scale_percent = display_scale_percent;
  }
  return result;
}

function parseApplication(value: unknown, path: string): TargetApplication {
  const obj = expectRecord(value, path);
  assertAllowedKeys(obj, path, ["name"], ["version", "executable"]);
  const name = readText(obj, "name", path, MAX_FIELD_CHARS, false);
  const version = readOptionalText(obj, "version", path, MAX_FIELD_CHARS, false);
  let executable: string | undefined;
  if (hasDefined(obj, "executable")) {
    const fieldPath = joinPath(path, "executable");
    const candidate = readText(obj, "executable", path, MAX_FIELD_CHARS, false);
    if (
      candidate.startsWith(".") ||
      candidate.endsWith(".") ||
      candidate.includes("..") ||
      !/^[A-Za-z0-9._-]+$/.test(candidate)
    ) {
      fail(fieldPath, "debe ser un nombre de ejecutable sin rutas");
    }
    executable = candidate;
  }
  const result: TargetApplication = { name };
  if (version !== undefined) result.version = version;
  if (executable !== undefined) result.executable = executable;
  return result;
}

function parseCapturePolicy(value: unknown, path: string): CapturePolicy {
  const obj = expectRecord(value, path);
  assertAllowedKeys(obj, path, ["minimum_log_level", "max_uia_nodes", "redact_secrets"]);
  const minimum_log_level = expectEnum(
    obj.minimum_log_level,
    LOG_LEVELS,
    joinPath(path, "minimum_log_level"),
  );
  const max_uia_nodes = expectInteger(
    obj.max_uia_nodes,
    joinPath(path, "max_uia_nodes"),
    1,
    MAX_UI_NODES,
  );
  const redact_secrets = expectLiteral(
    obj.redact_secrets,
    true,
    joinPath(path, "redact_secrets"),
  );
  return { minimum_log_level, max_uia_nodes, redact_secrets };
}

function parseInteractionPolicy(value: unknown, path: string): InteractionPolicy {
  const obj = expectRecord(value, path);
  assertAllowedKeys(obj, path, [
    "buttons",
    "target_scope",
    "relative_coordinates",
    "collects_keyboard",
    "collects_text",
    "collects_clipboard",
    "collects_pointer_path",
  ]);
  const buttons = obj.buttons;
  if (
    !Array.isArray(buttons) ||
    buttons.length !== 2 ||
    buttons[0] !== "left" ||
    buttons[1] !== "right"
  ) {
    fail(joinPath(path, "buttons"), 'debe ser exactamente ["left", "right"]');
  }
  const target_scope = expectLiteral(
    obj.target_scope,
    "target_and_children",
    joinPath(path, "target_scope"),
  );
  const relative_coordinates = expectLiteral(
    obj.relative_coordinates,
    true,
    joinPath(path, "relative_coordinates"),
  );
  const collects_keyboard = expectLiteral(
    obj.collects_keyboard,
    false,
    joinPath(path, "collects_keyboard"),
  );
  const collects_text = expectLiteral(
    obj.collects_text,
    false,
    joinPath(path, "collects_text"),
  );
  const collects_clipboard = expectLiteral(
    obj.collects_clipboard,
    false,
    joinPath(path, "collects_clipboard"),
  );
  const collects_pointer_path = expectLiteral(
    obj.collects_pointer_path,
    false,
    joinPath(path, "collects_pointer_path"),
  );
  return {
    buttons: ["left", "right"],
    target_scope,
    relative_coordinates,
    collects_keyboard,
    collects_text,
    collects_clipboard,
    collects_pointer_path,
  };
}

function parseScreenshot(value: unknown, path: string): ScreenshotReference {
  const obj = expectRecord(value, path);
  assertAllowedKeys(obj, path, ["id", "path"], [
    "caption",
    "width",
    "height",
    "sha256",
  ]);
  const id = expectIdentifier(obj.id, joinPath(path, "id"));
  const pngPath = expectRelativePngPath(obj.path, joinPath(path, "path"));
  const caption = readOptionalText(obj, "caption", path, MAX_LABEL_CHARS, false);
  const hasWidth = hasDefined(obj, "width");
  const hasHeight = hasDefined(obj, "height");
  if (hasWidth !== hasHeight) {
    fail(
      joinPath(path, hasWidth ? "height" : "width"),
      "width y height deben aparecer juntos",
    );
  }
  let width: number | undefined;
  let height: number | undefined;
  if (hasWidth && hasHeight) {
    width = expectInteger(obj.width, joinPath(path, "width"), 1, MAX_IMAGE_DIMENSION);
    height = expectInteger(obj.height, joinPath(path, "height"), 1, MAX_IMAGE_DIMENSION);
  }
  let sha256: string | undefined;
  if (hasDefined(obj, "sha256")) {
    sha256 = expectSha256(obj.sha256, joinPath(path, "sha256"));
  }
  const result: ScreenshotReference = { id, path: pngPath };
  if (caption !== undefined) result.caption = caption;
  if (width !== undefined && height !== undefined) {
    result.width = width;
    result.height = height;
  }
  if (sha256 !== undefined) result.sha256 = sha256;
  return result;
}

function parseClickEvent(obj: RecordLike, path: string): ClickEvent {
  assertAllowedKeys(
    obj,
    path,
    [
      "type",
      "button",
      "x",
      "y",
      "target_width",
      "target_height",
      "hit",
      "after_capture",
    ],
    ["before_screenshot_id"],
  );
  const button = expectEnum(obj.button, POINTER_BUTTONS, joinPath(path, "button"));
  const target_width = expectInteger(
    obj.target_width,
    joinPath(path, "target_width"),
    1,
    MAX_IMAGE_DIMENSION,
  );
  const target_height = expectInteger(
    obj.target_height,
    joinPath(path, "target_height"),
    1,
    MAX_IMAGE_DIMENSION,
  );
  const x = expectInteger(obj.x, joinPath(path, "x"), 0, 4_294_967_295);
  const y = expectInteger(obj.y, joinPath(path, "y"), 0, 4_294_967_295);
  if (x >= target_width || y >= target_height) {
    fail(joinPath(path, "x"), "las coordenadas relativas deben quedar dentro del objetivo");
  }
  const hit = expectEnum(obj.hit, CLICK_HITS, joinPath(path, "hit"));
  let before_screenshot_id: string | undefined;
  if (hasDefined(obj, "before_screenshot_id")) {
    before_screenshot_id = expectIdentifier(
      obj.before_screenshot_id,
      joinPath(path, "before_screenshot_id"),
    );
  }

  const afterPath = joinPath(path, "after_capture");
  const afterObj = expectRecord(obj.after_capture, afterPath);
  assertAllowedKeys(afterObj, afterPath, ["status"], ["screenshot_id", "captured_at_ms"]);
  const status = expectEnum(
    afterObj.status,
    AFTER_CAPTURE_STATUSES,
    joinPath(afterPath, "status"),
  );
  let after_capture: AfterCaptureInfo;
  if (status === "linked") {
    if (!hasDefined(afterObj, "screenshot_id")) {
      fail(joinPath(afterPath, "screenshot_id"), "una captura vinculada requiere screenshot_id");
    }
    if (!hasDefined(afterObj, "captured_at_ms")) {
      fail(
        joinPath(afterPath, "captured_at_ms"),
        "una captura vinculada requiere captured_at_ms",
      );
    }
    const screenshot_id = expectIdentifier(
      afterObj.screenshot_id,
      joinPath(afterPath, "screenshot_id"),
    );
    const captured_at_ms = parseAtMs(
      afterObj.captured_at_ms,
      joinPath(afterPath, "captured_at_ms"),
    );
    after_capture = { status, screenshot_id, captured_at_ms };
  } else {
    if (hasDefined(afterObj, "screenshot_id") || hasDefined(afterObj, "captured_at_ms")) {
      fail(
        afterPath,
        "una captura no vinculada no debe declarar screenshot_id ni captured_at_ms",
      );
    }
    after_capture = { status };
  }

  const event: ClickEvent = {
    type: "click",
    button,
    x,
    y,
    target_width,
    target_height,
    hit,
    after_capture,
  };
  if (before_screenshot_id !== undefined) {
    event.before_screenshot_id = before_screenshot_id;
  }
  return event;
}

/**
 * Valida una sesión ya decodificada contra el contrato v0.2 y devuelve una
 * copia normalizada con solo los campos conocidos.
 */
export function validateInteractionSessionV02(value: unknown): InteractionSessionV02 {
  const root = expectRecord(value, "");
  assertAllowedKeys(root, "", [
    "contract_version",
    "session_id",
    "title",
    "captured_at",
    "environment",
    "application",
    "capture_policy",
    "interaction_policy",
    "screenshots",
    "events",
  ]);

  const contract_version = expectLiteral(
    root.contract_version,
    INTERACTION_CONTRACT_VERSION,
    "contract_version",
  );
  const session_id = expectIdentifier(root.session_id, "session_id");
  const title = readText(root, "title", "", MAX_TITLE_CHARS, false);
  const captured_at = expectTimestamp(root.captured_at, "captured_at");
  const environment = parseEnvironment(root.environment, "environment");
  const application = parseApplication(root.application, "application");
  const capture_policy = parseCapturePolicy(root.capture_policy, "capture_policy");
  const interaction_policy = parseInteractionPolicy(
    root.interaction_policy,
    "interaction_policy",
  );

  if (!Array.isArray(root.screenshots)) fail("screenshots", "debe ser una lista");
  if (root.screenshots.length > MAX_SCREENSHOTS) {
    fail("screenshots", `no puede superar ${MAX_SCREENSHOTS} capturas`);
  }
  const screenshots: ScreenshotReference[] = [];
  const catalog = new Map<string, ScreenshotReference>();
  for (let index = 0; index < root.screenshots.length; index += 1) {
    const path = `screenshots[${index}]`;
    const screenshot = parseScreenshot(root.screenshots[index], path);
    if (catalog.has(screenshot.id)) {
      fail(`${path}.id`, "identificador de captura duplicado en el catálogo");
    }
    catalog.set(screenshot.id, screenshot);
    screenshots.push(screenshot);
  }

  if (!Array.isArray(root.events)) fail("events", "debe ser una lista");
  if (root.events.length === 0) fail("events", "debe contener al menos un evento");
  if (root.events.length > MAX_EVENTS) {
    fail("events", `no puede superar ${MAX_EVENTS} eventos`);
  }

  const screenshotEventTimes = new Map<string, number>();
  const events: InteractionTimelineEvent[] = [];
  let previousMs: number | null = null;

  for (let index = 0; index < root.events.length; index += 1) {
    const path = `events[${index}]`;
    const timelineObj = expectRecord(root.events[index], path);
    assertAllowedKeys(timelineObj, path, ["at_ms", "event"]);
    const at_ms = parseAtMs(timelineObj.at_ms, `${path}.at_ms`);
    if (previousMs !== null && at_ms < previousMs) {
      fail(`${path}.at_ms`, "at_ms debe ser no decreciente a lo largo de la línea temporal");
    }
    previousMs = at_ms;

    const eventPath = `${path}.event`;
    const eventObj = expectRecord(timelineObj.event, eventPath);
    const type = expectString(eventObj.type, `${eventPath}.type`);
    let event: InteractionEventKind;

    switch (type) {
      case "marker": {
        assertAllowedKeys(eventObj, eventPath, ["type", "kind", "label"]);
        const kind = expectEnum(eventObj.kind, MARKER_KINDS, `${eventPath}.kind`);
        const label = readText(eventObj, "label", eventPath, MAX_LABEL_CHARS, false);
        event = { type: "marker", kind, label };
        break;
      }
      case "screenshot": {
        assertAllowedKeys(eventObj, eventPath, ["type", "screenshot_id"]);
        const screenshot_id = expectIdentifier(
          eventObj.screenshot_id,
          `${eventPath}.screenshot_id`,
        );
        if (!catalog.has(screenshot_id)) {
          fail(`${eventPath}.screenshot_id`, "referencia a una captura inexistente en el catálogo");
        }
        if (screenshotEventTimes.has(screenshot_id)) {
          fail(
            `${eventPath}.screenshot_id`,
            "una captura del catálogo solo puede referenciarse una vez en la línea temporal",
          );
        }
        screenshotEventTimes.set(screenshot_id, at_ms);
        event = { type: "screenshot", screenshot_id };
        break;
      }
      case "click": {
        event = parseClickEvent(eventObj, eventPath);
        break;
      }
      default:
        fail(`${eventPath}.type`, "tipo de evento no permitido por el contrato v0.2");
    }

    events.push({ at_ms, event });
  }

  for (let index = 0; index < events.length; index += 1) {
    const timelineEvent = events[index];
    if (timelineEvent.event.type !== "click") continue;
    const click = timelineEvent.event;
    const clickPath = `events[${index}].event`;

    if (click.before_screenshot_id !== undefined) {
      const beforeId = click.before_screenshot_id;
      const beforePath = `${clickPath}.before_screenshot_id`;
      if (!catalog.has(beforeId)) {
        fail(beforePath, "referencia a una captura inexistente en el catálogo");
      }
      const capturedAt = screenshotEventTimes.get(beforeId);
      if (capturedAt === undefined) {
        fail(beforePath, "la captura previa no tiene evento screenshot en la línea temporal");
      }
      if (capturedAt > timelineEvent.at_ms) {
        fail(beforePath, "la captura previa debe ser anterior o simultánea al clic");
      }
    }

    if (click.after_capture.status === "linked") {
      const afterId = click.after_capture.screenshot_id;
      const capturedAt = click.after_capture.captured_at_ms;
      const afterPath = `${clickPath}.after_capture`;
      if (afterId === undefined || capturedAt === undefined) {
        fail(afterPath, "la captura vinculada está incompleta");
      }
      if (!catalog.has(afterId)) {
        fail(`${afterPath}.screenshot_id`, "referencia a una captura inexistente en el catálogo");
      }
      const eventTime = screenshotEventTimes.get(afterId);
      if (eventTime === undefined) {
        fail(
          `${afterPath}.screenshot_id`,
          "la captura posterior no tiene evento screenshot en la línea temporal",
        );
      }
      if (eventTime !== capturedAt || capturedAt <= timelineEvent.at_ms) {
        fail(
          `${afterPath}.captured_at_ms`,
          "la captura posterior debe ser estrictamente posterior al clic y coincidir con su evento screenshot",
        );
      }
      const screenshot = catalog.get(afterId);
      if (
        screenshot?.width !== undefined &&
        screenshot.height !== undefined &&
        (screenshot.width !== click.target_width || screenshot.height !== click.target_height)
      ) {
        fail(
          `${afterPath}.screenshot_id`,
          "las dimensiones de la captura posterior deben coincidir con las del objetivo en el clic",
        );
      }
    }
  }

  return {
    contract_version,
    session_id,
    title,
    captured_at,
    environment,
    application,
    capture_policy,
    interaction_policy,
    screenshots,
    events,
  };
}

/**
 * Acepta un objeto ya decodificado o el texto JSON de `session.json`.
 * No incluye el texto original en los errores.
 */
export function parseInteractionSessionV02(input: unknown): InteractionSessionV02 {
  if (typeof input === "string") {
    let decoded: unknown;
    try {
      decoded = JSON.parse(input);
    } catch {
      fail("sesión", "el texto no es un JSON válido");
    }
    return validateInteractionSessionV02(decoded);
  }
  return validateInteractionSessionV02(input);
}

/** Límite de texto largo alineado con `MAX_LONG_TEXT_CHARS` del contrato v0.1. */
export const CONTRACT_LONG_TEXT_MAX_CHARS = MAX_LONG_TEXT_CHARS;
