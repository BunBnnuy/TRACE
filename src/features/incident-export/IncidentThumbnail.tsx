import { useEffect, useState } from "react";
import type { ScreenshotReference } from "../review/contract";
import type { IncidentThumbnailLoader } from "./integration";
import { IconAlert, IconImage, IconRefresh } from "./icons";

type ThumbnailState =
  | { kind: "unconfigured" }
  | { kind: "loading" }
  | { kind: "ready"; screenshotId: string; url: string; alt?: string }
  | { kind: "missing" }
  | { kind: "error" };

export interface IncidentThumbnailProps {
  /** Entrada validada del catálogo; su `id` es el único argumento del cargador. */
  screenshot: ScreenshotReference;
  loadThumbnail?: IncidentThumbnailLoader;
}

function fallbackAlt(screenshot: ScreenshotReference): string {
  const caption = screenshot.caption?.trim();
  return caption && caption.length > 0 ? caption : `Captura ${screenshot.id}`;
}

/**
 * Miniatura cargada exclusivamente por ID validado mediante callback seguro.
 * Nunca construye URLs ni solicita rutas a partir de `screenshot.path`.
 */
export function IncidentThumbnail({ screenshot, loadThumbnail }: IncidentThumbnailProps) {
  const [attempt, setAttempt] = useState(0);
  const [state, setState] = useState<ThumbnailState>(() =>
    loadThumbnail ? { kind: "loading" } : { kind: "unconfigured" },
  );

  useEffect(() => {
    if (!loadThumbnail) {
      setState({ kind: "unconfigured" });
      return;
    }
    let cancelled = false;
    setState({ kind: "loading" });
    Promise.resolve()
      .then(() => loadThumbnail(screenshot.id))
      .then((resource) => {
        if (cancelled) return;
        if (resource === null || resource === undefined) {
          setState({ kind: "missing" });
          return;
        }
        const url = typeof resource.url === "string" ? resource.url.trim() : "";
        if (!url) {
          setState({ kind: "error" });
          return;
        }
        const alt =
          typeof resource.alt === "string" && resource.alt.trim().length > 0
            ? resource.alt.trim()
            : undefined;
        setState({ kind: "ready", screenshotId: screenshot.id, url, alt });
      })
      .catch(() => {
        if (!cancelled) setState({ kind: "error" });
      });
    return () => {
      cancelled = true;
    };
  }, [screenshot.id, loadThumbnail, attempt]);

  let viewState = state;
  if (!loadThumbnail) {
    viewState = { kind: "unconfigured" };
  } else if (state.kind === "ready" && state.screenshotId !== screenshot.id) {
    viewState = { kind: "loading" };
  } else if (state.kind === "unconfigured") {
    viewState = { kind: "loading" };
  }

  const retry = () => {
    setState(loadThumbnail ? { kind: "loading" } : { kind: "unconfigured" });
    setAttempt((value) => value + 1);
  };

  return (
    <div
      className={`trace-incident-export__thumb-well trace-incident-export__thumb-well--${viewState.kind}`}
      data-thumb-state={viewState.kind}
    >
      {viewState.kind === "ready" ? (
        <img
          className="trace-incident-export__thumb-img"
          src={viewState.url}
          alt={viewState.alt ?? fallbackAlt(screenshot)}
          loading="lazy"
          decoding="async"
          draggable={false}
          onError={() => setState({ kind: "error" })}
        />
      ) : viewState.kind === "loading" ? (
        <div className="trace-incident-export__thumb-placeholder" role="status">
          <span className="trace-incident-export__spinner trace-incident-export__spinner--small" aria-hidden="true" />
          <span>Cargando miniatura…</span>
        </div>
      ) : viewState.kind === "unconfigured" ? (
        <div className="trace-incident-export__thumb-placeholder">
          <IconImage size={20} />
          <span>Sin vista previa</span>
        </div>
      ) : viewState.kind === "missing" ? (
        <div className="trace-incident-export__thumb-placeholder">
          <IconImage size={20} />
          <span>Captura no disponible</span>
        </div>
      ) : (
        <div
          className="trace-incident-export__thumb-placeholder trace-incident-export__thumb-placeholder--error"
          role="alert"
        >
          <IconAlert size={18} />
          <span>No se pudo cargar la miniatura</span>
          <button
            type="button"
            className="trace-incident-export__btn trace-incident-export__btn--outline trace-incident-export__btn--compact"
            onClick={retry}
            aria-label={`Reintentar miniatura de ${screenshot.id}`}
          >
            <IconRefresh size={12} />
            <span>Reintentar</span>
          </button>
        </div>
      )}
    </div>
  );
}
