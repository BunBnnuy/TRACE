import { useCallback, useEffect, useMemo, useRef, useState } from "react";
import { invoke, isTauri } from "@tauri-apps/api/core";
import { CapturePanel } from "./components/CapturePanel";
import {
  IconCheck,
  IconChevronRight,
  IconInfo,
  IconPause,
  IconRecord,
  IconRefresh,
} from "./components/Icons";
import { InteractionPanel } from "./components/InteractionPanel";
import { ProjectsPage } from "./components/ProjectsPage";
import { ReplayPanel } from "./components/ReplayPanel";
import { ReviewPage } from "./components/ReviewPage";
import { SelectionPanel } from "./components/SelectionPanel";
import { SettingsPage } from "./components/SettingsPage";
import { Sidebar } from "./components/Sidebar";
import { StatusBar } from "./components/StatusBar";
import { WindowPanel } from "./components/WindowPanel";
import {
  normalizeReviewDraft,
  type PersistReviewHandler,
  type ReviewImageResource,
  type ScreenshotImageLoader,
  type SessionReviewDraft,
} from "./features/review";
import {
  captureWindowOnce,
  chooseCaptureDestination,
  NativeCaptureError,
} from "./lib/capture";
import {
  discardInteractionSession,
  exportInteractionSession,
  getInteractionState,
  idleInteractionState,
  NativeInteractionError,
  pauseInteractionSession,
  resumeInteractionSession,
  startInteractionSession,
  stopInteractionSession,
} from "./lib/interactions";
import {
  defaultReplayForm,
  discardReplayPending,
  discardReplaySession,
  getReplayState,
  idleReplayState,
  markReplayBug,
  NativeReplayError,
  parseBoundedInteger,
  pauseReplaySession,
  resumeReplaySession,
  saveReplaySnapshot,
  startReplaySession,
  stopReplaySession,
  updateReplayOptions,
} from "./lib/replay";
import {
  chooseReviewBundle,
  closeReviewBundle,
  loadReviewScreenshot,
  openReviewExportedBundle,
  ReviewBridgeError,
  saveReview,
  type OpenedReviewBundle,
} from "./lib/review";
import { openCatalogReferenceInReview } from "./lib/catalog";
import { useAppVersion } from "./lib/appVersion";
import { CatalogHostError } from "./features/catalog";
import { filterWindows } from "./lib/windows";
import { cancelAnalysis } from "./lib/analysis";
import type {
  AppView,
  CompletedCapture,
  InteractionState,
  LoadPhase,
  MarkReplayRequest,
  ReplayFormState,
  ReplayState,
  StartReplayRequest,
  UpdateReplayOptionsRequest,
  WindowInfo,
} from "./types";

class NativeBridgeError extends Error {}

const BRIDGE_UNAVAILABLE_MESSAGE =
  "No hay conexión con el motor nativo. Abre TRACE como aplicación de escritorio para detectar ventanas de Windows.";

async function fetchNativeWindows(): Promise<WindowInfo[]> {
  if (!isTauri()) {
    throw new NativeBridgeError(BRIDGE_UNAVAILABLE_MESSAGE);
  }

  let payload: unknown;
  try {
    payload = await invoke<WindowInfo[]>("list_windows");
  } catch (error) {
    // Los errores controlados del comando Rust ya llegan en español.
    if (
      typeof error === "string" &&
      /^(No se pudo|La detección de ventanas)/.test(error.trim())
    ) {
      throw new NativeBridgeError(error.trim());
    }
    throw new NativeBridgeError(
      "No se pudo conectar con el motor nativo de TRACE. Vuelve a intentarlo desde la aplicación de escritorio.",
    );
  }

  if (!Array.isArray(payload)) {
    throw new NativeBridgeError("El motor nativo devolvió una respuesta inesperada.");
  }

  return payload;
}

function App() {
  const appVersion = useAppVersion();
  const [windows, setWindows] = useState<WindowInfo[]>([]);
  const [phase, setPhase] = useState<LoadPhase>("loading");
  const [isRefreshing, setIsRefreshing] = useState(true);
  const [errorMessage, setErrorMessage] = useState<string | null>(null);
  const [lastUpdated, setLastUpdated] = useState<Date | null>(null);
  const [selectedHandle, setSelectedHandle] = useState<string | null>(null);
  const [selectionNotice, setSelectionNotice] = useState<string | null>(null);
  const [query, setQuery] = useState("");

  const [destination, setDestination] = useState<string | null>(null);
  const [isChoosingDestination, setIsChoosingDestination] = useState(false);
  const [isCapturing, setIsCapturing] = useState(false);
  const [captureError, setCaptureError] = useState<string | null>(null);
  const [lastCapture, setLastCapture] = useState<CompletedCapture | null>(null);

  const [interaction, setInteraction] = useState<InteractionState>(() => idleInteractionState());
  const [interactionBusy, setInteractionBusy] = useState(false);
  const [interactionError, setInteractionError] = useState<string | null>(null);
  const [uiaEnabled, setUiaEnabled] = useState(false);

  const [replay, setReplay] = useState<ReplayState>(() => idleReplayState());
  const [replayBusy, setReplayBusy] = useState(false);
  const [replaySaving, setReplaySaving] = useState(false);
  const [replayError, setReplayError] = useState<string | null>(null);
  const [replayUiNotice, setReplayUiNotice] = useState<string | null>(null);
  const [replayForm, setReplayForm] = useState<ReplayFormState>(() => defaultReplayForm());

  const [view, setView] = useState<AppView>("workspace");
  const [reviewBundle, setReviewBundle] = useState<OpenedReviewBundle | null>(null);
  const [savedReview, setSavedReview] = useState<SessionReviewDraft | null>(null);
  const [reviewDirty, setReviewDirty] = useState(false);
  const [reviewOpening, setReviewOpening] = useState(false);
  const [reviewError, setReviewError] = useState<string | null>(null);

  const requestIdRef = useRef(0);
  const selectedHandleRef = useRef<string | null>(null);
  const destinationPickerOpenRef = useRef(false);
  const captureInFlightRef = useRef(false);
  const interactionBusyRef = useRef(false);
  const interactionPhaseRef = useRef<InteractionState["phase"]>("idle");
  interactionPhaseRef.current = interaction.phase;
  const replayBusyRef = useRef(false);
  const replaySavingRef = useRef(false);
  const replayPhaseRef = useRef<ReplayState["phase"]>("idle");
  replayPhaseRef.current = replay.phase;
  const replayRef = useRef(replay);
  replayRef.current = replay;
  const reviewOpeningRef = useRef(false);
  const activeReviewTokenRef = useRef<string | null>(null);
  const screenshotCacheRef = useRef(new Map<string, Promise<ReviewImageResource>>());

  const refreshWindows = useCallback(async () => {
    const requestId = ++requestIdRef.current;

    setIsRefreshing(true);
    setErrorMessage(null);
    setPhase((currentPhase) => (currentPhase === "error" ? "loading" : currentPhase));

    try {
      const nextWindows = await fetchNativeWindows();
      if (requestId !== requestIdRef.current) {
        return;
      }

      const previousSelection = selectedHandleRef.current;
      if (previousSelection !== null) {
        const selectionStillExists = nextWindows.some((item) => item.handle === previousSelection);
        if (!selectionStillExists) {
          selectedHandleRef.current = null;
          setSelectedHandle(null);
          setSelectionNotice(
            "La ventana seleccionada ya no está disponible. Puede que se haya cerrado o dejado de estar visible.",
          );
          setCaptureError(null);
          if (
            replayPhaseRef.current === "active" ||
            replayPhaseRef.current === "paused"
          ) {
            void stopReplaySession()
              .then((next) => setReplay(next))
              .catch(() => {
                // El worker nativo también detiene la captura al desaparecer el objetivo.
              });
          }
        }
      } else {
        setSelectionNotice(null);
      }

      setWindows(nextWindows);
      setPhase("ready");
      setLastUpdated(new Date());
    } catch (error) {
      if (requestId !== requestIdRef.current) {
        return;
      }

      selectedHandleRef.current = null;
      setSelectedHandle(null);
      setSelectionNotice(null);
      setCaptureError(null);
      setWindows([]);
      setPhase("error");
      setErrorMessage(
        error instanceof NativeBridgeError
          ? error.message
          : "No se pudo cargar la lista de ventanas. Vuelve a intentarlo.",
      );
      setLastUpdated(null);
    } finally {
      if (requestId === requestIdRef.current) {
        setIsRefreshing(false);
      }
    }
  }, []);

  useEffect(() => {
    void refreshWindows();
    return () => {
      // Invalida cualquier respuesta pendiente si la vista se desmonta.
      requestIdRef.current += 1;
    };
  }, [refreshWindows]);

  useEffect(() => {
    if (!isTauri()) {
      return;
    }
    let cancelled = false;
    void getInteractionState()
      .then((next) => {
        if (!cancelled) {
          setInteraction(next);
        }
      })
      .catch(() => {
        // Si el motor nativo aún no está disponible se mantiene el estado inactivo.
      });
    return () => {
      cancelled = true;
    };
  }, []);

  useEffect(() => {
    if (!isTauri()) {
      return;
    }
    let cancelled = false;
    void getReplayState()
      .then((next) => {
        if (!cancelled) {
          setReplay(next);
        }
      })
      .catch(() => {
        // Si el motor nativo aún no está disponible se mantiene el estado inactivo.
      });
    return () => {
      cancelled = true;
    };
  }, []);

  useEffect(() => {
    if (!isTauri()) {
      return;
    }
    const currentPhase = replay.phase;
    if (currentPhase !== "active" && currentPhase !== "paused" && currentPhase !== "stopping") {
      return;
    }
    let cancelled = false;
    const interval = window.setInterval(() => {
      if (replayBusyRef.current || replaySavingRef.current) {
        return;
      }
      void getReplayState()
        .then((next) => {
          if (!cancelled && !replayBusyRef.current && !replaySavingRef.current) {
            setReplay(next);
          }
        })
        .catch(() => {
          // Un fallo transitorio de sondeo no oculta el estado visible.
        });
    }, 450);
    return () => {
      cancelled = true;
      window.clearInterval(interval);
    };
  }, [replay.phase]);

  useEffect(() => {
    if (!isTauri()) {
      return;
    }
    const currentPhase = interaction.phase;
    if (currentPhase !== "active" && currentPhase !== "paused" && currentPhase !== "stopping") {
      return;
    }

    let cancelled = false;
    const interval = window.setInterval(() => {
      if (interactionBusyRef.current) {
        return;
      }
      void getInteractionState()
        .then((next) => {
          if (!cancelled && !interactionBusyRef.current) {
            setInteraction(next);
          }
        })
        .catch(() => {
          // Un fallo transitorio de sondeo no debe tapar el estado visible.
        });
    }, 450);

    return () => {
      cancelled = true;
      window.clearInterval(interval);
    };
  }, [interaction.phase]);

  useEffect(() => {
    if (interaction.phase === "idle") {
      setUiaEnabled(false);
    }
  }, [interaction.phase]);

  useEffect(() => {
    if (replay.phase === "idle") {
      setReplayForm((previous) =>
        previous.recoverUnmarkedOnClose
          ? { ...previous, recoverUnmarkedOnClose: false }
          : previous,
      );
    }
  }, [replay.phase]);

  const handleRefresh = useCallback(() => {
    void refreshWindows();
  }, [refreshWindows]);

  const handleQueryChange = useCallback((value: string) => {
    setQuery(value);
  }, []);

  const stopReplayForTargetChange = useCallback(async () => {
    if (replayPhaseRef.current === "idle" || replayBusyRef.current || replaySavingRef.current) {
      return;
    }
    replayBusyRef.current = true;
    setReplayBusy(true);
    setReplayError(null);
    try {
      let next = await stopReplaySession();
      if (next.phase === "stopped" && !next.pending) {
        next = await discardReplaySession();
      }
      setReplay(next);
      setReplayUiNotice(
        next.phase === "stopped"
          ? "Captura detenida al cambiar de objetivo. La instantánea pendiente sigue disponible para guardarla o descartarla."
          : "Captura retroactiva detenida al cambiar de objetivo; no quedó nada pendiente.",
      );
    } catch (error) {
      setReplayError(
        error instanceof NativeReplayError
          ? error.message
          : "No se pudo detener la captura retroactiva al cambiar de objetivo.",
      );
    } finally {
      replayBusyRef.current = false;
      setReplayBusy(false);
    }
  }, []);

  const handleSelect = useCallback(
    (handle: string) => {
      if (
        interactionPhaseRef.current !== "idle" ||
        replayBusyRef.current ||
        replaySavingRef.current
      ) {
        return;
      }
      selectedHandleRef.current = handle;
      setSelectedHandle(handle);
      setSelectionNotice(null);
      setCaptureError(null);
      setLastCapture(null);
      if (replayPhaseRef.current !== "idle") {
        void stopReplayForTargetChange();
      }
    },
    [stopReplayForTargetChange],
  );

  const handleClearSelection = useCallback(() => {
    if (
      interactionPhaseRef.current !== "idle" ||
      replayBusyRef.current ||
      replaySavingRef.current
    ) {
      return;
    }
    selectedHandleRef.current = null;
    setSelectedHandle(null);
    setSelectionNotice(null);
    setCaptureError(null);
    setLastCapture(null);
    if (replayPhaseRef.current !== "idle") {
      void stopReplayForTargetChange();
    }
  }, [stopReplayForTargetChange]);

  const handleChooseDestination = useCallback(async () => {
    if (
      destinationPickerOpenRef.current ||
      captureInFlightRef.current ||
      interactionBusyRef.current ||
      interactionPhaseRef.current !== "idle" ||
      replayPhaseRef.current !== "idle" ||
      replayBusyRef.current ||
      replaySavingRef.current
    ) {
      return;
    }

    destinationPickerOpenRef.current = true;
    setIsChoosingDestination(true);
    setCaptureError(null);

    try {
      const chosen = await chooseCaptureDestination();
      if (chosen !== null) {
        setDestination(chosen);
        setLastCapture(null);
        setInteractionError(null);
      }
    } catch (error) {
      const message =
        error instanceof NativeCaptureError
          ? error.message
          : "No se pudo abrir el selector de carpeta nativo. Vuelve a intentarlo.";
      setCaptureError(message);
      setInteractionError(message);
    } finally {
      destinationPickerOpenRef.current = false;
      setIsChoosingDestination(false);
    }
  }, []);

  const selectedWindow = useMemo(
    () => windows.find((item) => item.handle === selectedHandle) ?? null,
    [windows, selectedHandle],
  );

  const handleCapture = useCallback(async () => {
    if (
      !selectedWindow ||
      !destination ||
      captureInFlightRef.current ||
      interactionPhaseRef.current !== "idle" ||
      interactionBusyRef.current ||
      replayPhaseRef.current !== "idle" ||
      replayBusyRef.current ||
      replaySavingRef.current
    ) {
      return;
    }

    captureInFlightRef.current = true;
    setIsCapturing(true);
    setCaptureError(null);
    setLastCapture(null);

    const targetTitle = selectedWindow.title;
    const targetProcessId = selectedWindow.processId;

    try {
      const result = await captureWindowOnce({
        handle: selectedWindow.handle,
        processId: selectedWindow.processId,
        destination,
      });
      setLastCapture({
        ...result,
        targetTitle,
        targetProcessId,
      });
    } catch (error) {
      setCaptureError(
        error instanceof NativeCaptureError
          ? error.message
          : "No se pudo completar la captura. No se guardó ningún archivo.",
      );
    } finally {
      captureInFlightRef.current = false;
      setIsCapturing(false);
    }
  }, [selectedWindow, destination]);

  const runInteractionAction = useCallback(
    async (
      action: () => Promise<InteractionState>,
      fallbackMessage: string,
    ): Promise<void> => {
      if (interactionBusyRef.current) {
        return;
      }
      interactionBusyRef.current = true;
      setInteractionBusy(true);
      setInteractionError(null);
      try {
        const next = await action();
        setInteraction(next);
      } catch (error) {
        setInteractionError(
          error instanceof NativeInteractionError ? error.message : fallbackMessage,
        );
      } finally {
        interactionBusyRef.current = false;
        setInteractionBusy(false);
      }
    },
    [],
  );

  const handleStartInteraction = useCallback(() => {
    if (
      !selectedWindow ||
      !destination ||
      selectedWindow.isMinimized ||
      interactionPhaseRef.current !== "idle" ||
      replayPhaseRef.current !== "idle" ||
      replayBusyRef.current ||
      replaySavingRef.current
    ) {
      return;
    }
    void runInteractionAction(
      () =>
        startInteractionSession({
          handle: selectedWindow.handle,
          processId: selectedWindow.processId,
          destination,
          uiaEnabled,
        }),
      "No se pudo iniciar la sesión manual. No se inició la observación.",
    );
  }, [selectedWindow, destination, uiaEnabled, runInteractionAction]);

  const handlePauseInteraction = useCallback(() => {
    void runInteractionAction(
      pauseInteractionSession,
      "No se pudo pausar la sesión manual.",
    );
  }, [runInteractionAction]);

  const handleResumeInteraction = useCallback(() => {
    void runInteractionAction(
      resumeInteractionSession,
      "No se pudo reanudar la sesión manual.",
    );
  }, [runInteractionAction]);

  const handleStopInteraction = useCallback(() => {
    void runInteractionAction(
      stopInteractionSession,
      "No se pudo detener la sesión manual.",
    );
  }, [runInteractionAction]);

  const handleExportInteraction = useCallback(() => {
    void runInteractionAction(
      exportInteractionSession,
      "No se pudo exportar la sesión manual. No se guardó ningún archivo.",
    );
  }, [runInteractionAction]);

  const handleDiscardInteraction = useCallback(() => {
    void runInteractionAction(
      discardInteractionSession,
      "No se pudo descartar la sesión manual.",
    );
  }, [runInteractionAction]);

  const handleReplayFormChange = useCallback((patch: Partial<ReplayFormState>) => {
    setReplayForm((previous) => ({ ...previous, ...patch }));
    setReplayError(null);
  }, []);

  const runReplayAction = useCallback(
    async (
      action: () => Promise<ReplayState>,
      fallbackMessage: string,
      syncOptions = false,
    ): Promise<void> => {
      if (replayBusyRef.current || replaySavingRef.current) {
        return;
      }
      replayBusyRef.current = true;
      setReplayBusy(true);
      setReplayError(null);
      setReplayUiNotice(null);
      try {
        const next = await action();
        setReplay(next);
        if (syncOptions && next.phase !== "idle") {
          setReplayForm((previous) => ({
            ...previous,
            hotkey: next.hotkey.configured,
            label: next.label,
            postContextMs: String(next.postContextMs),
          }));
        }
      } catch (error) {
        setReplayError(
          error instanceof NativeReplayError ? error.message : fallbackMessage,
        );
        if (syncOptions && replayRef.current.phase !== "idle") {
          const previous = replayRef.current;
          setReplayForm((current) => ({
            ...current,
            hotkey: previous.hotkey.configured,
            label: previous.label,
            postContextMs: String(previous.postContextMs),
          }));
        }
      } finally {
        replayBusyRef.current = false;
        setReplayBusy(false);
      }
    },
    [],
  );

  const parseReplayMarkInput = useCallback((): {
    label: string;
    postContextMs: number;
  } => {
    const postContextMs = parseBoundedInteger(
      replayForm.postContextMs,
      0,
      60000,
      "El contexto posterior (ms)",
    );
    const label = replayForm.label.trim();
    if (!label) {
      throw new NativeReplayError("La etiqueta del bug no puede estar vacía.");
    }
    return { label, postContextMs };
  }, [replayForm.label, replayForm.postContextMs]);

  const handleStartReplay = useCallback(() => {
    if (
      !selectedWindow ||
      selectedWindow.isMinimized ||
      interactionPhaseRef.current !== "idle" ||
      replayPhaseRef.current !== "idle" ||
      replayBusyRef.current ||
      replaySavingRef.current
    ) {
      return;
    }
    let request: StartReplayRequest;
    try {
      const retentionSeconds = parseBoundedInteger(
        replayForm.retentionSeconds,
        1,
        600,
        "La retención (segundos)",
      );
      const maxTotalMb = parseBoundedInteger(
        replayForm.maxTotalMb,
        1,
        256,
        "La memoria máxima (MiB)",
      );
      const maxScreenshots = parseBoundedInteger(
        replayForm.maxScreenshots,
        1,
        500,
        "El máximo de capturas",
      );
      const { label, postContextMs } = parseReplayMarkInput();
      const hotkey = replayForm.hotkey.trim();
      if (!hotkey) {
        throw new NativeReplayError("El atajo global no puede estar vacío.");
      }
      request = {
        handle: selectedWindow.handle,
        processId: selectedWindow.processId,
        uiaEnabled: replayForm.uiaEnabled,
        recoverUnmarkedOnClose: replayForm.recoverUnmarkedOnClose,
        retentionSeconds,
        maxTotalMb,
        maxScreenshots,
        hotkey,
        label,
        postContextMs,
      };
    } catch (error) {
      setReplayError(
        error instanceof NativeReplayError
          ? error.message
          : "Revisa la configuración de la captura retroactiva.",
      );
      return;
    }
    void runReplayAction(
      () => startReplaySession(request),
      "No se pudo activar la captura retroactiva. No se inició la observación.",
      true,
    );
  }, [selectedWindow, replayForm, parseReplayMarkInput, runReplayAction]);

  const handlePauseReplay = useCallback(() => {
    void runReplayAction(
      pauseReplaySession,
      "No se pudo pausar la captura retroactiva.",
    );
  }, [runReplayAction]);

  const handleResumeReplay = useCallback(() => {
    void runReplayAction(
      resumeReplaySession,
      "No se pudo reanudar la captura retroactiva.",
      true,
    );
  }, [runReplayAction]);

  const handleStopReplay = useCallback(() => {
    void runReplayAction(
      stopReplaySession,
      "No se pudo detener la captura retroactiva.",
    );
  }, [runReplayAction]);

  const handleDiscardReplay = useCallback(() => {
    void runReplayAction(
      discardReplaySession,
      "No se pudo descartar la captura retroactiva.",
    );
  }, [runReplayAction]);

  const handleDiscardReplayPending = useCallback(() => {
    void runReplayAction(
      discardReplayPending,
      "No se pudo descartar la instantánea pendiente.",
    );
  }, [runReplayAction]);

  const handleMarkReplay = useCallback(() => {
    if (
      replayPhaseRef.current !== "active" ||
      replayRef.current.pending !== null ||
      replayBusyRef.current ||
      replaySavingRef.current
    ) {
      return;
    }
    let request: MarkReplayRequest;
    try {
      request = parseReplayMarkInput();
    } catch (error) {
      setReplayError(
        error instanceof NativeReplayError
          ? error.message
          : "Revisa la etiqueta y el contexto posterior.",
      );
      return;
    }
    void runReplayAction(
      () => markReplayBug(request),
      "No se pudo marcar el bug en la captura retroactiva.",
      true,
    );
  }, [parseReplayMarkInput, runReplayAction]);

  const handleApplyReplayOptions = useCallback(() => {
    if (
      replayPhaseRef.current !== "active" &&
      replayPhaseRef.current !== "paused"
    ) {
      return;
    }
    let request: UpdateReplayOptionsRequest;
    try {
      const { label, postContextMs } = parseReplayMarkInput();
      const hotkey = replayForm.hotkey.trim();
      if (!hotkey) {
        throw new NativeReplayError("El atajo global no puede estar vacío.");
      }
      request = { label, postContextMs, hotkey };
    } catch (error) {
      setReplayError(
        error instanceof NativeReplayError
          ? error.message
          : "Revisa la etiqueta, el contexto posterior y el atajo.",
      );
      return;
    }
    void runReplayAction(
      () => updateReplayOptions(request),
      "No se pudo actualizar la configuración de la captura retroactiva.",
      true,
    );
  }, [parseReplayMarkInput, replayForm.hotkey, runReplayAction]);

  const handleSaveReplay = useCallback(async () => {
    if (
      replayBusyRef.current ||
      replaySavingRef.current ||
      replayRef.current.pending === null
    ) {
      return;
    }
    replaySavingRef.current = true;
    setReplaySaving(true);
    setReplayError(null);
    setReplayUiNotice(null);
    try {
      const chosen = await chooseCaptureDestination();
      if (chosen === null) {
        setReplayUiNotice(
          "Cancelaste el selector de carpeta. La instantánea sigue pendiente en memoria y no se perdió.",
        );
        return;
      }
      const next = await saveReplaySnapshot({ destination: chosen });
      setReplay(next);
      setReplayUiNotice(
        "Paquete guardado en local. Puedes revisarlo o seguir capturando si la sesión sigue activa.",
      );
    } catch (error) {
      setReplayError(
        error instanceof NativeReplayError || error instanceof NativeCaptureError
          ? error.message
          : "No se pudo guardar el paquete retroactivo. La instantánea sigue disponible para reintentar.",
      );
    } finally {
      replaySavingRef.current = false;
      setReplaySaving(false);
    }
  }, []);

  const confirmDiscardReview = useCallback(() => {
    if (!reviewDirty) return true;
    return window.confirm(
      "Hay cambios sin guardar en la revisión. Si continúas se descartarán. ¿Quieres continuar?",
    );
  }, [reviewDirty]);

  const handleSelectView = useCallback(
    (nextView: AppView) => {
      if (nextView === view) return;
      if (view === "review") {
        if (!confirmDiscardReview()) return;
        setReviewDirty(false);
        const activeToken = activeReviewTokenRef.current;
        if (activeToken) void cancelAnalysis(activeToken);
      }
      setView(nextView);
    },
    [confirmDiscardReview, view],
  );

  const openReviewPackage = useCallback(
    async (source: "local" | "exported") => {
      if (reviewOpeningRef.current) return;
      if (view === "review" && !confirmDiscardReview()) return;
      reviewOpeningRef.current = true;
      setReviewOpening(true);
      setReviewError(null);
      try {
        const opened =
          source === "local" ? await chooseReviewBundle() : await openReviewExportedBundle();
        if (!opened) return;
        const previousToken = activeReviewTokenRef.current;
        if (previousToken && previousToken !== opened.token) {
          void cancelAnalysis(previousToken);
          void closeReviewBundle(previousToken);
        }
        activeReviewTokenRef.current = opened.token;
        screenshotCacheRef.current.clear();
        setReviewBundle(opened);
        setSavedReview(opened.review);
        setReviewDirty(false);
        setView("review");
      } catch (error) {
        setReviewError(
          error instanceof ReviewBridgeError
            ? error.message
            : source === "local"
              ? "No se pudo abrir el paquete local."
              : "No se pudo abrir el paquete exportado para revisar.",
        );
        setView("review");
      } finally {
        reviewOpeningRef.current = false;
        setReviewOpening(false);
      }
    },
    [confirmDiscardReview, view],
  );

  const handleOpenLocalReview = useCallback(() => {
    void openReviewPackage("local");
  }, [openReviewPackage]);

  const handleReviewExported = useCallback(() => {
    void openReviewPackage("exported");
  }, [openReviewPackage]);

  const handleOpenCatalogSession = useCallback(
    async (referenceId: number) => {
      if (reviewOpeningRef.current) {
        throw new CatalogHostError(
          "review_open_in_progress",
          "Ya se está abriendo un paquete en revisión. Espera a que termine.",
        );
      }
      const currentPhase = interactionPhaseRef.current;
      if (currentPhase === "active" || currentPhase === "paused" || currentPhase === "stopping") {
        throw new CatalogHostError(
          "interaction_active",
          "Hay una sesión manual grabando o en pausa. Detenla antes de abrir otra sesión en revisión.",
        );
      }
      const currentReplayPhase = replayPhaseRef.current;
      if (
        currentReplayPhase === "active" ||
        currentReplayPhase === "paused" ||
        currentReplayPhase === "stopping"
      ) {
        throw new CatalogHostError(
          "replay_active",
          "Hay una captura retroactiva en curso. Detenla antes de abrir otra sesión en revisión.",
        );
      }
      if (reviewDirty && !confirmDiscardReview()) {
        return;
      }
      reviewOpeningRef.current = true;
      setReviewOpening(true);
      setReviewError(null);
      try {
        const opened = await openCatalogReferenceInReview(referenceId);
        const previousToken = activeReviewTokenRef.current;
        if (previousToken && previousToken !== opened.token) {
          void cancelAnalysis(previousToken);
          void closeReviewBundle(previousToken);
        }
        activeReviewTokenRef.current = opened.token;
        screenshotCacheRef.current.clear();
        setReviewBundle(opened);
        setSavedReview(opened.review);
        setReviewDirty(false);
        setView("review");
      } catch (error) {
        if (error instanceof CatalogHostError) throw error;
        throw new CatalogHostError(
          "review_open_failed",
          "No se pudo abrir la sesión verificada en revisión. Vuelve a intentarlo.",
        );
      } finally {
        reviewOpeningRef.current = false;
        setReviewOpening(false);
      }
    },
    [confirmDiscardReview, reviewDirty],
  );

  const handleReviewDirtyChange = useCallback((isDirty: boolean) => {
    setReviewDirty(isDirty);
  }, []);

  const handlePersistReview = useCallback<PersistReviewHandler>(
    async (draft) => {
      if (!reviewBundle) {
        throw new Error("No hay un paquete abierto para guardar la revisión.");
      }
      const saved = await saveReview(reviewBundle.token, draft);
      setSavedReview(normalizeReviewDraft(saved, reviewBundle.session));
    },
    [reviewBundle],
  );

  const loadReviewImage = useCallback<ScreenshotImageLoader>(
    (screenshotId) => {
      const bundle = reviewBundle;
      if (!bundle) {
        return Promise.reject(new Error("No hay un paquete abierto."));
      }
      const key = `${bundle.token}:${screenshotId}`;
      const cache = screenshotCacheRef.current;
      const existing = cache.get(key);
      if (existing) return existing;
      const pending = loadReviewScreenshot(bundle.token, screenshotId).then((url) => ({
        url,
      }));
      cache.set(key, pending);
      void pending.catch(() => {
        if (cache.get(key) === pending) cache.delete(key);
      });
      return pending;
    },
    [reviewBundle],
  );

  useEffect(() => {
    if (!reviewDirty) return;
    const handleBeforeUnload = (event: BeforeUnloadEvent) => {
      event.preventDefault();
      event.returnValue = "";
    };
    window.addEventListener("beforeunload", handleBeforeUnload);
    return () => window.removeEventListener("beforeunload", handleBeforeUnload);
  }, [reviewDirty]);

  useEffect(() => {
    if (!reviewDirty || !isTauri()) return;
    let disposed = false;
    let unlisten: (() => void) | null = null;
    void import("@tauri-apps/api/window")
      .then(({ getCurrentWindow }) =>
        getCurrentWindow().onCloseRequested((event) => {
          if (
            !window.confirm(
              "Hay cambios sin guardar en la revisión. Si cierras TRACE se descartarán. ¿Quieres cerrar igualmente?",
            )
          ) {
            event.preventDefault();
          }
        }),
      )
      .then((cleanup) => {
        if (disposed) cleanup();
        else unlisten = cleanup;
      })
      .catch(() => {
        // La protección beforeunload sigue activa aunque el API de ventana no esté disponible.
      });
    return () => {
      disposed = true;
      unlisten?.();
    };
  }, [reviewDirty]);

  useEffect(() => {
    return () => {
      const token = activeReviewTokenRef.current;
      if (token) {
        void cancelAnalysis(token);
        void closeReviewBundle(token);
      }
    };
  }, []);

  const filteredWindows = useMemo(() => filterWindows(windows, query), [windows, query]);

  const isManualSessionOccupied = interaction.phase !== "idle";
  const isReplayOccupied = replay.phase !== "idle";
  const isCaptureLocked = isManualSessionOccupied || isReplayOccupied;
  const isSelectionLocked = isManualSessionOccupied;
  const captureModeTone = isCapturing || isChoosingDestination ? "busy" : lastCapture ? "ok" : "info";
  const captureModeLabel = isCapturing
    ? "Capturando ventana…"
    : isChoosingDestination
      ? "Eligiendo carpeta local…"
      : lastCapture
        ? "Evidencia guardada en local"
        : "Captura puntual disponible";

  let topbarTone = captureModeTone;
  let topbarLabel = captureModeLabel;
  let topbarIcon =
    isCapturing || isChoosingDestination ? (
      <IconRefresh size={13} className="icon-spin" />
    ) : lastCapture ? (
      <IconCheck size={13} />
    ) : (
      <IconInfo size={13} />
    );

  if (interaction.phase === "active") {
    topbarTone = "recording";
    topbarLabel = "Sesión manual grabando";
    topbarIcon = <IconRecord size={11} />;
  } else if (interaction.phase === "paused") {
    topbarTone = "paused";
    topbarLabel = "Sesión manual en pausa";
    topbarIcon = <IconPause size={13} />;
  } else if (interaction.phase === "stopping") {
    topbarTone = "busy";
    topbarLabel = "Deteniendo sesión manual…";
    topbarIcon = <IconRefresh size={13} className="icon-spin" />;
  } else if (interaction.phase === "stopped") {
    topbarTone = "paused";
    topbarLabel = "Sesión detenida · pendiente de exportar";
    topbarIcon = <IconInfo size={13} />;
  } else if (interaction.phase === "exported") {
    topbarTone = "ok";
    topbarLabel = "Sesión manual exportada";
    topbarIcon = <IconCheck size={13} />;
  } else if (interactionBusy) {
    topbarTone = "busy";
    topbarLabel = "Preparando sesión manual…";
    topbarIcon = <IconRefresh size={13} className="icon-spin" />;
  } else if (replay.phase === "active") {
    topbarTone = "recording";
    topbarLabel = "Captura retroactiva grabando";
    topbarIcon = <IconRecord size={11} />;
  } else if (replay.phase === "paused") {
    topbarTone = "paused";
    topbarLabel = "Captura retroactiva en pausa";
    topbarIcon = <IconPause size={13} />;
  } else if (replay.phase === "stopping") {
    topbarTone = "busy";
    topbarLabel = "Deteniendo captura retroactiva…";
    topbarIcon = <IconRefresh size={13} className="icon-spin" />;
  } else if (replay.phase === "stopped") {
    topbarTone = "paused";
    topbarLabel = replay.pending
      ? "Captura retroactiva detenida · instantánea pendiente"
      : "Captura retroactiva detenida";
    topbarIcon = <IconInfo size={13} />;
  } else if (replaySaving) {
    topbarTone = "busy";
    topbarLabel = "Guardando paquete retroactivo…";
    topbarIcon = <IconRefresh size={13} className="icon-spin" />;
  } else if (replayBusy) {
    topbarTone = "busy";
    topbarLabel = "Preparando captura retroactiva…";
    topbarIcon = <IconRefresh size={13} className="icon-spin" />;
  }

  return (
    <div className="app-shell">
      <Sidebar
        activeView={view}
        reviewDirty={reviewDirty}
        appVersion={appVersion}
        onSelectView={handleSelectView}
      />

      <div className="main-column">
        <header className="topbar">
          <nav className="topbar__crumbs" aria-label="Ubicación y navegación">
            <span>Espacio de trabajo</span>
            <IconChevronRight size={14} />
            <button
              type="button"
              className={`topbar__crumb${view === "workspace" ? " topbar__crumb--active" : ""}`}
              aria-current={view === "workspace" ? "page" : undefined}
              onClick={() => handleSelectView("workspace")}
            >
              Nueva sesión
            </button>
            <IconChevronRight size={14} />
            <button
              type="button"
              className={`topbar__crumb${view === "projects" ? " topbar__crumb--active" : ""}`}
              aria-current={view === "projects" ? "page" : undefined}
              onClick={() => handleSelectView("projects")}
            >
              Proyectos
            </button>
            <IconChevronRight size={14} />
            <button
              type="button"
              className={`topbar__crumb${view === "review" ? " topbar__crumb--active" : ""}`}
              aria-current={view === "review" ? "page" : undefined}
              onClick={() => handleSelectView("review")}
            >
              Revisión de sesión
            </button>
            <IconChevronRight size={14} />
            <button
              type="button"
              className={`topbar__crumb${view === "settings" ? " topbar__crumb--active" : ""}`}
              aria-current={view === "settings" ? "page" : undefined}
              onClick={() => handleSelectView("settings")}
            >
              Configuración
            </button>
          </nav>

          <div
            className={`topbar__mode topbar__mode--${topbarTone}`}
            role="status"
            aria-live="polite"
          >
            {topbarIcon}
            <span>{topbarLabel}</span>
          </div>
        </header>

        {view === "projects" ? (
          <ProjectsPage
            interactionPhase={interaction.phase}
            replayPhase={replay.phase}
            onOpenVerifiedSession={handleOpenCatalogSession}
          />
        ) : view === "review" ? (
          <ReviewPage
            bundle={reviewBundle}
            savedReview={savedReview}
            isOpening={reviewOpening}
            errorMessage={reviewError}
            onOpenLocal={handleOpenLocalReview}
            onDirtyChange={handleReviewDirtyChange}
            hasPendingReviewChanges={reviewDirty}
            loadScreenshot={loadReviewImage}
            onPersistReview={handlePersistReview}
          />
        ) : view === "settings" ? (
          <SettingsPage />
        ) : (
          <main className="content">
            <section className="hero" aria-labelledby="page-title">
              <p className="eyebrow">Preparación de sesión</p>
              <h1 id="page-title">Elige la ventana que quieres reproducir</h1>
              <p className="hero__lead">
                Selecciona una ventana y usa <strong>Sesión manual</strong> para registrar clics
                izquierdo y derecho sobre ese objetivo con capturas vinculadas, o{" "}
                <strong>Captura puntual</strong> para guardar un PNG con session.json y session.md
                en una carpeta local. Activa la <strong>Captura retroactiva</strong> para mantener
                en memoria una ventana temporal acotada de esa ventana, marcar bugs con botón o
                atajo global y guardar un paquete v0.2/v0.3 solo cuando tú lo decidas. También
                puedes abrir cualquier paquete local en <strong>Revisión de sesión</strong>.
              </p>
            </section>

            <div className="workspace-grid">
              <WindowPanel
                windows={windows}
                filteredWindows={filteredWindows}
                phase={phase}
                isRefreshing={isRefreshing}
                errorMessage={errorMessage}
                lastUpdated={lastUpdated}
                query={query}
                selectedHandle={selectedHandle}
                selectionLocked={isSelectionLocked}
                onQueryChange={handleQueryChange}
                onSelect={handleSelect}
                onRefresh={handleRefresh}
              />

              <div className="detail-column">
                <SelectionPanel
                  selectedWindow={selectedWindow}
                  notice={selectionNotice}
                  locked={isSelectionLocked}
                  onClear={handleClearSelection}
                />
                <ReplayPanel
                  selectedWindow={selectedWindow}
                  state={replay}
                  manualActive={isManualSessionOccupied}
                  isBusy={replayBusy}
                  isSaving={replaySaving}
                  isReviewOpening={reviewOpening}
                  errorMessage={replayError}
                  uiNotice={replayUiNotice}
                  form={replayForm}
                  onFormChange={handleReplayFormChange}
                  onStart={handleStartReplay}
                  onPause={handlePauseReplay}
                  onResume={handleResumeReplay}
                  onStop={handleStopReplay}
                  onDiscard={handleDiscardReplay}
                  onMark={handleMarkReplay}
                  onApplyOptions={handleApplyReplayOptions}
                  onDiscardPending={handleDiscardReplayPending}
                  onSave={() => {
                    void handleSaveReplay();
                  }}
                  onReviewExported={handleReviewExported}
                />
                <InteractionPanel
                  selectedWindow={selectedWindow}
                  destination={destination}
                  state={interaction}
                  replayActive={isReplayOccupied}
                  isChoosingDestination={isChoosingDestination}
                  isBusy={interactionBusy}
                  isReviewOpening={reviewOpening}
                  errorMessage={interactionError}
                  uiaEnabled={uiaEnabled}
                  onToggleUia={setUiaEnabled}
                  onChooseDestination={() => {
                    void handleChooseDestination();
                  }}
                  onStart={handleStartInteraction}
                  onPause={handlePauseInteraction}
                  onResume={handleResumeInteraction}
                  onStop={handleStopInteraction}
                  onExport={handleExportInteraction}
                  onDiscard={handleDiscardInteraction}
                  onReviewExported={handleReviewExported}
                />
                <CapturePanel
                  selectedWindow={selectedWindow}
                  destination={destination}
                  isChoosingDestination={isChoosingDestination}
                  isCapturing={isCapturing}
                  sessionLocked={isCaptureLocked}
                  errorMessage={captureError}
                  lastCapture={lastCapture}
                  onChooseDestination={() => {
                    void handleChooseDestination();
                  }}
                  onCapture={() => {
                    void handleCapture();
                  }}
                />
              </div>
            </div>
          </main>
        )}

        <StatusBar
          phase={phase}
          windowCount={windows.length}
          lastUpdated={lastUpdated}
          isRefreshing={isRefreshing}
          appVersion={appVersion}
        />
      </div>
    </div>
  );
}

export default App;
