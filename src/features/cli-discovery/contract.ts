/**
 * Contrato TypeScript v0.1 de la integración de `trace-cli`.
 *
 * Refleja exactamente `DiscoveryReport` y los errores estáticos del backend.
 * El validador rechaza campos no previstos (por ejemplo, una ruta privada
 * añadida por error) y comprueba las invariantes del informe antes de que la
 * UI lo muestre.
 */

export const CLI_DISCOVERY_CONTRACT_VERSION = "0.1" as const;
export const CLI_DISCOVERY_MAX_EXPLICIT_LOCATIONS = 64 as const;

export const CLI_TOOLS = ["codex", "opencode", "claude_code", "gemini_cli"] as const;
export const CANDIDATE_KINDS = ["executable", "shim"] as const;
export const TOOL_STATUSES = ["detected", "not_found"] as const;
export const LOCATION_SOURCES = ["path_entry", "explicit_location"] as const;

export const DIAGNOSTIC_CODES = [
  "path_environment_missing",
  "no_supported_path_extensions",
  "path_entry_relative",
  "path_entry_non_local",
  "path_entry_invalid",
  "path_entry_not_found",
  "path_entry_not_directory",
  "path_entry_reparse_point",
  "path_entry_unreadable",
  "explicit_location_relative",
  "explicit_location_non_local",
  "explicit_location_invalid",
  "explicit_location_not_found",
  "explicit_location_reparse_point",
  "explicit_location_unreadable",
  "explicit_file_not_regular",
  "explicit_file_unsupported_name",
  "explicit_file_unsupported_extension",
  "duplicate_location",
  "candidate_not_regular_file",
  "candidate_reparse_point",
  "candidate_unreadable",
] as const;

export const CLI_DISCOVERY_ERROR_CODES = [
  "too_many_path_entries",
  "too_many_explicit_locations",
  "too_many_path_ext_entries",
  "explicit_location_limit_reached",
  "native_location_picker_unavailable",
  "native_location_picker_failed",
  "discovery_task_failed",
  "native_bridge_unavailable",
] as const;

export type CliTool = (typeof CLI_TOOLS)[number];
export type CandidateKind = (typeof CANDIDATE_KINDS)[number];
export type ToolStatus = (typeof TOOL_STATUSES)[number];
export type DiagnosticCode = (typeof DIAGNOSTIC_CODES)[number];
export type CliDiscoveryErrorCode = (typeof CLI_DISCOVERY_ERROR_CODES)[number];

export interface PathEntryLocation {
  source: "path_entry";
  index: number;
}

export interface ExplicitLocationRef {
  source: "explicit_location";
  index: number;
}

export type LocationRef = PathEntryLocation | ExplicitLocationRef;

export interface ExtensionDescriptor {
  extension: string;
  kind: CandidateKind;
}

export interface CliCandidate {
  candidate_id: string;
  tool: CliTool;
  kind: CandidateKind;
  extension: string;
  origin: LocationRef;
  duplicate_origins?: LocationRef[];
  selected: boolean;
}

export interface ToolDiscovery {
  tool: CliTool;
  status: ToolStatus;
  selected_candidate_id?: string;
  candidates: CliCandidate[];
}

export type DiscoveryDiagnostic =
  | { code: "path_environment_missing" }
  | { code: "no_supported_path_extensions" }
  | { code: "path_entry_relative"; entry_index: number }
  | { code: "path_entry_non_local"; entry_index: number }
  | { code: "path_entry_invalid"; entry_index: number }
  | { code: "path_entry_not_found"; entry_index: number }
  | { code: "path_entry_not_directory"; entry_index: number }
  | { code: "path_entry_reparse_point"; entry_index: number }
  | { code: "path_entry_unreadable"; entry_index: number }
  | { code: "explicit_location_relative"; location_index: number }
  | { code: "explicit_location_non_local"; location_index: number }
  | { code: "explicit_location_invalid"; location_index: number }
  | { code: "explicit_location_not_found"; location_index: number }
  | { code: "explicit_location_reparse_point"; location_index: number }
  | { code: "explicit_location_unreadable"; location_index: number }
  | { code: "explicit_file_not_regular"; location_index: number }
  | { code: "explicit_file_unsupported_name"; location_index: number }
  | {
      code: "explicit_file_unsupported_extension";
      location_index: number;
      tool: CliTool;
    }
  | { code: "duplicate_location"; source: LocationRef; related: LocationRef }
  | {
      code: "candidate_not_regular_file";
      tool: CliTool;
      extension: string;
      source: LocationRef;
    }
  | {
      code: "candidate_reparse_point";
      tool: CliTool;
      extension: string;
      source: LocationRef;
    }
  | {
      code: "candidate_unreadable";
      tool: CliTool;
      extension: string;
      source: LocationRef;
    };

export interface DiscoverySummary {
  detected_tools: number;
  not_found_tools: number;
  candidates: number;
  duplicate_candidate_references: number;
  diagnostics: number;
}

export interface DiscoveryReport {
  contract_version: "0.1";
  tools: ToolDiscovery[];
  effective_extensions: ExtensionDescriptor[];
  diagnostics: DiscoveryDiagnostic[];
  summary: DiscoverySummary;
}

export interface CliLocationCountView {
  count: number;
}

export interface CliDiscoveryError {
  code: CliDiscoveryErrorCode;
  supplied?: number;
  max?: number;
}

/** Error estructural con ruta de campo y motivo estáticos, sin valores crudos. */
export class CliDiscoveryContractError extends Error {
  readonly path: string;
  readonly reason: string;

  constructor(path: string, reason: string) {
    super(path ? `${path}: ${reason}` : reason);
    this.name = "CliDiscoveryContractError";
    this.path = path;
    this.reason = reason;
  }
}

/** Error del anfitrión con un código estático del contrato, nunca texto del SO. */
export class CliDiscoveryHostError extends Error {
  readonly code: CliDiscoveryErrorCode;
  readonly supplied?: number;
  readonly max?: number;

  constructor(code: CliDiscoveryErrorCode, supplied?: number, max?: number) {
    super(code);
    this.name = "CliDiscoveryHostError";
    this.code = code;
    this.supplied = supplied;
    this.max = max;
  }
}

type RecordLike = Record<string, unknown>;

const MAX_CANDIDATES_PER_TOOL = 4096;
const MAX_DIAGNOSTICS = 8192;
const MAX_EXTENSIONS = 16;
const EXTENSION_RE = /^\.[a-z0-9]{1,15}$/;
const CANDIDATE_ID_RE = /^[A-Za-z0-9][A-Za-z0-9._-]{0,63}$/;

function fail(path: string, reason: string): never {
  throw new CliDiscoveryContractError(path, reason);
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
  if (!isRecord(value)) fail(path || "informe", "debe ser un objeto");
  return value;
}

function expectArray(value: unknown, path: string): unknown[] {
  if (!Array.isArray(value)) fail(path, "debe ser una lista");
  return value;
}

function expectString(value: unknown, path: string): string {
  if (typeof value !== "string") fail(path, "debe ser texto");
  return value;
}

function expectBoolean(value: unknown, path: string): boolean {
  if (typeof value !== "boolean") fail(path, "debe ser booleano");
  return value;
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

function expectExtension(value: unknown, path: string): string {
  const text = expectString(value, path);
  if (!EXTENSION_RE.test(text)) fail(path, "no es una extensión normalizada del contrato");
  return text;
}

function expectCandidateId(value: unknown, path: string): string {
  const text = expectString(value, path);
  if (!CANDIDATE_ID_RE.test(text)) fail(path, "no es un identificador de candidato válido");
  return text;
}

function expectTool(value: unknown, path: string): CliTool {
  return expectEnum(value, CLI_TOOLS, path);
}

function expectKind(value: unknown, path: string): CandidateKind {
  return expectEnum(value, CANDIDATE_KINDS, path);
}

export function parseLocationRef(value: unknown, path = "origen"): LocationRef {
  const obj = expectRecord(value, path);
  assertAllowedKeys(obj, path, ["source", "index"]);
  const source = expectEnum(obj.source, LOCATION_SOURCES, joinPath(path, "source"));
  const index = expectNonNegativeSafeInteger(obj.index, joinPath(path, "index"));
  return source === "path_entry" ? { source, index } : { source, index };
}

function parseExtensionDescriptor(value: unknown, path: string): ExtensionDescriptor {
  const obj = expectRecord(value, path);
  assertAllowedKeys(obj, path, ["extension", "kind"]);
  return {
    extension: expectExtension(obj.extension, joinPath(path, "extension")),
    kind: expectKind(obj.kind, joinPath(path, "kind")),
  };
}

function parseCandidate(
  value: unknown,
  path: string,
  expectedTool: CliTool,
): CliCandidate {
  const obj = expectRecord(value, path);
  assertAllowedKeys(
    obj,
    path,
    ["candidate_id", "tool", "kind", "extension", "origin", "selected"],
    ["duplicate_origins"],
  );
  const tool = expectTool(obj.tool, joinPath(path, "tool"));
  if (tool !== expectedTool) {
    fail(joinPath(path, "tool"), "no coincide con el proveedor que lo contiene");
  }
  const candidate: CliCandidate = {
    candidate_id: expectCandidateId(obj.candidate_id, joinPath(path, "candidate_id")),
    tool,
    kind: expectKind(obj.kind, joinPath(path, "kind")),
    extension: expectExtension(obj.extension, joinPath(path, "extension")),
    origin: parseLocationRef(obj.origin, joinPath(path, "origin")),
    selected: expectBoolean(obj.selected, joinPath(path, "selected")),
  };
  if (hasDefined(obj, "duplicate_origins")) {
    const rawDuplicates = expectArray(obj.duplicate_origins, joinPath(path, "duplicate_origins"));
    if (rawDuplicates.length === 0) {
      fail(joinPath(path, "duplicate_origins"), "si está presente no puede estar vacío");
    }
    candidate.duplicate_origins = rawDuplicates.map((item, index) =>
      parseLocationRef(item, `${joinPath(path, "duplicate_origins")}[${index}]`),
    );
  }
  return candidate;
}

function parseToolDiscovery(
  value: unknown,
  path: string,
  expectedTool: CliTool,
): ToolDiscovery {
  const obj = expectRecord(value, path);
  assertAllowedKeys(
    obj,
    path,
    ["tool", "status", "candidates"],
    ["selected_candidate_id"],
  );
  const tool = expectTool(obj.tool, joinPath(path, "tool"));
  if (tool !== expectedTool) {
    fail(joinPath(path, "tool"), "los proveedores deben respetar el orden canónico");
  }
  const status = expectEnum(obj.status, TOOL_STATUSES, joinPath(path, "status"));
  const rawCandidates = expectArray(obj.candidates, joinPath(path, "candidates"));
  if (rawCandidates.length > MAX_CANDIDATES_PER_TOOL) {
    fail(joinPath(path, "candidates"), "supera el máximo de candidatos por proveedor");
  }
  const candidates = rawCandidates.map((item, index) =>
    parseCandidate(item, `${joinPath(path, "candidates")}[${index}]`, tool),
  );
  const seenIds = new Set<string>();
  for (const candidate of candidates) {
    if (seenIds.has(candidate.candidate_id)) {
      fail(joinPath(path, "candidates"), "contiene identificadores de candidato repetidos");
    }
    seenIds.add(candidate.candidate_id);
  }

  const hasSelectedId = hasDefined(obj, "selected_candidate_id");
  if (status === "not_found") {
    if (candidates.length > 0) {
      fail(joinPath(path, "candidates"), "un proveedor no encontrado no puede tener candidatos");
    }
    if (hasSelectedId) {
      fail(joinPath(path, "selected_candidate_id"), "no debe existir si no se encontró");
    }
    return { tool, status, candidates };
  }

  if (candidates.length === 0) {
    fail(joinPath(path, "candidates"), "un proveedor detectado debe tener candidatos");
  }
  if (!hasSelectedId) {
    fail(joinPath(path, "selected_candidate_id"), "campo obligatorio ausente");
  }
  const selectedCandidateId = expectCandidateId(
    obj.selected_candidate_id,
    joinPath(path, "selected_candidate_id"),
  );
  const selected = candidates.filter((candidate) => candidate.selected);
  if (selected.length !== 1 || selected[0].candidate_id !== selectedCandidateId) {
    fail(joinPath(path, "selected_candidate_id"), "no coincide con el único candidato seleccionado");
  }
  return { tool, status, selected_candidate_id: selectedCandidateId, candidates };
}

function parseSimpleIndexDiagnostic(
  obj: RecordLike,
  path: string,
  field: "entry_index" | "location_index",
): number {
  assertAllowedKeys(obj, path, ["code", field]);
  return expectNonNegativeSafeInteger(obj[field], joinPath(path, field));
}

function parseDiagnostic(value: unknown, path: string): DiscoveryDiagnostic {
  const obj = expectRecord(value, path);
  const code = expectEnum(obj.code, DIAGNOSTIC_CODES, joinPath(path, "code"));
  switch (code) {
    case "path_environment_missing":
    case "no_supported_path_extensions":
      assertAllowedKeys(obj, path, ["code"]);
      return { code };
    case "path_entry_relative":
    case "path_entry_non_local":
    case "path_entry_invalid":
    case "path_entry_not_found":
    case "path_entry_not_directory":
    case "path_entry_reparse_point":
    case "path_entry_unreadable":
      return { code, entry_index: parseSimpleIndexDiagnostic(obj, path, "entry_index") };
    case "explicit_location_relative":
    case "explicit_location_non_local":
    case "explicit_location_invalid":
    case "explicit_location_not_found":
    case "explicit_location_reparse_point":
    case "explicit_location_unreadable":
    case "explicit_file_not_regular":
    case "explicit_file_unsupported_name":
      return {
        code,
        location_index: parseSimpleIndexDiagnostic(obj, path, "location_index"),
      };
    case "explicit_file_unsupported_extension": {
      assertAllowedKeys(obj, path, ["code", "location_index", "tool"]);
      return {
        code,
        location_index: expectNonNegativeSafeInteger(
          obj.location_index,
          joinPath(path, "location_index"),
        ),
        tool: expectTool(obj.tool, joinPath(path, "tool")),
      };
    }
    case "duplicate_location":
      assertAllowedKeys(obj, path, ["code", "source", "related"]);
      return {
        code,
        source: parseLocationRef(obj.source, joinPath(path, "source")),
        related: parseLocationRef(obj.related, joinPath(path, "related")),
      };
    case "candidate_not_regular_file":
    case "candidate_reparse_point":
    case "candidate_unreadable":
      assertAllowedKeys(obj, path, ["code", "tool", "extension", "source"]);
      return {
        code,
        tool: expectTool(obj.tool, joinPath(path, "tool")),
        extension: expectExtension(obj.extension, joinPath(path, "extension")),
        source: parseLocationRef(obj.source, joinPath(path, "source")),
      };
  }
}

function parseSummary(value: unknown, path: string): DiscoverySummary {
  const obj = expectRecord(value, path);
  const fields = [
    "detected_tools",
    "not_found_tools",
    "candidates",
    "duplicate_candidate_references",
    "diagnostics",
  ] as const;
  assertAllowedKeys(obj, path, fields);
  return {
    detected_tools: expectNonNegativeSafeInteger(
      obj.detected_tools,
      joinPath(path, "detected_tools"),
    ),
    not_found_tools: expectNonNegativeSafeInteger(
      obj.not_found_tools,
      joinPath(path, "not_found_tools"),
    ),
    candidates: expectNonNegativeSafeInteger(obj.candidates, joinPath(path, "candidates")),
    duplicate_candidate_references: expectNonNegativeSafeInteger(
      obj.duplicate_candidate_references,
      joinPath(path, "duplicate_candidate_references"),
    ),
    diagnostics: expectNonNegativeSafeInteger(obj.diagnostics, joinPath(path, "diagnostics")),
  };
}

/** Valida estructuralmente un `DiscoveryReport` ya decodificado. */
export function validateDiscoveryReport(value: unknown): DiscoveryReport {
  const root = expectRecord(value, "");
  assertAllowedKeys(root, "", [
    "contract_version",
    "tools",
    "effective_extensions",
    "diagnostics",
    "summary",
  ]);
  if (root.contract_version !== CLI_DISCOVERY_CONTRACT_VERSION) {
    fail("contract_version", 'debe ser "0.1"');
  }
  const rawTools = expectArray(root.tools, "tools");
  if (rawTools.length !== CLI_TOOLS.length) {
    fail("tools", "debe contener exactamente los cuatro proveedores canónicos");
  }
  const tools = rawTools.map((item, index) =>
    parseToolDiscovery(item, `tools[${index}]`, CLI_TOOLS[index]),
  );

  const rawExtensions = expectArray(root.effective_extensions, "effective_extensions");
  if (rawExtensions.length > MAX_EXTENSIONS) {
    fail("effective_extensions", "supera el máximo de extensiones del contrato");
  }
  const effectiveExtensions = rawExtensions.map((item, index) =>
    parseExtensionDescriptor(item, `effective_extensions[${index}]`),
  );
  const seenExtensions = new Set<string>();
  for (const descriptor of effectiveExtensions) {
    if (seenExtensions.has(descriptor.extension)) {
      fail("effective_extensions", "contiene extensiones repetidas");
    }
    seenExtensions.add(descriptor.extension);
  }

  const rawDiagnostics = expectArray(root.diagnostics, "diagnostics");
  if (rawDiagnostics.length > MAX_DIAGNOSTICS) {
    fail("diagnostics", "supera el máximo de diagnósticos del contrato");
  }
  const diagnostics = rawDiagnostics.map((item, index) =>
    parseDiagnostic(item, `diagnostics[${index}]`),
  );

  return {
    contract_version: CLI_DISCOVERY_CONTRACT_VERSION,
    tools,
    effective_extensions: effectiveExtensions,
    diagnostics,
    summary: parseSummary(root.summary, "summary"),
  };
}

/** Acepta un objeto ya decodificado o el texto JSON de `DiscoveryReport`. */
export function parseDiscoveryReport(input: unknown): DiscoveryReport {
  if (typeof input === "string") {
    let decoded: unknown;
    try {
      decoded = JSON.parse(input);
    } catch {
      fail("informe", "el texto no es un JSON válido");
    }
    return validateDiscoveryReport(decoded);
  }
  return validateDiscoveryReport(input);
}

/** Valida la vista de conteo devuelta por el backend (solo `{ count }`). */
export function validateCliLocationCount(value: unknown): CliLocationCountView {
  const obj = expectRecord(value, "ubicaciones");
  assertAllowedKeys(obj, "ubicaciones", ["count"]);
  const count = expectNonNegativeSafeInteger(obj.count, "ubicaciones.count");
  if (count > CLI_DISCOVERY_MAX_EXPLICIT_LOCATIONS) {
    fail("ubicaciones.count", "supera el máximo de ubicaciones explícitas");
  }
  return { count };
}

/** Valida un error estático del backend sin aceptar campos adicionales. */
export function parseCliDiscoveryError(value: unknown): CliDiscoveryError | null {
  if (!isRecord(value)) return null;
  const code = value.code;
  if (typeof code !== "string") return null;
  try {
    switch (code) {
      case "too_many_path_entries":
      case "too_many_explicit_locations":
      case "too_many_path_ext_entries":
      case "explicit_location_limit_reached": {
        assertAllowedKeys(value, "error", ["code", "supplied", "max"]);
        return {
          code,
          supplied: expectNonNegativeSafeInteger(value.supplied, "error.supplied"),
          max: expectNonNegativeSafeInteger(value.max, "error.max"),
        };
      }
      case "native_location_picker_unavailable":
      case "native_location_picker_failed":
      case "discovery_task_failed":
      case "native_bridge_unavailable":
        assertAllowedKeys(value, "error", ["code"]);
        return { code };
      default:
        return null;
    }
  } catch {
    return null;
  }
}
