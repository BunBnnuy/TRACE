import { useEffect, useState } from "react";
import type { ScreenshotReference } from "./contract";
import { catalogScreenshotAlt } from "./format";
import type { ReviewImageResource, ScreenshotImageLoader } from "./integration";
import { IconAlert, IconImage, IconRefresh } from "./icons";

type ResourceState =
  | { kind: "unconfigured" }
  | { kind: "loading" }
  | { kind: "ready"; screenshotId: string; url: string; alt?: string }
  | { kind: "missing" }
  | { kind: "error" };

function useScreenshotResource(screenshotId: string, loadScreenshot?: ScreenshotImageLoader) {
  const [attempt, setAttempt] = useState(0);
  const [state, setState] = useState<ResourceState>(() =>
    loadScreenshot ? { kind: "loading" } : { kind: "unconfigured" },
  );

  useEffect(() => {
    if (!loadScreenshot) {
      setState({ kind: "unconfigured" });
      return;
    }

    let cancelled = false;
    setState({ kind: "loading" });

    Promise.resolve()
      .then(() => loadScreenshot(screenshotId))
      .then((resource: ReviewImageResource | null | undefined) => {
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
        setState({ kind: "ready", screenshotId, url, alt });
      })
      .catch(() => {
        if (!cancelled) setState({ kind: "error" });
      });

    return () => {
      cancelled = true;
    };
  }, [screenshotId, loadScreenshot, attempt]);

  const retry = () => {
    setState(loadScreenshot ? { kind: "loading" } : { kind: "unconfigured" });
    setAttempt((value) => value + 1);
  };

  const failImage = () => {
    setState({ kind: "error" });
  };

  return { state, retry, failImage };
}

export interface ReviewScreenshotProps {
  /** Entrada del catálogo ya validada; su `id` es el único dato que llega al cargador. */
  screenshot: ScreenshotReference;
  loadScreenshot?: ScreenshotImageLoader;
  size?: "compact" | "wide";
}

/**
 * Marco de captura que carga la imagen exclusivamente por ID validado del
 * catálogo. Nunca construye URLs a partir de `screenshot.path`.
 */
export function ReviewScreenshot({
  screenshot,
  loadScreenshot,
  size = "compact",
}: ReviewScreenshotProps) {
  const { state, retry, failImage } = useScreenshotResource(screenshot.id, loadScreenshot);

  let viewState = state;
  if (!loadScreenshot) {
    viewState = { kind: "unconfigured" };
  } else if (state.kind === "ready" && state.screenshotId !== screenshot.id) {
    viewState = { kind: "loading" };
  } else if (state.kind === "unconfigured") {
    viewState = { kind: "loading" };
  }

  const caption = screenshot.caption?.trim();
  const dimensions =
    screenshot.width !== undefined && screenshot.height !== undefined
      ? `${screenshot.width}×${screenshot.height} px`
      : null;

  return (
    <figure
      className={`trace-review__shot-figure trace-review__shot-figure--${size}`}
      data-screenshot-id={screenshot.id}
    >
      <div
        className={`trace-review__shot-well trace-review__shot-well--${viewState.kind}`}
      >
        {viewState.kind === "ready" ? (
          <img
            className="trace-review__shot-img"
            src={viewState.url}
            alt={viewState.alt ?? catalogScreenshotAlt(screenshot)}
            decoding="async"
            draggable={false}
            onError={failImage}
          />
        ) : viewState.kind === "loading" ? (
          <div className="trace-review__shot-placeholder" role="status">
            <span className="trace-review__spinner" aria-hidden="true" />
            <span>Cargando captura…</span>
          </div>
        ) : viewState.kind === "unconfigured" ? (
          <div className="trace-review__shot-placeholder">
            <IconImage size={22} />
            <strong>Captura sin vista previa</strong>
            <span>La carga de imágenes no está conectada en esta vista.</span>
          </div>
        ) : viewState.kind === "missing" ? (
          <div className="trace-review__shot-placeholder">
            <IconImage size={22} />
            <strong>Captura no disponible</strong>
            <span>No se encontró la imagen de esta captura en el bundle.</span>
          </div>
        ) : (
          <div className="trace-review__shot-placeholder trace-review__shot-placeholder--error" role="alert">
            <IconAlert size={20} />
            <strong>No se pudo cargar la captura</strong>
            <span>La imagen no está disponible o el cargador falló.</span>
            <button
              type="button"
              className="trace-review__btn trace-review__btn--outline trace-review__btn--compact"
              onClick={retry}
            >
              <IconRefresh size={12} />
              Reintentar
            </button>
          </div>
        )}
      </div>
      <figcaption className="trace-review__shot-caption">
        {caption ? <span className="trace-review__shot-caption-text">{caption}</span> : null}
        <span className="trace-review__shot-meta">
          <span className="trace-review__mono-chip">{screenshot.id}</span>
          {dimensions ? <span>{dimensions}</span> : null}
          <span className="trace-review__shot-path" title={screenshot.path}>
            {screenshot.path}
          </span>
        </span>
      </figcaption>
    </figure>
  );
}
