import type { LoadPhase } from "../types";
import { formatTime } from "../lib/windows";

interface StatusBarProps {
  phase: LoadPhase;
  windowCount: number;
  lastUpdated: Date | null;
  isRefreshing: boolean;
  appVersion: string;
}

export function StatusBar({
  phase,
  windowCount,
  lastUpdated,
  isRefreshing,
  appVersion,
}: StatusBarProps) {
  let statusKind: "ok" | "busy" | "error" = "ok";
  let statusText = "Motor nativo conectado";

  if (phase === "error") {
    statusKind = "error";
    statusText = "Motor nativo no disponible";
  } else if (phase === "loading") {
    statusKind = "busy";
    statusText = "Conectando con el motor nativo…";
  } else if (isRefreshing) {
    statusKind = "busy";
    statusText = "Actualizando ventanas…";
  }

  const countText =
    phase === "ready"
      ? `${windowCount} ${windowCount === 1 ? "ventana detectada" : "ventanas detectadas"}`
      : "Sin datos";

  return (
    <footer className="statusbar" aria-label="Estado de TRACE">
      <div className="statusbar__left">
        <span className="statusbar__item statusbar__item--strong" role="status" aria-live="polite">
          <span className={`status-dot status-dot--${statusKind}`} aria-hidden="true" />
          {statusText}
        </span>

        <span className="statusbar__divider" aria-hidden="true" />
        <span className="statusbar__item">{countText}</span>

        {phase === "ready" && lastUpdated && (
          <>
            <span className="statusbar__divider" aria-hidden="true" />
            <span className="statusbar__item statusbar__item--time">
              Última actualización {formatTime(lastUpdated)}
            </span>
          </>
        )}
      </div>

      <span className="statusbar__right">TRACE {appVersion} · Windows</span>
    </footer>
  );
}
