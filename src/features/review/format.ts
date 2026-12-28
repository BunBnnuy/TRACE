/**
 * Presentación en español de los valores del contrato v0.2.
 * Sin datos de ejemplo: solo etiquetas y formato derivados del contrato.
 */

import type {
  AfterCaptureStatus,
  ClickHit,
  InteractionEventKind,
  MarkerKind,
  PointerButton,
  ScreenshotReference,
} from "./contract";

/** Formatea un offset monotónico como HH:MM:SS.mmm (mismo criterio que el exportador). */
export function formatOffset(atMs: number): string {
  const safe = Math.max(0, Math.trunc(atMs));
  const totalSeconds = Math.floor(safe / 1_000);
  const millis = safe % 1_000;
  const seconds = totalSeconds % 60;
  const minutes = Math.floor(totalSeconds / 60) % 60;
  const hours = Math.floor(totalSeconds / 3_600);
  return `${String(hours).padStart(2, "0")}:${String(minutes).padStart(2, "0")}:${String(seconds).padStart(2, "0")}.${String(millis).padStart(3, "0")}`;
}

export function markerKindLabel(kind: MarkerKind): string {
  switch (kind) {
    case "start":
      return "Inicio";
    case "step":
      return "Paso";
    case "checkpoint":
      return "Punto de control";
    case "anomaly":
      return "Anomalía";
    case "end":
      return "Fin";
  }
}

export function pointerButtonLabel(button: PointerButton): string {
  return button === "left" ? "Clic izquierdo" : "Clic derecho";
}

export function clickHitLabel(hit: ClickHit): string {
  return hit === "target" ? "Objetivo" : "Hijo del objetivo";
}

function formatDimensions(screenshot: ScreenshotReference): string | null {
  if (screenshot.width === undefined || screenshot.height === undefined) return null;
  return `${screenshot.width}×${screenshot.height} px`;
}

export interface UnlinkedAfterCaptureCopy {
  /** Etiqueta breve para la línea temporal y metadatos. */
  shortLabel: string;
  /** Título del panel «Después». */
  title: string;
  /** Explicación del estado contractual, sin interpretar más allá del contrato. */
  description: string;
  /** Tono visual del estado. */
  tone: "ambiguous" | "warning" | "danger";
}

/** Etiqueta breve para cualquier estado de captura posterior. */
export function afterCaptureShortLabel(status: AfterCaptureStatus): string {
  switch (status) {
    case "linked":
      return "Vinculada";
    case "ambiguous_overlap":
      return "Ambiguo";
    case "paused":
      return "Pausada";
    case "window_changed":
      return "Ventana cambiada";
    case "capture_failed":
      return "Fallo de captura";
    case "stopped":
      return "Detenida";
    case "target_closed":
      return "Objetivo cerrado";
    case "limit_reached":
      return "Límite alcanzado";
  }
}

/** Describe un estado de captura posterior no vinculado. */
export function describeUnlinkedAfterCapture(
  status: Exclude<AfterCaptureStatus, "linked">,
): UnlinkedAfterCaptureCopy {
  const shortLabel = afterCaptureShortLabel(status);
  switch (status) {
    case "ambiguous_overlap":
      return {
        shortLabel,
        title: "Estado ambiguo: la captura posterior no es atribuible a este clic",
        description:
          "Otro clic llegó antes de capturar; el estado ya no puede atribuirse a un solo clic.",
        tone: "ambiguous",
      };
    case "paused":
      return {
        shortLabel,
        title: "Captura posterior no realizada: sesión pausada",
        description: "La sesión se pausó antes de completar la captura posterior.",
        tone: "warning",
      };
    case "window_changed":
      return {
        shortLabel,
        title: "Captura posterior no válida: la ventana cambió",
        description:
          "Cambió la geometría, el foco o la visibilidad del objetivo, o se movió o redimensionó durante la captura.",
        tone: "warning",
      };
    case "capture_failed":
      return {
        shortLabel,
        title: "Captura posterior fallida",
        description: "La captura dirigida falló o devolvió una imagen inválida.",
        tone: "danger",
      };
    case "stopped":
      return {
        shortLabel,
        title: "Captura posterior no realizada: sesión detenida",
        description: "La sesión se detuvo antes de completar la captura posterior.",
        tone: "warning",
      };
    case "target_closed":
      return {
        shortLabel,
        title: "Captura posterior no realizada: objetivo cerrado",
        description: "El objetivo o su aplicación se cerraron antes de la captura.",
        tone: "danger",
      };
    case "limit_reached":
      return {
        shortLabel,
        title: "Captura posterior no realizada: límite alcanzado",
        description: "Se alcanzó el límite de capturas o eventos del contrato.",
        tone: "warning",
      };
  }
}

export interface EventSummary {
  typeLabel: string;
  title: string;
  meta: string;
}

/** Resumen breve de un evento para la lista de la línea temporal. */
export function summarizeEvent(
  event: InteractionEventKind,
  screenshotsById: ReadonlyMap<string, ScreenshotReference>,
): EventSummary {
  switch (event.type) {
    case "marker":
      return {
        typeLabel: `Marcador · ${markerKindLabel(event.kind)}`,
        title: event.label,
        meta: "",
      };
    case "screenshot": {
      const screenshot = screenshotsById.get(event.screenshot_id);
      const caption = screenshot?.caption?.trim();
      const dimensions = screenshot ? formatDimensions(screenshot) : null;
      return {
        typeLabel: "Captura",
        title: caption || `Captura ${event.screenshot_id}`,
        meta: [event.screenshot_id, dimensions].filter(Boolean).join(" · "),
      };
    }
    case "click": {
      const after = event.after_capture;
      const afterSummary =
        after.status === "linked" && after.screenshot_id && after.captured_at_ms !== undefined
          ? `Después: ${after.screenshot_id} · ${formatOffset(after.captured_at_ms)}`
          : `Después: ${afterCaptureShortLabel(after.status)}`;
      return {
        typeLabel: pointerButtonLabel(event.button),
        title: `x=${event.x}, y=${event.y} · ${clickHitLabel(event.hit)}`,
        meta: afterSummary,
      };
    }
  }
}

/** Texto alternativo para una captura del catálogo. */
export function catalogScreenshotAlt(screenshot: ScreenshotReference): string {
  const caption = screenshot.caption?.trim();
  return caption || `Captura ${screenshot.id}`;
}
