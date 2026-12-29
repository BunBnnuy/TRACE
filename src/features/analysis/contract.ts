/**
 * Contrato TypeScript de la vista previa de análisis de TRACE.
 *
 * Refleja la forma serializada real de `crates/trace-analysis` en el commit
 * `adab967` (`ModelInputContext`, `ModelInputPreview`, `AnalysisRequest`,
 * `ModelResponse`, `ResponseSchemaDocument`, esquemas, límites y códigos de
 * `AnalysisError`). La validación es defensiva y de solo lectura: no ejecuta
 * modelos, no abre archivos y no usa la red.
 *
 * `AnalysisPreviewData` es la frontera de transporte con el anfitrión:
 * - `context` es el `ModelInputContext` serializado por serde.
 * - `context_json` es el texto exacto devuelto por `ModelInputPreview::context_json()`.
 * - `selected_images` son los metadatos de `SelectedImage` sin los bytes PNG;
 *   el anfitrión conserva los bytes para la fase real de envío.
 */

export const ANALYSIS_INPUT_SCHEMA = "trace-analysis-model-input" as const;
export const ANALYSIS_INPUT_SCHEMA_VERSION = "1" as const;
export const ANALYSIS_RESPONSE_SCHEMA = "trace-analysis-response" as const;
export const ANALYSIS_RESPONSE_SCHEMA_VERSION = "1" as const;

export const MAX_IMAGES_BYTES_TOTAL = 64 * 1024 * 1024;
export const MAX_EXPORTED_SCREENSHOTS = 500;
export const MAX_FILTERED_LOG_ENTRIES = 10_000;
export const MAX_LOG_CORRELATIONS_PER_ENTRY = 10_000;
export const MAX_IMAGE_DIMENSION = 32_768;
export const MAX_IMAGE_FILE_BYTES = 32 * 1024 * 1024;
export const MAX_LOG_MESSAGE_CHARS = 2_000;
export const MAX_IDENTIFIER_CHARS = 64;
export const MAX_LOG_ENTRY_ID_CHARS = 128;
export const MAX_RELATIVE_PATH_CHARS = 240;
export const MAX_PATH_SEGMENTS = 16;
export const MAX_PATH_SEGMENT_CHARS = 80;
export const MAX_EVIDENCE_LABEL_CHARS = 200;
export const MAX_UIA_EXTENT = 100_000;
export const MAX_PROVIDER_ID_CHARS = 64;
export const MAX_PROVIDERS = 32;

export const MAX_SELECTED_IMAGES = 16;
export const MAX_SELECTED_LOG_ENTRIES = 32;
export const MAX_SELECTED_IMAGE_BYTES_TOTAL = 64 * 1024 * 1024;
export const MAX_CONTEXT_TIMELINE_EVENTS = 96;
export const MAX_UNTRUSTED_TEXT_CHARS = 384;
export const MAX_CONTEXT_CORRELATIONS_PER_LOG = 8;
export const MAX_CONTEXT_JSON_BYTES = 1024 * 1024;
export const MAX_RESPONSE_BYTES = 64 * 1024;
export const MAX_RESPONSE_SUMMARY_CHARS = 4_000;
export const MAX_RESPONSE_FINDINGS = 32;
export const MAX_RESPONSE_STATEMENT_CHARS = 1_000;
export const MAX_RESPONSE_CITATIONS = 8;
export const MAX_RESPONSE_LIMITATIONS = 16;
export const MAX_RESPONSE_LIMITATION_CHARS = 500;

export const ANALYSIS_LOG_LEVELS = ["debug", "info", "warning", "error"] as const;
export type AnalysisLogLevel = (typeof ANALYSIS_LOG_LEVELS)[number];

export const ANALYSIS_MARKER_KINDS = [
  "start",
  "step",
  "checkpoint",
  "anomaly",
  "end",
] as const;
export type AnalysisMarkerKind = (typeof ANALYSIS_MARKER_KINDS)[number];

export const ANALYSIS_AFTER_CAPTURE_STATUSES = [
  "linked",
  "ambiguous_overlap",
  "paused",
  "window_changed",
  "capture_failed",
  "stopped",
  "target_closed",
  "limit_reached",
] as const;
export type AnalysisAfterCaptureStatus =
  (typeof ANALYSIS_AFTER_CAPTURE_STATUSES)[number];

export const ANALYSIS_UIA_CAPTURE_STATUSES = [
  "captured",
  "timeout",
  "unsupported",
  "target_changed",
  "provider_error",
  "queue_full",
  "stopped",
] as const;
export type AnalysisUiaCaptureStatus =
  (typeof ANALYSIS_UIA_CAPTURE_STATUSES)[number];

export const ANALYSIS_UIA_NAME_OMISSIONS = [
  "password_field",
  "editable_field",
  "sensitive_text",
  "content_text",
  "non_label_control",
] as const;
export type AnalysisUiaNameOmission =
  (typeof ANALYSIS_UIA_NAME_OMISSIONS)[number];

export const ANALYSIS_SUPPORTED_CONTROL_TYPES = [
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
] as const;

export const ANALYSIS_CORRELATED_EVENT_KINDS = [
  "marker",
  "action",
  "screenshot",
  "uia",
] as const;
export type AnalysisCorrelatedEventKind =
  (typeof ANALYSIS_CORRELATED_EVENT_KINDS)[number];

export const ANALYSIS_EVIDENCE_KINDS = [
  "timeline_event",
  "image",
  "log_entry",
  "tester_annotation",
] as const;
export type AnalysisEvidenceKind = (typeof ANALYSIS_EVIDENCE_KINDS)[number];

export const ANALYSIS_EVIDENCE_TRUSTS = [
  "structured_observation",
  "untrusted_data",
] as const;
export type AnalysisEvidenceTrust = (typeof ANALYSIS_EVIDENCE_TRUSTS)[number];

export const ANALYSIS_OMISSION_CODES = [
  "images_not_selected_for_model",
  "logs_not_selected_for_model",
  "filtered_logs_absent",
  "timeline_events_omitted",
  "log_correlations_omitted",
  "untrusted_text_truncated",
] as const;
export type AnalysisOmissionCode = (typeof ANALYSIS_OMISSION_CODES)[number];

export const ANALYSIS_FINDING_KINDS = [
  "observation",
  "tester_report",
  "hypothesis",
] as const;
export type AnalysisFindingKind = (typeof ANALYSIS_FINDING_KINDS)[number];

/** Valores de esfuerzo opcionales admitidos por trace-runner para Claude. */
export const ANALYSIS_EFFORT_VALUES = ["low", "medium", "high", "xhigh", "max"] as const;
export type AnalysisEffort = (typeof ANALYSIS_EFFORT_VALUES)[number];

/** Códigos públicos y estables de `AnalysisError::code()`. */
export const ANALYSIS_ERROR_CODES = [
  "io_error",
  "invalid_package_root",
  "unsafe_package_path",
  "package_file_missing",
  "package_file_not_regular",
  "package_file_too_large",
  "package_too_large",
  "too_many_package_entries",
  "unlisted_package_file",
  "invalid_manifest_json",
  "unsupported_manifest_contract",
  "invalid_manifest",
  "manifest_size_mismatch",
  "manifest_sha256_mismatch",
  "missing_required_package_file",
  "invalid_steps_json",
  "invalid_steps_contract",
  "invalid_filtered_logs_json",
  "invalid_filtered_logs_contract",
  "invalid_png",
  "png_dimensions_mismatch",
  "png_decode_limit_exceeded",
  "too_many_selected_images",
  "duplicate_selected_image",
  "invalid_selected_image",
  "unknown_selected_image",
  "too_many_selected_logs",
  "duplicate_selected_log",
  "invalid_selected_log",
  "unknown_selected_log",
  "selected_image_bytes_exceeded",
  "context_limit_exceeded",
  "invalid_response_json",
  "invalid_response",
  "unknown_evidence_id",
  "serialization_error",
  "analysis_task_failed",
  "invalid_analysis_token",
  "analysis_session_mismatch",
  "analysis_preview_missing",
  "analysis_context_mismatch",
  "analysis_busy",
  "analysis_provider_unavailable",
  "analysis_report_missing",
  "invalid_executable_path",
  "executable_not_regular",
  "executable_not_native",
  "executable_inspection_failed",
  "executable_changed",
  "invalid_limits",
  "restricted_options_missing",
  "restricted_mode_unavailable",
  "invalid_model",
  "invalid_effort",
  "request_encoding_failed",
  "stdin_too_large",
  "context_too_large",
  "selected_image_reverification_failed",
  "approved_input_mismatch",
  "temp_workspace_failed",
  "temp_io_error",
  "process_spawn_failed",
  "process_wait_failed",
  "process_timed_out",
  "process_cancelled",
  "process_output_limit_exceeded",
  "help_process_failed",
  "process_failed",
  "response_too_large",
  "response_missing",
  "response_not_regular",
  "response_read_failed",
  "response_envelope_invalid",
  "invalid_provider_metadata",
  "invalid_preview",
  "report_too_large",
  "invalid_package_directory",
  "unsafe_destination",
  "destination_already_exists",
  "claude_not_detected",
  "native_executable_not_found",
  "provider_detection_failed",
  "provider_not_supported",
] as const;
export type AnalysisErrorCode = (typeof ANALYSIS_ERROR_CODES)[number];

/** Catálogo de capturas validado equivalente a `ScreenshotCandidate`. */
export interface ScreenshotCandidate {
  screenshot_id: string;
  package_path: string;
  width: number;
  height: number;
  sha256: string;
  bytes: number;
}

/** Catálogo de logs validado equivalente a `LogEntryCandidate` (sin mensajes). */
export interface LogEntryCandidate {
  entry_id: string;
  at_ms: number;
  timestamp_utc: string;
  level: AnalysisLogLevel;
  source_id: string;
  correlated_evidence_count: number;
}

/** Petición explícita equivalente a `AnalysisRequest`; vacía por defecto. */
export interface AnalysisRequest {
  selected_screenshots: string[];
  selected_log_entries: string[];
}

/** Proveedor declarado por el anfitrión; la interfaz no conecta ninguno. */
export interface AnalysisProvider {
  id: string;
  name: string;
  description?: string;
  /** `true` externo, `false` local declarado, ausente si no consta. */
  externalProcessing?: boolean;
  /** `false` si el anfitrión lo declara no disponible; ausente equivale a elegible. */
  available?: boolean;
  /** Código estático opcional del motivo de no disponibilidad. */
  unavailableReason?: string;
}

/** Metadatos de `SelectedImage` sin bytes PNG. */
export interface SelectedAnalysisImage {
  evidence_id: string;
  screenshot_id: string;
  package_path: string;
  media_type: "image/png";
  width: number;
  height: number;
  sha256: string;
}

export interface TrustedInstructions {
  source: string;
  trust: "trusted_instructions";
  rules: string[];
}

export interface ContextUncertainty {
  code: string;
  event_index?: number;
  screenshot_id?: string;
  entry_id?: string;
  status?: string;
}

export interface ContextFacts {
  package_integrity: string;
  session_id: string;
  contract_version: "0.2" | "0.3";
  source_session_sha256: string;
  manifest_sha256: string;
  manifest_file_count: number;
  timeline_event_count: number;
  timeline_events_included: number;
  bug_marked_events_total: number;
  available_screenshots: number;
  selected_images: number;
  available_log_entries: number;
  selected_log_entries: number;
  filtered_logs_present: boolean;
  tester_annotations_present: boolean;
  package_uncertainties: ContextUncertainty[];
}

export interface AfterCaptureObservation {
  status: AnalysisAfterCaptureStatus;
  screenshot_id: string | null;
  captured_at_ms: number | null;
}

export interface UiaStateObservation {
  enabled: boolean;
  focused: boolean;
  selected: boolean;
  expanded: boolean | null;
  checked: boolean | null;
  offscreen: boolean;
  read_only: boolean;
}

export interface UiaRectObservation {
  x: number;
  y: number;
  width: number;
  height: number;
}

export interface UiaControlObservation {
  control_type: (typeof ANALYSIS_SUPPORTED_CONTROL_TYPES)[number];
  name_omitted: AnalysisUiaNameOmission | null;
  state: UiaStateObservation;
  rect: UiaRectObservation;
}

export type TimelineEventData =
  | {
      type: "marker";
      marker_kind: AnalysisMarkerKind;
    }
  | {
      type: "screenshot";
      screenshot_id: string;
      included_in_package: boolean;
    }
  | {
      type: "click";
      button: "left" | "right";
      coordinate_space: "target_window_relative_pixels";
      x: number;
      y: number;
      target_width: number;
      target_height: number;
      hit: "target" | "child";
      before_screenshot_id: string | null;
      after_capture: AfterCaptureObservation;
      uia_observation_id: string | null;
    }
  | {
      type: "uia_observation";
      click_event_id: string;
      status: AnalysisUiaCaptureStatus;
      control: UiaControlObservation | null;
    };

export interface TimelineObservation {
  evidence_id: string;
  event_index: number;
  step_id: string;
  event_id: string | null;
  at_ms: number;
  bug_marked: boolean;
  event: TimelineEventData;
}

export interface ImageObservation {
  evidence_id: string;
  screenshot_id: string;
  package_path: string;
  media_type: "image/png";
  width: number;
  height: number;
  sha256: string;
}

export interface CorrelatedEvidenceObservation {
  at_ms: number;
  kind: AnalysisCorrelatedEventKind;
  match_kind: "exact" | "proximity" | null;
  delta_ms: number | null;
  tie: boolean;
  label_truncated: boolean;
}

export interface LogObservation {
  evidence_id: string;
  entry_id: string;
  at_ms: number;
  timestamp_utc: string;
  timestamp_offset_minutes: number;
  level: AnalysisLogLevel;
  original_level: string;
  source_id: string;
  anonymized: boolean;
  message_truncated: boolean;
  correlated_evidence_truncated: boolean;
  correlated_evidence: CorrelatedEvidenceObservation[];
}

export interface Observations {
  timeline: TimelineObservation[];
  images: ImageObservation[];
  logs: LogObservation[];
}

export interface UntrustedDataItem {
  evidence_id: string;
  field: string;
  trust: "untrusted_data";
  text: string;
  truncated: boolean;
}

export interface ContextOmission {
  code: AnalysisOmissionCode;
  count: number;
  detail?: string;
}

export interface EvidenceIndexEntry {
  evidence_id: string;
  kind: AnalysisEvidenceKind;
  source_ref: string;
  trust: AnalysisEvidenceTrust;
}

export interface ResponseSchemaDocument {
  schema: typeof ANALYSIS_RESPONSE_SCHEMA;
  schema_version: typeof ANALYSIS_RESPONSE_SCHEMA_VERSION;
  output_format: "single_json_object_without_markdown";
  additional_properties_allowed: false;
  required_fields: ["summary", "findings", "limitations"];
  summary_max_chars: number;
  findings_min: number;
  findings_max: number;
  finding_allowed_kinds: AnalysisFindingKind[];
  finding_statement_max_chars: number;
  finding_evidence_ids_min: number;
  finding_evidence_ids_max: number;
  limitations_max_items: number;
  limitation_max_chars: number;
  citations_must_exist_in_evidence_index: boolean;
  evidence_id_format: string;
}

export interface ModelInputContext {
  schema: typeof ANALYSIS_INPUT_SCHEMA;
  schema_version: typeof ANALYSIS_INPUT_SCHEMA_VERSION;
  instructions: TrustedInstructions;
  facts: ContextFacts;
  observations: Observations;
  untrusted_data: UntrustedDataItem[];
  omissions: ContextOmission[];
  evidence_index: EvidenceIndexEntry[];
  response_schema: ResponseSchemaDocument;
}

/** Vista previa validada que el anfitrión devuelve al componente. */
export interface AnalysisPreviewData {
  context: ModelInputContext;
  context_json: string;
  selected_images: SelectedAnalysisImage[];
}

export interface ResponseFinding {
  statement: string;
  kind: AnalysisFindingKind;
  evidence_ids: string[];
}

/** Respuesta validada equivalente a `ModelResponse` de `trace-analysis`. */
export interface ModelResponse {
  summary: string;
  findings: ResponseFinding[];
  limitations: string[];
}

export type AnalysisResponseInput = ModelResponse | string;

export interface AnalysisPreviewExpectation {
  sessionId: string;
  screenshots: readonly ScreenshotCandidate[];
  logEntries: readonly LogEntryCandidate[];
  request: AnalysisRequest;
}

/** Error estructural con ruta y motivo estáticos (nunca incluye valores crudos). */
export class AnalysisContractError extends Error {
  readonly path: string;
  readonly reason: string;

  constructor(path: string, reason: string) {
    super(path ? `${path}: ${reason}` : reason);
    this.name = "AnalysisContractError";
    this.path = path;
    this.reason = reason;
  }
}

/** Error tipado que el anfitrión puede lanzar con un código de `AnalysisError`. */
export class AnalysisHostError extends Error {
  readonly code: AnalysisErrorCode;

  constructor(code: AnalysisErrorCode) {
    super(code);
    this.name = "AnalysisHostError";
    this.code = code;
  }
}

const ERROR_CODE_SET: ReadonlySet<string> = new Set(ANALYSIS_ERROR_CODES);
const CONTROL_CHARS_RE = /[\u0000-\u001f\u007f-\u009f]/;
const SHA256_RE = /^[0-9a-f]{64}$/;
const IDENTIFIER_RE = /^[A-Za-z0-9][A-Za-z0-9._-]{0,63}$/;
const OPAQUE_LOG_ID_RE = /^[A-Za-z0-9][A-Za-z0-9._-]{0,127}$/;
const SOURCE_ID_RE = /^source-\d{1,4}$/;
const STEP_ID_RE = /^step-\d{6}$/;
const RESERVED_WINDOWS_NAME_RE = /^(?:CON|PRN|AUX|NUL|COM[1-9]|LPT[1-9])$/i;
const SNAKE_CODE_RE = /^[a-z][a-z0-9_]{0,63}$/;
const ORIGINAL_LEVEL_RE = /^[A-Za-z0-9]{1,32}$/;
const DATE_RE = /^(\d{4})-(\d{2})-(\d{2})T(\d{2}):(\d{2}):(\d{2})(?:\.(\d{1,9}))?Z$/;

type RecordLike = Record<string, unknown>;

function isRecord(value: unknown): value is RecordLike {
  return typeof value === "object" && value !== null && !Array.isArray(value);
}

function hasOwn(obj: RecordLike, key: string): boolean {
  return Object.prototype.hasOwnProperty.call(obj, key);
}

function hasDefined(obj: RecordLike, key: string): boolean {
  return hasOwn(obj, key) && obj[key] !== undefined;
}

function joinPath(base: string, key: string): string {
  return base ? `${base}.${key}` : key;
}

function fail(path: string, reason: string): never {
  throw new AnalysisContractError(path || "datos", reason);
}

export function charCount(value: string): number {
  return Array.from(value).length;
}

export function utf8ByteLength(value: string): number {
  let bytes = 0;
  for (const char of value) {
    const code = char.codePointAt(0) ?? 0;
    if (code <= 0x7f) bytes += 1;
    else if (code <= 0x7ff) bytes += 2;
    else if (code <= 0xffff) bytes += 3;
    else bytes += 4;
  }
  return bytes;
}

export function isKnownAnalysisErrorCode(value: unknown): value is AnalysisErrorCode {
  return typeof value === "string" && ERROR_CODE_SET.has(value);
}

/** Extrae solo un código estático; nunca devuelve mensajes crudos del anfitrión. */
export function extractAnalysisErrorCode(error: unknown): AnalysisErrorCode | null {
  if (error instanceof AnalysisHostError) return error.code;
  if (isKnownAnalysisErrorCode(error)) return error;
  if (typeof error === "object" && error !== null && "code" in error) {
    const code = (error as { code?: unknown }).code;
    if (isKnownAnalysisErrorCode(code)) return code;
  }
  return null;
}

export function isValidIdentifier(value: string): boolean {
  return value.length <= MAX_IDENTIFIER_CHARS && IDENTIFIER_RE.test(value);
}

export function isValidOpaqueLogEntryId(value: string): boolean {
  return (
    value.length <= MAX_LOG_ENTRY_ID_CHARS &&
    OPAQUE_LOG_ID_RE.test(value) &&
    !value.includes("..")
  );
}

export function isValidSha256(value: string): boolean {
  return SHA256_RE.test(value);
}

export function isValidSourceId(value: string): boolean {
  return SOURCE_ID_RE.test(value);
}

export function isValidProviderId(value: string): boolean {
  return (
    value.length <= MAX_PROVIDER_ID_CHARS &&
    /^[A-Za-z0-9][A-Za-z0-9._-]*$/.test(value) &&
    !value.includes("..")
  );
}

export function isValidStepId(value: string): boolean {
  return STEP_ID_RE.test(value);
}

export function isValidRelativePngPath(value: string): boolean {
  if (
    value.length === 0 ||
    value.length > MAX_RELATIVE_PATH_CHARS ||
    value.startsWith("/") ||
    value.endsWith("/") ||
    value.includes("\\") ||
    value.includes(":") ||
    !/^[\x21-\x7e]+$/.test(value)
  ) {
    return false;
  }
  const segments = value.split("/");
  if (segments.length === 0 || segments.length > MAX_PATH_SEGMENTS) return false;
  for (const segment of segments) {
    if (
      segment.length === 0 ||
      segment.length > MAX_PATH_SEGMENT_CHARS ||
      segment === "." ||
      segment === ".." ||
      segment.startsWith(".") ||
      segment.endsWith(".") ||
      !/^[A-Za-z0-9][A-Za-z0-9._-]*$/.test(segment)
    ) {
      return false;
    }
    const stem = segment.split(".")[0] ?? segment;
    if (RESERVED_WINDOWS_NAME_RE.test(stem)) return false;
  }
  return value.endsWith(".png");
}

function isLeapYear(year: number): boolean {
  return (year % 4 === 0 && year % 100 !== 0) || year % 400 === 0;
}

function daysInMonth(year: number, month: number): number {
  if (month === 2) return isLeapYear(year) ? 29 : 28;
  if ([4, 6, 9, 11].includes(month)) return 30;
  if (month >= 1 && month <= 12) return 31;
  return 0;
}

/** Réplica de `valid_utc_timestamp`: RFC 3339 UTC estricto con sufijo Z. */
export function isValidUtcTimestamp(value: string): boolean {
  if (value.length < 20 || value.length > 30) return false;
  const match = DATE_RE.exec(value);
  if (!match) return false;
  const year = Number(match[1]);
  const month = Number(match[2]);
  const day = Number(match[3]);
  const hour = Number(match[4]);
  const minute = Number(match[5]);
  const second = Number(match[6]);
  if (month < 1 || month > 12) return false;
  if (day < 1 || day > daysInMonth(year, month)) return false;
  return hour <= 23 && minute <= 59 && second <= 59;
}

export function isAnalysisLogLevel(value: unknown): value is AnalysisLogLevel {
  return (
    typeof value === "string" &&
    (ANALYSIS_LOG_LEVELS as readonly string[]).includes(value)
  );
}

function expectRecord(value: unknown, path: string): RecordLike {
  if (!isRecord(value)) fail(path, "debe ser un objeto");
  return value;
}

function expectArray(value: unknown, path: string): unknown[] {
  if (!Array.isArray(value)) fail(path, "debe ser una lista");
  return value;
}

function assertExactKeys(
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
      // No se repite el nombre de la propiedad desconocida: podría ser contenido arbitrario.
      fail(path, "contiene un campo no permitido por el contrato");
    }
  }
}

function expectLiteral<T extends string | number | boolean>(
  value: unknown,
  path: string,
  expected: T,
): T {
  if (value !== expected) fail(path, `debe ser ${JSON.stringify(expected)}`);
  return value as T;
}

function expectString(value: unknown, path: string): string {
  if (typeof value !== "string") fail(path, "debe ser texto");
  return value;
}

function expectBoolean(value: unknown, path: string): boolean {
  if (typeof value !== "boolean") fail(path, "debe ser booleano");
  return value;
}

function expectInteger(value: unknown, path: string, min: number, max: number): number {
  if (
    typeof value !== "number" ||
    !Number.isInteger(value) ||
    !Number.isSafeInteger(value) ||
    value < min ||
    value > max
  ) {
    fail(path, `debe ser un entero entre ${min} y ${max}`);
  }
  return value;
}

function expectBoundedText(
  value: unknown,
  path: string,
  maxChars: number,
  nonEmpty = false,
): string {
  const text = expectString(value, path);
  if (nonEmpty && text.trim().length === 0) fail(path, "no puede estar vacío");
  if (charCount(text) > maxChars) fail(path, `no puede superar ${maxChars} caracteres`);
  return text;
}

function expectIdentifier(value: unknown, path: string): string {
  const text = expectString(value, path);
  if (!isValidIdentifier(text)) fail(path, "no es un identificador válido del contrato");
  return text;
}

function expectOpaqueLogId(value: unknown, path: string): string {
  const text = expectString(value, path);
  if (!isValidOpaqueLogEntryId(text)) fail(path, "no es un identificador opaco de log válido");
  return text;
}

function expectSha256(value: unknown, path: string): string {
  const text = expectString(value, path);
  if (!isValidSha256(text)) fail(path, "debe ser un SHA-256 hexadecimal en minúsculas");
  return text;
}

function expectUtcTimestamp(value: unknown, path: string): string {
  const text = expectString(value, path);
  if (!isValidUtcTimestamp(text)) fail(path, "debe ser un instante UTC RFC 3339 con sufijo Z");
  return text;
}

function expectRelativePngPath(value: unknown, path: string): string {
  const text = expectString(value, path);
  if (!isValidRelativePngPath(text)) fail(path, "debe ser una ruta PNG relativa segura");
  return text;
}

function expectNullableIdentifier(value: unknown, path: string): string | null {
  if (value === null) return null;
  return expectIdentifier(value, path);
}

function expectOneOf<T extends string>(
  value: unknown,
  path: string,
  allowed: readonly T[],
): T {
  if (typeof value !== "string" || !(allowed as readonly string[]).includes(value)) {
    fail(path, "valor no admitido por el contrato");
  }
  return value as T;
}

/** Valida el catálogo de capturas y devuelve una copia con solo campos conocidos. */
export function validateScreenshotCandidates(value: unknown): ScreenshotCandidate[] {
  const list = expectArray(value, "screenshots");
  if (list.length > MAX_EXPORTED_SCREENSHOTS) {
    fail("screenshots", `no puede superar ${MAX_EXPORTED_SCREENSHOTS} capturas`);
  }
  const ids = new Set<string>();
  const paths = new Set<string>();
  return list.map((item, index) => {
    const path = `screenshots[${index}]`;
    const obj = expectRecord(item, path);
    assertExactKeys(obj, path, [
      "screenshot_id",
      "package_path",
      "width",
      "height",
      "sha256",
      "bytes",
    ]);
    const screenshot_id = expectIdentifier(obj.screenshot_id, `${path}.screenshot_id`);
    if (ids.has(screenshot_id)) fail(`${path}.screenshot_id`, "identificador de captura duplicado");
    ids.add(screenshot_id);
    const package_path = expectRelativePngPath(obj.package_path, `${path}.package_path`);
    if (paths.has(package_path)) fail(`${path}.package_path`, "ruta de captura duplicada");
    paths.add(package_path);
    return {
      screenshot_id,
      package_path,
      width: expectInteger(obj.width, `${path}.width`, 1, MAX_IMAGE_DIMENSION),
      height: expectInteger(obj.height, `${path}.height`, 1, MAX_IMAGE_DIMENSION),
      sha256: expectSha256(obj.sha256, `${path}.sha256`),
      bytes: expectInteger(obj.bytes, `${path}.bytes`, 1, MAX_IMAGE_FILE_BYTES),
    };
  });
}

/** Valida el catálogo de logs (solo metadatos, sin mensajes). */
export function validateLogEntryCandidates(value: unknown): LogEntryCandidate[] {
  const list = expectArray(value, "logEntries");
  if (list.length > MAX_FILTERED_LOG_ENTRIES) {
    fail("logEntries", `no puede superar ${MAX_FILTERED_LOG_ENTRIES} entradas`);
  }
  const ids = new Set<string>();
  return list.map((item, index) => {
    const path = `logEntries[${index}]`;
    const obj = expectRecord(item, path);
    assertExactKeys(obj, path, [
      "entry_id",
      "at_ms",
      "timestamp_utc",
      "level",
      "source_id",
      "correlated_evidence_count",
    ]);
    const entry_id = expectOpaqueLogId(obj.entry_id, `${path}.entry_id`);
    if (ids.has(entry_id)) fail(`${path}.entry_id`, "identificador de log duplicado");
    ids.add(entry_id);
    const source_id = expectString(obj.source_id, `${path}.source_id`);
    if (!isValidSourceId(source_id)) fail(`${path}.source_id`, "debe tener la forma source-N");
    return {
      entry_id,
      at_ms: expectInteger(obj.at_ms, `${path}.at_ms`, 0, Number.MAX_SAFE_INTEGER),
      timestamp_utc: expectUtcTimestamp(obj.timestamp_utc, `${path}.timestamp_utc`),
      level: expectOneOf(obj.level, `${path}.level`, ANALYSIS_LOG_LEVELS),
      source_id,
      correlated_evidence_count: expectInteger(
        obj.correlated_evidence_count,
        `${path}.correlated_evidence_count`,
        0,
        MAX_LOG_CORRELATIONS_PER_ENTRY,
      ),
    };
  });
}

/** Valida las opciones de proveedor aportadas por el anfitrión. */
export function validateProviders(value: unknown): AnalysisProvider[] {
  const list = expectArray(value, "providers");
  if (list.length > MAX_PROVIDERS) fail("providers", `no puede superar ${MAX_PROVIDERS} proveedores`);
  const ids = new Set<string>();
  return list.map((item, index) => {
    const path = `providers[${index}]`;
    const obj = expectRecord(item, path);
    assertExactKeys(
      obj,
      path,
      ["id", "name"],
      ["description", "externalProcessing", "available", "unavailableReason"],
    );
    const id = expectString(obj.id, `${path}.id`);
    if (!isValidProviderId(id)) fail(`${path}.id`, "no es un identificador de proveedor válido");
    if (ids.has(id)) fail(`${path}.id`, "identificador de proveedor duplicado");
    ids.add(id);
    const name = expectBoundedText(obj.name, `${path}.name`, 120, true);
    if (CONTROL_CHARS_RE.test(name)) fail(`${path}.name`, "no puede contener caracteres de control");
    const provider: AnalysisProvider = { id, name };
    if (hasDefined(obj, "description")) {
      const description = expectBoundedText(obj.description, `${path}.description`, 400);
      if (CONTROL_CHARS_RE.test(description)) {
        fail(`${path}.description`, "no puede contener caracteres de control");
      }
      if (description.length > 0) provider.description = description;
    }
    if (hasDefined(obj, "externalProcessing")) {
      provider.externalProcessing = expectBoolean(
        obj.externalProcessing,
        `${path}.externalProcessing`,
      );
    }
    if (hasDefined(obj, "available")) {
      provider.available = expectBoolean(obj.available, `${path}.available`);
    }
    if (hasDefined(obj, "unavailableReason")) {
      const reason = expectBoundedText(
        obj.unavailableReason,
        `${path}.unavailableReason`,
        200,
      );
      if (CONTROL_CHARS_RE.test(reason)) {
        fail(`${path}.unavailableReason`, "no puede contener caracteres de control");
      }
      if (reason.length > 0) provider.unavailableReason = reason;
    }
    return provider;
  });
}

/** Valida una petición explícita contra los catálogos; no usa valores en errores. */
export function validateAnalysisRequest(
  value: unknown,
  screenshots: readonly ScreenshotCandidate[],
  logEntries: readonly LogEntryCandidate[],
  basePath = "request",
): AnalysisRequest {
  const obj = expectRecord(value, basePath);
  assertExactKeys(obj, basePath, ["selected_screenshots", "selected_log_entries"]);
  const screenshotList = expectArray(obj.selected_screenshots, `${basePath}.selected_screenshots`);
  if (screenshotList.length > MAX_SELECTED_IMAGES) {
    fail(`${basePath}.selected_screenshots`, `no puede superar ${MAX_SELECTED_IMAGES} imágenes`);
  }
  const knownShots = new Set(screenshots.map((item) => item.screenshot_id));
  const shotSeen = new Set<string>();
  const selectedScreenshots: string[] = [];
  for (let index = 0; index < screenshotList.length; index += 1) {
    const path = `${basePath}.selected_screenshots[${index}]`;
    const id = expectIdentifier(screenshotList[index], path);
    if (shotSeen.has(id)) fail(path, "imagen duplicada");
    shotSeen.add(id);
    if (!knownShots.has(id)) fail(path, "imagen inexistente en el catálogo");
    selectedScreenshots.push(id);
  }
  const logList = expectArray(obj.selected_log_entries, `${basePath}.selected_log_entries`);
  if (logList.length > MAX_SELECTED_LOG_ENTRIES) {
    fail(`${basePath}.selected_log_entries`, `no puede superar ${MAX_SELECTED_LOG_ENTRIES} logs`);
  }
  const knownLogs = new Set(logEntries.map((item) => item.entry_id));
  const logSeen = new Set<string>();
  const selectedLogEntries: string[] = [];
  for (let index = 0; index < logList.length; index += 1) {
    const path = `${basePath}.selected_log_entries[${index}]`;
    const id = expectOpaqueLogId(logList[index], path);
    if (logSeen.has(id)) fail(path, "log duplicado");
    logSeen.add(id);
    if (!knownLogs.has(id)) fail(path, "log inexistente en el catálogo");
    selectedLogEntries.push(id);
  }
  return {
    selected_screenshots: selectedScreenshots,
    selected_log_entries: selectedLogEntries,
  };
}

function expectOmissionCode(value: unknown, path: string): AnalysisOmissionCode {
  return expectOneOf(value, path, ANALYSIS_OMISSION_CODES);
}

function validateTrustedInstructions(value: unknown, path: string): void {
  const obj = expectRecord(value, path);
  assertExactKeys(obj, path, ["source", "trust", "rules"]);
  expectBoundedText(obj.source, `${path}.source`, 120, true);
  expectLiteral(obj.trust, `${path}.trust`, "trusted_instructions");
  const rules = expectArray(obj.rules, `${path}.rules`);
  if (rules.length === 0 || rules.length > 32) {
    fail(`${path}.rules`, "debe contener entre 1 y 32 reglas");
  }
  rules.forEach((rule, index) => {
    expectBoundedText(rule, `${path}.rules[${index}]`, 2_000, true);
  });
}

function validateContextUncertainty(value: unknown, path: string): void {
  const obj = expectRecord(value, path);
  assertExactKeys(
    obj,
    path,
    ["code"],
    ["event_index", "screenshot_id", "entry_id", "status"],
  );
  const code = expectString(obj.code, `${path}.code`);
  if (!SNAKE_CODE_RE.test(code)) fail(`${path}.code`, "debe ser un código estable en snake_case");
  if (hasDefined(obj, "event_index")) {
    expectInteger(obj.event_index, `${path}.event_index`, 0, Number.MAX_SAFE_INTEGER);
  }
  if (hasDefined(obj, "screenshot_id")) {
    expectIdentifier(obj.screenshot_id, `${path}.screenshot_id`);
  }
  if (hasDefined(obj, "entry_id")) {
    expectOpaqueLogId(obj.entry_id, `${path}.entry_id`);
  }
  if (hasDefined(obj, "status")) {
    const status = expectString(obj.status, `${path}.status`);
    if (!SNAKE_CODE_RE.test(status)) fail(`${path}.status`, "debe ser un estado estable en snake_case");
  }
}

function validateContextFacts(value: unknown, path: string): void {
  const obj = expectRecord(value, path);
  assertExactKeys(obj, path, [
    "package_integrity",
    "session_id",
    "contract_version",
    "source_session_sha256",
    "manifest_sha256",
    "manifest_file_count",
    "timeline_event_count",
    "timeline_events_included",
    "bug_marked_events_total",
    "available_screenshots",
    "selected_images",
    "available_log_entries",
    "selected_log_entries",
    "filtered_logs_present",
    "tester_annotations_present",
    "package_uncertainties",
  ]);
  expectBoundedText(obj.package_integrity, `${path}.package_integrity`, 200, true);
  expectIdentifier(obj.session_id, `${path}.session_id`);
  expectOneOf(obj.contract_version, `${path}.contract_version`, ["0.2", "0.3"] as const);
  expectSha256(obj.source_session_sha256, `${path}.source_session_sha256`);
  expectSha256(obj.manifest_sha256, `${path}.manifest_sha256`);
  for (const key of [
    "manifest_file_count",
    "timeline_event_count",
    "timeline_events_included",
    "bug_marked_events_total",
    "available_screenshots",
    "selected_images",
    "available_log_entries",
    "selected_log_entries",
  ] as const) {
    expectInteger(obj[key], `${path}.${key}`, 0, Number.MAX_SAFE_INTEGER);
  }
  expectBoolean(obj.filtered_logs_present, `${path}.filtered_logs_present`);
  expectBoolean(obj.tester_annotations_present, `${path}.tester_annotations_present`);
  const list = expectArray(obj.package_uncertainties, `${path}.package_uncertainties`);
  if (list.length > 10_000) fail(`${path}.package_uncertainties`, "demasiados elementos");
  list.forEach((item, index) =>
    validateContextUncertainty(item, `${path}.package_uncertainties[${index}]`),
  );
}

function validateAfterCapture(value: unknown, path: string): void {
  const obj = expectRecord(value, path);
  assertExactKeys(obj, path, ["status", "screenshot_id", "captured_at_ms"]);
  const status = expectOneOf(obj.status, `${path}.status`, ANALYSIS_AFTER_CAPTURE_STATUSES);
  const screenshotId = expectNullableIdentifier(obj.screenshot_id, `${path}.screenshot_id`);
  const capturedAt =
    obj.captured_at_ms === null
      ? null
      : expectInteger(obj.captured_at_ms, `${path}.captured_at_ms`, 0, Number.MAX_SAFE_INTEGER);
  if (status === "linked") {
    if (screenshotId === null || capturedAt === null) {
      fail(path, "una captura vinculada requiere screenshot_id y captured_at_ms");
    }
  } else if (screenshotId !== null || capturedAt !== null) {
    fail(path, "una captura no vinculada no puede incluir screenshot_id ni captured_at_ms");
  }
}

function validateUiaControl(value: unknown, path: string): void {
  const obj = expectRecord(value, path);
  assertExactKeys(obj, path, ["control_type", "name_omitted", "state", "rect"]);
  expectOneOf(obj.control_type, `${path}.control_type`, ANALYSIS_SUPPORTED_CONTROL_TYPES);
  if (obj.name_omitted !== null) {
    expectOneOf(obj.name_omitted, `${path}.name_omitted`, ANALYSIS_UIA_NAME_OMISSIONS);
  }
  const state = expectRecord(obj.state, `${path}.state`);
  assertExactKeys(state, `${path}.state`, [
    "enabled",
    "focused",
    "selected",
    "expanded",
    "checked",
    "offscreen",
    "read_only",
  ]);
  for (const key of ["enabled", "focused", "selected", "offscreen", "read_only"] as const) {
    expectBoolean(state[key], `${path}.state.${key}`);
  }
  for (const key of ["expanded", "checked"] as const) {
    if (state[key] !== null) expectBoolean(state[key], `${path}.state.${key}`);
  }
  const rect = expectRecord(obj.rect, `${path}.rect`);
  assertExactKeys(rect, `${path}.rect`, ["x", "y", "width", "height"]);
  for (const key of ["x", "y", "width", "height"] as const) {
    expectInteger(rect[key], `${path}.rect.${key}`, 0, MAX_UIA_EXTENT);
  }
}

function validateTimelineEvent(
  value: unknown,
  path: string,
  contractVersion: "0.2" | "0.3",
): void {
  const obj = expectRecord(value, path);
  const type = expectString(obj.type, `${path}.type`);
  switch (type) {
    case "marker": {
      assertExactKeys(obj, path, ["type", "marker_kind"]);
      expectOneOf(obj.marker_kind, `${path}.marker_kind`, ANALYSIS_MARKER_KINDS);
      return;
    }
    case "screenshot": {
      assertExactKeys(obj, path, ["type", "screenshot_id", "included_in_package"]);
      expectIdentifier(obj.screenshot_id, `${path}.screenshot_id`);
      expectBoolean(obj.included_in_package, `${path}.included_in_package`);
      return;
    }
    case "click": {
      assertExactKeys(obj, path, [
        "type",
        "button",
        "coordinate_space",
        "x",
        "y",
        "target_width",
        "target_height",
        "hit",
        "before_screenshot_id",
        "after_capture",
        "uia_observation_id",
      ]);
      expectOneOf(obj.button, `${path}.button`, ["left", "right"] as const);
      expectLiteral(obj.coordinate_space, `${path}.coordinate_space`, "target_window_relative_pixels");
      const targetWidth = expectInteger(
        obj.target_width,
        `${path}.target_width`,
        1,
        MAX_IMAGE_DIMENSION,
      );
      const targetHeight = expectInteger(
        obj.target_height,
        `${path}.target_height`,
        1,
        MAX_IMAGE_DIMENSION,
      );
      expectInteger(obj.x, `${path}.x`, 0, targetWidth - 1);
      expectInteger(obj.y, `${path}.y`, 0, targetHeight - 1);
      expectOneOf(obj.hit, `${path}.hit`, ["target", "child"] as const);
      expectNullableIdentifier(obj.before_screenshot_id, `${path}.before_screenshot_id`);
      validateAfterCapture(obj.after_capture, `${path}.after_capture`);
      if (contractVersion === "0.2") {
        if (obj.uia_observation_id !== null) {
          fail(`${path}.uia_observation_id`, "debe ser null en el contrato 0.2");
        }
      } else {
        expectIdentifier(obj.uia_observation_id, `${path}.uia_observation_id`);
      }
      return;
    }
    case "uia_observation": {
      if (contractVersion !== "0.3") {
        fail(`${path}.type`, "uia_observation solo está permitido en el contrato 0.3");
      }
      assertExactKeys(obj, path, ["type", "click_event_id", "status", "control"]);
      expectIdentifier(obj.click_event_id, `${path}.click_event_id`);
      const status = expectOneOf(obj.status, `${path}.status`, ANALYSIS_UIA_CAPTURE_STATUSES);
      if (status === "captured") {
        if (obj.control === null) fail(`${path}.control`, "una observación capturada requiere control");
        validateUiaControl(obj.control, `${path}.control`);
      } else if (obj.control !== null) {
        fail(`${path}.control`, "una observación degradada no puede incluir control");
      }
      return;
    }
    default:
      fail(`${path}.type`, "tipo de evento de línea temporal no admitido");
  }
}

function validateTimeline(value: unknown, path: string, contractVersion: "0.2" | "0.3"): void {
  const list = expectArray(value, path);
  if (list.length > MAX_CONTEXT_TIMELINE_EVENTS) {
    fail(path, `no puede superar ${MAX_CONTEXT_TIMELINE_EVENTS} eventos`);
  }
  let previousIndex = -1;
  const ids = new Set<string>();
  list.forEach((item, index) => {
    const itemPath = `${path}[${index}]`;
    const obj = expectRecord(item, itemPath);
    assertExactKeys(obj, itemPath, [
      "evidence_id",
      "event_index",
      "step_id",
      "event_id",
      "at_ms",
      "bug_marked",
      "event",
    ]);
    const stepId = expectString(obj.step_id, `${itemPath}.step_id`);
    if (!isValidStepId(stepId)) fail(`${itemPath}.step_id`, "debe tener la forma step-XXXXXX");
    const evidenceId = expectString(obj.evidence_id, `${itemPath}.evidence_id`);
    if (evidenceId !== `event:${stepId}`) {
      fail(`${itemPath}.evidence_id`, "debe corresponder a event:<step_id>");
    }
    if (ids.has(evidenceId)) fail(`${itemPath}.evidence_id`, "evidencia de evento duplicada");
    ids.add(evidenceId);
    const eventIndex = expectInteger(
      obj.event_index,
      `${itemPath}.event_index`,
      0,
      Number.MAX_SAFE_INTEGER,
    );
    if (eventIndex <= previousIndex) {
      fail(`${itemPath}.event_index`, "los eventos deben estar en orden creciente de índice");
    }
    previousIndex = eventIndex;
    if (contractVersion === "0.2") {
      if (obj.event_id !== null) fail(`${itemPath}.event_id`, "debe ser null en el contrato 0.2");
    } else {
      expectIdentifier(obj.event_id, `${itemPath}.event_id`);
    }
    expectInteger(obj.at_ms, `${itemPath}.at_ms`, 0, Number.MAX_SAFE_INTEGER);
    expectBoolean(obj.bug_marked, `${itemPath}.bug_marked`);
    validateTimelineEvent(obj.event, `${itemPath}.event`, contractVersion);
  });
}

function validateImages(value: unknown, path: string): void {
  const list = expectArray(value, path);
  if (list.length > MAX_SELECTED_IMAGES) {
    fail(path, `no puede superar ${MAX_SELECTED_IMAGES} imágenes`);
  }
  const ids = new Set<string>();
  list.forEach((item, index) => {
    const itemPath = `${path}[${index}]`;
    const obj = expectRecord(item, itemPath);
    assertExactKeys(obj, itemPath, [
      "evidence_id",
      "screenshot_id",
      "package_path",
      "media_type",
      "width",
      "height",
      "sha256",
    ]);
    const screenshotId = expectIdentifier(obj.screenshot_id, `${itemPath}.screenshot_id`);
    if (ids.has(screenshotId)) fail(`${itemPath}.screenshot_id`, "captura duplicada");
    ids.add(screenshotId);
    const evidenceId = expectString(obj.evidence_id, `${itemPath}.evidence_id`);
    if (evidenceId !== `image:${screenshotId}`) {
      fail(`${itemPath}.evidence_id`, "debe corresponder a image:<screenshot_id>");
    }
    expectRelativePngPath(obj.package_path, `${itemPath}.package_path`);
    expectLiteral(obj.media_type, `${itemPath}.media_type`, "image/png");
    expectInteger(obj.width, `${itemPath}.width`, 1, MAX_IMAGE_DIMENSION);
    expectInteger(obj.height, `${itemPath}.height`, 1, MAX_IMAGE_DIMENSION);
    expectSha256(obj.sha256, `${itemPath}.sha256`);
  });
}

function validateCorrelatedEvidence(value: unknown, path: string): void {
  const obj = expectRecord(value, path);
  assertExactKeys(obj, path, [
    "at_ms",
    "kind",
    "match_kind",
    "delta_ms",
    "tie",
    "label_truncated",
  ]);
  expectInteger(obj.at_ms, `${path}.at_ms`, 0, Number.MAX_SAFE_INTEGER);
  expectOneOf(obj.kind, `${path}.kind`, ANALYSIS_CORRELATED_EVENT_KINDS);
  const matchKind =
    obj.match_kind === null
      ? null
      : expectOneOf(obj.match_kind, `${path}.match_kind`, ["exact", "proximity"] as const);
  const delta =
    obj.delta_ms === null
      ? null
      : expectInteger(obj.delta_ms, `${path}.delta_ms`, -Number.MAX_SAFE_INTEGER, Number.MAX_SAFE_INTEGER);
  const tie = expectBoolean(obj.tie, `${path}.tie`);
  expectBoolean(obj.label_truncated, `${path}.label_truncated`);
  if (matchKind === null) {
    if (delta !== null || tie) fail(path, "sin match_kind no puede haber delta_ms ni empate");
  } else if (matchKind === "exact") {
    if (delta !== 0 || tie) fail(path, "una coincidencia exacta requiere delta_ms 0 y sin empate");
  } else if (delta === null || delta === 0) {
    fail(path, "una coincidencia por proximidad requiere delta_ms distinto de cero");
  }
}

function validateLogs(value: unknown, path: string): void {
  const list = expectArray(value, path);
  if (list.length > MAX_SELECTED_LOG_ENTRIES) {
    fail(path, `no puede superar ${MAX_SELECTED_LOG_ENTRIES} entradas`);
  }
  const ids = new Set<string>();
  list.forEach((item, index) => {
    const itemPath = `${path}[${index}]`;
    const obj = expectRecord(item, itemPath);
    assertExactKeys(obj, itemPath, [
      "evidence_id",
      "entry_id",
      "at_ms",
      "timestamp_utc",
      "timestamp_offset_minutes",
      "level",
      "original_level",
      "source_id",
      "anonymized",
      "message_truncated",
      "correlated_evidence_truncated",
      "correlated_evidence",
    ]);
    const entryId = expectOpaqueLogId(obj.entry_id, `${itemPath}.entry_id`);
    if (ids.has(entryId)) fail(`${itemPath}.entry_id`, "entrada de log duplicada");
    ids.add(entryId);
    const evidenceId = expectString(obj.evidence_id, `${itemPath}.evidence_id`);
    if (evidenceId !== `log:${entryId}`) {
      fail(`${itemPath}.evidence_id`, "debe corresponder a log:<entry_id>");
    }
    expectInteger(obj.at_ms, `${itemPath}.at_ms`, 0, Number.MAX_SAFE_INTEGER);
    expectUtcTimestamp(obj.timestamp_utc, `${itemPath}.timestamp_utc`);
    expectInteger(obj.timestamp_offset_minutes, `${itemPath}.timestamp_offset_minutes`, -(23 * 60 + 59), 23 * 60 + 59);
    expectOneOf(obj.level, `${itemPath}.level`, ANALYSIS_LOG_LEVELS);
    const originalLevel = expectString(obj.original_level, `${itemPath}.original_level`);
    if (!ORIGINAL_LEVEL_RE.test(originalLevel)) {
      fail(`${itemPath}.original_level`, "debe ser alfanumérico ASCII de 1 a 32 caracteres");
    }
    const sourceId = expectString(obj.source_id, `${itemPath}.source_id`);
    if (!isValidSourceId(sourceId)) fail(`${itemPath}.source_id`, "debe tener la forma source-N");
    expectBoolean(obj.anonymized, `${itemPath}.anonymized`);
    expectBoolean(obj.message_truncated, `${itemPath}.message_truncated`);
    expectBoolean(
      obj.correlated_evidence_truncated,
      `${itemPath}.correlated_evidence_truncated`,
    );
    const correlations = expectArray(obj.correlated_evidence, `${itemPath}.correlated_evidence`);
    if (correlations.length > MAX_CONTEXT_CORRELATIONS_PER_LOG) {
      fail(`${itemPath}.correlated_evidence`, `no puede superar ${MAX_CONTEXT_CORRELATIONS_PER_LOG}`);
    }
    correlations.forEach((correlation, correlationIndex) =>
      validateCorrelatedEvidence(
        correlation,
        `${itemPath}.correlated_evidence[${correlationIndex}]`,
      ),
    );
  });
}

function validateUntrustedData(value: unknown, path: string): void {
  const list = expectArray(value, path);
  if (list.length > 20_000) fail(path, "demasiados elementos");
  list.forEach((item, index) => {
    const itemPath = `${path}[${index}]`;
    const obj = expectRecord(item, itemPath);
    assertExactKeys(obj, itemPath, ["evidence_id", "field", "trust", "text", "truncated"]);
    expectBoundedText(obj.evidence_id, `${itemPath}.evidence_id`, 256, true);
    const field = expectBoundedText(obj.field, `${itemPath}.field`, 160, true);
    if (CONTROL_CHARS_RE.test(field)) fail(`${itemPath}.field`, "no puede contener caracteres de control");
    expectLiteral(obj.trust, `${itemPath}.trust`, "untrusted_data");
    const text = expectString(obj.text, `${itemPath}.text`);
    if (text.length === 0) fail(`${itemPath}.text`, "no puede estar vacío");
    const chars = charCount(text);
    if (chars > MAX_UNTRUSTED_TEXT_CHARS) {
      fail(`${itemPath}.text`, `no puede superar ${MAX_UNTRUSTED_TEXT_CHARS} caracteres`);
    }
    const truncated = expectBoolean(obj.truncated, `${itemPath}.truncated`);
    if (truncated && chars !== MAX_UNTRUSTED_TEXT_CHARS) {
      fail(`${itemPath}.truncated`, "un texto truncado debe tener exactamente el máximo de caracteres");
    }
  });
}

function validateOmissions(value: unknown, path: string): void {
  const list = expectArray(value, path);
  const seen = new Set<string>();
  list.forEach((item, index) => {
    const itemPath = `${path}[${index}]`;
    const obj = expectRecord(item, itemPath);
    assertExactKeys(obj, itemPath, ["code", "count"], ["detail"]);
    const code = expectOmissionCode(obj.code, `${itemPath}.code`);
    if (seen.has(code)) fail(`${itemPath}.code`, "código de omisión duplicado");
    seen.add(code);
    expectInteger(obj.count, `${itemPath}.count`, 1, Number.MAX_SAFE_INTEGER);
    if (hasDefined(obj, "detail")) {
      expectBoundedText(obj.detail, `${itemPath}.detail`, 512, true);
    }
  });
}

function validateEvidenceIndex(value: unknown, path: string): void {
  const list = expectArray(value, path);
  const seen = new Set<string>();
  list.forEach((item, index) => {
    const itemPath = `${path}[${index}]`;
    const obj = expectRecord(item, itemPath);
    assertExactKeys(obj, itemPath, ["evidence_id", "kind", "source_ref", "trust"]);
    const evidenceId = expectBoundedText(obj.evidence_id, `${itemPath}.evidence_id`, 256, true);
    if (seen.has(evidenceId)) fail(`${itemPath}.evidence_id`, "ID de evidencia duplicado");
    seen.add(evidenceId);
    const kind = expectOneOf(obj.kind, `${itemPath}.kind`, ANALYSIS_EVIDENCE_KINDS);
    const sourceRef = expectBoundedText(obj.source_ref, `${itemPath}.source_ref`, 160, true);
    const trust = expectOneOf(obj.trust, `${itemPath}.trust`, ANALYSIS_EVIDENCE_TRUSTS);
    if (kind === "timeline_event") {
      if (!isValidStepId(sourceRef) || evidenceId !== `event:${sourceRef}`) {
        fail(`${itemPath}.evidence_id`, "debe corresponder a event:<step_id>");
      }
      expectLiteral(trust, `${itemPath}.trust`, "structured_observation");
    } else if (kind === "image") {
      if (!isValidIdentifier(sourceRef) || evidenceId !== `image:${sourceRef}`) {
        fail(`${itemPath}.evidence_id`, "debe corresponder a image:<screenshot_id>");
      }
      expectLiteral(trust, `${itemPath}.trust`, "structured_observation");
    } else if (kind === "log_entry") {
      if (!isValidOpaqueLogEntryId(sourceRef) || evidenceId !== `log:${sourceRef}`) {
        fail(`${itemPath}.evidence_id`, "debe corresponder a log:<entry_id>");
      }
      expectLiteral(trust, `${itemPath}.trust`, "structured_observation");
    } else {
      if (sourceRef !== "expected" && sourceRef !== "observed") {
        fail(`${itemPath}.source_ref`, "debe ser expected u observed");
      }
      if (evidenceId !== `annotation:${sourceRef}`) {
        fail(`${itemPath}.evidence_id`, "debe corresponder a annotation:<expected|observed>");
      }
      expectLiteral(trust, `${itemPath}.trust`, "untrusted_data");
    }
  });
}

function validateResponseSchemaDocument(value: unknown, path: string): void {
  const obj = expectRecord(value, path);
  assertExactKeys(obj, path, [
    "schema",
    "schema_version",
    "output_format",
    "additional_properties_allowed",
    "required_fields",
    "summary_max_chars",
    "findings_min",
    "findings_max",
    "finding_allowed_kinds",
    "finding_statement_max_chars",
    "finding_evidence_ids_min",
    "finding_evidence_ids_max",
    "limitations_max_items",
    "limitation_max_chars",
    "citations_must_exist_in_evidence_index",
    "evidence_id_format",
  ]);
  expectLiteral(obj.schema, `${path}.schema`, ANALYSIS_RESPONSE_SCHEMA);
  expectLiteral(obj.schema_version, `${path}.schema_version`, ANALYSIS_RESPONSE_SCHEMA_VERSION);
  expectLiteral(
    obj.output_format,
    `${path}.output_format`,
    "single_json_object_without_markdown",
  );
  expectLiteral(obj.additional_properties_allowed, `${path}.additional_properties_allowed`, false);
  const requiredFields = expectArray(obj.required_fields, `${path}.required_fields`);
  if (
    requiredFields.length !== 3 ||
    requiredFields[0] !== "summary" ||
    requiredFields[1] !== "findings" ||
    requiredFields[2] !== "limitations"
  ) {
    fail(`${path}.required_fields`, "debe ser [summary, findings, limitations]");
  }
  expectLiteral(obj.summary_max_chars, `${path}.summary_max_chars`, MAX_RESPONSE_SUMMARY_CHARS);
  expectLiteral(obj.findings_min, `${path}.findings_min`, 1);
  expectLiteral(obj.findings_max, `${path}.findings_max`, MAX_RESPONSE_FINDINGS);
  const allowedKinds = expectArray(obj.finding_allowed_kinds, `${path}.finding_allowed_kinds`);
  if (
    allowedKinds.length !== ANALYSIS_FINDING_KINDS.length ||
    ANALYSIS_FINDING_KINDS.some((kind, index) => allowedKinds[index] !== kind)
  ) {
    fail(`${path}.finding_allowed_kinds`, "debe listar observation, tester_report e hypothesis en orden");
  }
  expectLiteral(
    obj.finding_statement_max_chars,
    `${path}.finding_statement_max_chars`,
    MAX_RESPONSE_STATEMENT_CHARS,
  );
  expectLiteral(obj.finding_evidence_ids_min, `${path}.finding_evidence_ids_min`, 1);
  expectLiteral(
    obj.finding_evidence_ids_max,
    `${path}.finding_evidence_ids_max`,
    MAX_RESPONSE_CITATIONS,
  );
  expectLiteral(
    obj.limitations_max_items,
    `${path}.limitations_max_items`,
    MAX_RESPONSE_LIMITATIONS,
  );
  expectLiteral(
    obj.limitation_max_chars,
    `${path}.limitation_max_chars`,
    MAX_RESPONSE_LIMITATION_CHARS,
  );
  expectLiteral(
    obj.citations_must_exist_in_evidence_index,
    `${path}.citations_must_exist_in_evidence_index`,
    true,
  );
  expectBoundedText(obj.evidence_id_format, `${path}.evidence_id_format`, 500, true);
}

/**
 * Valida `ModelInputContext` y sus invariantes internas (evidencia, índices,
 * omisiones derivables, datos no confiables y límites).
 */
export function validateModelInputContext(value: unknown): ModelInputContext {
  const context = expectRecord(value, "context");
  assertExactKeys(context, "context", [
    "schema",
    "schema_version",
    "instructions",
    "facts",
    "observations",
    "untrusted_data",
    "omissions",
    "evidence_index",
    "response_schema",
  ]);
  expectLiteral(context.schema, "context.schema", ANALYSIS_INPUT_SCHEMA);
  expectLiteral(context.schema_version, "context.schema_version", ANALYSIS_INPUT_SCHEMA_VERSION);
  validateTrustedInstructions(context.instructions, "context.instructions");
  validateContextFacts(context.facts, "context.facts");
  const facts = context.facts as unknown as ContextFacts;

  const observations = expectRecord(context.observations, "context.observations");
  assertExactKeys(observations, "context.observations", ["timeline", "images", "logs"]);
  validateTimeline(observations.timeline, "context.observations.timeline", facts.contract_version);
  validateImages(observations.images, "context.observations.images");
  validateLogs(observations.logs, "context.observations.logs");
  const timeline = observations.timeline as TimelineObservation[];
  const images = observations.images as ImageObservation[];
  const logs = observations.logs as LogObservation[];

  validateUntrustedData(context.untrusted_data, "context.untrusted_data");
  validateOmissions(context.omissions, "context.omissions");
  validateEvidenceIndex(context.evidence_index, "context.evidence_index");
  validateResponseSchemaDocument(context.response_schema, "context.response_schema");

  const untrusted = context.untrusted_data as UntrustedDataItem[];
  const omissions = context.omissions as ContextOmission[];
  const evidence = context.evidence_index as EvidenceIndexEntry[];

  if (!facts.filtered_logs_present && logs.length > 0) {
    fail("context.facts.filtered_logs_present", "no puede ser false si hay logs seleccionados");
  }
  if (facts.timeline_events_included !== timeline.length) {
    fail("context.facts.timeline_events_included", "no coincide con observations.timeline");
  }
  if (facts.timeline_event_count < timeline.length) {
    fail("context.facts.timeline_event_count", "no puede ser menor que los eventos incluidos");
  }
  if (facts.selected_images !== images.length) {
    fail("context.facts.selected_images", "no coincide con observations.images");
  }
  if (facts.selected_log_entries !== logs.length) {
    fail("context.facts.selected_log_entries", "no coincide con observations.logs");
  }
  if (facts.available_screenshots < images.length) {
    fail("context.facts.available_screenshots", "no puede ser menor que las imágenes seleccionadas");
  }
  if (facts.available_log_entries < logs.length) {
    fail("context.facts.available_log_entries", "no puede ser menor que los logs seleccionados");
  }
  const includedBugMarks = timeline.filter((item) => item.bug_marked).length;
  if (facts.bug_marked_events_total < includedBugMarks) {
    fail("context.facts.bug_marked_events_total", "no puede ser menor que los eventos bug incluidos");
  }

  const omissionByCode = new Map<string, ContextOmission>();
  for (const omission of omissions) omissionByCode.set(omission.code, omission);

  const timelineOmitted = facts.timeline_event_count - timeline.length;
  const timelineOmission = omissionByCode.get("timeline_events_omitted");
  if (timelineOmitted > 0) {
    if (!timelineOmission || timelineOmission.count !== timelineOmitted) {
      fail("context.omissions", "timeline_events_omitted no coincide con los eventos excluidos");
    }
  } else if (timelineOmission) {
    fail("context.omissions", "no debe declarar timeline_events_omitted sin eventos excluidos");
  }

  const truncatedCount = untrusted.filter((item) => item.truncated).length;
  const untrustedOmission = omissionByCode.get("untrusted_text_truncated");
  if (truncatedCount > 0) {
    if (!untrustedOmission || untrustedOmission.count !== truncatedCount) {
      fail("context.omissions", "untrusted_text_truncated no coincide con los textos recortados");
    }
  } else if (untrustedOmission) {
    fail("context.omissions", "no debe declarar untrusted_text_truncated sin textos recortados");
  }

  const absentLogsOmission = omissionByCode.get("filtered_logs_absent");
  if (facts.filtered_logs_present) {
    if (absentLogsOmission) {
      fail("context.omissions", "filtered_logs_absent no puede aparecer si los logs están presentes");
    }
  } else if (!absentLogsOmission || absentLogsOmission.count !== 1) {
    fail("context.omissions", "filtered_logs_absent debe aparecer con conteo 1 si faltan los logs");
  }

  const knownEvidenceIds = new Set(evidence.map((entry) => entry.evidence_id));
  for (const item of untrusted) {
    if (!knownEvidenceIds.has(item.evidence_id)) {
      fail("context.untrusted_data", "referencia a evidencia inexistente en evidence_index");
    }
  }
  const annotationEntries = evidence.filter((entry) => entry.kind === "tester_annotation");
  const annotationSources = annotationEntries.map((entry) => entry.source_ref);
  const canonicalAnnotations = ["expected", "observed"].filter((source) =>
    annotationSources.includes(source),
  );
  if (annotationSources.join("\u001f") !== canonicalAnnotations.join("\u001f")) {
    fail("context.evidence_index", "las anotaciones deben estar en orden canónico y sin duplicados");
  }
  for (const entry of annotationEntries) {
    if (!untrusted.some((item) => item.evidence_id === entry.evidence_id)) {
      fail("context.evidence_index", "una anotación citada debe tener texto no confiable asociado");
    }
  }
  const expectedEvidenceOrder = [
    ...timeline.map((item) => item.evidence_id),
    ...images.map((item) => item.evidence_id),
    ...logs.map((item) => item.evidence_id),
    ...annotationEntries.map((item) => item.evidence_id),
  ];
  const actualEvidenceOrder = evidence.map((item) => item.evidence_id);
  if (actualEvidenceOrder.join("\u001f") !== expectedEvidenceOrder.join("\u001f")) {
    fail("context.evidence_index", "el catálogo debe seguir el orden canónico del contexto");
  }

  return value as ModelInputContext;
}

function deepEqualJson(a: unknown, b: unknown): boolean {
  if (a === b) return true;
  if (Array.isArray(a) || Array.isArray(b)) {
    if (!Array.isArray(a) || !Array.isArray(b) || a.length !== b.length) return false;
    return a.every((item, index) => deepEqualJson(item, b[index]));
  }
  if (isRecord(a) && isRecord(b)) {
    const keysA = Object.keys(a);
    const keysB = Object.keys(b);
    if (keysA.length !== keysB.length) return false;
    return keysA.every((key) => hasOwn(b, key) && deepEqualJson(a[key], b[key]));
  }
  return false;
}

function expectOmissionCount(
  omissionByCode: ReadonlyMap<string, ContextOmission>,
  code: AnalysisOmissionCode,
  expected: number,
): void {
  const omission = omissionByCode.get(code);
  if (expected > 0) {
    if (!omission || omission.count !== expected) {
      fail("context.omissions", `${code} no coincide con el conteo esperado (${expected})`);
    }
  } else if (omission) {
    fail("context.omissions", `${code} no debe aparecer cuando el conteo esperado es 0`);
  }
}

/**
 * Valida la vista previa completa contra el contrato real y contra la sesión,
 * catálogos y petición explícita que la originaron.
 */
export function validateAnalysisPreview(
  value: unknown,
  expected: AnalysisPreviewExpectation,
): AnalysisPreviewData {
  if (!isValidIdentifier(expected.sessionId)) {
    fail("sessionId", "no es un identificador de sesión válido");
  }
  const screenshots = validateScreenshotCandidates(expected.screenshots);
  const logEntries = validateLogEntryCandidates(expected.logEntries);
  const request = validateAnalysisRequest(
    expected.request,
    screenshots,
    logEntries,
    "expected.request",
  );

  const root = expectRecord(value, "preview");
  assertExactKeys(root, "preview", ["context", "context_json", "selected_images"]);
  const context = validateModelInputContext(root.context);
  const { facts, observations, evidence_index: evidence, omissions, untrusted_data: untrusted } =
    context;
  const omissionByCode = new Map<string, ContextOmission>(
    omissions.map((omission) => [omission.code, omission]),
  );

  if (facts.session_id !== expected.sessionId) {
    fail("context.facts.session_id", "no coincide con la sesión actual");
  }
  if (facts.available_screenshots !== screenshots.length) {
    fail("context.facts.available_screenshots", "no coincide con el catálogo de capturas");
  }
  if (facts.available_log_entries !== logEntries.length) {
    fail("context.facts.available_log_entries", "no coincide con el catálogo de logs");
  }
  if (logEntries.length > 0 && !facts.filtered_logs_present) {
    fail("context.facts.filtered_logs_present", "debe ser true si hay entradas de log en el catálogo");
  }

  const shotSet = new Set(request.selected_screenshots);
  const logSet = new Set(request.selected_log_entries);
  const selectedShots = screenshots.filter((item) => shotSet.has(item.screenshot_id));
  const selectedLogs = logEntries.filter((item) => logSet.has(item.entry_id));
  if (
    observations.images.length !== selectedShots.length ||
    observations.images.some((item, index) => item.screenshot_id !== selectedShots[index]?.screenshot_id)
  ) {
    fail("context.observations.images", "debe contener solo las imágenes solicitadas en orden de catálogo");
  }
  if (
    observations.logs.length !== selectedLogs.length ||
    observations.logs.some((item, index) => item.entry_id !== selectedLogs[index]?.entry_id)
  ) {
    fail("context.observations.logs", "debe contener solo los logs solicitados en orden de catálogo");
  }

  let selectedImageBytes = 0;
  observations.images.forEach((image, index) => {
    const candidate = selectedShots[index]!;
    if (
      image.package_path !== candidate.package_path ||
      image.width !== candidate.width ||
      image.height !== candidate.height ||
      image.sha256 !== candidate.sha256
    ) {
      fail(`context.observations.images[${index}]`, "no coincide con la captura del catálogo");
    }
    selectedImageBytes += candidate.bytes;
  });
  if (selectedImageBytes > MAX_SELECTED_IMAGE_BYTES_TOTAL) {
    fail("context.observations.images", "las imágenes seleccionadas superan el máximo agregado de bytes");
  }

  observations.logs.forEach((log, index) => {
    const candidate = selectedLogs[index]!;
    if (
      log.at_ms !== candidate.at_ms ||
      log.timestamp_utc !== candidate.timestamp_utc ||
      log.level !== candidate.level ||
      log.source_id !== candidate.source_id
    ) {
      fail(`context.observations.logs[${index}]`, "no coincide con la entrada de log del catálogo");
    }
    const expectedCorrelations = Math.min(
      candidate.correlated_evidence_count,
      MAX_CONTEXT_CORRELATIONS_PER_LOG,
    );
    if (log.correlated_evidence.length !== expectedCorrelations) {
      fail(
        `context.observations.logs[${index}].correlated_evidence`,
        "no coincide con las correlaciones esperadas del catálogo",
      );
    }
  });

  const selectedImageIds = new Set(selectedShots.map((item) => `image:${item.screenshot_id}`));
  const selectedLogIds = new Set(selectedLogs.map((item) => `log:${item.entry_id}`));
  for (const entry of evidence) {
    if (entry.kind === "image" && !selectedImageIds.has(entry.evidence_id)) {
      fail("context.evidence_index", "incluye una imagen no solicitada");
    }
    if (entry.kind === "log_entry" && !selectedLogIds.has(entry.evidence_id)) {
      fail("context.evidence_index", "incluye un log no solicitado");
    }
  }

  const unselectedImages = screenshots.length - observations.images.length;
  const unselectedLogs = logEntries.length - observations.logs.length;
  expectOmissionCount(omissionByCode, "images_not_selected_for_model", unselectedImages);
  expectOmissionCount(omissionByCode, "logs_not_selected_for_model", unselectedLogs);
  const correlationsOmitted = selectedLogs.reduce((total, candidate, index) => {
    const included = observations.logs[index]?.correlated_evidence.length ?? 0;
    return total + Math.max(0, candidate.correlated_evidence_count - included);
  }, 0);
  expectOmissionCount(omissionByCode, "log_correlations_omitted", correlationsOmitted);
  expectOmissionCount(
    omissionByCode,
    "timeline_events_omitted",
    facts.timeline_event_count - observations.timeline.length,
  );
  expectOmissionCount(
    omissionByCode,
    "untrusted_text_truncated",
    untrusted.filter((item) => item.truncated).length,
  );

  const selectedImageList = expectArray(root.selected_images, "selected_images");
  if (selectedImageList.length > MAX_SELECTED_IMAGES) {
    fail("selected_images", `no puede superar ${MAX_SELECTED_IMAGES} imágenes`);
  }
  const normalizedImages: SelectedAnalysisImage[] = selectedImageList.map((item, index) => {
    const itemPath = `selected_images[${index}]`;
    const obj = expectRecord(item, itemPath);
    assertExactKeys(obj, itemPath, [
      "evidence_id",
      "screenshot_id",
      "package_path",
      "media_type",
      "width",
      "height",
      "sha256",
    ]);
    const screenshot_id = expectIdentifier(obj.screenshot_id, `${itemPath}.screenshot_id`);
    const evidence_id = expectString(obj.evidence_id, `${itemPath}.evidence_id`);
    if (evidence_id !== `image:${screenshot_id}`) {
      fail(`${itemPath}.evidence_id`, "debe corresponder a image:<screenshot_id>");
    }
    return {
      evidence_id,
      screenshot_id,
      package_path: expectRelativePngPath(obj.package_path, `${itemPath}.package_path`),
      media_type: expectLiteral(obj.media_type, `${itemPath}.media_type`, "image/png"),
      width: expectInteger(obj.width, `${itemPath}.width`, 1, MAX_IMAGE_DIMENSION),
      height: expectInteger(obj.height, `${itemPath}.height`, 1, MAX_IMAGE_DIMENSION),
      sha256: expectSha256(obj.sha256, `${itemPath}.sha256`),
    };
  });
  if (!deepEqualJson(normalizedImages, observations.images)) {
    fail("selected_images", "debe coincidir con context.observations.images y sin bytes PNG");
  }

  const contextJson = expectString(root.context_json, "context_json");
  if (contextJson.length === 0) fail("context_json", "no puede estar vacío");
  if (utf8ByteLength(contextJson) > MAX_CONTEXT_JSON_BYTES) {
    fail("context_json", `no puede superar ${MAX_CONTEXT_JSON_BYTES} bytes UTF-8`);
  }
  let parsed: unknown;
  try {
    parsed = JSON.parse(contextJson);
  } catch {
    fail("context_json", "debe ser JSON válido");
  }
  if (!deepEqualJson(parsed, root.context)) {
    fail("context_json", "debe representar exactamente el mismo contexto que context");
  }
  if (contextJson !== JSON.stringify(parsed)) {
    fail("context_json", "debe ser el JSON compacto determinista sin reformatear");
  }

  return value as AnalysisPreviewData;
}

/**
 * Valida un objeto o el JSON estricto de `ModelResponse` contra el catálogo
 * exacto de citas. No repite IDs inventados ni texto de la respuesta en errores.
 */
export function validateAnalysisResponse(
  value: unknown,
  evidenceIndex: readonly Pick<EvidenceIndexEntry, "evidence_id">[],
): ModelResponse {
  let candidate: unknown = value;
  if (typeof value === "string") {
    if (utf8ByteLength(value) > MAX_RESPONSE_BYTES) {
      fail("respuesta", "supera el tamaño máximo permitido");
    }
    try {
      candidate = JSON.parse(value);
    } catch {
      fail("respuesta", "no es JSON válido");
    }
  }
  if (!Array.isArray(evidenceIndex)) {
    fail("evidenceIndex", "debe ser una lista de evidencia citable");
  }
  const knownIds = new Set<string>();
  for (const entry of evidenceIndex) {
    if (isRecord(entry) && typeof entry.evidence_id === "string") {
      knownIds.add(entry.evidence_id);
    }
  }
  const root = expectRecord(candidate, "respuesta");
  assertExactKeys(root, "respuesta", ["summary", "findings", "limitations"]);
  expectBoundedText(root.summary, "respuesta.summary", MAX_RESPONSE_SUMMARY_CHARS, true);

  const findings = expectArray(root.findings, "respuesta.findings");
  if (findings.length < 1 || findings.length > MAX_RESPONSE_FINDINGS) {
    fail("respuesta.findings", `debe contener entre 1 y ${MAX_RESPONSE_FINDINGS} hallazgos`);
  }
  findings.forEach((item, index) => {
    const itemPath = `respuesta.findings[${index}]`;
    const obj = expectRecord(item, itemPath);
    assertExactKeys(obj, itemPath, ["statement", "kind", "evidence_ids"]);
    expectBoundedText(
      obj.statement,
      `${itemPath}.statement`,
      MAX_RESPONSE_STATEMENT_CHARS,
      true,
    );
    const kind = expectOneOf(obj.kind, `${itemPath}.kind`, ANALYSIS_FINDING_KINDS);
    const ids = expectArray(obj.evidence_ids, `${itemPath}.evidence_ids`);
    if (ids.length < 1 || ids.length > MAX_RESPONSE_CITATIONS) {
      fail(
        `${itemPath}.evidence_ids`,
        `debe contener entre 1 y ${MAX_RESPONSE_CITATIONS} citas`,
      );
    }
    const seen = new Set<string>();
    ids.forEach((rawId, citationIndex) => {
      const citationPath = `${itemPath}.evidence_ids[${citationIndex}]`;
      const id = expectString(rawId, citationPath);
      if (seen.has(id)) fail(citationPath, "cita duplicada dentro del hallazgo");
      seen.add(id);
      if (!knownIds.has(id)) fail(citationPath, "cita inexistente en evidence_index");
    });
    if (kind === "observation" && ids.every((id) => typeof id === "string" && id.startsWith("annotation:"))) {
      fail(`${itemPath}.evidence_ids`, "una observación requiere evidencia distinta de anotaciones del tester");
    }
  });

  const limitations = expectArray(root.limitations, "respuesta.limitations");
  if (limitations.length > MAX_RESPONSE_LIMITATIONS) {
    fail("respuesta.limitations", `no puede superar ${MAX_RESPONSE_LIMITATIONS} elementos`);
  }
  limitations.forEach((limitation, index) => {
    expectBoundedText(
      limitation,
      `respuesta.limitations[${index}]`,
      MAX_RESPONSE_LIMITATION_CHARS,
      true,
    );
  });
  return candidate as ModelResponse;
}

/** Convierte y valida el texto JSON de respuesta, como `validate_response_json`. */
export function parseAndValidateAnalysisResponse(
  json: string,
  evidenceIndex: readonly Pick<EvidenceIndexEntry, "evidence_id">[],
): ModelResponse {
  if (typeof json !== "string") fail("respuesta", "debe ser texto JSON");
  return validateAnalysisResponse(json, evidenceIndex);
}
