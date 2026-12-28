import type { ReactNode } from "react";
import type { LoadPhase, WindowInfo } from "../types";
import {
  formatTime,
  getAppTone,
  getProcessLabel,
  getWindowInitials,
} from "../lib/windows";
import { IconAlert, IconCheck, IconRefresh, IconSearch, IconWindow, IconX } from "./Icons";

interface WindowPanelProps {
  windows: WindowInfo[];
  filteredWindows: WindowInfo[];
  phase: LoadPhase;
  isRefreshing: boolean;
  errorMessage: string | null;
  lastUpdated: Date | null;
  query: string;
  selectedHandle: string | null;
  selectionLocked?: boolean;
  onQueryChange: (value: string) => void;
  onSelect: (handle: string) => void;
  onRefresh: () => void;
}

const SKELETON_WIDTHS = ["58%", "43%", "66%", "50%", "39%"];

export function WindowPanel({
  windows,
  filteredWindows,
  phase,
  isRefreshing,
  errorMessage,
  lastUpdated,
  query,
  selectedHandle,
  selectionLocked = false,
  onQueryChange,
  onSelect,
  onRefresh,
}: WindowPanelProps) {
  const isReady = phase === "ready";
  const hasQuery = query.trim().length > 0;

  const countLabel = isReady
    ? windows.length === 1
      ? "1 ventana detectada"
      : `${windows.length} ventanas detectadas`
    : "Sin datos";

  let summary: string;
  if (isReady) {
    summary = hasQuery
      ? `${filteredWindows.length} de ${windows.length} ${windows.length === 1 ? "ventana" : "ventanas"}`
      : countLabel;
  } else if (phase === "loading") {
    summary = "Consultando el escritorio…";
  } else {
    summary = "Lista no disponible";
  }

  let updatedLabel = "Sin actualización";
  if (lastUpdated) {
    updatedLabel = `Actualizado a las ${formatTime(lastUpdated)}`;
  }

  let body: ReactNode;

  if (phase === "loading") {
    body = (
      <div className="skeleton-list" role="status" aria-live="polite" aria-label="Cargando ventanas del escritorio">
        {SKELETON_WIDTHS.map((width, index) => (
          <div className="skeleton-row" key={index} aria-hidden="true">
            <span className="skeleton-block skeleton-tile" />
            <span className="skeleton-row__body">
              <span className="skeleton-block skeleton-line skeleton-line--title" style={{ width }} />
              <span className="skeleton-block skeleton-line skeleton-line--meta" />
            </span>
          </div>
        ))}
        <span className="sr-only">Detectando ventanas abiertas en Windows…</span>
      </div>
    );
  } else if (phase === "error") {
    body = (
      <div className="list-state list-state--error" role="alert">
        <span className="list-state__icon" aria-hidden="true">
          <IconAlert size={23} />
        </span>
        <h3 className="list-state__title">No se pudo cargar la lista</h3>
        <p className="list-state__text">
          {errorMessage ?? "El motor nativo no respondió. Vuelve a intentarlo."}
        </p>
        <button type="button" className="button button--outline" onClick={onRefresh} disabled={isRefreshing}>
          <IconRefresh size={15} className={isRefreshing ? "icon-spin" : undefined} />
          Reintentar
        </button>
      </div>
    );
  } else if (windows.length === 0) {
    body = (
      <div className="list-state">
        <span className="list-state__icon" aria-hidden="true">
          <IconWindow size={23} />
        </span>
        <h3 className="list-state__title">No hay ventanas para mostrar</h3>
        <p className="list-state__text">
          Abre o restaura una ventana con título en el escritorio y pulsa Actualizar. TRACE excluye su
          propia ventana, el escritorio y los procesos sin interfaz visible.
        </p>
        <button type="button" className="button button--outline" onClick={onRefresh} disabled={isRefreshing}>
          <IconRefresh size={15} className={isRefreshing ? "icon-spin" : undefined} />
          Actualizar
        </button>
      </div>
    );
  } else if (filteredWindows.length === 0) {
    body = (
      <div className="list-state">
        <span className="list-state__icon" aria-hidden="true">
          <IconSearch size={23} />
        </span>
        <h3 className="list-state__title">Sin coincidencias</h3>
        <p className="list-state__text">
          Ninguna ventana coincide con «{query.trim()}». Prueba con otro título, nombre de proceso o PID.
        </p>
        <button type="button" className="button button--outline" onClick={() => onQueryChange("")}>
          <IconX size={14} />
          Limpiar búsqueda
        </button>
      </div>
    );
  } else {
    body = (
      <div
        className={`window-list${isRefreshing ? " window-list--refreshing" : ""}`}
        aria-label="Ventanas abiertas en Windows"
        aria-busy={isRefreshing}
      >
        {filteredWindows.map((window) => {
          const isSelected = window.handle === selectedHandle;
          const processLabel = getProcessLabel(window);
          const tone = getAppTone(window);

          return (
            <button
              type="button"
              key={window.handle}
              className={`window-row${isSelected ? " window-row--selected" : ""}`}
              aria-pressed={isSelected}
              onClick={() => onSelect(window.handle)}
              disabled={isRefreshing || selectionLocked}
            >
              <span className={`app-tile tone-${tone}`} aria-hidden="true">
                {getWindowInitials(window)}
              </span>

              <span className="window-row__body">
                <span className="window-row__title" title={window.title}>
                  {window.title}
                </span>
                <span className="window-row__meta">
                  <span className="window-row__process" title={processLabel}>
                    {processLabel}
                  </span>
                  <span className="meta-dot" aria-hidden="true" />
                  <span className="window-row__pid">PID {window.processId}</span>
                </span>
              </span>

              {(window.isForeground || window.isMinimized) && (
                <span className="window-row__tags">
                  {window.isForeground && <span className="tag tag--live">En primer plano</span>}
                  {window.isMinimized && <span className="tag tag--warn">Minimizada</span>}
                </span>
              )}

              <span className="selection-indicator" aria-hidden="true">
                <IconCheck size={12} />
              </span>
            </button>
          );
        })}
      </div>
    );
  }

  return (
    <section className="card window-panel" aria-labelledby="windows-title">
      <header className="window-panel__head">
        <div className="window-panel__heading">
          <div className="panel-heading panel-heading--start">
            <h2 id="windows-title">Ventanas abiertas</h2>
            <span className="count-badge" aria-label={countLabel}>
              {isReady ? windows.length : "—"}
            </span>
          </div>
          <p className="panel-subtitle">Aplicaciones con una ventana visible en este escritorio</p>
        </div>

        <button
          type="button"
          className="button button--outline"
          onClick={onRefresh}
          disabled={isRefreshing || phase === "loading"}
          aria-label={isRefreshing ? "Actualizando la lista de ventanas" : "Actualizar la lista de ventanas"}
        >
          <IconRefresh size={15} className={isRefreshing ? "icon-spin" : undefined} />
          <span>{isRefreshing ? "Actualizando…" : "Actualizar"}</span>
        </button>
      </header>

      <div className="window-panel__toolbar">
        <label className="sr-only" htmlFor="window-search">
          Buscar ventanas por título, proceso o PID
        </label>
        <div className="search-field">
          <span className="search-field__icon" aria-hidden="true">
            <IconSearch size={16} />
          </span>
          <input
            id="window-search"
            type="search"
            value={query}
            onChange={(event) => onQueryChange(event.target.value)}
            placeholder="Buscar por título, proceso o PID…"
            autoComplete="off"
            spellCheck={false}
            disabled={!isReady}
          />
          {isReady && query.length > 0 && (
            <button
              type="button"
              className="search-field__clear"
              onClick={() => onQueryChange("")}
              aria-label="Limpiar búsqueda"
            >
              <IconX size={14} />
            </button>
          )}
        </div>
      </div>

      {body}

      <footer className="window-panel__foot">
        <span>{summary}</span>
        <span>{updatedLabel}</span>
      </footer>
    </section>
  );
}
