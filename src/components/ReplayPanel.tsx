import type {
  ReplayFormState,
  ReplayState,
  WindowInfo,
} from "../types";
import { getProcessLabel } from "../lib/windows";
import {
  IconAlert,
  IconCheck,
  IconDownload,
  IconHistory,
  IconPause,
  IconPlay,
  IconRecord,
  IconRefresh,
  IconShield,
  IconStop,
  IconTarget,
  IconX,
} from "./Icons";

interface ReplayPanelProps {
  selectedWindow: WindowInfo | null;
  state: ReplayState;
  manualActive: boolean;
  isBusy: boolean;
  isSaving: boolean;
  isReviewOpening: boolean;
  errorMessage: string | null;
  uiNotice: string | null;
  form: ReplayFormState;
  onFormChange: (patch: Partial<ReplayFormState>) => void;
  onStart: () => void;
  onPause: () => void;
  onResume: () => void;
  onStop: () => void;
  onDiscard: () => void;
  onMark: () => void;
  onApplyOptions: () => void;
  onDiscardPending: () => void;
  onSave: () => void;
  onReviewExported: () => void;
}

function formatElapsed(ms: number): string {
  const totalTenths = Math.max(0, Math.floor(ms / 100));
  const tenths = totalTenths % 10;
  const totalSeconds = Math.floor(totalTenths / 10);
  const seconds = totalSeconds % 60;
  const minutes = Math.floor(totalSeconds / 60) % 60;
  const hours = Math.floor(totalSeconds / 3600);
  const base = `${String(minutes).padStart(2, "0")}:${String(seconds).padStart(2, "0")}.${tenths}`;
  return hours > 0 ? `${String(hours).padStart(2, "0")}:${base}` : base;
}

function formatBytes(bytes: number): string {
  if (bytes >= 1024 * 1024) {
    return `${(bytes / (1024 * 1024)).toFixed(1)} MiB`;
  }
  if (bytes >= 1024) {
    return `${(bytes / 1024).toFixed(1)} KiB`;
  }
  return `${bytes} B`;
}

function stopReasonText(reason: string | null): string {
  switch (reason) {
    case "target_closed":
      return "Captura detenida: la ventana objetivo se cerró.";
    case "app_closed":
      return "Captura detenida: la aplicación objetivo se cerró.";
    case "target_changed":
      return "Captura detenida: cambió la ventana objetivo.";
    case "user":
      return "Captura detenida por el usuario. La instantánea pendiente sigue disponible.";
    default:
      return "Captura detenida. Ya no se recopilan clics ni capturas.";
  }
}

export function ReplayPanel({
  selectedWindow,
  state,
  manualActive,
  isBusy,
  isSaving,
  isReviewOpening,
  errorMessage,
  uiNotice,
  form,
  onFormChange,
  onStart,
  onPause,
  onResume,
  onStop,
  onDiscard,
  onMark,
  onApplyOptions,
  onDiscardPending,
  onSave,
  onReviewExported,
}: ReplayPanelProps) {
  const isIdle = state.phase === "idle";
  const isActive = state.phase === "active";
  const isPaused = state.phase === "paused";
  const isStopping = state.phase === "stopping";
  const isStopped = state.phase === "stopped";
  const locked = !isIdle;
  const optionsEditable = isIdle || isActive || isPaused;
  const isMinimized = selectedWindow?.isMinimized ?? false;
  const canStart = Boolean(
    isIdle &&
      selectedWindow &&
      !isMinimized &&
      !manualActive &&
      !isBusy &&
      !isSaving,
  );
  const canMark = Boolean(isActive && !state.pending && !isBusy && !isSaving);
  const canApply = Boolean((isActive || isPaused) && !isBusy && !isSaving);
  const targetTitle = !isIdle ? state.targetTitle ?? "Ventana objetivo" : selectedWindow?.title ?? null;
  const targetProcess = !isIdle
    ? state.targetProcessId !== null
      ? `PID ${state.targetProcessId}`
      : null
    : selectedWindow
      ? `${getProcessLabel(selectedWindow)} · PID ${selectedWindow.processId}`
      : null;

  const statusPill = isActive
    ? { label: "Grabando en memoria", className: "pill pill--recording" }
    : isPaused
      ? { label: "En pausa", className: "pill pill--paused" }
      : isStopping
        ? { label: "Deteniendo", className: "pill pill--soon" }
        : isStopped
          ? { label: "Detenida", className: "pill pill--soon" }
          : { label: "Inactiva", className: "pill pill--ready" };

  const hotkeySummary = isActive
    ? state.hotkey.registered
      ? `Atajo activo: ${state.hotkey.configured}`
      : state.hotkey.conflict
        ? `Atajo en conflicto: ${state.hotkey.configured}`
        : `Atajo sin registrar: ${state.hotkey.configured}`
    : isPaused
      ? "Atajo inactivo durante la pausa"
      : isIdle
        ? "El atajo se registra solo al activar la captura"
        : "Atajo desregistrado al detener la captura";

  return (
    <section
      className={`card replay-card${isActive ? " interaction-card--active" : ""}${
        isPaused || isStopped ? " interaction-card--paused" : ""
      }`}
      aria-labelledby="replay-title"
      aria-busy={isBusy || isSaving || isStopping}
      data-replay-phase={state.phase}
    >
      <div className="panel-heading">
        <h2 id="replay-title">Captura retroactiva</h2>
        <span className={statusPill.className}>{statusPill.label}</span>
      </div>

      <p className="capture-card__lead">
        Mantén en memoria una ventana temporal acotada de la ventana seleccionada. No se recopila
        nada hasta que pulses activar; los clics y las capturas periódicas se agrupan en un único
        búfer circular sin escribir archivos.
      </p>

      <div className="capture-form">
        <div className="replay-grid">
          <label className="replay-field">
            <span className="capture-field__label">Retención (segundos)</span>
            <input
              type="number"
              min={1}
              max={600}
              step={1}
              value={form.retentionSeconds}
              disabled={locked || isBusy}
              onChange={(event) => onFormChange({ retentionSeconds: event.target.value })}
            />
          </label>
          <label className="replay-field">
            <span className="capture-field__label">Memoria máxima (MiB)</span>
            <input
              type="number"
              min={1}
              max={256}
              step={1}
              value={form.maxTotalMb}
              disabled={locked || isBusy}
              onChange={(event) => onFormChange({ maxTotalMb: event.target.value })}
            />
          </label>
          <label className="replay-field">
            <span className="capture-field__label">Máximo de capturas</span>
            <input
              type="number"
              min={1}
              max={500}
              step={1}
              value={form.maxScreenshots}
              disabled={locked || isBusy}
              onChange={(event) => onFormChange({ maxScreenshots: event.target.value })}
            />
          </label>
          <label className="replay-field">
            <span className="capture-field__label">Contexto posterior (ms)</span>
            <input
              type="number"
              min={0}
              max={60000}
              step={500}
              value={form.postContextMs}
              disabled={!optionsEditable}
              onChange={(event) => onFormChange({ postContextMs: event.target.value })}
            />
          </label>
        </div>

        <div className="replay-grid">
          <label className="replay-field replay-field--wide">
            <span className="capture-field__label">Etiqueta del bug</span>
            <input
              type="text"
              maxLength={120}
              value={form.label}
              disabled={!optionsEditable}
              onChange={(event) => onFormChange({ label: event.target.value })}
              aria-describedby="replay-hotkey-help"
            />
          </label>
          <label className="replay-field">
            <span className="capture-field__label">Atajo global</span>
            <input
              type="text"
              value={form.hotkey}
              disabled={!optionsEditable}
              placeholder="Ctrl+Alt+B"
              onChange={(event) => onFormChange({ hotkey: event.target.value })}
              aria-describedby="replay-hotkey-help"
            />
          </label>
        </div>

        {(isActive || isPaused) && (
          <div className="replay-options-row">
            <p className="capture-field__help" id="replay-hotkey-help">
              {hotkeySummary}. El atajo usa RegisterHotKey sin hook de teclado; si otra aplicación
              lo ocupa, no se modifica su registro y puedes marcar con el botón.
            </p>
            <button
              type="button"
              className="button button--outline button--compact"
              onClick={onApplyOptions}
              disabled={!canApply}
            >
              Aplicar ajustes
            </button>
          </div>
        )}

        {isIdle && (
          <p className="capture-field__help" id="replay-hotkey-help">
            {hotkeySummary}. El atajo usa RegisterHotKey sin hook de teclado y solo se registra
            mientras la captura retroactiva está activa.
          </p>
        )}

        {(isActive || isPaused) && state.hotkey.message && (
          <div className="interaction-notice" role="status" aria-live="polite">
            <IconAlert size={14} />
            <span>{state.hotkey.message}</span>
          </div>
        )}

        <div className="capture-field">
          <label
            style={{
              display: "flex",
              alignItems: "flex-start",
              gap: "8px",
              cursor: locked || isBusy ? "default" : "pointer",
            }}
          >
            <input
              type="checkbox"
              checked={locked ? state.uiaEnabled : form.uiaEnabled}
              disabled={locked || isBusy}
              onChange={(event) => onFormChange({ uiaEnabled: event.target.checked })}
              aria-describedby="replay-uia-help"
              style={{ marginTop: "2px" }}
            />
            <span className="capture-field__label">
              UI Automation (opcional, opt-in)
            </span>
          </label>
          <p className="capture-field__help" id="replay-uia-help">
            Desactivado por defecto. Reutiliza la consulta UIA acotada de la sesión manual con
            timeout: solo metadatos seguros del control bajo el clic, sin valores, contraseñas ni
            campos editables. Si falla o tarda, la observación se degrada.
          </p>
        </div>

        <div className="capture-field">
          <label
            style={{
              display: "flex",
              alignItems: "flex-start",
              gap: "8px",
              cursor: locked || isBusy ? "default" : "pointer",
            }}
          >
            <input
              type="checkbox"
              checked={locked ? state.recoverUnmarkedOnClose : form.recoverUnmarkedOnClose}
              disabled={locked || isBusy}
              onChange={(event) =>
                onFormChange({ recoverUnmarkedOnClose: event.target.checked })
              }
              aria-describedby="replay-close-recovery-help"
              style={{ marginTop: "2px" }}
            />
            <span className="capture-field__label">
              Recuperar historial sin marcar si se cierra el objetivo (opcional, opt-in)
            </span>
          </label>
          <p className="capture-field__help" id="replay-close-recovery-help">
            Desactivado por defecto: si el objetivo se cierra o se pierde antes de marcar, el
            historial no marcado se descarta y se pierde. Si lo activas solo para esta sesión, ante
            un cierre confirmado de la ventana o del proceso mientras la captura está activa y sin
            marca previa, se congelará en memoria una instantánea acotada etiquetada «Cierre
            detectado» para que decidas si guardarla o descartarla; no se escribe nada
            automáticamente. No se aplica a pausa, cierre durante pausa, parada manual ni cierre de
            TRACE.
          </p>
        </div>

        <p
          className={`capture-target${isMinimized && isIdle ? " capture-target--warn" : ""}`}
          role={isMinimized && isIdle ? "alert" : undefined}
        >
          {isMinimized && isIdle ? <IconAlert size={15} /> : <IconTarget size={14} />}
          {targetTitle ? (
            isMinimized && isIdle ? (
              <span>
                <strong>La ventana seleccionada está minimizada.</strong> Restáurala y actualiza
                la lista para activar la captura retroactiva.
              </span>
            ) : (
              <span>
                Objetivo único: <strong>{targetTitle}</strong>
                {targetProcess ? ` · ${targetProcess}` : ""}
                {!isIdle && state.targetHandle ? ` · ${state.targetHandle}` : ""}
              </span>
            )
          ) : (
            <span>Selecciona una ventana de la lista para activar la captura retroactiva.</span>
          )}
        </p>

        {manualActive && isIdle && (
          <div className="interaction-notice" role="status">
            <IconAlert size={14} />
            <span>
              La sesión manual está abierta. Ciérrala o descártala para activar la captura
              retroactiva.
            </span>
          </div>
        )}

        {(isActive || isPaused || isStopping || isStopped) && (
          <div
            className={`interaction-live interaction-live--${
              isActive ? "recording" : isStopping ? "stopping" : isPaused ? "paused" : "stopped"
            }`}
            role="status"
            aria-live="polite"
          >
            <span className="interaction-live__head">
              {isActive ? (
                <IconRecord size={11} className="interaction-live__record" />
              ) : isPaused || isStopped ? (
                <IconPause size={13} />
              ) : (
                <IconRefresh size={13} className="icon-spin" />
              )}
              <strong>
                {isActive
                  ? "Captura retroactiva grabando · indicador visible"
                  : isPaused
                    ? "Captura retroactiva en pausa · indicador visible"
                    : isStopping
                      ? "Deteniendo captura retroactiva…"
                      : stopReasonText(state.stopReason)}
              </strong>
              <span className="interaction-live__time" aria-label="Tiempo transcurrido">
                {formatElapsed(state.elapsedMs)}
              </span>
            </span>
            <span className="interaction-live__stats">
              {state.clicks} {state.clicks === 1 ? "clic" : "clics"} ·{" "}
              {state.stats.retainedScreenshots} capturas retenidas ·{" "}
              {formatBytes(state.stats.retainedPngBytes)} PNG ·{" "}
              {state.stats.retainedEvents} eventos
              {state.uiaEnabled
                ? ` · UIA: ${state.uiaCaptured} con control · ${state.uiaDegraded} degradadas`
                : ""}
            </span>
          </div>
        )}

        {!isIdle && (
          <div className="replay-budget" aria-label="Límites y retención">
            <span>
              Retención: {Math.round(state.config.durationMs / 1000)} s
            </span>
            <span>
              Límite real: {formatBytes(state.config.maxBytes)} ·{" "}
              {state.config.maxScreenshots} capturas · {state.config.maxEvents} eventos
            </span>
            <span>
              En memoria ahora: {formatBytes(state.stats.retainedPngBytes)} PNG ·{" "}
              {state.stats.retainedScreenshots} capturas · {state.stats.retainedEvents} eventos
            </span>
          </div>
        )}

        {state.pending && (
          <div className="replay-pending" role="status" aria-live="polite">
            <div className="capture-success__head">
              <span className="capture-success__icon" aria-hidden="true">
                <IconHistory size={12} />
              </span>
              <strong>
                {state.pending.recoveredOnClose
                  ? "Instantánea recuperada por cierre"
                  : "Instantánea pendiente"}
              </strong>
              <span className="capture-success__dims">
                {state.pending.snapshotId} · {state.pending.sessionId}
              </span>
            </div>
            <p className="replay-pending__meta">
              Marca: <strong>{state.pending.label}</strong> ·{" "}
              {formatElapsed(state.pending.markedAtMs)} · contexto posterior{" "}
              {state.pending.postContextMs} ms
              {state.pending.contextOpen
                ? " (abierto)"
                : state.pending.capturedPostContextMs !== null
                  ? ` (capturado ${state.pending.capturedPostContextMs} ms)`
                  : ""}
            </p>
            <p className="capture-field__help">
              {state.pending.recoveredOnClose
                ? "La instantánea se conservó en memoria porque se detectó el cierre del objetivo; no se escribió nada automáticamente. Elige una carpeta para guardarla como paquete v0.2/v0.3 compatible con revisión o descártala explícitamente; cancelar el selector no la descarta."
                : "La instantánea sigue en memoria. Elige una carpeta para guardarla como paquete v0.2/v0.3 compatible con revisión; cancelar el selector no la descarta."}
            </p>
            <div className="interaction-controls">
              <button
                type="button"
                className="button button--primary interaction-controls__primary"
                onClick={onSave}
                disabled={isBusy || isSaving}
                aria-busy={isSaving}
              >
                {isSaving ? (
                  <IconRefresh size={15} className="icon-spin" />
                ) : (
                  <IconDownload size={15} />
                )}
                <span>{isSaving ? "Abriendo selector / guardando…" : "Guardar paquete"}</span>
              </button>
              <button
                type="button"
                className="button button--outline"
                onClick={onDiscardPending}
                disabled={isBusy || isSaving}
              >
                <IconX size={13} />
                Descartar captura
              </button>
            </div>
          </div>
        )}

        {state.exported && (
          <div className="capture-success" role="status" aria-live="polite">
            <div className="capture-success__head">
              <span className="capture-success__icon" aria-hidden="true">
                <IconCheck size={12} />
              </span>
              <strong>Paquete retroactivo guardado</strong>
              <span className="capture-success__dims">
                v{state.exported.contractVersion} · {state.exported.clickCount} clics ·{" "}
                {state.exported.screenshotCount} capturas
              </span>
            </div>
            <p className="capture-success__target" title={state.exported.sessionId}>
              Snapshot: {state.exported.snapshotId} · contexto posterior{" "}
              {state.exported.postContextCapturedMs}/{state.exported.postContextRequestedMs} ms
            </p>
            <p className="capture-success__path" title={state.exported.bundleDirectory}>
              {state.exported.bundleDirectory}
            </p>
            <p className="capture-success__files" aria-label="Archivos exportados">
              <span>session.json</span>
              <span>session.md</span>
              <span>screenshots/ ({state.exported.screenshotCount})</span>
            </p>
            <button
              type="button"
              className="button button--primary button--compact capture-success__review"
              onClick={onReviewExported}
              disabled={isBusy || isSaving || isReviewOpening}
              aria-busy={isReviewOpening}
            >
              {isReviewOpening ? (
                <IconRefresh size={13} className="icon-spin" />
              ) : (
                <IconShield size={13} />
              )}
              {isReviewOpening ? "Abriendo revisión…" : "Revisar evidencia retroactiva"}
            </button>
          </div>
        )}

        {state.notice && (
          <div className="interaction-notice" role="status" aria-live="polite">
            <IconAlert size={14} />
            <span>{state.notice}</span>
          </div>
        )}

        {uiNotice && (
          <div className="interaction-notice" role="status" aria-live="polite">
            <IconAlert size={14} />
            <span>{uiNotice}</span>
          </div>
        )}

        {errorMessage && !isBusy && !isSaving && (
          <div className="capture-alert" role="alert">
            <IconAlert size={15} />
            <span>{errorMessage}</span>
          </div>
        )}

        <div className="interaction-controls">
          {isIdle && (
            <button
              type="button"
              className="button button--primary interaction-controls__primary"
              onClick={onStart}
              disabled={!canStart}
              aria-busy={isBusy}
            >
              {isBusy ? (
                <IconRefresh size={15} className="icon-spin" />
              ) : (
                <IconHistory size={15} />
              )}
              <span>{isBusy ? "Activando captura…" : "Activar captura retroactiva"}</span>
            </button>
          )}

          {isActive && (
            <>
              <button
                type="button"
                className="button button--primary interaction-controls__primary"
                onClick={onMark}
                disabled={!canMark}
                aria-busy={isBusy}
              >
                <IconRecord size={14} />
                <span>
                  {state.pending ? "Bug pendiente de guardar" : "Marcar bug"}
                </span>
                <kbd className="replay-kbd">{state.hotkey.configured}</kbd>
              </button>
              <button
                type="button"
                className="button button--outline"
                onClick={onPause}
                disabled={isBusy || isSaving}
              >
                <IconPause size={14} />
                Pausar captura
              </button>
              <button
                type="button"
                className="button button--outline"
                onClick={onStop}
                disabled={isBusy || isSaving}
              >
                <IconStop size={13} />
                Detener captura
              </button>
              <button
                type="button"
                className="button button--danger"
                onClick={onDiscard}
                disabled={isBusy || isSaving}
              >
                <IconX size={13} />
                Descartar sesión
              </button>
            </>
          )}

          {isPaused && (
            <>
              <button
                type="button"
                className="button button--primary interaction-controls__primary"
                onClick={onResume}
                disabled={isBusy || isSaving}
              >
                <IconPlay size={14} />
                Reanudar captura
              </button>
              <button
                type="button"
                className="button button--outline"
                onClick={onStop}
                disabled={isBusy || isSaving}
              >
                <IconStop size={13} />
                Detener captura
              </button>
              <button
                type="button"
                className="button button--danger"
                onClick={onDiscard}
                disabled={isBusy || isSaving}
              >
                <IconX size={13} />
                Descartar sesión
              </button>
            </>
          )}

          {isStopped && (
            <button
              type="button"
              className="button button--outline interaction-controls__primary"
              onClick={onDiscard}
              disabled={isBusy || isSaving}
            >
              <IconX size={13} />
              Descartar sesión y volver a iniciar
            </button>
          )}
        </div>

        <p className="capture-privacy">
          <IconShield size={13} />
          <span>
            Sin recolección antes de activar. Solo clics izquierdo/derecho y capturas dirigidas de
            la ventana seleccionada; sin teclado, texto, portapapeles, ventanas ajenas ni red. El
            historial no crece fuera de los límites configurados y no se escribe nada hasta que
            guardas voluntariamente el paquete.
          </span>
        </p>
      </div>
    </section>
  );
}
