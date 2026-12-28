import type { InteractionState, WindowInfo } from "../types";
import { getProcessLabel } from "../lib/windows";
import {
  IconAlert,
  IconCheck,
  IconDownload,
  IconFolder,
  IconPause,
  IconPlay,
  IconRecord,
  IconRefresh,
  IconShield,
  IconStop,
  IconTarget,
  IconX,
} from "./Icons";

interface InteractionPanelProps {
  selectedWindow: WindowInfo | null;
  destination: string | null;
  state: InteractionState;
  replayActive: boolean;
  isChoosingDestination: boolean;
  isBusy: boolean;
  isReviewOpening: boolean;
  errorMessage: string | null;
  uiaEnabled: boolean;
  onToggleUia: (enabled: boolean) => void;
  onChooseDestination: () => void;
  onStart: () => void;
  onPause: () => void;
  onResume: () => void;
  onStop: () => void;
  onExport: () => void;
  onDiscard: () => void;
  onReviewExported: () => void;
}

function formatElapsed(ms: number): string {
  const totalTenths = Math.max(0, Math.floor(ms / 100));
  const tenths = totalTenths % 10;
  const totalSeconds = Math.floor(totalTenths / 10);
  const seconds = totalSeconds % 60;
  const minutes = Math.floor(totalSeconds / 60) % 60;
  const hours = Math.floor(totalSeconds / 3600);
  const base = `${String(minutes).padStart(2, "0")}:${String(seconds).padStart(2, "0")}.${tenths}`;
  return hours > 0 ? `${String(hours).padStart(2, "0")}:${base}` : base;
}

function stopReasonText(state: InteractionState): string {
  switch (state.stopReason) {
    case "target_closed":
      return "Observación detenida: la ventana objetivo se cerró.";
    case "app_closed":
      return "Observación detenida: la aplicación objetivo se cerró.";
    case "limit_reached":
      return "Observación detenida: se alcanzó el límite de evidencia de la sesión.";
    case "user":
      return "Sesión detenida por el usuario. Revísala y expórtala cuando quieras.";
    default:
      return "Sesión detenida. Ya no se recopilan clics.";
  }
}

export function InteractionPanel({
  selectedWindow,
  destination,
  state,
  replayActive,
  isChoosingDestination,
  isBusy,
  isReviewOpening,
  errorMessage,
  uiaEnabled,
  onToggleUia,
  onChooseDestination,
  onStart,
  onPause,
  onResume,
  onStop,
  onExport,
  onDiscard,
  onReviewExported,
}: InteractionPanelProps) {
  const isIdle = state.phase === "idle";
  const isActive = state.phase === "active";
  const isPaused = state.phase === "paused";
  const isStopping = state.phase === "stopping";
  const isStopped = state.phase === "stopped";
  const isExported = state.phase === "exported";
  const locked = !isIdle || replayActive;
  const isMinimized = selectedWindow?.isMinimized ?? false;
  const canStart = Boolean(
    isIdle && !replayActive && selectedWindow && destination && !isMinimized && !isBusy,
  );
  const canExport = Boolean(isStopped && destination && !isBusy);
  const effectiveDestination = state.destination ?? destination;
  const targetTitle =
    !isIdle && state.targetTitle ? state.targetTitle : selectedWindow?.title ?? null;
  const targetProcess =
    !isIdle && state.targetProcessId !== null
      ? `PID ${state.targetProcessId}`
      : selectedWindow
        ? `${getProcessLabel(selectedWindow)} · PID ${selectedWindow.processId}`
        : null;
  const uiaChecked = locked ? state.uiaEnabled : uiaEnabled;

  const statusPill =
    isActive
      ? { label: "Grabando", className: "pill pill--recording" }
      : isPaused
        ? { label: "En pausa", className: "pill pill--paused" }
        : isStopping
          ? { label: "Deteniendo", className: "pill pill--soon" }
          : isStopped
            ? { label: "Detenida", className: "pill pill--soon" }
            : isExported
              ? { label: "Exportada", className: "pill pill--ready" }
              : { label: "Disponible", className: "pill pill--ready" };

  const destinationButtonLabel = isChoosingDestination
    ? "Abriendo selector…"
    : effectiveDestination
      ? "Cambiar carpeta"
      : "Elegir carpeta";

  return (
    <section
      className={`card interaction-card${isActive ? " interaction-card--active" : ""}${
        isPaused ? " interaction-card--paused" : ""
      }`}
      aria-labelledby="interaction-title"
      aria-busy={isBusy || isStopping}
    >
      <div className="panel-heading">
        <h2 id="interaction-title">Sesión manual</h2>
        <span className={statusPill.className}>{statusPill.label}</span>
      </div>

      <p className="capture-card__lead">
        Observa solo clics izquierdo y derecho sobre la ventana objetivo o sus hijos, con
        coordenadas relativas y tiempo monotónico.
      </p>

      <div className="capture-form">
        <div className="capture-field">
          <div className="capture-field__head">
            <span className="capture-field__label" id="interaction-destination-label">
              Carpeta de destino
            </span>
            <button
              type="button"
              className="button button--outline button--compact"
              onClick={onChooseDestination}
              disabled={locked || isBusy || isChoosingDestination}
              aria-describedby="interaction-destination-help"
              aria-busy={isChoosingDestination}
            >
              <IconFolder size={14} />
              {destinationButtonLabel}
            </button>
          </div>
          {effectiveDestination && (
            <p className="destination-path" title={effectiveDestination}>
              {effectiveDestination}
            </p>
          )}
          <p className="capture-field__help" id="interaction-destination-help">
            {locked
              ? replayActive && isIdle
                ? "La captura retroactiva está abierta; ciérrala o descártala para usar la sesión manual."
                : "El destino queda fijado durante la sesión manual."
              : effectiveDestination
                ? "La evidencia se exportará al detenerla en una subcarpeta TRACE nueva."
                : "Elige una carpeta local antes de iniciar la sesión."}
          </p>
        </div>

        <div className="capture-field">
          <label
            style={{
              display: "flex",
              alignItems: "flex-start",
              gap: "8px",
              cursor: locked || isBusy ? "default" : "pointer",
            }}
          >
            <input
              type="checkbox"
              checked={uiaChecked}
              disabled={locked || isBusy}
              onChange={(event) => onToggleUia(event.target.checked)}
              aria-describedby="interaction-uia-help"
              style={{ marginTop: "2px" }}
            />
            <span className="capture-field__label">
              UI Automation (opcional, opt-in)
            </span>
          </label>
          <p className="capture-field__help" id="interaction-uia-help">
            Desactivado por defecto. Asocia a cada clic AutomationId, tipo, nombre seguro,
            estado y rectángulo relativo del control objetivo, limitado a su ventana/PID.
            Nunca lee valores; excluye texto sensible, contraseñas y nombres de campos
            editables. Si UIA no está disponible o falla, la observación se exporta como
            degradada.
          </p>
        </div>

        <p
          className={`capture-target${isMinimized && isIdle ? " capture-target--warn" : ""}`}
          role={isMinimized && isIdle ? "alert" : undefined}
        >
          {isMinimized && isIdle ? <IconAlert size={15} /> : <IconTarget size={14} />}
          {targetTitle ? (
            isMinimized && isIdle ? (
              <span>
                <strong>La ventana seleccionada está minimizada.</strong> Restáurala y actualiza
                la lista para iniciar la sesión.
              </span>
            ) : (
              <span>
                Objetivo: <strong>{targetTitle}</strong>
                {targetProcess ? ` · ${targetProcess}` : ""}
                {state.targetHandle && !isIdle ? ` · ${state.targetHandle}` : ""}
              </span>
            )
          ) : (
            <span>Selecciona una ventana de la lista para iniciar una sesión manual.</span>
          )}
        </p>

        {(isActive || isPaused || isStopping) && (
          <div
            className={`interaction-live interaction-live--${isActive ? "recording" : isPaused ? "paused" : "stopping"}`}
            role="status"
            aria-live="polite"
          >
            <span className="interaction-live__head">
              {isActive ? (
                <IconRecord size={11} className="interaction-live__record" />
              ) : isPaused ? (
                <IconPause size={13} />
              ) : (
                <IconRefresh size={13} className="icon-spin" />
              )}
              <strong>
                {isActive
                  ? "Grabando sesión manual"
                  : isPaused
                    ? "En pausa · no se recopilan clics"
                    : "Deteniendo observación…"}
              </strong>
              <span className="interaction-live__time" aria-label="Tiempo transcurrido">
                {formatElapsed(state.elapsedMs)}
              </span>
            </span>
            <span className="interaction-live__stats">
              {state.clicks} {state.clicks === 1 ? "clic" : "clics"} · {state.screenshots}{" "}
              {state.screenshots === 1 ? "captura" : "capturas"}
              {state.uiaEnabled
                ? ` · UIA: ${state.uiaCaptured} con control · ${state.uiaDegraded} degradadas`
                : ""}
            </span>
          </div>
        )}

        {isStopped && (
          <div className="interaction-live interaction-live--stopped" role="status" aria-live="polite">
            <span className="interaction-live__head">
              <IconStop size={12} />
              <strong>Sesión detenida</strong>
              <span className="interaction-live__time">{formatElapsed(state.elapsedMs)}</span>
            </span>
            <span>{stopReasonText(state)}</span>
            <span className="interaction-live__stats">
              {state.clicks} {state.clicks === 1 ? "clic" : "clics"} · {state.screenshots}{" "}
              {state.screenshots === 1 ? "captura" : "capturas"}
              {state.uiaEnabled
                ? ` · UIA: ${state.uiaCaptured} con control · ${state.uiaDegraded} degradadas`
                : ""}
            </span>
          </div>
        )}

        {isExported && state.exported && (
          <div className="capture-success" role="status" aria-live="polite">
            <div className="capture-success__head">
              <span className="capture-success__icon" aria-hidden="true">
                <IconCheck size={12} />
              </span>
              <strong>Evidencia exportada</strong>
              <span className="capture-success__dims">
                {state.exported.clickCount} clics · {state.exported.screenshotCount} capturas
                {state.exported.uiaObservationCount > 0
                  ? ` · UIA ${state.exported.uiaCapturedCount}/${state.exported.uiaObservationCount}${
                      state.exported.uiaDegradedCount > 0
                        ? ` (${state.exported.uiaDegradedCount} degradadas)`
                        : ""
                    }`
                  : ""}
              </span>
            </div>
            <p className="capture-success__target" title={state.exported.sessionId}>
              Sesión: {state.exported.sessionId} · {formatElapsed(state.exported.durationMs)}
            </p>
            <p className="capture-success__path" title={state.exported.bundleDirectory}>
              {state.exported.bundleDirectory}
            </p>
            <p className="capture-success__files" aria-label="Archivos exportados">
              <span>session.json</span>
              <span>session.md</span>
              <span>screenshots/ ({state.exported.screenshotCount})</span>
            </p>
            <button
              type="button"
              className="button button--primary button--compact capture-success__review"
              onClick={onReviewExported}
              disabled={isBusy || isReviewOpening}
              aria-busy={isReviewOpening}
            >
              {isReviewOpening ? (
                <IconRefresh size={13} className="icon-spin" />
              ) : (
                <IconShield size={13} />
              )}
              {isReviewOpening ? "Abriendo revisión…" : "Revisar evidencia exportada"}
            </button>
          </div>
        )}

        {state.notice && (
          <div className="interaction-notice" role="status" aria-live="polite">
            <IconAlert size={14} />
            <span>{state.notice}</span>
          </div>
        )}

        {errorMessage && !isBusy && (
          <div className="capture-alert" role="alert">
            <IconAlert size={15} />
            <span>{errorMessage}</span>
          </div>
        )}

        <div className="interaction-controls">
          {isIdle && (
            <button
              type="button"
              className="button button--primary interaction-controls__primary"
              onClick={onStart}
              disabled={!canStart}
              aria-busy={isBusy}
            >
              {isBusy ? (
                <IconRefresh size={15} className="icon-spin" />
              ) : (
                <IconRecord size={14} />
              )}
              <span>{isBusy ? "Iniciando sesión…" : "Iniciar sesión manual"}</span>
            </button>
          )}

          {isActive && (
            <>
              <button
                type="button"
                className="button button--outline"
                onClick={onPause}
                disabled={isBusy}
              >
                <IconPause size={14} />
                Pausar
              </button>
              <button
                type="button"
                className="button button--danger"
                onClick={onStop}
                disabled={isBusy}
              >
                <IconStop size={13} />
                Detener
              </button>
            </>
          )}

          {isPaused && (
            <>
              <button
                type="button"
                className="button button--primary"
                onClick={onResume}
                disabled={isBusy}
              >
                <IconPlay size={14} />
                Reanudar
              </button>
              <button
                type="button"
                className="button button--danger"
                onClick={onStop}
                disabled={isBusy}
              >
                <IconStop size={13} />
                Detener
              </button>
            </>
          )}

          {(isStopped || isExported) && (
            <>
              {isStopped && (
                <button
                  type="button"
                  className="button button--primary interaction-controls__primary"
                  onClick={onExport}
                  disabled={!canExport}
                  aria-busy={isBusy}
                >
                  {isBusy ? (
                    <IconRefresh size={15} className="icon-spin" />
                  ) : (
                    <IconDownload size={15} />
                  )}
                  <span>{isBusy ? "Exportando…" : "Exportar evidencia"}</span>
                </button>
              )}
              <button
                type="button"
                className="button button--outline"
                onClick={onDiscard}
                disabled={isBusy}
              >
                <IconX size={13} />
                {isExported ? "Nueva sesión" : "Descartar"}
              </button>
            </>
          )}
        </div>
      </div>

      <p className="capture-privacy">
        <IconShield size={13} />
        <span>
          Solo clics izquierdo/derecho cuando el objetivo o un hijo está en primer plano y bajo el
          puntero; sin teclado, texto, portapapeles, recorrido del puntero ni red. Evidencia local.
          Con UI Automation opt-in solo se guardan metadatos seguros del control objetivo; nunca
          valores.
        </span>
      </p>
    </section>
  );
}
