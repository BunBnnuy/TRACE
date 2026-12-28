import { useEffect, useId, useMemo, useRef, useState } from "react";
import "./incidentExport.css";
import {
  ReviewContractError,
  validateInteractionSession,
  type ReviewableSession,
} from "../review/contract";
import {
  copyReviewDraft,
  reviewDraftSignature,
} from "../review/reviewDraft";
import {
  FILTERED_LOGS_FILE,
  INCIDENT_PACKAGE_PREFIX,
  LOG_REFERENCES_FILE,
  MAX_SELECTED_LOG_ENTRIES,
  MAX_SELECTED_SCREENSHOTS,
  INCIDENT_ZIP_SUFFIX,
  describeIncidentExportError,
  extractIncidentErrorCode,
  validateIncidentDestination,
  validateIncidentExportResult,
  type IncidentDestinationSelection,
  type IncidentExportRequest,
  type IncidentExportResult,
  type IncidentScreenshotPrivacyRegions,
} from "./contract";
import {
  MAX_REGIONS,
  PrivacyRegionsEditor,
  isPixelRegionInsideImage,
  validatePrivacyScreenshot,
  type PixelRegion,
  type PrivacyRegionConfirmation,
} from "../privacy";
import { IconAlert, IconCheck, IconFolder, IconPackage, IconShield } from "./icons";
import { IncidentThumbnail } from "./IncidentThumbnail";
import {
  copyIncidentExportSelection,
  type IncidentExportProps,
  type IncidentExportSelection,
  type IncidentExportSubmission,
} from "./integration";
import { LOG_LEVEL_LABELS, formatUtcOffset } from "../logs/format";
import {
  INCIDENT_FIXED_DOCUMENTS,
  incidentSessionIdentity,
  normalizeIncidentReview,
  normalizeIncidentSavedLogs,
  orderedSelectedLogEntries,
  orderedSelectedScreenshotIds,
  summarizeIncidentReview,
} from "./model";

const DEFAULT_HEADING = "Exportar incidente";

type ExportOutcome =
  | { kind: "success"; result: IncidentExportResult }
  | { kind: "error"; message: string; code: string | null };

interface PrivacyScreenshotState {
  regions: PixelRegion[];
  confirmed: boolean;
  resourceKey: string;
}

type PrivacyResourceState =
  | { kind: "idle" }
  | { kind: "loading"; screenshotId: string }
  | {
      kind: "ready";
      screenshotId: string;
      url: string;
      width: number;
      height: number;
      resourceKey: string;
    }
  | { kind: "error"; screenshotId: string; message: string };

function copyPixelRegion(region: PixelRegion): PixelRegion {
  return {
    x: region.x,
    y: region.y,
    width: region.width,
    height: region.height,
  };
}

function samePrivacySnapshot(
  left: PrivacyScreenshotState | undefined,
  right: { regions: PixelRegion[]; confirmed: boolean; resourceKey: string },
): boolean {
  if (!left) return false;
  if (left.confirmed !== right.confirmed || left.resourceKey !== right.resourceKey) {
    return false;
  }
  if (left.regions.length !== right.regions.length) return false;
  return left.regions.every((region, index) => {
    const other = right.regions[index];
    return (
      other !== undefined &&
      region.x === other.x &&
      region.y === other.y &&
      region.width === other.width &&
      region.height === other.height
    );
  });
}

function mergeClassNames(base: string, extra: string | undefined): string {
  return extra && extra.trim().length > 0 ? `${base} ${extra}` : base;
}

function IncidentExportFatal({
  heading,
  error,
  className,
}: {
  heading: string;
  error: unknown;
  className?: string;
}) {
  const headingId = useId();
  const field = error instanceof ReviewContractError ? error.path : "";
  const reason =
    error instanceof ReviewContractError
      ? error.reason
      : "La sesión no cumple el contrato local v0.2/v0.3.";

  return (
    <section
      className={mergeClassNames("trace-incident-export", className)}
      aria-labelledby={headingId}
    >
      <div className="trace-incident-export__fatal" role="alert">
        <span className="trace-incident-export__fatal-icon" aria-hidden="true">
          <IconAlert size={20} />
        </span>
        <div className="trace-incident-export__fatal-body">
          <p className="trace-incident-export__eyebrow trace-incident-export__eyebrow--small">
            TRACE · Exportación de incidente
          </p>
          <h2 id={headingId} className="trace-incident-export__heading">
            {heading}
          </h2>
          <p className="trace-incident-export__fatal-title">
            No se puede preparar la exportación
          </p>
          <p className="trace-incident-export__fatal-text">
            La sesión no cumple el contrato local v0.2/v0.3 y no se solicitan capturas ni
            destino al anfitrión.
          </p>
          <p className="trace-incident-export__fatal-detail">
            {field ? <code>{field}</code> : null}
            {field ? " · " : null}
            {reason}
          </p>
        </div>
      </div>
    </section>
  );
}

function IncidentExportWorkspace({
  session,
  review = null,
  hasPendingReviewChanges = false,
  savedLogs = null,
  loadScreenshotThumbnail,
  loadPrivacyScreenshot,
  onChooseDestination,
  onExportIncident,
  onSelectionChange,
  onExported,
  heading = DEFAULT_HEADING,
  className,
}: IncidentExportProps & { session: ReviewableSession }) {
  const headingId = useId();
  const shotsTitleId = useId();
  const logsTitleId = useId();
  const summaryTitleId = useId();
  const warningTitleId = useId();
  const exportTitleId = useId();
  const destinationHelpId = useId();
  const exportHelpId = useId();
  const pendingReviewId = useId();
  const reviewErrorId = useId();
  const savedLogsErrorId = useId();
  const staleLogSelectionId = useId();
  const privacyPendingId = useId();
  const baseId = useId();

  const [selectedIds, setSelectedIds] = useState<string[]>([]);
  const [selectedLogState, setSelectedLogState] = useState<{
    contextKey: string;
    ids: string[];
  }>({ contextKey: "", ids: [] });
  const [destination, setDestination] = useState<IncidentDestinationSelection | null>(null);
  const [destinationError, setDestinationError] = useState<string | null>(null);
  const [choosingDestination, setChoosingDestination] = useState(false);
  const [exporting, setExporting] = useState(false);
  const [outcome, setOutcome] = useState<ExportOutcome | null>(null);

  const [privacyById, setPrivacyById] = useState<Record<string, PrivacyScreenshotState>>({});
  const [privacyErrors, setPrivacyErrors] = useState<Record<string, string>>({});
  const [activePrivacyId, setActivePrivacyId] = useState<string | null>(null);
  const [privacyResource, setPrivacyResource] = useState<PrivacyResourceState>({ kind: "idle" });
  const [privacyAttempt, setPrivacyAttempt] = useState(0);
  const [privacyNotice, setPrivacyNotice] = useState<string | null>(null);

  const mountedRef = useRef(true);
  const destinationTokenRef = useRef(0);
  const exportTokenRef = useRef(0);
  const privacyRequestRef = useRef(0);
  const activePrivacyRef = useRef<string | null>(null);
  const privacyByIdRef = useRef(privacyById);
  privacyByIdRef.current = privacyById;
  activePrivacyRef.current = activePrivacyId;
  const privacyLoaderRef = useRef(loadPrivacyScreenshot);
  privacyLoaderRef.current = loadPrivacyScreenshot;
  const thumbnailLoaderRef = useRef(loadScreenshotThumbnail);
  thumbnailLoaderRef.current = loadScreenshotThumbnail;
  const certifiedResourceRef = useRef(new Map<string, { key: string; url: string }>());

  const sessionKey = useMemo(() => incidentSessionIdentity(session), [session]);
  const reviewState = useMemo(
    () => normalizeIncidentReview(review, session),
    [review, session],
  );
  const reviewSummary = useMemo(
    () => summarizeIncidentReview(reviewState.review),
    [reviewState.review],
  );
  const reviewSignature = useMemo(
    () => (reviewState.review ? reviewDraftSignature(reviewState.review) : ""),
    [reviewState.review],
  );

  const savedLogsState = useMemo(
    () => normalizeIncidentSavedLogs(savedLogs, session),
    [savedLogs, session],
  );
  const savedLogEntries = savedLogsState.entries;
  const savedLogsError = savedLogsState.error;
  const logContextKey = `${sessionKey}\u0000${savedLogsState.signature}`;
  const sameLogContext = selectedLogState.contextKey === logContextKey;
  const rawSelectedLogIds = selectedLogState.ids;
  const selectedLogEntriesOrdered = useMemo(
    () =>
      sameLogContext
        ? orderedSelectedLogEntries(savedLogEntries, rawSelectedLogIds)
        : [],
    [sameLogContext, savedLogEntries, rawSelectedLogIds],
  );
  const selectedLogIdsOrdered = useMemo(
    () => selectedLogEntriesOrdered.map((entry) => entry.entry_id),
    [selectedLogEntriesOrdered],
  );
  const selectedLogSet = useMemo(
    () => new Set(selectedLogIdsOrdered),
    [selectedLogIdsOrdered],
  );
  const staleLogSelection =
    rawSelectedLogIds.length > 0 &&
    (!sameLogContext || selectedLogEntriesOrdered.length !== rawSelectedLogIds.length);

  const selectedOrdered = useMemo(
    () => orderedSelectedScreenshotIds(session.screenshots, selectedIds),
    [session.screenshots, selectedIds],
  );
  const selectedSet = useMemo(() => new Set(selectedOrdered), [selectedOrdered]);
  const activePrivacyScreenshot = useMemo(
    () =>
      activePrivacyId === null
        ? null
        : (session.screenshots.find((screenshot) => screenshot.id === activePrivacyId) ??
          null),
    [activePrivacyId, session.screenshots],
  );
  const activePrivacySelected =
    activePrivacyScreenshot !== null && selectedSet.has(activePrivacyScreenshot.id);

  const privacyPayload = useMemo<IncidentScreenshotPrivacyRegions[]>(() => {
    const entries: IncidentScreenshotPrivacyRegions[] = [];
    for (const screenshotId of selectedOrdered) {
      const entry = privacyById[screenshotId];
      if (!entry || entry.regions.length === 0 || !entry.confirmed) continue;
      entries.push({
        screenshot_id: screenshotId,
        regions: entry.regions.map(copyPixelRegion),
      });
    }
    return entries;
  }, [privacyById, selectedOrdered]);
  const privacyPendingIds = selectedOrdered.filter((screenshotId) => {
    const entry = privacyById[screenshotId];
    return Boolean(entry && entry.regions.length > 0 && !entry.confirmed);
  });
  const privacyErrorIds = Object.keys(privacyErrors)
    .filter((screenshotId) => selectedSet.has(screenshotId))
    .sort();
  const stalePrivacyIds = Object.keys(privacyById).filter(
    (screenshotId) => !selectedSet.has(screenshotId),
  );
  const privacySignature = useMemo(
    () =>
      JSON.stringify({
        active: activePrivacyId,
        resource:
          privacyResource.kind === "ready"
            ? privacyResource.resourceKey
            : privacyResource.kind === "error"
              ? `error:${privacyResource.message}`
              : privacyResource.kind,
        entries: privacyPayload,
        pending: privacyPendingIds,
        errors: privacyErrorIds.map((id) => [id, privacyErrors[id]]),
        stale: stalePrivacyIds,
      }),
    [
      activePrivacyId,
      privacyErrorIds,
      privacyErrors,
      privacyPayload,
      privacyPendingIds,
      privacyResource,
      stalePrivacyIds,
    ],
  );

  const privacyStateKey = useMemo(() => {
    const state = selectedOrdered.flatMap((screenshotId) => {
      const entry = privacyById[screenshotId];
      if (!entry) return [];
      return [
        [
          screenshotId,
          entry.confirmed,
          entry.resourceKey,
          entry.regions.map((region) => [
            region.x,
            region.y,
            region.width,
            region.height,
          ]),
        ],
      ];
    });
    return state.length === 0 ? "" : JSON.stringify(state);
  }, [privacyById, selectedOrdered]);
  const selectionSnapshot = useMemo<IncidentExportSelection>(
    () => ({
      selectedScreenshots: [...selectedOrdered],
      selectedLogEntries: [...selectedLogIdsOrdered],
      privacyRegions: privacyPayload.map((entry) => ({
        screenshot_id: entry.screenshot_id,
        regions: entry.regions.map(copyPixelRegion),
      })),
      privacyStateKey,
    }),
    [privacyPayload, privacyStateKey, selectedLogIdsOrdered, selectedOrdered],
  );

  const contextKey = [
    sessionKey,
    selectedOrdered.join("\u001f"),
    selectedLogIdsOrdered.join("\u001f"),
    savedLogsState.signature,
    staleLogSelection ? "stale-logs" : "logs-ok",
    savedLogsError ?? "",
    destination?.destinationId ?? "",
    reviewSignature,
    hasPendingReviewChanges ? "pending" : "saved",
    reviewState.error ?? "",
    privacySignature,
  ].join("\u0000");
  const contextKeyRef = useRef(contextKey);
  contextKeyRef.current = contextKey;
  const lastContextRef = useRef(contextKey);

  useEffect(() => {
    mountedRef.current = true;
    return () => {
      mountedRef.current = false;
      destinationTokenRef.current += 1;
      exportTokenRef.current += 1;
    };
  }, []);

  useEffect(() => {
    if (lastContextRef.current === contextKey) return;
    lastContextRef.current = contextKey;
    exportTokenRef.current += 1;
    setExporting(false);
    setOutcome(null);
  }, [contextKey]);

  useEffect(() => {
    const staleIds = Object.keys(privacyByIdRef.current).filter(
      (screenshotId) => !selectedSet.has(screenshotId),
    );
    if (staleIds.length === 0) return;
    setPrivacyById((current) => {
      const next = { ...current };
      for (const screenshotId of staleIds) delete next[screenshotId];
      return next;
    });
    setPrivacyErrors((current) => {
      const next = { ...current };
      for (const screenshotId of staleIds) delete next[screenshotId];
      return next;
    });
    setPrivacyNotice(
      "Se invalidaron las regiones sensibles de capturas que ya no están seleccionadas.",
    );
  }, [selectedSet]);

  useEffect(() => {
    if (activePrivacyId !== null && !selectedSet.has(activePrivacyId)) {
      setActivePrivacyId(null);
      setPrivacyResource({ kind: "idle" });
    }
  }, [activePrivacyId, selectedSet]);

  useEffect(() => {
    if (!activePrivacyScreenshot || !activePrivacySelected) {
      setPrivacyResource({ kind: "idle" });
      return;
    }
    const screenshot = activePrivacyScreenshot;
    const screenshotId = screenshot.id;
    const token = ++privacyRequestRef.current;
    let cancelled = false;
    setPrivacyResource({ kind: "loading", screenshotId });
    const fullLoader = privacyLoaderRef.current;
    const thumbnailLoader = thumbnailLoaderRef.current;
    const pending = fullLoader
      ? Promise.resolve().then(() => fullLoader(screenshotId))
      : thumbnailLoader
        ? Promise.resolve()
            .then(() => thumbnailLoader(screenshotId))
            .then((resource) =>
              resource
                ? {
                    url: resource.url,
                    width: screenshot.width ?? 0,
                    height: screenshot.height ?? 0,
                  }
                : null,
            )
        : Promise.resolve(null);
    pending
      .then((resource) => {
        if (cancelled || token !== privacyRequestRef.current) return;
        if (resource === null || resource === undefined) {
          setPrivacyResource({
            kind: "error",
            screenshotId,
            message:
              "La captura no está disponible para editar sus regiones sensibles. La exportación de esta captura queda bloqueada hasta reintentar o quitar la selección.",
          });
          setPrivacyErrors((current) => ({
            ...current,
            [screenshotId]:
              "No se pudo cargar la captura para editar sus regiones sensibles. La exportación queda bloqueada hasta reintentar o quitar la captura.",
          }));
          return;
        }
        try {
          const validated = validatePrivacyScreenshot({
            id: screenshotId,
            imageUrl: resource.url,
            width: resource.width,
            height: resource.height,
          });
          if (
            (screenshot.width !== undefined && validated.width !== screenshot.width) ||
            (screenshot.height !== undefined && validated.height !== screenshot.height)
          ) {
            throw new Error("dimensiones no coincidentes");
          }
          const resourceKey = `${validated.id}:${validated.width}x${validated.height}`;
          const previous = certifiedResourceRef.current.get(screenshotId);
          const existing = privacyByIdRef.current[screenshotId];
          const changed =
            (previous !== undefined &&
              (previous.key !== resourceKey || previous.url !== validated.imageUrl)) ||
            (existing !== undefined && existing.resourceKey !== resourceKey);
          if (changed) {
            setPrivacyById((current) => {
              if (!(screenshotId in current)) return current;
              const next = { ...current };
              delete next[screenshotId];
              return next;
            });
            setPrivacyNotice(
              `La captura ${screenshotId} cambió respecto a la selección anterior; las regiones confirmadas se invalidaron y debes volver a marcarlas y confirmarlas.`,
            );
          }
          certifiedResourceRef.current.set(screenshotId, {
            key: resourceKey,
            url: validated.imageUrl,
          });
          setPrivacyErrors((current) => {
            if (!(screenshotId in current)) return current;
            const next = { ...current };
            delete next[screenshotId];
            return next;
          });
          setPrivacyResource({
            kind: "ready",
            screenshotId,
            url: validated.imageUrl,
            width: validated.width,
            height: validated.height,
            resourceKey,
          });
        } catch {
          setPrivacyResource({
            kind: "error",
            screenshotId,
            message:
              "La captura recibida no cumple el contrato local de trace-privacy. La exportación de esta captura queda bloqueada.",
          });
          setPrivacyErrors((current) => ({
            ...current,
            [screenshotId]:
              "La captura no cumple el contrato local de trace-privacy; no se pueden confirmar regiones y la exportación queda bloqueada.",
          }));
        }
      })
      .catch(() => {
        if (cancelled || token !== privacyRequestRef.current) return;
        setPrivacyResource({
          kind: "error",
          screenshotId,
          message:
            "No se pudo cargar la captura para editar sus regiones sensibles. La exportación de esta captura queda bloqueada hasta reintentar o quitar la selección.",
        });
        setPrivacyErrors((current) => ({
          ...current,
          [screenshotId]:
            "No se pudo cargar la captura para editar sus regiones sensibles. La exportación queda bloqueada hasta reintentar o quitar la captura.",
        }));
      });
    return () => {
      cancelled = true;
    };
  }, [activePrivacyScreenshot, activePrivacySelected, privacyAttempt]);

  useEffect(() => {
    if (!onSelectionChange) return;
    onSelectionChange(copyIncidentExportSelection(selectionSnapshot));
  }, [onSelectionChange, selectionSnapshot]);

  const isPending = hasPendingReviewChanges === true;
  const reviewError = reviewState.error;
  const hasPrivacyBlock =
    privacyErrorIds.length > 0 ||
    privacyPendingIds.length > 0 ||
    stalePrivacyIds.length > 0;
  const canExport =
    !exporting &&
    !choosingDestination &&
    destination !== null &&
    !isPending &&
    reviewError === null &&
    savedLogsError === null &&
    !staleLogSelection &&
    !hasPrivacyBlock;

  let exportHelpMessage: string;
  if (isPending) {
    exportHelpMessage =
      "Exportación bloqueada: guarda primero la revisión para no exportar notas o selecciones pendientes.";
  } else if (reviewError) {
    exportHelpMessage =
      "Exportación bloqueada: la revisión no corresponde a la sesión actual.";
  } else if (savedLogsError) {
    exportHelpMessage = `Exportación bloqueada: ${savedLogsError}`;
  } else if (staleLogSelection) {
    exportHelpMessage =
      "Exportación bloqueada: la selección de logs está obsoleta porque cambiaron la sesión o logs.json. Vuelve a seleccionar entradas o quita la selección.";
  } else if (privacyErrorIds.length > 0) {
    exportHelpMessage = `Exportación bloqueada: hay un error de privacidad en ${privacyErrorIds.join(", ")}. Corrige o quita la captura; nunca se sustituye por el PNG original.`;
  } else if (privacyPendingIds.length > 0) {
    exportHelpMessage = `Exportación bloqueada: hay regiones sensibles marcadas sin confirmar en ${privacyPendingIds.join(", ")}. Confírmalas o elimínalas antes de exportar para no incluir el original.`;
  } else if (stalePrivacyIds.length > 0) {
    exportHelpMessage =
      "Exportación bloqueada: hay regiones sensibles asociadas a capturas que ya no están seleccionadas. Quita la selección obsoleta antes de exportar.";
  } else if (choosingDestination) {
    exportHelpMessage = "Esperando a que el anfitrión devuelva el destino elegido…";
  } else if (!destination) {
    exportHelpMessage = "Elige un destino con el selector nativo para poder exportar.";
  } else if (exporting) {
    exportHelpMessage = "Creando el paquete portable y su ZIP en el destino elegido…";
  } else if (selectedOrdered.length === 0 && selectedLogIdsOrdered.length === 0) {
    exportHelpMessage = "Se exportará el paquete sin PNG ni logs (selección vacía).";
  } else if (selectedOrdered.length === 0) {
    exportHelpMessage = `Se exportarán ${selectedLogIdsOrdered.length} ${
      selectedLogIdsOrdered.length === 1
        ? "entrada de log seleccionada"
        : "entradas de log seleccionadas"
    } sin PNG.`;
  } else if (selectedLogIdsOrdered.length === 0) {
    exportHelpMessage = `Se incluirán ${selectedOrdered.length} ${
      selectedOrdered.length === 1 ? "captura seleccionada" : "capturas seleccionadas"
    } en el paquete, sin logs.`;
  } else {
    exportHelpMessage = `Se incluirán ${selectedOrdered.length} ${
      selectedOrdered.length === 1 ? "captura seleccionada" : "capturas seleccionadas"
    } y ${selectedLogIdsOrdered.length} ${
      selectedLogIdsOrdered.length === 1
        ? "entrada de log seleccionada"
        : "entradas de log seleccionadas"
    } en el paquete.`;
  }
  const exportDescribedBy = [
    exportHelpId,
    isPending ? pendingReviewId : null,
    reviewError ? reviewErrorId : null,
    savedLogsError ? savedLogsErrorId : null,
    staleLogSelection ? staleLogSelectionId : null,
    privacyErrorIds.length > 0 || privacyPendingIds.length > 0 ? privacyPendingId : null,
  ]
    .filter((value): value is string => value !== null)
    .join(" ");

  let reviewChipLabel: string;
  let reviewChipTone: "ok" | "warning" | "danger" | "neutral";
  if (isPending) {
    reviewChipLabel = "Notas pendientes";
    reviewChipTone = "warning";
  } else if (reviewError) {
    reviewChipLabel = "Revisión no válida";
    reviewChipTone = "danger";
  } else if (reviewState.review) {
    reviewChipLabel = "Revisión guardada";
    reviewChipTone = "ok";
  } else {
    reviewChipLabel = "Sin revisión guardada";
    reviewChipTone = "neutral";
  }

  function clearPrivacyForScreenshot(screenshotId: string, message?: string): void {
    const hadState =
      screenshotId in privacyByIdRef.current ||
      screenshotId in privacyErrors ||
      activePrivacyRef.current === screenshotId;
    certifiedResourceRef.current.delete(screenshotId);
    setPrivacyById((current) => {
      if (!(screenshotId in current)) return current;
      const next = { ...current };
      delete next[screenshotId];
      return next;
    });
    setPrivacyErrors((current) => {
      if (!(screenshotId in current)) return current;
      const next = { ...current };
      delete next[screenshotId];
      return next;
    });
    if (activePrivacyRef.current === screenshotId) {
      privacyRequestRef.current += 1;
      setActivePrivacyId(null);
      setPrivacyResource({ kind: "idle" });
    }
    if (message && hadState) setPrivacyNotice(message);
  }

  function clearAllPrivacySelection(message?: string): void {
    const hadState =
      Object.keys(privacyByIdRef.current).length > 0 ||
      Object.keys(privacyErrors).length > 0 ||
      activePrivacyRef.current !== null;
    certifiedResourceRef.current.clear();
    privacyRequestRef.current += 1;
    setPrivacyById({});
    setPrivacyErrors({});
    setActivePrivacyId(null);
    setPrivacyResource({ kind: "idle" });
    if (message && hadState) setPrivacyNotice(message);
  }

  function handleOpenPrivacyEditor(screenshotId: string): void {
    if (exporting || !selectedSet.has(screenshotId)) return;
    if (activePrivacyId === screenshotId) return;
    setPrivacyNotice(null);
    privacyRequestRef.current += 1;
    setActivePrivacyId(screenshotId);
    setPrivacyResource({ kind: "idle" });
  }

  function handleClosePrivacyEditor(): void {
    privacyRequestRef.current += 1;
    setActivePrivacyId(null);
    setPrivacyResource({ kind: "idle" });
  }

  function handleRetryPrivacy(): void {
    if (activePrivacyId === null) return;
    setPrivacyAttempt((value) => value + 1);
  }

  function handleEditorStateChange(
    screenshotId: string,
    snapshot: { screenshotId: string; regions: PixelRegion[]; confirmed: boolean },
  ): void {
    if (activePrivacyRef.current !== screenshotId) return;
    if (snapshot.screenshotId !== screenshotId) return;
    if (
      privacyResource.kind !== "ready" ||
      privacyResource.screenshotId !== screenshotId ||
      privacyResource.resourceKey.length === 0
    ) {
      return;
    }
    const entries = snapshot.regions.map(copyPixelRegion);
    if (entries.length === 0 && !snapshot.confirmed) {
      const previous = privacyByIdRef.current[screenshotId];
      if (previous) {
        setPrivacyById((current) => {
          if (!(screenshotId in current)) return current;
          const next = { ...current };
          delete next[screenshotId];
          return next;
        });
        if (previous.confirmed) {
          setPrivacyNotice(
            `La confirmación de regiones sensibles de ${screenshotId} quedó invalidada; vuelve a confirmarla antes de exportar.`,
          );
        }
      }
      return;
    }
    const nextEntry: PrivacyScreenshotState = {
      regions: entries,
      confirmed: snapshot.confirmed,
      resourceKey: privacyResource.resourceKey,
    };
    const previous = privacyByIdRef.current[screenshotId];
    if (samePrivacySnapshot(previous, nextEntry)) return;
    setPrivacyById((current) => ({ ...current, [screenshotId]: nextEntry }));
    if (previous?.confirmed && !nextEntry.confirmed) {
      setPrivacyNotice(
        `La confirmación de regiones sensibles de ${screenshotId} quedó invalidada; vuelve a confirmarla antes de exportar.`,
      );
    }
  }

  function handleConfirmPrivacyRegions(
    screenshotId: string,
    confirmation: PrivacyRegionConfirmation,
  ): void {
    try {
      if (
        activePrivacyRef.current !== screenshotId ||
        privacyResource.kind !== "ready" ||
        privacyResource.screenshotId !== screenshotId
      ) {
        throw new Error("captura activa no disponible");
      }
      if (!selectedSet.has(screenshotId)) {
        throw new Error("captura no seleccionada");
      }
      if (confirmation.screenshotId !== screenshotId) {
        throw new Error("identificador de captura no coincidente");
      }
      if (
        confirmation.imageWidth !== privacyResource.width ||
        confirmation.imageHeight !== privacyResource.height
      ) {
        throw new Error("dimensiones no coincidentes");
      }
      const catalogShot = session.screenshots.find(
        (screenshot) => screenshot.id === screenshotId,
      );
      if (!catalogShot) {
        throw new Error("captura fuera del catálogo");
      }
      if (
        (catalogShot.width !== undefined &&
          catalogShot.width !== confirmation.imageWidth) ||
        (catalogShot.height !== undefined &&
          catalogShot.height !== confirmation.imageHeight)
      ) {
        throw new Error("dimensiones distintas al catálogo");
      }
      if (
        !Array.isArray(confirmation.regions) ||
        confirmation.regions.length > MAX_REGIONS
      ) {
        throw new Error("número de regiones fuera de límite");
      }
      const regions = confirmation.regions.map((region) => {
        if (
          !region ||
          typeof region !== "object" ||
          !isPixelRegionInsideImage(
            region,
            privacyResource.width,
            privacyResource.height,
          )
        ) {
          throw new Error("región fuera de la imagen");
        }
        return copyPixelRegion(region);
      });
      setPrivacyById((current) => ({
        ...current,
        [screenshotId]: {
          regions,
          confirmed: true,
          resourceKey: privacyResource.resourceKey,
        },
      }));
      setPrivacyErrors((current) => {
        if (!(screenshotId in current)) return current;
        const next = { ...current };
        delete next[screenshotId];
        return next;
      });
      setPrivacyNotice(null);
    } catch {
      setPrivacyById((current) => {
        const entry = current[screenshotId];
        if (!entry) return current;
        return {
          ...current,
          [screenshotId]: { ...entry, confirmed: false },
        };
      });
      setPrivacyErrors((current) => ({
        ...current,
        [screenshotId]:
          "No se pudieron confirmar las regiones sensibles de esta captura. La exportación queda bloqueada hasta corregir el error o quitar la captura.",
      }));
      throw new Error("No se pudieron confirmar las regiones sensibles.");
    }
  }

  const handleToggleScreenshot = (id: string, checked: boolean) => {
    if (exporting) return;
    if (!session.screenshots.some((screenshot) => screenshot.id === id)) return;
    if (!checked) {
      clearPrivacyForScreenshot(
        id,
        "Se invalidaron las regiones sensibles de la captura deseleccionada.",
      );
    }
    setSelectedIds((previous) => {
      const current = orderedSelectedScreenshotIds(session.screenshots, previous);
      if (checked) {
        if (current.includes(id) || current.length >= MAX_SELECTED_SCREENSHOTS) {
          return current;
        }
        return orderedSelectedScreenshotIds(session.screenshots, [...current, id]);
      }
      return current.filter((value) => value !== id);
    });
  };

  const handleSelectAll = () => {
    if (exporting) return;
    setSelectedIds(
      session.screenshots.slice(0, MAX_SELECTED_SCREENSHOTS).map((screenshot) => screenshot.id),
    );
  };

  const handleClearSelection = () => {
    if (exporting) return;
    clearAllPrivacySelection(
      "Se invalidaron las regiones sensibles al quitar la selección de capturas.",
    );
    setSelectedIds([]);
  };

  const handleToggleLogEntry = (entryId: string, checked: boolean) => {
    if (exporting || savedLogsError !== null) return;
    if (!savedLogEntries.some((entry) => entry.entry_id === entryId)) return;
    setSelectedLogState((previous) => {
      const base = previous.contextKey === logContextKey ? previous.ids : [];
      const next = new Set(base);
      if (checked) {
        if (next.size >= MAX_SELECTED_LOG_ENTRIES && !next.has(entryId)) {
          return previous.contextKey === logContextKey
            ? previous
            : { contextKey: logContextKey, ids: [] };
        }
        next.add(entryId);
      } else {
        next.delete(entryId);
      }
      return {
        contextKey: logContextKey,
        ids: orderedSelectedLogEntries(savedLogEntries, next).map((entry) => entry.entry_id),
      };
    });
  };

  const handleSelectAllLogs = () => {
    if (exporting || savedLogsError !== null) return;
    setSelectedLogState({
      contextKey: logContextKey,
      ids: savedLogEntries.slice(0, MAX_SELECTED_LOG_ENTRIES).map((entry) => entry.entry_id),
    });
  };

  const handleClearLogSelection = () => {
    if (exporting) return;
    setSelectedLogState({ contextKey: logContextKey, ids: [] });
  };

  async function handleChooseDestination() {
    if (choosingDestination || exporting) return;
    const token = ++destinationTokenRef.current;
    setChoosingDestination(true);
    setDestinationError(null);
    try {
      const raw = await Promise.resolve().then(() => onChooseDestination());
      if (!mountedRef.current || token !== destinationTokenRef.current) return;
      if (raw === null || raw === undefined) return;
      const normalized = validateIncidentDestination(raw);
      if (!normalized) {
        setDestination(null);
        setDestinationError(
          "El destino recibido no es válido. Elige una carpeta local con el selector nativo.",
        );
        return;
      }
      setDestination(normalized);
      setOutcome(null);
    } catch {
      if (!mountedRef.current || token !== destinationTokenRef.current) return;
      setDestinationError(
        "No se pudo abrir el selector nativo de destino. Inténtalo de nuevo.",
      );
    } finally {
      if (mountedRef.current && token === destinationTokenRef.current) {
        setChoosingDestination(false);
      }
    }
  }

  async function handleExport() {
    if (
      exporting ||
      choosingDestination ||
      isPending ||
      reviewError ||
      savedLogsError ||
      staleLogSelection ||
      hasPrivacyBlock ||
      !destination
    ) {
      return;
    }
    const exportedSelection = copyIncidentExportSelection(selectionSnapshot);
    const privacySnapshot: IncidentScreenshotPrivacyRegions[] =
      exportedSelection.privacyRegions ?? [];
    const request: IncidentExportRequest = {
      selected_screenshots: [...exportedSelection.selectedScreenshots],
      selected_log_entries: [...exportedSelection.selectedLogEntries],
    };
    if (privacySnapshot.length > 0) {
      request.privacy_regions = privacySnapshot;
    }
    const submission: IncidentExportSubmission = {
      sessionId: session.session_id,
      destinationId: destination.destinationId,
      request,
      review: reviewState.review ? copyReviewDraft(reviewState.review) : null,
    };
    const requestContext = contextKey;
    const token = ++exportTokenRef.current;
    setExporting(true);
    setOutcome(null);
    setDestinationError(null);
    try {
      const raw = await Promise.resolve().then(() => onExportIncident(submission));
      if (
        !mountedRef.current ||
        token !== exportTokenRef.current ||
        contextKeyRef.current !== requestContext
      ) {
        return;
      }
      let result: IncidentExportResult;
      try {
        result = validateIncidentExportResult(raw, {
          session,
          selectedScreenshotIds: exportedSelection.selectedScreenshots,
          selectedLogEntries: selectedLogEntriesOrdered,
          privacyRegions: privacySnapshot,
        });
      } catch {
        setOutcome({
          kind: "error",
          message:
            "La respuesta de exportación no cumple el contrato de trace-incident. No se muestra como completada.",
          code: null,
        });
        return;
      }
      setOutcome({ kind: "success", result });
      if (onExported) {
        try {
          onExported(result, copyIncidentExportSelection(exportedSelection));
        } catch {
          // La exportación ya quedó completada; un fallo de notificación no la revierte.
        }
      }
    } catch (error) {
      if (
        !mountedRef.current ||
        token !== exportTokenRef.current ||
        contextKeyRef.current !== requestContext
      ) {
        return;
      }
      setOutcome({
        kind: "error",
        message: describeIncidentExportError(
          error,
          "No se pudo exportar el incidente. Inténtalo de nuevo.",
        ),
        code: extractIncidentErrorCode(error),
      });
    } finally {
      if (mountedRef.current && token === exportTokenRef.current) {
        setExporting(false);
      }
    }
  }

  function privacyStatusFor(screenshotId: string): { code: string; label: string } {
    if (privacyErrors[screenshotId]) {
      return { code: "error", label: "Error de privacidad" };
    }
    const entry = privacyById[screenshotId];
    if (entry && entry.regions.length > 0) {
      if (entry.confirmed) {
        return {
          code: "confirmed",
          label: `${entry.regions.length} ${
            entry.regions.length === 1 ? "región confirmada" : "regiones confirmadas"
          }`,
        };
      }
      return {
        code: "pending",
        label: `${entry.regions.length} ${
          entry.regions.length === 1 ? "región sin confirmar" : "regiones sin confirmar"
        }`,
      };
    }
    if (entry?.confirmed) {
      return { code: "confirmed", label: "Sin regiones (confirmado)" };
    }
    return { code: "none", label: "Sin regiones sensibles" };
  }

  const rootClassName = mergeClassNames("trace-incident-export", className);
  const packageDirName = `${INCIDENT_PACKAGE_PREFIX}${session.session_id}`;
  const zipFileName = `${packageDirName}${INCIDENT_ZIP_SUFFIX}`;
  const redactedResultIds = new Set(privacyPayload.map((entry) => entry.screenshot_id));

  return (
    <section
      className={rootClassName}
      aria-labelledby={headingId}
      data-session-id={session.session_id}
    >
      <header className="trace-incident-export__card trace-incident-export__header">
        <div className="trace-incident-export__header-main">
          <div className="trace-incident-export__heading-block">
            <p className="trace-incident-export__eyebrow">
              TRACE · Exportación de incidente
            </p>
            <h2 id={headingId} className="trace-incident-export__heading">
              {heading}
            </h2>
            <p className="trace-incident-export__session-title" title={session.title}>
              {session.title}
            </p>
            <p className="trace-incident-export__lead">
              Prepara un paquete local portable y su ZIP a partir de la sesión revisada.
              Elige explícitamente las capturas, las entradas guardadas de logs si las
              necesitas y el destino; la exportación se delega al anfitrión mediante
              callback tipado.
            </p>
          </div>
          <div className="trace-incident-export__chip-row">
            <span className="trace-incident-export__chip">
              Sesión{" "}
              <code className="trace-incident-export__mono">{session.session_id}</code>
            </span>
            <span className="trace-incident-export__chip">
              Contrato v{session.contract_version}
            </span>
            <span
              className={`trace-incident-export__chip trace-incident-export__chip--${reviewChipTone}`}
            >
              {reviewChipLabel}
            </span>
          </div>
        </div>
        <p className="trace-incident-export__privacy-note">
          <IconShield size={14} />
          <span>
            Las miniaturas se piden solo por ID del catálogo y el destino es una selección
            opaca del anfitrión: esta vista no recibe ni envía rutas del sistema.
          </span>
        </p>
      </header>

      <section
        className="trace-incident-export__card"
        aria-labelledby={shotsTitleId}
      >
        <div className="trace-incident-export__card-head">
          <div>
            <h3 id={shotsTitleId} className="trace-incident-export__card-title">
              Capturas PNG · selección explícita
            </h3>
            <p className="trace-incident-export__card-lead">
              Ninguna captura se incluye por defecto. Marca solo los PNG que quieras
              incorporar al paquete; se pedirán y validarán por su ID de catálogo.
            </p>
          </div>
          <div className="trace-incident-export__selection-bar">
            <strong
              className="trace-incident-export__selection-count"
              role="status"
              aria-live="polite"
            >
              {selectedOrdered.length === 0
                ? "Ninguna captura seleccionada"
                : `${selectedOrdered.length} ${
                    selectedOrdered.length === 1
                      ? "captura seleccionada"
                      : "capturas seleccionadas"
                  } de ${session.screenshots.length}`}
            </strong>
            {session.screenshots.length > 0 ? (
              <div className="trace-incident-export__selection-actions">
                <button
                  type="button"
                  className="trace-incident-export__btn trace-incident-export__btn--outline trace-incident-export__btn--compact"
                  onClick={handleSelectAll}
                  disabled={
                    exporting || selectedOrdered.length === session.screenshots.length
                  }
                >
                  Seleccionar todas
                </button>
                <button
                  type="button"
                  className="trace-incident-export__btn trace-incident-export__btn--outline trace-incident-export__btn--compact"
                  onClick={handleClearSelection}
                  disabled={exporting || selectedOrdered.length === 0}
                >
                  Quitar selección
                </button>
              </div>
            ) : null}
          </div>
        </div>

        {session.screenshots.length === 0 ? (
          <p className="trace-incident-export__empty">
            Esta sesión no tiene capturas en el catálogo. Puedes exportar el paquete sin PNG;
            la selección vacía es válida.
          </p>
        ) : (
          <ul
            className="trace-incident-export__shots"
            aria-label="Catálogo de capturas de la sesión"
          >
            {session.screenshots.map((screenshot, index) => {
              const inputId = `${baseId}-shot-${index}`;
              const selected = selectedSet.has(screenshot.id);
              const caption = screenshot.caption?.trim();
              const dimensions =
                screenshot.width !== undefined && screenshot.height !== undefined
                  ? `${screenshot.width}×${screenshot.height} px`
                  : null;
              const privacyStatus = privacyStatusFor(screenshot.id);
              return (
                <li
                  key={screenshot.id}
                  className={`trace-incident-export__shot${
                    selected ? " trace-incident-export__shot--selected" : ""
                  }`}
                  data-screenshot-id={screenshot.id}
                >
                  <label className="trace-incident-export__shot-check" htmlFor={inputId}>
                    <input
                      id={inputId}
                      type="checkbox"
                      checked={selected}
                      disabled={exporting}
                      onChange={(event) =>
                        handleToggleScreenshot(screenshot.id, event.target.checked)
                      }
                    />
                    <span className="trace-incident-export__shot-check-text">
                      Incluir captura{" "}
                      <code className="trace-incident-export__mono">{screenshot.id}</code>
                    </span>
                  </label>
                  <figure className="trace-incident-export__shot-figure">
                    <IncidentThumbnail
                      screenshot={screenshot}
                      loadThumbnail={loadScreenshotThumbnail}
                    />
                    <figcaption className="trace-incident-export__shot-caption">
                      {caption ? (
                        <span className="trace-incident-export__shot-caption-text">
                          {caption}
                        </span>
                      ) : (
                        <span className="trace-incident-export__muted">Sin leyenda</span>
                      )}
                      <span className="trace-incident-export__shot-meta">
                        {dimensions ? <span>{dimensions}</span> : null}
                        <span
                          className="trace-incident-export__shot-path"
                          title={`Ruta relativa en el paquete: ${screenshot.path}`}
                        >
                          <code className="trace-incident-export__mono">
                            {screenshot.path}
                          </code>
                        </span>
                      </span>
                    </figcaption>
                  </figure>
                  {selected ? (
                    <div className="trace-incident-export__shot-privacy">
                      <button
                        type="button"
                        className="trace-incident-export__btn trace-incident-export__btn--outline trace-incident-export__btn--compact"
                        onClick={() => handleOpenPrivacyEditor(screenshot.id)}
                        disabled={exporting}
                        aria-pressed={activePrivacyId === screenshot.id}
                        aria-label={`Regiones sensibles de ${screenshot.id}`}
                        data-action="edit-privacy"
                      >
                        <IconShield size={13} />
                        <span>
                          {activePrivacyId === screenshot.id
                            ? "Editando regiones sensibles"
                            : "Regiones sensibles"}
                        </span>
                      </button>
                      <span
                        className={`trace-incident-export__privacy-status trace-incident-export__privacy-status--${privacyStatus.code}`}
                        data-privacy-status={privacyStatus.code}
                      >
                        {privacyStatus.label}
                      </span>
                    </div>
                  ) : null}
                </li>
              );
            })}
          </ul>
        )}

        {privacyNotice ? (
          <p
            className="trace-incident-export__notice trace-incident-export__notice--warning"
            role="status"
            data-role="privacy-notice"
          >
            <IconAlert size={15} />
            <span>{privacyNotice}</span>
          </p>
        ) : null}

        {privacyErrorIds.length > 0 || privacyPendingIds.length > 0 ? (
          <div
            id={privacyPendingId}
            className="trace-incident-export__notice trace-incident-export__notice--warning"
            role="alert"
            data-role="privacy-block"
          >
            <IconAlert size={15} />
            <span>
              {privacyErrorIds.length > 0
                ? `Exportación bloqueada por privacidad en ${privacyErrorIds.join(", ")}: corrige el error o quita la captura seleccionada. Nunca se sustituye por el PNG original.`
                : `Exportación bloqueada: hay regiones sensibles sin confirmar en ${privacyPendingIds.join(", ")}. Confírmalas o elimínalas antes de exportar.`}
            </span>
          </div>
        ) : null}

        {activePrivacyScreenshot && activePrivacySelected ? (
          <section
            className="trace-incident-export__privacy-panel"
            data-role="privacy-panel"
            data-screenshot-id={activePrivacyScreenshot.id}
            aria-label={`Regiones sensibles de la captura ${activePrivacyScreenshot.id}`}
          >
            <div className="trace-incident-export__privacy-panel-head">
              <div>
                <h4 className="trace-incident-export__subtitle">
                  Regiones sensibles ·{" "}
                  <code className="trace-incident-export__mono">
                    {activePrivacyScreenshot.id}
                  </code>
                </h4>
                <p className="trace-incident-export__field-help">
                  Marca, previsualiza y confirma las zonas sensibles de esta captura. El
                  original no se modifica; si confirmas regiones, el paquete incluirá solo
                  el derivado censurado sin metadatos que genere trace-privacy.
                </p>
              </div>
              <button
                type="button"
                className="trace-incident-export__btn trace-incident-export__btn--outline trace-incident-export__btn--compact"
                onClick={handleClosePrivacyEditor}
                data-action="close-privacy"
              >
                Cerrar editor
              </button>
            </div>
            {privacyResource.kind === "loading" ? (
              <p
                className="trace-incident-export__privacy-loading"
                role="status"
                data-role="privacy-loading"
              >
                <span
                  className="trace-incident-export__spinner trace-incident-export__spinner--small"
                  aria-hidden="true"
                />
                Cargando captura verificada para editar sus regiones sensibles…
              </p>
            ) : null}
            {privacyResource.kind === "error" ? (
              <div
                className="trace-incident-export__alert"
                role="alert"
                data-role="privacy-load-error"
              >
                <IconAlert size={15} />
                <span>{privacyResource.message}</span>
                <button
                  type="button"
                  className="trace-incident-export__btn trace-incident-export__btn--outline trace-incident-export__btn--compact"
                  onClick={handleRetryPrivacy}
                  data-action="retry-privacy"
                >
                  Reintentar
                </button>
              </div>
            ) : null}
            {privacyResource.kind === "ready" &&
            privacyResource.screenshotId === activePrivacyScreenshot.id ? (
              <PrivacyRegionsEditor
                key={`${activePrivacyScreenshot.id}:${privacyResource.resourceKey}`}
                screenshot={{
                  id: activePrivacyScreenshot.id,
                  imageUrl: privacyResource.url,
                  width: privacyResource.width,
                  height: privacyResource.height,
                }}
                suggestions={[]}
                initialRegions={privacyById[activePrivacyScreenshot.id]?.regions}
                initiallyConfirmed={privacyById[activePrivacyScreenshot.id]?.confirmed}
                onConfirmRegions={(confirmation) =>
                  handleConfirmPrivacyRegions(activePrivacyScreenshot.id, confirmation)
                }
                onStateChange={(snapshot) =>
                  handleEditorStateChange(activePrivacyScreenshot.id, snapshot)
                }
                heading={`Regiones sensibles · ${activePrivacyScreenshot.id}`}
                className="trace-incident-export__privacy-editor"
              />
            ) : null}
          </section>
        ) : null}
      </section>

      <section
        className="trace-incident-export__card"
        aria-labelledby={logsTitleId}
        data-incident-logs-section="true"
      >
        <div className="trace-incident-export__card-head">
          <div>
            <h3 id={logsTitleId} className="trace-incident-export__card-title">
              Logs guardados · selección opcional
            </h3>
            <p className="trace-incident-export__card-lead">
              Ninguna entrada de log se incluye por defecto. Solo se muestran las entradas
              ya saneadas y guardadas en logs.json para esta sesión; si marcas alguna, se
              exportarán únicamente las elegidas en filtered-logs.json y LOG_REFERENCES.md.
            </p>
          </div>
          <div className="trace-incident-export__selection-bar">
            <strong
              className="trace-incident-export__selection-count"
              role="status"
              aria-live="polite"
              data-log-selection-count={selectedLogIdsOrdered.length}
            >
              {selectedLogIdsOrdered.length === 0
                ? "Ninguna entrada de log seleccionada"
                : `${selectedLogIdsOrdered.length} ${
                    selectedLogIdsOrdered.length === 1
                      ? "entrada de log seleccionada"
                      : "entradas de log seleccionadas"
                  } de ${savedLogEntries.length}`}
            </strong>
            {savedLogEntries.length > 0 || staleLogSelection ? (
              <div className="trace-incident-export__selection-actions">
                <button
                  type="button"
                  className="trace-incident-export__btn trace-incident-export__btn--outline trace-incident-export__btn--compact"
                  onClick={handleSelectAllLogs}
                  disabled={
                    exporting ||
                    savedLogsError !== null ||
                    staleLogSelection ||
                    savedLogEntries.length === 0 ||
                    selectedLogIdsOrdered.length === savedLogEntries.length
                  }
                >
                  Seleccionar todas
                </button>
                <button
                  type="button"
                  className="trace-incident-export__btn trace-incident-export__btn--outline trace-incident-export__btn--compact"
                  onClick={handleClearLogSelection}
                  disabled={
                    exporting ||
                    (selectedLogIdsOrdered.length === 0 && !staleLogSelection)
                  }
                >
                  Quitar selección
                </button>
              </div>
            ) : null}
          </div>
        </div>

        {savedLogsError ? (
          <p
            id={savedLogsErrorId}
            className="trace-incident-export__alert trace-incident-export__alert--inline"
            role="alert"
            data-saved-logs-error="true"
          >
            <IconAlert size={14} />
            <span>{savedLogsError}</span>
          </p>
        ) : null}

        {staleLogSelection ? (
          <div
            id={staleLogSelectionId}
            className="trace-incident-export__notice trace-incident-export__notice--warning"
            role="alert"
            data-log-selection-stale="true"
          >
            <IconAlert size={15} />
            <span>
              La selección de logs quedó obsoleta porque cambiaron la sesión o logs.json.
              Quita la selección obsoleta o vuelve a elegir entradas guardadas actuales
              antes de exportar.
            </span>
          </div>
        ) : null}

        {savedLogsError ? null : savedLogEntries.length === 0 ? (
          <p className="trace-incident-export__empty">
            No hay entradas guardadas en logs.json para esta sesión. Puedes exportar el
            incidente sin logs; logs.json no se copia ni se envía al paquete.
          </p>
        ) : (
          <ul
            className="trace-incident-export__logs"
            aria-label="Entradas guardadas de logs.json"
          >
            {savedLogEntries.map((entry, index) => {
              const inputId = `${baseId}-log-${index}`;
              const selected = !staleLogSelection && selectedLogSet.has(entry.entry_id);
              return (
                <li
                  key={entry.entry_id}
                  className={`trace-incident-export__log${
                    selected ? " trace-incident-export__log--selected" : ""
                  }`}
                  data-log-entry-id={entry.entry_id}
                >
                  <label className="trace-incident-export__log-check" htmlFor={inputId}>
                    <input
                      id={inputId}
                      type="checkbox"
                      checked={selected}
                      disabled={exporting || staleLogSelection}
                      aria-label={`Incluir entrada de log ${entry.entry_id}`}
                      onChange={(event) =>
                        handleToggleLogEntry(entry.entry_id, event.target.checked)
                      }
                    />
                    <span className="trace-incident-export__log-check-text">
                      Incluir entrada{" "}
                      <code className="trace-incident-export__mono">{entry.entry_id}</code>
                    </span>
                  </label>
                  <div className="trace-incident-export__log-body">
                    <div className="trace-incident-export__log-head">
                      <span
                        className={`trace-incident-export__log-level trace-incident-export__log-level--${entry.level}`}
                      >
                        {LOG_LEVEL_LABELS[entry.level]}
                      </span>
                      {entry.anonymized ? (
                        <span className="trace-incident-export__log-badge">
                          Anonimizada
                        </span>
                      ) : null}
                      {entry.message_truncated ? (
                        <span className="trace-incident-export__log-badge">
                          Mensaje recortado
                        </span>
                      ) : null}
                      {entry.correlated_evidence_truncated ? (
                        <span className="trace-incident-export__log-badge">
                          Evidencia truncada
                        </span>
                      ) : null}
                    </div>
                    <p className="trace-incident-export__log-message">{entry.message}</p>
                    <dl className="trace-incident-export__log-meta">
                      <div>
                        <dt>Marca UTC</dt>
                        <dd className="trace-incident-export__mono">
                          {entry.timestamp_utc}
                        </dd>
                      </div>
                      <div>
                        <dt>Offset</dt>
                        <dd className="trace-incident-export__mono">
                          {formatUtcOffset(entry.timestamp_offset_minutes)}
                        </dd>
                      </div>
                      <div>
                        <dt>Nivel</dt>
                        <dd>
                          {LOG_LEVEL_LABELS[entry.level]} ({entry.original_level})
                        </dd>
                      </div>
                      <div>
                        <dt>Fuente</dt>
                        <dd className="trace-incident-export__mono">{entry.source_id}</dd>
                      </div>
                      <div>
                        <dt>at_ms</dt>
                        <dd className="trace-incident-export__mono">{entry.at_ms} ms</dd>
                      </div>
                      <div>
                        <dt>Correlaciones</dt>
                        <dd>{entry.correlated_evidence.length}</dd>
                      </div>
                    </dl>
                  </div>
                </li>
              );
            })}
          </ul>
        )}
      </section>

      <section
        className="trace-incident-export__card"
        aria-labelledby={summaryTitleId}
      >
        <div className="trace-incident-export__card-head">
          <div>
            <h3 id={summaryTitleId} className="trace-incident-export__card-title">
              Resumen del paquete
            </h3>
            <p className="trace-incident-export__card-lead">
              Contenido fijo, capturas explícitas y logs guardados opcionales que generará
              trace-incident. Los nombres de salida se crean en el destino elegido sin
              sobrescribir.
            </p>
          </div>
        </div>

        <dl className="trace-incident-export__output-grid">
          <div>
            <dt>Carpeta del paquete</dt>
            <dd>
              <code className="trace-incident-export__mono">{packageDirName}/</code>
            </dd>
          </div>
          <div>
            <dt>Archivo ZIP</dt>
            <dd>
              <code className="trace-incident-export__mono">{zipFileName}</code>
            </dd>
          </div>
        </dl>

        <div className="trace-incident-export__summary-grid">
          <div className="trace-incident-export__summary-block">
            <h4 className="trace-incident-export__subtitle">Documentos fijos</h4>
            <ul className="trace-incident-export__doc-list">
              {INCIDENT_FIXED_DOCUMENTS.map((document) => (
                <li key={document.file}>
                  <div className="trace-incident-export__doc-head">
                    <code className="trace-incident-export__mono">{document.file}</code>
                    <span>{document.title}</span>
                  </div>
                  <p>{document.description}</p>
                </li>
              ))}
            </ul>
          </div>

          <div className="trace-incident-export__summary-column">
            <div className="trace-incident-export__summary-block">
              <h4 className="trace-incident-export__subtitle">
                PNG seleccionados ({selectedOrdered.length})
              </h4>
              {selectedOrdered.length === 0 ? (
                <p className="trace-incident-export__muted">
                  Ninguno. El paquete se generará sin imágenes; la selección vacía es
                  válida.
                </p>
              ) : (
                <ul className="trace-incident-export__selected-list">
                  {session.screenshots
                    .filter((screenshot) => selectedSet.has(screenshot.id))
                    .map((screenshot) => (
                      <li key={screenshot.id}>
                        <code className="trace-incident-export__mono">
                          {screenshot.id}
                        </code>
                        <span aria-hidden="true"> → </span>
                        <code className="trace-incident-export__mono">
                          {screenshot.path}
                        </code>
                      </li>
                    ))}
                </ul>
              )}
              <p className="trace-incident-export__field-help">
                Solo se leen los PNG marcados. Ninguna captura no seleccionada se incluye en
                el paquete. Si una captura seleccionada tiene regiones sensibles confirmadas,
                el paquete, el manifiesto, el ZIP y la vista previa de análisis usan
                únicamente el derivado censurado sin metadatos de trace-privacy.
              </p>
            </div>

            <div className="trace-incident-export__summary-block">
              <h4 className="trace-incident-export__subtitle">
                Logs seleccionados ({selectedLogIdsOrdered.length})
              </h4>
              {selectedLogIdsOrdered.length === 0 ? (
                <p className="trace-incident-export__muted">
                  Ninguno. Sin entradas de log seleccionadas, el paquete no incluye{" "}
                  <code className="trace-incident-export__mono">{FILTERED_LOGS_FILE}</code>{" "}
                  ni{" "}
                  <code className="trace-incident-export__mono">{LOG_REFERENCES_FILE}</code>{" "}
                  y no se lee logs.json.
                </p>
              ) : (
                <>
                  <ul className="trace-incident-export__selected-list">
                    {selectedLogEntriesOrdered.map((entry) => (
                      <li key={entry.entry_id}>
                        <code className="trace-incident-export__mono">{entry.entry_id}</code>
                        <span aria-hidden="true"> · </span>
                        <code className="trace-incident-export__mono">
                          {entry.timestamp_utc}
                        </code>
                        <span className="trace-incident-export__muted">
                          {` · ${LOG_LEVEL_LABELS[entry.level]} · ${entry.source_id}`}
                        </span>
                      </li>
                    ))}
                  </ul>
                  <p className="trace-incident-export__field-help">
                    Solo estas entradas guardadas se re-sanean y exportan en{" "}
                    <code className="trace-incident-export__mono">{FILTERED_LOGS_FILE}</code>{" "}
                    y{" "}
                    <code className="trace-incident-export__mono">{LOG_REFERENCES_FILE}</code>
                    ; no se copia logs.json ni rutas de archivos fuente.
                  </p>
                </>
              )}
            </div>

            <div className="trace-incident-export__summary-block">
              <h4 className="trace-incident-export__subtitle">
                Anotaciones de revisión
              </h4>
              {reviewError ? (
                <p
                  id={reviewErrorId}
                  className="trace-incident-export__alert trace-incident-export__alert--inline"
                  role="alert"
                >
                  <IconAlert size={14} />
                  <span>{reviewError}</span>
                </p>
              ) : reviewState.review === null ? (
                <p className="trace-incident-export__muted">
                  Sin revisión guardada: el paquete registrará esta ausencia como
                  incertidumbre.
                </p>
              ) : (
                <>
                  <dl className="trace-incident-export__review-grid">
                    <div>
                      <dt>Resultado esperado</dt>
                      <dd>{reviewSummary.hasExpected ? "Incluido" : "Vacío"}</dd>
                    </div>
                    <div>
                      <dt>Resultado observado</dt>
                      <dd>{reviewSummary.hasObserved ? "Incluido" : "Vacío"}</dd>
                    </div>
                    <div>
                      <dt>Marcas de bug</dt>
                      <dd>{reviewSummary.markerCount}</dd>
                    </div>
                    <div>
                      <dt>Notas de bug</dt>
                      <dd>{reviewSummary.noteCount}</dd>
                    </div>
                  </dl>
                  <p className="trace-incident-export__field-help">
                    Las anotaciones del tester se exportan como afirmaciones humanas
                    separadas de las observaciones de la sesión.
                  </p>
                </>
              )}
            </div>
          </div>
        </div>

        <p className="trace-incident-export__package-note">
          El paquete no incluye logs por defecto; si seleccionas entradas guardadas añade
          solo{" "}
          <code className="trace-incident-export__mono">{FILTERED_LOGS_FILE}</code> y{" "}
          <code className="trace-incident-export__mono">{LOG_REFERENCES_FILE}</code>, sin
          copiar logs.json ni rutas. Tampoco declara compatibilidad con JUMP:{" "}
          <code className="trace-incident-export__mono">steps.json</code> usa el esquema
          declarativo propio{" "}
          <code className="trace-incident-export__mono">trace-incident-steps</code> v1.
          Límites duros: {MAX_SELECTED_SCREENSHOTS} PNG, 32 MiB por PNG, 128 MiB en total y{" "}
          {MAX_SELECTED_LOG_ENTRIES} entradas de log guardadas; nunca se sobrescribe una
          salida existente.
        </p>
      </section>

      <section
        className="trace-incident-export__card trace-incident-export__warning"
        role="note"
        aria-labelledby={warningTitleId}
      >
        <div className="trace-incident-export__warning-head">
          <span className="trace-incident-export__warning-icon" aria-hidden="true">
            <IconAlert size={18} />
          </span>
          <div>
            <h3 id={warningTitleId} className="trace-incident-export__card-title">
              Advertencia sobre metadatos y texto
            </h3>
            <p className="trace-incident-export__card-lead">
              El paquete está pensado para compartirse; revisa su contenido antes de
              enviarlo.
            </p>
          </div>
        </div>
        <ul className="trace-incident-export__warning-list">
          <li>
            <strong>Metadatos en PNG:</strong> sin regiones sensibles confirmadas, las
            capturas seleccionadas se copian con sus bytes originales y pueden conservar
            metadatos internos (por ejemplo, chunks de texto u otra información incrustada).
            Cuando confirmas regiones sensibles, el paquete incluye únicamente el derivado
            censurado sin metadatos que genera trace-privacy; si la censura falla, la
            exportación se bloquea y nunca se sustituye por el PNG original.
          </li>
          <li>
            <strong>Texto libre:</strong> el paquete incluye texto de la sesión y de la
            revisión (títulos, etiquetas, leyendas, esperado, observado y notas de bug). La
            redacción automática es heurística y no sustituye una revisión previa.
          </li>
          <li>
            <strong>Logs guardados:</strong> solo se exportan las entradas marcadas de
            logs.json, re-saneadas por trace-logs, en filtered-logs.json y
            LOG_REFERENCES.md. La correlación temporal es una referencia y no atribuye
            causalidad; la anonimización por patrones es heurística.
          </li>
          <li>
            <strong>Integridad, no autenticación:</strong> el manifiesto y el ZIP detectan
            cambios accidentales, pero no firman ni autentican el origen de la evidencia.
          </li>
        </ul>
      </section>

      <section
        className="trace-incident-export__card"
        aria-labelledby={exportTitleId}
      >
        <div className="trace-incident-export__card-head">
          <div>
            <h3 id={exportTitleId} className="trace-incident-export__card-title">
              Destino y exportación
            </h3>
            <p className="trace-incident-export__card-lead">
              Elige una carpeta con el selector nativo del anfitrión y confirma la
              exportación. La ruta no pasa por la interfaz.
            </p>
          </div>
        </div>

        <div className="trace-incident-export__destination-row">
          <button
            type="button"
            className="trace-incident-export__btn trace-incident-export__btn--outline"
            onClick={() => {
              void handleChooseDestination();
            }}
            disabled={choosingDestination || exporting}
            aria-busy={choosingDestination}
            aria-describedby={destinationHelpId}
          >
            {choosingDestination ? (
              <span className="trace-incident-export__spinner" aria-hidden="true" />
            ) : (
              <IconFolder size={15} />
            )}
            <span>
              {choosingDestination
                ? "Abriendo selector…"
                : destination
                  ? "Cambiar destino…"
                  : "Elegir destino…"}
            </span>
          </button>
          <div
            className="trace-incident-export__destination-status"
            role="status"
            aria-live="polite"
            data-destination-selected={destination ? "true" : "false"}
          >
            {destination ? (
              <>
                <strong>Destino elegido:</strong>{" "}
                {destination.displayName ?? "Carpeta local elegida"}{" "}
                <span className="trace-incident-export__muted">
                  · selección opaca sin rutas
                </span>
              </>
            ) : (
              <span>Ningún destino elegido todavía.</span>
            )}
          </div>
        </div>
        <p id={destinationHelpId} className="trace-incident-export__field-help">
          El anfitrión abre el selector nativo y devuelve una selección opaca; la interfaz
          nunca recibe ni envía rutas del sistema.
        </p>

        {destinationError ? (
          <div
            className="trace-incident-export__alert"
            role="alert"
            data-destination-error="true"
          >
            <IconAlert size={15} />
            <span>{destinationError}</span>
          </div>
        ) : null}

        {isPending ? (
          <div
            id={pendingReviewId}
            className="trace-incident-export__notice trace-incident-export__notice--warning"
            role="alert"
          >
            <IconAlert size={15} />
            <span>
              Hay notas o cambios de revisión pendientes de guardar. Guarda la revisión
              antes de exportar el incidente para que el paquete incluya las anotaciones
              definitivas.
            </span>
          </div>
        ) : null}

        <div className="trace-incident-export__export-actions">
          <button
            type="button"
            className="trace-incident-export__btn trace-incident-export__btn--primary"
            onClick={() => {
              void handleExport();
            }}
            disabled={!canExport}
            aria-busy={exporting}
            aria-describedby={exportDescribedBy}
          >
            {exporting ? (
              <span className="trace-incident-export__spinner" aria-hidden="true" />
            ) : (
              <IconPackage size={15} />
            )}
            <span>{exporting ? "Exportando incidente…" : "Exportar incidente"}</span>
          </button>
          <p id={exportHelpId} className="trace-incident-export__field-help">
            {exportHelpMessage}
          </p>
        </div>

        {outcome?.kind === "error" ? (
          <div
            className="trace-incident-export__alert"
            role="alert"
            data-export-status="error"
            data-error-code={outcome.code ?? undefined}
          >
            <IconAlert size={16} />
            <span>{outcome.message}</span>
          </div>
        ) : null}

        {outcome?.kind === "success" ? (
          <div
            className="trace-incident-export__success"
            role="status"
            data-export-status="success"
          >
            <span className="trace-incident-export__success-icon" aria-hidden="true">
              <IconCheck size={18} />
            </span>
            <div className="trace-incident-export__success-body">
              <h4 className="trace-incident-export__subtitle">Incidente exportado</h4>
              <p>Se crearon el paquete y el ZIP en el destino elegido.</p>
              <dl className="trace-incident-export__result-grid">
                <div>
                  <dt>Carpeta del paquete</dt>
                  <dd>
                    <code className="trace-incident-export__mono">
                      {outcome.result.package_dir_name}
                    </code>
                  </dd>
                </div>
                <div>
                  <dt>Archivo ZIP</dt>
                  <dd>
                    <code className="trace-incident-export__mono">
                      {outcome.result.zip_file_name}
                    </code>
                  </dd>
                </div>
                <div>
                  <dt>SHA-256 del ZIP</dt>
                  <dd className="trace-incident-export__hash">
                    <code className="trace-incident-export__mono">
                      {outcome.result.zip_sha256}
                    </code>
                  </dd>
                </div>
                <div>
                  <dt>Capturas incluidas</dt>
                  <dd>
                    {outcome.result.selected_screenshots.length === 0
                      ? "Ninguna (paquete sin PNG)"
                      : `${outcome.result.selected_screenshots.length} ${
                          outcome.result.selected_screenshots.length === 1
                            ? "captura incluida"
                            : "capturas incluidas"
                        }`}
                  </dd>
                </div>
                <div>
                  <dt>Logs incluidos</dt>
                  <dd>
                    {outcome.result.selected_log_entries.length === 0
                      ? "Ninguno (paquete sin logs)"
                      : `${outcome.result.selected_log_entries.length} ${
                          outcome.result.selected_log_entries.length === 1
                            ? "entrada de log incluida"
                            : "entradas de log incluidas"
                        }`}
                  </dd>
                </div>
              </dl>
              {outcome.result.selected_screenshots.length > 0 ? (
                <ul className="trace-incident-export__result-shots">
                  {outcome.result.selected_screenshots.map((screenshot) => (
                    <li
                      key={screenshot.screenshot_id}
                      data-privacy-applied={
                        redactedResultIds.has(screenshot.screenshot_id) ? "true" : undefined
                      }
                    >
                      <code className="trace-incident-export__mono">
                        {screenshot.screenshot_id}
                      </code>
                      <span aria-hidden="true"> → </span>
                      <code className="trace-incident-export__mono">
                        {screenshot.package_path}
                      </code>
                      <span className="trace-incident-export__muted">
                        {` · ${screenshot.width}×${screenshot.height} px`}
                        {redactedResultIds.has(screenshot.screenshot_id)
                          ? " · derivado censurado sin metadatos"
                          : ""}
                      </span>
                    </li>
                  ))}
                </ul>
              ) : null}
              {outcome.result.selected_log_entries.length > 0 ? (
                <ul className="trace-incident-export__result-logs">
                  {outcome.result.selected_log_entries.map((entry) => (
                    <li key={entry.entry_id}>
                      <code className="trace-incident-export__mono">{entry.entry_id}</code>
                      <span aria-hidden="true"> · </span>
                      <code className="trace-incident-export__mono">
                        {entry.timestamp_utc}
                      </code>
                      <span className="trace-incident-export__muted">
                        {` · ${LOG_LEVEL_LABELS[entry.level]} · ${entry.source_id} · ${entry.correlated_evidence_count} ${
                          entry.correlated_evidence_count === 1
                            ? "correlación"
                            : "correlaciones"
                        }`}
                      </span>
                    </li>
                  ))}
                </ul>
              ) : null}
            </div>
          </div>
        ) : null}
      </section>
    </section>
  );
}

/**
 * Componente reutilizable para exportar un incidente desde la revisión TRACE.
 * Valida la sesión, delega miniaturas por ID, selección opcional de entradas
 * guardadas y saneadas de logs.json, destino nativo y exportación en callbacks
 * del anfitrión, y muestra resumen, advertencias y estados.
 */
export function IncidentExport(props: IncidentExportProps) {
  const heading = props.heading ?? DEFAULT_HEADING;
  const validation = useMemo(() => {
    try {
      return { ok: true as const, session: validateInteractionSession(props.session) };
    } catch (error) {
      return { ok: false as const, error };
    }
  }, [props.session]);

  if (!validation.ok) {
    return (
      <IncidentExportFatal
        heading={heading}
        error={validation.error}
        className={props.className}
      />
    );
  }

  return (
    <IncidentExportWorkspace
      key={incidentSessionIdentity(validation.session)}
      {...props}
      heading={heading}
      session={validation.session}
    />
  );
}
