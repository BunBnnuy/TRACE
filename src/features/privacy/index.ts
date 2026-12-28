/**
 * Punto de entrada público de `src/features/privacy/`.
 *
 * Editor React reutilizable para marcar regiones sensibles de una captura
 * antes de compartirla. No importa App, Tauri ni el backend: la captura, las
 * sugerencias UIA y el callback de confirmación los aporta el anfitrión.
 */

export { PrivacyRegionsEditor } from "./PrivacyRegionsEditor";
export type {
  ConfirmPrivacyRegionsHandler,
  PrivacyEditorSnapshot,
  PrivacyEditorStateHandler,
  PrivacyRegionsEditorProps,
} from "./integration";

export {
  MAX_IMAGE_DIMENSION,
  MAX_IMAGE_URL_CHARS,
  MAX_REGIONS,
  MAX_SCREENSHOT_ID_CHARS,
  MAX_SUGGESTION_LABEL_CHARS,
  PrivacyContractError,
  clampRectOutward,
  clientToImagePoint,
  createRegionConfirmation,
  imageRectFromPoints,
  isPixelRegionInsideImage,
  isValidImageUrl,
  isValidScreenshotId,
  normalizePrivacySuggestions,
  pixelRectsEqual,
  validatePrivacyScreenshot,
} from "./contract";
export type {
  ImagePoint,
  NormalizedPrivacySuggestion,
  PixelRegion,
  PrivacyRegionConfirmation,
  PrivacyScreenshot,
  PrivacySuggestedRegion,
  StageMetrics,
} from "./contract";

export {
  PRIVACY_CONFIRM_ERROR_MESSAGE,
  PRIVACY_LIMIT_MESSAGE,
  formatDimensions,
  formatIgnoredSuggestions,
  formatRegionCount,
  formatRegionOrdinal,
  formatRegionSummary,
  formatRegionsWord,
  formatSuggestionsWord,
} from "./format";

export {
  canAddRegions,
  createCenteredRegion,
  moveRegionRect,
  resizeRegionRect,
  screenshotIdentity,
  updateRegionField,
} from "./model";
export type { RegionField } from "./model";
