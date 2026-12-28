/**
 * Contrato TypeScript de la exportación de incidentes TRACE.
 *
 * Refleja la API pública real de `crates/trace-incident`:
 * - `IncidentExportRequest` (`selected_screenshots` en orden del catálogo y
 *   `selected_log_entries` opcional en orden guardado),
 * - `IncidentExport` / `ExportedScreenshot` / `ExportedLogEntry`,
 * - nombres fijos de archivos, esquemas, límites duros y códigos estables de
 *   `IncidentError::code()`.
 *
 * La validación es defensiva y de solo lectura: el componente nunca lee
 * archivos ni rutas, y el anfitrión traduce las llamadas al backend en la
 * conexión posterior.
 */

import type { ReviewableSession } from "../review/contract";
import type { PixelRegion } from "../privacy/contract";
import { LOG_LEVELS, type LogLevel, type LogPreviewEntry } from "../logs/contract";

export const MAX_SELECTED_SCREENSHOTS = 500;
export const MAX_SELECTED_LOG_ENTRIES = 10_000;
export const MAX_LOG_ENTRY_ID_CHARS = 128;
export const MAX_SESSION_JSON_BYTES = 32 * 1024 * 1024;
export const MAX_REVIEW_JSON_BYTES = 8 * 1024 * 1024;
export const MAX_SCREENSHOT_BYTES = 32 * 1024 * 1024;
export const MAX_TOTAL_SCREENSHOT_BYTES = 128 * 1024 * 1024;
export const MAX_DECODED_PNG_BYTES = 128 * 1024 * 1024;
export const MAX_REVIEW_MARKERS = 10_000;
export const REVIEW_BUG_NOTE_MAX_CHARS = 280;
export const REVIEW_VERSION = "1" as const;

export const INCIDENT_PACKAGE_PREFIX = "trace-incident-";
export const INCIDENT_ZIP_SUFFIX = ".zip";

export const BUG_REPORT_FILE = "BUG_REPORT.md";
export const REPRODUCTION_FILE = "REPRODUCTION.md";
export const AGENT_INSTRUCTIONS_FILE = "AGENT_INSTRUCTIONS.md";
export const STEPS_FILE = "steps.json";
export const MANIFEST_FILE = "manifest.json";
export const FILTERED_LOGS_FILE = "filtered-logs.json";
export const LOG_REFERENCES_FILE = "LOG_REFERENCES.md";

export const STEPS_SCHEMA = "trace-incident-steps";
export const STEPS_SCHEMA_VERSION = "1";
export const MANIFEST_SCHEMA = "trace-incident-manifest";
export const MANIFEST_VERSION = "1";
export const PACKAGE_SCHEMA = "trace-incident-package";

export const INCIDENT_ERROR_CODES = [
  "io_error",
  "invalid_source_root",
  "unsafe_source_path",
  "source_file_missing",
  "source_file_not_regular",
  "source_file_too_large",
  "invalid_session_json",
  "unsupported_session_contract",
  "invalid_session_contract",
  "invalid_saved_logs_json",
  "unsupported_saved_logs_version",
  "saved_logs_session_mismatch",
  "saved_logs_session_digest_mismatch",
  "invalid_saved_logs",
  "too_many_selected_log_entries",
  "duplicate_selected_log_entry",
  "invalid_selected_log_entry",
  "unknown_selected_log_entry",
  "invalid_review_json",
  "unsupported_review_version",
  "invalid_review",
  "review_session_mismatch",
  "review_session_digest_mismatch",
  "too_many_selected_screenshots",
  "duplicate_selected_screenshot",
  "unknown_selected_screenshot",
  "total_screenshot_bytes_exceeded",
  "invalid_png",
  "png_dimensions_mismatch",
  "png_sha256_mismatch",
  "png_decode_limit_exceeded",
  "privacy_redaction_failed",
  "invalid_output_parent",
  "output_already_exists",
  "output_inside_source",
  "serialization_error",
  "zip_limit_exceeded",
] as const;
export type IncidentErrorCode = (typeof INCIDENT_ERROR_CODES)[number];

/**
 * Copy en español para los códigos estáticos de `IncidentError`.
 * No se muestran mensajes crudos del anfitrión para no filtrar rutas ni datos.
 */
export const INCIDENT_ERROR_MESSAGES: Record<IncidentErrorCode, string> = {
  io_error: "No se pudo leer o escribir un archivo durante la exportación. Inténtalo de nuevo.",
  invalid_source_root: "El origen del incidente no es una carpeta local válida.",
  unsafe_source_path: "El origen contiene una ruta no permitida por la política de seguridad.",
  source_file_missing: "Falta un archivo requerido del origen del incidente.",
  source_file_not_regular: "El origen contiene un elemento que no es un archivo regular.",
  source_file_too_large: "Un archivo del origen supera el tamaño máximo permitido.",
  invalid_session_json: "session.json no es un JSON válido o no se pudo leer.",
  unsupported_session_contract: "Solo se admiten sesiones TRACE v0.2 o v0.3.",
  invalid_session_contract: "La sesión no cumple el contrato de trace-evidence.",
  invalid_saved_logs_json: "logs.json no tiene el formato esperado o no se pudo leer.",
  unsupported_saved_logs_version: "La versión de logs.json no está admitida.",
  saved_logs_session_mismatch:
    "Las entradas guardadas de logs.json pertenecen a otra sesión.",
  saved_logs_session_digest_mismatch:
    "El resumen de la sesión no coincide con el contenido guardado en logs.json.",
  invalid_saved_logs:
    "El contenido de logs.json no cumple el contrato de entradas guardadas.",
  too_many_selected_log_entries:
    "Se seleccionaron demasiadas entradas de log; reduce la selección antes de exportar.",
  duplicate_selected_log_entry: "La selección contiene una entrada de log duplicada.",
  invalid_selected_log_entry:
    "La selección incluye una entrada de log con formato inválido.",
  unknown_selected_log_entry:
    "La selección incluye una entrada de log que ya no existe en logs.json.",
  invalid_review_json: "review.json no tiene el formato esperado.",
  unsupported_review_version: "La versión de review.json no está admitida.",
  invalid_review: "Las anotaciones de revisión no cumplen el contrato.",
  review_session_mismatch: "La revisión pertenece a otra sesión.",
  review_session_digest_mismatch: "La revisión no coincide con la sesión actual.",
  too_many_selected_screenshots:
    "Se seleccionaron más de 500 capturas; reduce la selección antes de exportar.",
  duplicate_selected_screenshot: "La selección contiene una captura duplicada.",
  unknown_selected_screenshot:
    "La selección incluye una captura que no existe en el catálogo de la sesión.",
  total_screenshot_bytes_exceeded:
    "Los PNG seleccionados superan el máximo agregado de 128 MiB.",
  invalid_png: "Uno de los PNG seleccionados no es un archivo PNG válido.",
  png_dimensions_mismatch:
    "Las dimensiones de un PNG seleccionado no coinciden con el catálogo de la sesión.",
  png_sha256_mismatch:
    "El SHA-256 de un PNG seleccionado no coincide con el catálogo de la sesión.",
  png_decode_limit_exceeded:
    "Un PNG seleccionado supera el límite de memoria de decodificación.",
  privacy_redaction_failed:
    "No se pudieron aplicar las regiones sensibles confirmadas. La exportación se bloqueó y no se incluyó el PNG original ni un paquete parcial.",
  invalid_output_parent: "El destino elegido no es una carpeta local válida.",
  output_already_exists:
    "Ya existe un paquete o ZIP con el nombre de esta sesión en el destino. Elige otro destino; no se sobrescribe nada.",
  output_inside_source: "El destino no puede estar dentro del origen del incidente.",
  serialization_error: "No se pudo preparar el contenido del paquete.",
  zip_limit_exceeded: "El paquete supera los límites del formato ZIP clásico.",
};

/** Selección opaca de carpeta devuelta por el selector nativo del anfitrión. */
export interface IncidentDestinationSelection {
  /** Identificador opaco de la carpeta elegida; nunca una ruta del sistema. */
  destinationId: string;
  /** Nombre visible opcional (sin separadores de ruta) para confirmar la elección. */
  displayName?: string;
}

/** Regiones sensibles confirmadas para una captura seleccionada. */
export interface IncidentScreenshotPrivacyRegions {
  /** ID de la captura seleccionada del catálogo. */
  screenshot_id: string;
  /** Rectángulos en píxeles con límites semiabiertos. */
  regions: PixelRegion[];
}

/** Solicitud de exportación equivalente a `IncidentExportRequest` de Rust. */
export interface IncidentExportRequest {
  /** IDs de capturas del catálogo seleccionados explícitamente, en orden de catálogo. */
  selected_screenshots: string[];
  /**
   * IDs opacos de entradas guardadas en logs.json seleccionadas explícitamente,
   * en el orden guardado. Vacío desactiva la exportación de logs.
   */
  selected_log_entries: string[];
  /**
   * Regiones sensibles confirmadas por captura seleccionada. Se omite cuando
   * no hay regiones para conservar la forma compatible anterior.
   */
  privacy_regions?: IncidentScreenshotPrivacyRegions[];
}

/** Metadatos de una captura validada incluida en el paquete. */
export interface IncidentExportedScreenshot {
  screenshot_id: string;
  package_path: string;
  width: number;
  height: number;
  sha256: string;
}

/** Metadatos de una entrada guardada incluida en el paquete. */
export interface IncidentExportedLogEntry {
  entry_id: string;
  at_ms: number;
  timestamp_utc: string;
  level: LogLevel;
  source_id: string;
  correlated_evidence_count: number;
}

/** Resultado equivalente a `IncidentExport` de Rust. */
export interface IncidentExportResult {
  /** Ruta local devuelta por el anfitrión; la interfaz no la muestra. */
  package_dir: string;
  package_dir_name: string;
  /** Token opaco del paquete exportado para el análisis; nunca es una ruta. */
  package_token: string;
  /** Ruta local del ZIP devuelta por el anfitrión; la interfaz no la muestra. */
  zip_path: string;
  zip_file_name: string;
  zip_sha256: string;
  session_id: string;
  contract_version: "0.2" | "0.3";
  selected_screenshots: IncidentExportedScreenshot[];
  /** Entradas guardadas seleccionadas efectivamente incluidas; vacío sin logs. */
  selected_log_entries: IncidentExportedLogEntry[];
}

/** Error estructural con campo y motivo estáticos (sin valores crudos). */
export class IncidentContractError extends Error {
  readonly field: string;
  readonly reason: string;

  constructor(field: string, reason: string) {
    super(field ? `${field}: ${reason}` : reason);
    this.name = "IncidentContractError";
    this.field = field;
    this.reason = reason;
  }
}

/** Error tipado que el anfitrión puede lanzar con un código de `IncidentError`. */
export class IncidentExportHostError extends Error {
  readonly code: IncidentErrorCode;

  constructor(code: IncidentErrorCode) {
    super(code);
    this.name = "IncidentExportHostError";
    this.code = code;
  }
}

type RecordLike = Record<string, unknown>;

function isRecord(value: unknown): value is RecordLike {
  return typeof value === "object" && value !== null && !Array.isArray(value);
}

function hasDefined(obj: RecordLike, key: string): boolean {
  return Object.prototype.hasOwnProperty.call(obj, key) && obj[key] !== undefined;
}

function joinPath(base: string, key: string): string {
  return base ? `${base}.${key}` : key;
}

function fail(field: string, reason: string): never {
  throw new IncidentContractError(field, reason);
}

function expectRecord(value: unknown, field: string): RecordLike {
  if (!isRecord(value)) fail(field || "resultado", "debe ser un objeto");
  return value;
}

function assertExactKeys(
  obj: RecordLike,
  field: string,
  required: readonly string[],
  optional: readonly string[] = [],
): void {
  for (const key of required) {
    if (!hasDefined(obj, key)) fail(joinPath(field, key), "campo obligatorio ausente");
  }
  const allowed = new Set<string>([...required, ...optional]);
  for (const key of Object.keys(obj)) {
    if (!allowed.has(key)) {
      fail(joinPath(field, key), "campo no permitido por el contrato");
    }
  }
}

function expectString(value: unknown, field: string): string {
  if (typeof value !== "string") fail(field, "debe ser texto");
  return value;
}

function expectNonEmptyStringNoControl(
  value: unknown,
  field: string,
  maxLength: number,
): string {
  const text = expectString(value, field);
  if (text.trim().length === 0) fail(field, "no puede estar vacío");
  if (text.length > maxLength) fail(field, `no puede superar ${maxLength} caracteres`);
  if (/[\u0000-\u001f\u007f-\u009f]/.test(text)) {
    fail(field, "no puede contener caracteres de control");
  }
  return text;
}

const IDENTIFIER_RE = /^[A-Za-z0-9][A-Za-z0-9._-]{0,63}$/;
const SHA256_RE = /^[0-9a-f]{64}$/;
const RESERVED_WINDOWS_NAME_RE = /^(?:CON|PRN|AUX|NUL|COM[1-9]|LPT[1-9])$/i;
const MAX_RELATIVE_PNG_PATH_CHARS = 240;
const MAX_PNG_SEGMENTS = 16;
const MAX_PNG_SEGMENT_CHARS = 80;

function expectIdentifier(value: unknown, field: string): string {
  const text = expectString(value, field);
  if (!IDENTIFIER_RE.test(text)) {
    fail(field, "no es un identificador válido del contrato");
  }
  return text;
}

function expectContractVersion(value: unknown, field: string): "0.2" | "0.3" {
  if (value !== "0.2" && value !== "0.3") {
    fail(field, 'debe ser "0.2" o "0.3"');
  }
  return value;
}

function expectSha256(value: unknown, field: string): string {
  const text = expectString(value, field);
  if (!SHA256_RE.test(text)) {
    fail(field, "debe ser un SHA-256 de 64 dígitos hexadecimales en minúscula");
  }
  return text;
}

function expectIntegerInRange(
  value: unknown,
  field: string,
  min: number,
  max: number,
): number {
  if (
    typeof value !== "number" ||
    !Number.isInteger(value) ||
    !Number.isSafeInteger(value) ||
    value < min ||
    value > max
  ) {
    fail(field, `debe ser un entero entre ${min} y ${max}`);
  }
  return value;
}

function expectRelativePngPath(value: unknown, field: string): string {
  const text = expectString(value, field);
  if (text.length === 0 || text.length > MAX_RELATIVE_PNG_PATH_CHARS) {
    fail(field, "ruta PNG relativa fuera de longitud");
  }
  if (!/^[\x20-\x7e]+$/.test(text)) fail(field, "la ruta PNG debe ser ASCII imprimible");
  if (text.startsWith("/")) fail(field, "la ruta PNG no puede ser absoluta");
  if (text.includes("\\")) fail(field, "la ruta PNG no puede contener barra invertida");
  if (text.includes(":")) fail(field, "la ruta PNG no puede contener dos puntos");
  if (text.includes("//")) fail(field, "la ruta PNG no puede contener segmentos vacíos");
  const segments = text.split("/");
  if (segments.length > MAX_PNG_SEGMENTS) {
    fail(field, "la ruta PNG tiene demasiados segmentos");
  }
  for (const segment of segments) {
    if (segment.length === 0) fail(field, "la ruta PNG no puede contener segmentos vacíos");
    if (segment.length > MAX_PNG_SEGMENT_CHARS) {
      fail(field, "un segmento de la ruta PNG es demasiado largo");
    }
    if (segment.startsWith(".") || segment.endsWith(".")) {
      fail(field, "un segmento de la ruta PNG no puede empezar ni terminar por punto");
    }
    if (!/^[A-Za-z0-9][A-Za-z0-9._-]*$/.test(segment)) {
      fail(field, "un segmento de la ruta PNG contiene caracteres no permitidos");
    }
    const stem = segment.split(".")[0];
    if (RESERVED_WINDOWS_NAME_RE.test(stem)) {
      fail(field, "la ruta PNG usa un nombre reservado de Windows");
    }
  }
  if (!text.endsWith(".png")) {
    fail(field, "la ruta PNG debe terminar exactamente en .png minúscula");
  }
  return text;
}

/** Valida y normaliza una selección opaca de destino nativo; `null` si no es válida. */
export function validateIncidentDestination(
  value: unknown,
): IncidentDestinationSelection | null {
  if (!isRecord(value)) return null;
  const allowed = new Set(["destinationId", "displayName"]);
  for (const key of Object.keys(value)) {
    if (!allowed.has(key)) return null;
  }
  if (typeof value.destinationId !== "string") return null;
  const destinationId = value.destinationId.trim();
  if (destinationId.length === 0 || destinationId.length > 256) return null;
  if (/[\u0000-\u001f\u007f-\u009f]/.test(destinationId)) return null;
  if (/[\\/:]/.test(destinationId)) return null;
  const selection: IncidentDestinationSelection = { destinationId };
  if (hasDefined(value, "displayName")) {
    if (typeof value.displayName !== "string") return null;
    const displayName = value.displayName.trim();
    if (displayName.length > 0) {
      if (displayName.length > 120) return null;
      if (/[\u0000-\u001f\u007f-\u009f]/.test(displayName)) return null;
      if (/[\\/:]/.test(displayName)) return null;
      selection.displayName = displayName;
    }
  }
  return selection;
}

const LOG_ENTRY_ID_RE = /^[A-Za-z0-9][A-Za-z0-9._-]{0,127}$/;
const LOG_SOURCE_ID_RE = /^source-\d{1,4}$/;
const UTC_TIMESTAMP_RE =
  /^(\d{4})-(\d{2})-(\d{2})T(\d{2}):(\d{2}):(\d{2})(?:\.(\d{1,9}))?Z$/;

function expectLogEntryId(value: unknown, field: string): string {
  const text = expectString(value, field);
  if (text.length > MAX_LOG_ENTRY_ID_CHARS || !LOG_ENTRY_ID_RE.test(text) || text.includes("..")) {
    fail(field, "no es un identificador opaco de entrada de log válido");
  }
  return text;
}

function expectLogLevel(value: unknown, field: string): LogLevel {
  if (typeof value !== "string" || !(LOG_LEVELS as readonly string[]).includes(value)) {
    fail(field, "nivel de log no permitido por el contrato");
  }
  return value as LogLevel;
}

function expectLogSourceId(value: unknown, field: string): string {
  const text = expectString(value, field);
  if (!LOG_SOURCE_ID_RE.test(text)) {
    fail(field, "fuente de log opaca no válida");
  }
  return text;
}

function expectUtcTimestamp(value: unknown, field: string): string {
  const text = expectString(value, field);
  const match = UTC_TIMESTAMP_RE.exec(text);
  if (!match) fail(field, "debe ser un instante UTC RFC 3339 canónico");
  const year = Number(match[1]);
  const month = Number(match[2]);
  const day = Number(match[3]);
  const hour = Number(match[4]);
  const minute = Number(match[5]);
  const second = Number(match[6]);
  const leap = year % 4 === 0 && (year % 100 !== 0 || year % 400 === 0);
  const monthDays = [
    31,
    leap ? 29 : 28,
    31,
    30,
    31,
    30,
    31,
    31,
    30,
    31,
    30,
    31,
  ];
  const maxDay = month >= 1 && month <= 12 ? monthDays[month - 1] : 0;
  if (
    day < 1 ||
    day > maxDay ||
    hour > 23 ||
    minute > 59 ||
    second > 59
  ) {
    fail(field, "debe ser un instante UTC RFC 3339 canónico");
  }
  return text;
}

/** Expectativa para contrastar el resultado con la sesión y selección explícita. */
export interface IncidentExportResultExpectation {
  session: Pick<ReviewableSession, "session_id" | "contract_version" | "screenshots">;
  selectedScreenshotIds: readonly string[];
  /**
   * Entradas guardadas seleccionadas explícitamente, en el orden guardado.
   * Si se omite se asume selección vacía (paquete sin logs).
   */
  selectedLogEntries?: readonly LogPreviewEntry[];
  /**
   * Regiones sensibles confirmadas para la exportación. Las capturas con
   * regiones no vacías deben devolver el SHA-256 del derivado censurado, nunca
   * el SHA-256 original del catálogo.
   */
  privacyRegions?: readonly IncidentScreenshotPrivacyRegions[];
}

/**
 * Valida el resultado devuelto por el anfitrión contra la forma real de
 * `IncidentExport` y, si se aporta, contra la sesión y selección explícita.
 */
export function validateIncidentExportResult(
  value: unknown,
  expected?: IncidentExportResultExpectation,
): IncidentExportResult {
  const root = expectRecord(value, "resultado");
  assertExactKeys(root, "resultado", [
    "package_dir",
    "package_dir_name",
    "package_token",
    "zip_path",
    "zip_file_name",
    "zip_sha256",
    "session_id",
    "contract_version",
    "selected_screenshots",
    "selected_log_entries",
  ]);

  const package_dir = expectNonEmptyStringNoControl(root.package_dir, "package_dir", 4096);
  const zip_path = expectNonEmptyStringNoControl(root.zip_path, "zip_path", 4096);
  const package_token = expectNonEmptyStringNoControl(
    root.package_token,
    "package_token",
    120,
  );
  if (
    !/^[A-Za-z0-9][A-Za-z0-9._-]*$/.test(package_token) ||
    package_token.includes("..")
  ) {
    fail("package_token", "debe ser un token opaco sin rutas");
  }
  const package_dir_name = expectString(root.package_dir_name, "package_dir_name");
  const zip_file_name = expectString(root.zip_file_name, "zip_file_name");
  const zip_sha256 = expectSha256(root.zip_sha256, "zip_sha256");
  const session_id = expectIdentifier(root.session_id, "session_id");
  const contract_version = expectContractVersion(root.contract_version, "contract_version");

  if (package_dir_name !== `${INCIDENT_PACKAGE_PREFIX}${session_id}`) {
    fail("package_dir_name", "debe derivarse del identificador de sesión");
  }
  if (zip_file_name !== `${package_dir_name}${INCIDENT_ZIP_SUFFIX}`) {
    fail("zip_file_name", "debe ser el ZIP del paquete");
  }

  if (!Array.isArray(root.selected_screenshots)) {
    fail("selected_screenshots", "debe ser una lista");
  }
  if (root.selected_screenshots.length > MAX_SELECTED_SCREENSHOTS) {
    fail(
      "selected_screenshots",
      `no puede superar ${MAX_SELECTED_SCREENSHOTS} capturas`,
    );
  }
  const seenIds = new Set<string>();
  const selected_screenshots: IncidentExportedScreenshot[] = [];
  for (let index = 0; index < root.selected_screenshots.length; index += 1) {
    const path = `selected_screenshots[${index}]`;
    const item = expectRecord(root.selected_screenshots[index], path);
    assertExactKeys(item, path, [
      "screenshot_id",
      "package_path",
      "width",
      "height",
      "sha256",
    ]);
    const screenshot_id = expectIdentifier(item.screenshot_id, `${path}.screenshot_id`);
    if (seenIds.has(screenshot_id)) {
      fail(`${path}.screenshot_id`, "identificador de captura duplicado");
    }
    seenIds.add(screenshot_id);
    selected_screenshots.push({
      screenshot_id,
      package_path: expectRelativePngPath(item.package_path, `${path}.package_path`),
      width: expectIntegerInRange(item.width, `${path}.width`, 1, 32_768),
      height: expectIntegerInRange(item.height, `${path}.height`, 1, 32_768),
      sha256: expectSha256(item.sha256, `${path}.sha256`),
    });
  }

  if (!Array.isArray(root.selected_log_entries)) {
    fail("selected_log_entries", "debe ser una lista");
  }
  if (root.selected_log_entries.length > MAX_SELECTED_LOG_ENTRIES) {
    fail(
      "selected_log_entries",
      `no puede superar ${MAX_SELECTED_LOG_ENTRIES} entradas`,
    );
  }
  const seenLogIds = new Set<string>();
  const selected_log_entries: IncidentExportedLogEntry[] = [];
  for (let index = 0; index < root.selected_log_entries.length; index += 1) {
    const path = `selected_log_entries[${index}]`;
    const item = expectRecord(root.selected_log_entries[index], path);
    assertExactKeys(item, path, [
      "entry_id",
      "at_ms",
      "timestamp_utc",
      "level",
      "source_id",
      "correlated_evidence_count",
    ]);
    const entry_id = expectLogEntryId(item.entry_id, `${path}.entry_id`);
    if (seenLogIds.has(entry_id)) {
      fail(`${path}.entry_id`, "identificador de entrada de log duplicado");
    }
    seenLogIds.add(entry_id);
    selected_log_entries.push({
      entry_id,
      at_ms: expectIntegerInRange(
        item.at_ms,
        `${path}.at_ms`,
        0,
        Number.MAX_SAFE_INTEGER,
      ),
      timestamp_utc: expectUtcTimestamp(item.timestamp_utc, `${path}.timestamp_utc`),
      level: expectLogLevel(item.level, `${path}.level`),
      source_id: expectLogSourceId(item.source_id, `${path}.source_id`),
      correlated_evidence_count: expectIntegerInRange(
        item.correlated_evidence_count,
        `${path}.correlated_evidence_count`,
        0,
        MAX_SELECTED_LOG_ENTRIES,
      ),
    });
  }

  if (expected) {
    if (session_id !== expected.session.session_id) {
      fail("session_id", "no coincide con la sesión revisada");
    }
    if (contract_version !== expected.session.contract_version) {
      fail("contract_version", "no coincide con la sesión revisada");
    }
    if (expected.selectedScreenshotIds.length > MAX_SELECTED_SCREENSHOTS) {
      fail(
        "selectedScreenshotIds",
        `no puede superar ${MAX_SELECTED_SCREENSHOTS} capturas`,
      );
    }
    const selectedSet = new Set<string>();
    for (let index = 0; index < expected.selectedScreenshotIds.length; index += 1) {
      const id = expected.selectedScreenshotIds[index];
      if (typeof id !== "string" || !IDENTIFIER_RE.test(id)) {
        fail(`selectedScreenshotIds[${index}]`, "identificador de captura no válido");
      }
      if (selectedSet.has(id)) {
        fail(`selectedScreenshotIds[${index}]`, "identificador de captura duplicado");
      }
      if (!expected.session.screenshots.some((screenshot) => screenshot.id === id)) {
        fail(`selectedScreenshotIds[${index}]`, "captura inexistente en el catálogo");
      }
      selectedSet.add(id);
    }
    const redactedIds = new Set<string>();
    for (let index = 0; index < (expected.privacyRegions ?? []).length; index += 1) {
      const entry = expected.privacyRegions![index];
      const path = `privacyRegions[${index}]`;
      if (!entry || typeof entry !== "object") {
        fail(path, "entrada de regiones sensibles inválida");
      }
      const screenshotId = expectIdentifier(entry.screenshot_id, `${path}.screenshot_id`);
      if (!selectedSet.has(screenshotId)) {
        fail(`${path}.screenshot_id`, "referencia una captura no seleccionada");
      }
      if (!Array.isArray(entry.regions)) {
        fail(`${path}.regions`, "debe ser una lista de regiones");
      }
      for (let regionIndex = 0; regionIndex < entry.regions.length; regionIndex += 1) {
        const region = entry.regions[regionIndex];
        if (
          !region ||
          !Number.isInteger(region.x) ||
          !Number.isInteger(region.y) ||
          !Number.isInteger(region.width) ||
          !Number.isInteger(region.height) ||
          region.width < 1 ||
          region.height < 1
        ) {
          fail(`${path}.regions[${regionIndex}]`, "región sensible inválida");
        }
      }
      if (entry.regions.length > 0) redactedIds.add(screenshotId);
    }

    const catalogSelection = expected.session.screenshots.filter((screenshot) =>
      selectedSet.has(screenshot.id),
    );
    if (selected_screenshots.length !== catalogSelection.length) {
      fail("selected_screenshots", "no coincide con la selección explícita");
    }
    for (let index = 0; index < catalogSelection.length; index += 1) {
      const catalogShot = catalogSelection[index];
      const exported = selected_screenshots[index];
      const path = `selected_screenshots[${index}]`;
      if (exported.screenshot_id !== catalogShot.id) {
        fail(`${path}.screenshot_id`, "debe seguir el orden del catálogo");
      }
      if (exported.package_path !== catalogShot.path) {
        fail(`${path}.package_path`, "debe coincidir con la ruta relativa del catálogo");
      }
      if (catalogShot.width !== undefined && exported.width !== catalogShot.width) {
        fail(`${path}.width`, "no coincide con las dimensiones del catálogo");
      }
      if (catalogShot.height !== undefined && exported.height !== catalogShot.height) {
        fail(`${path}.height`, "no coincide con las dimensiones del catálogo");
      }
      if (redactedIds.has(catalogShot.id)) {
        if (
          catalogShot.sha256 !== undefined &&
          exported.sha256 === catalogShot.sha256
        ) {
          fail(
            `${path}.sha256`,
            "no puede ser el SHA-256 original cuando hay regiones sensibles confirmadas",
          );
        }
      } else if (catalogShot.sha256 !== undefined && exported.sha256 !== catalogShot.sha256) {
        fail(`${path}.sha256`, "no coincide con el SHA-256 del catálogo");
      }
    }

    const expectedLogs = expected.selectedLogEntries ?? [];
    if (expectedLogs.length > MAX_SELECTED_LOG_ENTRIES) {
      fail(
        "selectedLogEntries",
        `no puede superar ${MAX_SELECTED_LOG_ENTRIES} entradas`,
      );
    }
    const expectedLogIds = new Set<string>();
    for (let index = 0; index < expectedLogs.length; index += 1) {
      const expectedLog = expectedLogs[index];
      if (!expectedLog || !Array.isArray(expectedLog.correlated_evidence)) {
        fail(`selectedLogEntries[${index}]`, "entrada guardada esperada inválida");
      }
      const id = expectLogEntryId(
        expectedLog.entry_id,
        `selectedLogEntries[${index}].entry_id`,
      );
      if (expectedLogIds.has(id)) {
        fail(`selectedLogEntries[${index}].entry_id`, "identificador de log duplicado");
      }
      expectedLogIds.add(id);
    }
    if (selected_log_entries.length !== expectedLogs.length) {
      fail("selected_log_entries", "no coincide con la selección explícita de logs");
    }
    for (let index = 0; index < expectedLogs.length; index += 1) {
      const expectedLog = expectedLogs[index];
      const exported = selected_log_entries[index];
      const path = `selected_log_entries[${index}]`;
      if (exported.entry_id !== expectedLog.entry_id) {
        fail(`${path}.entry_id`, "debe seguir el orden guardado de las entradas");
      }
      if (exported.at_ms !== expectedLog.at_ms) {
        fail(`${path}.at_ms`, "no coincide con la entrada guardada");
      }
      if (exported.timestamp_utc !== expectedLog.timestamp_utc) {
        fail(`${path}.timestamp_utc`, "no coincide con la entrada guardada");
      }
      if (exported.level !== expectedLog.level) {
        fail(`${path}.level`, "no coincide con la entrada guardada");
      }
      if (exported.source_id !== expectedLog.source_id) {
        fail(`${path}.source_id`, "no coincide con la fuente guardada");
      }
      if (exported.correlated_evidence_count !== expectedLog.correlated_evidence.length) {
        fail(
          `${path}.correlated_evidence_count`,
          "no coincide con la evidencia correlacionada guardada",
        );
      }
    }
  }

  return {
    package_dir,
    package_dir_name,
    package_token,
    zip_path,
    zip_file_name,
    zip_sha256,
    session_id,
    contract_version,
    selected_screenshots,
    selected_log_entries,
  };
}

/** Extrae un código de error estático si el valor lo declara. */
export function extractIncidentErrorCode(error: unknown): IncidentErrorCode | null {
  if (typeof error !== "object" || error === null) return null;
  const code = (error as { code?: unknown }).code;
  if (
    typeof code === "string" &&
    (INCIDENT_ERROR_CODES as readonly string[]).includes(code)
  ) {
    return code as IncidentErrorCode;
  }
  return null;
}

/**
 * Traduce un error del anfitrión a copy en español usando solo códigos
 * estáticos; nunca muestra mensajes crudos que pudieran incluir rutas o datos.
 */
export function describeIncidentExportError(error: unknown, fallback: string): string {
  const code = extractIncidentErrorCode(error);
  return code ? INCIDENT_ERROR_MESSAGES[code] : fallback;
}
