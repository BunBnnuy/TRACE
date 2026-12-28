import { useId, useMemo, type Ref } from "react";
import { AnalysisEvidenceDetail, type EvidenceNavigationMarker } from "./AnalysisEvidenceDetail";
import type {
  AnalysisProvider,
  EvidenceIndexEntry,
  ModelInputContext,
  ModelResponse,
} from "./contract";
import {
  EVIDENCE_KIND_LABELS,
  FINDING_KIND_HELP,
  FINDING_KIND_LABELS,
} from "./format";
import { IconCheck, IconQuote } from "./icons";

interface AnalysisResultsProps {
  response: ModelResponse;
  provider: AnalysisProvider;
  context: ModelInputContext;
  activeEvidence: EvidenceIndexEntry | null;
  navigation: EvidenceNavigationMarker | null;
  detailRef: Ref<HTMLElement>;
  onNavigateCitation: (evidenceId: string, findingIndex: number, citationIndex: number) => void;
}

/** Resultados ya validados con citas navegables hacia la evidencia del contexto. */
export function AnalysisResults({
  response,
  provider,
  context,
  activeEvidence,
  navigation,
  detailRef,
  onNavigateCitation,
}: AnalysisResultsProps) {
  const headingId = useId();
  const summaryTitleId = useId();
  const findingsTitleId = useId();
  const limitationsTitleId = useId();
  const evidenceTitleId = useId();

  const evidenceById = useMemo(
    () => new Map(context.evidence_index.map((entry) => [entry.evidence_id, entry])),
    [context.evidence_index],
  );

  return (
    <section className="trace-analysis__card trace-analysis__results" aria-labelledby={headingId}>
      <header className="trace-analysis__section-head">
        <div>
          <p className="trace-analysis__eyebrow">Resultado validado</p>
          <h3 id={headingId} className="trace-analysis__section-title">
            Resultados del análisis
          </h3>
          <p className="trace-analysis__section-lead">
            Esquema, límites y citas comprobados contra el catálogo exacto de esta vista
            previa. Selecciona una cita para revisar su evidencia.
          </p>
        </div>
        <div className="trace-analysis__chip-row">
          <span className="trace-analysis__chip trace-analysis__chip--ok">
            <IconCheck size={13} />
            Citas validadas
          </span>
          <span className="trace-analysis__chip">Proveedor: {provider.name}</span>
        </div>
      </header>

      <div className="trace-analysis__results-grid">
        <div className="trace-analysis__results-main">
          <section className="trace-analysis__result-block" aria-labelledby={summaryTitleId}>
            <h4 id={summaryTitleId} className="trace-analysis__result-title">
              Resumen
            </h4>
            <p className="trace-analysis__summary-text">{response.summary}</p>
          </section>

          <section className="trace-analysis__result-block" aria-labelledby={findingsTitleId}>
            <h4 id={findingsTitleId} className="trace-analysis__result-title">
              Hallazgos{" "}
              <span className="trace-analysis__count-badge">{response.findings.length}</span>
            </h4>
            <ol className="trace-analysis__findings">
              {response.findings.map((finding, findingIndex) => (
                <li
                  key={`${findingIndex}-${finding.kind}`}
                  className="trace-analysis__finding"
                  data-finding-index={findingIndex}
                  data-finding-kind={finding.kind}
                >
                  <div className="trace-analysis__finding-head">
                    <span
                      className={`trace-analysis__kind trace-analysis__kind--${finding.kind}`}
                    >
                      {FINDING_KIND_LABELS[finding.kind]}
                    </span>
                    <span className="trace-analysis__finding-number">
                      Hallazgo {findingIndex + 1}
                    </span>
                  </div>
                  <p className="trace-analysis__finding-statement">{finding.statement}</p>
                  <p className="trace-analysis__finding-help">
                    {FINDING_KIND_HELP[finding.kind]}
                  </p>
                  <div
                    className="trace-analysis__citations"
                    role="group"
                    aria-label={`Citas del hallazgo ${findingIndex + 1}`}
                  >
                    <span className="trace-analysis__citations-label">
                      <IconQuote size={13} />
                      Citas:
                    </span>
                    {finding.evidence_ids.map((evidenceId, citationIndex) => {
                      const entry = evidenceById.get(evidenceId);
                      if (!entry) return null;
                      const active = activeEvidence?.evidence_id === evidenceId;
                      return (
                        <button
                          key={evidenceId}
                          type="button"
                          className={`trace-analysis__citation${
                            active ? " trace-analysis__citation--active" : ""
                          }`}
                          data-evidence-id={evidenceId}
                          aria-pressed={active}
                          onClick={() =>
                            onNavigateCitation(evidenceId, findingIndex, citationIndex)
                          }
                        >
                          <span className="trace-analysis__citation-id">{evidenceId}</span>
                          <span className="trace-analysis__citation-kind">
                            {EVIDENCE_KIND_LABELS[entry.kind]}
                          </span>
                        </button>
                      );
                    })}
                  </div>
                </li>
              ))}
            </ol>
          </section>

          <section className="trace-analysis__result-block" aria-labelledby={limitationsTitleId}>
            <h4 id={limitationsTitleId} className="trace-analysis__result-title">
              Limitaciones declaradas{" "}
              <span className="trace-analysis__count-badge">{response.limitations.length}</span>
            </h4>
            {response.limitations.length === 0 ? (
              <p className="trace-analysis__detail-empty">
                El resultado no declara limitaciones adicionales.
              </p>
            ) : (
              <ul className="trace-analysis__limitations">
                {response.limitations.map((limitation, index) => (
                  <li key={index}>{limitation}</li>
                ))}
              </ul>
            )}
          </section>
        </div>

        <aside className="trace-analysis__evidence-panel" aria-labelledby={evidenceTitleId}>
          <div className="trace-analysis__evidence-panel-head">
            <p className="trace-analysis__detail-eyebrow">Navegación de citas</p>
            <h4 id={evidenceTitleId} className="trace-analysis__evidence-panel-title">
              Evidencia citada
            </h4>
          </div>
          {activeEvidence ? (
            <AnalysisEvidenceDetail
              evidence={activeEvidence}
              context={context}
              navigation={navigation}
              detailRef={detailRef}
            />
          ) : (
            <p className="trace-analysis__evidence-placeholder">
              Selecciona una cita de los hallazgos para abrir aquí su evidencia verificada,
              su referencia de origen y los textos no confiables asociados.
            </p>
          )}
        </aside>
      </div>
    </section>
  );
}
