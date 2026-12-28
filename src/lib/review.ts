import { invoke, isTauri } from "@tauri-apps/api/core";
import {
  normalizeReviewDraft,
  validateInteractionSession,
  type ReviewableSession,
  type SessionReviewDraft,
} from "../features/review";

export class ReviewBridgeError extends Error {}

const BRIDGE_UNAVAILABLE_MESSAGE =
  "Abre TRACE como aplicación de escritorio para abrir y guardar paquetes locales de revisión.";

export interface OpenedReviewBundle {
  token: string;
  bundleName: string;
  contractVersion: "0.2" | "0.3";
  sessionId: string;
  session: ReviewableSession;
  review: SessionReviewDraft | null;
}

function isRecord(value: unknown): value is Record<string, unknown> {
  return typeof value === "object" && value !== null && !Array.isArray(value);
}

function normalizeNativeError(error: unknown, fallback: string): ReviewBridgeError {
  if (error instanceof ReviewBridgeError) return error;
  if (typeof error === "string" && error.trim().length > 0) {
    return new ReviewBridgeError(error.trim());
  }
  return new ReviewBridgeError(fallback);
}

function parseReviewShape(raw: unknown): SessionReviewDraft {
  if (!isRecord(raw)) {
    throw new ReviewBridgeError("La revisión recibida del motor nativo no es válida.");
  }
  if (
    typeof raw.sessionId !== "string" ||
    typeof raw.expected !== "string" ||
    typeof raw.observed !== "string" ||
    !Array.isArray(raw.bugMarkers)
  ) {
    throw new ReviewBridgeError("La revisión recibida del motor nativo no es válida.");
  }
  const bugMarkers = raw.bugMarkers.map((candidate) => {
    if (
      !isRecord(candidate) ||
      typeof candidate.eventIndex !== "number" ||
      !Number.isInteger(candidate.eventIndex) ||
      typeof candidate.atMs !== "number" ||
      !Number.isFinite(candidate.atMs) ||
      typeof candidate.note !== "string"
    ) {
      throw new ReviewBridgeError("La revisión recibida del motor nativo no es válida.");
    }
    return {
      eventIndex: candidate.eventIndex,
      atMs: candidate.atMs,
      note: candidate.note,
    };
  });
  return {
    sessionId: raw.sessionId,
    expected: raw.expected,
    observed: raw.observed,
    bugMarkers,
  };
}

export function parseOpenedReviewBundle(raw: unknown): OpenedReviewBundle {
  if (!isRecord(raw)) {
    throw new ReviewBridgeError("El motor nativo devolvió un paquete inesperado.");
  }
  const { token, bundleName, contractVersion, sessionId, session, review } = raw;
  if (
    typeof token !== "string" ||
    token.trim().length === 0 ||
    typeof bundleName !== "string" ||
    (contractVersion !== "0.2" && contractVersion !== "0.3") ||
    typeof sessionId !== "string"
  ) {
    throw new ReviewBridgeError("El motor nativo devolvió un paquete inesperado.");
  }
  let validatedSession: ReviewableSession;
  try {
    validatedSession = validateInteractionSession(session);
  } catch (error) {
    const detail = error instanceof Error ? error.message : "";
    throw new ReviewBridgeError(
      detail
        ? `El paquete no cumple el contrato local (${detail}).`
        : "El paquete no cumple el contrato local.",
    );
  }
  if (
    validatedSession.contract_version !== contractVersion ||
    validatedSession.session_id !== sessionId
  ) {
    throw new ReviewBridgeError("El paquete recibido no coincide con su sesión validada.");
  }
  let normalizedReview: SessionReviewDraft | null = null;
  if (review !== null && review !== undefined) {
    normalizedReview = normalizeReviewDraft(parseReviewShape(review), validatedSession);
  }
  return {
    token,
    bundleName,
    contractVersion,
    sessionId,
    session: validatedSession,
    review: normalizedReview,
  };
}

function requireTauri(): void {
  if (!isTauri()) {
    throw new ReviewBridgeError(BRIDGE_UNAVAILABLE_MESSAGE);
  }
}

/** Abre el selector nativo de carpeta y devuelve un token opaco para el paquete. */
export async function chooseReviewBundle(): Promise<OpenedReviewBundle | null> {
  requireTauri();
  try {
    const payload = await invoke<unknown>("choose_review_bundle");
    if (payload === null || payload === undefined) return null;
    return parseOpenedReviewBundle(payload);
  } catch (error) {
    throw normalizeNativeError(
      error,
      "No se pudo abrir el paquete local. Comprueba que la carpeta contiene session.json.",
    );
  }
}

/** Abre el último paquete exportado por el backend, sin enviar rutas desde la UI. */
export async function openReviewExportedBundle(): Promise<OpenedReviewBundle> {
  requireTauri();
  try {
    const payload = await invoke<unknown>("open_review_exported");
    return parseOpenedReviewBundle(payload);
  } catch (error) {
    throw normalizeNativeError(
      error,
      "No se pudo abrir el paquete exportado para revisar.",
    );
  }
}

export interface ReviewScreenshotDetails {
  dataUrl: string;
  width?: number;
  height?: number;
  sha256?: string;
  integrity?: "verified" | "unverified";
}

function parseScreenshotDetails(payload: unknown): ReviewScreenshotDetails {
  if (
    !isRecord(payload) ||
    typeof payload.dataUrl !== "string" ||
    !payload.dataUrl.startsWith("data:image/png;base64,")
  ) {
    throw new ReviewBridgeError("El motor nativo devolvió una captura inesperada.");
  }
  const details: ReviewScreenshotDetails = { dataUrl: payload.dataUrl };
  if (payload.width !== undefined || payload.height !== undefined) {
    if (
      typeof payload.width !== "number" ||
      typeof payload.height !== "number" ||
      !Number.isInteger(payload.width) ||
      !Number.isInteger(payload.height) ||
      payload.width < 1 ||
      payload.height < 1 ||
      payload.width > 32_768 ||
      payload.height > 32_768
    ) {
      throw new ReviewBridgeError("El motor nativo devolvió dimensiones inesperadas.");
    }
    details.width = payload.width;
    details.height = payload.height;
  }
  if (typeof payload.sha256 === "string" && /^[0-9a-f]{64}$/.test(payload.sha256)) {
    details.sha256 = payload.sha256;
  }
  if (payload.integrity === "verified" || payload.integrity === "unverified") {
    details.integrity = payload.integrity;
  }
  return details;
}

/** Carga una captura por ID validado y devuelve también dimensiones verificadas. */
export async function loadReviewScreenshotDetails(
  token: string,
  screenshotId: string,
): Promise<ReviewScreenshotDetails> {
  requireTauri();
  try {
    const payload = await invoke<unknown>("load_review_screenshot", {
      token,
      screenshot: screenshotId,
    });
    return parseScreenshotDetails(payload);
  } catch (error) {
    throw normalizeNativeError(
      error,
      "No se pudo cargar la captura o no superó la verificación de integridad.",
    );
  }
}

/** Carga una captura por ID validado; el backend verifica ruta, límites y SHA-256. */
export async function loadReviewScreenshot(
  token: string,
  screenshotId: string,
): Promise<string> {
  return (await loadReviewScreenshotDetails(token, screenshotId)).dataUrl;
}

/** Guarda el borrador en review.json (separado de la sesión) y devuelve la versión normalizada. */
export async function saveReview(
  token: string,
  review: SessionReviewDraft,
): Promise<SessionReviewDraft> {
  requireTauri();
  try {
    const payload = await invoke<unknown>("save_review", { token, review });
    return parseReviewShape(payload);
  } catch (error) {
    throw normalizeNativeError(
      error,
      "No se pudo guardar la revisión. Comprueba los permisos de la carpeta del paquete.",
    );
  }
}

/** Libera la referencia en memoria del paquete abierto. */
export async function closeReviewBundle(token: string): Promise<void> {
  if (!isTauri()) return;
  try {
    await invoke("close_review_bundle", { token });
  } catch {
    // La referencia se libera también al cerrar la aplicación o abrir otro paquete.
  }
}
