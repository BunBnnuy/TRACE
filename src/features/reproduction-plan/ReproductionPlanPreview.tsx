import { useId } from "react";
import "./reproductionPlan.css";
import type {
  ReproductionPlan,
  StepData,
  UntrustedText,
} from "./contract";
import {
  BUTTON_LABELS,
  FINAL_CHECK_STATUS_LABELS,
  OMISSION_LABELS,
  STEP_KIND_LABELS,
  STEP_REASON_LABELS,
  STEP_STATUS_LABELS,
  UNCERTAINTY_LABELS,
  WINDOW_SIZE_STATUS_LABELS,
  formatByteSize,
  formatDurationMs,
  formatExecutableFlag,
  shortenSha256,
} from "./format";
import type { ReproductionPlanPreviewProps } from "./integration";

const DEFAULT_HEADING = "Plan de reproducción declarativo";

function mergeClasses(base: string, extra?: string): string {
  return extra && extra.trim().length > 0 ? `${base} ${extra}` : base;
}

function yesNo(value: boolean): string {
  return value ? "Sí" : "No";
}

function optionalText(value: string | null | undefined, fallback: string): string {
  return value && value.trim().length > 0 ? value : fallback;
}

function UntrustedValue({
  value,
  block = false,
}: {
  value: UntrustedText;
  block?: boolean;
}) {
  if (block) {
    return (
      <div className="repro-untrusted repro-untrusted--block" data-trust={value.trust}>
        {value.text}
        {value.truncated ? (
          <span className="repro-untrusted__truncated"> (recortado por el límite del plan)</span>
        ) : null}
      </div>
    );
  }
  return (
    <span className="repro-untrusted" data-trust={value.trust}>
      {value.text}
      {value.truncated ? (
        <span className="repro-untrusted__truncated"> (recortado)</span>
      ) : null}
    </span>
  );
}

function CodeList({ values, empty }: { values: readonly string[]; empty: string }) {
  if (values.length === 0) {
    return <span className="repro-muted">{empty}</span>;
  }
  return (
    <ul className="repro-code-list">
      {values.map((value, index) => (
        <li key={`${index}-${value}`}>
          <code>{value}</code>
        </li>
      ))}
    </ul>
  );
}

function StepDetails({ data }: { data: StepData }) {
  switch (data.kind) {
    case "marker":
      return (
        <div className="repro-step__block">
          <h4>Datos del marcador</h4>
          <p>
            Tipo: <code>{data.marker_kind}</code>
          </p>
          <p className="repro-label">Etiqueta capturada · dato no confiable</p>
          <UntrustedValue value={data.label} />
        </div>
      );
    case "screenshot":
      return (
        <div className="repro-step__block">
          <h4>Datos de la captura</h4>
          <p>
            Captura <code>{data.screenshot_id}</code> · incluida en el paquete:{" "}
            {yesNo(data.included_in_package)}
          </p>
          {data.package_path ? (
            <p>
              Ruta relativa: <code>{data.package_path}</code>
            </p>
          ) : null}
          {data.caption ? (
            <>
              <p className="repro-label">Leyenda capturada · dato no confiable</p>
              <UntrustedValue value={data.caption} />
            </>
          ) : (
            <p className="repro-muted">Sin leyenda capturada.</p>
          )}
        </div>
      );
    case "click":
      return (
        <div className="repro-step__block">
          <h4>Datos del clic</h4>
          <p>
            Botón {BUTTON_LABELS[data.button] ?? data.button} · captura previa:{" "}
            <code>{optionalText(data.before_screenshot_id, "no disponible")}</code>
          </p>
          <p>
            Captura posterior: estado <code>{data.after_capture.status}</code> · captura{" "}
            <code>{optionalText(data.after_capture.screenshot_id, "no disponible")}</code> ·
            instante{" "}
            <code>
              {data.after_capture.captured_at_ms === null
                ? "no disponible"
                : formatDurationMs(data.after_capture.captured_at_ms)}
            </code>
          </p>
          {data.uia_observation ? (
            <p>
              Observación UIA enlazada: <code>{data.uia_observation.event_evidence_id}</code>{" "}
              · estado <code>{data.uia_observation.status}</code> · control presente:{" "}
              {yesNo(data.uia_observation.control_present)}
            </p>
          ) : (
            <p className="repro-muted">Sin observación UIA enlazada.</p>
          )}
        </div>
      );
    case "uia_observation":
      return (
        <div className="repro-step__block">
          <h4>Datos de la observación UIA</h4>
          <p>
            Clic referenciado <code>{data.click_event_id}</code> · estado{" "}
            <code>{data.status}</code> · control presente: {yesNo(data.control_present)}
          </p>
        </div>
      );
  }
}

function StepCard({ step }: { step: ReproductionPlan["steps"][number] }) {
  const kindLabel = STEP_KIND_LABELS[step.source.kind] ?? step.source.kind;
  const statusLabel = STEP_STATUS_LABELS[step.status] ?? step.status;
  const locator = step.preferred_uia_locator;
  const fallback = step.coordinate_fallback;
  const wait = step.suggested_wait;

  return (
    <li
      className="repro-step"
      data-step-order={step.order}
      data-step-status={step.status}
      data-step-kind={step.source.kind}
    >
      <header className="repro-step__header">
        <div className="repro-step__title">
          <span className="repro-step__order">Paso {step.order}</span>
          <strong>{kindLabel}</strong>
          <code>{step.source.step_id}</code>
        </div>
        <div className="repro-badges">
          <span className={`repro-badge repro-badge--${step.status}`}>{statusLabel}</span>
          {step.source.bug_marked ? (
            <span className="repro-badge repro-badge--bug">Marcado como bug</span>
          ) : null}
          {step.status === "ambiguous" || step.action?.requires_review ? (
            <span className="repro-badge repro-badge--review">Revisión humana</span>
          ) : null}
        </div>
      </header>

      <dl className="repro-facts">
        <div>
          <dt>Evento de origen</dt>
          <dd>
            Índice <code>{step.source.event_index}</code> · <code>{formatDurationMs(step.source.at_ms)}</code>
            {step.source.event_id ? (
              <>
                {" "}
                · event_id <code>{step.source.event_id}</code>
              </>
            ) : null}
          </dd>
        </div>
        <div>
          <dt>Motivos del estado</dt>
          <dd>
            {step.status_reasons.length === 0 ? (
              <span className="repro-muted">Sin motivos adicionales.</span>
            ) : (
              <ul className="repro-reason-list">
                {step.status_reasons.map((reason, index) => (
                  <li key={`${index}-${reason}`}>
                    <span>{STEP_REASON_LABELS[reason] ?? reason}</span>{" "}
                    <code>{reason}</code>
                  </li>
                ))}
              </ul>
            )}
          </dd>
        </div>
        <div>
          <dt>Acción declarada</dt>
          <dd>
            {step.action ? (
              <>
                <code>{step.action.kind}</code>
                {step.action.button
                  ? ` · botón ${BUTTON_LABELS[step.action.button] ?? step.action.button}`
                  : ""}
                {" · "}
                {step.action.requires_review
                  ? "requiere revisión humana antes de actuar"
                  : "sin marca de revisión adicional"}
              </>
            ) : (
              "Ninguna: este paso no es una acción automatizable."
            )}
          </dd>
        </div>
        <div>
          <dt>Evidencia de referencia</dt>
          <dd>
            <CodeList values={step.evidence_ids} empty="Sin evidencia enlazada." />
          </dd>
        </div>
      </dl>

      {locator ? (
        <div className="repro-subcard">
          <h4>Localizador UIA preferente</h4>
          <dl className="repro-facts repro-facts--compact">
            <div>
              <dt>Control observado</dt>
              <dd>
                <code>{locator.control_type}</code> · rol <code>{locator.role}</code> ·
                estrategia <code>{locator.strategy}</code>
              </dd>
            </div>
            <div>
              <dt>Nombre · dato no confiable</dt>
              <dd>
                {locator.name ? (
                  <UntrustedValue value={locator.name} />
                ) : (
                  <span className="repro-muted">
                    No disponible
                    {locator.name_omitted ? (
                      <>
                        {" "}
                        · omisión <code>{locator.name_omitted}</code>
                      </>
                    ) : null}
                  </span>
                )}
              </dd>
            </div>
            <div>
              <dt>AutomationId · dato no confiable</dt>
              <dd>
                {locator.automation_id ? (
                  <UntrustedValue value={locator.automation_id} />
                ) : (
                  <span className="repro-muted">No registrado.</span>
                )}
              </dd>
            </div>
            <div>
              <dt>Fuerza y estado observado</dt>
              <dd>
                <code>{locator.identifier_strength}</code> · habilitado:{" "}
                {yesNo(locator.observed_state.enabled)} · enfocado:{" "}
                {yesNo(locator.observed_state.focused)} · seleccionado:{" "}
                {yesNo(locator.observed_state.selected)} · expandido:{" "}
                {locator.observed_state.expanded === null
                  ? "no aplica"
                  : yesNo(locator.observed_state.expanded)}{" "}
                · marcado:{" "}
                {locator.observed_state.checked === null
                  ? "no aplica"
                  : yesNo(locator.observed_state.checked)}{" "}
                · fuera de pantalla: {yesNo(locator.observed_state.offscreen)} · solo
                lectura: {yesNo(locator.observed_state.read_only)}
              </dd>
            </div>
            <div>
              <dt>Rectángulo relativo</dt>
              <dd>
                <code>
                  x={locator.relative_rect.x}, y={locator.relative_rect.y}, ancho=
                  {locator.relative_rect.width}, alto={locator.relative_rect.height}
                </code>{" "}
                en <code>{locator.rect_space}</code> · árbol UIA fresco requerido:{" "}
                {yesNo(locator.requires_fresh_tree)}
              </dd>
            </div>
          </dl>
        </div>
      ) : null}

      {fallback ? (
        <div className="repro-subcard repro-subcard--warning">
          <h4>Alternativa por coordenadas relativas</h4>
          <p>
            Botón {BUTTON_LABELS[fallback.button] ?? fallback.button} en{" "}
            <code>x={fallback.x}, y={fallback.y}</code> sobre un objetivo de{" "}
            <code>
              {fallback.target_width}×{fallback.target_height} px
            </code>{" "}
            (<code>{fallback.coordinate_space}</code>, zona <code>{fallback.hit}</code>).
          </p>
          <p>
            Exige coincidencia de tamaño de ventana:{" "}
            {yesNo(fallback.requires_window_size_match)} · captura fresca:{" "}
            {yesNo(fallback.requires_fresh_window_capture)}. Estrategia{" "}
            <code>{fallback.strategy}</code>.
          </p>
        </div>
      ) : null}

      {wait ? (
        <p className="repro-step__wait">
          Espera sugerida tras el paso:{" "}
          <strong>{formatDurationMs(wait.suggested_ms)}</strong> · brecha observada{" "}
          {formatDurationMs(wait.observed_gap_ms)} · cota:{" "}
          <code>{wait.bounded_by ?? "sin cota aplicada"}</code>.
        </p>
      ) : null}

      {step.tester_note ? (
        <div className="repro-step__block">
          <p className="repro-label">Nota de bug del tester · dato no confiable</p>
          <UntrustedValue value={step.tester_note} />
        </div>
      ) : null}

      <StepDetails data={step.data} />
    </li>
  );
}

/**
 * Vista accesible del plan de reproducción declarativo. Presenta objetivo,
 * pasos, comprobación final e incertidumbres; los textos capturados se muestran
 * siempre como texto plano marcado como dato no confiable.
 */
export function ReproductionPlanPreview({
  payload,
  saving = false,
  saved = null,
  saveError = null,
  onSave,
  heading = DEFAULT_HEADING,
  className,
}: ReproductionPlanPreviewProps) {
  const baseId = useId();
  const headingId = `${baseId}-heading`;
  const saveTitleId = `${baseId}-save`;
  const targetTitleId = `${baseId}-target`;
  const stepsTitleId = `${baseId}-steps`;
  const finalTitleId = `${baseId}-final`;
  const uncertaintiesTitleId = `${baseId}-uncertainties`;
  const omissionsTitleId = `${baseId}-omissions`;
  const extrasTitleId = `${baseId}-extras`;
  const { plan, document } = payload;
  const target = plan.window_target;
  const finalCheck = plan.final_check;

  return (
    <section
      className={mergeClasses("trace-repro", className)}
      aria-labelledby={headingId}
      data-role="reproduction-plan"
      data-session-id={plan.session_id}
    >
      <header className="repro-card repro-header">
        <div className="repro-header__main">
          <div className="repro-heading-block">
            <p className="repro-eyebrow">TRACE · Plan de reproducción</p>
            <div className="repro-title-row">
              <h2 id={headingId} className="repro-heading">
                {heading}
              </h2>
              <span className="repro-pill">
                <code>{plan.schema}</code> v<code>{plan.schema_version}</code>
              </span>
            </div>
            <p className="repro-lead">
              Plan declarativo para revisión humana. No ejecuta JUMP ni acciones del
              escritorio, no genera código ejecutable y no declara compatibilidad automática
              con JUMP. Los textos capturados se muestran como datos no confiables, nunca como
              instrucciones.
            </p>
          </div>
          <dl className="repro-summary-grid">
            <div>
              <dt>Sesión</dt>
              <dd>
                <code>{plan.session_id}</code>
              </dd>
            </div>
            <div>
              <dt>Contrato de evidencia</dt>
              <dd>v{plan.contract_version}</dd>
            </div>
            <div>
              <dt>Pasos incluidos</dt>
              <dd>
                {plan.source_steps_included} de {plan.source_steps_total}
              </dd>
            </div>
            <div>
              <dt>Plan completo</dt>
              <dd>{yesNo(plan.plan_complete)}</dd>
            </div>
            <div>
              <dt>Ejecución</dt>
              <dd>No ejecutado</dd>
            </div>
          </dl>
        </div>
        <p className="repro-privacy-note">
          Validado con <code>trace-repro</code> antes de mostrarse: el paquete se abre en
          modo de solo lectura y la salida solo puede ser una carpeta hermana nueva.
        </p>
      </header>

      <section className="repro-card repro-save" aria-labelledby={saveTitleId}>
        <div className="repro-section-head">
          <h3 id={saveTitleId}>Guardar Markdown y JSON junto al paquete</h3>
          <span className="repro-badge repro-badge--neutral">Sin sobrescribir</span>
        </div>
        <p className="repro-section-lead">
          Se publicarán ambos archivos en una carpeta nueva{" "}
          <code>
            {plan.session_id
              ? `trace-repro-${plan.session_id}`
              : "trace-repro-<sesión>"}
          </code>{" "}
          hermana del paquete exportado. El paquete original no se modifica y no se guarda
          nada hasta pulsar la acción.
        </p>
        <ul className="repro-doc-list" aria-label="Documentos que se guardarán">
          <li>
            <div>
              <strong>
                <code>{document.markdown_file_name}</code>
              </strong>
              <span>Markdown escapado para revisión humana</span>
            </div>
            <div className="repro-doc-meta">
              <span>{formatByteSize(document.markdown_bytes)}</span>
              <span title={document.markdown_sha256}>
                SHA-256 <code>{shortenSha256(document.markdown_sha256)}</code>
              </span>
            </div>
          </li>
          <li>
            <div>
              <strong>
                <code>{document.json_file_name}</code>
              </strong>
              <span>Plan versionado <code>trace-repro-plan</code> v1</span>
            </div>
            <div className="repro-doc-meta">
              <span>{formatByteSize(document.json_bytes)}</span>
              <span title={document.json_sha256}>
                SHA-256 <code>{shortenSha256(document.json_sha256)}</code>
              </span>
            </div>
          </li>
        </ul>

        {saved ? (
          <div className="repro-saved" role="status" aria-live="polite" data-role="repro-saved">
            <p>
              Plan guardado en la carpeta <code>{saved.directory_name}</code>:{" "}
              <code>{saved.markdown_file_name}</code> y{" "}
              <code>{saved.json_file_name}</code> ({formatByteSize(saved.markdown_bytes)} y{" "}
              {formatByteSize(saved.json_bytes)}). El paquete original permanece intacto.
            </p>
            <dl className="repro-saved__hashes">
              <div>
                <dt>{saved.markdown_file_name} · SHA-256</dt>
                <dd>
                  <code>{saved.markdown_sha256}</code>
                </dd>
              </div>
              <div>
                <dt>{saved.json_file_name} · SHA-256</dt>
                <dd>
                  <code>{saved.json_sha256}</code>
                </dd>
              </div>
            </dl>
          </div>
        ) : (
          <div className="repro-save-actions">
            <button
              type="button"
              className="button button--primary repro-save-button"
              onClick={() => {
                void onSave();
              }}
              disabled={saving}
              aria-busy={saving}
              data-action="save-reproduction-plan"
            >
              {saving ? "Guardando plan…" : "Guardar plan junto al paquete"}
            </button>
            <p className="repro-save-note">
              Se revalidan integridad y selección antes de escribir; si la carpeta ya existe,
              no se sobrescribe.
            </p>
          </div>
        )}

        {saveError ? (
          <div className="capture-alert" role="alert" data-role="repro-save-error">
            {saveError}
          </div>
        ) : null}
      </section>

      <section className="repro-card" aria-labelledby={targetTitleId}>
        <div className="repro-section-head">
          <h3 id={targetTitleId}>Objetivo de la ventana y política declarativa</h3>
          <span className="repro-badge repro-badge--neutral">Solo declarativo</span>
        </div>
        <div className="repro-two-columns">
          <dl className="repro-facts">
            <div>
              <dt>Ventana objetivo</dt>
              <dd>
                Sesión <code>{target.session_id}</code> · selección manual obligatoria (no se
                registra título ni aplicación en <code>steps.json</code>).
              </dd>
            </div>
            <div>
              <dt>Título y aplicación</dt>
              <dd>
                {target.title ? <UntrustedValue value={target.title} /> : "No registrados"}{" "}
                ·{" "}
                {target.application ? (
                  <UntrustedValue value={target.application} />
                ) : (
                  "No registrada"
                )}
              </dd>
            </div>
            <div>
              <dt>Geometría</dt>
              <dd>
                <span>
                  {WINDOW_SIZE_STATUS_LABELS[target.size_status] ?? target.size_status} (
                  <code>{target.size_status}</code>)
                </span>
                {target.target_size_px ? (
                  <>
                    {" "}
                    · tamaño único{" "}
                    <code>
                      {target.target_size_px.width}×{target.target_size_px.height} px
                    </code>
                  </>
                ) : (
                  " · sin tamaño único"
                )}
              </dd>
            </div>
            <div>
              <dt>Espacio de coordenadas</dt>
              <dd>
                <code>{target.coordinate_space}</code> relativo a{" "}
                <code>{target.relative_to}</code>
              </dd>
            </div>
            <div>
              <dt>Tamaños observados</dt>
              <dd>
                {target.observed_target_sizes.length === 0 ? (
                  <span className="repro-muted">Ninguno.</span>
                ) : (
                  <ul className="repro-compact-list">
                    {target.observed_target_sizes.map((size) => (
                      <li key={`${size.width}x${size.height}-${size.first_step_id}`}>
                        <code>
                          {size.width}×{size.height} px
                        </code>{" "}
                        · {size.occurrences} clic(s) · primer paso{" "}
                        <code>{size.first_step_id}</code>
                      </li>
                    ))}
                  </ul>
                )}
              </dd>
            </div>
          </dl>

          <div className="repro-policy">
            <h4>Límites de ejecución</h4>
            <ul className="repro-check-list">
              <li>
                Modo: <code>{plan.execution.mode}</code> · solo declarativo.
              </li>
              <li>Ejecución automática: {formatExecutableFlag(plan.execution.auto_execute)}.</li>
              <li>
                Autorización humana obligatoria:{" "}
                {formatExecutableFlag(plan.execution.requires_human_authorization)}.
              </li>
              <li>
                Código ejecutable generado:{" "}
                {formatExecutableFlag(plan.execution.generates_executable_code)}.
              </li>
              <li>
                Integración requerida: <code>{plan.execution.runtime_integration}</code>{" "}
                (adaptador externo; sin compatibilidad automática).
              </li>
              <li>
                Vocabulario de referencia: <code>{plan.execution.external_agent_runtime}</code>{" "}
                (documentación pública de JUMP; no se ejecuta JUMP).
              </li>
              <li>
                Esperas sugeridas: máximo {formatDurationMs(plan.wait_policy.per_step_max_ms)}{" "}
                por paso y {formatDurationMs(plan.wait_policy.total_max_ms)} en total; suma
                sugerida {formatDurationMs(plan.wait_policy.total_suggested_ms)}.
              </li>
            </ul>
          </div>
        </div>
      </section>

      <section className="repro-card" aria-labelledby={stepsTitleId}>
        <div className="repro-section-head">
          <h3 id={stepsTitleId}>Pasos ordenados ({plan.steps.length})</h3>
          <span className="repro-muted">
            {plan.source_steps_included} de {plan.source_steps_total} pasos ·{" "}
            {plan.plan_complete ? "plan completo" : "plan incompleto"}
          </span>
        </div>
        {!plan.plan_complete ? (
          <div className="repro-notice repro-notice--warning" role="note">
            El plan omite pasos por el límite de 256 y está marcado como incompleto. Revisa las
            omisiones antes de compartirlo.
          </div>
        ) : null}
        <ol className="repro-steps" aria-label="Pasos ordenados del plan">
          {plan.steps.map((step) => (
            <StepCard key={step.source.step_id} step={step} />
          ))}
        </ol>
      </section>

      <section className="repro-card" aria-labelledby={finalTitleId}>
        <div className="repro-section-head">
          <h3 id={finalTitleId}>Objetivo y comprobación final</h3>
          <span className="repro-badge repro-badge--neutral">No ejecutado</span>
        </div>
        <p className="repro-section-lead">
          Estado declarado:{" "}
          <strong>
            {FINAL_CHECK_STATUS_LABELS[finalCheck.status] ?? finalCheck.status}
          </strong>{" "}
          (<code>{finalCheck.status}</code>) · comparación requerida:{" "}
          {yesNo(finalCheck.comparison_required)} · ejecución{" "}
          <code>{finalCheck.execution_status}</code>. La comparación queda a cargo del tester o
          de un agente externo; este plan no ejecuta ni valida resultados.
        </p>
        <div className="repro-final-grid">
          <div className="repro-final-block">
            <h4>Resultado esperado · dato no confiable</h4>
            {finalCheck.expected_result ? (
              <UntrustedValue value={finalCheck.expected_result} block />
            ) : (
              <p className="repro-muted">No registrado por el tester.</p>
            )}
          </div>
          <div className="repro-final-block">
            <h4>Resultado observado · dato no confiable</h4>
            {finalCheck.observed_result ? (
              <UntrustedValue value={finalCheck.observed_result} block />
            ) : (
              <p className="repro-muted">No registrado por el tester.</p>
            )}
          </div>
        </div>
        <div className="repro-step__block">
          <h4>Evidencia marcada como bug</h4>
          <CodeList
            values={finalCheck.bug_evidence_ids}
            empty="Ninguna evidencia marcada como bug."
          />
        </div>
      </section>

      <section className="repro-card" aria-labelledby={uncertaintiesTitleId}>
        <div className="repro-section-head">
          <h3 id={uncertaintiesTitleId}>Incertidumbres ({plan.uncertainties.length})</h3>
          <span className="repro-muted">Códigos estructurados del plan</span>
        </div>
        {plan.uncertainties.length === 0 ? (
          <p className="repro-muted">Sin incertidumbres declaradas.</p>
        ) : (
          <ul className="repro-uncertainties" aria-label="Incertidumbres del plan">
            {plan.uncertainties.map((uncertainty, index) => {
              const details: string[] = [];
              if (uncertainty.event_index !== null) {
                details.push(`evento #${uncertainty.event_index}`);
              }
              if (uncertainty.screenshot_id !== null) {
                details.push(`captura ${uncertainty.screenshot_id}`);
              }
              if (uncertainty.status !== null) {
                details.push(`estado ${uncertainty.status}`);
              }
              return (
                <li key={`${index}-${uncertainty.code}`}>
                  <div className="repro-uncertainty__title">
                    <strong>
                      {UNCERTAINTY_LABELS[uncertainty.code] ?? "Incertidumbre declarada."}
                    </strong>
                    <code>{uncertainty.code}</code>
                  </div>
                  {details.length > 0 ? (
                    <p className="repro-uncertainty__refs">{details.join(" · ")}</p>
                  ) : null}
                </li>
              );
            })}
          </ul>
        )}
      </section>

      {plan.omissions.length > 0 ? (
        <section className="repro-card" aria-labelledby={omissionsTitleId}>
          <div className="repro-section-head">
            <h3 id={omissionsTitleId}>
              Omisiones y límites aplicados ({plan.omissions.length})
            </h3>
          </div>
          <ul className="repro-uncertainties" aria-label="Omisiones del plan">
            {plan.omissions.map((omission, index) => (
              <li key={`${index}-${omission.code}`}>
                <div className="repro-uncertainty__title">
                  <strong>{OMISSION_LABELS[omission.code] ?? omission.description}</strong>
                  <code>{omission.code}</code>
                </div>
                <p className="repro-uncertainty__refs">
                  Cantidad afectada: {omission.count}. {omission.description}
                </p>
              </li>
            ))}
          </ul>
        </section>
      ) : null}

      <section className="repro-card" aria-labelledby={extrasTitleId}>
        <div className="repro-section-head">
          <h3 id={extrasTitleId}>Condiciones, reglas y referencias</h3>
          <span className="repro-muted">Contenido fijo y evidencia enlazada</span>
        </div>
        <details className="repro-details">
          <summary>
            Precondiciones y reglas para el agente externo ({plan.preconditions.length})
          </summary>
          <h4>Precondiciones</h4>
          <ul className="repro-compact-list">
            {plan.preconditions.map((item) => (
              <li key={item.code}>
                <code>{item.code}</code>: {item.description}
              </li>
            ))}
          </ul>
          <h4>Reglas fijas</h4>
          <ul className="repro-compact-list">
            {plan.agent_rules.map((rule, index) => (
              <li key={index}>{rule}</li>
            ))}
          </ul>
        </details>
        <details className="repro-details">
          <summary>Imágenes de referencia ({plan.reference_images.length})</summary>
          {plan.reference_images.length === 0 ? (
            <p className="repro-muted">
              No hay imágenes referenciadas por los pasos incluidos.
            </p>
          ) : (
            <ul className="repro-compact-list">
              {plan.reference_images.map((image) => (
                <li key={image.evidence_id}>
                  <code>{image.evidence_id}</code> · <code>{image.package_path}</code> ·{" "}
                  {image.width}×{image.height} px · SHA-256{" "}
                  <code title={image.sha256}>{shortenSha256(image.sha256)}</code>
                  {image.caption ? (
                    <>
                      {" "}
                      · Leyenda (dato no confiable): <UntrustedValue value={image.caption} />
                    </>
                  ) : null}
                </li>
              ))}
            </ul>
          )}
        </details>
        <p className="repro-footnote">{plan.trust.policy}</p>
        <p className="repro-footnote">
          Textos no confiables declarados en{" "}
          <code>{plan.trust.captured_text_trust}</code>:{" "}
          {plan.trust.untrusted_fields.length} campos. El plan no se ha ejecutado; cualquier
          adaptador externo debe validar el esquema y aplicar sus propias políticas.
        </p>
      </section>
    </section>
  );
}
