import { MAX_REGIONS, type PixelRegion } from "./contract";

export const PRIVACY_LIMIT_MESSAGE = `Límite de ${MAX_REGIONS} regiones alcanzado: borra alguna o deshaz antes de añadir otra.`;
export const PRIVACY_CONFIRM_ERROR_MESSAGE =
  "No se pudieron entregar las regiones al anfitrión. Inténtalo de nuevo.";

export function formatDimensions(width: number, height: number): string {
  return `${width} × ${height} px`;
}

export function formatRegionCount(count: number): string {
  return `${count} / ${MAX_REGIONS} regiones`;
}

export function formatRegionSummary(rect: PixelRegion): string {
  return `(${rect.x}, ${rect.y}) · ${rect.width} × ${rect.height} px`;
}

export function formatRegionOrdinal(index: number): string {
  return `Región ${index + 1}`;
}

export function formatRegionsWord(count: number): string {
  return count === 1 ? "región" : "regiones";
}

export function formatSuggestionsWord(count: number): string {
  return count === 1 ? "sugerencia" : "sugerencias";
}

export function formatIgnoredSuggestions(count: number): string {
  return count === 1
    ? "Se ignoró 1 sugerencia por no ser un rectángulo válido dentro de la imagen."
    : `Se ignoraron ${count} sugerencias por no ser rectángulos válidos dentro de la imagen.`;
}
