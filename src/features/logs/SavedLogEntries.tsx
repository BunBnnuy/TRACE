import { useId } from "react";
import type { SavedApplicationLogs } from "./integration";
import { LOG_LEVEL_LABELS } from "./format";
import { IconAlert, IconRefresh } from "./icons";
import { LogPreviewEntryCard } from "./LogPreviewEntryCard";

export interface SavedLogEntriesProps {
  saved: SavedApplicationLogs | null;
  loading: boolean;
  reloading: boolean;
  attempted: boolean;
  error: string | null;
  onReload: () => void;
}

export function SavedLogEntries({
  saved,
  loading,
  reloading,
  attempted,
  error,
  onReload,
}: SavedLogEntriesProps) {
  const titleId = useId();
  const busy = loading || reloading;
  const proximityActive = saved?.policy.proximity_window_ms !== undefined;

  return (
    <section
      className="trace-logs-review trace-logs-review__saved-shell"
      aria-labelledby={titleId}
    >
      <div className="trace-logs-review__card trace-logs-review__saved">
        <div className="trace-logs-review__card-head">
          <div>
            <p className="trace-logs-review__eyebrow">TRACE · Selección persistida</p>
            <h2 id={titleId} className="trace-logs-review__heading">
              Entradas guardadas en logs.json
            </h2>
            <p className="trace-logs-review__lead">
              Solo se muestran las entradas elegidas explícitamente y guardadas mediante el
              backend. logs.json se mantiene separado de session.json y review.json.
            </p>
          </div>
          <div className="trace-logs-review__saved-actions">
            {saved ? (
              <span className="trace-logs-review__chip">
                {saved.entries.length}{" "}
                {saved.entries.length === 1 ? "entrada guardada" : "entradas guardadas"}
              </span>
            ) : (
              <span className="trace-logs-review__chip">Sin entradas guardadas</span>
            )}
            <button
              type="button"
              className="trace-logs-review__btn trace-logs-review__btn--outline trace-logs-review__btn--compact"
              onClick={onReload}
              disabled={busy}
              aria-busy={busy}
            >
              <IconRefresh size={13} />
              <span>{busy ? "Reabriendo…" : "Reabrir logs.json"}</span>
            </button>
          </div>
        </div>

        {error ? (
          <div className="trace-logs-review__alert" role="alert">
            <IconAlert size={15} />
            <span>{error}</span>
          </div>
        ) : null}

        {loading && !saved ? (
          <p className="trace-logs-review__empty-line" role="status" aria-live="polite">
            Reabriendo entradas guardadas…
          </p>
        ) : null}

        {attempted && !error && !saved && !busy ? (
          <p className="trace-logs-review__empty-line">
            Todavía no hay ninguna selección guardada en logs.json.
          </p>
        ) : null}

        {saved ? (
          <>
            <div className="trace-logs-review__saved-policy">
              <span className="trace-logs-review__chip">
                logs.json v{saved.savedVersion}
              </span>
              <span className="trace-logs-review__chip">
                Nivel mínimo: {LOG_LEVEL_LABELS[saved.policy.filters.minimum_level]}
              </span>
              <span className="trace-logs-review__chip">
                {proximityActive
                  ? `Proximidad ±${saved.policy.proximity_window_ms} ms (sin causalidad)`
                  : "Coincidencia exacta por at_ms"}
              </span>
            </div>
            <ul className="trace-logs-review__entries trace-logs-review__saved-entries">
              {saved.entries.map((entry) => (
                <li key={entry.entry_id}>
                  <LogPreviewEntryCard
                    entry={entry}
                    proximityActive={proximityActive}
                    saved
                  />
                </li>
              ))}
            </ul>
          </>
        ) : null}
      </div>
    </section>
  );
}
