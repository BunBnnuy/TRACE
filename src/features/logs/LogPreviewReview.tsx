import { useEffect, useId, useMemo, useRef, useState, type FormEvent } from "react";
import "./logPreview.css";
import {
  DEFAULT_PROXIMITY_WINDOW_MS,
  HARD_MAX_PROXIMITY_WINDOW_MS,
  LOG_LEVELS,
  LOGS_CONTRACT_VERSION,
  LogPreviewContractError,
  MIN_PROXIMITY_WINDOW_MS,
  isLogLevel,
  validateLogPreview,
  type LogLevel,
  type LogPreview,
} from "./contract";
import { LogPreviewDiagnostics } from "./LogPreviewDiagnostics";
import { LogPreviewEntryCard } from "./LogPreviewEntryCard";
import { LOG_LEVEL_LABELS, describeOperationError } from "./format";
import {
  IconAlert,
  IconAttach,
  IconCheck,
  IconFolder,
  IconLog,
  IconShield,
} from "./icons";
import type {
  LogPreviewReviewProps,
  LogSelectedEntries,
  LogSourceSelection,
} from "./integration";
import {
  collectSourceOptions,
  createLogPreviewQuery,
  createLogSelectionSnapshot,
  filterLogEntries,
  logPreviewSignature,
  logSelectionSignature,
  parseProximityWindowMs,
  validateLogSourceSelection,
} from "./reviewModel";

const DEFAULT_HEADING = "Revisión de logs de aplicación";

interface InitialConfig {
  minimumLevel: LogLevel;
  proximityEnabled: boolean;
  proximityInput: string;
}

function readInitialConfig(
  preview: LogPreview | null | undefined,
  initialMinimumLevel: LogLevel | undefined,
  initialProximityWindowMs: number | null | undefined,
): InitialConfig {
  let previewLevel: LogLevel | null = null;
  let previewProximity: number | null = null;
  if (preview) {
    try {
      const validated = validateLogPreview(preview);
      previewLevel = validated.policy.filters.minimum_level;
      previewProximity = validated.policy.proximity_window_ms ?? null;
    } catch {
      previewLevel = null;
      previewProximity = null;
    }
  }
  const minimumLevel =
    initialMinimumLevel !== undefined && isLogLevel(initialMinimumLevel)
      ? initialMinimumLevel
      : (previewLevel ?? "info");
  const proximityValue =
    initialProximityWindowMs !== undefined
      ? initialProximityWindowMs
      : previewProximity;
  return {
    minimumLevel,
    proximityEnabled: proximityValue !== null,
    proximityInput: String(proximityValue ?? DEFAULT_PROXIMITY_WINDOW_MS),
  };
}

type PreviewValidation =
  | { preview: LogPreview; error: null }
  | { preview: null; error: string | null };

export function LogPreviewReview({
  sessionId,
  preview: controlledPreview,
  previewId = null,
  sourceSelection: controlledSourceSelection,
  onRequestSources,
  onRequestPreview,
  onSelectionChange,
  onAttachEntries,
  onDiscardSources,
  onDiscardPreview,
  confirmDiscardSelection,
  attachActionLabel = "Adjuntar selección",
  attachSuccessMessage,
  initialMinimumLevel,
  initialProximityWindowMs,
  heading = DEFAULT_HEADING,
  className,
}: LogPreviewReviewProps) {
  const [initialConfig] = useState<InitialConfig>(() =>
    readInitialConfig(controlledPreview, initialMinimumLevel, initialProximityWindowMs),
  );
  const [minimumLevel, setMinimumLevel] = useState<LogLevel>(initialConfig.minimumLevel);
  const [proximityEnabled, setProximityEnabled] = useState(initialConfig.proximityEnabled);
  const [proximityInput, setProximityInput] = useState(initialConfig.proximityInput);

  const [internalSourceSelection, setInternalSourceSelection] =
    useState<LogSourceSelection | null>(null);
  const [internalPreview, setInternalPreview] = useState<LogPreview | null>(null);

  const [requestingSources, setRequestingSources] = useState(false);
  const [requestingPreview, setRequestingPreview] = useState(false);
  const [discardingSources, setDiscardingSources] = useState(false);
  const [discardingPreview, setDiscardingPreview] = useState(false);
  const [attaching, setAttaching] = useState(false);
  const [sourceError, setSourceError] = useState<string | null>(null);
  const [previewError, setPreviewError] = useState<string | null>(null);
  const [attachError, setAttachError] = useState<string | null>(null);
  const [attachNotice, setAttachNotice] = useState<string | null>(null);

  const [sourceFilter, setSourceFilter] = useState("all");
  const [eventQuery, setEventQuery] = useState("");

  const headingId = useId();
  const configTitleId = useId();
  const summaryTitleId = useId();
  const entriesTitleId = useId();
  const levelId = useId();
  const proximityToggleId = useId();
  const proximityInputId = useId();
  const proximityHelpId = useId();
  const proximityErrorId = useId();
  const previewHelpId = useId();
  const sourceFilterId = useId();
  const eventQueryId = useId();
  const viewFilterHelpId = useId();

  const rawSourceSelection =
    controlledSourceSelection !== undefined
      ? controlledSourceSelection
      : internalSourceSelection;
  const activeSourceSelection = useMemo<LogSourceSelection | null>(() => {
    if (rawSourceSelection === null || rawSourceSelection === undefined) return null;
    return validateLogSourceSelection(rawSourceSelection);
  }, [rawSourceSelection]);
  const invalidSourceSelection =
    rawSourceSelection !== null &&
    rawSourceSelection !== undefined &&
    activeSourceSelection === null;
  const activeSelectionId = activeSourceSelection?.selectionId ?? null;

  const rawPreview = controlledPreview !== undefined ? controlledPreview : internalPreview;
  const previewValidation = useMemo<PreviewValidation>(() => {
    if (rawPreview === null || rawPreview === undefined) {
      return { preview: null, error: null };
    }
    try {
      return { preview: validateLogPreview(rawPreview), error: null };
    } catch (error) {
      if (error instanceof LogPreviewContractError) {
        return {
          preview: null,
          error: error.path ? `${error.path}: ${error.reason}` : error.reason,
        };
      }
      return {
        preview: null,
        error: "La vista previa no cumple el contrato de trace-logs v0.1.",
      };
    }
  }, [rawPreview]);
  const preview = previewValidation.preview;
  const previewSignature = useMemo(
    () => (preview ? logPreviewSignature(preview) : ""),
    [preview],
  );

  const proximityParse = useMemo(
    () => parseProximityWindowMs(proximityInput),
    [proximityInput],
  );
  const configuredProximityMs =
    proximityEnabled && proximityParse.ok ? proximityParse.value : null;

  const [acceptedSelectionId, setAcceptedSelectionId] = useState<string | null>(
    () => activeSelectionId,
  );

  const previewSessionMismatch = preview !== null && preview.session_id !== sessionId;
  const previewPolicyMatches =
    preview !== null &&
    preview.policy.filters.minimum_level === minimumLevel &&
    (proximityEnabled
      ? proximityParse.ok && preview.policy.proximity_window_ms === proximityParse.value
      : preview.policy.proximity_window_ms === undefined);
  const previewSelectionMatches =
    preview !== null && acceptedSelectionId === activeSelectionId;
  const previewPolicyMismatch =
    preview !== null && !previewSessionMismatch && !previewPolicyMatches;
  const previewSelectionMismatch =
    preview !== null && !previewSessionMismatch && !previewSelectionMatches;
  const previewIsStale = previewPolicyMismatch || previewSelectionMismatch;
  const staleReason = useMemo(() => {
    const causes: string[] = [];
    if (previewPolicyMismatch) {
      causes.push("Los filtros configurados no coinciden con la vista previa mostrada.");
    }
    if (previewSelectionMismatch) {
      causes.push("La selección de fuentes cambió respecto a la vista previa.");
    }
    if (causes.length === 0) return "";
    return `${causes.join(" ")} Genera una nueva vista previa para revisar y adjuntar entradas.`;
  }, [previewPolicyMismatch, previewSelectionMismatch]);
  const canSelectEntries =
    preview !== null && !previewSessionMismatch && !previewIsStale;

  const sourceOptions = useMemo(
    () => (preview ? collectSourceOptions(preview) : []),
    [preview],
  );
  const effectiveSourceFilter =
    sourceFilter === "all" || sourceOptions.some((option) => option.sourceId === sourceFilter)
      ? sourceFilter
      : "all";
  const visibleEntries = useMemo(
    () =>
      preview
        ? filterLogEntries(preview.entries, {
            sourceId: effectiveSourceFilter === "all" ? null : effectiveSourceFilter,
            query: eventQuery,
          })
        : [],
    [preview, effectiveSourceFilter, eventQuery],
  );

  const contextKey = [
    sessionId,
    activeSelectionId ?? "",
    minimumLevel,
    proximityEnabled
      ? `proximity:${proximityParse.ok ? proximityParse.value : proximityInput}`
      : "exact",
    previewSignature,
    effectiveSourceFilter,
    eventQuery,
  ].join("\u0000");

  const [selectionState, setSelectionState] = useState<{
    contextKey: string;
    ids: string[];
  }>(() => ({ contextKey, ids: [] }));

  const selectedIdSet = useMemo(() => {
    if (selectionState.contextKey !== contextKey || !preview) return new Set<string>();
    const validIds = new Set(preview.entries.map((entry) => entry.entry_id));
    return new Set(selectionState.ids.filter((id) => validIds.has(id)));
  }, [selectionState, contextKey, preview]);

  const selectedEntries = useMemo(() => {
    if (!preview || selectedIdSet.size === 0) return [];
    return preview.entries.filter((entry) => selectedIdSet.has(entry.entry_id));
  }, [preview, selectedIdSet]);

  const selectionSnapshot = useMemo<LogSelectedEntries>(
    () =>
      createLogSelectionSnapshot({
        sessionId,
        previewId: previewId ?? null,
        sourceSelectionId: activeSelectionId,
        minimumLevel,
        proximityWindowMs: configuredProximityMs,
        entries: preview?.entries ?? [],
        selectedIds: selectedIdSet,
      }),
    [
      sessionId,
      previewId,
      activeSelectionId,
      minimumLevel,
      configuredProximityMs,
      preview,
      selectedIdSet,
    ],
  );
  const selectionSignature = useMemo(
    () => logSelectionSignature(selectionSnapshot),
    [selectionSnapshot],
  );

  const mountedRef = useRef(true);
  const onSelectionChangeRef = useRef(onSelectionChange);
  const sourceRequestTokenRef = useRef(0);
  const previewRequestTokenRef = useRef(0);
  const attachTokenRef = useRef(0);
  const lastEmittedSelectionRef = useRef<string | null>(null);
  const lastSyncedPreviewRef = useRef(previewSignature);
  const lastAcceptedPreviewRef = useRef<LogPreview | null>(preview);
  const lastViewFiltersPreviewRef = useRef(previewSignature);
  const lastSessionRef = useRef(sessionId);
  const requestConfigKeyRef = useRef("");

  onSelectionChangeRef.current = onSelectionChange;
  requestConfigKeyRef.current = [
    sessionId,
    activeSelectionId ?? "",
    minimumLevel,
    proximityEnabled
      ? `proximity:${proximityParse.ok ? proximityParse.value : proximityInput}`
      : "exact",
  ].join("\u0000");

  useEffect(() => {
    mountedRef.current = true;
    return () => {
      mountedRef.current = false;
      sourceRequestTokenRef.current += 1;
      previewRequestTokenRef.current += 1;
      attachTokenRef.current += 1;
    };
  }, []);

  useEffect(() => {
    if (selectionState.contextKey !== contextKey) {
      setSelectionState({ contextKey, ids: [] });
    }
  }, [selectionState.contextKey, contextKey]);

  useEffect(() => {
    if (lastEmittedSelectionRef.current === selectionSignature) return;
    lastEmittedSelectionRef.current = selectionSignature;
    onSelectionChangeRef.current?.(selectionSnapshot);
  }, [selectionSignature, selectionSnapshot]);

  useEffect(() => {
    if (!preview) {
      lastAcceptedPreviewRef.current = null;
      return;
    }
    if (lastAcceptedPreviewRef.current !== preview) {
      lastAcceptedPreviewRef.current = preview;
      setAcceptedSelectionId(activeSelectionId);
    }
  }, [preview, activeSelectionId]);

  useEffect(() => {
    if (!preview) return;
    if (previewSignature === lastSyncedPreviewRef.current) return;
    lastSyncedPreviewRef.current = previewSignature;
    setMinimumLevel(preview.policy.filters.minimum_level);
    const appliedProximity = preview.policy.proximity_window_ms ?? null;
    setProximityEnabled(appliedProximity !== null);
    if (appliedProximity !== null) {
      setProximityInput(String(appliedProximity));
    }
  }, [preview, previewSignature]);

  useEffect(() => {
    if (!preview) return;
    if (previewSignature === lastViewFiltersPreviewRef.current) return;
    lastViewFiltersPreviewRef.current = previewSignature;
    setSourceFilter("all");
    setEventQuery("");
  }, [preview, previewSignature]);

  useEffect(() => {
    if (lastSessionRef.current === sessionId) return;
    lastSessionRef.current = sessionId;
    setSourceFilter("all");
    setEventQuery("");
    setSourceError(null);
    setPreviewError(null);
    setAttachError(null);
    setAttachNotice(null);
  }, [sessionId]);

  useEffect(() => {
    attachTokenRef.current += 1;
    setAttaching(false);
    setAttachError(null);
    setAttachNotice(null);
  }, [contextKey]);

  function canInvalidateSelection(): boolean {
    if (selectedEntries.length === 0) return true;
    return confirmDiscardSelection ? confirmDiscardSelection() : true;
  }

  async function handleRequestSources() {
    if (!onRequestSources || requestingSources || discardingSources) return;
    if (!canInvalidateSelection()) return;
    const token = ++sourceRequestTokenRef.current;
    setRequestingSources(true);
    setSourceError(null);
    try {
      const result = await onRequestSources();
      if (!mountedRef.current || token !== sourceRequestTokenRef.current) return;
      if (result === undefined || result === null) return;
      const normalized = validateLogSourceSelection(result);
      if (!normalized) {
        setSourceError(
          "La selección recibida no es válida o contiene campos no permitidos.",
        );
        return;
      }
      if (controlledSourceSelection === undefined) {
        setInternalSourceSelection(normalized);
      }
      setPreviewError(null);
      setAttachError(null);
      setAttachNotice(null);
    } catch (error) {
      if (!mountedRef.current || token !== sourceRequestTokenRef.current) return;
      setSourceError(describeOperationError(error, "No se pudo abrir el selector nativo."));
    } finally {
      if (mountedRef.current && token === sourceRequestTokenRef.current) {
        setRequestingSources(false);
      }
    }
  }

  async function handleDiscardSources() {
    if (!onDiscardSources || discardingSources || requestingSources) return;
    if (!canInvalidateSelection()) return;
    setDiscardingSources(true);
    setSourceError(null);
    setPreviewError(null);
    setAttachError(null);
    setAttachNotice(null);
    try {
      const outcome = await onDiscardSources();
      if (!mountedRef.current || outcome === false) return;
    } catch (error) {
      if (!mountedRef.current) return;
      setSourceError(
        describeOperationError(error, "No se pudo descartar la selección de fuentes."),
      );
    } finally {
      if (mountedRef.current) setDiscardingSources(false);
    }
  }

  async function handleDiscardPreview() {
    if (!onDiscardPreview || discardingPreview || requestingPreview) return;
    if (!canInvalidateSelection()) return;
    const token = ++previewRequestTokenRef.current;
    setDiscardingPreview(true);
    setPreviewError(null);
    setAttachError(null);
    setAttachNotice(null);
    try {
      const outcome = await onDiscardPreview();
      if (!mountedRef.current || token !== previewRequestTokenRef.current) return;
      if (outcome === false) return;
    } catch (error) {
      if (!mountedRef.current || token !== previewRequestTokenRef.current) return;
      setPreviewError(
        describeOperationError(error, "No se pudo descartar la vista previa."),
      );
    } finally {
      if (mountedRef.current && token === previewRequestTokenRef.current) {
        setDiscardingPreview(false);
      }
    }
  }

  async function handlePreviewRequest(event: FormEvent<HTMLFormElement>) {
    event.preventDefault();
    if (requestingPreview || !onRequestPreview) return;
    if (!canInvalidateSelection()) return;
    if (!activeSourceSelection || activeSourceSelection.count <= 0) {
      setPreviewError(
        "Selecciona al menos un archivo de log antes de generar la vista previa.",
      );
      return;
    }
    let proximityMs: number | null = null;
    if (proximityEnabled) {
      if (!proximityParse.ok) return;
      proximityMs = proximityParse.value;
    }
    const query = createLogPreviewQuery(
      sessionId,
      activeSourceSelection.selectionId,
      minimumLevel,
      proximityMs,
    );
    const requestKey = requestConfigKeyRef.current;
    const token = ++previewRequestTokenRef.current;
    setRequestingPreview(true);
    setPreviewError(null);
    setAttachError(null);
    setAttachNotice(null);
    try {
      const result = await onRequestPreview(query);
      if (
        !mountedRef.current ||
        token !== previewRequestTokenRef.current ||
        requestConfigKeyRef.current !== requestKey
      ) {
        return;
      }
      if (result === undefined || result === null) return;
      let validated: LogPreview;
      try {
        validated = validateLogPreview(result);
      } catch (error) {
        if (controlledPreview === undefined) setInternalPreview(null);
        if (error instanceof LogPreviewContractError) {
          setPreviewError(
            `La vista previa recibida no cumple el contrato v0.1${
              error.path ? ` (${error.path})` : ""
            }: ${error.reason}.`,
          );
        } else {
          setPreviewError("La vista previa recibida no cumple el contrato v0.1.");
        }
        return;
      }
      if (controlledPreview === undefined) {
        setInternalPreview(validated);
        setAcceptedSelectionId(query.selectionId);
        lastSyncedPreviewRef.current = logPreviewSignature(validated);
      }
    } catch (error) {
      if (
        !mountedRef.current ||
        token !== previewRequestTokenRef.current ||
        requestConfigKeyRef.current !== requestKey
      ) {
        return;
      }
      setPreviewError(describeOperationError(error, "No se pudo generar la vista previa."));
    } finally {
      if (mountedRef.current && token === previewRequestTokenRef.current) {
        setRequestingPreview(false);
      }
    }
  }

  function handleToggleEntry(entryId: string, checked: boolean) {
    if (!canSelectEntries || !preview || attaching) return;
    if (!preview.entries.some((entry) => entry.entry_id === entryId)) return;
    setSelectionState((previous) => {
      const base = previous.contextKey === contextKey ? previous.ids : [];
      const next = new Set(base);
      if (checked) {
        next.add(entryId);
      } else {
        next.delete(entryId);
      }
      return { contextKey, ids: Array.from(next) };
    });
    setAttachError(null);
    setAttachNotice(null);
  }

  function handleClearSelection() {
    setSelectionState({ contextKey, ids: [] });
    setAttachError(null);
    setAttachNotice(null);
  }

  function handleClearViewFilters() {
    setSourceFilter("all");
    setEventQuery("");
  }

  async function handleAttachEntries() {
    if (!onAttachEntries || attaching || !canSelectEntries) return;
    if (selectionSnapshot.entryIds.length === 0) return;
    const snapshot = selectionSnapshot;
    const token = ++attachTokenRef.current;
    setAttaching(true);
    setAttachError(null);
    setAttachNotice(null);
    try {
      const outcome = await onAttachEntries(snapshot);
      if (!mountedRef.current || token !== attachTokenRef.current) return;
      if (outcome === false) return;
      setAttachNotice(
        attachSuccessMessage
          ? attachSuccessMessage(snapshot.entryIds.length)
          : `Selección de ${snapshot.entryIds.length} ${
              snapshot.entryIds.length === 1 ? "entrada enviada" : "entradas enviadas"
            } para adjuntar.`,
      );
    } catch (error) {
      if (!mountedRef.current || token !== attachTokenRef.current) return;
      setAttachError(describeOperationError(error, "No se pudo adjuntar la selección."));
    } finally {
      if (mountedRef.current && token === attachTokenRef.current) setAttaching(false);
    }
  }

  const displayedSourceError =
    sourceError ??
    (invalidSourceSelection
      ? "La selección de fuentes recibida no es válida o contiene campos no permitidos."
      : null);
  const selectedCount = selectedEntries.length;
  const selectionDisabled =
    !canSelectEntries || attaching || discardingPreview || discardingSources;
  const appliedProximity = preview?.policy.proximity_window_ms;
  const rootClassName =
    className && className.trim().length > 0
      ? `trace-logs-review ${className}`
      : "trace-logs-review";

  const previewHelpText = !onRequestPreview
    ? "El anfitrión no ha configurado la generación de la vista previa."
    : !activeSourceSelection
      ? "Selecciona archivos con el selector nativo para poder generar la vista previa."
      : activeSourceSelection.count === 0
        ? "La selección no contiene archivos; vuelve a elegir al menos uno."
        : "La petición incluye la sesión, la selección opaca, el nivel mínimo y la proximidad solo si está activa.";

  return (
    <section className={rootClassName} aria-labelledby={headingId}>
      <header className="trace-logs-review__card trace-logs-review__header">
        <div className="trace-logs-review__header-main">
          <div className="trace-logs-review__heading-block">
            <p className="trace-logs-review__eyebrow">TRACE · Evidencia de logs</p>
            <h2 id={headingId} className="trace-logs-review__heading">
              {heading}
            </h2>
            <p className="trace-logs-review__lead">
              Vista previa de logs ya filtrada, anonimizada y acotada por trace-logs. Revisa
              fuentes, omisiones e incertidumbres antes de adjuntar entradas.
            </p>
          </div>
          <div className="trace-logs-review__header-meta">
            <span className="trace-logs-review__chip">
              Sesión <code className="trace-logs-review__mono">{sessionId || "—"}</code>
            </span>
            <span className="trace-logs-review__chip">Contrato v{LOGS_CONTRACT_VERSION}</span>
          </div>
        </div>
        <p className="trace-logs-review__privacy-note">
          <IconShield size={14} />
          <span>
            Solo se muestran identificadores opacos (source-XX), mensajes ya anonimizados y
            metadatos del contrato. No se reciben ni muestran rutas, líneas crudas ni originales.
          </span>
        </p>
      </header>

      <form
        className="trace-logs-review__card trace-logs-review__config"
        onSubmit={handlePreviewRequest}
        aria-labelledby={configTitleId}
        noValidate
      >
        <div className="trace-logs-review__card-head">
          <div>
            <h3 id={configTitleId} className="trace-logs-review__card-title">
              Fuentes y filtros
            </h3>
            <p className="trace-logs-review__card-lead">
              El selector nativo lo abre el anfitrión mediante callback; aquí solo se maneja la
              selección opaca y los filtros de la petición.
            </p>
          </div>
        </div>

        <div className="trace-logs-review__source-picker">
          <button
            type="button"
            className="trace-logs-review__btn trace-logs-review__btn--outline"
            onClick={() => {
              void handleRequestSources();
            }}
            disabled={!onRequestSources || requestingSources || discardingSources}
            aria-busy={requestingSources}
          >
            <IconFolder size={15} />
            <span>
              {requestingSources
                ? "Abriendo selector…"
                : activeSourceSelection
                  ? "Cambiar archivos de log"
                  : "Elegir archivos de log"}
            </span>
          </button>
          {activeSourceSelection && onDiscardSources ? (
            <button
              type="button"
              className="trace-logs-review__btn trace-logs-review__btn--outline trace-logs-review__btn--compact"
              onClick={() => {
                void handleDiscardSources();
              }}
              disabled={requestingSources || discardingSources}
              aria-busy={discardingSources}
            >
              <span>{discardingSources ? "Descartando…" : "Descartar fuentes"}</span>
            </button>
          ) : null}
          <div className="trace-logs-review__source-status" role="status" aria-live="polite">
            {activeSourceSelection ? (
              <>
                <strong>
                  {activeSourceSelection.count}{" "}
                  {activeSourceSelection.count === 1
                    ? "archivo seleccionado"
                    : "archivos seleccionados"}
                </strong>
                <span className="trace-logs-review__muted">
                  {" "}
                  · selección opaca sin rutas
                </span>
              </>
            ) : (
              <span>Ningún archivo seleccionado todavía.</span>
            )}
          </div>
        </div>
        {!onRequestSources ? (
          <p className="trace-logs-review__field-help">
            El anfitrión no ha configurado el selector nativo.
          </p>
        ) : null}
        {displayedSourceError ? (
          <div className="trace-logs-review__alert" role="alert">
            <IconAlert size={15} />
            <span>{displayedSourceError}</span>
          </div>
        ) : null}

        <div className="trace-logs-review__filter-grid">
          <div className="trace-logs-review__field">
            <label htmlFor={levelId} className="trace-logs-review__field-label">
              Nivel mínimo
            </label>
            <select
              id={levelId}
              className="trace-logs-review__select"
              value={minimumLevel}
              onChange={(event) => {
                if (!isLogLevel(event.target.value) || event.target.value === minimumLevel) {
                  return;
                }
                if (!canInvalidateSelection()) return;
                setMinimumLevel(event.target.value);
              }}
            >
              {LOG_LEVELS.map((level) => (
                <option key={level} value={level}>
                  {LOG_LEVEL_LABELS[level]} ({level})
                </option>
              ))}
            </select>
            <p className="trace-logs-review__field-help">
              Se incluyen entradas de nivel igual o superior; las inferiores se reportan como
              omisiones sin contenido.
            </p>
          </div>

          <fieldset className="trace-logs-review__fieldset">
            <legend className="trace-logs-review__field-label">
              Proximidad temporal (opcional)
            </legend>
            <label className="trace-logs-review__checkline" htmlFor={proximityToggleId}>
              <input
                id={proximityToggleId}
                type="checkbox"
                checked={proximityEnabled}
                onChange={(event) => {
                  if (event.target.checked === proximityEnabled) return;
                  if (!canInvalidateSelection()) return;
                  setProximityEnabled(event.target.checked);
                }}
              />
              <span>Activar ventana de proximidad</span>
            </label>
            <div className="trace-logs-review__proximity-row">
              <label
                htmlFor={proximityInputId}
                className="trace-logs-review__field-label trace-logs-review__field-label--sub"
              >
                Ventana (ms)
              </label>
              <input
                id={proximityInputId}
                className="trace-logs-review__input trace-logs-review__input--number"
                type="number"
                inputMode="numeric"
                min={MIN_PROXIMITY_WINDOW_MS}
                max={HARD_MAX_PROXIMITY_WINDOW_MS}
                step={1}
                value={proximityInput}
                disabled={!proximityEnabled}
                onChange={(event) => {
                  if (event.target.value === proximityInput) return;
                  if (proximityEnabled && !canInvalidateSelection()) return;
                  setProximityInput(event.target.value);
                }}
                aria-invalid={proximityEnabled && !proximityParse.ok}
                aria-describedby={
                  proximityEnabled && !proximityParse.ok
                    ? `${proximityHelpId} ${proximityErrorId}`
                    : proximityHelpId
                }
              />
              {!proximityEnabled ? (
                <span className="trace-logs-review__muted">
                  Solo coincidencia exacta por at_ms
                </span>
              ) : null}
            </div>
            <p id={proximityHelpId} className="trace-logs-review__field-help">
              Entre 1 y 2000 ms. Si está desactivada, solo se correlacionan eventos con el mismo
              at_ms. La proximidad es temporal y no atribuye causalidad.
            </p>
            {proximityEnabled && !proximityParse.ok ? (
              <p id={proximityErrorId} className="trace-logs-review__field-error" role="alert">
                {proximityParse.reason}
              </p>
            ) : null}
          </fieldset>
        </div>

        <div className="trace-logs-review__config-actions">
          <button
            type="submit"
            className="trace-logs-review__btn trace-logs-review__btn--primary"
            disabled={
              !onRequestPreview ||
              requestingPreview ||
              !activeSourceSelection ||
              activeSourceSelection.count === 0
            }
            aria-busy={requestingPreview}
            aria-describedby={previewHelpId}
          >
            {requestingPreview ? (
              <>
                <span className="trace-logs-review__spinner" aria-hidden="true" />
                <span>Generando vista previa…</span>
              </>
            ) : (
              <span>{preview ? "Regenerar vista previa" : "Generar vista previa"}</span>
            )}
          </button>
          {preview && onDiscardPreview ? (
            <button
              type="button"
              className="trace-logs-review__btn trace-logs-review__btn--outline trace-logs-review__btn--compact"
              onClick={() => {
                void handleDiscardPreview();
              }}
              disabled={requestingPreview || discardingPreview}
              aria-busy={discardingPreview}
            >
              <span>{discardingPreview ? "Descartando…" : "Descartar vista previa"}</span>
            </button>
          ) : null}
          <p id={previewHelpId} className="trace-logs-review__field-help">
            {previewHelpText}
          </p>
        </div>
        {previewError ? (
          <div className="trace-logs-review__alert" role="alert">
            <IconAlert size={15} />
            <span>{previewError}</span>
          </div>
        ) : null}
      </form>

      {previewValidation.error ? (
        <div className="trace-logs-review__card trace-logs-review__fatal" role="alert">
          <span className="trace-logs-review__fatal-icon">
            <IconAlert size={18} />
          </span>
          <div className="trace-logs-review__fatal-body">
            <h3 className="trace-logs-review__card-title">No se puede mostrar la vista previa</h3>
            <p className="trace-logs-review__fatal-text">
              La vista previa recibida no cumple el contrato de trace-logs v0.1. No se muestran
              entradas ni se permite seleccionarlas.
            </p>
            <p className="trace-logs-review__fatal-detail">
              <code>{previewValidation.error}</code>
            </p>
          </div>
        </div>
      ) : null}

      {previewSessionMismatch ? (
        <div className="trace-logs-review__card trace-logs-review__notice trace-logs-review__notice--danger" role="alert">
          <IconAlert size={15} />
          <span>
            La vista previa pertenece a otra sesión. No se muestran sus entradas ni se permite
            adjuntarlas; genera una vista previa para la sesión activa.
          </span>
        </div>
      ) : null}

      {!rawPreview && !previewValidation.error ? (
        <section
          className="trace-logs-review__card trace-logs-review__empty-card"
          aria-label="Sin vista previa"
        >
          <IconLog size={22} />
          <h3 className="trace-logs-review__card-title">Sin vista previa todavía</h3>
          <p className="trace-logs-review__empty-text">
            Selecciona archivos .log, .txt o .jsonl con el selector nativo, ajusta el nivel y la
            proximidad opcional y pulsa «Generar vista previa». La vista previa aparecerá aquí ya
            filtrada y anonimizada.
          </p>
        </section>
      ) : null}

      {preview && !previewSessionMismatch ? (
        <>
          {previewIsStale ? (
            <div
              className="trace-logs-review__card trace-logs-review__notice trace-logs-review__notice--warning"
              role="status"
            >
              <IconAlert size={15} />
              <span>{staleReason}</span>
            </div>
          ) : null}

          <section
            className="trace-logs-review__card trace-logs-review__summary"
            aria-labelledby={summaryTitleId}
          >
            <div className="trace-logs-review__card-head">
              <div>
                <h3 id={summaryTitleId} className="trace-logs-review__card-title">
                  Resumen de la vista previa
                </h3>
                <p className="trace-logs-review__card-lead">
                  Sesión <span className="trace-logs-review__mono">{preview.session_id}</span> ·{" "}
                  {preview.session.started_at_utc} → {preview.session.ended_at_utc} ·{" "}
                  {preview.session.duration_ms} ms
                </p>
              </div>
              <div className="trace-logs-review__chip-row">
                <span className="trace-logs-review__chip">v{preview.contract_version}</span>
                <span className="trace-logs-review__chip">
                  Nivel mínimo: {LOG_LEVEL_LABELS[preview.policy.filters.minimum_level]}
                </span>
                <span className="trace-logs-review__chip">
                  {appliedProximity !== undefined
                    ? `Proximidad ±${appliedProximity} ms (sin causalidad)`
                    : "Coincidencia exacta por at_ms"}
                </span>
              </div>
            </div>

            <dl className="trace-logs-review__summary-grid">
              <div>
                <dt>Entradas incluidas</dt>
                <dd>{preview.summary.entries_included}</dd>
              </div>
              <div>
                <dt>Fuentes procesadas</dt>
                <dd>
                  {preview.summary.processed_sources} de {preview.summary.selected_sources}
                </dd>
              </div>
              <div>
                <dt>Fuentes omitidas</dt>
                <dd>{preview.summary.skipped_sources}</dd>
              </div>
              <div>
                <dt>Fuentes truncadas</dt>
                <dd>{preview.summary.truncated_sources}</dd>
              </div>
              <div>
                <dt>Bytes leídos</dt>
                <dd>{preview.summary.bytes_read} B</dd>
              </div>
              <div>
                <dt>Omisiones totales</dt>
                <dd>{preview.summary.omitted_total}</dd>
              </div>
              <div>
                <dt>Entradas anonimizadas</dt>
                <dd>{preview.summary.anonymized_entries}</dd>
              </div>
              <div>
                <dt>Entradas correlacionadas</dt>
                <dd>{preview.summary.correlated_entries}</dd>
              </div>
              <div>
                <dt>Incertidumbres</dt>
                <dd>{preview.summary.uncertainty_count}</dd>
              </div>
            </dl>

            {appliedProximity !== undefined ? (
              <p className="trace-logs-review__inline-note">
                La proximidad indica únicamente cercanía temporal en milisegundos; no afirma ni
                implica causalidad entre eventos y entradas.
              </p>
            ) : null}

            <details className="trace-logs-review__limits">
              <summary>Límites aplicados</summary>
              <dl className="trace-logs-review__limits-grid">
                <div>
                  <dt>Bytes por archivo</dt>
                  <dd>{preview.policy.limits.max_bytes_per_file}</dd>
                </div>
                <div>
                  <dt>Bytes totales</dt>
                  <dd>{preview.policy.limits.max_total_bytes}</dd>
                </div>
                <div>
                  <dt>Bytes por línea</dt>
                  <dd>{preview.policy.limits.max_line_bytes}</dd>
                </div>
                <div>
                  <dt>Máximo de entradas</dt>
                  <dd>{preview.policy.limits.max_entries}</dd>
                </div>
                <div>
                  <dt>Máximo de fuentes</dt>
                  <dd>{preview.policy.limits.max_sources}</dd>
                </div>
                <div>
                  <dt>Caracteres por mensaje</dt>
                  <dd>{preview.policy.limits.max_message_chars}</dd>
                </div>
              </dl>
            </details>
          </section>

          <section
            className="trace-logs-review__card trace-logs-review__entries-card"
            aria-labelledby={entriesTitleId}
          >
            <div className="trace-logs-review__card-head">
              <div>
                <h3 id={entriesTitleId} className="trace-logs-review__card-title">
                  Entradas
                </h3>
                <p className="trace-logs-review__card-lead">
                  Mensajes ya anonimizados; la selección explícita empieza vacía y solo se envía
                  al anfitrión mediante callback.
                </p>
              </div>
              <span className="trace-logs-review__chip" aria-live="polite">
                Mostrando {visibleEntries.length} de {preview.entries.length} entradas
              </span>
            </div>

            <div className="trace-logs-review__view-filters">
              <div className="trace-logs-review__field">
                <label htmlFor={sourceFilterId} className="trace-logs-review__field-label">
                  Fuente
                </label>
                <select
                  id={sourceFilterId}
                  className="trace-logs-review__select"
                  value={effectiveSourceFilter}
                  onChange={(event) => {
                    if (event.target.value === effectiveSourceFilter) return;
                    if (!canInvalidateSelection()) return;
                    setSourceFilter(event.target.value);
                  }}
                >
                  <option value="all">Todas las fuentes ({preview.entries.length})</option>
                  {sourceOptions.map((option) => (
                    <option key={option.sourceId} value={option.sourceId}>
                      {option.sourceId} ({option.count})
                    </option>
                  ))}
                </select>
              </div>
              <div className="trace-logs-review__field">
                <label htmlFor={eventQueryId} className="trace-logs-review__field-label">
                  Evento
                </label>
                <input
                  id={eventQueryId}
                  className="trace-logs-review__input"
                  type="search"
                  value={eventQuery}
                  onChange={(event) => {
                    if (event.target.value === eventQuery) return;
                    if (!canInvalidateSelection()) return;
                    setEventQuery(event.target.value);
                  }}
                  placeholder="ID, mensaje, nivel o evidencia"
                  aria-describedby={viewFilterHelpId}
                />
              </div>
            </div>
            <p id={viewFilterHelpId} className="trace-logs-review__field-help">
              Filtro local de vista por fuente y evento; no vuelve a generar la vista previa. Al
              cambiar un filtro se desactiva la selección explícita.
            </p>

            <div className="trace-logs-review__selection-bar">
              <div className="trace-logs-review__selection-copy">
                <strong aria-live="polite">
                  {selectedCount === 0
                    ? "Ninguna entrada seleccionada"
                    : `${selectedCount} ${
                        selectedCount === 1 ? "entrada seleccionada" : "entradas seleccionadas"
                      }`}
                </strong>
                <p>
                  Ninguna entrada se adjunta por defecto: marca «Adjuntar» en las entradas que
                  quieras incluir.
                </p>
              </div>
              <div className="trace-logs-review__selection-actions">
                <button
                  type="button"
                  className="trace-logs-review__btn trace-logs-review__btn--outline trace-logs-review__btn--compact"
                  onClick={handleClearSelection}
                  disabled={selectedCount === 0 || attaching}
                >
                  Limpiar selección
                </button>
                {onAttachEntries ? (
                  <button
                    type="button"
                    className="trace-logs-review__btn trace-logs-review__btn--primary trace-logs-review__btn--compact"
                    onClick={() => {
                      void handleAttachEntries();
                    }}
                    disabled={
                      selectedCount === 0 ||
                      !canSelectEntries ||
                      attaching ||
                      discardingPreview ||
                      discardingSources
                    }
                    aria-busy={attaching}
                  >
                    <IconAttach size={14} />
                    <span>
                      {attaching
                        ? attachActionLabel === "Adjuntar selección"
                          ? "Adjuntando…"
                          : "Guardando…"
                        : `${attachActionLabel} (${selectedCount})`}
                    </span>
                  </button>
                ) : null}
              </div>
            </div>
            {attachError ? (
              <div className="trace-logs-review__alert" role="alert">
                <IconAlert size={15} />
                <span>{attachError}</span>
              </div>
            ) : null}
            {attachNotice ? (
              <div
                className="trace-logs-review__notice trace-logs-review__notice--success"
                role="status"
              >
                <IconCheck size={15} />
                <span>{attachNotice}</span>
              </div>
            ) : null}

            {preview.entries.length === 0 ? (
              <p className="trace-logs-review__empty-entries">
                La vista previa no contiene entradas con los filtros aplicados. Revisa las
                omisiones y las incertidumbres.
              </p>
            ) : visibleEntries.length === 0 ? (
              <div className="trace-logs-review__empty-entries">
                <p>Ninguna entrada coincide con el filtro de vista actual.</p>
                <button
                  type="button"
                  className="trace-logs-review__btn trace-logs-review__btn--outline trace-logs-review__btn--compact"
                  onClick={handleClearViewFilters}
                >
                  Limpiar filtros de vista
                </button>
              </div>
            ) : (
              <ul className="trace-logs-review__entries">
                {visibleEntries.map((entry) => (
                  <li key={entry.entry_id}>
                    <LogPreviewEntryCard
                      entry={entry}
                      selected={selectedIdSet.has(entry.entry_id)}
                      selectionDisabled={selectionDisabled}
                      proximityActive={appliedProximity !== undefined}
                      onToggleSelected={handleToggleEntry}
                    />
                  </li>
                ))}
              </ul>
            )}
          </section>

          <LogPreviewDiagnostics preview={preview} />
        </>
      ) : null}
    </section>
  );
}
