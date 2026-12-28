/**
 * Punto de entrada público de `src/features/review/` para la integración de la
 * siguiente fase. No importa App, Tauri ni el backend: el anfitrión aporta la
 * sesión v0.2, el cargador de capturas por ID y el callback de persistencia.
 */

export { SessionReview } from "./SessionReview";
export type {
  PersistReviewHandler,
  ReviewImageResource,
  ScreenshotImageLoader,
  SessionReviewProps,
} from "./integration";

export {
  AFTER_CAPTURE_STATUSES,
  CLICK_HITS,
  CONTRACT_LONG_TEXT_MAX_CHARS,
  INTERACTION_CONTRACT_VERSION,
  LOG_LEVELS,
  MARKER_KINDS,
  MAX_EVENTS,
  MAX_IMAGE_DIMENSION,
  MAX_SCREENSHOTS,
  MAX_UI_NODES,
  POINTER_BUTTONS,
  ReviewContractError,
  parseInteractionSessionV02,
  validateInteractionSessionV02,
} from "./contract";
export type {
  AfterCaptureInfo,
  AfterCaptureStatus,
  CapturePolicy,
  ClickEvent,
  ClickHit,
  InteractionEventKind,
  InteractionPolicy,
  InteractionSessionV02,
  InteractionTimelineEvent,
  LogLevel,
  MarkerEvent,
  MarkerKind,
  PointerButton,
  ScreenshotEvent,
  ScreenshotReference,
  TargetApplication,
  WindowsEnvironment,
} from "./contract";

export {
  REVIEW_BUG_NOTE_MAX_CHARS,
  REVIEW_TEXT_MAX_CHARS,
  copyReviewDraft,
  countReviewChars,
  createEmptyReviewDraft,
  markEventAsBug,
  normalizeReviewDraft,
  reviewDraftSignature,
  sanitizeReviewNoteInput,
  sanitizeReviewTextInput,
  setBugMarkerNote,
  unmarkEventAsBug,
} from "./reviewDraft";
export type { ReviewBugMarker, SessionReviewDraft } from "./reviewDraft";
