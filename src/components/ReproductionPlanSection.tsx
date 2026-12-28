import { useCallback, useEffect, useId, useRef, useState } from "react";
import {
  ReproductionPlanPreview,
  describeReproductionError,
  reproductionSelectionKey,
  type PublishedReproductionPlan,
  type ReproductionPlanPayload,
  type ReproductionSelection,
} from "../features/reproduction-plan";
import { openReproductionPlan, saveReproductionPlan } from "../lib/reproduction";

interface ReproductionPlanSectionProps {
  /** Token opaco del paquete recién exportado; nunca una ruta. */
  token: string;
  /** Sesión abierta a la que debe pertenecer el paquete. */
  sessionId: string;
  /** Selección vigente de la exportación (IDs de capturas y logs). */
  selection: ReproductionSelection;
}

type LoadState =
  | { kind: "loading" }
  | { kind: "ready"; payload: ReproductionPlanPayload }
  | { kind: "error"; message: string };

const DEFAULT_LOAD_ERROR =
  "No se pudo consultar el plan de reproducción del paquete exportado. Inténtalo de nuevo.";
const DEFAULT_SAVE_ERROR =
  "No se pudo guardar el plan de reproducción junto al paquete. Inténtalo de nuevo.";

/**
 * Sección Tauri del plan de reproducción. Solo conoce el token opaco del
 * paquete exportado, la sesión y la selección vigente; las rutas se resuelven
 * exclusivamente en el backend. Al desmontar o cambiar de token se ignoran las
 * respuestas tardías para no mezclar sesiones.
 */
export function ReproductionPlanSection({
  token,
  sessionId,
  selection,
}: ReproductionPlanSectionProps) {
  const headingId = useId();
  const selectionKey = reproductionSelectionKey(selection);
  const [loadState, setLoadState] = useState<LoadState>({ kind: "loading" });
  const [saving, setSaving] = useState(false);
  const [saved, setSaved] = useState<PublishedReproductionPlan | null>(null);
  const [saveError, setSaveError] = useState<string | null>(null);
  const mountedRef = useRef(true);
  const requestIdRef = useRef(0);
  const saveInFlightRef = useRef(false);

  useEffect(() => {
    mountedRef.current = true;
    return () => {
      mountedRef.current = false;
      requestIdRef.current += 1;
    };
  }, []);

  useEffect(() => {
    const requestId = ++requestIdRef.current;
    saveInFlightRef.current = false;
    setLoadState({ kind: "loading" });
    setSaving(false);
    setSaved(null);
    setSaveError(null);
    void openReproductionPlan(token, sessionId, selection)
      .then((payload) => {
        if (!mountedRef.current || requestId !== requestIdRef.current) return;
        setLoadState({ kind: "ready", payload });
      })
      .catch((error: unknown) => {
        if (!mountedRef.current || requestId !== requestIdRef.current) return;
        setLoadState({
          kind: "error",
          message: describeReproductionError(error, DEFAULT_LOAD_ERROR),
        });
      });
    return () => {
      if (requestIdRef.current === requestId) {
        requestIdRef.current += 1;
      }
    };
    // La firma de selección evita repetir la consulta por cambios de identidad.
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [token, sessionId, selectionKey]);

  const handleSave = useCallback(async () => {
    if (saving || saved || loadState.kind !== "ready" || saveInFlightRef.current) return;
    const requestId = requestIdRef.current;
    saveInFlightRef.current = true;
    setSaving(true);
    setSaveError(null);
    try {
      const result = await saveReproductionPlan(token, sessionId, selection);
      if (!mountedRef.current || requestId !== requestIdRef.current) return;
      setSaved(result);
    } catch (error) {
      if (!mountedRef.current || requestId !== requestIdRef.current) return;
      setSaveError(describeReproductionError(error, DEFAULT_SAVE_ERROR));
    } finally {
      if (mountedRef.current && requestId === requestIdRef.current) {
        saveInFlightRef.current = false;
        setSaving(false);
      }
    }
  }, [loadState.kind, saved, saving, selection, sessionId, token]);

  if (loadState.kind === "ready") {
    return (
      <ReproductionPlanPreview
        payload={loadState.payload}
        heading="Plan de reproducción del incidente"
        className="repro-section"
        saving={saving}
        saved={saved}
        saveError={saveError}
        onSave={handleSave}
      />
    );
  }

  return (
    <section
      className="card repro-section"
      aria-labelledby={headingId}
      aria-busy={loadState.kind === "loading"}
      data-role="reproduction-section"
    >
      <div className="panel-heading">
        <h2 id={headingId}>Plan de reproducción del incidente</h2>
        <span className="pill pill--soon">Solo declarativo · sin ejecución</span>
      </div>
      <p className="repro-section__lead">
        Se consulta con <code>trace-repro</code> el paquete recién exportado. No ejecuta JUMP
        ni acciones del escritorio y no declara compatibilidad automática con JUMP.
      </p>
      {loadState.kind === "loading" ? (
        <p
          className="repro-section__status"
          role="status"
          aria-live="polite"
          data-role="repro-loading"
        >
          Validando integridad, selección vigente y plan de reproducción…
        </p>
      ) : (
        <div className="capture-alert" role="alert" data-role="repro-load-error">
          {loadState.message}
        </div>
      )}
    </section>
  );
}
