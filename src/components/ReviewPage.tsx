import { useCallback, useEffect, useMemo, useState } from "react";
import {
  SessionReview,
  type PersistReviewHandler,
  type ScreenshotImageLoader,
  type SessionReviewDraft,
} from "../features/review";
import { reproductionSelectionKey } from "../features/reproduction-plan";
import {
  copyIncidentExportSelection,
  type IncidentExportResult,
  type IncidentExportSelection,
} from "../features/incident-export";
import type { SavedApplicationLogs } from "../features/logs";
import type { OpenedReviewBundle } from "../lib/review";
import { IconAlert, IconCheck, IconFolder, IconRefresh, IconShield } from "./Icons";
import { AnalysisSection } from "./AnalysisSection";
import { IncidentExportSection } from "./IncidentExportSection";
import { LogReviewPanel } from "./LogReviewPanel";
import { ReproductionPlanSection } from "./ReproductionPlanSection";

interface ExportedIncidentContext {
  token: string;
  bundleToken: string;
  sessionId: string;
  selection: IncidentExportSelection;
  selectionKey: string;
}

const EMPTY_EXPORT_SELECTION: IncidentExportSelection = {
  selectedScreenshots: [],
  selectedLogEntries: [],
  privacyRegions: [],
  privacyStateKey: "",
};

interface ReviewPageProps {
  bundle: OpenedReviewBundle | null;
  savedReview: SessionReviewDraft | null;
  isOpening: boolean;
  errorMessage: string | null;
  onOpenLocal: () => void;
  onDirtyChange: (isDirty: boolean) => void;
  hasPendingReviewChanges?: boolean;
  loadScreenshot: ScreenshotImageLoader;
  onPersistReview: PersistReviewHandler;
}

export function ReviewPage({
  bundle,
  savedReview,
  isOpening,
  errorMessage,
  onOpenLocal,
  onDirtyChange,
  hasPendingReviewChanges = false,
  loadScreenshot,
  onPersistReview,
}: ReviewPageProps) {
  const [sessionDirty, setSessionDirty] = useState(false);
  const [logsDirty, setLogsDirty] = useState(false);
  const [savedLogs, setSavedLogs] = useState<SavedApplicationLogs | null>(null);
  const [exportedIncident, setExportedIncident] = useState<ExportedIncidentContext | null>(
    null,
  );
  const [currentSelection, setCurrentSelection] =
    useState<IncidentExportSelection>(EMPTY_EXPORT_SELECTION);
  const currentSelectionKey = useMemo(
    () => reproductionSelectionKey(currentSelection),
    [currentSelection],
  );
  const activeExport =
    bundle &&
    exportedIncident &&
    exportedIncident.bundleToken === bundle.token &&
    exportedIncident.sessionId === bundle.sessionId &&
    exportedIncident.selectionKey === currentSelectionKey
      ? exportedIncident
      : null;
  const combinedDirty = sessionDirty || logsDirty;

  useEffect(() => {
    setSessionDirty(false);
    setLogsDirty(false);
    setSavedLogs(null);
    setExportedIncident(null);
    setCurrentSelection(EMPTY_EXPORT_SELECTION);
  }, [bundle?.token]);

  const handleSelectionChange = useCallback((selection: IncidentExportSelection) => {
    setCurrentSelection(copyIncidentExportSelection(selection));
  }, []);

  const handleExported = useCallback(
    (result: IncidentExportResult, selection: IncidentExportSelection) => {
      if (!bundle || result.session_id !== bundle.sessionId) return;
      const copiedSelection = copyIncidentExportSelection(selection);
      setExportedIncident({
        token: result.package_token,
        bundleToken: bundle.token,
        sessionId: result.session_id,
        selection: copiedSelection,
        selectionKey: reproductionSelectionKey(copiedSelection),
      });
    },
    [bundle],
  );

  useEffect(() => {
    onDirtyChange(combinedDirty);
  }, [combinedDirty, onDirtyChange]);

  return (
    <main className="content review-page">
      <section className="hero review-page__hero" aria-labelledby="review-page-title">
        <p className="eyebrow">Revisión local de evidencia</p>
        <h1 id="review-page-title">Revisa un paquete TRACE sin modificarlo</h1>
        <p className="hero__lead">
          Abre con el selector nativo una carpeta local exportada por TRACE (v0.2 o v0.3 con
          UIA). Las capturas se cargan por ID validado con verificación de integridad y tus
          notas, marcas de bug, esperado y observado se guardan aparte en review.json.
        </p>
      </section>

      {errorMessage ? (
        <div className="capture-alert review-page__alert" role="alert">
          <IconAlert size={15} />
          <span>{errorMessage}</span>
        </div>
      ) : null}

      <section className="card review-open-card" aria-labelledby="review-open-title">
        <div className="panel-heading">
          <h2 id="review-open-title">
            {bundle ? "Paquete abierto" : "Abrir paquete local"}
          </h2>
          <span className={`pill ${bundle ? "pill--ready" : "pill--soon"}`}>
            {bundle ? `Contrato v${bundle.contractVersion}` : "v0.2 / v0.3"}
          </span>
        </div>
        {bundle ? (
          <p className="review-bundle-meta">
            <span>
              Paquete: <strong>{bundle.bundleName}</strong>
            </span>
            <span>
              Sesión: <code>{bundle.sessionId}</code>
            </span>
            <span>Solo lectura sobre los archivos originales</span>
          </p>
        ) : (
          <p className="capture-card__lead">
            El selector nativo elige la carpeta del bundle (la que contiene session.json). La
            interfaz nunca envía rutas de archivo al motor nativo.
          </p>
        )}
        <div className="review-open-actions">
          <button
            type="button"
            className="button button--primary"
            onClick={onOpenLocal}
            disabled={isOpening}
            aria-busy={isOpening}
          >
            {isOpening ? (
              <IconRefresh size={15} className="icon-spin" />
            ) : (
              <IconFolder size={15} />
            )}
            <span>
              {isOpening
                ? "Abriendo paquete…"
                : bundle
                  ? "Abrir otro paquete local"
                  : "Abrir paquete local"}
            </span>
          </button>
          <span className="review-open-note">
            <IconShield size={13} />
            <span>
              Originales intactos · sin rutas arbitrarias · sin enlaces ni reparse ·
              límites de tamaño y SHA-256 por captura
            </span>
          </span>
        </div>
      </section>

      {bundle ? (
        <>
          <SessionReview
            key={bundle.token}
            session={bundle.session}
            initialReview={savedReview}
            loadScreenshot={loadScreenshot}
            onPersistReview={onPersistReview}
            onDirtyChange={setSessionDirty}
            heading="Revisión de sesión"
          />
          <LogReviewPanel
            key={`logs-${bundle.token}`}
            token={bundle.token}
            sessionId={bundle.sessionId}
            onDirtyChange={setLogsDirty}
            onSavedEntriesChange={setSavedLogs}
          />
          <IncidentExportSection
            key={`incident-${bundle.token}`}
            token={bundle.token}
            session={bundle.session}
            savedReview={savedReview}
            savedLogs={savedLogs}
            hasPendingReviewChanges={hasPendingReviewChanges || combinedDirty}
            onSelectionChange={handleSelectionChange}
            onExported={handleExported}
          />
          {activeExport ? (
            <>
              <AnalysisSection
                key={`analysis-${activeExport.token}`}
                token={activeExport.token}
                sessionId={bundle.sessionId}
              />
              <ReproductionPlanSection
                key={`repro-${activeExport.token}`}
                token={activeExport.token}
                sessionId={bundle.sessionId}
                selection={activeExport.selection}
              />
            </>
          ) : exportedIncident &&
            exportedIncident.bundleToken === bundle.token &&
            exportedIncident.sessionId === bundle.sessionId ? (
            <section
              className="card repro-section repro-section--stale"
              role="status"
              aria-live="polite"
              data-role="reproduction-stale-selection"
            >
              <h2>Plan de reproducción pendiente de exportación</h2>
              <p className="repro-section__lead">
                La selección de capturas o logs cambió, o se editaron las regiones sensibles,
                después de la última exportación. El plan y el análisis anteriores ya no se
                muestran; exporta de nuevo el incidente para consultar y guardar el plan de la
                selección vigente.
              </p>
            </section>
          ) : null}
        </>
      ) : (
        <section className="review-feature-grid" aria-label="Capacidades de la revisión local">
          <article className="card review-feature">
            <span className="review-feature__icon">
              <IconCheck size={15} />
            </span>
            <h3>Contratos reales v0.2 y v0.3</h3>
            <p>
              El backend valida session.json con trace-evidence antes de mostrarlo. Los
              eventos UIA muestran control, estado y rectángulo, o su degradación explícita.
            </p>
          </article>
          <article className="card review-feature">
            <span className="review-feature__icon">
              <IconShield size={15} />
            </span>
            <h3>Capturas por ID verificadas</h3>
            <p>
              Cada imagen se resuelve desde el catálogo validado, con límites de tamaño y
              dimensiones, sin enlaces, y comprobando su SHA-256.
            </p>
          </article>
          <article className="card review-feature">
            <span className="review-feature__icon">
              <IconFolder size={15} />
            </span>
            <h3>Revisión persistente separada</h3>
            <p>
              Esperado, observado, notas y marcas de bug se guardan en review.json mediante
              escritura atómica; session.json, session.md y los PNG no se alteran.
            </p>
          </article>
        </section>
      )}
    </main>
  );
}
