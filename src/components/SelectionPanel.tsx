import type { WindowInfo } from "../types";
import {
  formatWindowDimensions,
  getAppTone,
  getProcessLabel,
  getWindowInitials,
  getWindowStateLabel,
} from "../lib/windows";
import { IconAlert, IconInfo, IconTarget, IconX } from "./Icons";

interface SelectionPanelProps {
  selectedWindow: WindowInfo | null;
  notice: string | null;
  locked?: boolean;
  onClear: () => void;
}

export function SelectionPanel({
  selectedWindow,
  notice,
  locked = false,
  onClear,
}: SelectionPanelProps) {
  return (
    <section className="card selection-card" aria-labelledby="selection-title">
      <div className="panel-heading">
        <h2 id="selection-title">Ventana seleccionada</h2>
        {selectedWindow && (
          <button
            type="button"
            className="text-button"
            onClick={onClear}
            disabled={locked}
            aria-label="Quitar selección de ventana"
          >
            <IconX size={13} />
            Quitar
          </button>
        )}
      </div>

      {notice && (
        <div className="selection-notice" role="status">
          <IconAlert size={15} />
          <span>{notice}</span>
        </div>
      )}

      {selectedWindow ? (
        <>
          <div className="selected-app">
            <span
              className={`app-tile app-tile--lg tone-${getAppTone(selectedWindow)}`}
              aria-hidden="true"
            >
              {getWindowInitials(selectedWindow)}
            </span>
            <div className="selected-app__text">
              <h3 title={selectedWindow.title}>{selectedWindow.title}</h3>
              <p title={getProcessLabel(selectedWindow)}>{getProcessLabel(selectedWindow)}</p>
            </div>
          </div>

          <dl className="meta-grid">
            <div>
              <dt>PID</dt>
              <dd className="meta-value--mono">{selectedWindow.processId}</dd>
            </div>
            <div>
              <dt>Identificador</dt>
              <dd className="meta-value--mono" title={selectedWindow.handle}>
                {selectedWindow.handle}
              </dd>
            </div>
            <div>
              <dt>Región</dt>
              <dd>{formatWindowDimensions(selectedWindow)}</dd>
            </div>
            <div>
              <dt>Estado</dt>
              <dd>{getWindowStateLabel(selectedWindow)}</dd>
            </div>
          </dl>

          <p className="inline-note">
            <IconInfo size={14} />
            <span>
              {locked
                ? "Objetivo fijado para la sesión manual. Ciérrala para cambiar de ventana."
                : selectedWindow.isMinimized
                  ? "Objetivo fijado. Restáurala y actualiza la lista para capturarla."
                  : "Objetivo fijado. Usa «Sesión manual» o «Captura puntual» para guardar la evidencia en local."}
            </span>
          </p>
        </>
      ) : (
        <div className="empty-selection">
          <span className="empty-selection__graphic" aria-hidden="true">
            <IconTarget size={28} />
          </span>
          <p className="empty-selection__title">Ninguna ventana seleccionada</p>
          <p className="empty-selection__text">
            Elige una ventana de la lista para consultar su proceso, PID, identificador y región.
          </p>
        </div>
      )}
    </section>
  );
}
