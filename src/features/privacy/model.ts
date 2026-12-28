import {
  MAX_REGIONS,
  type PixelRegion,
  type PrivacyScreenshot,
} from "./contract";

export type RegionField = "x" | "y" | "width" | "height";

function clampNumber(value: number, min: number, max: number): number {
  return Math.min(Math.max(value, min), max);
}

/** Firma estable de la captura: si cambia, el espacio de trabajo se remonta. */
export function screenshotIdentity(screenshot: PrivacyScreenshot): string {
  return JSON.stringify([
    screenshot.id,
    screenshot.imageUrl,
    screenshot.width,
    screenshot.height,
  ]);
}

/** Región inicial centrada, de un cuarto del ancho y alto (mínimo 1×1 px). */
export function createCenteredRegion(
  imageWidth: number,
  imageHeight: number,
): PixelRegion {
  const width = Math.min(imageWidth, Math.max(1, Math.floor(imageWidth / 4)));
  const height = Math.min(imageHeight, Math.max(1, Math.floor(imageHeight / 4)));
  const x = Math.max(0, Math.floor((imageWidth - width) / 2));
  const y = Math.max(0, Math.floor((imageHeight - height) / 2));
  return { x, y, width, height };
}

/** Ajusta un campo numérico manteniendo la región dentro de la imagen. */
export function updateRegionField(
  rect: PixelRegion,
  field: RegionField,
  rawValue: number,
  imageWidth: number,
  imageHeight: number,
): PixelRegion {
  if (!Number.isFinite(rawValue)) return rect;
  const value = Math.trunc(rawValue);
  switch (field) {
    case "x": {
      const maxX = Math.max(0, imageWidth - rect.width);
      return { ...rect, x: clampNumber(value, 0, maxX) };
    }
    case "y": {
      const maxY = Math.max(0, imageHeight - rect.height);
      return { ...rect, y: clampNumber(value, 0, maxY) };
    }
    case "width": {
      const maxWidth = Math.max(1, imageWidth - rect.x);
      return { ...rect, width: clampNumber(value, 1, maxWidth) };
    }
    case "height": {
      const maxHeight = Math.max(1, imageHeight - rect.y);
      return { ...rect, height: clampNumber(value, 1, maxHeight) };
    }
    default:
      return rect;
  }
}

/** Mueve una región en píxeles sin salirse de la imagen. */
export function moveRegionRect(
  rect: PixelRegion,
  dx: number,
  dy: number,
  imageWidth: number,
  imageHeight: number,
): PixelRegion {
  const x = clampNumber(rect.x + dx, 0, Math.max(0, imageWidth - rect.width));
  const y = clampNumber(rect.y + dy, 0, Math.max(0, imageHeight - rect.height));
  return { ...rect, x, y };
}

/** Redimensiona una región en píxeles desde su borde derecho/inferior. */
export function resizeRegionRect(
  rect: PixelRegion,
  dw: number,
  dh: number,
  imageWidth: number,
  imageHeight: number,
): PixelRegion {
  const width = clampNumber(
    rect.width + dw,
    1,
    Math.max(1, imageWidth - rect.x),
  );
  const height = clampNumber(
    rect.height + dh,
    1,
    Math.max(1, imageHeight - rect.y),
  );
  return { ...rect, width, height };
}

/** Comprueba que un rectángulo ya normalizado respeta el límite de regiones. */
export function canAddRegions(currentCount: number, additional: number): boolean {
  return additional > 0 && currentCount + additional <= MAX_REGIONS;
}
