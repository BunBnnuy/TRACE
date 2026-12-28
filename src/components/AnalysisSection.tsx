import { useCallback, useEffect, useRef, useState } from "react";
import { AnalysisPreview } from "../features/analysis";
import {
  ANALYSIS_ERROR_MESSAGES,
  describeAnalysisError,
  type AnalysisPreviewData,
  type AnalysisProvider,
  type AnalysisRequest,
  type AnalysisResponseInput,
} from "../features/analysis";
import {
  cancelAnalysis,
  getAnalysisProviders,
  openAnalysisPackage,
  prepareAnalysisPreview,
  runAnalysis,
  saveAnalysisReport,
  type AnalysisPackageCatalogs,
  type AnalysisReportInfo,
  type PublishedAnalysisReport,
} from "../lib/analysis";

interface AnalysisSectionProps {
  token: string;
  sessionId: string;
}

function abortError(): Error {
  try {
    return new DOMException("Operación cancelada.", "AbortError");
  } catch {
    const error = new Error("Operación cancelada.");
    error.name = "AbortError";
    return error;
  }
}

/**
 * Sección de análisis de un paquete exportado. Solo conoce tokens opacos y
 * catálogos validados; ninguna ruta cruza la frontera con el backend.
 */
export function AnalysisSection({ token, sessionId }: AnalysisSectionProps) {
  const [catalogs, setCatalogs] = useState<AnalysisPackageCatalogs | null>(null);
  const [providers, setProviders] = useState<AnalysisProvider[]>([]);
  const [loading, setLoading] = useState(true);
  const [loadError, setLoadError] = useState<string | null>(null);
  const [reportInfo, setReportInfo] = useState<AnalysisReportInfo | null>(null);
  const [published, setPublished] = useState<PublishedAnalysisReport | null>(null);
  const [savingReport, setSavingReport] = useState(false);
  const [saveError, setSaveError] = useState<string | null>(null);
  const mountedRef = useRef(true);

  useEffect(() => {
    mountedRef.current = true;
    return () => {
      mountedRef.current = false;
      // Al desmontar la sección (cambio de sesión o vista) se cancela el trabajo.
      void cancelAnalysis(token);
    };
  }, [token]);

  useEffect(() => {
    let cancelled = false;
    setLoading(true);
    setLoadError(null);
    setCatalogs(null);
    setProviders([]);
    setReportInfo(null);
    setPublished(null);
    setSaveError(null);
    void Promise.all([openAnalysisPackage(token, sessionId), getAnalysisProviders()])
      .then(([nextCatalogs, nextProviders]) => {
        if (cancelled || !mountedRef.current) return;
        setCatalogs(nextCatalogs);
        setProviders(nextProviders);
        setLoading(false);
      })
      .catch((error: unknown) => {
        if (cancelled || !mountedRef.current) return;
        setLoadError(
          describeAnalysisError(
            error,
            "No se pudo preparar el análisis del paquete exportado. Inténtalo de nuevo.",
          ),
        );
        setLoading(false);
      });
    return () => {
      cancelled = true;
    };
  }, [token, sessionId]);

  const handlePreparePreview = useCallback(
    async (request: AnalysisRequest, options: { signal: AbortSignal }) => {
      if (options.signal.aborted) throw abortError();
      setReportInfo(null);
      setPublished(null);
      setSaveError(null);
      try {
        const preview = await prepareAnalysisPreview(token, sessionId, request);
        if (options.signal.aborted) throw abortError();
        return preview as AnalysisPreviewData;
      } catch (error) {
        if (options.signal.aborted) throw abortError();
        throw error;
      }
    },
    [token, sessionId],
  );

  const handleRunAnalysis = useCallback(
    async (
      submission: Parameters<typeof runAnalysis>[1],
      options: { signal: AbortSignal },
    ): Promise<AnalysisResponseInput> => {
      setReportInfo(null);
      setPublished(null);
      setSaveError(null);
      try {
        const result = await runAnalysis(token, submission, options.signal);
        if (!mountedRef.current) throw abortError();
        setReportInfo(result.report);
        return result.response as AnalysisResponseInput;
      } catch (error) {
        if (error instanceof Error && error.name === "AbortError") throw error;
        throw error;
      }
    },
    [token],
  );

  const handleSaveReport = useCallback(async () => {
    if (savingReport || !reportInfo?.available || published) return;
    setSavingReport(true);
    setSaveError(null);
    try {
      const result = await saveAnalysisReport(token);
      if (!mountedRef.current) return;
      setPublished(result);
    } catch (error) {
      if (!mountedRef.current) return;
      setSaveError(
        describeAnalysisError(error, ANALYSIS_ERROR_MESSAGES.analysis_task_failed),
      );
    } finally {
      if (mountedRef.current) setSavingReport(false);
    }
  }, [published, reportInfo, savingReport, token]);

  return (
    <section
      className="card analysis-section"
      aria-labelledby="analysis-section-title"
      data-role="analysis-section"
    >
      <div className="panel-heading">
        <h2 id="analysis-section-title">Análisis con IA del incidente exportado</h2>
        <span className="pill pill--soon">Procesamiento externo · Claude Code</span>
      </div>
      {loading ? (
        <p className="analysis-section__status" role="status" data-role="analysis-loading">
          Abriendo el paquete exportado y comprobando el ejecutable de Claude Code.
        </p>
      ) : null}
      {loadError ? (
        <div className="capture-alert" role="alert" data-role="analysis-load-error">
          {loadError}
        </div>
      ) : null}
      {catalogs && !loadError ? (
        <>
          <AnalysisPreview
            sessionId={catalogs.sessionId}
            screenshots={catalogs.screenshots}
            logEntries={catalogs.logEntries}
            providers={providers}
            onPreparePreview={handlePreparePreview}
            onRunAnalysis={handleRunAnalysis}
            heading="Análisis del paquete exportado"
            className="analysis-section__preview"
          />

          {reportInfo?.available ? (
            <section
              className="analysis-section__report"
              aria-labelledby="analysis-section-report-title"
              data-role="analysis-report"
            >
              <h3 id="analysis-section-report-title">Informe del análisis</h3>
              <p>
                El informe se generó con <code>trace-report</code> a partir de la respuesta
                validada. Se guarda solo si lo pides explícitamente, en una carpeta nueva junto
                al paquete exportado, sin modificar el paquete original.
              </p>
              {published ? (
                <div
                  className="analysis-section__report-saved"
                  role="status"
                  data-role="analysis-report-saved"
                >
                  <p>
                    Informe guardado en la carpeta{' '}
                    <code>{published.directory_name}</code>:{' '}
                    <code>{published.markdown_file_name}</code> y{' '}
                    <code>{published.json_file_name}</code>.
                  </p>
                </div>
              ) : (
                <div className="analysis-section__report-actions">
                  <button
                    type="button"
                    className="button button--primary"
                    onClick={() => {
                      void handleSaveReport();
                    }}
                    disabled={savingReport}
                    aria-busy={savingReport}
                    data-action="save-analysis-report"
                  >
                    {savingReport
                      ? "Guardando informe."
                      : "Guardar informe junto al paquete"}
                  </button>
                  <p className="analysis-section__report-note">
                    El informe contiene <code>{reportInfo.markdown_file_name}</code> y{' '}
                    <code>{reportInfo.json_file_name}</code>. No se guardará nada hasta pulsar
                    esta acción.
                  </p>
                </div>
              )}
              {saveError ? (
                <div
                  className="capture-alert"
                  role="alert"
                  data-role="analysis-report-error"
                >
                  {saveError}
                </div>
              ) : null}
            </section>
          ) : null}
        </>
      ) : null}
    </section>
  );
}
