import { useEffect, useId, useRef } from "react";
import type { KeyboardEvent } from "react";
import type { ReviewableTimelineEvent, ScreenshotReference } from "./contract";
import { formatOffset, summarizeEvent } from "./format";
import {
  IconBug,
  IconCamera,
  IconChevronLeft,
  IconChevronRight,
  IconCursor,
  IconFirst,
  IconFlag,
  IconInfo,
  IconLast,
} from "./icons";
import type { ReviewBugMarker } from "./reviewDraft";

/** Número máximo de filas renderizadas a la vez; el contrato admite hasta 10 000 eventos. */
export const TIMELINE_WINDOW_SIZE = 80;

export interface TimelinePanelProps {
  events: readonly ReviewableTimelineEvent[];
  screenshotsById: ReadonlyMap<string, ScreenshotReference>;
  selectedIndex: number;
  onSelect: (index: number) => void;
  bugMarkersByIndex: ReadonlyMap<number, ReviewBugMarker>;
}

export function TimelinePanel({
  events,
  screenshotsById,
  selectedIndex,
  onSelect,
  bugMarkersByIndex,
}: TimelinePanelProps) {
  const titleId = useId();
  const hintId = useId();
  const listRef = useRef<HTMLOListElement>(null);
  const focusSelectedRef = useRef(false);

  const total = events.length;
  const selected = Math.min(Math.max(selectedIndex, 0), Math.max(0, total - 1));
  const windowStart =
    total <= TIMELINE_WINDOW_SIZE
      ? 0
      : Math.min(
          Math.max(selected - Math.floor(TIMELINE_WINDOW_SIZE / 2), 0),
          total - TIMELINE_WINDOW_SIZE,
        );
  const windowEnd = Math.min(total, windowStart + TIMELINE_WINDOW_SIZE);
  const visibleEvents = events.slice(windowStart, windowEnd);
  const bugCount = bugMarkersByIndex.size;

  useEffect(() => {
    const list = listRef.current;
    if (!list) return;
    const selectedButton = list.querySelector<HTMLButtonElement>(
      `button[data-event-index="${selected}"]`,
    );
    if (!selectedButton) return;
    if (typeof selectedButton.scrollIntoView === "function") {
      selectedButton.scrollIntoView({ block: "nearest" });
    }
    if (focusSelectedRef.current) {
      focusSelectedRef.current = false;
      selectedButton.focus({ preventScroll: true });
    }
  }, [selected, windowStart]);

  const moveSelection = (nextIndex: number, focusRow: boolean) => {
    if (total === 0) return;
    const clamped = Math.min(Math.max(nextIndex, 0), total - 1);
    if (clamped === selected) return;
    if (focusRow) focusSelectedRef.current = true;
    onSelect(clamped);
  };

  const handleListKeyDown = (event: KeyboardEvent<HTMLOListElement>) => {
    let nextIndex: number | null = null;
    switch (event.key) {
      case "ArrowDown":
        nextIndex = selected + 1;
        break;
      case "ArrowUp":
        nextIndex = selected - 1;
        break;
      case "Home":
        nextIndex = 0;
        break;
      case "End":
        nextIndex = total - 1;
        break;
      default:
        return;
    }
    event.preventDefault();
    moveSelection(nextIndex, true);
  };

  return (
    <section className="trace-review__card trace-review__timeline" aria-labelledby={titleId}>
      <div className="trace-review__card-head">
        <div>
          <p className="trace-review__eyebrow trace-review__eyebrow--small">Sesión</p>
          <h3 id={titleId} className="trace-review__card-title">
            Línea temporal
          </h3>
        </div>
        <div className="trace-review__chip-row">
          <span className="trace-review__chip">
            {total} {total === 1 ? "evento" : "eventos"}
          </span>
          {bugCount > 0 ? (
            <span className="trace-review__chip trace-review__chip--danger">
              <IconBug size={11} />
              {bugCount} {bugCount === 1 ? "bug" : "bugs"}
            </span>
          ) : null}
        </div>
      </div>

      <div className="trace-review__timeline-nav">
        <button
          type="button"
          className="trace-review__icon-btn"
          onClick={() => moveSelection(0, false)}
          disabled={selected <= 0}
          aria-label="Primer evento"
          title="Primer evento"
        >
          <IconFirst size={14} />
        </button>
        <button
          type="button"
          className="trace-review__icon-btn"
          onClick={() => moveSelection(selected - 1, false)}
          disabled={selected <= 0}
          aria-label="Evento anterior"
          title="Evento anterior"
        >
          <IconChevronLeft size={15} />
        </button>
        <span className="trace-review__timeline-position" aria-live="polite">
          {total > 0 ? (
            <>
              Evento <strong>{selected + 1}</strong> de {total}
            </>
          ) : (
            "Sin eventos"
          )}
        </span>
        <button
          type="button"
          className="trace-review__icon-btn"
          onClick={() => moveSelection(selected + 1, false)}
          disabled={selected >= total - 1}
          aria-label="Evento siguiente"
          title="Evento siguiente"
        >
          <IconChevronRight size={15} />
        </button>
        <button
          type="button"
          className="trace-review__icon-btn"
          onClick={() => moveSelection(total - 1, false)}
          disabled={selected >= total - 1}
          aria-label="Último evento"
          title="Último evento"
        >
          <IconLast size={14} />
        </button>
      </div>

      <ol
        ref={listRef}
        className="trace-review__timeline-list"
        aria-labelledby={titleId}
        aria-describedby={hintId}
        onKeyDown={handleListKeyDown}
      >
        {visibleEvents.map((timelineEvent, offset) => {
          const index = windowStart + offset;
          const isSelected = index === selected;
          const bugMarker = bugMarkersByIndex.get(index);
          const summary = summarizeEvent(timelineEvent.event, screenshotsById);
          const eventType = timelineEvent.event.type;
          const time = formatOffset(timelineEvent.at_ms);
          return (
            <li key={`${index}:${timelineEvent.at_ms}:${timelineEvent.event_id ?? ""}`}>
              <button
                type="button"
                data-event-index={index}
                className={`trace-review__event-row${
                  isSelected ? " trace-review__event-row--selected" : ""
                }${bugMarker ? " trace-review__event-row--bug" : ""}`}
                aria-current={isSelected ? "step" : undefined}
                onClick={() => onSelect(index)}
                title={`${time} · ${summary.typeLabel}: ${summary.title}`}
              >
                <span className="trace-review__event-time">{time}</span>
                <span
                  className={`trace-review__event-icon trace-review__event-icon--${eventType}`}
                >
                  {eventType === "marker" ? (
                    <IconFlag size={13} />
                  ) : eventType === "screenshot" ? (
                    <IconCamera size={13} />
                  ) : eventType === "uia_observation" ? (
                    <IconInfo size={13} />
                  ) : (
                    <IconCursor size={13} />
                  )}
                </span>
                <span className="trace-review__event-body">
                  <span className="trace-review__event-top">
                    <span className="trace-review__event-type">{summary.typeLabel}</span>
                    {bugMarker ? (
                      <span className="trace-review__bug-pill">
                        <IconBug size={10} />
                        Bug
                      </span>
                    ) : null}
                  </span>
                  <span className="trace-review__event-title">{summary.title}</span>
                  {summary.meta ? (
                    <span className="trace-review__event-meta">{summary.meta}</span>
                  ) : null}
                </span>
              </button>
            </li>
          );
        })}
      </ol>

      <p id={hintId} className="trace-review__timeline-foot">
        {total > TIMELINE_WINDOW_SIZE ? (
          <span>
            Mostrando {windowStart + 1}–{windowEnd} de {total} eventos.{" "}
          </span>
        ) : null}
        <span>Usa ↑/↓ o Inicio/Fin para recorrer la línea temporal.</span>
      </p>
    </section>
  );
}
