import type {
  PrivacyScreenshot,
  PrivacySuggestedRegion,
} from "../../src/features/privacy";

function syntheticSvg(width: number, height: number, background: string): string {
  const svg = [
    `<svg xmlns="http://www.w3.org/2000/svg" width="${width}" height="${height}" viewBox="0 0 ${width} ${height}">`,
    `<rect width="100%" height="100%" fill="${background}"/>`,
    `<rect x="40" y="40" width="420" height="96" rx="8" fill="#d7e2ea"/>`,
    `<rect x="520" y="160" width="360" height="48" rx="6" fill="#c7d5de"/>`,
    `<circle cx="${Math.max(20, width - 160)}" cy="${Math.max(20, height - 120)}" r="54" fill="#dbe5ec"/>`,
    "</svg>",
  ].join("");
  return `data:image/svg+xml;charset=utf-8,${encodeURIComponent(svg)}`;
}

export const SHOT_ID = "shot-privacidad-01";
export const SHOT_ID_2 = "shot-privacidad-02";
export const IMAGE_WIDTH = 1280;
export const IMAGE_HEIGHT = 720;
export const IMAGE_WIDTH_2 = 800;
export const IMAGE_HEIGHT_2 = 600;

export const IMAGE_URL = syntheticSvg(IMAGE_WIDTH, IMAGE_HEIGHT, "#f2f6f8");
export const IMAGE_URL_2 = syntheticSvg(IMAGE_WIDTH_2, IMAGE_HEIGHT_2, "#edf1f4");

/**
 * Capturas sintéticas con URL de imagen ya resuelta en memoria (data URL);
 * no representan datos reales y no requieren red.
 */
export const SCREENSHOT: PrivacyScreenshot = {
  id: SHOT_ID,
  imageUrl: IMAGE_URL,
  width: IMAGE_WIDTH,
  height: IMAGE_HEIGHT,
};

export const SCREENSHOT_2: PrivacyScreenshot = {
  id: SHOT_ID_2,
  imageUrl: IMAGE_URL_2,
  width: IMAGE_WIDTH_2,
  height: IMAGE_HEIGHT_2,
};

/**
 * Sugerencias UIA sintéticas en píxeles relativos a la imagen, con límites
 * semiabiertos `[x, x + width) × [y, y + height)`.
 */
export const SUGGESTION_USER_FIELD: PrivacySuggestedRegion = {
  id: "uia-sintetico-1",
  label: "Campo sintético de usuario",
  x: 100,
  y: 120,
  width: 240,
  height: 32,
};

export const SUGGESTION_BOTTOM_BUTTON: PrivacySuggestedRegion = {
  id: "uia-sintetico-2",
  label: "Botón sintético inferior",
  x: 1000,
  y: 680,
  width: 280,
  height: 40,
};

export const SUGGESTION_PARTIAL: PrivacySuggestedRegion = {
  id: "uia-sintetico-3",
  label: "Control sintético parcial",
  x: 1260,
  y: 700,
  width: 100,
  height: 50,
};

export const SUGGESTIONS: readonly PrivacySuggestedRegion[] = [
  SUGGESTION_USER_FIELD,
  SUGGESTION_BOTTOM_BUTTON,
  SUGGESTION_PARTIAL,
];

export const SUGGESTIONS_2: readonly PrivacySuggestedRegion[] = [
  {
    id: "uia-sintetico-b",
    label: "Campo sintético B",
    x: 40,
    y: 60,
    width: 160,
    height: 28,
  },
];

/** Genera muchas sugerencias válidas de 2×2 px para probar el límite de 1024. */
export function makeManySuggestions(count: number): PrivacySuggestedRegion[] {
  return Array.from({ length: count }, (_, index) => ({
    x: (index * 7) % (IMAGE_WIDTH - 4),
    y: (index * 11) % (IMAGE_HEIGHT - 4),
    width: 2,
    height: 2,
  }));
}

export const CALLBACK_SECRET_SENTINEL =
  "captura-secreta-sintetica-no-debe-filtrarse";
