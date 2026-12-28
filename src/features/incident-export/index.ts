/**
 * Punto de entrada público de `src/features/incident-export/`.
 *
 * Componente React reutilizable para preparar y exportar un paquete de
 * incidente TRACE desde la revisión. No importa App, Tauri ni el backend: el
 * anfitrión aporta la sesión revisada, la revisión guardada, las miniaturas
 * por ID, el selector nativo de destino y el callback tipado de exportación.
 */

export { IncidentExport } from "./IncidentExport";
export type {
  ChooseIncidentDestinationHandler,
  ExportIncidentHandler,
  IncidentExportProps,
  IncidentExportSelection,
  IncidentExportSelectionHandler,
  IncidentExportSubmission,
  IncidentPrivacyScreenshot,
  IncidentPrivacyScreenshotLoader,
  IncidentThumbnailLoader,
} from "./integration";
export { copyIncidentExportSelection } from "./integration";

export {
  AGENT_INSTRUCTIONS_FILE,
  BUG_REPORT_FILE,
  FILTERED_LOGS_FILE,
  INCIDENT_ERROR_CODES,
  INCIDENT_ERROR_MESSAGES,
  INCIDENT_PACKAGE_PREFIX,
  INCIDENT_ZIP_SUFFIX,
  LOG_REFERENCES_FILE,
  MANIFEST_FILE,
  MANIFEST_SCHEMA,
  MANIFEST_VERSION,
  MAX_DECODED_PNG_BYTES,
  MAX_LOG_ENTRY_ID_CHARS,
  MAX_REVIEW_JSON_BYTES,
  MAX_REVIEW_MARKERS,
  MAX_SCREENSHOT_BYTES,
  MAX_SELECTED_LOG_ENTRIES,
  MAX_SELECTED_SCREENSHOTS,
  MAX_SESSION_JSON_BYTES,
  MAX_TOTAL_SCREENSHOT_BYTES,
  PACKAGE_SCHEMA,
  REPRODUCTION_FILE,
  REVIEW_BUG_NOTE_MAX_CHARS,
  REVIEW_VERSION,
  STEPS_FILE,
  STEPS_SCHEMA,
  STEPS_SCHEMA_VERSION,
  IncidentContractError,
  IncidentExportHostError,
  describeIncidentExportError,
  extractIncidentErrorCode,
  validateIncidentDestination,
  validateIncidentExportResult,
} from "./contract";
export type {
  IncidentDestinationSelection,
  IncidentErrorCode,
  IncidentExportRequest,
  IncidentExportResult,
  IncidentExportResultExpectation,
  IncidentExportedLogEntry,
  IncidentExportedScreenshot,
  IncidentScreenshotPrivacyRegions,
} from "./contract";

export {
  INCIDENT_FIXED_DOCUMENTS,
  incidentSessionIdentity,
  normalizeIncidentReview,
  normalizeIncidentSavedLogs,
  orderedSelectedLogEntries,
  orderedSelectedLogEntryIds,
  orderedSelectedScreenshotIds,
  summarizeIncidentReview,
} from "./model";
export type {
  IncidentDocumentInfo,
  IncidentReviewSummary,
  NormalizedIncidentReview,
  NormalizedIncidentSavedLogs,
} from "./model";
