import { useCallback, useEffect, useMemo, useRef, useState } from "react";
import {
  LogPreviewReview,
  SavedLogEntries,
  describeOperationError,
  type LogLevel,
  type LogPreview,
  type LogPreviewQuery,
  type LogSelectedEntries,
  type LogSourceSelection,
  type SavedApplicationLogs,
} from "../features/logs";
import {
  LogsBridgeError,
  chooseLogSources,
  discardApplicationLogPreview,
  discardLogSourceSelection,
  openSavedApplicationLogs,
  previewApplicationLogs,
  saveApplicationLogEntries,
} from "../lib/logs";

export interface LogReviewPanelProps {
  /** Token opaco del paquete abierto por el backend de revisión. */
  token: string;
  /** Sesión validada v0.2/v0.3 asociada al token. */
  sessionId: string;
  /** Notifica si hay una selección explícita distinta de la guardada. */
  onDirtyChange?: (isDirty: boolean) => void;
  /** Expone la última selección persistida para futuras integraciones de exportación. */
  onSavedEntriesChange?: (saved: SavedApplicationLogs | null) => void;
}

interface PreviewState {
  previewId: string | null;
  preview: LogPreview | null;
}

interface SavedState {
  data: SavedApplicationLogs | null;
  loading: boolean;
  reloading: boolean;
  attempted: boolean;
  error: string | null;
}

const INITIAL_SAVED_STATE: SavedState = {
  data: null,
  loading: true,
  reloading: false,
  attempted: false,
  error: null,
};

const INITIAL_PREVIEW_STATE: PreviewState = {
  previewId: null,
  preview: null,
};

function selectionMatchesSaved(
  selection: LogSelectedEntries,
  saved: SavedApplicationLogs,
): boolean {
  if (selection.sessionId !== saved.sessionId) return false;
  if (selection.minimumLevel !== saved.policy.filters.minimum_level) return false;
  if (
    (selection.proximityWindowMs ?? null) !==
    (saved.policy.proximity_window_ms ?? null)
  ) {
    return false;
  }
  if (selection.entryIds.length !== saved.entries.length) return false;
  return selection.entryIds.every(
    (entryId, index) => saved.entries[index]?.entry_id === entryId,
  );
}

export function LogReviewPanel({
  token,
  sessionId,
  onDirtyChange,
  onSavedEntriesChange,
}: LogReviewPanelProps) {
  const [sourceSelection, setSourceSelection] = useState<LogSourceSelection | null>(null);
  const [previewState, setPreviewState] = useState<PreviewState>(INITIAL_PREVIEW_STATE);
  const [savedState, setSavedState] = useState<SavedState>(INITIAL_SAVED_STATE);
  const [selectedSnapshot, setSelectedSnapshot] = useState<LogSelectedEntries | null>(null);

  const mountedRef = useRef(true);
  const generationRef = useRef(0);
  const sourceRequestSeqRef = useRef(0);
  const previewRequestSeqRef = useRef(0);
  const savedRequestSeqRef = useRef(0);
  const sourceSelectionRef = useRef<LogSourceSelection | null>(null);
  const previewStateRef = useRef<PreviewState>(INITIAL_PREVIEW_STATE);
  const savedStateRef = useRef<SavedState>(INITIAL_SAVED_STATE);
  const selectionSnapshotRef = useRef<LogSelectedEntries | null>(null);
  const latestConfigRef = useRef<{
    sessionId: string;
    minimumLevel: LogLevel;
    proximityWindowMs: number | null;
  }>({
    sessionId,
    minimumLevel: "info",
    proximityWindowMs: null,
  });
  const dirtyRef = useRef(false);
  const onDirtyChangeRef = useRef(onDirtyChange);
  const onSavedEntriesChangeRef = useRef(onSavedEntriesChange);
  onDirtyChangeRef.current = onDirtyChange;
  onSavedEntriesChangeRef.current = onSavedEntriesChange;

  const applySourceSelection = useCallback((next: LogSourceSelection | null) => {
    sourceSelectionRef.current = next;
    setSourceSelection(next);
  }, []);

  const applyPreviewState = useCallback((next: PreviewState) => {
    previewStateRef.current = next;
    setPreviewState(next);
  }, []);

  const applySavedState = useCallback((next: SavedState) => {
    savedStateRef.current = next;
    setSavedState(next);
  }, []);

  const loadSaved = useCallback(
    async (initial: boolean) => {
      const requestToken = token;
      const requestSessionId = sessionId;
      const generation = generationRef.current;
      const seq = ++savedRequestSeqRef.current;
      const current = savedStateRef.current;
      applySavedState({
        ...current,
        loading: initial ? true : current.data === null,
        reloading: !initial || current.data !== null,
        error: null,
      });
      try {
        const data = await openSavedApplicationLogs(requestToken, requestSessionId);
        if (
          !mountedRef.current ||
          generation !== generationRef.current ||
          seq !== savedRequestSeqRef.current
        ) {
          return;
        }
        applySavedState({
          data,
          loading: false,
          reloading: false,
          attempted: true,
          error: null,
        });
      } catch (error) {
        if (
          !mountedRef.current ||
          generation !== generationRef.current ||
          seq !== savedRequestSeqRef.current
        ) {
          return;
        }
        applySavedState({
          ...savedStateRef.current,
          loading: false,
          reloading: false,
          attempted: true,
          error: describeOperationError(
            error,
            "No se pudieron reabrir las entradas guardadas de logs.json.",
          ),
        });
      }
    },
    [applySavedState, sessionId, token],
  );

  useEffect(() => {
    mountedRef.current = true;
    return () => {
      mountedRef.current = false;
      onDirtyChangeRef.current?.(false);
    };
  }, []);

  useEffect(() => {
    generationRef.current += 1;
    sourceRequestSeqRef.current += 1;
    previewRequestSeqRef.current += 1;
    savedRequestSeqRef.current += 1;
    selectionSnapshotRef.current = null;
    setSelectedSnapshot(null);
    latestConfigRef.current = {
      sessionId,
      minimumLevel: "info",
      proximityWindowMs: null,
    };
    applySourceSelection(null);
    applyPreviewState(INITIAL_PREVIEW_STATE);
    applySavedState(INITIAL_SAVED_STATE);
    void loadSaved(true);

    return () => {
      sourceRequestSeqRef.current += 1;
      previewRequestSeqRef.current += 1;
      savedRequestSeqRef.current += 1;
      const currentPreview = previewStateRef.current;
      const currentSelection = sourceSelectionRef.current;
      if (currentPreview.previewId) {
        void discardApplicationLogPreview(
          token,
          sessionId,
          currentPreview.previewId,
        ).catch(() => {
          // La sesión pudo cerrarse o invalidarse durante el desmontaje.
        });
      }
      if (currentSelection?.selectionId) {
        void discardLogSourceSelection(
          token,
          sessionId,
          currentSelection.selectionId,
        ).catch(() => {
          // La sesión pudo cerrarse o invalidarse durante el desmontaje.
        });
      }
    };
  }, [applyPreviewState, applySavedState, applySourceSelection, loadSaved, sessionId, token]);

  const isDirty = useMemo(() => {
    const ids = selectedSnapshot?.entryIds ?? [];
    if (ids.length === 0) return false;
    const saved = savedState.data;
    if (!saved) return true;
    return !selectionMatchesSaved(selectedSnapshot as LogSelectedEntries, saved);
  }, [savedState.data, selectedSnapshot]);
  dirtyRef.current = isDirty;

  useEffect(() => {
    onDirtyChangeRef.current?.(isDirty);
  }, [isDirty]);

  useEffect(() => {
    if (!savedState.attempted) return;
    onSavedEntriesChangeRef.current?.(savedState.data);
  }, [savedState.attempted, savedState.data]);

  const handleSelectionChange = useCallback((selection: LogSelectedEntries) => {
    selectionSnapshotRef.current = selection;
    setSelectedSnapshot(selection);
    latestConfigRef.current = {
      sessionId: selection.sessionId,
      minimumLevel: selection.minimumLevel,
      proximityWindowMs: selection.proximityWindowMs,
    };
  }, []);

  const confirmDiscardSelection = useCallback(() => {
    if (!dirtyRef.current) return true;
    return window.confirm(
      "Hay entradas seleccionadas sin guardar en logs.json. Si continúas se perderá la selección. ¿Quieres continuar?",
    );
  }, []);

  const handleRequestSources = useCallback(async (): Promise<LogSourceSelection | null> => {
    const requestToken = token;
    const requestSessionId = sessionId;
    const generation = generationRef.current;
    const seq = ++sourceRequestSeqRef.current;
    let result: LogSourceSelection | null;
    try {
      result = await chooseLogSources(requestToken, requestSessionId);
    } catch (error) {
      if (
        !mountedRef.current ||
        generation !== generationRef.current ||
        seq !== sourceRequestSeqRef.current
      ) {
        return null;
      }
      throw error;
    }
    if (
      !mountedRef.current ||
      generation !== generationRef.current ||
      seq !== sourceRequestSeqRef.current
    ) {
      if (result) {
        void discardLogSourceSelection(requestToken, requestSessionId, result.selectionId).catch(
          () => {
            // Respuesta obsoleta de una sesión ya cerrada o reemplazada.
          },
        );
      }
      return null;
    }
    if (!result) return null;

    previewRequestSeqRef.current += 1;
    const previousPreviewId = previewStateRef.current.previewId;
    applyPreviewState(INITIAL_PREVIEW_STATE);
    selectionSnapshotRef.current = null;
    setSelectedSnapshot(null);
    if (previousPreviewId) {
      void discardApplicationLogPreview(
        requestToken,
        requestSessionId,
        previousPreviewId,
      ).catch(() => {
        // El backend ya invalidó las vistas previas anteriores al elegir otra selección.
      });
    }
    applySourceSelection(result);
    return result;
  }, [applyPreviewState, applySourceSelection, sessionId, token]);

  const handleRequestPreview = useCallback(
    async (query: LogPreviewQuery): Promise<LogPreview | null | void> => {
      if (query.sessionId !== sessionId) {
        throw new LogsBridgeError("session_mismatch");
      }
      const requestToken = token;
      const requestSessionId = sessionId;
      const generation = generationRef.current;
      const seq = ++previewRequestSeqRef.current;
      let result;
      try {
        result = await previewApplicationLogs(requestToken, query);
      } catch (error) {
        if (
          !mountedRef.current ||
          generation !== generationRef.current ||
          seq !== previewRequestSeqRef.current
        ) {
          return undefined;
        }
        throw error;
      }

      const currentConfig = latestConfigRef.current;
      const currentSourceId = sourceSelectionRef.current?.selectionId ?? null;
      const staleResponse =
        !mountedRef.current ||
        generation !== generationRef.current ||
        seq !== previewRequestSeqRef.current ||
        currentSourceId !== query.selectionId ||
        currentConfig.sessionId !== query.sessionId ||
        currentConfig.minimumLevel !== query.minimumLevel ||
        (currentConfig.proximityWindowMs ?? null) !==
          (query.proximityWindowMs ?? null);
      if (staleResponse) {
        void discardApplicationLogPreview(
          requestToken,
          requestSessionId,
          result.previewId,
        ).catch(() => {
          // La sesión o la vista previa ya no están disponibles.
        });
        return undefined;
      }

      const previousPreviewId = previewStateRef.current.previewId;
      applyPreviewState({ previewId: result.previewId, preview: result.preview });
      if (previousPreviewId && previousPreviewId !== result.previewId) {
        void discardApplicationLogPreview(
          requestToken,
          requestSessionId,
          previousPreviewId,
        ).catch(() => {
          // El backend ya reemplazó la vista previa anterior.
        });
      }
      return result.preview;
    },
    [applyPreviewState, sessionId, token],
  );

  const handleDiscardPreview = useCallback(async (): Promise<boolean> => {
    const requestToken = token;
    const requestSessionId = sessionId;
    const generation = generationRef.current;
    const current = previewStateRef.current;
    previewRequestSeqRef.current += 1;
    if (!current.previewId) {
      applyPreviewState(INITIAL_PREVIEW_STATE);
      selectionSnapshotRef.current = null;
      setSelectedSnapshot(null);
      return true;
    }
    try {
      await discardApplicationLogPreview(
        requestToken,
        requestSessionId,
        current.previewId,
      );
    } catch (error) {
      if (!mountedRef.current || generation !== generationRef.current) return false;
      throw error;
    }
    if (!mountedRef.current || generation !== generationRef.current) return false;
    applyPreviewState(INITIAL_PREVIEW_STATE);
    selectionSnapshotRef.current = null;
    setSelectedSnapshot(null);
    return true;
  }, [applyPreviewState, sessionId, token]);

  const handleDiscardSources = useCallback(async (): Promise<boolean> => {
    const requestToken = token;
    const requestSessionId = sessionId;
    const generation = generationRef.current;
    const current = sourceSelectionRef.current;
    sourceRequestSeqRef.current += 1;
    previewRequestSeqRef.current += 1;
    if (!current) {
      applySourceSelection(null);
      applyPreviewState(INITIAL_PREVIEW_STATE);
      selectionSnapshotRef.current = null;
      setSelectedSnapshot(null);
      return true;
    }
    try {
      await discardLogSourceSelection(
        requestToken,
        requestSessionId,
        current.selectionId,
      );
    } catch (error) {
      if (!mountedRef.current || generation !== generationRef.current) return false;
      throw error;
    }
    if (!mountedRef.current || generation !== generationRef.current) return false;
    applySourceSelection(null);
    applyPreviewState(INITIAL_PREVIEW_STATE);
    selectionSnapshotRef.current = null;
    setSelectedSnapshot(null);
    return true;
  }, [applyPreviewState, applySourceSelection, sessionId, token]);

  const handleSave = useCallback(
    async (selection: LogSelectedEntries): Promise<boolean> => {
      if (selection.sessionId !== sessionId) {
        throw new LogsBridgeError("session_mismatch");
      }
      const currentPreview = previewStateRef.current;
      if (
        !currentPreview.previewId ||
        !currentPreview.preview ||
        selection.previewId !== currentPreview.previewId
      ) {
        throw new LogsBridgeError("preview_not_found");
      }
      if (
        selection.minimumLevel !==
          currentPreview.preview.policy.filters.minimum_level ||
        (selection.proximityWindowMs ?? null) !==
          (currentPreview.preview.policy.proximity_window_ms ?? null)
      ) {
        throw new LogsBridgeError("preview_not_found");
      }
      if (selection.entryIds.length === 0) {
        throw new LogsBridgeError("empty_entry_selection");
      }
      const availableIds = new Set(
        currentPreview.preview.entries.map((entry) => entry.entry_id),
      );
      const seen = new Set<string>();
      for (const entryId of selection.entryIds) {
        if (seen.has(entryId)) {
          throw new LogsBridgeError("duplicate_entry_selection");
        }
        if (!availableIds.has(entryId)) {
          throw new LogsBridgeError("invalid_entry_selection");
        }
        seen.add(entryId);
      }

      const saved = savedStateRef.current;
      if (saved.data) {
        if (!selectionMatchesSaved(selection, saved.data)) {
          const confirmed = window.confirm(
            "Ya hay entradas guardadas en logs.json. Si guardas esta selección, las entradas guardadas actuales se reemplazarán. ¿Quieres continuar?",
          );
          if (!confirmed) return false;
        }
      } else if (saved.error || !saved.attempted) {
        const confirmed = window.confirm(
          "No se pudo comprobar si logs.json ya contiene entradas guardadas. Si guardas esta selección podrían reemplazarse. ¿Quieres continuar?",
        );
        if (!confirmed) return false;
      }

      const requestToken = token;
      const requestSessionId = sessionId;
      const generation = generationRef.current;
      const previewId = currentPreview.previewId;
      let result: SavedApplicationLogs;
      try {
        result = await saveApplicationLogEntries(
          requestToken,
          requestSessionId,
          previewId,
          selection.entryIds,
        );
      } catch (error) {
        if (!mountedRef.current || generation !== generationRef.current) return false;
        throw error;
      }
      if (!mountedRef.current || generation !== generationRef.current) return false;
      applySavedState({
        data: result,
        loading: false,
        reloading: false,
        attempted: true,
        error: null,
      });
      return true;
    },
    [applySavedState, sessionId, token],
  );

  const handleReloadSaved = useCallback(() => {
    const current = savedStateRef.current;
    if (current.loading || current.reloading) return;
    void loadSaved(false);
  }, [loadSaved]);

  return (
    <>
      <SavedLogEntries
        saved={savedState.data}
        loading={savedState.loading}
        reloading={savedState.reloading}
        attempted={savedState.attempted}
        error={savedState.error}
        onReload={handleReloadSaved}
      />
      <LogPreviewReview
        sessionId={sessionId}
        preview={previewState.preview}
        previewId={previewState.previewId}
        sourceSelection={sourceSelection}
        onRequestSources={handleRequestSources}
        onRequestPreview={handleRequestPreview}
        onDiscardSources={handleDiscardSources}
        onDiscardPreview={handleDiscardPreview}
        confirmDiscardSelection={confirmDiscardSelection}
        onSelectionChange={handleSelectionChange}
        onAttachEntries={handleSave}
        attachActionLabel="Guardar selección"
        attachSuccessMessage={(count) =>
          `${count} ${
            count === 1 ? "entrada guardada" : "entradas guardadas"
          } en logs.json.`
        }
      />
    </>
  );
}
