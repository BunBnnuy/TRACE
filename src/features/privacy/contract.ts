/**
 * Contrato local de la vista previa de regiones sensibles de TRACE.
 *
 * Sigue la convención de `crates/trace-privacy`: origen en la esquina
 * superior izquierda, coordenadas en píxeles de la imagen y límites
 * semiabiertos `[x, x + width) × [y, y + height)`. El componente no usa
 * Tauri, red ni almacenamiento del navegador: el anfitrión aporta una captura
 * con su URL ya resuelta y, opcionalmente, rectángulos sugeridos de controles
 * UIA en píxeles relativos a la imagen.
 */

/** Réplica de `limits::MAX_REGIONS` de `crates/trace-privacy/src/limits.rs`. */
export const MAX_REGIONS = 1024;
/** Réplica de `limits::MAX_IMAGE_DIMENSION` de `crates/trace-privacy/src/limits.rs`. */
export const MAX_IMAGE_DIMENSION = 32_768;
export const MAX_SCREENSHOT_ID_CHARS = 64;
/** Admite una data URL base64 de un PNG del tamaño máximo (32 MiB). */
export const MAX_IMAGE_URL_CHARS = 4 * Math.ceil((32 * 1024 * 1024) / 3) + 1024;
export const MAX_SUGGESTION_LABEL_CHARS = 80;

/** Rectángulo en píxeles de la imagen con origen arriba a la izquierda. */
export interface PixelRegion {
  x: number;
  y: number;
  width: number;
  height: number;
}

/** Captura entregada por el anfitrión con la URL de imagen ya resuelta. */
export interface PrivacyScreenshot {
  id: string;
  imageUrl: string;
  width: number;
  height: number;
}

/** Rectángulo sugerido de un control UIA en píxeles relativos a la imagen. */
export interface PrivacySuggestedRegion extends PixelRegion {
  /** Identificador opcional del control; solo se usa como pista visual. */
  id?: string;
  /** Etiqueta opcional para mostrar junto a la sugerencia. */
  label?: string;
}

/** Sugerencia normalizada, redondeada hacia fuera y recortada a la imagen. */
export interface NormalizedPrivacySuggestion {
  key: string;
  label: string | null;
  rect: PixelRegion;
  sourceIndex: number;
}

/** Datos que recibe el callback de confirmación, siempre en píxeles. */
export interface PrivacyRegionConfirmation {
  screenshotId: string;
  imageWidth: number;
  imageHeight: number;
  regions: PixelRegion[];
}

/** Métricas de pantalla del lienzo escalado (equivalente reducido de DOMRect). */
export interface StageMetrics {
  left: number;
  top: number;
  width: number;
  height: number;
}

/** Punto en coordenadas de imagen (píxeles, posiblemente fraccionarios). */
export interface ImagePoint {
  x: number;
  y: number;
}

/** Error estructural con ruta y motivo estáticos; nunca repite valores crudos. */
export class PrivacyContractError extends Error {
  readonly path: string;
  readonly reason: string;

  constructor(path: string, reason: string) {
    super(path ? `${path}: ${reason}` : reason);
    this.name = "PrivacyContractError";
    this.path = path;
    this.reason = reason;
  }
}

function clampNumber(value: number, min: number, max: number): number {
  return Math.min(Math.max(value, min), max);
}

function isFiniteNumber(value: unknown): value is number {
  return typeof value === "number" && Number.isFinite(value);
}

export function isValidScreenshotId(value: string): boolean {
  return (
    value.length > 0 &&
    value.length <= MAX_SCREENSHOT_ID_CHARS &&
    /^[A-Za-z0-9][A-Za-z0-9._-]*$/.test(value)
  );
}

export function isValidImageUrl(value: string): boolean {
  return (
    value.length > 0 &&
    value.length <= MAX_IMAGE_URL_CHARS &&
    value.trim().length > 0 &&
    !/[\u0000-\u001f\u007f]/.test(value)
  );
}

/** Valida la captura del anfitrión y devuelve solo los campos conocidos. */
export function validatePrivacyScreenshot(value: unknown): PrivacyScreenshot {
  if (typeof value !== "object" || value === null || Array.isArray(value)) {
    throw new PrivacyContractError(
      "screenshot",
      "debe ser un objeto con id, imageUrl, width y height",
    );
  }
  const record = value as Record<string, unknown>;
  const id = record.id;
  if (typeof id !== "string" || !isValidScreenshotId(id)) {
    throw new PrivacyContractError(
      "screenshot.id",
      "no es un identificador de captura válido",
    );
  }
  const imageUrl = record.imageUrl;
  if (typeof imageUrl !== "string" || !isValidImageUrl(imageUrl)) {
    throw new PrivacyContractError(
      "screenshot.imageUrl",
      "debe ser una URL de imagen no vacía",
    );
  }
  const width = record.width;
  if (
    typeof width !== "number" ||
    !Number.isInteger(width) ||
    width < 1 ||
    width > MAX_IMAGE_DIMENSION
  ) {
    throw new PrivacyContractError(
      "screenshot.width",
      `debe ser un entero entre 1 y ${MAX_IMAGE_DIMENSION}`,
    );
  }
  const height = record.height;
  if (
    typeof height !== "number" ||
    !Number.isInteger(height) ||
    height < 1 ||
    height > MAX_IMAGE_DIMENSION
  ) {
    throw new PrivacyContractError(
      "screenshot.height",
      `debe ser un entero entre 1 y ${MAX_IMAGE_DIMENSION}`,
    );
  }
  return { id, imageUrl, width, height };
}

function sanitizeSuggestionLabel(value: string): string | null {
  const cleaned = value
    .replace(/[\u0000-\u001f\u007f-\u009f]/g, " ")
    .replace(/\s+/g, " ")
    .trim();
  if (cleaned.length === 0) return null;
  const chars = Array.from(cleaned);
  if (chars.length <= MAX_SUGGESTION_LABEL_CHARS) return cleaned;
  return `${chars.slice(0, MAX_SUGGESTION_LABEL_CHARS - 1).join("")}…`;
}

/**
 * Redondea un rectángulo hacia fuera (`floor` en bordes izquierdo/superior y
 * `ceil` en derecho/inferior) y lo recorta a la imagen. Devuelve `null` si no
 * queda ningún píxel cubierto.
 */
export function clampRectOutward(
  x: number,
  y: number,
  width: number,
  height: number,
  imageWidth: number,
  imageHeight: number,
): PixelRegion | null {
  if (
    !isFiniteNumber(x) ||
    !isFiniteNumber(y) ||
    !isFiniteNumber(width) ||
    !isFiniteNumber(height) ||
    !isFiniteNumber(imageWidth) ||
    !isFiniteNumber(imageHeight) ||
    width <= 0 ||
    height <= 0 ||
    imageWidth <= 0 ||
    imageHeight <= 0
  ) {
    return null;
  }
  const rawRight = x + width;
  const rawBottom = y + height;
  if (!Number.isFinite(rawRight) || !Number.isFinite(rawBottom)) return null;
  const left = clampNumber(Math.floor(x), 0, imageWidth);
  const top = clampNumber(Math.floor(y), 0, imageHeight);
  const right = clampNumber(Math.ceil(rawRight), 0, imageWidth);
  const bottom = clampNumber(Math.ceil(rawBottom), 0, imageHeight);
  if (right <= left || bottom <= top) return null;
  return { x: left, y: top, width: right - left, height: bottom - top };
}

/**
 * Normaliza los rectángulos sugeridos por el anfitrión: exige números
 * finitos con ancho y alto positivos, redondea hacia fuera y recorta a la
 * imagen. Las entradas inválidas se cuentan en `ignored` y se descartan.
 */
export function normalizePrivacySuggestions(
  value: unknown,
  imageWidth: number,
  imageHeight: number,
): { suggestions: NormalizedPrivacySuggestion[]; ignored: number } {
  if (value === undefined) return { suggestions: [], ignored: 0 };
  if (!Array.isArray(value)) {
    throw new PrivacyContractError("suggestions", "debe ser una lista");
  }
  const suggestions: NormalizedPrivacySuggestion[] = [];
  let ignored = 0;
  for (let index = 0; index < value.length; index += 1) {
    const item: unknown = value[index];
    if (typeof item !== "object" || item === null || Array.isArray(item)) {
      ignored += 1;
      continue;
    }
    const record = item as Record<string, unknown>;
    const { x, y, width, height } = record;
    if (
      typeof x !== "number" ||
      typeof y !== "number" ||
      typeof width !== "number" ||
      typeof height !== "number" ||
      !Number.isFinite(x) ||
      !Number.isFinite(y) ||
      !Number.isFinite(width) ||
      !Number.isFinite(height) ||
      width <= 0 ||
      height <= 0
    ) {
      ignored += 1;
      continue;
    }
    const clipped = clampRectOutward(x, y, width, height, imageWidth, imageHeight);
    if (!clipped) {
      ignored += 1;
      continue;
    }
    suggestions.push({
      key: `suggestion-${index}`,
      label: typeof record.label === "string" ? sanitizeSuggestionLabel(record.label) : null,
      rect: clipped,
      sourceIndex: index,
    });
  }
  return { suggestions, ignored };
}

/** Convierte coordenadas de pantalla a píxeles de la imagen, recortando. */
export function clientToImagePoint(
  clientX: number,
  clientY: number,
  stage: StageMetrics,
  imageWidth: number,
  imageHeight: number,
): ImagePoint {
  if (
    stage.width <= 0 ||
    stage.height <= 0 ||
    !Number.isFinite(stage.width) ||
    !Number.isFinite(stage.height)
  ) {
    return { x: 0, y: 0 };
  }
  const rawX = ((clientX - stage.left) / stage.width) * imageWidth;
  const rawY = ((clientY - stage.top) / stage.height) * imageHeight;
  return {
    x: clampNumber(rawX, 0, imageWidth),
    y: clampNumber(rawY, 0, imageHeight),
  };
}

/**
 * Construye un rectángulo en píxeles a partir de dos puntos de imagen:
 * redondea hacia fuera y recorta a `[0, imageWidth] × [0, imageHeight]`.
 */
export function imageRectFromPoints(
  start: ImagePoint,
  end: ImagePoint,
  imageWidth: number,
  imageHeight: number,
): PixelRegion | null {
  if (
    !isFiniteNumber(start.x) ||
    !isFiniteNumber(start.y) ||
    !isFiniteNumber(end.x) ||
    !isFiniteNumber(end.y) ||
    !isFiniteNumber(imageWidth) ||
    !isFiniteNumber(imageHeight) ||
    imageWidth <= 0 ||
    imageHeight <= 0
  ) {
    return null;
  }
  const left = clampNumber(Math.floor(Math.min(start.x, end.x)), 0, imageWidth);
  const top = clampNumber(Math.floor(Math.min(start.y, end.y)), 0, imageHeight);
  const right = clampNumber(Math.ceil(Math.max(start.x, end.x)), 0, imageWidth);
  const bottom = clampNumber(Math.ceil(Math.max(start.y, end.y)), 0, imageHeight);
  if (right <= left || bottom <= top) return null;
  return { x: left, y: top, width: right - left, height: bottom - top };
}

export function pixelRectsEqual(a: PixelRegion, b: PixelRegion): boolean {
  return (
    a.x === b.x && a.y === b.y && a.width === b.width && a.height === b.height
  );
}

export function isPixelRegionInsideImage(
  rect: PixelRegion,
  imageWidth: number,
  imageHeight: number,
): boolean {
  return (
    Number.isInteger(rect.x) &&
    Number.isInteger(rect.y) &&
    Number.isInteger(rect.width) &&
    Number.isInteger(rect.height) &&
    rect.x >= 0 &&
    rect.y >= 0 &&
    rect.width >= 1 &&
    rect.height >= 1 &&
    rect.x + rect.width <= imageWidth &&
    rect.y + rect.height <= imageHeight
  );
}

/** Copia las regiones en el orden actual para entregarlas al anfitrión. */
export function createRegionConfirmation(
  screenshot: PrivacyScreenshot,
  regions: readonly PixelRegion[],
): PrivacyRegionConfirmation {
  return {
    screenshotId: screenshot.id,
    imageWidth: screenshot.width,
    imageHeight: screenshot.height,
    regions: regions.map((region) => ({
      x: region.x,
      y: region.y,
      width: region.width,
      height: region.height,
    })),
  };
}
