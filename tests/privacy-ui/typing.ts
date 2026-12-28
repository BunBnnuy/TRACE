/**
 * Comprobaciones de tipado (se validan con `tsc --noEmit`, sin ejecutarse).
 * Cubren callbacks, props públicas, tipos de rectángulo y helpers puros.
 */

import {
  MAX_IMAGE_DIMENSION,
  MAX_REGIONS,
  PrivacyRegionsEditor,
  createCenteredRegion,
  updateRegionField,
} from "../../src/features/privacy";
import type {
  ConfirmPrivacyRegionsHandler,
  PixelRegion,
  PrivacyRegionsEditorProps,
  PrivacyScreenshot,
  PrivacySuggestedRegion,
  RegionField,
} from "../../src/features/privacy";
import { SCREENSHOT, SUGGESTIONS } from "./fixtures";

const confirmHandler: ConfirmPrivacyRegionsHandler = (confirmation) => {
  const screenshotId: string = confirmation.screenshotId;
  const imageWidth: number = confirmation.imageWidth;
  const imageHeight: number = confirmation.imageHeight;
  const regions: PixelRegion[] = confirmation.regions;
  void screenshotId;
  void imageWidth;
  void imageHeight;
  void regions;
};

const screenshot: PrivacyScreenshot = SCREENSHOT;
const suggestions: readonly PrivacySuggestedRegion[] = SUGGESTIONS;

const props = {
  screenshot,
  suggestions,
  onConfirmRegions: confirmHandler,
  heading: "Regiones sensibles de la captura",
  className: "clase-tipado",
} satisfies PrivacyRegionsEditorProps;

const centered: PixelRegion = createCenteredRegion(1280, 720);
const field: RegionField = "width";
const adjusted: PixelRegion = updateRegionField(centered, field, 200, 1280, 720);
const limits: number[] = [MAX_REGIONS, MAX_IMAGE_DIMENSION];
const component: typeof PrivacyRegionsEditor = PrivacyRegionsEditor;

// @ts-expect-error: el callback recibe la confirmación tipada, no un texto.
const invalidConfirmParameter: ConfirmPrivacyRegionsHandler = (value: string) => {
  void value;
};
// @ts-expect-error: las props exigen el callback de confirmación.
const invalidProps: PrivacyRegionsEditorProps = { screenshot, suggestions };
// @ts-expect-error: la captura exige dimensiones numéricas.
const invalidScreenshot: PrivacyScreenshot = { id: "shot-1", imageUrl: "data:image/png;base64,AAAA", width: "1280", height: 720 };
// @ts-expect-error: una región solo admite x, y, width y height.
const invalidRegion: PixelRegion = { x: 0, y: 0, width: 10, height: 10, extra: true };
// @ts-expect-error: el título debe ser texto.
const invalidHeading: PrivacyRegionsEditorProps = { ...props, heading: 42 };

export {
  adjusted,
  component,
  confirmHandler,
  invalidConfirmParameter,
  invalidHeading,
  invalidProps,
  invalidRegion,
  invalidScreenshot,
  limits,
  props,
};
