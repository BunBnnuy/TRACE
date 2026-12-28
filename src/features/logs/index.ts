/**
 * Punto de entrada público de `src/features/logs/`.
 *
 * Componente React reutilizable para revisar una `LogPreview` generada por
 * `trace-logs` antes de adjuntar entradas a la evidencia. No importa App,
 * Tauri ni el backend: el anfitrión aporta los callbacks de selector nativo,
 * vista previa, selección explícita y adjunto.
 */

export { LogPreviewReview } from "./LogPreviewReview";
export { SavedLogEntries } from "./SavedLogEntries";
export type {
  AttachLogEntriesHandler,
  DiscardLogPreviewHandler,
  DiscardLogSourcesHandler,
  LogPreviewQuery,
  LogPreviewReviewProps,
  LogSelectedEntries,
  LogSelectionChangeHandler,
  LogSourceSelection,
  PreviewApplicationLogsResult,
  RequestLogPreviewHandler,
  RequestLogSourcesHandler,
  SavedApplicationLogs,
} from "./integration";
export type { SavedLogEntriesProps } from "./SavedLogEntries";

export {
  DEFAULT_MAX_BYTES_PER_FILE,
  DEFAULT_MAX_ENTRIES,
  DEFAULT_MAX_LINE_BYTES,
  DEFAULT_MAX_MESSAGE_CHARS,
  DEFAULT_MAX_SOURCES,
  DEFAULT_MAX_TOTAL_BYTES,
  DEFAULT_PROXIMITY_WINDOW_MS,
  EVIDENCE_EVENT_KINDS,
  EVIDENCE_MATCH_KINDS,
  HARD_MAX_BYTES_PER_FILE,
  HARD_MAX_ENTRIES,
  HARD_MAX_EVIDENCE_EVENTS,
  HARD_MAX_LINE_BYTES,
  HARD_MAX_MESSAGE_CHARS,
  HARD_MAX_PROXIMITY_WINDOW_MS,
  HARD_MAX_SOURCES,
  HARD_MAX_TOTAL_BYTES,
  LOGS_CONTRACT_VERSION,
  LOG_LEVELS,
  MAX_EVIDENCE_LABEL_CHARS,
  MAX_OMISSION_DETAILS,
  MAX_PROXIMITY_CANDIDATES_PER_ENTRY,
  MAX_SESSION_ID_CHARS,
  MIN_PROXIMITY_WINDOW_MS,
  OMISSION_REASONS,
  SOURCE_FORMATS,
  LogPreviewContractError,
  isLogLevel,
  isProximityWindowMs,
  parseLogPreview,
  validateAppliedLogPolicy,
  validateLogPreview,
  validateLogPreviewEntry,
} from "./contract";
export type {
  AppliedLogPolicy,
  CorrelatedEvidenceEvent,
  EvidenceEventKind,
  EvidenceMatchKind,
  LogFilters,
  LogLevel,
  LogLimits,
  LogPreview,
  LogPreviewEntry,
  LogsContractVersion,
  OmissionCount,
  OmissionDetail,
  OmissionReason,
  OmissionReport,
  PreviewSession,
  PreviewSummary,
  SourceFormat,
  SourceStatus,
  SourceSummary,
  Uncertainty,
  UncertaintyKind,
} from "./contract";

export {
  EVIDENCE_KIND_LABELS,
  EVIDENCE_MATCH_LABELS,
  LOG_LEVEL_LABELS,
  OMISSION_REASON_LABELS,
  SOURCE_FORMAT_LABELS,
  UNCERTAINTY_KIND_LABELS,
  describeDelta,
  describeOperationError,
  describeUncertainty,
  formatBytes,
  formatDurationMs,
  formatSignedDelta,
  formatUtcOffset,
} from "./format";

export {
  collectSourceOptions,
  createLogPreviewQuery,
  createLogSelectionSnapshot,
  filterLogEntries,
  isOpaqueLogId,
  logPreviewSignature,
  logSelectionSignature,
  parseProximityWindowMs,
  previewMatchesRequest,
  validateLogSourceSelection,
} from "./reviewModel";
export type { LogEntryFilter, LogSourceOption, ProximityParseResult } from "./reviewModel";
