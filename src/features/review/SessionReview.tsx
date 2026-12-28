import { useEffect, useId, useMemo, useRef, useState } from "react";
import "./review.css";
import {
  ReviewContractError,
  validateInteractionSession,
  type ReviewableSession,
} from "./contract";
import { EventDetail } from "./EventDetail";
import { IconAlert, IconCheck, IconShield } from "./icons";
import type { SessionReviewProps } from "./integration";
import {
  copyReviewDraft,
  countReviewChars,
  markEventAsBug,
  normalizeReviewDraft,
  REVIEW_TEXT_MAX_CHARS,
  reviewDraftSignature,
  sanitizeReviewTextInput,
  setBugMarkerNote,
  unmarkEventAsBug,
  type SessionReviewDraft,
} from "./reviewDraft";
import { TimelinePanel } from "./TimelinePanel";

const DEFAULT_HEADING = "Revisión de sesión";

function clampInitialEventIndex(value: number | undefined, totalEvents: number): number {
  if (totalEvents <= 0) return 0;
  if (typeof value !== "number" || !Number.isFinite(value)) return 0;
  return Math.min(Math.max(Math.trunc(value), 0), totalEvents - 1);
}

function sessionIdentity(session: ReviewableSession): string {
  const firstEvent = session.events[0]?.at_ms ?? "";
  const lastEvent = session.events[session.events.length - 1]?.at_ms ?? "";
  return [
    session.session_id,
    session.captured_at,
    session.title,
    session.events.length,
    firstEvent,
    lastEvent,
    session.screenshots.length,
  ].join("\u0000");
}

function mergeClassNames(base: string, extra: string | undefined): string {
  return extra && extra.trim().length > 0 ? `${base} ${extra}` : base;
}

function SessionReviewFatal({
  heading,
  error,
  className,
}: {
  heading: string;
  error: unknown;
  className?: string;
}) {
  const headingId = useId();
  const path = error instanceof ReviewContractError ? error.path : "";
  const reason =
    error instanceof ReviewContractError
      ? error.reason
      : "La sesión no cumple el contrato local v0.2/v0.3.";

  return (
    <section className={mergeClassNames("trace-review", className)} aria-labelledby={headingId}>
      <div className="trace-review__fatal" role="alert">
        <span className="trace-review__fatal-icon" aria-hidden="true">
          <IconAlert size={20} />
        </span>
        <div className="trace-review__fatal-body">
          <p className="trace-review__eyebrow trace-review__eyebrow--small">
            TRACE · Revisión de sesión
          </p>
          <h2 id={headingId} className="trace-review__heading">
            {heading}
          </h2>
          <p className="trace-review__fatal-title">No se puede mostrar la revisión</p>
          <p className="trace-review__fatal-text">
            La sesión no cumple el contrato local v0.2/v0.3 y no se solicitan capturas al
            anfitrión.
          </p>
          <p className="trace-review__fatal-detail">
            {path ? <code>{path}</code> : null}
            {path ? " · " : null}
            {reason}
          </p>
        </div>
      </div>
    </section>
  );
}

function SessionReviewWorkspace({
  session,
  initialReview = null,
  loadScreenshot,
  onPersistReview,
  heading = DEFAULT_HEADING,
  className,
  initialEventIndex,
  onDirtyChange,
}: SessionReviewProps & { session: ReviewableSession }) {
  const headingId = useId();
  const outcomeTitleId = useId();
  const expectedId = useId();
  const observedId = useId();
  const expectedHelpId = useId();
  const observedHelpId = useId();

  const screenshotsById = useMemo(
    () => new Map(session.screenshots.map((screenshot) => [screenshot.id, screenshot])),
    [session],
  );
  const clickCount = useMemo(
    () =>
      session.events.reduce(
        (total, timelineEvent) => total + (timelineEvent.event.type === "click" ? 1 : 0),
        0,
      ),
    [session],
  );
  const uiaStats = useMemo(() => {
    let captured = 0;
    let degraded = 0;
    for (const timelineEvent of session.events) {
      if (timelineEvent.event.type !== "uia_observation") continue;
      if (timelineEvent.event.status === "captured" && timelineEvent.event.control) {
        captured += 1;
      } else {
        degraded += 1;
      }
    }
    return { captured, degraded };
  }, [session]);

  const incomingReview = useMemo(
    () => normalizeReviewDraft(initialReview, session),
    [initialReview, session],
  );
  const incomingSignature = useMemo(
    () => reviewDraftSignature(incomingReview),
    [incomingReview],
  );

  const [trackedIncomingSignature, setTrackedIncomingSignature] =
    useState(incomingSignature);
  const [draft, setDraft] = useState<SessionReviewDraft>(() => copyReviewDraft(incomingReview));
  const [baseline, setBaseline] = useState<SessionReviewDraft>(() =>
    copyReviewDraft(incomingReview),
  );
  const [selectedIndex, setSelectedIndex] = useState(() =>
    clampInitialEventIndex(initialEventIndex, session.events.length),
  );
  const [isSaving, setIsSaving] = useState(false);
  const [saveError, setSaveError] = useState<string | null>(null);
  const [justSaved, setJustSaved] = useState(false);

  const saveTokenRef = useRef(0);
  const mountedRef = useRef(true);

  // Sincroniza una revisión externa distinta sin perder la selección actual ni
  // las ediciones locales (incluidas las hechas mientras se guardaba).
  if (incomingSignature !== trackedIncomingSignature) {
    setTrackedIncomingSignature(incomingSignature);
    const draftSignatureNow = reviewDraftSignature(draft);
    const baselineSignatureNow = reviewDraftSignature(baseline);
    if (incomingSignature === draftSignatureNow) {
      setBaseline(copyReviewDraft(incomingReview));
    } else if (draftSignatureNow !== baselineSignatureNow || isSaving) {
      // Hay cambios locales sin guardar o un guardado en curso: no se pisan.
    } else {
      setDraft(copyReviewDraft(incomingReview));
      setBaseline(copyReviewDraft(incomingReview));
      setSaveError(null);
      setJustSaved(false);
    }
  }

  useEffect(() => {
    mountedRef.current = true;
    return () => {
      mountedRef.current = false;
      saveTokenRef.current += 1;
    };
  }, []);

  const currentSignature = useMemo(() => reviewDraftSignature(draft), [draft]);
  const baselineSignature = useMemo(() => reviewDraftSignature(baseline), [baseline]);
  const isDirty = currentSignature !== baselineSignature;

  const onDirtyChangeRef = useRef(onDirtyChange);
  useEffect(() => {
    onDirtyChangeRef.current = onDirtyChange;
  }, [onDirtyChange]);
  useEffect(() => {
    onDirtyChangeRef.current?.(isDirty);
  }, [isDirty]);

  const bugMarkersByIndex = useMemo(
    () => new Map(draft.bugMarkers.map((marker) => [marker.eventIndex, marker])),
    [draft.bugMarkers],
  );

  const selectedEvent = session.events[selectedIndex] ?? session.events[0];
  const selectedBugMarker = bugMarkersByIndex.get(selectedIndex);

  const applyDraftChange = (
    updater: (current: SessionReviewDraft) => SessionReviewDraft,
  ) => {
    setDraft(updater);
    setSaveError(null);
    setJustSaved(false);
  };

  const handleExpectedChange = (value: string) => {
    const sanitized = sanitizeReviewTextInput(value, REVIEW_TEXT_MAX_CHARS);
    applyDraftChange((current) => ({ ...current, expected: sanitized }));
  };

  const handleObservedChange = (value: string) => {
    const sanitized = sanitizeReviewTextInput(value, REVIEW_TEXT_MAX_CHARS);
    applyDraftChange((current) => ({ ...current, observed: sanitized }));
  };

  const handleToggleBug = () => {
    if (!selectedEvent) return;
    const eventIndex = selectedIndex;
    const atMs = selectedEvent.at_ms;
    applyDraftChange((current) =>
      current.bugMarkers.some((marker) => marker.eventIndex === eventIndex)
        ? unmarkEventAsBug(current, eventIndex)
        : markEventAsBug(current, eventIndex, atMs),
    );
  };

  const handleChangeBugNote = (note: string) => {
    const eventIndex = selectedIndex;
    applyDraftChange((current) => setBugMarkerNote(current, eventIndex, note));
  };

  const handleDiscard = () => {
    if (isSaving || !isDirty) return;
    setDraft(copyReviewDraft(baseline));
    setSaveError(null);
    setJustSaved(false);
  };

  const handleSave = () => {
    if (isSaving || !isDirty) return;
    const snapshot = copyReviewDraft(draft);
    const token = saveTokenRef.current + 1;
    saveTokenRef.current = token;
    setIsSaving(true);
    setSaveError(null);
    setJustSaved(false);

    Promise.resolve()
      .then(() => onPersistReview(snapshot))
      .then(() => {
        if (!mountedRef.current || saveTokenRef.current !== token) return;
        setBaseline(snapshot);
        setIsSaving(false);
        setJustSaved(true);
      })
      .catch(() => {
        if (!mountedRef.current || saveTokenRef.current !== token) return;
        setIsSaving(false);
        setSaveError("No se pudo guardar la revisión. Inténtalo de nuevo.");
      });
  };

  type SaveStatusKind = "clean" | "dirty" | "saving" | "saved" | "error";
  let saveStatus: { kind: SaveStatusKind; label: string };
  if (isSaving) {
    saveStatus = { kind: "saving", label: "Guardando…" };
  } else if (saveError) {
    saveStatus = { kind: "error", label: "No guardado" };
  } else if (isDirty) {
    saveStatus = { kind: "dirty", label: "Cambios sin guardar" };
  } else if (justSaved) {
    saveStatus = { kind: "saved", label: "Revisión guardada" };
  } else {
    saveStatus = { kind: "clean", label: "Sin cambios pendientes" };
  }

  const applicationText = session.application.version
    ? `${session.application.name} ${session.application.version}`
    : session.application.name;
  const rootClassName = mergeClassNames("trace-review", className);

  return (
    <section className={rootClassName} aria-labelledby={headingId}>
      <header className="trace-review__card trace-review__header-card">
        <div className="trace-review__header-main">
          <div className="trace-review__heading-block">
            <p className="trace-review__eyebrow">
              TRACE · Revisión v{session.contract_version}
            </p>
            <h2 id={headingId} className="trace-review__heading">
              {heading}
            </h2>
            <p className="trace-review__session-title" title={session.title}>
              {session.title}
            </p>
          </div>
          <div className="trace-review__actions">
            <span
              className={`trace-review__status trace-review__status--${saveStatus.kind}`}
              role="status"
              aria-live="polite"
            >
              {saveStatus.kind === "saved" ? (
                <IconCheck size={12} />
              ) : saveStatus.kind === "error" ? (
                <IconAlert size={12} />
              ) : saveStatus.kind === "saving" ? (
                <span className="trace-review__spinner trace-review__spinner--tiny" aria-hidden="true" />
              ) : (
                <span className="trace-review__status-dot" aria-hidden="true" />
              )}
              {saveStatus.label}
            </span>
            <button
              type="button"
              className="trace-review__btn trace-review__btn--outline"
              onClick={handleDiscard}
              disabled={!isDirty || isSaving}
            >
              Descartar cambios
            </button>
            <button
              type="button"
              className="trace-review__btn trace-review__btn--primary"
              onClick={handleSave}
              disabled={!isDirty || isSaving}
              aria-busy={isSaving}
            >
              {isSaving ? (
                <span className="trace-review__spinner trace-review__spinner--tiny" aria-hidden="true" />
              ) : (
                <IconCheck size={14} />
              )}
              {isSaving ? "Guardando…" : "Guardar revisión"}
            </button>
          </div>
        </div>

        <dl className="trace-review__meta-list">
          <div className="trace-review__meta-item">
            <dt>Sesión</dt>
            <dd className="trace-review__mono">{session.session_id}</dd>
          </div>
          <div className="trace-review__meta-item">
            <dt>Contrato</dt>
            <dd>
              v{session.contract_version}
              {session.contract_version === "0.3" ? " · UIA opt-in" : ""}
            </dd>
          </div>
          <div className="trace-review__meta-item">
            <dt>Aplicación</dt>
            <dd>{applicationText}</dd>
          </div>
          <div className="trace-review__meta-item">
            <dt>Entorno</dt>
            <dd>{session.environment.os_version}</dd>
          </div>
          <div className="trace-review__meta-item">
            <dt>Capturada (UTC)</dt>
            <dd className="trace-review__mono">{session.captured_at}</dd>
          </div>
          <div className="trace-review__meta-item">
            <dt>Contenido</dt>
            <dd>
              {session.events.length} eventos · {clickCount} clics · {session.screenshots.length}{" "}
              capturas
            </dd>
          </div>
          {session.contract_version === "0.3" ? (
            <div className="trace-review__meta-item">
              <dt>Observaciones UIA</dt>
              <dd>
                {uiaStats.captured} capturadas · {uiaStats.degraded} degradadas
              </dd>
            </div>
          ) : null}
          <div className="trace-review__meta-item">
            <dt>Bugs marcados</dt>
            <dd>{draft.bugMarkers.length}</dd>
          </div>
        </dl>
      </header>

      {saveError ? (
        <div className="trace-review__alert" role="alert">
          <IconAlert size={15} />
          <span>{saveError}</span>
        </div>
      ) : null}

      <div className="trace-review__grid">
        <TimelinePanel
          events={session.events}
          screenshotsById={screenshotsById}
          selectedIndex={selectedIndex}
          onSelect={setSelectedIndex}
          bugMarkersByIndex={bugMarkersByIndex}
        />

        <div className="trace-review__detail-column">
          {selectedEvent ? (
            <EventDetail
              timelineEvent={selectedEvent}
              eventIndex={selectedIndex}
              totalEvents={session.events.length}
              screenshotsById={screenshotsById}
              loadScreenshot={loadScreenshot}
              bugMarker={selectedBugMarker}
              onToggleBug={handleToggleBug}
              onChangeBugNote={handleChangeBugNote}
            />
          ) : null}

          <section
            className="trace-review__card trace-review__outcome"
            aria-labelledby={outcomeTitleId}
          >
            <div className="trace-review__card-head">
              <div>
                <p className="trace-review__eyebrow trace-review__eyebrow--small">Evaluación</p>
                <h3 id={outcomeTitleId} className="trace-review__card-title">
                  Resultado esperado y observado
                </h3>
              </div>
              <span className="trace-review__chip">Borrador de revisión</span>
            </div>
            <p className="trace-review__card-lead">
              Edita lo que se esperaba y lo que se observó. Se guarda con la revisión, sin
              modificar la sesión exportada.
            </p>
            <div className="trace-review__outcome-grid">
              <div className="trace-review__field">
                <div className="trace-review__field-head">
                  <label className="trace-review__field-label" htmlFor={expectedId}>
                    Resultado esperado
                  </label>
                  <span className="trace-review__counter" aria-hidden="true">
                    {countReviewChars(draft.expected)}/{REVIEW_TEXT_MAX_CHARS}
                  </span>
                </div>
                <textarea
                  id={expectedId}
                  className="trace-review__textarea"
                  value={draft.expected}
                  onChange={(changeEvent) => handleExpectedChange(changeEvent.target.value)}
                  placeholder="Describe el comportamiento esperado…"
                  rows={6}
                  aria-describedby={expectedHelpId}
                  spellCheck
                />
                <p id={expectedHelpId} className="trace-review__field-help">
                  Lo que debería ocurrir según el criterio de la prueba. Máximo{" "}
                  {REVIEW_TEXT_MAX_CHARS} caracteres.
                </p>
              </div>

              <div className="trace-review__field">
                <div className="trace-review__field-head">
                  <label className="trace-review__field-label" htmlFor={observedId}>
                    Resultado observado
                  </label>
                  <span className="trace-review__counter" aria-hidden="true">
                    {countReviewChars(draft.observed)}/{REVIEW_TEXT_MAX_CHARS}
                  </span>
                </div>
                <textarea
                  id={observedId}
                  className="trace-review__textarea"
                  value={draft.observed}
                  onChange={(changeEvent) => handleObservedChange(changeEvent.target.value)}
                  placeholder="Describe lo que se observó realmente…"
                  rows={6}
                  aria-describedby={observedHelpId}
                  spellCheck
                />
                <p id={observedHelpId} className="trace-review__field-help">
                  Lo que se observó durante la sesión. Máximo {REVIEW_TEXT_MAX_CHARS}{" "}
                  caracteres.
                </p>
              </div>
            </div>
          </section>
        </div>
      </div>

      <p className="trace-review__privacy-note">
        <IconShield size={14} />
        <span>
          Las capturas se solicitan al anfitrión solo por ID validado del catálogo; esta vista
          no lee rutas ni archivos. La revisión se persiste mediante el callback del anfitrión,
          separada de la sesión exportada.
        </span>
      </p>
    </section>
  );
}

/**
 * Componente reutilizable de revisión de una sesión TRACE v0.2/v0.3 en español.
 * Valida la sesión, muestra la línea temporal, datos UIA, capturas por ID y
 * edición de revisión; toda persistencia e imagen pasa por props del anfitrión.
 */
export function SessionReview(props: SessionReviewProps) {
  const validation = useMemo(() => {
    try {
      return { ok: true as const, session: validateInteractionSession(props.session) };
    } catch (error) {
      return { ok: false as const, error };
    }
  }, [props.session]);

  if (!validation.ok) {
    return (
      <SessionReviewFatal
        heading={props.heading ?? DEFAULT_HEADING}
        error={validation.error}
        className={props.className}
      />
    );
  }

  return (
    <SessionReviewWorkspace
      key={sessionIdentity(validation.session)}
      {...props}
      session={validation.session}
    />
  );
}
