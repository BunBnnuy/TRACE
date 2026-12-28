import {
  useEffect,
  useId,
  useMemo,
  useRef,
  useState,
  type ChangeEvent,
} from "react";
import "./analysis.css";
import { AnalysisResults } from "./AnalysisResults";
import type { EvidenceNavigationMarker } from "./AnalysisEvidenceDetail";
import {
  ANALYSIS_EFFORT_VALUES,
  ANALYSIS_INPUT_SCHEMA,
  ANALYSIS_INPUT_SCHEMA_VERSION,
  MAX_CONTEXT_JSON_BYTES,
  MAX_SELECTED_IMAGES,
  MAX_SELECTED_LOG_ENTRIES,
  AnalysisContractError,
  isValidIdentifier,
  utf8ByteLength,
  validateAnalysisPreview,
  validateAnalysisResponse,
  validateLogEntryCandidates,
  validateProviders,
  validateScreenshotCandidates,
  type AnalysisPreviewData,
  type AnalysisProvider,
  type AnalysisRequest,
  type LogEntryCandidate,
  type ModelResponse,
  type ScreenshotCandidate,
} from "./contract";
import {
  LOG_LEVEL_LABELS,
  OMISSION_LABELS,
  describeAnalysisContractError,
  describeAnalysisError,
  describeProviderUnavailable,
  formatBytes,
  formatDimensions,
  formatInteger,
  formatMs,
} from "./format";
import {
  IconAlert,
  IconCheck,
  IconEye,
  IconImage,
  IconLog,
  IconPlay,
  IconRefresh,
  IconShield,
  IconX,
} from "./icons";
import type {
  AnalysisPreviewProps,
  AnalysisWorkOptions,
  NavigateAnalysisEvidenceHandler,
  PrepareAnalysisPreviewHandler,
  RunAnalysisHandler,
} from "./integration";
import { analysisCatalogIdentity, buildAnalysisRequest, copyAnalysisRequest } from "./model";

const DEFAULT_HEADING = "Vista previa del análisis";

function mergeClassNames(base: string, extra: string | undefined): string {
  return extra && extra.trim().length > 0 ? `${base} ${extra}` : base;
}

type CatalogValidation =
  | {
      ok: true;
      screenshots: ScreenshotCandidate[];
      logEntries: LogEntryCandidate[];
      providers: AnalysisProvider[];
    }
  | { ok: false; path: string; reason: string };

function validateCatalogProps(
  sessionId: string,
  screenshots: readonly ScreenshotCandidate[],
  logEntries: readonly LogEntryCandidate[],
  providers: readonly AnalysisProvider[],
): CatalogValidation {
  try {
    if (!isValidIdentifier(sessionId)) {
      throw new AnalysisContractError("sessionId", "no es un identificador de sesión válido");
    }
    return {
      ok: true,
      screenshots: validateScreenshotCandidates(screenshots),
      logEntries: validateLogEntryCandidates(logEntries),
      providers: validateProviders(providers),
    };
  } catch (error) {
    if (error instanceof AnalysisContractError) {
      return { ok: false, path: error.path, reason: error.reason };
    }
    return { ok: false, path: "", reason: "los catálogos no cumplen el contrato local" };
  }
}

function AnalysisPreviewFatal({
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
      className={mergeClassNames("trace-analysis", className)}
      aria-labelledby={headingId}
    >
      <div className="trace-analysis__fatal" role="alert">
        <span className="trace-analysis__fatal-icon" aria-hidden="true">
          <IconAlert size={20} />
        </span>
        <div className="trace-analysis__fatal-body">
          <p className="trace-analysis__eyebrow trace-analysis__eyebrow--small">
            TRACE · Análisis asistido
          </p>
          <h2 id={headingId} className="trace-analysis__heading">
            {heading}
          </h2>
          <p className="trace-analysis__fatal-title">
            No se puede preparar la vista previa del análisis
          </p>
          <p className="trace-analysis__fatal-text">
            La sesión o los catálogos aportados por el anfitrión no cumplen el contrato
            local de <code>trace-analysis</code>. No se solicitan vistas previas ni se
            ejecuta ningún análisis.
          </p>
          <p className="trace-analysis__fatal-detail">
            {path ? <code>{path}</code> : null}
            {path ? " · " : null}
            {reason}
          </p>
        </div>
      </div>
    </section>
  );
}

interface ResultState {
  response: ModelResponse;
  provider: AnalysisProvider;
}

interface NavigationState extends EvidenceNavigationMarker {
  evidenceId: string;
  nonce: number;
}

interface WorkspaceProps {
  sessionId: string;
  screenshots: readonly ScreenshotCandidate[];
  logEntries: readonly LogEntryCandidate[];
  providers: readonly AnalysisProvider[];
  onPreparePreview: PrepareAnalysisPreviewHandler;
  onRunAnalysis: RunAnalysisHandler;
  onNavigateEvidence?: NavigateAnalysisEvidenceHandler;
  heading: string;
  className?: string;
}

function AnalysisPreviewWorkspace({
  sessionId,
  screenshots,
  logEntries,
  providers,
  onPreparePreview,
  onRunAnalysis,
  onNavigateEvidence,
  heading,
  className,
}: WorkspaceProps) {
  const headingId = useId();
  const providerHelpId = useId();
  const providerTitleId = useId();
  const providerFieldId = useId();
  const modelFieldId = useId();
  const effortFieldId = useId();
  const selectionTitleId = useId();
  const imagesTitleId = useId();
  const logsTitleId = useId();
  const previewTitleId = useId();
  const exactTextTitleId = useId();
  const exactTextHelpId = useId();
  const confirmationId = useId();
  const runHelpId = useId();
  const externalWarningTitleId = useId();

  const [selectedScreenshotIds, setSelectedScreenshotIds] = useState<string[]>([]);
  const [selectedLogEntryIds, setSelectedLogEntryIds] = useState<string[]>([]);
  const [providerId, setProviderId] = useState("");
  const [modelValue, setModelValue] = useState("");
  const [effortValue, setEffortValue] = useState("");
  const [preparing, setPreparing] = useState(false);
  const [analyzing, setAnalyzing] = useState(false);
  const [preview, setPreview] = useState<AnalysisPreviewData | null>(null);
  const [confirmed, setConfirmed] = useState(false);
  const [result, setResult] = useState<ResultState | null>(null);
  const [prepareError, setPrepareError] = useState<string | null>(null);
  const [analysisError, setAnalysisError] = useState<string | null>(null);
  const [notice, setNotice] = useState<string | null>(null);
  const [activeEvidenceId, setActiveEvidenceId] = useState<string | null>(null);
  const [navigation, setNavigation] = useState<NavigationState | null>(null);

  const mountedRef = useRef(true);
  const workTokenRef = useRef(0);
  const controllerRef = useRef<AbortController | null>(null);
  const navigationNonceRef = useRef(0);
  const detailRef = useRef<HTMLElement | null>(null);

  useEffect(() => {
    mountedRef.current = true;
    return () => {
      mountedRef.current = false;
      workTokenRef.current += 1;
      controllerRef.current?.abort();
      controllerRef.current = null;
    };
  }, []);

  useEffect(() => {
    if (!navigation) return;
    const detail = detailRef.current;
    if (!detail) return;
    if (typeof detail.focus === "function") {
      detail.focus({ preventScroll: true });
    }
    if (typeof detail.scrollIntoView === "function") {
      detail.scrollIntoView({ block: "nearest" });
    }
  }, [navigation]);

  const selectedScreenshotSet = useMemo(
    () => new Set(selectedScreenshotIds),
    [selectedScreenshotIds],
  );
  const selectedLogSet = useMemo(() => new Set(selectedLogEntryIds), [selectedLogEntryIds]);
  const orderedScreenshots = useMemo(
    () => screenshots.filter((item) => selectedScreenshotSet.has(item.screenshot_id)),
    [screenshots, selectedScreenshotSet],
  );
  const orderedLogs = useMemo(
    () => logEntries.filter((item) => selectedLogSet.has(item.entry_id)),
    [logEntries, selectedLogSet],
  );
  const selectedProvider = providers.find((provider) => provider.id === providerId) ?? null;
  const imagesAtLimit = selectedScreenshotIds.length >= MAX_SELECTED_IMAGES;
  const logsAtLimit = selectedLogEntryIds.length >= MAX_SELECTED_LOG_ENTRIES;
  const hasSelection =
    selectedScreenshotIds.length > 0 || selectedLogEntryIds.length > 0;
  const isBusy = preparing || analyzing;
  const canConfirm = preview !== null && !isBusy;
  const selectedProviderAvailable =
    selectedProvider !== null && selectedProvider.available !== false;
  const canAnalyze =
    preview !== null && selectedProviderAvailable && confirmed && !isBusy;
  const activeEvidence =
    preview && activeEvidenceId
      ? (preview.context.evidence_index.find(
          (entry) => entry.evidence_id === activeEvidenceId,
        ) ?? null)
      : null;

  function abortActiveWork(): void {
    workTokenRef.current += 1;
    const controller = controllerRef.current;
    controllerRef.current = null;
    controller?.abort();
  }

  function startWork(): { token: number; controller: AbortController } {
    abortActiveWork();
    const controller = new AbortController();
    controllerRef.current = controller;
    return { token: workTokenRef.current, controller };
  }

  function clearOutputs(): void {
    setPrepareError(null);
    setAnalysisError(null);
    setResult(null);
    setConfirmed(false);
    setActiveEvidenceId(null);
    setNavigation(null);
  }

  function invalidateEverything(message: string | null): void {
    abortActiveWork();
    setPreparing(false);
    setAnalyzing(false);
    setPreview(null);
    clearOutputs();
    setNotice(message);
  }

  function buildCurrentRequest(): AnalysisRequest {
    return buildAnalysisRequest(
      screenshots,
      logEntries,
      selectedScreenshotIds,
      selectedLogEntryIds,
    );
  }

  function handleToggleScreenshot(id: string): void {
    if (!screenshots.some((item) => item.screenshot_id === id)) return;
    const selected = selectedScreenshotSet.has(id);
    if (!selected && imagesAtLimit) return;
    const hadState = isBusy || preview !== null || result !== null || confirmed;
    invalidateEverything(
      hadState
        ? "La selección de imágenes cambió: se canceló el trabajo en curso y se invalidaron la vista previa, la confirmación y los resultados."
        : null,
    );
    setSelectedScreenshotIds((current) =>
      selected
        ? current.filter((item) => item !== id)
        : current.includes(id)
          ? current
          : [...current, id],
    );
  }

  function handleToggleLog(id: string): void {
    if (!logEntries.some((item) => item.entry_id === id)) return;
    const selected = selectedLogSet.has(id);
    if (!selected && logsAtLimit) return;
    const hadState = isBusy || preview !== null || result !== null || confirmed;
    invalidateEverything(
      hadState
        ? "La selección de logs cambió: se canceló el trabajo en curso y se invalidaron la vista previa, la confirmación y los resultados."
        : null,
    );
    setSelectedLogEntryIds((current) =>
      selected
        ? current.filter((item) => item !== id)
        : current.includes(id)
          ? current
          : [...current, id],
    );
  }

  function handleClearSelection(): void {
    if (!hasSelection) return;
    const hadState = isBusy || preview !== null || result !== null || confirmed;
    invalidateEverything(
      hadState
        ? "Se quitó la selección: se canceló el trabajo en curso y se invalidaron la vista previa, la confirmación y los resultados."
        : null,
    );
    setSelectedScreenshotIds([]);
    setSelectedLogEntryIds([]);
  }

  function handleProviderChange(event: ChangeEvent<HTMLSelectElement>): void {
    const nextId = event.target.value;
    if (nextId === providerId) return;
    const nextProvider =
      nextId === "" ? null : providers.find((provider) => provider.id === nextId) ?? null;
    if (nextId !== "" && !nextProvider) return;
    if (nextProvider && nextProvider.available === false) return;
    const hadState = isBusy || preview !== null || result !== null || confirmed;
    invalidateEverything(
      hadState
        ? "El proveedor cambió: se canceló el trabajo en curso y se invalidaron la vista previa, la confirmación y los resultados. Vuelve a preparar la vista previa y confirma de nuevo."
        : null,
    );
    setProviderId(nextId);
  }

  function handleModelChange(event: ChangeEvent<HTMLInputElement>): void {
    if (isBusy) return;
    const next = event.target.value;
    if (next === modelValue) return;
    setModelValue(next);
    if (preview !== null || result !== null || confirmed) {
      setConfirmed(false);
      setResult(null);
      setAnalysisError(null);
      setActiveEvidenceId(null);
      setNavigation(null);
      setNotice(
        "Cambió el modelo opcional: se invalidaron la confirmación y los resultados. Revisa de nuevo y confirma.",
      );
    }
  }

  function handleEffortChange(event: ChangeEvent<HTMLSelectElement>): void {
    if (isBusy) return;
    const next = event.target.value;
    if (next === effortValue) return;
    setEffortValue(next);
    if (preview !== null || result !== null || confirmed) {
      setConfirmed(false);
      setResult(null);
      setAnalysisError(null);
      setActiveEvidenceId(null);
      setNavigation(null);
      setNotice(
        "Cambió el esfuerzo opcional: se invalidaron la confirmación y los resultados. Revisa de nuevo y confirma.",
      );
    }
  }

  function handleConfirmChange(event: ChangeEvent<HTMLInputElement>): void {
    if (!canConfirm) {
      setConfirmed(false);
      return;
    }
    setConfirmed(event.target.checked);
  }

  async function handlePreparePreview(): Promise<void> {
    if (isBusy) return;
    const request = buildCurrentRequest();
    const { token, controller } = startWork();
    setPreparing(true);
    setAnalyzing(false);
    setPreview(null);
    clearOutputs();
    setNotice(null);
    const options: AnalysisWorkOptions = { signal: controller.signal };

    try {
      const raw = await onPreparePreview(copyAnalysisRequest(request), options);
      if (!mountedRef.current || token !== workTokenRef.current || controller.signal.aborted) {
        return;
      }
      let validated: AnalysisPreviewData;
      try {
        validated = validateAnalysisPreview(raw, {
          sessionId,
          screenshots,
          logEntries,
          request,
        });
      } catch (error) {
        if (
          !mountedRef.current ||
          token !== workTokenRef.current ||
          controller.signal.aborted
        ) {
          return;
        }
        if (error instanceof AnalysisContractError) {
          setPrepareError(
            `La vista previa recibida no cumple el contrato de trace-analysis (${describeAnalysisContractError(error)}).`,
          );
        } else {
          setPrepareError(
            "La vista previa recibida no cumple el contrato de trace-analysis.",
          );
        }
        return;
      }
      if (!mountedRef.current || token !== workTokenRef.current || controller.signal.aborted) {
        return;
      }
      setPreview(validated);
      setConfirmed(false);
      setPrepareError(null);
      setAnalysisError(null);
      setResult(null);
      setActiveEvidenceId(null);
      setNavigation(null);
      setNotice(
        "Vista previa lista. Revisa el texto exacto, elige un proveedor y confirma para solicitar el análisis.",
      );
    } catch (error) {
      if (!mountedRef.current || token !== workTokenRef.current || controller.signal.aborted) {
        return;
      }
      setPrepareError(
        describeAnalysisError(
          error,
          "No se pudo preparar la vista previa. Inténtalo de nuevo.",
        ),
      );
    } finally {
      if (mountedRef.current && token === workTokenRef.current) {
        setPreparing(false);
        if (controllerRef.current === controller) controllerRef.current = null;
      }
    }
  }

  function handleCancelPrepare(): void {
    if (!preparing) return;
    abortActiveWork();
    setPreparing(false);
    setPrepareError(null);
    setNotice("Preparación cancelada. No se generó ninguna vista previa.");
  }

  async function handleRunAnalysis(): Promise<void> {
    if (!canAnalyze || !preview || !selectedProvider) return;
    const previewSnapshot = preview;
    const providerSnapshot = selectedProvider;
    const request = buildCurrentRequest();
    const trimmedModel = modelValue.trim();
    const submission = {
      sessionId,
      providerId: providerSnapshot.id,
      request: copyAnalysisRequest(request),
      contextJson: previewSnapshot.context_json,
      ...(trimmedModel.length > 0 ? { model: trimmedModel } : {}),
      ...(effortValue.length > 0 ? { effort: effortValue } : {}),
    };
    const { token, controller } = startWork();
    setAnalyzing(true);
    setAnalysisError(null);
    setResult(null);
    setActiveEvidenceId(null);
    setNavigation(null);
    setNotice(null);
    const options: AnalysisWorkOptions = { signal: controller.signal };

    try {
      const raw = await onRunAnalysis(submission, options);
      if (!mountedRef.current || token !== workTokenRef.current || controller.signal.aborted) {
        return;
      }
      let validated: ModelResponse;
      try {
        validated = validateAnalysisResponse(raw, previewSnapshot.context.evidence_index);
      } catch (error) {
        if (
          !mountedRef.current ||
          token !== workTokenRef.current ||
          controller.signal.aborted
        ) {
          return;
        }
        if (error instanceof AnalysisContractError) {
          setAnalysisError(
            `No se muestran resultados: la respuesta no supera la validación de esquema y citas (${describeAnalysisContractError(error)}).`,
          );
        } else {
          setAnalysisError(
            "No se muestran resultados: la respuesta no supera la validación de esquema y citas.",
          );
        }
        return;
      }
      if (!mountedRef.current || token !== workTokenRef.current || controller.signal.aborted) {
        return;
      }
      setResult({ response: validated, provider: providerSnapshot });
      setAnalysisError(null);
      setNotice(
        "Análisis completado. Las citas mostradas fueron validadas contra la evidencia de la vista previa.",
      );
    } catch (error) {
      if (!mountedRef.current || token !== workTokenRef.current || controller.signal.aborted) {
        return;
      }
      setResult(null);
      setAnalysisError(
        describeAnalysisError(error, "No se pudo completar el análisis. Inténtalo de nuevo."),
      );
    } finally {
      if (mountedRef.current && token === workTokenRef.current) {
        setAnalyzing(false);
        if (controllerRef.current === controller) controllerRef.current = null;
      }
    }
  }

  function handleCancelAnalysis(): void {
    if (!analyzing) return;
    abortActiveWork();
    setAnalyzing(false);
    setConfirmed(false);
    setResult(null);
    setAnalysisError(null);
    setActiveEvidenceId(null);
    setNavigation(null);
    setNotice(
      "Análisis cancelado. Se restableció la confirmación y no se muestran resultados.",
    );
  }

  function handleNavigateCitation(
    evidenceId: string,
    findingIndex: number,
    citationIndex: number,
  ): void {
    const previewSnapshot = preview;
    if (!previewSnapshot || !result) return;
    const finding = result.response.findings[findingIndex];
    if (!finding || finding.evidence_ids[citationIndex] !== evidenceId) return;
    const entry = previewSnapshot.context.evidence_index.find(
      (item) => item.evidence_id === evidenceId,
    );
    if (!entry) return;
    navigationNonceRef.current += 1;
    setActiveEvidenceId(evidenceId);
    setNavigation({
      evidenceId,
      findingIndex,
      citationIndex,
      nonce: navigationNonceRef.current,
    });
    if (onNavigateEvidence) {
      try {
        onNavigateEvidence({
          evidence_id: entry.evidence_id,
          kind: entry.kind,
          source_ref: entry.source_ref,
          trust: entry.trust,
          findingIndex,
          citationIndex,
        });
      } catch {
        // La navegación interna ya quedó aplicada; un fallo del aviso opcional no la revierte.
      }
    }
  }

  const displayHeading = heading.trim().length > 0 ? heading : DEFAULT_HEADING;
  const imageCount = orderedScreenshots.length;
  const logCount = orderedLogs.length;
  const omissionCount = preview?.context.omissions.length ?? 0;
  const untrustedCount = preview?.context.untrusted_data.length ?? 0;

  let providerStatusTitle: string;
  let providerStatusText: string;
  let providerStatusTone: "neutral" | "warning" | "ok";
  if (!selectedProvider) {
    providerStatusTitle = "Sin proveedor seleccionado";
    providerStatusText = "Elige un proveedor para preparar la solicitud de análisis.";
    providerStatusTone = "neutral";
  } else if (selectedProvider.externalProcessing === true) {
    providerStatusTitle = "Procesamiento externo declarado";
    providerStatusText =
      "El proveedor declara que procesa los datos fuera de este equipo.";
    providerStatusTone = "warning";
  } else if (selectedProvider.externalProcessing === false) {
    providerStatusTitle = "Procesamiento local declarado";
    providerStatusText =
      "El proveedor declara procesamiento local; la advertencia de posible procesamiento externo sigue aplicando si su política cambia.";
    providerStatusTone = "ok";
  } else {
    providerStatusTitle = "Destino de procesamiento no declarado";
    providerStatusText =
      "El proveedor no declara dónde procesa los datos; asume que pueden salir de este equipo.";
    providerStatusTone = "neutral";
  }

  let runHelpMessage: string;
  if (preparing) {
    runHelpMessage = "Espera a que termine la vista previa o cancélala para cambiar de enfoque.";
  } else if (analyzing) {
    runHelpMessage =
      "Análisis en curso. Puedes cancelarlo; si cambian los datos o el proveedor, también se cancelará.";
  } else if (!preview) {
    runHelpMessage =
      "Prepara una vista previa para poder confirmar el texto exacto que se compartirá.";
  } else if (!selectedProvider) {
    runHelpMessage = "Elige un proveedor para poder solicitar el análisis.";
  } else if (selectedProvider.available === false) {
    runHelpMessage = `El proveedor ${selectedProvider.name} no está disponible en esta versión.`;
  } else if (!confirmed) {
    runHelpMessage =
      "Marca la confirmación para habilitar la solicitud. Aún no se ha enviado nada.";
  } else {
    runHelpMessage = `Listo para solicitar el análisis con ${selectedProvider.name}. Solo se compartirán el texto exacto mostrado y las imágenes seleccionadas.`;
  }

  return (
    <section className={mergeClassNames("trace-analysis", className)} aria-labelledby={headingId}>
      <header className="trace-analysis__card trace-analysis__header">
        <div className="trace-analysis__header-main">
          <div className="trace-analysis__heading-block">
            <p className="trace-analysis__eyebrow">TRACE · Análisis asistido</p>
            <h2 id={headingId} className="trace-analysis__heading">
              {displayHeading}
            </h2>
            <p className="trace-analysis__lead">
              Revisa qué evidencia y qué texto exacto se compartirían antes de confirmar un
              análisis. La interfaz no conecta modelos ni envía nada por sí sola.
            </p>
          </div>
          <div className="trace-analysis__chip-row" aria-label="Garantías de la vista previa">
            <span className="trace-analysis__chip">
              <IconEye size={13} />
              Selección explícita
            </span>
            <span className="trace-analysis__chip trace-analysis__chip--accent">
              <IconShield size={13} />
              Sin envío automático
            </span>
          </div>
        </div>
        <div className="trace-analysis__session-line">
          <span className="trace-analysis__session-label">Sesión</span>
          <code className="trace-analysis__mono">{sessionId}</code>
          <span className="trace-analysis__dot" aria-hidden="true">
            ·
          </span>
          <span>Contrato de contexto {ANALYSIS_INPUT_SCHEMA} v{ANALYSIS_INPUT_SCHEMA_VERSION}</span>
        </div>
      </header>

      <div
        className="trace-analysis__notice"
        data-role="notice"
        role="status"
        aria-live="polite"
      >
        {notice ? (
          <span className="trace-analysis__notice-inner">
            <IconCheck size={14} />
            {notice}
          </span>
        ) : null}
      </div>

      <section className="trace-analysis__card" aria-labelledby={providerTitleId}>
        <header className="trace-analysis__section-head">
          <div>
            <p className="trace-analysis__eyebrow">Destino</p>
            <h3 id={providerTitleId} className="trace-analysis__section-title">
              Proveedor del análisis
            </h3>
            <p className="trace-analysis__section-lead">
              Elige explícitamente entre los proveedores declarados por el anfitrión. Esta
              vista previa no realiza ninguna llamada de red ni de modelo.
            </p>
          </div>
        </header>
        <div className="trace-analysis__provider-grid">
          <div className="trace-analysis__field">
            <label htmlFor={providerFieldId} className="trace-analysis__label">
              Proveedor
            </label>
            <select
              id={providerFieldId}
              className="trace-analysis__select"
              value={providerId}
              onChange={handleProviderChange}
              disabled={providers.length === 0}
              aria-describedby={providerHelpId}
              data-role="provider-select"
            >
              <option value="">
                {providers.length === 0
                  ? "Sin proveedores configurados"
                  : "Selecciona un proveedor…"}
              </option>
              {providers.map((provider) => (
                <option
                  key={provider.id}
                  value={provider.id}
                  disabled={provider.available === false}
                >
                  {provider.available === false
                    ? `${provider.name} — No disponible: ${describeProviderUnavailable(provider.unavailableReason)}`
                    : provider.name}
                </option>
              ))}
            </select>
            <p id={providerHelpId} className="trace-analysis__field-help">
              {providers.length === 0
                ? "El anfitrión no ha declarado proveedores; podrás preparar la vista previa, pero no solicitar el análisis."
                : "El proveedor y su política de datos los determina el anfitrión."}
            </p>
          </div>
          <div
            className={`trace-analysis__provider-status trace-analysis__provider-status--${providerStatusTone}`}
            data-role="provider-status"
          >
            <span className="trace-analysis__chip trace-analysis__chip--plain">
              {providerStatusTitle}
            </span>
            <p>{providerStatusText}</p>
            {selectedProvider?.description ? (
              <p className="trace-analysis__provider-description">
                {selectedProvider.description}
              </p>
            ) : null}
          </div>
        </div>

        <div className="trace-analysis__provider-grid trace-analysis__provider-options">
          <div className="trace-analysis__field">
            <label htmlFor={modelFieldId} className="trace-analysis__label">
              Modelo (opcional)
            </label>
            <input
              id={modelFieldId}
              className="trace-analysis__select"
              type="text"
              value={modelValue}
              onChange={handleModelChange}
              disabled={isBusy}
              maxLength={128}
              spellCheck={false}
              autoComplete="off"
              placeholder="Predeterminado del proveedor"
              data-role="model-input"
            />
            <p className="trace-analysis__field-help">
              Alias o identificador del modelo; trace-runner valida el valor antes de ejecutar.
            </p>
          </div>
          <div className="trace-analysis__field">
            <label htmlFor={effortFieldId} className="trace-analysis__label">
              Esfuerzo (opcional)
            </label>
            <select
              id={effortFieldId}
              className="trace-analysis__select"
              value={effortValue}
              onChange={handleEffortChange}
              disabled={isBusy}
              data-role="effort-select"
            >
              <option value="">Predeterminado del proveedor</option>
              {ANALYSIS_EFFORT_VALUES.map((effort) => (
                <option key={effort} value={effort}>
                  {effort}
                </option>
              ))}
            </select>
            <p className="trace-analysis__field-help">
              Nivel de esfuerzo opcional admitido por trace-runner para Claude Code.
            </p>
          </div>
        </div>

        <aside
          className="trace-analysis__external-warning"
          role="note"
          aria-labelledby={externalWarningTitleId}
          data-role="external-warning"
        >
          <span className="trace-analysis__warning-icon" aria-hidden="true">
            <IconAlert size={18} />
          </span>
          <div>
            <h4 id={externalWarningTitleId} className="trace-analysis__warning-title">
              Posible procesamiento externo
            </h4>
            <p>
              Al confirmar y solicitar el análisis, el texto exacto de la vista previa y las
              imágenes seleccionadas pueden salir de este equipo y ser procesados por el
              proveedor elegido o sus servicios. TRACE no envía nada automáticamente y este
              componente no ejecuta ningún modelo.
            </p>
          </div>
        </aside>
      </section>

      <section className="trace-analysis__card" aria-labelledby={selectionTitleId}>
        <header className="trace-analysis__section-head">
          <div>
            <p className="trace-analysis__eyebrow">Evidencia</p>
            <h3 id={selectionTitleId} className="trace-analysis__section-title">
              Selección explícita de imágenes y logs
            </h3>
            <p className="trace-analysis__section-lead">
              Nada se selecciona por defecto. Elige manualmente las capturas y entradas de
              log que quieres incluir; los documentos Markdown y los textos libres del paquete
              nunca activan selecciones.
            </p>
          </div>
          <button
            type="button"
            className="trace-analysis__btn trace-analysis__btn--ghost"
            onClick={handleClearSelection}
            disabled={!hasSelection}
            data-action="clear-selection"
          >
            Quitar selección
          </button>
        </header>

        <div className="trace-analysis__catalog-grid">
          <div className="trace-analysis__catalog-column">
            <div className="trace-analysis__catalog-head">
              <h4 id={imagesTitleId} className="trace-analysis__catalog-title">
                <IconImage size={15} />
                Imágenes
              </h4>
              <span
                className={`trace-analysis__selection-count${
                  imagesAtLimit ? " trace-analysis__selection-count--limit" : ""
                }`}
                data-role="images-count"
              >
                {imageCount} / {MAX_SELECTED_IMAGES} seleccionadas
              </span>
            </div>
            <p className="trace-analysis__catalog-help" aria-live="polite">
              {imagesAtLimit
                ? "Límite de 16 imágenes alcanzado: desmarca alguna para elegir otra."
                : "Máximo 16 imágenes y 64 MiB agregados. Los PNG verificados se adjuntan por separado del texto."}
            </p>
            {screenshots.length === 0 ? (
              <p className="trace-analysis__empty">
                El catálogo no contiene capturas exportadas.
              </p>
            ) : (
              <ul className="trace-analysis__catalog" aria-labelledby={imagesTitleId}>
                {screenshots.map((candidate) => {
                  const checked = selectedScreenshotSet.has(candidate.screenshot_id);
                  const disabled = !checked && imagesAtLimit;
                  return (
                    <li
                      key={candidate.screenshot_id}
                      className={`trace-analysis__option${
                        checked ? " trace-analysis__option--selected" : ""
                      }`}
                      data-screenshot-id={candidate.screenshot_id}
                    >
                      <label className="trace-analysis__option-label">
                        <input
                          type="checkbox"
                          className="trace-analysis__checkbox"
                          checked={checked}
                          disabled={disabled}
                          onChange={() => handleToggleScreenshot(candidate.screenshot_id)}
                          data-role="screenshot-checkbox"
                        />
                        <span className="trace-analysis__option-body">
                          <span className="trace-analysis__option-name">
                            <code>{candidate.screenshot_id}</code>
                          </span>
                          <span className="trace-analysis__option-meta">
                            <code>{candidate.package_path}</code>
                          </span>
                          <span className="trace-analysis__option-meta">
                            {formatDimensions(candidate.width, candidate.height)} ·{" "}
                            {formatBytes(candidate.bytes)} · SHA-256{" "}
                            <code title={candidate.sha256}>
                              {candidate.sha256.slice(0, 12)}…
                            </code>
                          </span>
                        </span>
                      </label>
                    </li>
                  );
                })}
              </ul>
            )}
          </div>

          <div className="trace-analysis__catalog-column">
            <div className="trace-analysis__catalog-head">
              <h4 id={logsTitleId} className="trace-analysis__catalog-title">
                <IconLog size={15} />
                Logs filtrados
              </h4>
              <span
                className={`trace-analysis__selection-count${
                  logsAtLimit ? " trace-analysis__selection-count--limit" : ""
                }`}
                data-role="logs-count"
              >
                {logCount} / {MAX_SELECTED_LOG_ENTRIES} seleccionadas
              </span>
            </div>
            <p className="trace-analysis__catalog-help" aria-live="polite">
              {logsAtLimit
                ? "Límite de 32 entradas alcanzado: desmarca alguna para elegir otra."
                : "Máximo 32 entradas. El catálogo solo muestra metadatos; el mensaje se incorpora al contexto como dato no confiable."}
            </p>
            {logEntries.length === 0 ? (
              <p className="trace-analysis__empty">
                El paquete no tiene entradas de log filtradas disponibles.
              </p>
            ) : (
              <ul className="trace-analysis__catalog" aria-labelledby={logsTitleId}>
                {logEntries.map((candidate) => {
                  const checked = selectedLogSet.has(candidate.entry_id);
                  const disabled = !checked && logsAtLimit;
                  return (
                    <li
                      key={candidate.entry_id}
                      className={`trace-analysis__option${
                        checked ? " trace-analysis__option--selected" : ""
                      }`}
                      data-log-entry-id={candidate.entry_id}
                    >
                      <label className="trace-analysis__option-label">
                        <input
                          type="checkbox"
                          className="trace-analysis__checkbox"
                          checked={checked}
                          disabled={disabled}
                          onChange={() => handleToggleLog(candidate.entry_id)}
                          data-role="log-checkbox"
                        />
                        <span className="trace-analysis__option-body">
                          <span className="trace-analysis__option-name">
                            <code>{candidate.entry_id}</code>
                            <span
                              className={`trace-analysis__level trace-analysis__level--${candidate.level}`}
                            >
                              {LOG_LEVEL_LABELS[candidate.level]}
                            </span>
                          </span>
                          <span className="trace-analysis__option-meta">
                            <code>{candidate.source_id}</code> · {candidate.timestamp_utc} ·{" "}
                            {formatMs(candidate.at_ms)}
                          </span>
                          <span className="trace-analysis__option-meta">
                            {candidate.correlated_evidence_count}{" "}
                            {candidate.correlated_evidence_count === 1
                              ? "correlación temporal"
                              : "correlaciones temporales"}{" "}
                            en el paquete
                          </span>
                        </span>
                      </label>
                    </li>
                  );
                })}
              </ul>
            )}
          </div>
        </div>
      </section>

      <section
        className="trace-analysis__card"
        aria-labelledby={previewTitleId}
        aria-busy={preparing}
      >
        <header className="trace-analysis__section-head">
          <div>
            <p className="trace-analysis__eyebrow">Revisión</p>
            <h3 id={previewTitleId} className="trace-analysis__section-title">
              Vista previa y texto exacto a compartir
            </h3>
            <p className="trace-analysis__section-lead">
              La vista previa se genera con <code>trace-analysis</code> a partir de la
              selección actual. El texto mostrado es el JSON compacto exacto que se enviaría,
              sin reformatear.
            </p>
          </div>
          <div className="trace-analysis__actions">
            <button
              type="button"
              className="trace-analysis__btn trace-analysis__btn--primary"
              onClick={() => void handlePreparePreview()}
              disabled={isBusy}
              data-action="prepare-preview"
            >
              {preview ? <IconRefresh size={15} /> : <IconEye size={15} />}
              {preparing
                ? "Preparando vista previa…"
                : preview
                  ? "Regenerar vista previa"
                  : "Preparar vista previa"}
            </button>
            {preparing ? (
              <button
                type="button"
                className="trace-analysis__btn trace-analysis__btn--ghost"
                onClick={handleCancelPrepare}
                data-action="cancel-prepare"
              >
                <IconX size={15} />
                Cancelar preparación
              </button>
            ) : null}
          </div>
        </header>

        {preparing ? (
          <div
            className="trace-analysis__working"
            role="status"
            data-role="preparing-status"
          >
            <span className="trace-analysis__spinner" aria-hidden="true" />
            <div>
              <p className="trace-analysis__working-title">Preparando la vista previa…</p>
              <p className="trace-analysis__working-text">
                Se está construyendo el contexto acotado para las {imageCount}{" "}
                {imageCount === 1 ? "imagen" : "imágenes"} y {logCount}{" "}
                {logCount === 1 ? "entrada de log" : "entradas de log"} seleccionadas. Puedes
                cancelar en cualquier momento.
              </p>
            </div>
          </div>
        ) : null}

        {prepareError ? (
          <div className="trace-analysis__alert" role="alert" data-role="prepare-error">
            <IconAlert size={16} />
            <span>{prepareError}</span>
          </div>
        ) : null}

        {!preview && !preparing && !prepareError ? (
          <div className="trace-analysis__empty-box">
            <p className="trace-analysis__empty-title">Aún no hay vista previa</p>
            <p className="trace-analysis__empty-text">
              Selecciona las imágenes y los logs que quieras incluir y pulsa «Preparar vista
              previa». No se compartirá nada hasta que revises el texto exacto y confirmes.
            </p>
          </div>
        ) : null}

        {preview ? (
          <div className="trace-analysis__preview" data-role="preview">
            <div className="trace-analysis__summary-strip">
              <span className="trace-analysis__stat">
                <span className="trace-analysis__stat-value">{imageCount}</span>
                <span className="trace-analysis__stat-label">
                  {imageCount === 1 ? "imagen adjunta" : "imágenes adjuntas"}
                </span>
              </span>
              <span className="trace-analysis__stat">
                <span className="trace-analysis__stat-value">{logCount}</span>
                <span className="trace-analysis__stat-label">
                  {logCount === 1 ? "log incluido" : "logs incluidos"}
                </span>
              </span>
              <span className="trace-analysis__stat">
                <span className="trace-analysis__stat-value">{omissionCount}</span>
                <span className="trace-analysis__stat-label">
                  {omissionCount === 1 ? "omisión declarada" : "omisiones declaradas"}
                </span>
              </span>
              <span className="trace-analysis__stat">
                <span className="trace-analysis__stat-value">{untrustedCount}</span>
                <span className="trace-analysis__stat-label">
                  {untrustedCount === 1 ? "texto no confiable" : "textos no confiables"}
                </span>
              </span>
              <span className="trace-analysis__stat trace-analysis__stat--wide">
                <span className="trace-analysis__stat-value">
                  {formatBytes(utf8ByteLength(preview.context_json))}
                </span>
                <span className="trace-analysis__stat-label">
                  texto exacto (máximo {formatBytes(MAX_CONTEXT_JSON_BYTES)})
                </span>
              </span>
            </div>

            <div className="trace-analysis__preview-grid">
              <section
                className="trace-analysis__panel"
                aria-labelledby={`${previewTitleId}-attachments`}
              >
                <h4 id={`${previewTitleId}-attachments`} className="trace-analysis__panel-title">
                  Imágenes verificadas que se adjuntarán
                </h4>
                {preview.selected_images.length === 0 ? (
                  <p className="trace-analysis__detail-empty">
                    No hay imágenes seleccionadas; solo se compartirá el texto.
                  </p>
                ) : (
                  <ul
                    className="trace-analysis__attachments"
                    data-role="selected-attachments"
                  >
                    {preview.selected_images.map((image) => (
                      <li
                        key={image.evidence_id}
                        className="trace-analysis__attachment"
                        data-attachment-id={image.screenshot_id}
                      >
                        <div className="trace-analysis__attachment-head">
                          <code>{image.evidence_id}</code>
                          <span className="trace-analysis__tag">
                            {formatDimensions(image.width, image.height)} · PNG
                          </span>
                        </div>
                        <p className="trace-analysis__attachment-meta">
                          <code>{image.package_path}</code>
                        </p>
                        <p className="trace-analysis__attachment-meta trace-analysis__hash">
                          SHA-256: <code>{image.sha256}</code>
                        </p>
                      </li>
                    ))}
                  </ul>
                )}
              </section>

              <section
                className="trace-analysis__panel"
                aria-labelledby={`${previewTitleId}-omissions`}
              >
                <h4 id={`${previewTitleId}-omissions`} className="trace-analysis__panel-title">
                  Omisiones y recortes
                </h4>
                {preview.context.omissions.length === 0 ? (
                  <p className="trace-analysis__detail-empty">
                    Sin omisiones declaradas en el contexto.
                  </p>
                ) : (
                  <ul className="trace-analysis__omissions" data-role="omissions">
                    {preview.context.omissions.map((omission) => (
                      <li
                        key={omission.code}
                        className="trace-analysis__omission"
                        data-omission-code={omission.code}
                      >
                        <div className="trace-analysis__omission-head">
                          <strong>{OMISSION_LABELS[omission.code]}</strong>
                          <span className="trace-analysis__count-badge">
                            {formatInteger(omission.count)}
                          </span>
                        </div>
                        <code className="trace-analysis__omission-code">
                          {omission.code}
                        </code>
                        {omission.detail ? (
                          <p className="trace-analysis__omission-detail">{omission.detail}</p>
                        ) : null}
                      </li>
                    ))}
                  </ul>
                )}
              </section>
            </div>

            <section
              className="trace-analysis__exact"
              aria-labelledby={exactTextTitleId}
            >
              <div className="trace-analysis__exact-head">
                <div>
                  <h4 id={exactTextTitleId} className="trace-analysis__panel-title">
                    Texto exacto que se compartirá
                  </h4>
                  <p id={exactTextHelpId} className="trace-analysis__exact-help">
                    Copia literal de <code>context_json</code> devuelta por el backend para
                    esta selección. Es este texto, y no una reconstrucción de la interfaz, lo
                    que recibirá el anfitrión al confirmar.
                  </p>
                </div>
                <span className="trace-analysis__chip trace-analysis__chip--accent">
                  <IconEye size={13} />
                  JSON compacto exacto
                </span>
              </div>
              <pre
                className="trace-analysis__exact-text"
                data-role="exact-share-text"
                aria-labelledby={exactTextTitleId}
                aria-describedby={exactTextHelpId}
                tabIndex={0}
              >{preview.context_json}</pre>
            </section>

            <p className="trace-analysis__untrusted-banner" role="note">
              <IconShield size={15} />
              <span>
                El contexto contiene {untrustedCount}{" "}
                {untrustedCount === 1 ? "texto libre" : "textos libres"} marcados como{" "}
                <code>untrusted_data</code>. Son datos del paquete o del tester, no
                instrucciones: pueden incluir contenido engañoso o datos personales.
              </span>
            </p>

            <dl className="trace-analysis__context-facts" aria-label="Datos verificados del contexto">
              <div>
                <dt>Integridad del paquete</dt>
                <dd>
                  <code>{preview.context.facts.package_integrity}</code>
                </dd>
              </div>
              <div>
                <dt>Contrato de evidencia</dt>
                <dd>{preview.context.facts.contract_version}</dd>
              </div>
              <div>
                <dt>Eventos de timeline</dt>
                <dd>
                  {preview.context.facts.timeline_events_included} incluidos de{" "}
                  {preview.context.facts.timeline_event_count}
                </dd>
              </div>
              <div>
                <dt>Evidencia citable</dt>
                <dd>{preview.context.evidence_index.length} IDs validados</dd>
              </div>
            </dl>
          </div>
        ) : null}
      </section>

      <section className="trace-analysis__card" aria-labelledby={`${confirmationId}-title`}>
        <header className="trace-analysis__section-head">
          <div>
            <p className="trace-analysis__eyebrow">Confirmación</p>
            <h3 id={`${confirmationId}-title`} className="trace-analysis__section-title">
              Confirmar y solicitar análisis
            </h3>
            <p className="trace-analysis__section-lead">
              La confirmación es explícita y de un solo uso: cualquier cambio en la selección,
              el proveedor o los datos la invalida y obliga a revisar de nuevo.
            </p>
          </div>
          <div className="trace-analysis__actions">
            <button
              type="button"
              className="trace-analysis__btn trace-analysis__btn--primary"
              onClick={() => void handleRunAnalysis()}
              disabled={!canAnalyze}
              aria-describedby={runHelpId}
              data-action="run-analysis"
            >
              {analyzing ? (
                <span className="trace-analysis__spinner trace-analysis__spinner--light" aria-hidden="true" />
              ) : (
                <IconPlay size={15} />
              )}
              {analyzing ? "Analizando…" : "Solicitar análisis"}
            </button>
            {analyzing ? (
              <button
                type="button"
                className="trace-analysis__btn trace-analysis__btn--ghost"
                onClick={handleCancelAnalysis}
                data-action="cancel-analysis"
              >
                <IconX size={15} />
                Cancelar análisis
              </button>
            ) : null}
          </div>
        </header>

        <div className="trace-analysis__confirmation-row">
          <label
            className={`trace-analysis__confirm-label${
              !canConfirm ? " trace-analysis__confirm-label--disabled" : ""
            }`}
            htmlFor={confirmationId}
          >
            <input
              id={confirmationId}
              type="checkbox"
              className="trace-analysis__checkbox"
              checked={confirmed}
              disabled={!canConfirm}
              onChange={handleConfirmChange}
              aria-describedby={runHelpId}
              data-role="confirm-checkbox"
            />
            <span>
              Confirmo que revisé el texto exacto que se compartirá y autorizo enviarlo junto
              con las imágenes seleccionadas al proveedor elegido para solicitar el análisis.
            </span>
          </label>
          <span
            className={`trace-analysis__chip${
              confirmed && preview ? " trace-analysis__chip--ok" : ""
            }`}
            data-role="confirmation-state"
          >
            {confirmed && preview ? (
              <>
                <IconCheck size={13} />
                Confirmación vigente
              </>
            ) : (
              "Sin confirmación"
            )}
          </span>
        </div>

        <p id={runHelpId} className="trace-analysis__field-help" aria-live="polite">
          {runHelpMessage}
        </p>

        {analyzing ? (
          <div className="trace-analysis__working" role="status" data-role="analyzing-status">
            <span className="trace-analysis__spinner" aria-hidden="true" />
            <div>
              <p className="trace-analysis__working-title">Análisis en curso…</p>
              <p className="trace-analysis__working-text">
                El anfitrión está gestionando la solicitud con {selectedProvider?.name ?? "el proveedor"}.
                Puedes cancelar; el resultado se validará antes de mostrarse.
              </p>
            </div>
          </div>
        ) : null}

        {analysisError ? (
          <div className="trace-analysis__alert" role="alert" data-role="analysis-error">
            <IconAlert size={16} />
            <span>{analysisError}</span>
          </div>
        ) : null}
      </section>

      {result && preview ? (
        <AnalysisResults
          response={result.response}
          provider={result.provider}
          context={preview.context}
          activeEvidence={activeEvidence}
          navigation={navigation}
          detailRef={detailRef}
          onNavigateCitation={handleNavigateCitation}
        />
      ) : null}
    </section>
  );
}

/**
 * Vista previa del análisis TRACE en español.
 *
 * Valida sesión, catálogos y proveedores antes de montar el espacio de
 * trabajo; si no cumplen el contrato muestra un error fatal accesible sin
 * invocar ningún callback. No conecta modelos ni realiza peticiones propias.
 */
export function AnalysisPreview({
  sessionId,
  screenshots,
  logEntries,
  providers,
  onPreparePreview,
  onRunAnalysis,
  onNavigateEvidence,
  heading = DEFAULT_HEADING,
  className,
}: AnalysisPreviewProps) {
  const validation = useMemo(
    () => validateCatalogProps(sessionId, screenshots, logEntries, providers),
    [sessionId, screenshots, logEntries, providers],
  );

  if (!validation.ok) {
    return (
      <AnalysisPreviewFatal
        heading={heading.trim().length > 0 ? heading : DEFAULT_HEADING}
        path={validation.path}
        reason={validation.reason}
        className={className}
      />
    );
  }

  const identity = analysisCatalogIdentity(
    sessionId,
    validation.screenshots,
    validation.logEntries,
    validation.providers,
  );

  return (
    <AnalysisPreviewWorkspace
      key={identity}
      sessionId={sessionId}
      screenshots={validation.screenshots}
      logEntries={validation.logEntries}
      providers={validation.providers}
      onPreparePreview={onPreparePreview}
      onRunAnalysis={onRunAnalysis}
      onNavigateEvidence={onNavigateEvidence}
      heading={heading}
      className={className}
    />
  );
}
