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
export const UIA_CONTRACT_VERSION = "0.3" as const;
export const MAX_EVENTS = 10_000;
export const MAX_SCREENSHOTS = 500;
export const MAX_IMAGE_DIMENSION = 32_768;
export const MAX_UI_NODES = 500;
export const MAX_UIA_EXTENT = 100_000;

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

export const UIA_CAPTURE_STATUSES = [
  "captured",
  "timeout",
  "unsupported",
  "target_changed",
  "provider_error",
  "queue_full",
  "stopped",
] as const;
export type UiaCaptureStatus = (typeof UIA_CAPTURE_STATUSES)[number];

export const UIA_NAME_OMISSIONS = [
  "password_field",
  "editable_field",
  "sensitive_text",
  "content_text",
  "non_label_control",
] as const;
export type UiaNameOmission = (typeof UIA_NAME_OMISSIONS)[number];

export const UIA_CONTROL_TYPES = [
  "Button",
  "Calendar",
  "CheckBox",
  "ComboBox",
  "Edit",
  "Hyperlink",
  "Image",
  "ListItem",
  "List",
  "Menu",
  "MenuBar",
  "MenuItem",
  "ProgressBar",
  "RadioButton",
  "ScrollBar",
  "Slider",
  "Spinner",
  "StatusBar",
  "Tab",
  "TabItem",
  "Text",
  "ToolBar",
  "ToolTip",
  "Tree",
  "TreeItem",
  "Custom",
  "Group",
  "Thumb",
  "DataGrid",
  "DataItem",
  "Document",
  "SplitButton",
  "Window",
  "Pane",
  "Header",
  "HeaderItem",
  "Table",
  "TitleBar",
  "Separator",
  "SemanticZoom",
  "AppBar",
] as const;
export type UiaControlType = (typeof UIA_CONTROL_TYPES)[number];

export const EDITABLE_UIA_CONTROL_TYPES = ["Edit", "Document", "ComboBox", "Spinner"] as const;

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
  /** Solo presente en sesiones v0.3. */
  uia_observation_id?: string;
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

export interface UiaPolicy {
  opt_in: true;
  target_scope: "target_window_and_pid";
  collects_values: false;
  collects_keyboard: false;
  collects_text: false;
  collects_clipboard: false;
  collects_pointer_path: false;
  excludes_sensitive_text: true;
  excludes_passwords: true;
  excludes_editable_field_names: true;
}

export interface UiaControlRect {
  x: number;
  y: number;
  width: number;
  height: number;
}

export interface UiaState {
  enabled: boolean;
  focused: boolean;
  selected: boolean;
  expanded?: boolean;
  checked?: boolean;
  offscreen: boolean;
  read_only: boolean;
}

export interface UiaControl {
  automation_id?: string;
  control_type: UiaControlType;
  name?: string;
  name_omitted?: UiaNameOmission;
  state: UiaState;
  rect: UiaControlRect;
}

export interface UiaObservationEvent {
  type: "uia_observation";
  click_event_id: string;
  status: UiaCaptureStatus;
  control?: UiaControl;
}

export interface UiaClickEvent extends ClickEvent {
  uia_observation_id: string;
}

export type UiaEventKind = MarkerEvent | ScreenshotEvent | UiaClickEvent | UiaObservationEvent;

export interface UiaTimelineEvent {
  event_id: string;
  at_ms: number;
  event: UiaEventKind;
}

export interface UiaInteractionSession {
  contract_version: "0.3";
  session_id: string;
  title: string;
  captured_at: string;
  environment: WindowsEnvironment;
  application: TargetApplication;
  capture_policy: CapturePolicy;
  interaction_policy: InteractionPolicy;
  uia_policy: UiaPolicy;
  screenshots: ScreenshotReference[];
  events: UiaTimelineEvent[];
}

export type ReviewableEventKind = InteractionEventKind | UiaObservationEvent;
export type ReviewableSession = InteractionSessionV02 | UiaInteractionSession;
export interface ReviewableTimelineEvent {
  event_id?: string;
  at_ms: number;
  event: ReviewableEventKind;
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
      fail(joinPath(path, key), "campo no permitido por el contrato");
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
    fail(path, "valor no permitido por el contrato");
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
    fail(path, "no es un identificador válido del contrato");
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

function parseClickEvent(
  obj: RecordLike,
  path: string,
  version: "0.2" | "0.3",
): ClickEvent {
  const required = [
    "type",
    "button",
    "x",
    "y",
    "target_width",
    "target_height",
    "hit",
    "after_capture",
  ];
  if (version === "0.3") required.push("uia_observation_id");
  assertAllowedKeys(obj, path, required, ["before_screenshot_id"]);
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
  if (version === "0.3") {
    event.uia_observation_id = expectIdentifier(
      obj.uia_observation_id,
      joinPath(path, "uia_observation_id"),
    );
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
        event = parseClickEvent(eventObj, eventPath, "0.2");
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

function expectBoolean(value: unknown, path: string): boolean {
  if (typeof value !== "boolean") fail(path, "debe ser booleano");
  return value;
}

function isSensitiveUiaName(value: string): boolean {
  if (value.includes("@")) return true;
  const lower = value.toLowerCase();
  for (const word of lower.split(/[^a-z0-9áéíóúüñ]+/u)) {
    if (
      [
        "password",
        "passwd",
        "pwd",
        "passcode",
        "secret",
        "secreto",
        "token",
        "credencial",
        "credenciales",
        "credential",
        "credentials",
        "contraseña",
        "contrasena",
        "cookie",
        "bearer",
        "cvv",
        "otp",
        "pin",
      ].includes(word)
    ) {
      return true;
    }
  }
  let digitRun = 0;
  for (const char of value) {
    if (char >= "0" && char <= "9") {
      digitRun += 1;
      if (digitRun >= 8) return true;
    } else {
      digitRun = 0;
    }
  }
  return false;
}

function parseUiaPolicy(value: unknown, path: string): UiaPolicy {
  const obj = expectRecord(value, path);
  assertAllowedKeys(obj, path, [
    "opt_in",
    "target_scope",
    "collects_values",
    "collects_keyboard",
    "collects_text",
    "collects_clipboard",
    "collects_pointer_path",
    "excludes_sensitive_text",
    "excludes_passwords",
    "excludes_editable_field_names",
  ]);
  return {
    opt_in: expectLiteral(obj.opt_in, true, joinPath(path, "opt_in")),
    target_scope: expectLiteral(
      obj.target_scope,
      "target_window_and_pid",
      joinPath(path, "target_scope"),
    ),
    collects_values: expectLiteral(
      obj.collects_values,
      false,
      joinPath(path, "collects_values"),
    ),
    collects_keyboard: expectLiteral(
      obj.collects_keyboard,
      false,
      joinPath(path, "collects_keyboard"),
    ),
    collects_text: expectLiteral(obj.collects_text, false, joinPath(path, "collects_text")),
    collects_clipboard: expectLiteral(
      obj.collects_clipboard,
      false,
      joinPath(path, "collects_clipboard"),
    ),
    collects_pointer_path: expectLiteral(
      obj.collects_pointer_path,
      false,
      joinPath(path, "collects_pointer_path"),
    ),
    excludes_sensitive_text: expectLiteral(
      obj.excludes_sensitive_text,
      true,
      joinPath(path, "excludes_sensitive_text"),
    ),
    excludes_passwords: expectLiteral(
      obj.excludes_passwords,
      true,
      joinPath(path, "excludes_passwords"),
    ),
    excludes_editable_field_names: expectLiteral(
      obj.excludes_editable_field_names,
      true,
      joinPath(path, "excludes_editable_field_names"),
    ),
  };
}

function parseUiaState(value: unknown, path: string): UiaState {
  const obj = expectRecord(value, path);
  assertAllowedKeys(obj, path, ["enabled"], [
    "focused",
    "selected",
    "expanded",
    "checked",
    "offscreen",
    "read_only",
  ]);
  const state: UiaState = {
    enabled: expectBoolean(obj.enabled, joinPath(path, "enabled")),
    focused: hasDefined(obj, "focused")
      ? expectBoolean(obj.focused, joinPath(path, "focused"))
      : false,
    selected: hasDefined(obj, "selected")
      ? expectBoolean(obj.selected, joinPath(path, "selected"))
      : false,
    offscreen: hasDefined(obj, "offscreen")
      ? expectBoolean(obj.offscreen, joinPath(path, "offscreen"))
      : false,
    read_only: hasDefined(obj, "read_only")
      ? expectBoolean(obj.read_only, joinPath(path, "read_only"))
      : false,
  };
  if (hasDefined(obj, "expanded")) {
    state.expanded = expectBoolean(obj.expanded, joinPath(path, "expanded"));
  }
  if (hasDefined(obj, "checked")) {
    state.checked = expectBoolean(obj.checked, joinPath(path, "checked"));
  }
  return state;
}

function parseUiaRect(value: unknown, path: string): UiaControlRect {
  const obj = expectRecord(value, path);
  assertAllowedKeys(obj, path, ["x", "y", "width", "height"]);
  return {
    x: expectInteger(obj.x, joinPath(path, "x"), 0, MAX_UIA_EXTENT),
    y: expectInteger(obj.y, joinPath(path, "y"), 0, MAX_UIA_EXTENT),
    width: expectInteger(obj.width, joinPath(path, "width"), 1, MAX_UIA_EXTENT),
    height: expectInteger(obj.height, joinPath(path, "height"), 1, MAX_UIA_EXTENT),
  };
}

function parseUiaControl(value: unknown, path: string): UiaControl {
  const obj = expectRecord(value, path);
  assertAllowedKeys(obj, path, ["control_type", "state", "rect"], [
    "automation_id",
    "name",
    "name_omitted",
  ]);
  const control_type = expectEnum(
    obj.control_type,
    UIA_CONTROL_TYPES,
    joinPath(path, "control_type"),
  ) as UiaControlType;
  const automation_id = readOptionalText(
    obj,
    "automation_id",
    path,
    MAX_FIELD_CHARS,
    false,
  );
  const name = readOptionalText(obj, "name", path, MAX_LABEL_CHARS, false);
  let name_omitted: UiaNameOmission | undefined;
  if (hasDefined(obj, "name_omitted")) {
    name_omitted = expectEnum(
      obj.name_omitted,
      UIA_NAME_OMISSIONS,
      joinPath(path, "name_omitted"),
    );
  }
  if (name !== undefined) {
    if (name_omitted !== undefined) {
      fail(joinPath(path, "name"), "un nombre incluido no puede declararse omitido");
    }
    if ((EDITABLE_UIA_CONTROL_TYPES as readonly string[]).includes(control_type)) {
      fail(joinPath(path, "name"), "los campos editables no pueden incluir nombre");
    }
    if (isSensitiveUiaName(name)) {
      fail(joinPath(path, "name"), "el nombre del control parece texto sensible");
    }
  }
  const state = parseUiaState(obj.state, joinPath(path, "state"));
  const rect = parseUiaRect(obj.rect, joinPath(path, "rect"));
  const control: UiaControl = { control_type, state, rect };
  if (automation_id !== undefined) control.automation_id = automation_id;
  if (name !== undefined) control.name = name;
  if (name_omitted !== undefined) control.name_omitted = name_omitted;
  return control;
}

function parseUiaObservation(value: unknown, path: string): UiaObservationEvent {
  const obj = expectRecord(value, path);
  assertAllowedKeys(obj, path, ["type", "click_event_id", "status"], ["control"]);
  const click_event_id = expectIdentifier(
    obj.click_event_id,
    joinPath(path, "click_event_id"),
  );
  const status = expectEnum(obj.status, UIA_CAPTURE_STATUSES, joinPath(path, "status"));
  if (status === "captured") {
    if (!hasDefined(obj, "control")) {
      fail(joinPath(path, "control"), "una observación capturada requiere control");
    }
    return {
      type: "uia_observation",
      click_event_id,
      status,
      control: parseUiaControl(obj.control, joinPath(path, "control")),
    };
  }
  if (hasDefined(obj, "control")) {
    fail(joinPath(path, "control"), "una observación degradada no puede incluir control");
  }
  return { type: "uia_observation", click_event_id, status };
}

/**
 * Valida una sesión v0.3 (interacción manual con observaciones UIA) y devuelve
 * una copia normalizada con solo campos conocidos.
 */
export function validateInteractionSessionV03(value: unknown): UiaInteractionSession {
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
    "uia_policy",
    "screenshots",
    "events",
  ]);
  const contract_version = expectLiteral(
    root.contract_version,
    UIA_CONTRACT_VERSION,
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
  const uia_policy = parseUiaPolicy(root.uia_policy, "uia_policy");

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
  const eventIds = new Set<string>();
  const events: UiaTimelineEvent[] = [];
  let previousMs: number | null = null;
  for (let index = 0; index < root.events.length; index += 1) {
    const path = `events[${index}]`;
    const timelineObj = expectRecord(root.events[index], path);
    assertAllowedKeys(timelineObj, path, ["event_id", "at_ms", "event"]);
    const event_id = expectIdentifier(timelineObj.event_id, `${path}.event_id`);
    if (eventIds.has(event_id)) {
      fail(`${path}.event_id`, "identificador de evento duplicado");
    }
    eventIds.add(event_id);
    const at_ms = parseAtMs(timelineObj.at_ms, `${path}.at_ms`);
    if (previousMs !== null && at_ms < previousMs) {
      fail(`${path}.at_ms`, "at_ms debe ser no decreciente a lo largo de la línea temporal");
    }
    previousMs = at_ms;

    const eventPath = `${path}.event`;
    const eventObj = expectRecord(timelineObj.event, eventPath);
    const type = expectString(eventObj.type, `${eventPath}.type`);
    let event: UiaEventKind;
    switch (type) {
      case "marker": {
        assertAllowedKeys(eventObj, eventPath, ["type", "kind", "label"]);
        event = {
          type: "marker",
          kind: expectEnum(eventObj.kind, MARKER_KINDS, `${eventPath}.kind`),
          label: readText(eventObj, "label", eventPath, MAX_LABEL_CHARS, false),
        };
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
        event = parseClickEvent(eventObj, eventPath, "0.3") as UiaClickEvent;
        break;
      }
      case "uia_observation": {
        event = parseUiaObservation(eventObj, eventPath);
        break;
      }
      default:
        fail(`${eventPath}.type`, "tipo de evento no permitido por el contrato v0.3");
    }
    events.push({ event_id, at_ms, event });
  }

  const byId = new Map<string, { index: number; event: UiaTimelineEvent }>();
  events.forEach((event, index) => {
    byId.set(event.event_id, { index, event });
  });

  for (let index = 0; index < events.length; index += 1) {
    const timelineEvent = events[index];
    const event = timelineEvent.event;
    const eventPath = `events[${index}].event`;
    if (event.type === "click") {
      if (event.before_screenshot_id !== undefined) {
        const beforeId = event.before_screenshot_id;
        const beforePath = `${eventPath}.before_screenshot_id`;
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
      if (event.after_capture.status === "linked") {
        const afterId = event.after_capture.screenshot_id;
        const capturedAt = event.after_capture.captured_at_ms;
        const afterPath = `${eventPath}.after_capture`;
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
          (screenshot.width !== event.target_width ||
            screenshot.height !== event.target_height)
        ) {
          fail(
            `${afterPath}.screenshot_id`,
            "las dimensiones de la captura posterior deben coincidir con las del objetivo en el clic",
          );
        }
      }
      const observationId = event.uia_observation_id;
      if (observationId === undefined) {
        fail(`${eventPath}.uia_observation_id`, "una sesión v0.3 requiere observación UIA referenciada");
      }
      const observationRef = byId.get(observationId);
      if (
        !observationRef ||
        observationRef.event.event.type !== "uia_observation" ||
        observationRef.index <= index
      ) {
        fail(`${eventPath}.uia_observation_id`, "el clic debe referenciar su observación UIA");
      }
    } else if (event.type === "uia_observation") {
      const reference = byId.get(event.click_event_id);
      if (!reference) {
        fail(
          `${eventPath}.click_event_id`,
          "referencia a un evento de clic inexistente",
        );
      }
      if (reference.event.event.type !== "click") {
        fail(
          `${eventPath}.click_event_id`,
          "la observación debe referenciar un evento de clic",
        );
      }
      if (reference.index >= index) {
        fail(
          `${eventPath}.click_event_id`,
          "el clic referenciado debe ser anterior a la observación",
        );
      }
      if (timelineEvent.at_ms < reference.event.at_ms) {
        fail(
          `${eventPath}.at_ms`,
          "la observación debe ser simultánea o posterior al clic",
        );
      }
      const click = reference.event.event;
      if (click.uia_observation_id !== timelineEvent.event_id) {
        fail(
          `events[${reference.index}].event.uia_observation_id`,
          "el clic debe referenciar la observación UIA recíproca",
        );
      }
      if (event.status === "captured" && event.control) {
        const rect = event.control.rect;
        if (
          rect.x + rect.width > click.target_width ||
          rect.y + rect.height > click.target_height
        ) {
          fail(
            `${eventPath}.control.rect`,
            "el rectángulo UIA debe quedar dentro del objetivo del clic",
          );
        }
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
    uia_policy,
    screenshots,
    events,
  };
}

/** Valida y normaliza una sesión v0.2 o v0.3 según `contract_version`. */
export function validateInteractionSession(value: unknown): ReviewableSession {
  const root = expectRecord(value, "");
  if (root.contract_version === INTERACTION_CONTRACT_VERSION) {
    return validateInteractionSessionV02(value);
  }
  if (root.contract_version === UIA_CONTRACT_VERSION) {
    return validateInteractionSessionV03(value);
  }
  fail("contract_version", 'debe ser "0.2" o "0.3"');
}

/** Acepta objeto decodificado o texto JSON de una sesión v0.2 o v0.3. */
export function parseInteractionSession(input: unknown): ReviewableSession {
  if (typeof input === "string") {
    let decoded: unknown;
    try {
      decoded = JSON.parse(input);
    } catch {
      fail("sesión", "el texto no es un JSON válido");
    }
    return validateInteractionSession(decoded);
  }
  return validateInteractionSession(input);
}

export function parseInteractionSessionV03(input: unknown): UiaInteractionSession {
  if (typeof input === "string") {
    let decoded: unknown;
    try {
      decoded = JSON.parse(input);
    } catch {
      fail("sesión", "el texto no es un JSON válido");
    }
    return validateInteractionSessionV03(decoded);
  }
  return validateInteractionSessionV03(input);
}

/** Límite de texto largo alineado con `MAX_LONG_TEXT_CHARS` del contrato v0.1. */
export const CONTRACT_LONG_TEXT_MAX_CHARS = MAX_LONG_TEXT_CHARS;
