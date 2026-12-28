import { useId } from "react";
import type {
  AfterCaptureInfo,
  ReviewableTimelineEvent,
  ScreenshotReference,
  UiaControl,
  UiaObservationEvent,
} from "./contract";
import {
  afterCaptureShortLabel,
  clickHitLabel,
  describeUiaCaptureStatus,
  describeUnlinkedAfterCapture,
  formatOffset,
  markerKindLabel,
  pointerButtonLabel,
  uiaCaptureStatusLabel,
  uiaNameOmissionLabel,
  uiaStateLabels,
} from "./format";
import {
  IconAlert,
  IconBug,
  IconCheck,
  IconImage,
  IconInfo,
} from "./icons";
import type { ScreenshotImageLoader } from "./integration";
import { countReviewChars, REVIEW_BUG_NOTE_MAX_CHARS, type ReviewBugMarker } from "./reviewDraft";
import { ReviewScreenshot } from "./ReviewScreenshot";

export interface EventDetailProps {
  timelineEvent: ReviewableTimelineEvent;
  eventIndex: number;
  totalEvents: number;
  screenshotsById: ReadonlyMap<string, ScreenshotReference>;
  loadScreenshot?: ScreenshotImageLoader;
  bugMarker?: ReviewBugMarker;
  onToggleBug: () => void;
  onChangeBugNote: (note: string) => void;
}

function UiaControlBody({ control }: { control: UiaControl }) {
  const stateLabels = uiaStateLabels(control.state);
  return (
    <>
      <div className="trace-review__uia-control-head">
        <span className="trace-review__kind-badge trace-review__kind-badge--uia">
          {control.control_type}
        </span>
        <span className="trace-review__uia-control-caption">
          Control UIA identificado · solo metadatos seguros, sin valores ni texto introducido
        </span>
      </div>
      <dl className="trace-review__facts">
        <div className="trace-review__fact">
          <dt>Tipo de control</dt>
          <dd className="trace-review__mono">{control.control_type}</dd>
        </div>
        <div className="trace-review__fact">
          <dt>AutomationId</dt>
          <dd className="trace-review__mono">
            {control.automation_id ?? "No disponible"}
          </dd>
        </div>
        <div className="trace-review__fact">
          <dt>Nombre seguro</dt>
          <dd>
            {control.name
              ? `«${control.name}»`
              : control.name_omitted
                ? uiaNameOmissionLabel(control.name_omitted)
                : "No disponible"}
          </dd>
        </div>
        <div className="trace-review__fact">
          <dt>Rectángulo relativo</dt>
          <dd className="trace-review__mono">
            x={control.rect.x}, y={control.rect.y} · {control.rect.width}×{control.rect.height} px
          </dd>
        </div>
      </dl>
      <div className="trace-review__uia-state-block">
        <p className="trace-review__uia-state-title">Estado del control</p>
        <ul className="trace-review__uia-state-list" aria-label="Estado del control UIA">
          {stateLabels.map((label) => (
            <li key={label} className="trace-review__uia-state-chip">
              {label}
            </li>
          ))}
        </ul>
      </div>
    </>
  );
}

function UiaObservationBody({ event }: { event: UiaObservationEvent }) {
  if (event.status === "captured" && event.control) {
    return <UiaControlBody control={event.control} />;
  }
  if (event.status === "captured") {
    return (
      <div className="trace-review__notice trace-review__notice--danger" role="alert">
        <IconAlert size={15} />
        <span>La observación consta como capturada pero no incluye un control asociado.</span>
      </div>
    );
  }
  const copy = describeUiaCaptureStatus(event.status);
  return (
    <div className={`trace-review__uia-degraded trace-review__uia-degraded--${copy.tone}`}>
      {copy.tone === "danger" ? <IconAlert size={22} /> : <IconInfo size={22} />}
      <div className="trace-review__uia-degraded-body">
        <strong>{copy.title}</strong>
        <span>{copy.description}</span>
        <span className="trace-review__uia-degraded-note">
          Sin control asociado: la observación se degradó explícitamente y no se inventa un
          control ni se reutiliza el de otro clic.
        </span>
        <code className="trace-review__status-code">{event.status}</code>
      </div>
    </div>
  );
}

function afterFactText(after: AfterCaptureInfo): string {
  if (after.status === "linked") {
    if (after.screenshot_id && after.captured_at_ms !== undefined) {
      return `${after.screenshot_id} · ${formatOffset(after.captured_at_ms)}`;
    }
    return "Vinculada (sin datos completos)";
  }
  return `No vinculada (${after.status})`;
}

export function EventDetail({
  timelineEvent,
  eventIndex,
  totalEvents,
  screenshotsById,
  loadScreenshot,
  bugMarker,
  onToggleBug,
  onChangeBugNote,
}: EventDetailProps) {
  const detailTitleId = useId();
  const noteId = useId();
  const noteHelpId = useId();

  const event = timelineEvent.event;
  const marked = bugMarker !== undefined;
  const time = formatOffset(timelineEvent.at_ms);

  let heading = "";
  let subtitle: string | null = null;
  switch (event.type) {
    case "marker":
      heading = `Marcador · ${markerKindLabel(event.kind)}`;
      break;
    case "screenshot":
      heading = `Captura «${event.screenshot_id}»`;
      break;
    case "click":
      heading = pointerButtonLabel(event.button);
      subtitle = `x=${event.x}, y=${event.y} · Zona: ${clickHitLabel(event.hit).toLowerCase()} · Objetivo ${event.target_width}×${event.target_height} px`;
      break;
    case "uia_observation":
      heading = `Observación UIA · ${uiaCaptureStatusLabel(event.status)}`;
      subtitle = `Asociada al clic ${event.click_event_id}`;
      break;
  }

  return (
    <section className="trace-review__card trace-review__detail" aria-labelledby={detailTitleId}>
      <div className="trace-review__detail-head">
        <div className="trace-review__detail-title-block">
          <p className="trace-review__eyebrow trace-review__eyebrow--small">Evento seleccionado</p>
          <div className="trace-review__detail-title-row">
            <span className="trace-review__index-chip">
              #{eventIndex + 1} de {totalEvents}
            </span>
            <h3 id={detailTitleId} className="trace-review__detail-title">
              {heading}
            </h3>
          </div>
          {timelineEvent.event_id ? (
            <p className="trace-review__detail-subtitle">
              <span className="trace-review__mono-chip" title="Identificador estable del evento">
                {timelineEvent.event_id}
              </span>
              {subtitle ? ` · ${subtitle}` : ""}
            </p>
          ) : subtitle ? (
            <p className="trace-review__detail-subtitle">{subtitle}</p>
          ) : null}
        </div>
        <div className="trace-review__detail-side">
          {marked ? (
            <span className="trace-review__badge trace-review__badge--bug">
              <IconBug size={11} />
              Bug marcado
            </span>
          ) : null}
          <span
            className="trace-review__time-chip"
            title="Offset monotónico desde el inicio de la sesión"
          >
            {time}
          </span>
        </div>
      </div>

      {event.type === "marker" ? (
        <div className="trace-review__marker-body">
          <span className={`trace-review__kind-badge trace-review__kind-badge--${event.kind}`}>
            {markerKindLabel(event.kind)}
          </span>
          <p className="trace-review__event-text">{event.label}</p>
        </div>
      ) : null}

      {event.type === "screenshot"
        ? (() => {
            const screenshot = screenshotsById.get(event.screenshot_id);
            if (!screenshot) {
              return (
                <div className="trace-review__notice trace-review__notice--danger" role="alert">
                  <IconAlert size={15} />
                  <span>La captura referenciada no existe en el catálogo validado.</span>
                </div>
              );
            }
            return (
              <ReviewScreenshot
                key={screenshot.id}
                screenshot={screenshot}
                loadScreenshot={loadScreenshot}
                size="wide"
              />
            );
          })()
        : null}

      {event.type === "uia_observation" ? <UiaObservationBody event={event} /> : null}

      {event.type === "click"
        ? (() => {
            const beforeId = event.before_screenshot_id;
            const beforeScreenshot = beforeId ? screenshotsById.get(beforeId) : undefined;
            const after = event.after_capture;
            const afterScreenshot =
              after.status === "linked" && after.screenshot_id
                ? screenshotsById.get(after.screenshot_id)
                : undefined;
            const unlinkedCopy =
              after.status === "linked" ? null : describeUnlinkedAfterCapture(after.status);

            return (
              <>
                <div className="trace-review__photos">
                  <div className="trace-review__photo-panel">
                    <div className="trace-review__photo-head">
                      <span className="trace-review__photo-label">Antes</span>
                      {beforeId ? (
                        <span className="trace-review__mono-chip" title={beforeId}>
                          {beforeId}
                        </span>
                      ) : (
                        <span className="trace-review__photo-state">Sin captura</span>
                      )}
                    </div>
                    {beforeScreenshot ? (
                      <ReviewScreenshot
                        key={`before:${beforeScreenshot.id}`}
                        screenshot={beforeScreenshot}
                        loadScreenshot={loadScreenshot}
                        size="compact"
                      />
                    ) : (
                      <div className="trace-review__empty-photo">
                        <IconImage size={22} />
                        <strong>
                          {beforeId ? "Captura previa no disponible" : "Sin captura previa"}
                        </strong>
                        <span>
                          {beforeId
                            ? "La captura referenciada no está en el catálogo validado."
                            : "El clic no tiene una captura confirmada anterior en la línea temporal."}
                        </span>
                      </div>
                    )}
                  </div>

                  <div className="trace-review__photo-panel trace-review__photo-panel--after">
                    <div className="trace-review__photo-head">
                      <span className="trace-review__photo-label">Después</span>
                      {after.status === "linked" ? (
                        after.screenshot_id && after.captured_at_ms !== undefined ? (
                          <span
                            className="trace-review__mono-chip"
                            title={`${after.screenshot_id} · ${formatOffset(after.captured_at_ms)}`}
                          >
                            {after.screenshot_id} · {formatOffset(after.captured_at_ms)}
                          </span>
                        ) : (
                          <span className="trace-review__photo-state">Vinculada</span>
                        )
                      ) : (
                        <span
                          className={`trace-review__after-tag trace-review__after-tag--${unlinkedCopy?.tone ?? "warning"}`}
                        >
                          {afterCaptureShortLabel(after.status)}
                        </span>
                      )}
                    </div>

                    {after.status === "linked" ? (
                      afterScreenshot ? (
                        <ReviewScreenshot
                          key={`after:${afterScreenshot.id}`}
                          screenshot={afterScreenshot}
                          loadScreenshot={loadScreenshot}
                          size="compact"
                        />
                      ) : (
                        <div className="trace-review__empty-photo trace-review__empty-photo--error">
                          <IconAlert size={22} />
                          <strong>Captura posterior no disponible</strong>
                          <span>
                            La captura vinculada no está en el catálogo validado; no se
                            muestra ninguna imagen sustituta.
                          </span>
                        </div>
                      )
                    ) : unlinkedCopy ? (
                      <div
                        className={`trace-review__after-state trace-review__after-state--${unlinkedCopy.tone}`}
                      >
                        {unlinkedCopy.tone === "ambiguous" ? (
                          <IconAlert size={22} />
                        ) : unlinkedCopy.tone === "danger" ? (
                          <IconAlert size={22} />
                        ) : (
                          <IconInfo size={22} />
                        )}
                        <strong>{unlinkedCopy.title}</strong>
                        <span>{unlinkedCopy.description}</span>
                        <code className="trace-review__status-code">{after.status}</code>
                      </div>
                    ) : null}
                  </div>
                </div>

                <dl className="trace-review__facts">
                  <div className="trace-review__fact">
                    <dt>Botón</dt>
                    <dd>{event.button === "left" ? "Izquierdo" : "Derecho"}</dd>
                  </div>
                  <div className="trace-review__fact">
                    <dt>Zona</dt>
                    <dd>{clickHitLabel(event.hit)}</dd>
                  </div>
                  <div className="trace-review__fact">
                    <dt>Posición relativa</dt>
                    <dd className="trace-review__mono">
                      x={event.x}, y={event.y}
                    </dd>
                  </div>
                  <div className="trace-review__fact">
                    <dt>Objetivo en el clic</dt>
                    <dd className="trace-review__mono">
                      {event.target_width}×{event.target_height} px
                    </dd>
                  </div>
                  <div className="trace-review__fact">
                    <dt>Captura previa</dt>
                    <dd className="trace-review__mono">
                      {event.before_screenshot_id ?? "No disponible"}
                    </dd>
                  </div>
                  <div className="trace-review__fact">
                    <dt>Captura posterior</dt>
                    <dd className="trace-review__mono">{afterFactText(after)}</dd>
                  </div>
                  <div className="trace-review__fact">
                    <dt>Observación UIA</dt>
                    <dd className="trace-review__mono">
                      {event.uia_observation_id ?? "No aplica (v0.2)"}
                    </dd>
                  </div>
                </dl>
              </>
            );
          })()
        : null}

      <div
        className={`trace-review__bug-box${marked ? " trace-review__bug-box--marked" : ""}`}
      >
        <div className="trace-review__bug-head">
          <div className="trace-review__bug-copy">
            <span className="trace-review__bug-title">
              <IconBug size={14} />
              Marca de bug
            </span>
            <p className="trace-review__bug-help">
              {marked
                ? "Este evento está marcado como bug en la revisión."
                : "Señala este evento si aquí se manifiesta el bug que estás revisando."}
            </p>
          </div>
          <button
            type="button"
            className={`trace-review__btn trace-review__btn--compact ${
              marked ? "trace-review__btn--bug-active" : "trace-review__btn--outline"
            }`}
            aria-pressed={marked}
            onClick={onToggleBug}
          >
            {marked ? <IconCheck size={13} /> : <IconBug size={13} />}
            {marked ? "Quitar marca de bug" : "Marcar como bug"}
          </button>
        </div>

        {marked && bugMarker ? (
          <div className="trace-review__bug-note">
            <label className="trace-review__bug-note-label" htmlFor={noteId}>
              Nota del bug (opcional)
            </label>
            <div className="trace-review__bug-note-row">
              <input
                id={noteId}
                className="trace-review__input"
                type="text"
                value={bugMarker.note}
                onChange={(changeEvent) => onChangeBugNote(changeEvent.target.value)}
                placeholder="Describe brevemente lo que falla en este evento"
                autoComplete="off"
                spellCheck
                aria-describedby={noteHelpId}
              />
              <span className="trace-review__counter">
                {countReviewChars(bugMarker.note)}/{REVIEW_BUG_NOTE_MAX_CHARS}
              </span>
            </div>
            <p id={noteHelpId} className="trace-review__field-help">
              Máximo {REVIEW_BUG_NOTE_MAX_CHARS} caracteres en una línea. Se guarda con la
              revisión.
            </p>
          </div>
        ) : null}
      </div>
    </section>
  );
}
