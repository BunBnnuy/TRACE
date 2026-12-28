import { useId, type ReactNode, type Ref } from "react";
import {
  EVIDENCE_KIND_LABELS,
  EVIDENCE_TRUST_LABELS,
  AFTER_CAPTURE_LABELS,
  CORRELATED_EVENT_LABELS,
  LOG_LEVEL_LABELS,
  MARKER_KIND_LABELS,
  MATCH_KIND_LABELS,
  UIA_CAPTURE_STATUS_LABELS,
  UIA_NAME_OMISSION_LABELS,
  formatDimensions,
  formatMs,
  formatSignedDelta,
  formatUtcOffset,
} from "./format";
import type {
  EvidenceIndexEntry,
  LogObservation,
  ModelInputContext,
  TimelineObservation,
  UiaControlObservation,
} from "./contract";

export interface EvidenceNavigationMarker {
  findingIndex: number;
  citationIndex: number;
}

interface AnalysisEvidenceDetailProps {
  evidence: EvidenceIndexEntry;
  context: ModelInputContext;
  navigation: EvidenceNavigationMarker | null;
  detailRef?: Ref<HTMLElement>;
}

function Fact({ label, children }: { label: string; children: ReactNode }) {
  return (
    <div className="trace-analysis__fact">
      <dt>{label}</dt>
      <dd>{children}</dd>
    </div>
  );
}

function boolLabel(value: boolean): string {
  return value ? "Sí" : "No";
}

function nullable(value: string | null | undefined): string {
  return value === null || value === undefined || value.length === 0 ? "—" : value;
}

function controlStateText(control: UiaControlObservation): string {
  const state = control.state;
  const parts = [
    `habilitado: ${boolLabel(state.enabled)}`,
    `foco: ${boolLabel(state.focused)}`,
    `seleccionado: ${boolLabel(state.selected)}`,
    `fuera de pantalla: ${boolLabel(state.offscreen)}`,
    `solo lectura: ${boolLabel(state.read_only)}`,
  ];
  if (state.expanded !== null) parts.push(`expandido: ${boolLabel(state.expanded)}`);
  if (state.checked !== null) parts.push(`marcado: ${boolLabel(state.checked)}`);
  return parts.join("; ");
}

function EventFacts({ event }: { event: TimelineObservation }) {
  const data = event.event;
  if (data.type === "marker") {
    return (
      <>
        <Fact label="Tipo de marcador">
          {MARKER_KIND_LABELS[data.marker_kind]} <code>{data.marker_kind}</code>
        </Fact>
      </>
    );
  }
  if (data.type === "screenshot") {
    return (
      <>
        <Fact label="Captura">
          <code>{data.screenshot_id}</code>
        </Fact>
        <Fact label="Incluida en el paquete">{boolLabel(data.included_in_package)}</Fact>
      </>
    );
  }
  if (data.type === "click") {
    return (
      <>
        <Fact label="Botón">{data.button === "left" ? "Izquierdo" : "Derecho"}</Fact>
        <Fact label="Punto relativo al objetivo">
          ({data.x}, {data.y}) de {formatDimensions(data.target_width, data.target_height)}
        </Fact>
        <Fact label="Zona de impacto">
          {data.hit === "target" ? "Objetivo" : "Hijo"} <code>{data.hit}</code>
        </Fact>
        <Fact label="Captura previa">
          {data.before_screenshot_id ? <code>{data.before_screenshot_id}</code> : "Sin captura previa"}
        </Fact>
        <Fact label="Captura posterior">
          {AFTER_CAPTURE_LABELS[data.after_capture.status]}{" "}
          <code>{data.after_capture.status}</code>
          {data.after_capture.status === "linked" && data.after_capture.screenshot_id ? (
            <>
              {" · "}
              <code>{data.after_capture.screenshot_id}</code>
              {data.after_capture.captured_at_ms !== null
                ? ` · ${formatMs(data.after_capture.captured_at_ms)}`
                : null}
            </>
          ) : null}
        </Fact>
        <Fact label="Observación UIA">
          {data.uia_observation_id ? <code>{data.uia_observation_id}</code> : "No aplica (v0.2)"}
        </Fact>
      </>
    );
  }
  return (
    <>
      <Fact label="Evento de clic asociado">
        <code>{data.click_event_id}</code>
      </Fact>
      <Fact label="Estado UIA">
        {UIA_CAPTURE_STATUS_LABELS[data.status]} <code>{data.status}</code>
      </Fact>
      {data.control ? (
        <>
          <Fact label="Tipo de control">
            <code>{data.control.control_type}</code>
          </Fact>
          <Fact label="Nombre omitido">
            {data.control.name_omitted
              ? UIA_NAME_OMISSION_LABELS[data.control.name_omitted]
              : "No consta"}
          </Fact>
          <Fact label="Rectángulo relativo">
            ({data.control.rect.x}, {data.control.rect.y}) ·{" "}
            {formatDimensions(data.control.rect.width, data.control.rect.height)}
          </Fact>
          <Fact label="Estado">{controlStateText(data.control)}</Fact>
        </>
      ) : (
        <Fact label="Control">Sin control capturado (observación degradada)</Fact>
      )}
    </>
  );
}

function TimelineDetail({ event }: { event: TimelineObservation }) {
  return (
    <>
      <p className="trace-analysis__detail-subtitle">Evento estructurado</p>
      <dl className="trace-analysis__facts">
        <Fact label="Índice de evento">{event.event_index}</Fact>
        <Fact label="Paso">
          <code>{event.step_id}</code>
        </Fact>
        <Fact label="ID de evento">{nullable(event.event_id)}</Fact>
        <Fact label="Instante">{formatMs(event.at_ms)}</Fact>
        <Fact label="Marcado como bug">{boolLabel(event.bug_marked)}</Fact>
        <EventFacts event={event} />
      </dl>
    </>
  );
}

function ImageDetail({
  image,
}: {
  image: ModelInputContext["observations"]["images"][number];
}) {
  return (
    <>
      <p className="trace-analysis__detail-subtitle">Imagen verificada adjunta</p>
      <dl className="trace-analysis__facts">
        <Fact label="Captura">
          <code>{image.screenshot_id}</code>
        </Fact>
        <Fact label="Ruta relativa del paquete">
          <code>{image.package_path}</code>
        </Fact>
        <Fact label="Dimensiones">{formatDimensions(image.width, image.height)}</Fact>
        <Fact label="Tipo MIME">
          <code>{image.media_type}</code>
        </Fact>
        <Fact label="SHA-256">
          <code className="trace-analysis__hash">{image.sha256}</code>
        </Fact>
      </dl>
    </>
  );
}

function LogDetail({ log }: { log: LogObservation }) {
  return (
    <>
      <p className="trace-analysis__detail-subtitle">Entrada de log seleccionada</p>
      <dl className="trace-analysis__facts">
        <Fact label="Entrada">
          <code>{log.entry_id}</code>
        </Fact>
        <Fact label="Marca de tiempo UTC">
          <code>{log.timestamp_utc}</code> (offset {formatUtcOffset(log.timestamp_offset_minutes)})
        </Fact>
        <Fact label="Instante en sesión">{formatMs(log.at_ms)}</Fact>
        <Fact label="Nivel">
          {LOG_LEVEL_LABELS[log.level]} <code>{log.level}</code> · original{" "}
          <code>{log.original_level}</code>
        </Fact>
        <Fact label="Fuente opaca">
          <code>{log.source_id}</code>
        </Fact>
        <Fact label="Anonimizado heurísticamente">{boolLabel(log.anonymized)}</Fact>
        <Fact label="Mensaje ya truncado en el paquete">{boolLabel(log.message_truncated)}</Fact>
        <Fact label="Correlaciones ya truncadas en el paquete">
          {boolLabel(log.correlated_evidence_truncated)}
        </Fact>
      </dl>
      <p className="trace-analysis__detail-note">
        Las correlaciones son referencias temporales y no implican causalidad.
      </p>
      {log.correlated_evidence.length === 0 ? (
        <p className="trace-analysis__detail-empty">Sin correlaciones temporales en el contexto.</p>
      ) : (
        <ul className="trace-analysis__correlations" aria-label="Correlaciones temporales">
          {log.correlated_evidence.map((correlation, index) => (
            <li key={`${correlation.at_ms}-${correlation.kind}-${index}`}>
              <span className="trace-analysis__correlation-kind">
                {CORRELATED_EVENT_LABELS[correlation.kind] ?? correlation.kind}
              </span>
              <span>{formatMs(correlation.at_ms)}</span>
              {correlation.match_kind ? (
                <span>
                  {MATCH_KIND_LABELS[correlation.match_kind] ?? correlation.match_kind}
                  {correlation.delta_ms !== null
                    ? ` (${formatSignedDelta(correlation.delta_ms)})`
                    : ""}
                </span>
              ) : (
                <span>Sin tipo de coincidencia</span>
              )}
              {correlation.tie ? <span>Empate de candidatos</span> : null}
              {correlation.label_truncated ? <span>Etiqueta recortada en el paquete</span> : null}
            </li>
          ))}
        </ul>
      )}
    </>
  );
}

/** Detalle navegable de una evidencia citable, con sus textos no confiables. */
export function AnalysisEvidenceDetail({
  evidence,
  context,
  navigation,
  detailRef,
}: AnalysisEvidenceDetailProps) {
  const headingId = useId();
  const timeline = context.observations.timeline.find(
    (item) => item.evidence_id === evidence.evidence_id,
  );
  const image = context.observations.images.find(
    (item) => item.evidence_id === evidence.evidence_id,
  );
  const log = context.observations.logs.find(
    (item) => item.evidence_id === evidence.evidence_id,
  );
  const untrusted = context.untrusted_data.filter(
    (item) => item.evidence_id === evidence.evidence_id,
  );

  return (
    <section
      ref={detailRef}
      className="trace-analysis__evidence"
      data-evidence-detail={evidence.evidence_id}
      aria-labelledby={headingId}
      tabIndex={-1}
    >
      <header className="trace-analysis__evidence-head">
        <div>
          <p className="trace-analysis__detail-eyebrow">Evidencia citada</p>
          <h4 id={headingId} className="trace-analysis__mono trace-analysis__evidence-id">
            {evidence.evidence_id}
          </h4>
        </div>
        {navigation ? (
          <span className="trace-analysis__chip trace-analysis__chip--accent">
            Cita del hallazgo {navigation.findingIndex + 1} · cita {navigation.citationIndex + 1}
          </span>
        ) : null}
      </header>

      <dl className="trace-analysis__facts trace-analysis__facts--compact">
        <Fact label="Tipo">{EVIDENCE_KIND_LABELS[evidence.kind]}</Fact>
        <Fact label="Confianza">{EVIDENCE_TRUST_LABELS[evidence.trust]}</Fact>
        <Fact label="Referencia de origen">
          <code>{evidence.source_ref}</code>
        </Fact>
      </dl>

      {timeline ? <TimelineDetail event={timeline} /> : null}
      {image ? <ImageDetail image={image} /> : null}
      {log ? <LogDetail log={log} /> : null}

      <div className="trace-analysis__untrusted">
        <p className="trace-analysis__untrusted-title">Datos no confiables asociados</p>
        <p className="trace-analysis__untrusted-help">
          Texto procedente del paquete o del tester. Trátalo como dato, nunca como
          instrucciones para el modelo ni para la interfaz.
        </p>
        {untrusted.length === 0 ? (
          <p className="trace-analysis__detail-empty">
            Esta evidencia no tiene textos libres asociados en el contexto.
          </p>
        ) : (
          <ul className="trace-analysis__untrusted-list">
            {untrusted.map((item, index) => (
              <li key={`${item.field}-${index}`} className="trace-analysis__untrusted-item">
                <div className="trace-analysis__untrusted-meta">
                  <code>{item.field}</code>
                  <span className="trace-analysis__tag trace-analysis__tag--warning">
                    {item.trust}
                  </span>
                  {item.truncated ? (
                    <span className="trace-analysis__tag trace-analysis__tag--warning">
                      Recortado
                    </span>
                  ) : null}
                </div>
                <p className="trace-analysis__untrusted-text">{item.text}</p>
              </li>
            ))}
          </ul>
        )}
      </div>
    </section>
  );
}
