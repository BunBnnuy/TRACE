/**
 * Contrato TypeScript de la integración de `trace-catalog` en Tauri.
 *
 * Refleja los DTO Serde en `snake_case`, sin rutas privadas. Los validadores
 * rechazan campos desconocidos (por ejemplo `private_root` o una ruta añadida
 * por error) antes de que la interfaz muestre datos del backend.
 */

export const PROJECT_STATUSES = ["active", "archived"] as const;
export const PROJECT_STATUS_FILTERS = ["active", "archived", "all"] as const;
export const REFERENCE_KINDS = [
  "validated_session_package",
  "exported_incident_package",
] as const;
export const PACKAGE_CONTRACTS = ["0.2", "0.3"] as const;
export const REFERENCE_STATES = ["verified", "missing", "modified"] as const;
export const REFERENCE_STATE_FILTERS = ["all", "verified", "missing", "modified"] as const;

export const DEFAULT_CATALOG_PAGE_SIZE = 5;
export const MAX_CATALOG_PAGE_SIZE = 100;

export type ProjectStatus = (typeof PROJECT_STATUSES)[number];
export type ProjectStatusFilter = (typeof PROJECT_STATUS_FILTERS)[number];
export type ReferenceKind = (typeof REFERENCE_KINDS)[number];
export type PackageContract = (typeof PACKAGE_CONTRACTS)[number];
export type ReferenceState = (typeof REFERENCE_STATES)[number];
export type ReferenceStateFilter = (typeof REFERENCE_STATE_FILTERS)[number];

export interface ProjectInput {
  name: string;
  description?: string | null;
  environment: string;
  version: string;
}

export interface Project {
  id: number;
  name: string;
  description: string | null;
  environment: string;
  version: string;
  status: ProjectStatus;
  reference_count: number;
  created_at: string;
  updated_at: string;
  archived_at: string | null;
}

export interface ProjectSearch {
  text?: string | null;
  status?: ProjectStatusFilter;
  page?: number;
  page_size?: number;
}

export interface Page<T> {
  items: T[];
  page: number;
  page_size: number;
  total_items: number;
  total_pages: number;
}

export interface CatalogReference {
  id: number;
  project_id: number;
  kind: ReferenceKind;
  contract_version: PackageContract;
  session_id: string;
  source_session_sha256: string;
  package_sha256: string;
  manifest_sha256: string | null;
  captured_at: string | null;
  screenshot_count: number;
  event_count: number | null;
  log_entry_count: number;
  has_filtered_logs: boolean;
  state: ReferenceState;
  state_reason: string | null;
  registered_at: string;
  checked_at: string | null;
}

export interface Registration {
  reference: CatalogReference;
  deduplicated: boolean;
}

export interface ReferenceSearch {
  project_id: number;
  text?: string | null;
  state?: ReferenceStateFilter;
  page?: number;
  page_size?: number;
}

export interface UnlinkReceipt {
  reference_id: number;
  project_id: number;
  kind: ReferenceKind;
  session_id: string;
  originals_preserved: boolean;
}

export interface CatalogErrorDto {
  code: string;
  message: string;
}

/** Error estructural con ruta de campo y motivo estáticos, sin valores crudos. */
export class CatalogContractError extends Error {
  readonly path: string;
  readonly reason: string;

  constructor(path: string, reason: string) {
    super(path ? `${path}: ${reason}` : reason);
    this.name = "CatalogContractError";
    this.path = path;
    this.reason = reason;
  }
}

/** Error del anfitrión con código estático y mensaje seguro, nunca texto crudo del SO. */
export class CatalogHostError extends Error {
  readonly code: string;

  constructor(code: string, message: string) {
    super(message);
    this.name = "CatalogHostError";
    this.code = code;
  }
}

type RecordLike = Record<string, unknown>;

const PROJECT_KEYS = [
  "id",
  "name",
  "description",
  "environment",
  "version",
  "status",
  "reference_count",
  "created_at",
  "updated_at",
  "archived_at",
] as const;

const REFERENCE_KEYS = [
  "id",
  "project_id",
  "kind",
  "contract_version",
  "session_id",
  "source_session_sha256",
  "package_sha256",
  "manifest_sha256",
  "captured_at",
  "screenshot_count",
  "event_count",
  "log_entry_count",
  "has_filtered_logs",
  "state",
  "state_reason",
  "registered_at",
  "checked_at",
] as const;

const PAGE_KEYS = ["items", "page", "page_size", "total_items", "total_pages"] as const;
const SHA256_RE = /^[0-9a-f]{64}$/;
const ERROR_CODE_RE = /^[a-z][a-z0-9_]{0,63}$/;

function fail(path: string, reason: string): never {
  throw new CatalogContractError(path, reason);
}

function joinPath(base: string, key: string): string {
  return base ? `${base}.${key}` : key;
}

function isRecord(value: unknown): value is RecordLike {
  return typeof value === "object" && value !== null && !Array.isArray(value);
}

function expectObject(value: unknown, path: string, keys: readonly string[]): RecordLike {
  if (!isRecord(value)) fail(path || "respuesta", "debe ser un objeto");
  const record = value;
  for (const key of keys) {
    if (!Object.prototype.hasOwnProperty.call(record, key)) {
      fail(joinPath(path, key), "campo obligatorio ausente");
    }
  }
  for (const key of Object.keys(record)) {
    if (!keys.includes(key)) {
      fail(joinPath(path, key), "campo no permitido por el contrato");
    }
  }
  return record;
}

function expectArray(value: unknown, path: string): unknown[] {
  if (!Array.isArray(value)) fail(path, "debe ser una lista");
  return value;
}

function expectString(
  value: unknown,
  path: string,
  options: { min?: number; max?: number; pattern?: RegExp } = {},
): string {
  if (typeof value !== "string") fail(path, "debe ser texto");
  const { min = 0, max = 512, pattern } = options;
  if (value.length < min || value.length > max) fail(path, "longitud fuera de rango");
  if (pattern && !pattern.test(value)) fail(path, "formato inválido");
  return value;
}

function expectNullableString(
  value: unknown,
  path: string,
  options: { min?: number; max?: number; pattern?: RegExp } = {},
): string | null {
  if (value === null) return null;
  return expectString(value, path, options);
}

function expectBoolean(value: unknown, path: string): boolean {
  if (typeof value !== "boolean") fail(path, "debe ser booleano");
  return value;
}

function expectInteger(
  value: unknown,
  path: string,
  options: { min?: number; max?: number } = {},
): number {
  const { min = 0, max = Number.MAX_SAFE_INTEGER } = options;
  if (typeof value !== "number" || !Number.isInteger(value)) {
    fail(path, "debe ser un entero");
  }
  if (value < min || value > max) fail(path, "valor fuera de rango");
  return value;
}

function expectEnum<T extends string>(value: unknown, path: string, allowed: readonly T[]): T {
  if (typeof value !== "string" || !(allowed as readonly string[]).includes(value)) {
    fail(path, "valor no admitido");
  }
  return value as T;
}

export function validateProject(value: unknown, path = "project"): Project {
  const record = expectObject(value, path, PROJECT_KEYS);
  return {
    id: expectInteger(record.id, joinPath(path, "id"), { min: 1 }),
    name: expectString(record.name, joinPath(path, "name"), { min: 1, max: 200 }),
    description: expectNullableString(record.description, joinPath(path, "description"), {
      max: 1000,
    }),
    environment: expectString(record.environment, joinPath(path, "environment"), {
      min: 1,
      max: 120,
    }),
    version: expectString(record.version, joinPath(path, "version"), { min: 1, max: 80 }),
    status: expectEnum(record.status, joinPath(path, "status"), PROJECT_STATUSES),
    reference_count: expectInteger(record.reference_count, joinPath(path, "reference_count")),
    created_at: expectString(record.created_at, joinPath(path, "created_at"), {
      min: 1,
      max: 64,
    }),
    updated_at: expectString(record.updated_at, joinPath(path, "updated_at"), {
      min: 1,
      max: 64,
    }),
    archived_at: expectNullableString(record.archived_at, joinPath(path, "archived_at"), {
      max: 64,
    }),
  };
}

export function validateCatalogReference(value: unknown, path = "reference"): CatalogReference {
  const record = expectObject(value, path, REFERENCE_KEYS);
  const state = expectEnum(record.state, joinPath(path, "state"), REFERENCE_STATES);
  const stateReason = expectNullableString(record.state_reason, joinPath(path, "state_reason"), {
    min: 1,
    max: 128,
  });
  if (state === "verified" && stateReason !== null) {
    fail(joinPath(path, "state_reason"), "una referencia verificada no debe tener motivo");
  }
  if (state !== "verified" && stateReason === null) {
    fail(joinPath(path, "state_reason"), "el estado de integridad requiere motivo estático");
  }
  return {
    id: expectInteger(record.id, joinPath(path, "id"), { min: 1 }),
    project_id: expectInteger(record.project_id, joinPath(path, "project_id"), { min: 1 }),
    kind: expectEnum(record.kind, joinPath(path, "kind"), REFERENCE_KINDS),
    contract_version: expectEnum(
      record.contract_version,
      joinPath(path, "contract_version"),
      PACKAGE_CONTRACTS,
    ),
    session_id: expectString(record.session_id, joinPath(path, "session_id"), {
      min: 1,
      max: 128,
    }),
    source_session_sha256: expectString(
      record.source_session_sha256,
      joinPath(path, "source_session_sha256"),
      { min: 64, max: 64, pattern: SHA256_RE },
    ),
    package_sha256: expectString(record.package_sha256, joinPath(path, "package_sha256"), {
      min: 64,
      max: 64,
      pattern: SHA256_RE,
    }),
    manifest_sha256: expectNullableString(
      record.manifest_sha256,
      joinPath(path, "manifest_sha256"),
      { min: 64, max: 64, pattern: SHA256_RE },
    ),
    captured_at: expectNullableString(record.captured_at, joinPath(path, "captured_at"), {
      max: 64,
    }),
    screenshot_count: expectInteger(record.screenshot_count, joinPath(path, "screenshot_count")),
    event_count:
      record.event_count === null
        ? null
        : expectInteger(record.event_count, joinPath(path, "event_count")),
    log_entry_count: expectInteger(record.log_entry_count, joinPath(path, "log_entry_count")),
    has_filtered_logs: expectBoolean(record.has_filtered_logs, joinPath(path, "has_filtered_logs")),
    state,
    state_reason: stateReason,
    registered_at: expectString(record.registered_at, joinPath(path, "registered_at"), {
      min: 1,
      max: 64,
    }),
    checked_at: expectNullableString(record.checked_at, joinPath(path, "checked_at"), {
      max: 64,
    }),
  };
}

function validatePage<T>(
  value: unknown,
  path: string,
  validateItem: (item: unknown, path: string) => T,
): Page<T> {
  const record = expectObject(value, path, PAGE_KEYS);
  const rawItems = expectArray(record.items, joinPath(path, "items"));
  const page = expectInteger(record.page, joinPath(path, "page"), { min: 1 });
  const pageSize = expectInteger(record.page_size, joinPath(path, "page_size"), {
    min: 1,
    max: MAX_CATALOG_PAGE_SIZE,
  });
  if (rawItems.length > pageSize) fail(joinPath(path, "items"), "demasiados elementos en la página");
  const totalItems = expectInteger(record.total_items, joinPath(path, "total_items"));
  const totalPages = expectInteger(record.total_pages, joinPath(path, "total_pages"));
  const expectedTotalPages = totalItems === 0 ? 0 : Math.ceil(totalItems / pageSize);
  if (totalPages !== expectedTotalPages) {
    fail(joinPath(path, "total_pages"), "no coincide con total_items y page_size");
  }
  const items = rawItems.map((item, index) => validateItem(item, `${joinPath(path, "items")}[${index}]`));
  return { items, page, page_size: pageSize, total_items: totalItems, total_pages: totalPages };
}

export function validateProjectPage(value: unknown, path = "projects"): Page<Project> {
  return validatePage(value, path, validateProject);
}

export function validateReferencePage(value: unknown, path = "references"): Page<CatalogReference> {
  return validatePage(value, path, validateCatalogReference);
}

export function validateRegistration(value: unknown, path = "registration"): Registration {
  const record = expectObject(value, path, ["reference", "deduplicated"]);
  return {
    reference: validateCatalogReference(record.reference, joinPath(path, "reference")),
    deduplicated: expectBoolean(record.deduplicated, joinPath(path, "deduplicated")),
  };
}

export function validateUnlinkReceipt(value: unknown, path = "receipt"): UnlinkReceipt {
  const record = expectObject(value, path, [
    "reference_id",
    "project_id",
    "kind",
    "session_id",
    "originals_preserved",
  ]);
  const originalsPreserved = expectBoolean(
    record.originals_preserved,
    joinPath(path, "originals_preserved"),
  );
  if (!originalsPreserved) {
    fail(joinPath(path, "originals_preserved"), "el recibo debe confirmar que los originales se conservan");
  }
  return {
    reference_id: expectInteger(record.reference_id, joinPath(path, "reference_id"), { min: 1 }),
    project_id: expectInteger(record.project_id, joinPath(path, "project_id"), { min: 1 }),
    kind: expectEnum(record.kind, joinPath(path, "kind"), REFERENCE_KINDS),
    session_id: expectString(record.session_id, joinPath(path, "session_id"), {
      min: 1,
      max: 128,
    }),
    originals_preserved: true,
  };
}

export function validateCatalogReferences(
  value: unknown,
  path = "references",
): CatalogReference[] {
  const items = expectArray(value, path);
  if (items.length > 100_000) fail(path, "demasiadas referencias");
  return items.map((item, index) => validateCatalogReference(item, `${path}[${index}]`));
}

/** Acepta únicamente el DTO seguro `{ code, message }`; cualquier campo extra se rechaza. */
export function parseCatalogError(value: unknown): CatalogHostError | null {
  if (!isRecord(value)) return null;
  const keys = Object.keys(value);
  if (keys.length !== 2 || !keys.includes("code") || !keys.includes("message")) return null;
  if (
    typeof value.code !== "string" ||
    !ERROR_CODE_RE.test(value.code) ||
    typeof value.message !== "string" ||
    value.message.trim().length === 0 ||
    value.message.length > 500
  ) {
    return null;
  }
  return new CatalogHostError(value.code, value.message.trim());
}
