/**
 * Contrato TypeScript de la vista previa de logs de aplicación (`trace-logs` v0.1).
 *
 * Refleja la forma serializada real de `crates/trace-logs/src/model.rs`, incluida
 * la extensión aditiva y opcional de proximidad temporal publicada en
 * `docs/CONTRACT-v0.1.md` §8.1. La validación es estructural y defensiva: no
 * vuelve a anonimizar ni a leer archivos; el anfitrión debe aportar una
 * `LogPreview` generada por el backend a partir de `trace_logs::preview_logs`.
 */

export const LOGS_CONTRACT_VERSION = "0.1" as const;
export type LogsContractVersion = typeof LOGS_CONTRACT_VERSION;

export const LOG_LEVELS = ["debug", "info", "warning", "error"] as const;
export type LogLevel = (typeof LOG_LEVELS)[number];

export const SOURCE_FORMATS = ["text", "jsonl"] as const;
export type SourceFormat = (typeof SOURCE_FORMATS)[number];

export const EVIDENCE_EVENT_KINDS = [
  "marker",
  "action",
  "screenshot",
  "uia",
  "log",
  "other",
] as const;
export type EvidenceEventKind = (typeof EVIDENCE_EVENT_KINDS)[number];

export const EVIDENCE_MATCH_KINDS = ["exact", "proximity"] as const;
export type EvidenceMatchKind = (typeof EVIDENCE_MATCH_KINDS)[number];

export const OMISSION_REASONS = [
  "invalid_path",
  "non_local_path",
  "unsupported_extension",
  "duplicate_source",
  "source_limit_reached",
  "total_byte_budget_exhausted",
  "not_regular_file",
  "symbolic_link",
  "unreadable",
  "before_session",
  "after_session",
  "below_minimum_level",
  "line_too_long",
  "invalid_utf8",
  "unrecognized_format",
  "invalid_json",
  "missing_timestamp",
  "missing_timezone",
  "invalid_timestamp",
  "missing_level",
  "unsupported_level",
  "missing_message",
  "invalid_message",
  "empty_message",
  "entry_limit_reached",
] as const;
export type OmissionReason = (typeof OMISSION_REASONS)[number];

export const DEFAULT_MAX_BYTES_PER_FILE = 2 * 1024 * 1024;
export const HARD_MAX_BYTES_PER_FILE = 16 * 1024 * 1024;
export const DEFAULT_MAX_TOTAL_BYTES = 8 * 1024 * 1024;
export const HARD_MAX_TOTAL_BYTES = 64 * 1024 * 1024;
export const DEFAULT_MAX_LINE_BYTES = 16 * 1024;
export const HARD_MAX_LINE_BYTES = 256 * 1024;
export const DEFAULT_MAX_ENTRIES = 2_000;
export const HARD_MAX_ENTRIES = 10_000;
export const DEFAULT_MAX_SOURCES = 16;
export const HARD_MAX_SOURCES = 64;
export const DEFAULT_MAX_MESSAGE_CHARS = 2_000;
export const HARD_MAX_MESSAGE_CHARS = 2_000;
export const HARD_MAX_EVIDENCE_EVENTS = 10_000;
export const MAX_EVIDENCE_LABEL_CHARS = 200;
export const MAX_OMISSION_DETAILS = 512;
export const MAX_SESSION_ID_CHARS = 64;
export const MIN_PROXIMITY_WINDOW_MS = 1;
export const DEFAULT_PROXIMITY_WINDOW_MS = 250;
export const HARD_MAX_PROXIMITY_WINDOW_MS = 2_000;
export const MAX_PROXIMITY_CANDIDATES_PER_ENTRY = 8;

export interface LogFilters {
  minimum_level: LogLevel;
}

export interface LogLimits {
  max_bytes_per_file: number;
  max_total_bytes: number;
  max_line_bytes: number;
  max_entries: number;
  max_sources: number;
  max_message_chars: number;
}

export interface PreviewSession {
  started_at_utc: string;
  ended_at_utc: string;
  duration_ms: number;
}

export interface AppliedLogPolicy {
  filters: LogFilters;
  limits: LogLimits;
  /** Presente solo cuando la proximidad está activa. */
  proximity_window_ms?: number;
}

export interface CorrelatedEvidenceEvent {
  at_ms: number;
  kind: EvidenceEventKind;
  label?: string;
  /** Presente solo si es `true`. */
  label_truncated?: boolean;
  /** `at_ms` de la entrada menos `at_ms` del evento; solo con proximidad activa. */
  delta_ms?: number;
  /** Presente solo con proximidad activa. */
  match_kind?: EvidenceMatchKind;
  /** Presente solo si es `true` (empate en la distancia mínima). */
  tie?: boolean;
}

export interface LogPreviewEntry {
  entry_id: string;
  at_ms: number;
  timestamp_utc: string;
  timestamp_offset_minutes: number;
  level: LogLevel;
  original_level: string;
  source_id: string;
  message: string;
  anonymized: boolean;
  message_truncated: boolean;
  correlated_evidence: CorrelatedEvidenceEvent[];
  /** Presente solo si es `true`. */
  correlated_evidence_truncated?: boolean;
}

export type SourceStatus =
  | { state: "processed"; truncated: boolean; unexamined_bytes?: number }
  | { state: "skipped"; reason: OmissionReason };

export interface SourceSummary {
  source_id: string;
  format?: SourceFormat;
  status: SourceStatus;
  bytes_read: number;
  bytes_processed: number;
  entries_included: number;
  lines_omitted: number;
}

export interface OmissionCount {
  reason: OmissionReason;
  count: number;
}

export interface OmissionDetail {
  source_id: string;
  line?: number;
  reason: OmissionReason;
}

export interface OmissionReport {
  total: number;
  by_reason: OmissionCount[];
  details: OmissionDetail[];
  details_truncated: boolean;
}

export type UncertaintyKind =
  | {
      kind: "source_truncated";
      unexamined_bytes: number;
      partial_trailing_line_discarded: boolean;
    }
  | { kind: "total_byte_budget_exhausted" }
  | { kind: "max_entries_reached"; max_entries: number }
  | { kind: "omission_details_truncated"; max_details: number }
  | { kind: "submillisecond_timestamp" }
  | { kind: "level_collapsed"; original_level: string; normalized_level: LogLevel }
  | { kind: "unusual_timezone_offset"; offset_minutes: number }
  | { kind: "message_truncated"; max_chars: number };

export type Uncertainty = UncertaintyKind & {
  source_id?: string;
  line?: number;
  entry_id?: string;
};

export interface PreviewSummary {
  selected_sources: number;
  processed_sources: number;
  skipped_sources: number;
  truncated_sources: number;
  bytes_read: number;
  entries_included: number;
  lines_omitted: number;
  source_omissions: number;
  omitted_total: number;
  anonymized_entries: number;
  correlated_entries: number;
  uncertainty_count: number;
}

export interface LogPreview {
  contract_version: LogsContractVersion;
  session_id: string;
  session: PreviewSession;
  policy: AppliedLogPolicy;
  entries: LogPreviewEntry[];
  sources: SourceSummary[];
  omissions: OmissionReport;
  uncertainties: Uncertainty[];
  summary: PreviewSummary;
}

/** Error estructural con ruta y motivo estáticos (sin valores crudos). */
export class LogPreviewContractError extends Error {
  readonly path: string;
  readonly reason: string;

  constructor(path: string, reason: string) {
    super(path ? `${path}: ${reason}` : reason);
    this.name = "LogPreviewContractError";
    this.path = path;
    this.reason = reason;
  }
}

type RecordLike = Record<string, unknown>;

function fail(path: string, reason: string): never {
  throw new LogPreviewContractError(path, reason);
}

function isRecord(value: unknown): value is RecordLike {
  return typeof value === "object" && value !== null && !Array.isArray(value);
}

function joinPath(base: string, key: string): string {
  return base ? `${base}.${key}` : key;
}

function hasDefined(obj: RecordLike, key: string): boolean {
  return Object.prototype.hasOwnProperty.call(obj, key) && obj[key] !== undefined;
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

function expectRecord(value: unknown, path: string): RecordLike {
  if (!isRecord(value)) fail(path || "vista previa", "debe ser un objeto");
  return value;
}

function expectString(value: unknown, path: string): string {
  if (typeof value !== "string") fail(path, "debe ser texto");
  return value;
}

function expectNonEmptyString(value: unknown, path: string): string {
  const text = expectString(value, path);
  if (text.length === 0) fail(path, "no puede estar vacío");
  return text;
}

function expectBoolean(value: unknown, path: string): boolean {
  if (typeof value !== "boolean") fail(path, "debe ser booleano");
  return value;
}

function expectLiteral<T extends string>(value: unknown, expected: T, path: string): T {
  if (value !== expected) fail(path, `debe ser ${JSON.stringify(expected)}`);
  return expected;
}

function expectEnum<T extends string>(
  value: unknown,
  allowed: readonly T[],
  path: string,
): T {
  if (typeof value !== "string" || !(allowed as readonly string[]).includes(value)) {
    fail(path, "valor no permitido por el contrato");
  }
  return value as T;
}

function expectNonNegativeSafeInteger(value: unknown, path: string): number {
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

function expectSafeIntegerRange(value: unknown, path: string, min: number, max: number): number {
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

function expectCount(value: unknown, path: string): number {
  return expectNonNegativeSafeInteger(value, path);
}

function codePointLength(value: string): number {
  return Array.from(value).length;
}

const SESSION_ID_RE = /^[A-Za-z0-9][A-Za-z0-9._-]{0,63}$/;

function expectSessionId(value: unknown, path: string): string {
  const text = expectString(value, path);
  if (!SESSION_ID_RE.test(text) || text.length > MAX_SESSION_ID_CHARS) {
    fail(path, "no es un identificador de sesión válido para trace-logs");
  }
  return text;
}

const UTC_TIMESTAMP_RE = /^(\d{4})-(\d{2})-(\d{2})T(\d{2}):(\d{2}):(\d{2})(?:\.(\d{1,9}))?Z$/;

function expectUtcTimestamp(value: unknown, path: string): string {
  const text = expectString(value, path);
  const match = UTC_TIMESTAMP_RE.exec(text);
  if (!match) fail(path, "debe ser un instante UTC RFC 3339 canónico");
  const year = Number(match[1]);
  const month = Number(match[2]);
  const day = Number(match[3]);
  const hour = Number(match[4]);
  const minute = Number(match[5]);
  const second = Number(match[6]);
  const leap = year % 4 === 0 && (year % 100 !== 0 || year % 400 === 0);
  let maxDay: number;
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

function parseLogLimits(value: unknown, path: string): LogLimits {
  const obj = expectRecord(value, path);
  const fields = [
    ["max_bytes_per_file", HARD_MAX_BYTES_PER_FILE],
    ["max_total_bytes", HARD_MAX_TOTAL_BYTES],
    ["max_line_bytes", HARD_MAX_LINE_BYTES],
    ["max_entries", HARD_MAX_ENTRIES],
    ["max_sources", HARD_MAX_SOURCES],
    ["max_message_chars", HARD_MAX_MESSAGE_CHARS],
  ] as const;
  assertAllowedKeys(
    obj,
    path,
    fields.map(([field]) => field),
  );
  for (const [field, hardMax] of fields) {
    expectSafeIntegerRange(obj[field], joinPath(path, field), 1, hardMax);
  }
  return {
    max_bytes_per_file: obj.max_bytes_per_file as number,
    max_total_bytes: obj.max_total_bytes as number,
    max_line_bytes: obj.max_line_bytes as number,
    max_entries: obj.max_entries as number,
    max_sources: obj.max_sources as number,
    max_message_chars: obj.max_message_chars as number,
  };
}

function parseLogFilters(value: unknown, path: string): LogFilters {
  const obj = expectRecord(value, path);
  assertAllowedKeys(obj, path, ["minimum_level"]);
  return {
    minimum_level: expectEnum(obj.minimum_level, LOG_LEVELS, joinPath(path, "minimum_level")),
  };
}

function parseAppliedPolicy(value: unknown, path: string): AppliedLogPolicy {
  const obj = expectRecord(value, path);
  assertAllowedKeys(obj, path, ["filters", "limits"], ["proximity_window_ms"]);
  const policy: AppliedLogPolicy = {
    filters: parseLogFilters(obj.filters, joinPath(path, "filters")),
    limits: parseLogLimits(obj.limits, joinPath(path, "limits")),
  };
  if (hasDefined(obj, "proximity_window_ms")) {
    policy.proximity_window_ms = expectSafeIntegerRange(
      obj.proximity_window_ms,
      joinPath(path, "proximity_window_ms"),
      MIN_PROXIMITY_WINDOW_MS,
      HARD_MAX_PROXIMITY_WINDOW_MS,
    );
  }
  return policy;
}

function parsePreviewSession(value: unknown, path: string): PreviewSession {
  const obj = expectRecord(value, path);
  assertAllowedKeys(obj, path, ["started_at_utc", "ended_at_utc", "duration_ms"]);
  return {
    started_at_utc: expectUtcTimestamp(obj.started_at_utc, joinPath(path, "started_at_utc")),
    ended_at_utc: expectUtcTimestamp(obj.ended_at_utc, joinPath(path, "ended_at_utc")),
    duration_ms: expectNonNegativeSafeInteger(obj.duration_ms, joinPath(path, "duration_ms")),
  };
}

function parseCorrelatedEvidenceEvent(value: unknown, path: string): CorrelatedEvidenceEvent {
  const obj = expectRecord(value, path);
  assertAllowedKeys(
    obj,
    path,
    ["at_ms", "kind"],
    ["label", "label_truncated", "delta_ms", "match_kind", "tie"],
  );
  const event: CorrelatedEvidenceEvent = {
    at_ms: expectNonNegativeSafeInteger(obj.at_ms, joinPath(path, "at_ms")),
    kind: expectEnum(obj.kind, EVIDENCE_EVENT_KINDS, joinPath(path, "kind")),
  };
  if (hasDefined(obj, "label")) {
    event.label = expectString(obj.label, joinPath(path, "label"));
  }
  if (hasDefined(obj, "label_truncated")) {
    event.label_truncated = expectBoolean(obj.label_truncated, joinPath(path, "label_truncated"));
  }
  if (hasDefined(obj, "delta_ms")) {
    event.delta_ms = expectSafeIntegerRange(
      obj.delta_ms,
      joinPath(path, "delta_ms"),
      Number.MIN_SAFE_INTEGER,
      Number.MAX_SAFE_INTEGER,
    );
  }
  if (hasDefined(obj, "match_kind")) {
    event.match_kind = expectEnum(obj.match_kind, EVIDENCE_MATCH_KINDS, joinPath(path, "match_kind"));
  }
  if (hasDefined(obj, "tie")) {
    event.tie = expectBoolean(obj.tie, joinPath(path, "tie"));
  }
  return event;
}

function parseLogPreviewEntry(value: unknown, path: string): LogPreviewEntry {
  const obj = expectRecord(value, path);
  assertAllowedKeys(
    obj,
    path,
    [
      "entry_id",
      "at_ms",
      "timestamp_utc",
      "timestamp_offset_minutes",
      "level",
      "original_level",
      "source_id",
      "message",
      "anonymized",
      "message_truncated",
      "correlated_evidence",
    ],
    ["correlated_evidence_truncated"],
  );
  if (!Array.isArray(obj.correlated_evidence)) {
    fail(joinPath(path, "correlated_evidence"), "debe ser una lista");
  }
  const evidence = obj.correlated_evidence.map((item, index) =>
    parseCorrelatedEvidenceEvent(item, `${joinPath(path, "correlated_evidence")}[${index}]`),
  );
  const entry: LogPreviewEntry = {
    entry_id: expectNonEmptyString(obj.entry_id, joinPath(path, "entry_id")),
    at_ms: expectNonNegativeSafeInteger(obj.at_ms, joinPath(path, "at_ms")),
    timestamp_utc: expectUtcTimestamp(obj.timestamp_utc, joinPath(path, "timestamp_utc")),
    timestamp_offset_minutes: expectSafeIntegerRange(
      obj.timestamp_offset_minutes,
      joinPath(path, "timestamp_offset_minutes"),
      -32_768,
      32_767,
    ),
    level: expectEnum(obj.level, LOG_LEVELS, joinPath(path, "level")),
    original_level: expectNonEmptyString(obj.original_level, joinPath(path, "original_level")),
    source_id: expectNonEmptyString(obj.source_id, joinPath(path, "source_id")),
    message: expectString(obj.message, joinPath(path, "message")),
    anonymized: expectBoolean(obj.anonymized, joinPath(path, "anonymized")),
    message_truncated: expectBoolean(
      obj.message_truncated,
      joinPath(path, "message_truncated"),
    ),
    correlated_evidence: evidence,
  };
  if (hasDefined(obj, "correlated_evidence_truncated")) {
    entry.correlated_evidence_truncated = expectBoolean(
      obj.correlated_evidence_truncated,
      joinPath(path, "correlated_evidence_truncated"),
    );
  }
  return entry;
}

function parseSourceStatus(value: unknown, path: string): SourceStatus {
  const obj = expectRecord(value, path);
  const state = expectString(obj.state, joinPath(path, "state"));
  if (state === "processed") {
    assertAllowedKeys(obj, path, ["state", "truncated"], ["unexamined_bytes"]);
    const status: SourceStatus = {
      state: "processed",
      truncated: expectBoolean(obj.truncated, joinPath(path, "truncated")),
    };
    if (hasDefined(obj, "unexamined_bytes")) {
      status.unexamined_bytes = expectNonNegativeSafeInteger(
        obj.unexamined_bytes,
        joinPath(path, "unexamined_bytes"),
      );
    }
    return status;
  }
  if (state === "skipped") {
    assertAllowedKeys(obj, path, ["state", "reason"]);
    return {
      state: "skipped",
      reason: expectEnum(obj.reason, OMISSION_REASONS, joinPath(path, "reason")),
    };
  }
  return fail(joinPath(path, "state"), "estado de fuente no permitido por el contrato");
}

function parseSourceSummary(value: unknown, path: string): SourceSummary {
  const obj = expectRecord(value, path);
  assertAllowedKeys(
    obj,
    path,
    [
      "source_id",
      "status",
      "bytes_read",
      "bytes_processed",
      "entries_included",
      "lines_omitted",
    ],
    ["format"],
  );
  const source: SourceSummary = {
    source_id: expectNonEmptyString(obj.source_id, joinPath(path, "source_id")),
    status: parseSourceStatus(obj.status, joinPath(path, "status")),
    bytes_read: expectCount(obj.bytes_read, joinPath(path, "bytes_read")),
    bytes_processed: expectCount(obj.bytes_processed, joinPath(path, "bytes_processed")),
    entries_included: expectCount(obj.entries_included, joinPath(path, "entries_included")),
    lines_omitted: expectCount(obj.lines_omitted, joinPath(path, "lines_omitted")),
  };
  if (hasDefined(obj, "format")) {
    source.format = expectEnum(obj.format, SOURCE_FORMATS, joinPath(path, "format"));
  }
  return source;
}

function parseOmissionReport(value: unknown, path: string): OmissionReport {
  const obj = expectRecord(value, path);
  assertAllowedKeys(obj, path, ["total", "by_reason", "details", "details_truncated"]);
  if (!Array.isArray(obj.by_reason)) fail(joinPath(path, "by_reason"), "debe ser una lista");
  if (!Array.isArray(obj.details)) fail(joinPath(path, "details"), "debe ser una lista");
  const byReason = obj.by_reason.map((item, index) => {
    const itemPath = `${joinPath(path, "by_reason")}[${index}]`;
    const countObj = expectRecord(item, itemPath);
    assertAllowedKeys(countObj, itemPath, ["reason", "count"]);
    return {
      reason: expectEnum(countObj.reason, OMISSION_REASONS, joinPath(itemPath, "reason")),
      count: expectCount(countObj.count, joinPath(itemPath, "count")),
    };
  });
  if (obj.details.length > MAX_OMISSION_DETAILS) {
    fail(joinPath(path, "details"), `no puede superar ${MAX_OMISSION_DETAILS} detalles`);
  }
  const details = obj.details.map((item, index) => {
    const itemPath = `${joinPath(path, "details")}[${index}]`;
    const detailObj = expectRecord(item, itemPath);
    assertAllowedKeys(detailObj, itemPath, ["source_id", "reason"], ["line"]);
    const detail: OmissionDetail = {
      source_id: expectNonEmptyString(detailObj.source_id, joinPath(itemPath, "source_id")),
      reason: expectEnum(detailObj.reason, OMISSION_REASONS, joinPath(itemPath, "reason")),
    };
    if (hasDefined(detailObj, "line")) {
      detail.line = expectNonNegativeSafeInteger(detailObj.line, joinPath(itemPath, "line"));
    }
    return detail;
  });
  return {
    total: expectCount(obj.total, joinPath(path, "total")),
    by_reason: byReason,
    details,
    details_truncated: expectBoolean(obj.details_truncated, joinPath(path, "details_truncated")),
  };
}

function parseUncertainty(value: unknown, path: string): Uncertainty {
  const obj = expectRecord(value, path);
  const kind = expectString(obj.kind, joinPath(path, "kind"));
  const refs = ["source_id", "line", "entry_id"] as const;
  const parseRefs = (): Pick<Uncertainty, "source_id" | "line" | "entry_id"> => {
    const result: Pick<Uncertainty, "source_id" | "line" | "entry_id"> = {};
    if (hasDefined(obj, "source_id")) {
      result.source_id = expectNonEmptyString(obj.source_id, joinPath(path, "source_id"));
    }
    if (hasDefined(obj, "line")) {
      result.line = expectNonNegativeSafeInteger(obj.line, joinPath(path, "line"));
    }
    if (hasDefined(obj, "entry_id")) {
      result.entry_id = expectNonEmptyString(obj.entry_id, joinPath(path, "entry_id"));
    }
    return result;
  };
  switch (kind) {
    case "source_truncated": {
      assertAllowedKeys(
        obj,
        path,
        ["kind", "unexamined_bytes", "partial_trailing_line_discarded"],
        refs,
      );
      return {
        kind,
        unexamined_bytes: expectNonNegativeSafeInteger(
          obj.unexamined_bytes,
          joinPath(path, "unexamined_bytes"),
        ),
        partial_trailing_line_discarded: expectBoolean(
          obj.partial_trailing_line_discarded,
          joinPath(path, "partial_trailing_line_discarded"),
        ),
        ...parseRefs(),
      };
    }
    case "total_byte_budget_exhausted":
    case "submillisecond_timestamp": {
      assertAllowedKeys(obj, path, ["kind"], refs);
      return { kind, ...parseRefs() };
    }
    case "max_entries_reached": {
      assertAllowedKeys(obj, path, ["kind", "max_entries"], refs);
      return {
        kind,
        max_entries: expectSafeIntegerRange(
          obj.max_entries,
          joinPath(path, "max_entries"),
          1,
          HARD_MAX_ENTRIES,
        ),
        ...parseRefs(),
      };
    }
    case "omission_details_truncated": {
      assertAllowedKeys(obj, path, ["kind", "max_details"], refs);
      return {
        kind,
        max_details: expectNonNegativeSafeInteger(obj.max_details, joinPath(path, "max_details")),
        ...parseRefs(),
      };
    }
    case "level_collapsed": {
      assertAllowedKeys(obj, path, ["kind", "original_level", "normalized_level"], refs);
      return {
        kind,
        original_level: expectNonEmptyString(
          obj.original_level,
          joinPath(path, "original_level"),
        ),
        normalized_level: expectEnum(
          obj.normalized_level,
          LOG_LEVELS,
          joinPath(path, "normalized_level"),
        ),
        ...parseRefs(),
      };
    }
    case "unusual_timezone_offset": {
      assertAllowedKeys(obj, path, ["kind", "offset_minutes"], refs);
      return {
        kind,
        offset_minutes: expectSafeIntegerRange(
          obj.offset_minutes,
          joinPath(path, "offset_minutes"),
          -32_768,
          32_767,
        ),
        ...parseRefs(),
      };
    }
    case "message_truncated": {
      assertAllowedKeys(obj, path, ["kind", "max_chars"], refs);
      return {
        kind,
        max_chars: expectNonNegativeSafeInteger(obj.max_chars, joinPath(path, "max_chars")),
        ...parseRefs(),
      };
    }
    default:
      return fail(joinPath(path, "kind"), "tipo de incertidumbre no permitido por el contrato");
  }
}

function parsePreviewSummary(value: unknown, path: string): PreviewSummary {
  const obj = expectRecord(value, path);
  const fields = [
    "selected_sources",
    "processed_sources",
    "skipped_sources",
    "truncated_sources",
    "bytes_read",
    "entries_included",
    "lines_omitted",
    "source_omissions",
    "omitted_total",
    "anonymized_entries",
    "correlated_entries",
    "uncertainty_count",
  ] as const;
  assertAllowedKeys(obj, path, fields);
  const summary = {} as PreviewSummary;
  for (const field of fields) {
    summary[field] = expectCount(obj[field], joinPath(path, field));
  }
  return summary;
}

/** Valida estructuralmente una política de logs aplicada. */
export function validateAppliedLogPolicy(value: unknown): AppliedLogPolicy {
  return parseAppliedPolicy(value, "policy");
}

/** Valida estructuralmente una entrada de log ya saneada. */
export function validateLogPreviewEntry(value: unknown): LogPreviewEntry {
  return parseLogPreviewEntry(value, "entry");
}

/** Valida estructuralmente una vista previa ya decodificada. */
export function validateLogPreview(value: unknown): LogPreview {
  const root = expectRecord(value, "");
  assertAllowedKeys(root, "", [
    "contract_version",
    "session_id",
    "session",
    "policy",
    "entries",
    "sources",
    "omissions",
    "uncertainties",
    "summary",
  ]);
  if (!Array.isArray(root.entries)) fail("entries", "debe ser una lista");
  if (root.entries.length > HARD_MAX_ENTRIES) {
    fail("entries", `no puede superar ${HARD_MAX_ENTRIES} entradas`);
  }
  if (!Array.isArray(root.sources)) fail("sources", "debe ser una lista");
  if (root.sources.length > HARD_MAX_SOURCES) {
    fail("sources", `no puede superar ${HARD_MAX_SOURCES} fuentes`);
  }
  if (!Array.isArray(root.uncertainties)) fail("uncertainties", "debe ser una lista");
  if (root.uncertainties.length > HARD_MAX_EVIDENCE_EVENTS) {
    fail("uncertainties", `no puede superar ${HARD_MAX_EVIDENCE_EVENTS} incertidumbres`);
  }
  return {
    contract_version: expectLiteral(root.contract_version, LOGS_CONTRACT_VERSION, "contract_version"),
    session_id: expectSessionId(root.session_id, "session_id"),
    session: parsePreviewSession(root.session, "session"),
    policy: parseAppliedPolicy(root.policy, "policy"),
    entries: root.entries.map((item, index) =>
      parseLogPreviewEntry(item, `entries[${index}]`),
    ),
    sources: root.sources.map((item, index) =>
      parseSourceSummary(item, `sources[${index}]`),
    ),
    omissions: parseOmissionReport(root.omissions, "omissions"),
    uncertainties: root.uncertainties.map((item, index) =>
      parseUncertainty(item, `uncertainties[${index}]`),
    ),
    summary: parsePreviewSummary(root.summary, "summary"),
  };
}

/** Acepta un objeto ya decodificado o el texto JSON de `LogPreview`. */
export function parseLogPreview(input: unknown): LogPreview {
  if (typeof input === "string") {
    let decoded: unknown;
    try {
      decoded = JSON.parse(input);
    } catch {
      fail("vista previa", "el texto no es un JSON válido");
    }
    return validateLogPreview(decoded);
  }
  return validateLogPreview(input);
}

export function isLogLevel(value: unknown): value is LogLevel {
  return typeof value === "string" && (LOG_LEVELS as readonly string[]).includes(value);
}

export function isProximityWindowMs(value: number): boolean {
  return (
    Number.isSafeInteger(value) &&
    value >= MIN_PROXIMITY_WINDOW_MS &&
    value <= HARD_MAX_PROXIMITY_WINDOW_MS
  );
}

/** Longitud en puntos de código Unicode, alineada con el recorte de Rust. */
export function countUnicodeChars(value: string): number {
  return codePointLength(value);
}
