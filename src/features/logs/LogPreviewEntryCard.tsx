import { useId } from "react";
import type { LogPreviewEntry } from "./contract";
import {
  EVIDENCE_KIND_LABELS,
  EVIDENCE_MATCH_LABELS,
  LOG_LEVEL_LABELS,
  describeDelta,
  formatSignedDelta,
  formatUtcOffset,
} from "./format";

export interface LogPreviewEntryCardProps {
  entry: LogPreviewEntry;
  selected?: boolean;
  selectionDisabled?: boolean;
  proximityActive: boolean;
  onToggleSelected?: (entryId: string, selected: boolean) => void;
  saved?: boolean;
}

export function LogPreviewEntryCard({
  entry,
  selected = false,
  selectionDisabled = false,
  proximityActive,
  onToggleSelected,
  saved = false,
}: LogPreviewEntryCardProps) {
  const titleId = useId();
  const evidenceTitleId = useId();

  return (
    <article
      className={`trace-logs-review__entry${
        selected ? " trace-logs-review__entry--selected" : ""
      }${selectionDisabled ? " trace-logs-review__entry--locked" : ""}`}
      aria-labelledby={titleId}
    >
      <header className="trace-logs-review__entry-head">
        <div className="trace-logs-review__entry-head-main">
          <span id={titleId} className="trace-logs-review__entry-id trace-logs-review__mono">
            {entry.entry_id}
          </span>
          <span
            className={`trace-logs-review__badge trace-logs-review__badge--level trace-logs-review__badge--level-${entry.level}`}
          >
            {LOG_LEVEL_LABELS[entry.level]}
          </span>
          {entry.anonymized ? (
            <span className="trace-logs-review__badge trace-logs-review__badge--privacy">
              Anonimizada
            </span>
          ) : null}
          {entry.message_truncated ? (
            <span className="trace-logs-review__badge trace-logs-review__badge--warning">
              Mensaje recortado
            </span>
          ) : null}
          {saved ? (
            <span className="trace-logs-review__badge trace-logs-review__badge--success">
              Guardada
            </span>
          ) : null}
        </div>
        {onToggleSelected ? (
          <label className="trace-logs-review__entry-select">
            <input
              type="checkbox"
              checked={selected}
              disabled={selectionDisabled}
              onChange={(event) => onToggleSelected(entry.entry_id, event.target.checked)}
              aria-label={`Adjuntar entrada ${entry.entry_id}`}
            />
            <span>Adjuntar</span>
          </label>
        ) : null}
      </header>

      <p className="trace-logs-review__entry-message">{entry.message}</p>

      <dl className="trace-logs-review__entry-meta">
        <div>
          <dt>Marca UTC</dt>
          <dd className="trace-logs-review__mono">{entry.timestamp_utc}</dd>
        </div>
        <div>
          <dt>Offset original</dt>
          <dd className="trace-logs-review__mono">
            {formatUtcOffset(entry.timestamp_offset_minutes)}
          </dd>
        </div>
        <div>
          <dt>at_ms</dt>
          <dd className="trace-logs-review__mono">{entry.at_ms} ms</dd>
        </div>
        <div>
          <dt>Fuente</dt>
          <dd className="trace-logs-review__mono">{entry.source_id}</dd>
        </div>
        <div>
          <dt>Nivel original</dt>
          <dd className="trace-logs-review__mono">{entry.original_level}</dd>
        </div>
      </dl>

      {entry.correlated_evidence.length > 0 ? (
        <section
          className="trace-logs-review__entry-evidence"
          aria-labelledby={evidenceTitleId}
        >
          <div className="trace-logs-review__evidence-head">
            <h4 id={evidenceTitleId} className="trace-logs-review__evidence-title">
              Evidencia correlacionada ({entry.correlated_evidence.length})
            </h4>
            {proximityActive ? (
              <span className="trace-logs-review__evidence-note">
                Correlación temporal; la proximidad no atribuye causalidad
              </span>
            ) : null}
          </div>
          {entry.correlated_evidence_truncated ? (
            <p className="trace-logs-review__inline-warning" role="note">
              Evidencia de proximidad truncada: se conservan como máximo 8 candidatos por
              entrada; los descartados no se muestran.
            </p>
          ) : null}
          <ul className="trace-logs-review__evidence-list">
            {entry.correlated_evidence.map((event, index) => (
              <li
                key={`${event.at_ms}-${event.kind}-${index}`}
                className="trace-logs-review__evidence-item"
              >
                <div className="trace-logs-review__evidence-main">
                  <span className="trace-logs-review__badge trace-logs-review__badge--kind">
                    {EVIDENCE_KIND_LABELS[event.kind]}
                  </span>
                  <span
                    className={
                      event.label
                        ? "trace-logs-review__evidence-label"
                        : "trace-logs-review__evidence-label trace-logs-review__evidence-label--empty"
                    }
                  >
                    {event.label ?? "Sin etiqueta"}
                  </span>
                  {event.label_truncated ? (
                    <span className="trace-logs-review__badge trace-logs-review__badge--warning">
                      Etiqueta recortada
                    </span>
                  ) : null}
                </div>
                <div className="trace-logs-review__evidence-meta">
                  <span className="trace-logs-review__mono">Evento at_ms {event.at_ms}</span>
                  {event.match_kind ? (
                    <span>{EVIDENCE_MATCH_LABELS[event.match_kind]}</span>
                  ) : null}
                  {event.delta_ms !== undefined ? (
                    <span
                      className={`trace-logs-review__delta trace-logs-review__delta--${
                        event.delta_ms > 0
                          ? "before"
                          : event.delta_ms < 0
                            ? "after"
                            : "same"
                      }`}
                    >
                      <span className="trace-logs-review__mono">
                        {formatSignedDelta(event.delta_ms)}
                      </span>{" "}
                      · {describeDelta(event.delta_ms)}
                    </span>
                  ) : null}
                  {event.tie ? (
                    <span className="trace-logs-review__badge trace-logs-review__badge--tie">
                      Empate a distancia mínima
                    </span>
                  ) : null}
                </div>
              </li>
            ))}
          </ul>
        </section>
      ) : null}
    </article>
  );
}
