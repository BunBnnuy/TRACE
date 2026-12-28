import { useId } from "react";
import type { LogPreview, Uncertainty } from "./contract";
import {
  OMISSION_REASON_LABELS,
  SOURCE_FORMAT_LABELS,
  UNCERTAINTY_KIND_LABELS,
  describeUncertainty,
  formatBytes,
} from "./format";

function uncertaintyReferences(uncertainty: Uncertainty): string {
  const references: string[] = [];
  if (uncertainty.entry_id) references.push(`Entrada ${uncertainty.entry_id}`);
  if (uncertainty.source_id) references.push(`Fuente ${uncertainty.source_id}`);
  if (uncertainty.line !== undefined) references.push(`Línea ${uncertainty.line}`);
  return references.length > 0 ? references.join(" · ") : "Alcance global";
}

export function LogPreviewDiagnostics({ preview }: { preview: LogPreview }) {
  const sourcesTitleId = useId();
  const omissionsTitleId = useId();
  const uncertaintiesTitleId = useId();

  return (
    <div className="trace-logs-review__diagnostics">
      <section
        className="trace-logs-review__card trace-logs-review__diagnostic-card"
        aria-labelledby={sourcesTitleId}
      >
        <div className="trace-logs-review__card-head">
          <div>
            <h3 id={sourcesTitleId} className="trace-logs-review__card-title">
              Fuentes
            </h3>
            <p className="trace-logs-review__card-lead">
              Solo identificadores opacos asignados por posición de selección; nunca rutas ni
              nombres de archivo.
            </p>
          </div>
          <span className="trace-logs-review__chip">{preview.sources.length} fuentes</span>
        </div>

        {preview.sources.length === 0 ? (
          <p className="trace-logs-review__empty-line">No hay fuentes registradas.</p>
        ) : (
          <div className="trace-logs-review__table-wrap">
            <table className="trace-logs-review__table">
              <caption className="trace-logs-review__sr-only">
                Resumen de fuentes seleccionadas en la vista previa
              </caption>
              <thead>
                <tr>
                  <th scope="col">Fuente</th>
                  <th scope="col">Formato</th>
                  <th scope="col">Estado</th>
                  <th scope="col">Bytes leídos / procesados</th>
                  <th scope="col">Entradas</th>
                  <th scope="col">Líneas omitidas</th>
                </tr>
              </thead>
              <tbody>
                {preview.sources.map((source) => (
                  <tr key={source.source_id}>
                    <th scope="row" className="trace-logs-review__mono">
                      {source.source_id}
                    </th>
                    <td>{source.format ? SOURCE_FORMAT_LABELS[source.format] : "No reconocido"}</td>
                    <td>
                      {source.status.state === "processed" ? (
                        <div className="trace-logs-review__status-cell">
                          <span className="trace-logs-review__badge trace-logs-review__badge--success">
                            Procesada
                          </span>
                          {source.status.truncated ? (
                            <>
                              <span className="trace-logs-review__badge trace-logs-review__badge--warning">
                                Truncada
                              </span>
                              {source.status.unexamined_bytes !== undefined ? (
                                <span className="trace-logs-review__cell-note">
                                  {formatBytes(source.status.unexamined_bytes)} sin examinar
                                </span>
                              ) : null}
                            </>
                          ) : null}
                        </div>
                      ) : (
                        <div className="trace-logs-review__status-cell">
                          <span className="trace-logs-review__badge trace-logs-review__badge--warning">
                            Omitida
                          </span>
                          <span className="trace-logs-review__cell-note">
                            {OMISSION_REASON_LABELS[source.status.reason]}
                          </span>
                        </div>
                      )}
                    </td>
                    <td className="trace-logs-review__mono">
                      {formatBytes(source.bytes_read)} / {formatBytes(source.bytes_processed)}
                    </td>
                    <td>{source.entries_included}</td>
                    <td>{source.lines_omitted}</td>
                  </tr>
                ))}
              </tbody>
            </table>
          </div>
        )}
      </section>

      <section
        className="trace-logs-review__card trace-logs-review__diagnostic-card"
        aria-labelledby={omissionsTitleId}
      >
        <div className="trace-logs-review__card-head">
          <div>
            <h3 id={omissionsTitleId} className="trace-logs-review__card-title">
              Omisiones
            </h3>
            <p className="trace-logs-review__card-lead">
              Conteos exactos por motivo y detalles acotados; nunca se muestra el texto de las
              líneas omitidas.
            </p>
          </div>
          <span className="trace-logs-review__chip">
            {preview.omissions.total} en total
          </span>
        </div>

        {preview.omissions.by_reason.length === 0 ? (
          <p className="trace-logs-review__empty-line">Sin omisiones registradas.</p>
        ) : (
          <ul className="trace-logs-review__reason-list">
            {preview.omissions.by_reason.map((item) => (
              <li key={item.reason} className="trace-logs-review__reason-item">
                <span>{OMISSION_REASON_LABELS[item.reason]}</span>
                <span className="trace-logs-review__reason-count trace-logs-review__mono">
                  {item.count}
                </span>
              </li>
            ))}
          </ul>
        )}

        {preview.omissions.details_truncated ? (
          <p className="trace-logs-review__inline-warning" role="note">
            La lista de detalles está truncada: se conservan los primeros{" "}
            {preview.omissions.details.length} registros; los conteos totales son exactos.
          </p>
        ) : null}

        {preview.omissions.details.length > 0 ? (
          <div className="trace-logs-review__detail-block">
            <h4 className="trace-logs-review__subheading">
              Detalles conservados ({preview.omissions.details.length})
            </h4>
            <ul className="trace-logs-review__detail-list">
              {preview.omissions.details.map((detail, index) => (
                <li
                  key={`${detail.source_id}-${detail.line ?? "fuente"}-${detail.reason}-${index}`}
                  className="trace-logs-review__detail-item"
                >
                  <span className="trace-logs-review__mono">{detail.source_id}</span>
                  <span>
                    {detail.line !== undefined ? `Línea ${detail.line}` : "Omisión de fuente"}
                  </span>
                  <span>{OMISSION_REASON_LABELS[detail.reason]}</span>
                </li>
              ))}
            </ul>
          </div>
        ) : null}
      </section>

      <section
        className="trace-logs-review__card trace-logs-review__diagnostic-card trace-logs-review__diagnostic-card--wide"
        aria-labelledby={uncertaintiesTitleId}
      >
        <div className="trace-logs-review__card-head">
          <div>
            <h3 id={uncertaintiesTitleId} className="trace-logs-review__card-title">
              Incertidumbres
            </h3>
            <p className="trace-logs-review__card-lead">
              Truncamientos, límites y normalizaciones que afectan a la interpretación de la
              vista previa.
            </p>
          </div>
          <span className="trace-logs-review__chip">
            {preview.uncertainties.length} registradas
          </span>
        </div>

        {preview.uncertainties.length === 0 ? (
          <p className="trace-logs-review__empty-line">Sin incertidumbres registradas.</p>
        ) : (
          <ul className="trace-logs-review__uncertainty-list">
            {preview.uncertainties.map((uncertainty, index) => (
              <li
                key={`${uncertainty.kind}-${uncertainty.entry_id ?? uncertainty.source_id ?? "global"}-${index}`}
                className="trace-logs-review__uncertainty-item"
              >
                <div className="trace-logs-review__uncertainty-head">
                  <span className="trace-logs-review__badge trace-logs-review__badge--warning">
                    {UNCERTAINTY_KIND_LABELS[uncertainty.kind]}
                  </span>
                  <code className="trace-logs-review__code">{uncertainty.kind}</code>
                </div>
                <p className="trace-logs-review__uncertainty-text">
                  {describeUncertainty(uncertainty)}
                </p>
                <p className="trace-logs-review__uncertainty-refs">
                  {uncertaintyReferences(uncertainty)}
                </p>
              </li>
            ))}
          </ul>
        )}
      </section>
    </div>
  );
}
