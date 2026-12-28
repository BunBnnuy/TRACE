import { invoke, isTauri } from "@tauri-apps/api/core";
import type { CaptureRequest, CaptureResult } from "../types";

export class NativeCaptureError extends Error {}

const BRIDGE_UNAVAILABLE_MESSAGE =
  "No hay conexión con el motor nativo. Abre TRACE como aplicación de escritorio para elegir una carpeta y capturar la ventana.";

function normalizeNativeError(error: unknown, fallback: string): NativeCaptureError {
  if (error instanceof NativeCaptureError) {
    return error;
  }
  if (typeof error === "string" && error.trim().length > 0) {
    return new NativeCaptureError(error.trim());
  }
  return new NativeCaptureError(fallback);
}

export async function chooseCaptureDestination(): Promise<string | null> {
  if (!isTauri()) {
    throw new NativeCaptureError(BRIDGE_UNAVAILABLE_MESSAGE);
  }

  try {
    const result = await invoke<string | null>("choose_capture_destination");
    return typeof result === "string" && result.trim().length > 0 ? result : null;
  } catch (error) {
    throw normalizeNativeError(
      error,
      "No se pudo abrir el selector de carpeta nativo. Vuelve a intentarlo.",
    );
  }
}

export async function captureWindowOnce(request: CaptureRequest): Promise<CaptureResult> {
  if (!isTauri()) {
    throw new NativeCaptureError(BRIDGE_UNAVAILABLE_MESSAGE);
  }

  try {
    const result = await invoke<CaptureResult>("capture_window_once", { request });
    if (
      !result ||
      typeof result.bundleDirectory !== "string" ||
      typeof result.sessionJsonPath !== "string" ||
      typeof result.sessionMarkdownPath !== "string" ||
      typeof result.screenshotPath !== "string"
    ) {
      throw new NativeCaptureError("El motor nativo devolvió una respuesta inesperada.");
    }
    return result;
  } catch (error) {
    throw normalizeNativeError(
      error,
      "No se pudo completar la captura. No se guardó ningún archivo.",
    );
  }
}
