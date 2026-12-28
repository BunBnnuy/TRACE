/**
 * Presentación en español de los valores del contrato v0.2.
 * Sin datos de ejemplo: solo etiquetas y formato derivados del contrato.
 */

import type {
  AfterCaptureStatus,
  ClickHit,
  MarkerKind,
  PointerButton,
  ReviewableEventKind,
  ScreenshotReference,
  UiaCaptureStatus,
  UiaControl,
  UiaNameOmission,
  UiaState,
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

export function uiaCaptureStatusLabel(status: UiaCaptureStatus): string {
  switch (status) {
    case "captured":
      return "Capturado";
    case "timeout":
      return "Tiempo agotado";
    case "unsupported":
      return "No disponible";
    case "target_changed":
      return "Objetivo cambiado";
    case "provider_error":
      return "Error del proveedor";
    case "queue_full":
      return "Cola llena";
    case "stopped":
      return "Detenida";
  }
}

export interface UiaStatusCopy {
  title: string;
  description: string;
  tone: "warning" | "danger";
}

/** Explicación explícita de cada estado UIA degradado (sin control asociado). */
export function describeUiaCaptureStatus(
  status: Exclude<UiaCaptureStatus, "captured">,
): UiaStatusCopy {
  switch (status) {
    case "timeout":
      return {
        title: "Observación UIA agotada por tiempo",
        description:
          "La consulta UIA superó el tiempo de espera y se registró como degradada, sin control asociado.",
        tone: "warning",
      };
    case "unsupported":
      return {
        title: "UI Automation no disponible",
        description:
          "UI Automation o COM no está disponible en este entorno; la observación se exportó sin control.",
        tone: "warning",
      };
    case "target_changed":
      return {
        title: "El objetivo cambió durante la observación",
        description:
          "El objetivo cambió, se cerró o el control no pertenece a la ventana y proceso objetivo; no se asoció control.",
        tone: "danger",
      };
    case "provider_error":
      return {
        title: "Error del proveedor UIA",
        description:
          "El proveedor UIA falló o devolvió propiedades o geometría inválidas; la observación se degradó sin control.",
        tone: "danger",
      };
    case "queue_full":
      return {
        title: "Cola de consultas UIA llena",
        description:
          "La cola acotada de consultas estaba llena; la observación se degradó sin bloquear la sesión.",
        tone: "warning",
      };
    case "stopped":
      return {
        title: "Observación UIA detenida",
        description:
          "La sesión se detuvo antes de completar la consulta UIA; no hay control asociado.",
        tone: "warning",
      };
  }
}

export function uiaNameOmissionLabel(reason: UiaNameOmission): string {
  switch (reason) {
    case "password_field":
      return "Nombre omitido: campo de contraseña";
    case "editable_field":
      return "Nombre omitido: campo editable";
    case "sensitive_text":
      return "Nombre omitido: posible texto sensible";
    case "content_text":
      return "Nombre omitido: contenido de texto";
    case "non_label_control":
      return "Nombre omitido: control sin etiqueta segura";
  }
}

/** Etiquetas legibles de los indicadores booleanos del estado UIA. */
export function uiaStateLabels(state: UiaState): string[] {
  const labels: string[] = [state.enabled ? "Habilitado" : "Deshabilitado"];
  if (state.focused) labels.push("Con foco");
  if (state.selected) labels.push("Seleccionado");
  if (state.checked !== undefined) labels.push(state.checked ? "Marcado" : "Sin marcar");
  if (state.expanded !== undefined) labels.push(state.expanded ? "Expandido" : "Colapsado");
  if (state.offscreen) labels.push("Fuera de pantalla");
  if (state.read_only) labels.push("Solo lectura");
  return labels;
}

export function uiaControlSummaryTitle(control: UiaControl): string {
  const name = control.name?.trim();
  if (name) return `${control.control_type} · «${name}»`;
  if (control.automation_id) return `${control.control_type} · ${control.automation_id}`;
  return control.control_type;
}

export interface EventSummary {
  typeLabel: string;
  title: string;
  meta: string;
}

/** Resumen breve de un evento (v0.2 o v0.3) para la línea temporal. */
export function summarizeEvent(
  event: ReviewableEventKind,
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
        meta: event.uia_observation_id
          ? `${afterSummary} · UIA ${event.uia_observation_id}`
          : afterSummary,
      };
    }
    case "uia_observation": {
      if (event.status === "captured" && event.control) {
        const control = event.control;
        const metaParts = [
          control.automation_id ? `AutomationId ${control.automation_id}` : null,
          uiaStateLabels(control.state).slice(0, 2).join(", ") || null,
        ].filter(Boolean);
        return {
          typeLabel: "UIA · Capturado",
          title: uiaControlSummaryTitle(control),
          meta: metaParts.join(" · "),
        };
      }
      return {
        typeLabel: `UIA · ${uiaCaptureStatusLabel(event.status)}`,
        title: "Observación UIA degradada",
        meta: `Estado: ${event.status} · sin control asociado`,
      };
    }
  }
}

/** Texto alternativo para una captura del catálogo. */
export function catalogScreenshotAlt(screenshot: ScreenshotReference): string {
  const caption = screenshot.caption?.trim();
  return caption || `Captura ${screenshot.id}`;
}
