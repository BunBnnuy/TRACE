/**
 * Contrato TypeScript defensivo del plan de reproducción declarativo
 * (`trace-repro-plan` v1) y de los metadatos publicados por Tauri.
 *
 * Refleja la salida pública de `crates/trace-repro` sin importar código Rust ni
 * ejecutar nada. Todo texto capturado se modela como `UntrustedText`; la UI
 * debe mostrarlo como dato, nunca interpretarlo como HTML ni como instrucción.
 */

export const PLAN_SCHEMA = "trace-repro-plan";
export const PLAN_SCHEMA_VERSION = "1";
export const PLAN_JSON_FILE = "reproduction-plan.json";
export const PLAN_MARKDOWN_FILE = "reproduction-plan.md";
export const REPRODUCTION_DIRECTORY_PREFIX = "trace-repro-";

export const MAX_PLAN_STEPS = 256;
export const MAX_REFERENCE_IMAGES = 256;
export const MAX_PLAN_UNCERTAINTIES = 64;
export const MAX_PLAN_OMISSIONS = 64;
export const MAX_OBSERVED_TARGET_SIZES = 16;
export const MAX_UNTRUSTED_TEXT_CHARS = 384;
export const MAX_TESTER_TEXT_CHARS = 4_000;
export const MAX_PLAN_JSON_BYTES = 2 * 1024 * 1024;
export const MAX_PLAN_MARKDOWN_BYTES = 2 * 1024 * 1024;
export const MAX_SELECTION_IDS = 10_000;
export const UNTRUSTED_TEXT_TRUST = "untrusted_data";
export const DECLARATIVE_ONLY_MODE = "declarative_only";

export const REPRODUCTION_ERROR_CODES = [
  "invalid_analysis_token",
  "reproduction_session_mismatch",
  "reproduction_selection_stale",
  "reproduction_package_changed",
  "reproduction_task_failed",
  "reproduction_output_unexpected",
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
  "manifest_missing",
  "manifest_too_large",
  "manifest_changed",
  "steps_entry_missing",
  "steps_missing",
  "steps_too_large",
  "steps_size_mismatch",
  "steps_sha256_mismatch",
  "plan_json_too_large",
  "plan_markdown_too_large",
  "serialization_error",
  "invalid_output_parent",
  "output_inside_package",
  "output_already_exists",
  "invalid_plan_schema",
  "invalid_plan_session_id",
] as const;
export type ReproductionErrorCode = (typeof REPRODUCTION_ERROR_CODES)[number];

const ERROR_CODE_SET: ReadonlySet<string> = new Set(REPRODUCTION_ERROR_CODES);

export function isKnownReproductionErrorCode(value: unknown): value is ReproductionErrorCode {
  return typeof value === "string" && ERROR_CODE_SET.has(value);
}

export class ReproductionContractError extends Error {
  readonly field: string;
  readonly reason: string;

  constructor(field: string, reason: string) {
    super(field ? `${field}: ${reason}` : reason);
    this.name = "ReproductionContractError";
    this.field = field;
    this.reason = reason;
  }
}

export class ReproductionHostError extends Error {
  readonly code: ReproductionErrorCode;

  constructor(code: ReproductionErrorCode) {
    super(code);
    this.name = "ReproductionHostError";
    this.code = code;
  }
}

export interface ReproductionSelection {
  selectedScreenshots: string[];
  selectedLogEntries: string[];
  /**
   * Regiones sensibles confirmadas de la selección local. No se envían al
   * backend del plan (que revalida contra el paquete exportado); forman parte
   * de la firma para invalidar el plan y el análisis al editarlas.
   */
  privacyRegions?: readonly {
    screenshot_id: string;
    regions: readonly { x: number; y: number; width: number; height: number }[];
  }[];
  /** Firma estable del estado de edición de regiones sensibles. */
  privacyStateKey?: string;
}

export interface UntrustedText {
  trust: "untrusted_data";
  text: string;
  truncated: boolean;
}

export interface PlanExecution {
  mode: "declarative_only";
  auto_execute: false;
  requires_human_authorization: true;
  generates_executable_code: false;
  external_agent_runtime: string;
  runtime_integration: string;
}

export interface PlanTrust {
  policy: string;
  captured_text_trust: "untrusted_data";
  untrusted_fields: string[];
}

export interface Precondition {
  code: string;
  description: string;
}

export interface WindowSize {
  width: number;
  height: number;
}

export interface ObservedWindowSize extends WindowSize {
  occurrences: number;
  first_step_id: string;
}

export interface WindowTarget {
  session_id: string;
  title: UntrustedText | null;
  application: UntrustedText | null;
  identity_status: string;
  selection: string;
  coordinate_space: string;
  relative_to: string;
  size_status: "consistent" | "inconsistent" | "no_click_targets";
  target_size_px: WindowSize | null;
  observed_target_sizes: ObservedWindowSize[];
}

export interface WaitPolicy {
  per_step_max_ms: number;
  total_max_ms: number;
  total_suggested_ms: number;
  basis: string;
}

export interface WaitSuggestion {
  suggested_ms: number;
  observed_gap_ms: number;
  bounded_by: string | null;
}

export type StepStatus = "automatable" | "ambiguous" | "not_automatable";
export type StepKind = "marker" | "screenshot" | "click" | "uia_observation";

export interface StepSource {
  step_id: string;
  event_index: number;
  event_id: string | null;
  at_ms: number;
  kind: StepKind;
  bug_marked: boolean;
}

export interface PlanAction {
  kind: string;
  button: "left" | "right" | null;
  requires_review: boolean;
}

export interface UiaObservedState {
  enabled: boolean;
  focused: boolean;
  selected: boolean;
  expanded: boolean | null;
  checked: boolean | null;
  offscreen: boolean;
  read_only: boolean;
}

export interface UiaRect {
  x: number;
  y: number;
  width: number;
  height: number;
}

export interface UiaLocator {
  strategy: string;
  runtime_vocabulary: string;
  role: string;
  control_type: string;
  name: UntrustedText | null;
  name_omitted: string | null;
  automation_id: UntrustedText | null;
  identifier_strength: string;
  observed_state: UiaObservedState;
  relative_rect: UiaRect;
  rect_space: string;
  requires_fresh_tree: boolean;
}

export interface CoordinateFallback {
  strategy: string;
  runtime_vocabulary: string;
  button: "left" | "right";
  x: number;
  y: number;
  target_width: number;
  target_height: number;
  coordinate_space: string;
  hit: "target" | "child";
  requires_window_size_match: boolean;
  requires_fresh_window_capture: boolean;
}

export interface AfterCapture {
  status: string;
  screenshot_id: string | null;
  captured_at_ms: number | null;
}

export interface LinkedUiaObservation {
  event_evidence_id: string;
  event_id: string | null;
  status: string;
  control_present: boolean;
}

export interface MarkerStepData {
  kind: "marker";
  marker_kind: string;
  label: UntrustedText;
}

export interface ScreenshotStepData {
  kind: "screenshot";
  screenshot_id: string;
  included_in_package: boolean;
  package_path: string | null;
  caption: UntrustedText | null;
}

export interface ClickStepData {
  kind: "click";
  button: "left" | "right";
  before_screenshot_id: string | null;
  after_capture: AfterCapture;
  uia_observation: LinkedUiaObservation | null;
}

export interface UiaObservationStepData {
  kind: "uia_observation";
  click_event_id: string;
  status: string;
  control_present: boolean;
}

export type StepData =
  | MarkerStepData
  | ScreenshotStepData
  | ClickStepData
  | UiaObservationStepData;

export interface PlanStep {
  order: number;
  source: StepSource;
  status: StepStatus;
  status_reasons: string[];
  action: PlanAction | null;
  preferred_uia_locator: UiaLocator | null;
  coordinate_fallback: CoordinateFallback | null;
  suggested_wait: WaitSuggestion | null;
  evidence_ids: string[];
  tester_note: UntrustedText | null;
  data: StepData;
}

export interface ReferenceImage {
  evidence_id: string;
  screenshot_id: string;
  package_path: string;
  width: number;
  height: number;
  sha256: string;
  caption: UntrustedText | null;
}

export interface FinalCheck {
  status: "complete" | "missing_expected" | "missing_observed" | "missing_both";
  expected_result: UntrustedText | null;
  observed_result: UntrustedText | null;
  comparison_required: boolean;
  execution_status: string;
  bug_evidence_ids: string[];
}

export interface PlanUncertainty {
  code: string;
  event_index: number | null;
  screenshot_id: string | null;
  status: string | null;
}

export interface PlanOmission {
  code: string;
  count: number;
  description: string;
}

export interface ReproductionPlan {
  schema: "trace-repro-plan";
  schema_version: "1";
  session_id: string;
  contract_version: "0.2" | "0.3";
  source_session_sha256: string;
  manifest_sha256: string;
  steps_json_sha256: string;
  plan_complete: boolean;
  source_steps_total: number;
  source_steps_included: number;
  execution: PlanExecution;
  trust: PlanTrust;
  agent_rules: string[];
  window_target: WindowTarget;
  preconditions: Precondition[];
  wait_policy: WaitPolicy;
  steps: PlanStep[];
  reference_images: ReferenceImage[];
  final_check: FinalCheck;
  uncertainties: PlanUncertainty[];
  omissions: PlanOmission[];
}

export interface ReproductionDocumentInfo {
  markdown_file_name: typeof PLAN_MARKDOWN_FILE;
  json_file_name: typeof PLAN_JSON_FILE;
  markdown_bytes: number;
  json_bytes: number;
  markdown_sha256: string;
  json_sha256: string;
}

export interface ReproductionPlanPayload {
  plan: ReproductionPlan;
  document: ReproductionDocumentInfo;
}

export interface PublishedReproductionPlan {
  directory_name: string;
  markdown_file_name: typeof PLAN_MARKDOWN_FILE;
  json_file_name: typeof PLAN_JSON_FILE;
  markdown_sha256: string;
  json_sha256: string;
  markdown_bytes: number;
  json_bytes: number;
}

type RecordLike = Record<string, unknown>;

function isRecord(value: unknown): value is RecordLike {
  return typeof value === "object" && value !== null && !Array.isArray(value);
}

function fail(field: string, reason: string): never {
  throw new ReproductionContractError(field, reason);
}

function joinPath(base: string, key: string): string {
  return base ? `${base}.${key}` : key;
}

function expectRecord(value: unknown, field: string): RecordLike {
  if (!isRecord(value)) fail(field || "resultado", "debe ser un objeto");
  return value;
}

function assertExactKeys(obj: RecordLike, field: string, keys: readonly string[]): void {
  for (const key of keys) {
    if (!Object.prototype.hasOwnProperty.call(obj, key)) {
      fail(joinPath(field, key), "campo obligatorio ausente");
    }
  }
  const allowed = new Set(keys);
  for (const key of Object.keys(obj)) {
    if (!allowed.has(key)) {
      fail(joinPath(field, key), "campo no permitido por el contrato");
    }
  }
}

function expectString(value: unknown, field: string, maxLength = 4_000): string {
  if (typeof value !== "string") fail(field, "debe ser texto");
  if (value.length > maxLength) fail(field, `no puede superar ${maxLength} caracteres`);
  return value;
}

function expectNonEmptyString(value: unknown, field: string, maxLength = 4_000): string {
  const text = expectString(value, field, maxLength);
  if (text.trim().length === 0) fail(field, "no puede estar vacío");
  return text;
}

function expectBoolean(value: unknown, field: string): boolean {
  if (typeof value !== "boolean") fail(field, "debe ser booleano");
  return value;
}

function expectInteger(value: unknown, field: string, min = 0, max = Number.MAX_SAFE_INTEGER): number {
  if (typeof value !== "number" || !Number.isInteger(value) || value < min || value > max) {
    fail(field, `debe ser un entero entre ${min} y ${max}`);
  }
  return value;
}

function expectLiteral<T extends string | boolean | number>(
  value: unknown,
  field: string,
  expected: T,
): T {
  if (value !== expected) fail(field, `debe ser ${JSON.stringify(expected)}`);
  return value as T;
}

function expectOneOf<T extends string>(
  value: unknown,
  field: string,
  allowed: readonly T[],
): T {
  if (typeof value !== "string" || !(allowed as readonly string[]).includes(value)) {
    fail(field, `debe ser uno de: ${allowed.join(", ")}`);
  }
  return value as T;
}

function expectSha256(value: unknown, field: string): string {
  const text = expectString(value, field, 64);
  if (!/^[0-9a-f]{64}$/.test(text)) {
    fail(field, "debe ser un SHA-256 de 64 dígitos hexadecimales en minúscula");
  }
  return text;
}

function expectIdentifierLike(value: unknown, field: string, maxLength = 128): string {
  const text = expectNonEmptyString(value, field, maxLength);
  if (/[\u0000-\u001f\u007f-\u009f]/.test(text)) fail(field, "no puede contener controles");
  return text;
}

function expectCode(value: unknown, field: string): string {
  const text = expectString(value, field, 128);
  if (!/^[a-z][a-z0-9_]*$/.test(text)) fail(field, "debe ser un código ASCII estable");
  return text;
}

function expectRelativePath(value: unknown, field: string): string {
  const text = expectString(value, field, 240);
  if (
    text.length === 0 ||
    text.startsWith("/") ||
    text.endsWith("/") ||
    text.includes("\\") ||
    text.includes(":") ||
    text.includes("\0") ||
    text.split("/").some((segment) => segment.length === 0 || segment === "." || segment === "..")
  ) {
    fail(field, "debe ser una ruta relativa segura del paquete");
  }
  return text;
}

function expectArray<T>(
  value: unknown,
  field: string,
  maxItems: number,
  parseItem: (item: unknown, itemField: string) => T,
): T[] {
  if (!Array.isArray(value)) fail(field, "debe ser una lista");
  if (value.length > maxItems) fail(field, `no puede superar ${maxItems} elementos`);
  return value.map((item, index) => parseItem(item, `${field}[${index}]`));
}

function expectNullable<T>(
  value: unknown,
  field: string,
  parse: (value: unknown, field: string) => T,
): T | null {
  return value === null ? null : parse(value, field);
}

function expectStringList(
  value: unknown,
  field: string,
  maxItems: number,
  maxItemLength = 128,
): string[] {
  return expectArray(value, field, maxItems, (item, itemField) =>
    expectString(item, itemField, maxItemLength),
  );
}

function expectUntrustedText(value: unknown, field: string, maxChars: number): UntrustedText {
  const obj = expectRecord(value, field);
  assertExactKeys(obj, field, ["trust", "text", "truncated"]);
  expectLiteral(obj.trust, `${field}.trust`, UNTRUSTED_TEXT_TRUST);
  return {
    trust: UNTRUSTED_TEXT_TRUST,
    text: expectString(obj.text, `${field}.text`, maxChars),
    truncated: expectBoolean(obj.truncated, `${field}.truncated`),
  };
}

function expectUntrustedNullable(
  value: unknown,
  field: string,
  maxChars: number,
): UntrustedText | null {
  return expectNullable(value, field, (item, itemField) =>
    expectUntrustedText(item, itemField, maxChars),
  );
}

function expectExecution(value: unknown, field: string): PlanExecution {
  const obj = expectRecord(value, field);
  assertExactKeys(obj, field, [
    "mode",
    "auto_execute",
    "requires_human_authorization",
    "generates_executable_code",
    "external_agent_runtime",
    "runtime_integration",
  ]);
  return {
    mode: expectLiteral(obj.mode, `${field}.mode`, DECLARATIVE_ONLY_MODE),
    auto_execute: expectLiteral(obj.auto_execute, `${field}.auto_execute`, false),
    requires_human_authorization: expectLiteral(
      obj.requires_human_authorization,
      `${field}.requires_human_authorization`,
      true,
    ),
    generates_executable_code: expectLiteral(
      obj.generates_executable_code,
      `${field}.generates_executable_code`,
      false,
    ),
    external_agent_runtime: expectIdentifierLike(
      obj.external_agent_runtime,
      `${field}.external_agent_runtime`,
      128,
    ),
    runtime_integration: expectIdentifierLike(
      obj.runtime_integration,
      `${field}.runtime_integration`,
      128,
    ),
  };
}

function expectTrust(value: unknown, field: string): PlanTrust {
  const obj = expectRecord(value, field);
  assertExactKeys(obj, field, ["policy", "captured_text_trust", "untrusted_fields"]);
  return {
    policy: expectNonEmptyString(obj.policy, `${field}.policy`, 4_000),
    captured_text_trust: expectLiteral(
      obj.captured_text_trust,
      `${field}.captured_text_trust`,
      UNTRUSTED_TEXT_TRUST,
    ),
    untrusted_fields: expectStringList(obj.untrusted_fields, `${field}.untrusted_fields`, 128, 240),
  };
}

function expectPrecondition(value: unknown, field: string): Precondition {
  const obj = expectRecord(value, field);
  assertExactKeys(obj, field, ["code", "description"]);
  return {
    code: expectCode(obj.code, `${field}.code`),
    description: expectNonEmptyString(obj.description, `${field}.description`, 4_000),
  };
}

function expectWindowSize(value: unknown, field: string): WindowSize {
  const obj = expectRecord(value, field);
  assertExactKeys(obj, field, ["width", "height"]);
  return {
    width: expectInteger(obj.width, `${field}.width`, 0, 4_294_967_295),
    height: expectInteger(obj.height, `${field}.height`, 0, 4_294_967_295),
  };
}

function expectObservedWindowSize(value: unknown, field: string): ObservedWindowSize {
  const obj = expectRecord(value, field);
  assertExactKeys(obj, field, ["width", "height", "occurrences", "first_step_id"]);
  return {
    width: expectInteger(obj.width, `${field}.width`, 0, 4_294_967_295),
    height: expectInteger(obj.height, `${field}.height`, 0, 4_294_967_295),
    occurrences: expectInteger(obj.occurrences, `${field}.occurrences`, 1, 1_000_000),
    first_step_id: expectIdentifierLike(obj.first_step_id, `${field}.first_step_id`, 64),
  };
}

function expectWindowTarget(value: unknown, field: string): WindowTarget {
  const obj = expectRecord(value, field);
  assertExactKeys(obj, field, [
    "session_id",
    "title",
    "application",
    "identity_status",
    "selection",
    "coordinate_space",
    "relative_to",
    "size_status",
    "target_size_px",
    "observed_target_sizes",
  ]);
  return {
    session_id: expectIdentifierLike(obj.session_id, `${field}.session_id`, 64),
    title: expectUntrustedNullable(obj.title, `${field}.title`, MAX_UNTRUSTED_TEXT_CHARS),
    application: expectUntrustedNullable(
      obj.application,
      `${field}.application`,
      MAX_UNTRUSTED_TEXT_CHARS,
    ),
    identity_status: expectIdentifierLike(obj.identity_status, `${field}.identity_status`, 128),
    selection: expectIdentifierLike(obj.selection, `${field}.selection`, 128),
    coordinate_space: expectIdentifierLike(obj.coordinate_space, `${field}.coordinate_space`, 128),
    relative_to: expectIdentifierLike(obj.relative_to, `${field}.relative_to`, 128),
    size_status: expectOneOf(obj.size_status, `${field}.size_status`, [
      "consistent",
      "inconsistent",
      "no_click_targets",
    ]),
    target_size_px: expectNullable(obj.target_size_px, `${field}.target_size_px`, expectWindowSize),
    observed_target_sizes: expectArray(
      obj.observed_target_sizes,
      `${field}.observed_target_sizes`,
      MAX_OBSERVED_TARGET_SIZES,
      expectObservedWindowSize,
    ),
  };
}

function expectWaitPolicy(value: unknown, field: string): WaitPolicy {
  const obj = expectRecord(value, field);
  assertExactKeys(obj, field, [
    "per_step_max_ms",
    "total_max_ms",
    "total_suggested_ms",
    "basis",
  ]);
  return {
    per_step_max_ms: expectInteger(obj.per_step_max_ms, `${field}.per_step_max_ms`),
    total_max_ms: expectInteger(obj.total_max_ms, `${field}.total_max_ms`),
    total_suggested_ms: expectInteger(obj.total_suggested_ms, `${field}.total_suggested_ms`),
    basis: expectIdentifierLike(obj.basis, `${field}.basis`, 128),
  };
}

function expectStepSource(value: unknown, field: string): StepSource {
  const obj = expectRecord(value, field);
  assertExactKeys(obj, field, ["step_id", "event_index", "event_id", "at_ms", "kind", "bug_marked"]);
  const stepId = expectString(obj.step_id, `${field}.step_id`, 64);
  if (!/^step-\d{6}$/.test(stepId)) fail(`${field}.step_id`, "debe tener forma step-NNNNNN");
  return {
    step_id: stepId,
    event_index: expectInteger(obj.event_index, `${field}.event_index`),
    event_id: expectNullable(obj.event_id, `${field}.event_id`, (item, itemField) =>
      expectIdentifierLike(item, itemField, 128),
    ),
    at_ms: expectInteger(obj.at_ms, `${field}.at_ms`),
    kind: expectOneOf(obj.kind, `${field}.kind`, [
      "marker",
      "screenshot",
      "click",
      "uia_observation",
    ]),
    bug_marked: expectBoolean(obj.bug_marked, `${field}.bug_marked`),
  };
}

function expectAction(value: unknown, field: string): PlanAction {
  const obj = expectRecord(value, field);
  assertExactKeys(obj, field, ["kind", "button", "requires_review"]);
  return {
    kind: expectIdentifierLike(obj.kind, `${field}.kind`, 64),
    button: expectNullable(obj.button, `${field}.button`, (item, itemField) =>
      expectOneOf(item, itemField, ["left", "right"]),
    ),
    requires_review: expectBoolean(obj.requires_review, `${field}.requires_review`),
  };
}

function expectUiaState(value: unknown, field: string): UiaObservedState {
  const obj = expectRecord(value, field);
  assertExactKeys(obj, field, [
    "enabled",
    "focused",
    "selected",
    "expanded",
    "checked",
    "offscreen",
    "read_only",
  ]);
  return {
    enabled: expectBoolean(obj.enabled, `${field}.enabled`),
    focused: expectBoolean(obj.focused, `${field}.focused`),
    selected: expectBoolean(obj.selected, `${field}.selected`),
    expanded: expectNullable(obj.expanded, `${field}.expanded`, expectBoolean),
    checked: expectNullable(obj.checked, `${field}.checked`, expectBoolean),
    offscreen: expectBoolean(obj.offscreen, `${field}.offscreen`),
    read_only: expectBoolean(obj.read_only, `${field}.read_only`),
  };
}

function expectRect(value: unknown, field: string): UiaRect {
  const obj = expectRecord(value, field);
  assertExactKeys(obj, field, ["x", "y", "width", "height"]);
  return {
    x: expectInteger(obj.x, `${field}.x`),
    y: expectInteger(obj.y, `${field}.y`),
    width: expectInteger(obj.width, `${field}.width`),
    height: expectInteger(obj.height, `${field}.height`),
  };
}

function expectUiaLocator(value: unknown, field: string): UiaLocator {
  const obj = expectRecord(value, field);
  assertExactKeys(obj, field, [
    "strategy",
    "runtime_vocabulary",
    "role",
    "control_type",
    "name",
    "name_omitted",
    "automation_id",
    "identifier_strength",
    "observed_state",
    "relative_rect",
    "rect_space",
    "requires_fresh_tree",
  ]);
  return {
    strategy: expectIdentifierLike(obj.strategy, `${field}.strategy`, 128),
    runtime_vocabulary: expectIdentifierLike(
      obj.runtime_vocabulary,
      `${field}.runtime_vocabulary`,
      128,
    ),
    role: expectIdentifierLike(obj.role, `${field}.role`, 128),
    control_type: expectIdentifierLike(obj.control_type, `${field}.control_type`, 128),
    name: expectUntrustedNullable(obj.name, `${field}.name`, MAX_UNTRUSTED_TEXT_CHARS),
    name_omitted: expectNullable(obj.name_omitted, `${field}.name_omitted`, (item, itemField) =>
      expectIdentifierLike(item, itemField, 128),
    ),
    automation_id: expectUntrustedNullable(
      obj.automation_id,
      `${field}.automation_id`,
      MAX_UNTRUSTED_TEXT_CHARS,
    ),
    identifier_strength: expectIdentifierLike(
      obj.identifier_strength,
      `${field}.identifier_strength`,
      128,
    ),
    observed_state: expectUiaState(obj.observed_state, `${field}.observed_state`),
    relative_rect: expectRect(obj.relative_rect, `${field}.relative_rect`),
    rect_space: expectIdentifierLike(obj.rect_space, `${field}.rect_space`, 128),
    requires_fresh_tree: expectBoolean(obj.requires_fresh_tree, `${field}.requires_fresh_tree`),
  };
}

function expectCoordinateFallback(value: unknown, field: string): CoordinateFallback {
  const obj = expectRecord(value, field);
  assertExactKeys(obj, field, [
    "strategy",
    "runtime_vocabulary",
    "button",
    "x",
    "y",
    "target_width",
    "target_height",
    "coordinate_space",
    "hit",
    "requires_window_size_match",
    "requires_fresh_window_capture",
  ]);
  return {
    strategy: expectIdentifierLike(obj.strategy, `${field}.strategy`, 128),
    runtime_vocabulary: expectIdentifierLike(
      obj.runtime_vocabulary,
      `${field}.runtime_vocabulary`,
      128,
    ),
    button: expectOneOf(obj.button, `${field}.button`, ["left", "right"]),
    x: expectInteger(obj.x, `${field}.x`),
    y: expectInteger(obj.y, `${field}.y`),
    target_width: expectInteger(obj.target_width, `${field}.target_width`, 1, 4_294_967_295),
    target_height: expectInteger(obj.target_height, `${field}.target_height`, 1, 4_294_967_295),
    coordinate_space: expectIdentifierLike(obj.coordinate_space, `${field}.coordinate_space`, 128),
    hit: expectOneOf(obj.hit, `${field}.hit`, ["target", "child"]),
    requires_window_size_match: expectBoolean(
      obj.requires_window_size_match,
      `${field}.requires_window_size_match`,
    ),
    requires_fresh_window_capture: expectBoolean(
      obj.requires_fresh_window_capture,
      `${field}.requires_fresh_window_capture`,
    ),
  };
}

function expectWaitSuggestion(value: unknown, field: string): WaitSuggestion {
  const obj = expectRecord(value, field);
  assertExactKeys(obj, field, ["suggested_ms", "observed_gap_ms", "bounded_by"]);
  return {
    suggested_ms: expectInteger(obj.suggested_ms, `${field}.suggested_ms`),
    observed_gap_ms: expectInteger(obj.observed_gap_ms, `${field}.observed_gap_ms`),
    bounded_by: expectNullable(obj.bounded_by, `${field}.bounded_by`, (item, itemField) =>
      expectIdentifierLike(item, itemField, 128),
    ),
  };
}

function expectAfterCapture(value: unknown, field: string): AfterCapture {
  const obj = expectRecord(value, field);
  assertExactKeys(obj, field, ["status", "screenshot_id", "captured_at_ms"]);
  return {
    status: expectIdentifierLike(obj.status, `${field}.status`, 128),
    screenshot_id: expectNullable(obj.screenshot_id, `${field}.screenshot_id`, (item, itemField) =>
      expectIdentifierLike(item, itemField, 128),
    ),
    captured_at_ms: expectNullable(obj.captured_at_ms, `${field}.captured_at_ms`, (item, itemField) =>
      expectInteger(item, itemField),
    ),
  };
}

function expectLinkedUiaObservation(value: unknown, field: string): LinkedUiaObservation {
  const obj = expectRecord(value, field);
  assertExactKeys(obj, field, ["event_evidence_id", "event_id", "status", "control_present"]);
  return {
    event_evidence_id: expectIdentifierLike(
      obj.event_evidence_id,
      `${field}.event_evidence_id`,
      128,
    ),
    event_id: expectNullable(obj.event_id, `${field}.event_id`, (item, itemField) =>
      expectIdentifierLike(item, itemField, 128),
    ),
    status: expectIdentifierLike(obj.status, `${field}.status`, 128),
    control_present: expectBoolean(obj.control_present, `${field}.control_present`),
  };
}

function expectStepData(value: unknown, field: string): StepData {
  const obj = expectRecord(value, field);
  const kind = obj.kind;
  switch (kind) {
    case "marker": {
      assertExactKeys(obj, field, ["kind", "marker_kind", "label"]);
      return {
        kind: "marker",
        marker_kind: expectIdentifierLike(obj.marker_kind, `${field}.marker_kind`, 128),
        label: expectUntrustedText(obj.label, `${field}.label`, MAX_UNTRUSTED_TEXT_CHARS),
      };
    }
    case "screenshot": {
      assertExactKeys(obj, field, [
        "kind",
        "screenshot_id",
        "included_in_package",
        "package_path",
        "caption",
      ]);
      return {
        kind: "screenshot",
        screenshot_id: expectIdentifierLike(obj.screenshot_id, `${field}.screenshot_id`, 128),
        included_in_package: expectBoolean(
          obj.included_in_package,
          `${field}.included_in_package`,
        ),
        package_path: expectNullable(obj.package_path, `${field}.package_path`, (item, itemField) =>
          expectRelativePath(item, itemField),
        ),
        caption: expectUntrustedNullable(
          obj.caption,
          `${field}.caption`,
          MAX_UNTRUSTED_TEXT_CHARS,
        ),
      };
    }
    case "click": {
      assertExactKeys(obj, field, [
        "kind",
        "button",
        "before_screenshot_id",
        "after_capture",
        "uia_observation",
      ]);
      return {
        kind: "click",
        button: expectOneOf(obj.button, `${field}.button`, ["left", "right"]),
        before_screenshot_id: expectNullable(
          obj.before_screenshot_id,
          `${field}.before_screenshot_id`,
          (item, itemField) => expectIdentifierLike(item, itemField, 128),
        ),
        after_capture: expectAfterCapture(obj.after_capture, `${field}.after_capture`),
        uia_observation: expectNullable(
          obj.uia_observation,
          `${field}.uia_observation`,
          expectLinkedUiaObservation,
        ),
      };
    }
    case "uia_observation": {
      assertExactKeys(obj, field, ["kind", "click_event_id", "status", "control_present"]);
      return {
        kind: "uia_observation",
        click_event_id: expectIdentifierLike(obj.click_event_id, `${field}.click_event_id`, 128),
        status: expectIdentifierLike(obj.status, `${field}.status`, 128),
        control_present: expectBoolean(obj.control_present, `${field}.control_present`),
      };
    }
    default:
      return fail(`${field}.kind`, "tipo de datos de paso no admitido");
  }
}

function expectPlanStep(value: unknown, field: string): PlanStep {
  const obj = expectRecord(value, field);
  assertExactKeys(obj, field, [
    "order",
    "source",
    "status",
    "status_reasons",
    "action",
    "preferred_uia_locator",
    "coordinate_fallback",
    "suggested_wait",
    "evidence_ids",
    "tester_note",
    "data",
  ]);
  return {
    order: expectInteger(obj.order, `${field}.order`, 1, MAX_PLAN_STEPS),
    source: expectStepSource(obj.source, `${field}.source`),
    status: expectOneOf(obj.status, `${field}.status`, [
      "automatable",
      "ambiguous",
      "not_automatable",
    ]),
    status_reasons: expectArray(obj.status_reasons, `${field}.status_reasons`, 32, (item, itemField) =>
      expectCode(item, itemField),
    ),
    action: expectNullable(obj.action, `${field}.action`, expectAction),
    preferred_uia_locator: expectNullable(
      obj.preferred_uia_locator,
      `${field}.preferred_uia_locator`,
      expectUiaLocator,
    ),
    coordinate_fallback: expectNullable(
      obj.coordinate_fallback,
      `${field}.coordinate_fallback`,
      expectCoordinateFallback,
    ),
    suggested_wait: expectNullable(
      obj.suggested_wait,
      `${field}.suggested_wait`,
      expectWaitSuggestion,
    ),
    evidence_ids: expectArray(obj.evidence_ids, `${field}.evidence_ids`, 512, (item, itemField) =>
      expectIdentifierLike(item, itemField, 128),
    ),
    tester_note: expectUntrustedNullable(
      obj.tester_note,
      `${field}.tester_note`,
      MAX_UNTRUSTED_TEXT_CHARS,
    ),
    data: expectStepData(obj.data, `${field}.data`),
  };
}

function expectReferenceImage(value: unknown, field: string): ReferenceImage {
  const obj = expectRecord(value, field);
  assertExactKeys(obj, field, [
    "evidence_id",
    "screenshot_id",
    "package_path",
    "width",
    "height",
    "sha256",
    "caption",
  ]);
  return {
    evidence_id: expectIdentifierLike(obj.evidence_id, `${field}.evidence_id`, 128),
    screenshot_id: expectIdentifierLike(obj.screenshot_id, `${field}.screenshot_id`, 128),
    package_path: expectRelativePath(obj.package_path, `${field}.package_path`),
    width: expectInteger(obj.width, `${field}.width`, 1, 4_294_967_295),
    height: expectInteger(obj.height, `${field}.height`, 1, 4_294_967_295),
    sha256: expectSha256(obj.sha256, `${field}.sha256`),
    caption: expectUntrustedNullable(obj.caption, `${field}.caption`, MAX_UNTRUSTED_TEXT_CHARS),
  };
}

function expectFinalCheck(value: unknown, field: string): FinalCheck {
  const obj = expectRecord(value, field);
  assertExactKeys(obj, field, [
    "status",
    "expected_result",
    "observed_result",
    "comparison_required",
    "execution_status",
    "bug_evidence_ids",
  ]);
  return {
    status: expectOneOf(obj.status, `${field}.status`, [
      "complete",
      "missing_expected",
      "missing_observed",
      "missing_both",
    ]),
    expected_result: expectUntrustedNullable(
      obj.expected_result,
      `${field}.expected_result`,
      MAX_TESTER_TEXT_CHARS,
    ),
    observed_result: expectUntrustedNullable(
      obj.observed_result,
      `${field}.observed_result`,
      MAX_TESTER_TEXT_CHARS,
    ),
    comparison_required: expectBoolean(obj.comparison_required, `${field}.comparison_required`),
    execution_status: expectIdentifierLike(obj.execution_status, `${field}.execution_status`, 128),
    bug_evidence_ids: expectArray(
      obj.bug_evidence_ids,
      `${field}.bug_evidence_ids`,
      512,
      (item, itemField) => expectIdentifierLike(item, itemField, 128),
    ),
  };
}

function expectUncertainty(value: unknown, field: string): PlanUncertainty {
  const obj = expectRecord(value, field);
  assertExactKeys(obj, field, ["code", "event_index", "screenshot_id", "status"]);
  return {
    code: expectCode(obj.code, `${field}.code`),
    event_index: expectNullable(obj.event_index, `${field}.event_index`, (item, itemField) =>
      expectInteger(item, itemField),
    ),
    screenshot_id: expectNullable(obj.screenshot_id, `${field}.screenshot_id`, (item, itemField) =>
      expectIdentifierLike(item, itemField, 128),
    ),
    status: expectNullable(obj.status, `${field}.status`, (item, itemField) =>
      expectIdentifierLike(item, itemField, 128),
    ),
  };
}

function expectOmission(value: unknown, field: string): PlanOmission {
  const obj = expectRecord(value, field);
  assertExactKeys(obj, field, ["code", "count", "description"]);
  return {
    code: expectCode(obj.code, `${field}.code`),
    count: expectInteger(obj.count, `${field}.count`, 0, 1_000_000),
    description: expectNonEmptyString(obj.description, `${field}.description`, 4_000),
  };
}

function expectPlan(value: unknown, field: string): ReproductionPlan {
  const obj = expectRecord(value, field);
  assertExactKeys(obj, field, [
    "schema",
    "schema_version",
    "session_id",
    "contract_version",
    "source_session_sha256",
    "manifest_sha256",
    "steps_json_sha256",
    "plan_complete",
    "source_steps_total",
    "source_steps_included",
    "execution",
    "trust",
    "agent_rules",
    "window_target",
    "preconditions",
    "wait_policy",
    "steps",
    "reference_images",
    "final_check",
    "uncertainties",
    "omissions",
  ]);
  const sessionId = expectIdentifierLike(obj.session_id, `${field}.session_id`, 64);
  const planComplete = expectBoolean(obj.plan_complete, `${field}.plan_complete`);
  const sourceStepsTotal = expectInteger(obj.source_steps_total, `${field}.source_steps_total`, 1);
  const sourceStepsIncluded = expectInteger(
    obj.source_steps_included,
    `${field}.source_steps_included`,
    1,
    MAX_PLAN_STEPS,
  );
  const steps = expectArray(obj.steps, `${field}.steps`, MAX_PLAN_STEPS, expectPlanStep);
  if (steps.length !== sourceStepsIncluded) {
    fail(`${field}.steps`, "debe coincidir con source_steps_included");
  }
  if (sourceStepsIncluded > sourceStepsTotal) {
    fail(`${field}.source_steps_included`, "no puede superar source_steps_total");
  }
  if (planComplete !== (sourceStepsIncluded === sourceStepsTotal)) {
    fail(`${field}.plan_complete`, "no coincide con los totales de pasos");
  }
  const windowTarget = expectWindowTarget(obj.window_target, `${field}.window_target`);
  if (windowTarget.session_id !== sessionId) {
    fail(`${field}.window_target.session_id`, "debe coincidir con la sesión del plan");
  }
  return {
    schema: expectLiteral(obj.schema, `${field}.schema`, PLAN_SCHEMA),
    schema_version: expectLiteral(obj.schema_version, `${field}.schema_version`, PLAN_SCHEMA_VERSION),
    session_id: sessionId,
    contract_version: expectOneOf(obj.contract_version, `${field}.contract_version`, ["0.2", "0.3"]),
    source_session_sha256: expectSha256(obj.source_session_sha256, `${field}.source_session_sha256`),
    manifest_sha256: expectSha256(obj.manifest_sha256, `${field}.manifest_sha256`),
    steps_json_sha256: expectSha256(obj.steps_json_sha256, `${field}.steps_json_sha256`),
    plan_complete: planComplete,
    source_steps_total: sourceStepsTotal,
    source_steps_included: sourceStepsIncluded,
    execution: expectExecution(obj.execution, `${field}.execution`),
    trust: expectTrust(obj.trust, `${field}.trust`),
    agent_rules: expectArray(obj.agent_rules, `${field}.agent_rules`, 64, (item, itemField) =>
      expectNonEmptyString(item, itemField, 4_000),
    ),
    window_target: windowTarget,
    preconditions: expectArray(
      obj.preconditions,
      `${field}.preconditions`,
      32,
      expectPrecondition,
    ),
    wait_policy: expectWaitPolicy(obj.wait_policy, `${field}.wait_policy`),
    steps,
    reference_images: expectArray(
      obj.reference_images,
      `${field}.reference_images`,
      MAX_REFERENCE_IMAGES,
      expectReferenceImage,
    ),
    final_check: expectFinalCheck(obj.final_check, `${field}.final_check`),
    uncertainties: expectArray(
      obj.uncertainties,
      `${field}.uncertainties`,
      MAX_PLAN_UNCERTAINTIES,
      expectUncertainty,
    ),
    omissions: expectArray(obj.omissions, `${field}.omissions`, MAX_PLAN_OMISSIONS, expectOmission),
  };
}

function expectDocumentInfo(value: unknown, field: string): ReproductionDocumentInfo {
  const obj = expectRecord(value, field);
  assertExactKeys(obj, field, [
    "markdown_file_name",
    "json_file_name",
    "markdown_bytes",
    "json_bytes",
    "markdown_sha256",
    "json_sha256",
  ]);
  return {
    markdown_file_name: expectLiteral(
      obj.markdown_file_name,
      `${field}.markdown_file_name`,
      PLAN_MARKDOWN_FILE,
    ),
    json_file_name: expectLiteral(obj.json_file_name, `${field}.json_file_name`, PLAN_JSON_FILE),
    markdown_bytes: expectInteger(
      obj.markdown_bytes,
      `${field}.markdown_bytes`,
      0,
      MAX_PLAN_MARKDOWN_BYTES,
    ),
    json_bytes: expectInteger(obj.json_bytes, `${field}.json_bytes`, 0, MAX_PLAN_JSON_BYTES),
    markdown_sha256: expectSha256(obj.markdown_sha256, `${field}.markdown_sha256`),
    json_sha256: expectSha256(obj.json_sha256, `${field}.json_sha256`),
  };
}

/** Valida la respuesta de consulta y la vincula a la sesión esperada. */
export function validateReproductionPlanPayload(
  value: unknown,
  expectedSessionId: string,
): ReproductionPlanPayload {
  const root = expectRecord(value, "resultado");
  assertExactKeys(root, "resultado", ["plan", "document"]);
  const plan = expectPlan(root.plan, "plan");
  if (plan.session_id !== expectedSessionId) {
    fail("plan.session_id", "no coincide con la sesión abierta");
  }
  const document = expectDocumentInfo(root.document, "document");
  return { plan, document };
}

/** Valida el resultado de guardar el plan y lo vincula a la sesión esperada. */
export function validatePublishedReproductionPlan(
  value: unknown,
  expectedSessionId: string,
): PublishedReproductionPlan {
  const root = expectRecord(value, "resultado");
  assertExactKeys(root, "resultado", [
    "directory_name",
    "markdown_file_name",
    "json_file_name",
    "markdown_sha256",
    "json_sha256",
    "markdown_bytes",
    "json_bytes",
  ]);
  const directoryName = expectString(root.directory_name, "directory_name", 128);
  const expectedDirectory = `${REPRODUCTION_DIRECTORY_PREFIX}${expectedSessionId}`;
  if (directoryName !== expectedDirectory) {
    fail("directory_name", "debe ser la carpeta nueva derivada de la sesión");
  }
  return {
    directory_name: directoryName,
    markdown_file_name: expectLiteral(
      root.markdown_file_name,
      "markdown_file_name",
      PLAN_MARKDOWN_FILE,
    ),
    json_file_name: expectLiteral(root.json_file_name, "json_file_name", PLAN_JSON_FILE),
    markdown_sha256: expectSha256(root.markdown_sha256, "markdown_sha256"),
    json_sha256: expectSha256(root.json_sha256, "json_sha256"),
    markdown_bytes: expectInteger(
      root.markdown_bytes,
      "markdown_bytes",
      0,
      MAX_PLAN_MARKDOWN_BYTES,
    ),
    json_bytes: expectInteger(root.json_bytes, "json_bytes", 0, MAX_PLAN_JSON_BYTES),
  };
}

/** Copia la selección vigente a listas nuevas y acotadas. */
export function copyReproductionSelection(selection: ReproductionSelection): ReproductionSelection {
  if (
    !Array.isArray(selection.selectedScreenshots) ||
    !Array.isArray(selection.selectedLogEntries) ||
    selection.selectedScreenshots.length > MAX_SELECTION_IDS ||
    selection.selectedLogEntries.length > MAX_SELECTION_IDS
  ) {
    fail("selection", "selección no válida");
  }
  const copyList = (items: readonly string[], field: string): string[] =>
    items.map((item, index) => expectIdentifierLike(item, `${field}[${index}]`, 128));
  return {
    selectedScreenshots: copyList(selection.selectedScreenshots, "selectedScreenshots"),
    selectedLogEntries: copyList(selection.selectedLogEntries, "selectedLogEntries"),
  };
}

/** Firma estable de la selección para invalidar estado al cambiarla. */
export function reproductionSelectionKey(selection: ReproductionSelection): string {
  const privacyRegions = selection.privacyRegions ?? [];
  const privacyStateKey = selection.privacyStateKey ?? "";
  if (privacyRegions.length === 0 && privacyStateKey.length === 0) {
    return JSON.stringify([selection.selectedScreenshots, selection.selectedLogEntries]);
  }
  return JSON.stringify([
    selection.selectedScreenshots,
    selection.selectedLogEntries,
    privacyRegions,
    privacyStateKey,
  ]);
}

/** Extrae un código estático de error si el valor lo declara. */
export function extractReproductionErrorCode(error: unknown): ReproductionErrorCode | null {
  if (error instanceof ReproductionHostError) return error.code;
  const candidate =
    typeof error === "string"
      ? error
      : isRecord(error) && typeof error.code === "string"
        ? error.code
        : null;
  const normalized = candidate?.trim() ?? "";
  return isKnownReproductionErrorCode(normalized) ? normalized : null;
}
