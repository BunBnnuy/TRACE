import type { CompletedCapture, WindowInfo } from "../types";
import { getProcessLabel } from "../lib/windows";
import {
  IconAlert,
  IconCamera,
  IconCheck,
  IconFolder,
  IconLock,
  IconRefresh,
  IconShield,
  IconTarget,
} from "./Icons";

interface CapturePanelProps {
  selectedWindow: WindowInfo | null;
  destination: string | null;
  isChoosingDestination: boolean;
  isCapturing: boolean;
  sessionLocked: boolean;
  errorMessage: string | null;
  lastCapture: CompletedCapture | null;
  onChooseDestination: () => void;
  onCapture: () => void;
}

export function CapturePanel({
  selectedWindow,
  destination,
  isChoosingDestination,
  isCapturing,
  sessionLocked,
  errorMessage,
  lastCapture,
  onChooseDestination,
  onCapture,
}: CapturePanelProps) {
  const isMinimized = selectedWindow?.isMinimized ?? false;
  const isBusy = isChoosingDestination || isCapturing;
  const canCapture = Boolean(
    selectedWindow &&
      destination &&
      !isMinimized &&
      !isChoosingDestination &&
      !isCapturing &&
      !sessionLocked,
  );

  const destinationButtonLabel = isChoosingDestination
    ? "Abriendo selector…"
    : destination
      ? "Cambiar carpeta"
      : "Elegir carpeta";

  return (
    <section className="card capture-card" aria-labelledby="capture-title" aria-busy={isBusy}>
      <div className="panel-heading">
        <h2 id="capture-title">Captura puntual</h2>
        <span className="pill pill--ready">Disponible</span>
      </div>

      <p className="capture-card__lead">Guarda un PNG y su evidencia vinculada en local.</p>

      <div className="capture-form">
        <div className="capture-field">
          <div className="capture-field__head">
            <span className="capture-field__label" id="capture-destination-label">
              Carpeta de destino
            </span>
            <button
              type="button"
              className="button button--outline button--compact"
              onClick={onChooseDestination}
              disabled={isBusy || sessionLocked}
              aria-describedby="capture-destination-help"
              aria-busy={isChoosingDestination}
            >
              <IconFolder size={14} />
              {destinationButtonLabel}
            </button>
          </div>
          {destination && (
            <p className="destination-path" title={destination}>
              {destination}
            </p>
          )}
          <p className="capture-field__help" id="capture-destination-help">
            {destination
              ? "Se creará una subcarpeta TRACE nueva sin sobrescribir archivos."
              : "Elige una carpeta local para el PNG, session.json y session.md."}
          </p>
        </div>

        <p
          className={`capture-target${isMinimized ? " capture-target--warn" : ""}`}
          role={isMinimized ? "alert" : undefined}
        >
          {isMinimized ? <IconAlert size={15} /> : <IconTarget size={14} />}
          {selectedWindow ? (
            isMinimized ? (
              <span>
                <strong>La ventana seleccionada está minimizada.</strong> Restáurala y actualiza la
                lista para poder capturarla.
              </span>
            ) : (
              <span>
                Objetivo: <strong>{selectedWindow.title}</strong> ·{" "}
                {getProcessLabel(selectedWindow)} · PID {selectedWindow.processId}
              </span>
            )
          ) : (
            <span>Selecciona una ventana de la lista para activar la captura.</span>
          )}
        </p>

        <button
          type="button"
          className="button button--primary capture-submit"
          onClick={onCapture}
          disabled={!canCapture}
          aria-busy={isCapturing}
        >
          {isCapturing ? (
            <IconRefresh size={15} className="icon-spin" />
          ) : (
            <IconCamera size={15} />
          )}
          <span>{isCapturing ? "Capturando ventana…" : "Capturar y exportar"}</span>
        </button>
      </div>

      {isCapturing && (
        <div className="capture-status" role="status" aria-live="polite">
          <IconRefresh size={14} className="icon-spin" />
          <span>Capturando la ventana seleccionada y preparando la evidencia…</span>
        </div>
      )}

      {errorMessage && !isCapturing && (
        <div className="capture-alert" role="alert">
          <IconAlert size={15} />
          <span>{errorMessage}</span>
        </div>
      )}

      {lastCapture && !isCapturing && !errorMessage && (
        <div className="capture-success" role="status" aria-live="polite">
          <div className="capture-success__head">
            <span className="capture-success__icon" aria-hidden="true">
              <IconCheck size={12} />
            </span>
            <strong>Evidencia guardada</strong>
            <span className="capture-success__dims">
              {lastCapture.width} × {lastCapture.height} px
            </span>
          </div>
          <p className="capture-success__target" title={lastCapture.targetTitle}>
            Ventana: {lastCapture.targetTitle} · PID {lastCapture.targetProcessId}
          </p>
          <p className="capture-success__path" title={lastCapture.bundleDirectory}>
            {lastCapture.bundleDirectory}
          </p>
          <p className="capture-success__files" aria-label="Archivos exportados">
            <span>session.json</span>
            <span>session.md</span>
            <span>screenshots/01-captura.png</span>
          </p>
        </div>
      )}

      <p className="capture-privacy">
        <IconShield size={13} />
        <span>Solo esta ventana; sin escritorio ni subidas a la red.</span>
      </p>

      <div className="capture-future" aria-label="Funciones futuras">
        <span className="capture-future__label">
          <IconLock size={11} />
          Próximamente
        </span>
        <span className="capture-future__item">Grabación continua</span>
        <span className="capture-future__item">Captura retroactiva</span>
      </div>
    </section>
  );
}
