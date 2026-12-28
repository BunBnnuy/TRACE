import { useEffect, useId, useRef, useState, type ReactNode } from "react";
import {
  CLI_DISCOVERY_MAX_EXPLICIT_LOCATIONS,
  CliDiscoveryContractError,
  validateCliLocationCount,
  validateDiscoveryReport,
  type DiscoveryReport,
  type ToolDiscovery,
} from "./contract";
import {
  candidateKindDetail,
  candidateKindLabel,
  cliToolLabel,
  describeCliDiscoveryError,
  describeDiagnostic,
  describeDuplicateOrigins,
  formatLocationRef,
  toolStatusLabel,
} from "./format";
import {
  CliIconAlert,
  CliIconCheck,
  CliIconFile,
  CliIconFolder,
  CliIconRefresh,
  CliIconSearch,
  CliIconShield,
  CliIconX,
} from "./icons";
import type { CliDiscoveryPanelProps, CliLocationPickerMode } from "./integration";
import "./cliDiscovery.css";

type BusyAction = "discovering" | "files" | "folders" | "clearing" | null;

function normalize(text: string | null | undefined): string {
  return (text ?? "").replace(/\s+/g, " ").trim();
}

function formatLocalTime(date: Date): string {
  const pad = (value: number) => String(value).padStart(2, "0");
  return `${pad(date.getHours())}:${pad(date.getMinutes())}:${pad(date.getSeconds())}`;
}

function busyLabel(busy: BusyAction): string | null {
  switch (busy) {
    case "discovering":
      return "Detección local en curso: consultando metadatos de PATH y ubicaciones opcionales…";
    case "folders":
      return "Esperando la selección nativa de carpetas…";
    case "files":
      return "Esperando la selección nativa de archivos…";
    case "clearing":
      return "Quitando ubicaciones opcionales de la memoria del backend…";
    case null:
      return null;
  }
}

function ProviderCard({
  entry,
  idBase,
}: {
  entry: ToolDiscovery;
  idBase: string;
}): ReactNode {
  const headingId = `${idBase}-provider-${entry.tool}`;
  const label = cliToolLabel(entry.tool);
  return (
    <article
      className={`trace-cli-discovery__provider trace-cli-discovery__provider--${entry.status}`}
      data-tool={entry.tool}
      aria-labelledby={headingId}
    >
      <header className="trace-cli-discovery__provider-head">
        <div>
          <p className="trace-cli-discovery__kicker">Proveedor</p>
          <h4 id={headingId}>{label}</h4>
        </div>
        <span
          className={`trace-cli-discovery__status-pill trace-cli-discovery__status-pill--${entry.status}`}
        >
          {toolStatusLabel(entry.status)}
        </span>
      </header>

      {entry.candidates.length === 0 ? (
        <p className="trace-cli-discovery__provider-empty">
          No se encontró ningún candidato de {label} en las entradas de PATH ni en las
          ubicaciones explícitas revisadas.
        </p>
      ) : (
        <ol
          className="trace-cli-discovery__candidates"
          aria-label={`Candidatos detectados para ${label}`}
        >
          {entry.candidates.map((candidate) => (
            <li key={candidate.candidate_id} className="trace-cli-discovery__candidate-item">
              <div className="trace-cli-discovery__candidate">
                <div className="trace-cli-discovery__candidate-head">
                  <code className="trace-cli-discovery__candidate-id">
                    {candidate.candidate_id}
                  </code>
                  <span
                    className={`trace-cli-discovery__kind trace-cli-discovery__kind--${candidate.kind}`}
                  >
                    {candidateKindLabel(candidate.kind)}
                  </span>
                  <code className="trace-cli-discovery__extension">
                    {candidate.extension}
                  </code>
                  {candidate.selected ? (
                    <span className="trace-cli-discovery__selected">
                      <CliIconCheck size={12} />
                      <span>Seleccionado por precedencia</span>
                    </span>
                  ) : null}
                </div>
                <dl className="trace-cli-discovery__facts">
                  <div className="trace-cli-discovery__fact">
                    <dt>Proveedor</dt>
                    <dd>{cliToolLabel(candidate.tool)}</dd>
                  </div>
                  <div className="trace-cli-discovery__fact">
                    <dt>Origen</dt>
                    <dd>{formatLocationRef(candidate.origin)}</dd>
                  </div>
                  <div className="trace-cli-discovery__fact">
                    <dt>Clase</dt>
                    <dd>{candidateKindDetail(candidate.kind)}</dd>
                  </div>
                  {candidate.duplicate_origins && candidate.duplicate_origins.length > 0 ? (
                    <div className="trace-cli-discovery__fact">
                      <dt>Orígenes repetidos</dt>
                      <dd>{describeDuplicateOrigins(candidate.duplicate_origins)}</dd>
                    </div>
                  ) : null}
                </dl>
              </div>
            </li>
          ))}
        </ol>
      )}
    </article>
  );
}

export function CliDiscoveryPanel({
  onDiscoverCliTools,
  onChooseCliLocations,
  onClearCliLocations,
  onRelease,
  heading = "Detección local de CLIs de IA",
  className,
}: CliDiscoveryPanelProps) {
  const baseId = useId();
  const titleId = `${baseId}-title`;
  const boundaryId = `${baseId}-boundary`;
  const actionsId = `${baseId}-actions`;
  const locationsId = `${baseId}-locations`;
  const resultsId = `${baseId}-results`;
  const diagnosticsId = `${baseId}-diagnostics`;

  const [report, setReport] = useState<DiscoveryReport | null>(null);
  const [locationCount, setLocationCount] = useState(0);
  const [busy, setBusy] = useState<BusyAction>(null);
  const [error, setError] = useState<string | null>(null);
  const [statusMessage, setStatusMessage] = useState<string | null>(null);
  const [lastUpdated, setLastUpdated] = useState<Date | null>(null);

  const mountedRef = useRef(true);
  const busyRef = useRef(false);
  const releaseRef = useRef(onRelease);
  releaseRef.current = onRelease;

  useEffect(() => {
    mountedRef.current = true;
    return () => {
      mountedRef.current = false;
      const release = releaseRef.current;
      if (!release) return;
      try {
        void Promise.resolve(release()).catch(() => {
          // La liberación es best-effort; el backend también limpia al salir.
        });
      } catch {
        // Un fallo síncrono de liberación no debe romper el desmontaje de React.
      }
    };
  }, []);

  const isBusy = busy !== null;
  const locationsFull = locationCount >= CLI_DISCOVERY_MAX_EXPLICIT_LOCATIONS;
  const currentBusyLabel = busyLabel(busy);
  const liveText =
    currentBusyLabel ?? statusMessage ?? "Sin detección ejecutada todavía.";

  async function handleDiscover(): Promise<void> {
    if (busyRef.current) return;
    busyRef.current = true;
    setBusy("discovering");
    setError(null);
    setStatusMessage(null);
    try {
      const raw = await onDiscoverCliTools();
      const validated = validateDiscoveryReport(raw);
      if (!mountedRef.current) return;
      setReport(validated);
      setLastUpdated(new Date());
      setStatusMessage(
        `Detección completada: ${validated.summary.detected_tools} proveedores con candidatos en disco y ${validated.summary.not_found_tools} sin candidatos.`,
      );
    } catch (caught) {
      if (!mountedRef.current) return;
      setError(
        caught instanceof CliDiscoveryContractError
          ? "El motor nativo devolvió un informe que no cumple el contrato v0.1. No se mostraron datos."
          : describeCliDiscoveryError(
              caught,
              "No se pudo completar la detección local. Vuelve a intentarlo.",
            ),
      );
    } finally {
      busyRef.current = false;
      if (mountedRef.current) setBusy(null);
    }
  }

  async function handleChoose(mode: CliLocationPickerMode): Promise<void> {
    if (busyRef.current) return;
    busyRef.current = true;
    setBusy(mode);
    setError(null);
    setStatusMessage(null);
    try {
      const raw = await onChooseCliLocations(mode);
      if (!mountedRef.current) return;
      if (raw === null) {
        setStatusMessage("Selección cancelada; no se añadieron ubicaciones.");
        return;
      }
      const selection = validateCliLocationCount(raw);
      setLocationCount(selection.count);
      setReport(null);
      setLastUpdated(null);
      setStatusMessage(
        selection.count === 0
          ? "No quedaron ubicaciones opcionales en memoria."
          : `Ubicaciones opcionales en memoria: ${selection.count}. Pulsa la detección para incluirlas.`,
      );
    } catch (caught) {
      if (!mountedRef.current) return;
      setError(
        caught instanceof CliDiscoveryContractError
          ? "El motor nativo devolvió una respuesta de ubicaciones no válida. No se mostró ninguna ruta."
          : describeCliDiscoveryError(
              caught,
              mode === "files"
                ? "No se pudo abrir el selector nativo de archivos. Vuelve a intentarlo."
                : "No se pudo abrir el selector nativo de carpetas. Vuelve a intentarlo.",
            ),
      );
    } finally {
      busyRef.current = false;
      if (mountedRef.current) setBusy(null);
    }
  }

  async function handleClearLocations(): Promise<void> {
    if (busyRef.current) return;
    busyRef.current = true;
    setBusy("clearing");
    setError(null);
    setStatusMessage(null);
    try {
      const raw = await onClearCliLocations();
      const selection = validateCliLocationCount(raw);
      if (!mountedRef.current) return;
      setLocationCount(selection.count);
      setReport(null);
      setLastUpdated(null);
      setStatusMessage(
        "Ubicaciones opcionales eliminadas de la memoria del backend. El informe anterior también se descartó.",
      );
    } catch (caught) {
      if (!mountedRef.current) return;
      setError(
        caught instanceof CliDiscoveryContractError
          ? "El motor nativo devolvió una respuesta de ubicaciones no válida. No se mostró ninguna ruta."
          : describeCliDiscoveryError(
              caught,
              "No se pudieron quitar las ubicaciones opcionales. Vuelve a intentarlo.",
            ),
      );
    } finally {
      busyRef.current = false;
      if (mountedRef.current) setBusy(null);
    }
  }

  const rootClassName = className
    ? `trace-cli-discovery ${className}`
    : "trace-cli-discovery";

  return (
    <section
      className={rootClassName}
      aria-labelledby={titleId}
      aria-busy={busy === "discovering"}
    >
      <header className="trace-cli-discovery__header">
        <div className="trace-cli-discovery__header-copy">
          <p className="trace-cli-discovery__eyebrow">Configuración · Detección local</p>
          <h2 id={titleId}>{heading}</h2>
          <p className="trace-cli-discovery__lead">
            Comprueba si existen archivos candidatos de Codex, OpenCode, Claude Code o Gemini
            CLI en <code>PATH</code> y en ubicaciones opcionales. Solo se consultan metadatos
            locales cuando pulsas una acción explícita.
          </p>
        </div>
        <span className="trace-cli-discovery__contract">Contrato v0.1</span>
      </header>

      <section className="trace-cli-discovery__callout" aria-labelledby={boundaryId}>
        <div className="trace-cli-discovery__callout-head">
          <span className="trace-cli-discovery__callout-icon" aria-hidden="true">
            <CliIconShield size={17} />
          </span>
          <h3 id={boundaryId}>Detección no equivale a capacidades verificadas</h3>
        </div>
        <p>
          <strong>Detectado en disco</strong> solo significa que existe un archivo candidato con
          el nombre y la extensión esperados en una ubicación revisada. No confirma que la
          herramienta funcione, que tenga una sesión iniciada ni qué modelos, visión,
          herramientas o permisos ofrece.
        </p>
        <ul className="trace-cli-discovery__boundary-list">
          <li>TRACE no ejecuta el candidato ni abre shims o scripts para inspeccionarlos.</li>
          <li>No lee credenciales, contenido de archivos, configuraciones ni variables distintas de PATH y PATHEXT.</li>
          <li>No invoca modelos ni realiza peticiones de red, y no instala ni actualiza herramientas.</li>
          <li>
            <strong>Ejecutable</strong> y <strong>shim</strong> son una clasificación por
            extensión, no una inspección del contenido ni una garantía de ejecución.
          </li>
        </ul>
      </section>

      <section className="trace-cli-discovery__panel" aria-labelledby={actionsId}>
        <div className="trace-cli-discovery__section-head">
          <div>
            <p className="trace-cli-discovery__kicker">Comprobación bajo demanda</p>
            <h3 id={actionsId}>Detectar candidatos locales</h3>
          </div>
          <span className="trace-cli-discovery__privacy-tag">
            <CliIconShield size={13} />
            <span>Sin ejecución · sin red</span>
          </span>
        </div>
        <p className="trace-cli-discovery__section-copy">
          Al pulsar el botón, el backend lee <code>PATH</code> y <code>PATHEXT</code> del
          proceso en ese instante y suma las ubicaciones opcionales en memoria. Las rutas
          privadas se quedan en el backend: la interfaz solo recibe orígenes por índice,
          extensiones, clases y códigos estáticos.
        </p>
        <div className="trace-cli-discovery__actions">
          <button
            type="button"
            className="trace-cli-discovery__button trace-cli-discovery__button--primary"
            onClick={() => {
              void handleDiscover();
            }}
            disabled={isBusy}
            aria-busy={busy === "discovering"}
          >
            {busy === "discovering" ? (
              <CliIconRefresh size={15} className="trace-cli-discovery__spin" />
            ) : report ? (
              <CliIconRefresh size={15} />
            ) : (
              <CliIconSearch size={15} />
            )}
            <span>
              {busy === "discovering"
                ? "Detectando…"
                : report
                  ? "Refrescar detección"
                  : "Detectar con PATH"}
            </span>
          </button>
          <span className="trace-cli-discovery__hint">
            La detección nunca se inicia automáticamente al abrir este panel.
          </span>
        </div>
      </section>

      <section className="trace-cli-discovery__panel" aria-labelledby={locationsId}>
        <div className="trace-cli-discovery__section-head">
          <div>
            <p className="trace-cli-discovery__kicker">Opcional · solo en memoria</p>
            <h3 id={locationsId}>Ubicaciones opcionales</h3>
          </div>
          <span className="trace-cli-discovery__count" aria-live="polite">
            {locationCount === 0
              ? "Sin ubicaciones opcionales"
              : `${locationCount} de ${CLI_DISCOVERY_MAX_EXPLICIT_LOCATIONS} en memoria`}
          </span>
        </div>
        <p className="trace-cli-discovery__section-copy">
          Añade carpetas o archivos concretos con el selector nativo. Las rutas elegidas no se
          muestran a la interfaz, no se guardan en disco y no forman parte del informe; al
          salir de Configuración se descartan.
        </p>
        <div className="trace-cli-discovery__actions">
          <button
            type="button"
            className="trace-cli-discovery__button trace-cli-discovery__button--outline"
            onClick={() => {
              void handleChoose("folders");
            }}
            disabled={isBusy || locationsFull}
            aria-busy={busy === "folders"}
          >
            {busy === "folders" ? (
              <CliIconRefresh size={15} className="trace-cli-discovery__spin" />
            ) : (
              <CliIconFolder size={15} />
            )}
            <span>{busy === "folders" ? "Abriendo selector…" : "Añadir carpeta…"}</span>
          </button>
          <button
            type="button"
            className="trace-cli-discovery__button trace-cli-discovery__button--outline"
            onClick={() => {
              void handleChoose("files");
            }}
            disabled={isBusy || locationsFull}
            aria-busy={busy === "files"}
          >
            {busy === "files" ? (
              <CliIconRefresh size={15} className="trace-cli-discovery__spin" />
            ) : (
              <CliIconFile size={15} />
            )}
            <span>{busy === "files" ? "Abriendo selector…" : "Añadir archivo…"}</span>
          </button>
          {locationCount > 0 ? (
            <button
              type="button"
              className="trace-cli-discovery__button trace-cli-discovery__button--quiet"
              onClick={() => {
                void handleClearLocations();
              }}
              disabled={isBusy}
              aria-busy={busy === "clearing"}
            >
              <CliIconX size={15} />
              <span>{busy === "clearing" ? "Quitando…" : "Quitar ubicaciones"}</span>
            </button>
          ) : null}
        </div>
        <p className="trace-cli-discovery__note">
          En una carpeta se buscan los nombres <code>codex</code>, <code>opencode</code>,{" "}
          <code>claude</code> y <code>gemini</code> con las extensiones efectivas. Un archivo
          concreto debe usar uno de esos nombres y una extensión admitida (.exe, .com, .cmd,
          .bat o .ps1).{locationsFull
            ? " Se alcanzó el máximo de ubicaciones explícitas; quita alguna para añadir más."
            : ""}
        </p>
      </section>

      <div className="trace-cli-discovery__live" role="status" aria-live="polite">
        {currentBusyLabel ? (
          <CliIconRefresh size={14} className="trace-cli-discovery__spin" />
        ) : (
          <CliIconShield size={14} />
        )}
        <span>{liveText}</span>
      </div>

      {error ? (
        <div className="trace-cli-discovery__alert" role="alert">
          <CliIconAlert size={16} />
          <span>{error}</span>
        </div>
      ) : null}

      <section className="trace-cli-discovery__results" aria-labelledby={resultsId}>
        <div className="trace-cli-discovery__results-head">
          <div>
            <p className="trace-cli-discovery__kicker">Informe seguro para la interfaz</p>
            <h3 id={resultsId}>
              {report ? "Resultados de la última detección" : "Resultados"}
            </h3>
          </div>
          {report && lastUpdated ? (
            <span className="trace-cli-discovery__updated">
              Última detección: {formatLocalTime(lastUpdated)} (hora local)
            </span>
          ) : null}
        </div>

        {report === null ? (
          <div className="trace-cli-discovery__empty">
            <p>
              Aún no se ha ejecutado ninguna detección. Pulsa <strong>Detectar con PATH</strong>{" "}
              para revisar las variables del proceso y las ubicaciones opcionales añadidas.
            </p>
            <p>
              No se ejecutó ninguna herramienta ni se consultaron credenciales, modelos o red.
            </p>
          </div>
        ) : (
          <>
            <dl
              className="trace-cli-discovery__summary"
              aria-label="Resumen de la detección"
            >
              <div className="trace-cli-discovery__summary-item">
                <dt>Detectados en disco</dt>
                <dd>{report.summary.detected_tools}</dd>
              </div>
              <div className="trace-cli-discovery__summary-item">
                <dt>No encontrados</dt>
                <dd>{report.summary.not_found_tools}</dd>
              </div>
              <div className="trace-cli-discovery__summary-item">
                <dt>Candidatos únicos</dt>
                <dd>{report.summary.candidates}</dd>
              </div>
              <div className="trace-cli-discovery__summary-item">
                <dt>Referencias duplicadas</dt>
                <dd>{report.summary.duplicate_candidate_references}</dd>
              </div>
              <div className="trace-cli-discovery__summary-item">
                <dt>Avisos y omisiones</dt>
                <dd>{report.summary.diagnostics}</dd>
              </div>
            </dl>

            <div className="trace-cli-discovery__extensions">
              <h4>Extensiones efectivas</h4>
              {report.effective_extensions.length === 0 ? (
                <p>
                  Ninguna extensión efectiva: PATHEXT no aportó extensiones admitidas y no se
                  buscaron archivos por extensión dentro de carpetas.
                </p>
              ) : (
                <ul
                  className="trace-cli-discovery__extension-list"
                  aria-label="Extensiones efectivas y su clase"
                >
                  {report.effective_extensions.map((descriptor) => (
                    <li
                      key={descriptor.extension}
                      className="trace-cli-discovery__extension-item"
                    >
                      <code>{descriptor.extension}</code>{" "}
                      <span>{candidateKindLabel(descriptor.kind)}</span>
                    </li>
                  ))}
                </ul>
              )}
            </div>

            <div className="trace-cli-discovery__providers">
              {report.tools.map((entry) => (
                <ProviderCard key={entry.tool} entry={entry} idBase={baseId} />
              ))}
            </div>

            <section
              className="trace-cli-discovery__diagnostics"
              aria-labelledby={diagnosticsId}
            >
              <div className="trace-cli-discovery__diagnostics-head">
                <div>
                  <p className="trace-cli-discovery__kicker">Trazabilidad sin rutas</p>
                  <h4 id={diagnosticsId}>Motivos de omisión y avisos</h4>
                </div>
                <span className="trace-cli-discovery__count">
                  {report.diagnostics.length === 0
                    ? "Sin avisos"
                    : `${report.diagnostics.length} ${report.diagnostics.length === 1 ? "aviso" : "avisos"}`}
                </span>
              </div>
              {report.diagnostics.length === 0 ? (
                <p className="trace-cli-discovery__diagnostics-empty">
                  No se registraron omisiones ni avisos en esta comprobación.
                </p>
              ) : (
                <ul className="trace-cli-discovery__diagnostic-list">
                  {report.diagnostics.map((diagnostic, index) => (
                    <li
                      key={`${diagnostic.code}-${index}`}
                      className="trace-cli-discovery__diagnostic-item"
                    >
                      <p>{normalize(describeDiagnostic(diagnostic))}</p>
                      <code>{diagnostic.code}</code>
                    </li>
                  ))}
                </ul>
              )}
            </section>

            <p className="trace-cli-discovery__disclaimer">
              Este informe solo describe presencia local de archivos candidatos y reglas de
              búsqueda. Las capacidades de cada herramienta siguen sin verificar.
            </p>
          </>
        )}
      </section>

      <footer className="trace-cli-discovery__footer">
        <CliIconShield size={14} />
        <p>
          El informe contiene únicamente estados, extensiones, orígenes por índice, referencias
          duplicadas y códigos estáticos. Las rutas privadas permanecen en el backend y no se
          registran ni se exponen al frontend.
        </p>
      </footer>
    </section>
  );
}
