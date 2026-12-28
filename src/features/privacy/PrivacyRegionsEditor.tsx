import {
  useEffect,
  useId,
  useMemo,
  useRef,
  useState,
  type ChangeEvent,
  type KeyboardEvent as ReactKeyboardEvent,
  type PointerEvent as ReactPointerEvent,
} from "react";
import "./privacy.css";
import {
  MAX_REGIONS,
  PrivacyContractError,
  clientToImagePoint,
  createRegionConfirmation,
  imageRectFromPoints,
  isPixelRegionInsideImage,
  normalizePrivacySuggestions,
  pixelRectsEqual,
  validatePrivacyScreenshot,
  type ImagePoint,
  type NormalizedPrivacySuggestion,
  type PixelRegion,
  type PrivacyScreenshot,
  type StageMetrics,
} from "./contract";
import {
  PRIVACY_CONFIRM_ERROR_MESSAGE,
  PRIVACY_LIMIT_MESSAGE,
  formatDimensions,
  formatIgnoredSuggestions,
  formatRegionCount,
  formatRegionOrdinal,
  formatRegionSummary,
  formatRegionsWord,
} from "./format";
import {
  IconAlert,
  IconCheck,
  IconImage,
  IconPlus,
  IconShield,
  IconTrash,
  IconUndo,
} from "./icons";
import type {
  ConfirmPrivacyRegionsHandler,
  PrivacyEditorStateHandler,
  PrivacyRegionsEditorProps,
} from "./integration";
import {
  createCenteredRegion,
  moveRegionRect,
  resizeRegionRect,
  updateRegionField,
  type RegionField,
} from "./model";

const DEFAULT_HEADING = "Regiones sensibles de la captura";
const MAX_HISTORY_DEPTH = 80;

type RegionSource = "manual" | "uia";

interface EditableRegion {
  id: string;
  rect: PixelRegion;
  source: RegionSource;
  suggestionKey: string | null;
}

interface HistoryEntry {
  regions: EditableRegion[];
  selectedId: string | null;
}

interface EditorState {
  regions: EditableRegion[];
  selectedId: string | null;
  history: HistoryEntry[];
  nextId: number;
  checked: boolean;
  confirmed: boolean;
  notice: string | null;
  confirmError: string | null;
}

interface NewRegionSpec {
  rect: PixelRegion;
  source: RegionSource;
  suggestionKey?: string | null;
}

interface EditorValidationOk {
  ok: true;
  screenshot: PrivacyScreenshot;
  suggestions: NormalizedPrivacySuggestion[];
  ignoredSuggestions: number;
}

interface EditorValidationError {
  ok: false;
  path: string;
  reason: string;
}

type EditorValidation = EditorValidationOk | EditorValidationError;

interface DragDraft {
  start: ImagePoint;
  current: ImagePoint;
}

interface ActiveDrag {
  pointerId: number;
  start: ImagePoint;
  stage: StageMetrics;
}

function mergeClassNames(base: string, extra: string | undefined): string {
  return extra && extra.trim().length > 0 ? `${base} ${extra}` : base;
}

function createInitialState(
  screenshot: PrivacyScreenshot,
  initialRegions: readonly PixelRegion[] | undefined,
  initiallyConfirmed: boolean,
): EditorState {
  const regions: EditableRegion[] = [];
  let allValid = true;
  if (initialRegions) {
    for (const rect of initialRegions) {
      if (
        regions.length >= MAX_REGIONS ||
        !isPixelRegionInsideImage(rect, screenshot.width, screenshot.height)
      ) {
        allValid = false;
        continue;
      }
      regions.push({
        id: `region-${regions.length + 1}`,
        rect: { x: rect.x, y: rect.y, width: rect.width, height: rect.height },
        source: "manual",
        suggestionKey: null,
      });
    }
  }
  const confirmed = initiallyConfirmed && allValid;
  return {
    regions,
    selectedId: regions.length > 0 ? regions[regions.length - 1]!.id : null,
    history: [],
    nextId: regions.length + 1,
    checked: confirmed,
    confirmed,
    notice: null,
    confirmError: null,
  };
}

function validateEditorProps(screenshot: unknown, suggestions: unknown): EditorValidation {
  try {
    const validatedScreenshot = validatePrivacyScreenshot(screenshot);
    const normalized = normalizePrivacySuggestions(
      suggestions,
      validatedScreenshot.width,
      validatedScreenshot.height,
    );
    return {
      ok: true,
      screenshot: validatedScreenshot,
      suggestions: normalized.suggestions,
      ignoredSuggestions: normalized.ignored,
    };
  } catch (error) {
    if (error instanceof PrivacyContractError) {
      return { ok: false, path: error.path, reason: error.reason };
    }
    return {
      ok: false,
      path: "",
      reason: "la captura o las sugerencias no cumplen el contrato local de trace-privacy",
    };
  }
}

function pushHistory(history: HistoryEntry[], entry: HistoryEntry): HistoryEntry[] {
  return [...history, entry].slice(-MAX_HISTORY_DEPTH);
}

function invalidationSuffix(state: EditorState): string {
  return state.confirmed || state.checked
    ? " La confirmación quedó invalidada; vuelve a confirmar."
    : "";
}

function commitState(
  current: EditorState,
  nextRegions: EditableRegion[],
  nextSelectedId: string | null,
  message: string,
): EditorState {
  return {
    ...current,
    regions: nextRegions,
    selectedId: nextSelectedId,
    history: pushHistory(current.history, {
      regions: current.regions,
      selectedId: current.selectedId,
    }),
    checked: false,
    confirmed: false,
    confirmError: null,
    notice: `${message}${invalidationSuffix(current)}`,
  };
}

function appendRegionsState(
  current: EditorState,
  additions: readonly NewRegionSpec[],
  buildMessage: (accepted: number, total: number, truncated: boolean) => string,
): EditorState {
  if (additions.length === 0) return current;
  const room = MAX_REGIONS - current.regions.length;
  if (room <= 0) {
    return { ...current, notice: PRIVACY_LIMIT_MESSAGE };
  }
  const accepted = additions.slice(0, room);
  const truncated = accepted.length < additions.length;
  let nextId = current.nextId;
  const created: EditableRegion[] = accepted.map((item) => {
    const id = `region-${nextId}`;
    nextId += 1;
    return {
      id,
      rect: item.rect,
      source: item.source,
      suggestionKey: item.suggestionKey ?? null,
    };
  });
  const selectedId = created[created.length - 1]!.id;
  const message = buildMessage(accepted.length, additions.length, truncated);
  const committed = commitState(
    current,
    [...current.regions, ...created],
    selectedId,
    message,
  );
  return { ...committed, nextId };
}

function PrivacyRegionsFatal({
  heading,
  path,
  reason,
  className,
}: {
  heading: string;
  path: string;
  reason: string;
  className?: string;
}) {
  const headingId = useId();
  return (
    <section
      className={mergeClassNames("trace-privacy", className)}
      aria-labelledby={headingId}
    >
      <div className="trace-privacy__fatal" role="alert" data-role="fatal">
        <span className="trace-privacy__fatal-icon" aria-hidden="true">
          <IconAlert size={20} />
        </span>
        <div className="trace-privacy__fatal-body">
          <p className="trace-privacy__eyebrow trace-privacy__eyebrow--small">
            TRACE · Privacidad de capturas
          </p>
          <h2 id={headingId} className="trace-privacy__heading">
            {heading}
          </h2>
          <p className="trace-privacy__fatal-title">
            No se puede preparar el editor de regiones sensibles
          </p>
          <p className="trace-privacy__fatal-text">
            La captura o las sugerencias aportadas por el anfitrión no cumplen el
            contrato local de <code>trace-privacy</code>. No se entregan regiones ni
            se modifica la captura.
          </p>
          <p className="trace-privacy__fatal-detail">
            {path ? <code>{path}</code> : null}
            {path ? " · " : null}
            {reason}
          </p>
        </div>
      </div>
    </section>
  );
}

interface WorkspaceProps {
  screenshot: PrivacyScreenshot;
  suggestions: readonly NormalizedPrivacySuggestion[];
  ignoredSuggestions: number;
  onConfirmRegions: ConfirmPrivacyRegionsHandler;
  onStateChange?: PrivacyEditorStateHandler;
  initialRegions?: readonly PixelRegion[];
  initiallyConfirmed?: boolean;
  heading: string;
  className?: string;
}

function PrivacyRegionsWorkspace({
  screenshot,
  suggestions,
  ignoredSuggestions,
  onConfirmRegions,
  onStateChange,
  initialRegions,
  initiallyConfirmed = false,
  heading,
  className,
}: WorkspaceProps) {
  const baseId = useId();
  const headingId = `${baseId}-heading`;
  const previewTitleId = `${baseId}-preview-title`;
  const canvasHelpId = `${baseId}-canvas-help`;
  const regionsTitleId = `${baseId}-regions-title`;
  const regionsHelpId = `${baseId}-regions-help`;
  const suggestionsTitleId = `${baseId}-suggestions-title`;
  const confirmationTitleId = `${baseId}-confirmation-title`;
  const confirmationCheckboxId = `${baseId}-confirm-checkbox`;
  const confirmHelpId = `${baseId}-confirm-help`;

  const [state, setState] = useState<EditorState>(() =>
    createInitialState(screenshot, initialRegions, initiallyConfirmed),
  );
  const [draft, setDraft] = useState<DragDraft | null>(null);
  const dragRef = useRef<ActiveDrag | null>(null);
  const stageRef = useRef<HTMLDivElement | null>(null);
  const onStateChangeRef = useRef(onStateChange);
  onStateChangeRef.current = onStateChange;
  const dragging = draft !== null;

  useEffect(() => {
    const callback = onStateChangeRef.current;
    if (!callback) return;
    callback({
      screenshotId: screenshot.id,
      regions: state.regions.map((region) => ({ ...region.rect })),
      confirmed: state.confirmed,
    });
  }, [state.regions, state.confirmed, screenshot.id]);

  useEffect(() => {
    if (!dragging) return;

    function finishDrag(event: PointerEvent, cancelled: boolean): void {
      const drag = dragRef.current;
      if (!drag || drag.pointerId !== event.pointerId) return;
      dragRef.current = null;
      setDraft(null);
      if (cancelled) return;
      const end = clientToImagePoint(
        event.clientX,
        event.clientY,
        drag.stage,
        screenshot.width,
        screenshot.height,
      );
      const rect = imageRectFromPoints(
        drag.start,
        end,
        screenshot.width,
        screenshot.height,
      );
      if (!rect) return;
      setState((current) =>
        appendRegionsState(
          current,
          [{ rect, source: "manual" }],
          () => "Región dibujada y recortada a la imagen.",
        ),
      );
    }

    function handlePointerMove(event: PointerEvent): void {
      event.preventDefault();
      const drag = dragRef.current;
      if (!drag || drag.pointerId !== event.pointerId) return;
      const current = clientToImagePoint(
        event.clientX,
        event.clientY,
        drag.stage,
        screenshot.width,
        screenshot.height,
      );
      setDraft({ start: drag.start, current });
    }

    function handlePointerUp(event: PointerEvent): void {
      event.preventDefault();
      finishDrag(event, false);
    }

    function handlePointerCancel(event: PointerEvent): void {
      finishDrag(event, true);
    }

    window.addEventListener("pointermove", handlePointerMove);
    window.addEventListener("pointerup", handlePointerUp);
    window.addEventListener("pointercancel", handlePointerCancel);
    return () => {
      window.removeEventListener("pointermove", handlePointerMove);
      window.removeEventListener("pointerup", handlePointerUp);
      window.removeEventListener("pointercancel", handlePointerCancel);
    };
  }, [dragging, screenshot.width, screenshot.height]);

  const acceptedSuggestionKeys = useMemo(() => {
    const keys = new Set<string>();
    for (const region of state.regions) {
      if (region.suggestionKey) keys.add(region.suggestionKey);
    }
    return keys;
  }, [state.regions]);

  const pendingSuggestionCount = suggestions.reduce(
    (count, suggestion) =>
      acceptedSuggestionKeys.has(suggestion.key) ? count : count + 1,
    0,
  );
  const atRegionLimit = state.regions.length >= MAX_REGIONS;
  const canConfirm = state.checked && !state.confirmed;
  const draftRect = draft
    ? imageRectFromPoints(draft.start, draft.current, screenshot.width, screenshot.height)
    : null;

  function handleSelectRegion(regionId: string): void {
    setState((current) => {
      if (current.selectedId === regionId) return current;
      if (!current.regions.some((region) => region.id === regionId)) return current;
      return { ...current, selectedId: regionId };
    });
  }

  function handleAddRegion(): void {
    setState((current) =>
      appendRegionsState(
        current,
        [
          {
            rect: createCenteredRegion(screenshot.width, screenshot.height),
            source: "manual",
          },
        ],
        () => "Región añadida en el centro de la captura.",
      ),
    );
    try {
      stageRef.current?.focus({ preventScroll: true });
    } catch {
      // El foco es una mejora progresiva; no afecta al estado de las regiones.
    }
  }

  function handleDeleteRegion(regionId: string): void {
    setState((current) => {
      const index = current.regions.findIndex((region) => region.id === regionId);
      if (index < 0) return current;
      const nextRegions = current.regions.filter((region) => region.id !== regionId);
      const nextSelectedId =
        current.selectedId === regionId
          ? (nextRegions[Math.min(index, nextRegions.length - 1)]?.id ?? null)
          : current.selectedId;
      return commitState(
        current,
        nextRegions,
        nextSelectedId,
        `${formatRegionOrdinal(index)} eliminada.`,
      );
    });
  }

  function handleUndo(): void {
    setState((current) => {
      const previous = current.history[current.history.length - 1];
      if (!previous) return current;
      return {
        ...current,
        regions: previous.regions,
        selectedId: previous.selectedId,
        history: current.history.slice(0, -1),
        checked: false,
        confirmed: false,
        confirmError: null,
        notice: `Cambio deshecho.${invalidationSuffix(current)}`,
      };
    });
  }

  function handleRegionFieldChange(
    regionId: string,
    field: RegionField,
    rawValue: string,
  ): void {
    if (rawValue.trim().length === 0) return;
    const parsed = Number(rawValue);
    if (!Number.isFinite(parsed)) return;
    const value = Math.trunc(parsed);
    setState((current) => {
      const index = current.regions.findIndex((region) => region.id === regionId);
      if (index < 0) return current;
      const region = current.regions[index]!;
      const nextRect = updateRegionField(
        region.rect,
        field,
        value,
        screenshot.width,
        screenshot.height,
      );
      if (pixelRectsEqual(region.rect, nextRect)) return current;
      const nextRegions = current.regions.map((item, itemIndex) =>
        itemIndex === index ? { ...item, rect: nextRect } : item,
      );
      return commitState(
        current,
        nextRegions,
        regionId,
        `${formatRegionOrdinal(index)} ajustada.`,
      );
    });
  }

  function handleAcceptSuggestion(suggestion: NormalizedPrivacySuggestion): void {
    setState((current) => {
      if (current.regions.some((region) => region.suggestionKey === suggestion.key)) {
        return current;
      }
      return appendRegionsState(
        current,
        [
          {
            rect: suggestion.rect,
            source: "uia",
            suggestionKey: suggestion.key,
          },
        ],
        () => "Sugerencia aceptada como región.",
      );
    });
  }

  function handleAcceptAllSuggestions(): void {
    setState((current) => {
      const acceptedKeys = new Set<string>();
      for (const region of current.regions) {
        if (region.suggestionKey) acceptedKeys.add(region.suggestionKey);
      }
      const pending = suggestions.filter(
        (suggestion) => !acceptedKeys.has(suggestion.key),
      );
      if (pending.length === 0) return current;
      return appendRegionsState(
        current,
        pending.map((suggestion) => ({
          rect: suggestion.rect,
          source: "uia" as const,
          suggestionKey: suggestion.key,
        })),
        (accepted, total, truncated) =>
          truncated
            ? `Se aceptaron ${accepted} de ${total} sugerencias; se alcanzó el límite de ${MAX_REGIONS} regiones.`
            : `Se aceptaron ${total} sugerencias como regiones.`,
      );
    });
  }

  function handleStagePointerDown(event: ReactPointerEvent<HTMLDivElement>): void {
    if (event.button !== 0) return;
    const stage = stageRef.current;
    if (!stage) return;
    if (state.regions.length >= MAX_REGIONS) {
      setState((current) => ({ ...current, notice: PRIVACY_LIMIT_MESSAGE }));
      return;
    }
    const bounds = stage.getBoundingClientRect();
    if (bounds.width <= 0 || bounds.height <= 0) return;
    const metrics: StageMetrics = {
      left: bounds.left,
      top: bounds.top,
      width: bounds.width,
      height: bounds.height,
    };
    const start = clientToImagePoint(
      event.clientX,
      event.clientY,
      metrics,
      screenshot.width,
      screenshot.height,
    );
    event.preventDefault();
    try {
      stage.focus({ preventScroll: true });
    } catch {
      // El foco es una mejora progresiva.
    }
    try {
      event.currentTarget.setPointerCapture?.(event.pointerId);
    } catch {
      // Los eventos sintéticos pueden no tener captura de puntero activa.
    }
    dragRef.current = { pointerId: event.pointerId, start, stage: metrics };
    setDraft({ start, current: start });
  }

  function handleStageKeyDown(event: ReactKeyboardEvent<HTMLElement>): void {
    if (event.key === "Escape" && dragRef.current) {
      event.preventDefault();
      dragRef.current = null;
      setDraft(null);
      return;
    }
    const lowerKey = event.key.toLowerCase();
    if (
      (event.ctrlKey || event.metaKey) &&
      !event.altKey &&
      !event.shiftKey &&
      lowerKey === "z"
    ) {
      event.preventDefault();
      handleUndo();
      return;
    }
    if ((event.key === "Delete" || event.key === "Backspace") && state.selectedId) {
      event.preventDefault();
      handleDeleteRegion(state.selectedId);
      return;
    }
    const isArrow =
      event.key === "ArrowLeft" ||
      event.key === "ArrowRight" ||
      event.key === "ArrowUp" ||
      event.key === "ArrowDown";
    if (!isArrow || !state.selectedId) return;
    event.preventDefault();
    const step = event.shiftKey ? 10 : 1;
    const resizing = event.altKey;
    const key = event.key;
    setState((current) => {
      const index = current.regions.findIndex(
        (region) => region.id === current.selectedId,
      );
      if (index < 0) return current;
      const region = current.regions[index]!;
      let nextRect: PixelRegion;
      let message: string;
      if (resizing) {
        let dw = 0;
        let dh = 0;
        if (key === "ArrowRight") dw = step;
        else if (key === "ArrowLeft") dw = -step;
        else if (key === "ArrowDown") dh = step;
        else dh = -step;
        nextRect = resizeRegionRect(
          region.rect,
          dw,
          dh,
          screenshot.width,
          screenshot.height,
        );
        message = `${formatRegionOrdinal(index)} redimensionada.`;
      } else {
        let dx = 0;
        let dy = 0;
        if (key === "ArrowRight") dx = step;
        else if (key === "ArrowLeft") dx = -step;
        else if (key === "ArrowDown") dy = step;
        else dy = -step;
        nextRect = moveRegionRect(
          region.rect,
          dx,
          dy,
          screenshot.width,
          screenshot.height,
        );
        message = `${formatRegionOrdinal(index)} movida.`;
      }
      if (pixelRectsEqual(region.rect, nextRect)) return current;
      const nextRegions = current.regions.map((item, itemIndex) =>
        itemIndex === index ? { ...item, rect: nextRect } : item,
      );
      return commitState(current, nextRegions, region.id, message);
    });
  }

  function handleConfirmChecked(event: ChangeEvent<HTMLInputElement>): void {
    const nextChecked = event.target.checked;
    setState((current) =>
      current.confirmed
        ? current
        : { ...current, checked: nextChecked, confirmError: null },
    );
  }

  function handleConfirmRegions(): void {
    if (!state.checked || state.confirmed) return;
    const regionCount = state.regions.length;
    const confirmation = createRegionConfirmation(
      screenshot,
      state.regions.map((region) => region.rect),
    );
    try {
      onConfirmRegions(confirmation);
    } catch {
      setState((current) => ({
        ...current,
        confirmed: false,
        confirmError: PRIVACY_CONFIRM_ERROR_MESSAGE,
        notice: null,
      }));
      return;
    }
    setState((current) => ({
      ...current,
      confirmed: true,
      confirmError: null,
      notice: `Regiones confirmadas y entregadas al anfitrión: ${regionCount} ${formatRegionsWord(regionCount)} en píxeles.`,
    }));
  }

  let confirmHelp: string;
  if (state.confirmed) {
    confirmHelp =
      "Confirmación vigente. Si cambias cualquier región, la confirmación se invalidará y deberás confirmar de nuevo.";
  } else if (!state.checked) {
    confirmHelp =
      "Marca la casilla para habilitar la confirmación. Aún no se ha entregado nada al anfitrión.";
  } else {
    confirmHelp = `Listo para entregar ${state.regions.length} ${formatRegionsWord(state.regions.length)} en píxeles al anfitrión.`;
  }

  return (
    <section
      className={mergeClassNames("trace-privacy", className)}
      aria-labelledby={headingId}
    >
      <header className="trace-privacy__card trace-privacy__header">
        <div className="trace-privacy__header-main">
          <div className="trace-privacy__heading-block">
            <p className="trace-privacy__eyebrow">TRACE · Privacidad de capturas</p>
            <h2 id={headingId} className="trace-privacy__heading">
              {heading}
            </h2>
            <p className="trace-privacy__lead">
              Marca las regiones sensibles que deben ocultarse antes de compartir la
              captura. Las regiones se expresan en píxeles de la imagen; este componente
              no usa red ni modifica el archivo original.
            </p>
          </div>
          <div className="trace-privacy__chip-row" aria-label="Garantías de privacidad">
            <span className="trace-privacy__chip">
              <IconImage size={13} />
              Vista previa opaca
            </span>
            <span className="trace-privacy__chip trace-privacy__chip--accent">
              <IconShield size={13} />
              Original intacto
            </span>
          </div>
        </div>
        <div className="trace-privacy__meta-line">
          <span className="trace-privacy__meta-label">Captura</span>
          <code>{screenshot.id}</code>
          <span className="trace-privacy__dot" aria-hidden="true">
            ·
          </span>
          <span>{formatDimensions(screenshot.width, screenshot.height)}</span>
          <span className="trace-privacy__dot" aria-hidden="true">
            ·
          </span>
          <span>Máximo {MAX_REGIONS} regiones</span>
        </div>
      </header>

      <div
        className="trace-privacy__notice"
        data-role="notice"
        role="status"
        aria-live="polite"
      >
        {state.notice ? (
          <span className="trace-privacy__notice-inner">
            <IconCheck size={14} />
            {state.notice}
          </span>
        ) : null}
      </div>

      <section className="trace-privacy__card" aria-labelledby={previewTitleId}>
        <header className="trace-privacy__section-head">
          <div>
            <p className="trace-privacy__eyebrow">Captura</p>
            <h3 id={previewTitleId} className="trace-privacy__section-title">
              Vista previa opaca de las regiones
            </h3>
            <p className="trace-privacy__section-lead">
              Arrastra sobre la imagen para dibujar una región sensible. Las regiones
              marcadas se cubren con un relleno sólido opaco, sin desenfoque ni
              transparencia.
            </p>
          </div>
          <div className="trace-privacy__chip-row">
            <span className="trace-privacy__chip">
              {formatDimensions(screenshot.width, screenshot.height)}
            </span>
            <span
              className={`trace-privacy__chip${
                atRegionLimit ? " trace-privacy__chip--limit" : ""
              }`}
              data-role="regions-count"
            >
              {formatRegionCount(state.regions.length)}
            </span>
          </div>
        </header>

        <div className="trace-privacy__canvas-frame">
          <div
            ref={stageRef}
            className="trace-privacy__stage"
            style={{ aspectRatio: `${screenshot.width} / ${screenshot.height}` }}
            role="application"
            tabIndex={0}
            aria-label={`Lienzo para marcar regiones sensibles en la captura ${screenshot.id}, ${formatDimensions(screenshot.width, screenshot.height)}`}
            aria-describedby={canvasHelpId}
            data-role="canvas"
            onPointerDown={handleStagePointerDown}
            onKeyDown={handleStageKeyDown}
          >
            <img
              className="trace-privacy__image"
              src={screenshot.imageUrl}
              alt={`Captura ${screenshot.id}: ${formatDimensions(screenshot.width, screenshot.height)}`}
              draggable={false}
            />
            {state.regions.map((region, index) => {
              const selected = state.selectedId === region.id;
              return (
                <div
                  key={region.id}
                  className={`trace-privacy__region-block${
                    selected ? " trace-privacy__region-block--selected" : ""
                  }`}
                  data-role="region-block"
                  data-region-id={region.id}
                  data-region-index={index}
                  data-source={region.source}
                  aria-hidden="true"
                  style={{
                    left: `${(region.rect.x / screenshot.width) * 100}%`,
                    top: `${(region.rect.y / screenshot.height) * 100}%`,
                    width: `${(region.rect.width / screenshot.width) * 100}%`,
                    height: `${(region.rect.height / screenshot.height) * 100}%`,
                  }}
                >
                  <span className="trace-privacy__region-tag">{index + 1}</span>
                </div>
              );
            })}
            {draftRect ? (
              <div
                className="trace-privacy__region-block trace-privacy__region-block--draft"
                data-role="region-draft"
                aria-hidden="true"
                style={{
                  left: `${(draftRect.x / screenshot.width) * 100}%`,
                  top: `${(draftRect.y / screenshot.height) * 100}%`,
                  width: `${(draftRect.width / screenshot.width) * 100}%`,
                  height: `${(draftRect.height / screenshot.height) * 100}%`,
                }}
              >
                <span className="trace-privacy__region-tag">…</span>
              </div>
            ) : null}
          </div>
          <p id={canvasHelpId} className="trace-privacy__field-help">
            Arrastra con el puntero para dibujar. Con el lienzo enfocado: flechas para
            mover la región seleccionada (Mayús: 10 px), Alt + flechas para
            redimensionarla, Supr para eliminarla y Ctrl+Z para deshacer. También puedes
            usar los campos numéricos de cada región.
          </p>
        </div>

        <aside
          className="trace-privacy__note"
          role="note"
          aria-label="Conservación del original y copia ocultada"
          data-role="privacy-note"
        >
          <span className="trace-privacy__note-icon" aria-hidden="true">
            <IconShield size={18} />
          </span>
          <p>
            El original se conserva sin cambios; la copia ocultada la genera el backend
            con <code>trace-privacy</code> (un PNG nuevo con relleno opaco) a partir de
            las regiones confirmadas. Esta vista previa no modifica la captura original.
          </p>
        </aside>
      </section>

      <div className="trace-privacy__workspace-grid">
        <section className="trace-privacy__card" aria-labelledby={regionsTitleId}>
          <header className="trace-privacy__section-head">
            <div>
              <p className="trace-privacy__eyebrow">Marcas</p>
              <h3 id={regionsTitleId} className="trace-privacy__section-title">
                Regiones sensibles
              </h3>
              <p id={regionsHelpId} className="trace-privacy__section-lead">
                Coordenadas en píxeles de la imagen con origen arriba a la izquierda y
                límites semiabiertos. El máximo es {MAX_REGIONS} regiones.
              </p>
            </div>
            <div className="trace-privacy__actions">
              <button
                type="button"
                className="trace-privacy__btn trace-privacy__btn--primary"
                onClick={handleAddRegion}
                disabled={atRegionLimit}
                aria-describedby={regionsHelpId}
                data-action="add-region"
              >
                <IconPlus size={15} />
                Añadir región
              </button>
              <button
                type="button"
                className="trace-privacy__btn trace-privacy__btn--ghost"
                onClick={handleUndo}
                disabled={state.history.length === 0}
                data-action="undo"
              >
                <IconUndo size={15} />
                Deshacer
              </button>
            </div>
          </header>

          {atRegionLimit ? (
            <p className="trace-privacy__alert trace-privacy__alert--soft" role="status">
              {PRIVACY_LIMIT_MESSAGE}
            </p>
          ) : null}

          {state.regions.length === 0 ? (
            <p className="trace-privacy__empty" data-role="regions-empty">
              Aún no hay regiones marcadas. Dibuja sobre la captura, pulsa «Añadir
              región» o acepta una sugerencia de control UIA.
            </p>
          ) : (
            <ol
              className="trace-privacy__region-list"
              data-role="regions-list"
              aria-label="Regiones marcadas"
            >
              {state.regions.map((region, index) => {
                const selected = state.selectedId === region.id;
                const ordinal = formatRegionOrdinal(index);
                return (
                  <li
                    key={region.id}
                    className={`trace-privacy__region-item${
                      selected ? " trace-privacy__region-item--selected" : ""
                    }`}
                    data-region-id={region.id}
                    data-region-index={index}
                    data-source={region.source}
                  >
                    <div className="trace-privacy__region-head">
                      <button
                        type="button"
                        className={`trace-privacy__region-select${
                          selected ? " trace-privacy__region-select--active" : ""
                        }`}
                        aria-pressed={selected}
                        onClick={() => handleSelectRegion(region.id)}
                        onKeyDown={handleStageKeyDown}
                        data-action="select-region"
                      >
                        <span>{ordinal}</span>
                        {region.source === "uia" ? (
                          <span className="trace-privacy__tag">Sugerencia UIA</span>
                        ) : null}
                      </button>
                      <button
                        type="button"
                        className="trace-privacy__btn trace-privacy__btn--danger"
                        onClick={() => handleDeleteRegion(region.id)}
                        aria-label={`Eliminar ${ordinal.toLowerCase()}`}
                        data-action="delete-region"
                      >
                        <IconTrash size={14} />
                        Eliminar
                      </button>
                    </div>
                    <div className="trace-privacy__fields">
                      <label className="trace-privacy__field">
                        <span className="trace-privacy__field-label">X</span>
                        <input
                          type="number"
                          className="trace-privacy__input"
                          step={1}
                          min={0}
                          max={Math.max(0, screenshot.width - region.rect.width)}
                          value={region.rect.x}
                          onChange={(event) =>
                            handleRegionFieldChange(region.id, "x", event.target.value)
                          }
                          aria-label={`${ordinal}: X en píxeles`}
                          data-field="x"
                        />
                      </label>
                      <label className="trace-privacy__field">
                        <span className="trace-privacy__field-label">Y</span>
                        <input
                          type="number"
                          className="trace-privacy__input"
                          step={1}
                          min={0}
                          max={Math.max(0, screenshot.height - region.rect.height)}
                          value={region.rect.y}
                          onChange={(event) =>
                            handleRegionFieldChange(region.id, "y", event.target.value)
                          }
                          aria-label={`${ordinal}: Y en píxeles`}
                          data-field="y"
                        />
                      </label>
                      <label className="trace-privacy__field">
                        <span className="trace-privacy__field-label">Ancho</span>
                        <input
                          type="number"
                          className="trace-privacy__input"
                          step={1}
                          min={1}
                          max={Math.max(1, screenshot.width - region.rect.x)}
                          value={region.rect.width}
                          onChange={(event) =>
                            handleRegionFieldChange(
                              region.id,
                              "width",
                              event.target.value,
                            )
                          }
                          aria-label={`${ordinal}: ancho en píxeles`}
                          data-field="width"
                        />
                      </label>
                      <label className="trace-privacy__field">
                        <span className="trace-privacy__field-label">Alto</span>
                        <input
                          type="number"
                          className="trace-privacy__input"
                          step={1}
                          min={1}
                          max={Math.max(1, screenshot.height - region.rect.y)}
                          value={region.rect.height}
                          onChange={(event) =>
                            handleRegionFieldChange(
                              region.id,
                              "height",
                              event.target.value,
                            )
                          }
                          aria-label={`${ordinal}: alto en píxeles`}
                          data-field="height"
                        />
                      </label>
                    </div>
                  </li>
                );
              })}
            </ol>
          )}
        </section>

        <section className="trace-privacy__card" aria-labelledby={suggestionsTitleId}>
          <header className="trace-privacy__section-head">
            <div>
              <p className="trace-privacy__eyebrow">UIA</p>
              <h3 id={suggestionsTitleId} className="trace-privacy__section-title">
                Sugerencias de controles UIA
              </h3>
              <p className="trace-privacy__section-lead">
                Rectángulos sugeridos en píxeles relativos a la imagen, con origen arriba
                a la izquierda y límites semiabiertos. Acéptalos para convertirlos en
                regiones.
              </p>
            </div>
            <div className="trace-privacy__actions">
              <button
                type="button"
                className="trace-privacy__btn trace-privacy__btn--ghost"
                onClick={handleAcceptAllSuggestions}
                disabled={pendingSuggestionCount === 0 || atRegionLimit}
                data-action="accept-all-suggestions"
              >
                <IconPlus size={15} />
                Aceptar todas
              </button>
            </div>
          </header>

          {ignoredSuggestions > 0 ? (
            <p
              className="trace-privacy__alert trace-privacy__alert--soft"
              role="note"
              data-role="ignored-suggestions"
            >
              {formatIgnoredSuggestions(ignoredSuggestions)}
            </p>
          ) : null}

          {suggestions.length === 0 ? (
            <p className="trace-privacy__empty" data-role="suggestions-empty">
              {ignoredSuggestions > 0
                ? "No quedan sugerencias válidas para esta captura."
                : "El anfitrión no ha aportado sugerencias para esta captura."}
            </p>
          ) : (
            <ul
              className="trace-privacy__suggestion-list"
              data-role="suggestions-list"
              aria-label="Sugerencias de controles UIA"
            >
              {suggestions.map((suggestion) => {
                const accepted = acceptedSuggestionKeys.has(suggestion.key);
                const name =
                  suggestion.label ?? `Control UIA ${suggestion.sourceIndex + 1}`;
                return (
                  <li
                    key={suggestion.key}
                    className={`trace-privacy__suggestion${
                      accepted ? " trace-privacy__suggestion--accepted" : ""
                    }`}
                    data-suggestion-key={suggestion.key}
                    data-accepted={accepted ? "true" : "false"}
                  >
                    <div className="trace-privacy__suggestion-body">
                      <span className="trace-privacy__suggestion-name">{name}</span>
                      <span className="trace-privacy__suggestion-meta">
                        {formatRegionSummary(suggestion.rect)}
                      </span>
                    </div>
                    <button
                      type="button"
                      className="trace-privacy__btn trace-privacy__btn--ghost"
                      onClick={() => handleAcceptSuggestion(suggestion)}
                      disabled={accepted || atRegionLimit}
                      aria-label={
                        accepted
                          ? `Sugerencia ya aceptada: ${name}`
                          : `Aceptar sugerencia: ${name}`
                      }
                      data-action="accept-suggestion"
                    >
                      {accepted ? (
                        <>
                          <IconCheck size={14} />
                          Aceptada
                        </>
                      ) : (
                        "Aceptar"
                      )}
                    </button>
                  </li>
                );
              })}
            </ul>
          )}
        </section>
      </div>

      <section className="trace-privacy__card" aria-labelledby={confirmationTitleId}>
        <header className="trace-privacy__section-head">
          <div>
            <p className="trace-privacy__eyebrow">Confirmación</p>
            <h3 id={confirmationTitleId} className="trace-privacy__section-title">
              Confirmar regiones sensibles
            </h3>
            <p className="trace-privacy__section-lead">
              La confirmación entrega al anfitrión las regiones en píxeles de la imagen.
              Cualquier cambio en las regiones invalida la confirmación y obliga a
              revisar de nuevo. El original se conserva y la copia ocultada la genera el
              backend.
            </p>
          </div>
          <span
            className={`trace-privacy__chip${
              state.confirmed ? " trace-privacy__chip--ok" : ""
            }`}
            data-role="confirmation-state"
          >
            {state.confirmed ? (
              <>
                <IconCheck size={13} />
                Confirmación vigente
              </>
            ) : (
              "Sin confirmación"
            )}
          </span>
        </header>

        <div className="trace-privacy__confirmation-row">
          <label
            className={`trace-privacy__confirm-label${
              state.confirmed ? " trace-privacy__confirm-label--disabled" : ""
            }`}
            htmlFor={confirmationCheckboxId}
          >
            <input
              id={confirmationCheckboxId}
              type="checkbox"
              className="trace-privacy__checkbox"
              checked={state.checked}
              disabled={state.confirmed}
              onChange={handleConfirmChecked}
              aria-describedby={confirmHelpId}
              data-role="confirm-checkbox"
            />
            <span>
              Confirmo que revisé la vista previa opaca y que las regiones marcadas
              cubren la información sensible antes de compartir la captura.
            </span>
          </label>
          <button
            type="button"
            className="trace-privacy__btn trace-privacy__btn--primary"
            onClick={handleConfirmRegions}
            disabled={!canConfirm}
            aria-describedby={confirmHelpId}
            data-action="confirm-regions"
          >
            <IconCheck size={15} />
            Confirmar regiones
          </button>
        </div>

        <p id={confirmHelpId} className="trace-privacy__field-help" aria-live="polite">
          {confirmHelp}
        </p>

        {state.confirmError ? (
          <div className="trace-privacy__alert" role="alert" data-role="confirm-error">
            <IconAlert size={16} />
            <span>{state.confirmError}</span>
          </div>
        ) : null}
      </section>
    </section>
  );
}

/**
 * Editor de regiones sensibles TRACE en español.
 *
 * Valida la captura y las sugerencias antes de montar el espacio de trabajo;
 * si no cumplen el contrato local muestra un error fatal accesible sin invocar
 * ningún callback. Cambiar de captura reinicia por completo el estado.
 */
export function PrivacyRegionsEditor({
  screenshot,
  suggestions = [],
  onConfirmRegions,
  initialRegions,
  initiallyConfirmed,
  onStateChange,
  heading = DEFAULT_HEADING,
  className,
}: PrivacyRegionsEditorProps) {
  const validation = useMemo(
    () => validateEditorProps(screenshot, suggestions),
    [screenshot, suggestions],
  );
  const displayHeading =
    heading.trim().length > 0 ? heading : DEFAULT_HEADING;

  const current = validation.ok ? validation.screenshot : null;
  const [identity, setIdentity] = useState({ screenshot: current, generation: 0 });
  const previous = identity.screenshot;
  if (
    previous !== current &&
    (previous === null ||
      current === null ||
      previous.id !== current.id ||
      previous.width !== current.width ||
      previous.height !== current.height ||
      previous.imageUrl !== current.imageUrl)
  ) {
    setIdentity({ screenshot: current, generation: identity.generation + 1 });
  }

  if (!validation.ok) {
    return (
      <PrivacyRegionsFatal
        heading={displayHeading}
        path={validation.path}
        reason={validation.reason}
        className={className}
      />
    );
  }

  return (
    <PrivacyRegionsWorkspace
      key={identity.generation}
      screenshot={validation.screenshot}
      suggestions={validation.suggestions}
      ignoredSuggestions={validation.ignoredSuggestions}
      onConfirmRegions={onConfirmRegions}
      onStateChange={onStateChange}
      initialRegions={initialRegions}
      initiallyConfirmed={initiallyConfirmed}
      heading={displayHeading}
      className={className}
    />
  );
}
