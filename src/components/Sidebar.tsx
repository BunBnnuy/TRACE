import { APP_VERSION } from "../config";
import type { AppView } from "../types";
import { IconFolder, IconLock, IconSearch, IconShield, IconTarget, TraceMark } from "./Icons";

interface SidebarProps {
  activeView: AppView;
  reviewDirty: boolean;
  onSelectView: (view: AppView) => void;
}

export function Sidebar({ activeView, reviewDirty, onSelectView }: SidebarProps) {
  return (
    <aside className="sidebar" aria-label="Contexto de la sesión">
      <div className="brand">
        <TraceMark size={44} />
        <div className="brand__text">
          <p className="brand__name">TRACE</p>
          <p className="brand__tagline">Test Reproduction &amp; AI Capture Engine</p>
        </div>
      </div>

      <div className="sidebar__rule" aria-hidden="true" />

      <nav className="app-nav" aria-label="Navegación principal">
        <button
          type="button"
          className={`app-nav__item${activeView === "workspace" ? " app-nav__item--active" : ""}`}
          aria-current={activeView === "workspace" ? "page" : undefined}
          onClick={() => onSelectView("workspace")}
        >
          <span className="app-nav__icon" aria-hidden="true">
            <IconTarget size={15} />
          </span>
          <span className="app-nav__body">
            <span className="app-nav__title">Nueva sesión</span>
            <span className="app-nav__desc">Captura puntual y sesión manual</span>
          </span>
        </button>
        <button
          type="button"
          className={`app-nav__item${activeView === "projects" ? " app-nav__item--active" : ""}`}
          aria-current={activeView === "projects" ? "page" : undefined}
          onClick={() => onSelectView("projects")}
        >
          <span className="app-nav__icon" aria-hidden="true">
            <IconFolder size={15} />
          </span>
          <span className="app-nav__body">
            <span className="app-nav__title">Proyectos</span>
            <span className="app-nav__desc">Catálogo QA local y referencias</span>
          </span>
        </button>
        <button
          type="button"
          className={`app-nav__item${activeView === "review" ? " app-nav__item--active" : ""}`}
          aria-current={activeView === "review" ? "page" : undefined}
          onClick={() => onSelectView("review")}
        >
          <span className="app-nav__icon" aria-hidden="true">
            <IconShield size={15} />
          </span>
          <span className="app-nav__body">
            <span className="app-nav__title">Revisar evidencia</span>
            <span className="app-nav__desc">Abrir paquete local v0.2 / v0.3</span>
          </span>
          {reviewDirty ? <span className="app-nav__dirty">Sin guardar</span> : null}
        </button>
        <button
          type="button"
          className={`app-nav__item${activeView === "settings" ? " app-nav__item--active" : ""}`}
          aria-current={activeView === "settings" ? "page" : undefined}
          onClick={() => onSelectView("settings")}
        >
          <span className="app-nav__icon" aria-hidden="true">
            <IconSearch size={15} />
          </span>
          <span className="app-nav__body">
            <span className="app-nav__title">Configuración</span>
            <span className="app-nav__desc">Detección local de CLIs</span>
          </span>
        </button>
      </nav>

      <section className="journey" aria-labelledby="journey-title">
        <div className="sidebar__label-row">
          <h2 className="eyebrow eyebrow--dark" id="journey-title">
            Flujo de sesión
          </h2>
          <span className="sidebar__prototype">Prototipo</span>
        </div>

        <ol className="journey__list">
          <li className="journey__item journey__item--active" aria-current="step">
            <span className="journey__index" aria-hidden="true">
              01
            </span>
            <div className="journey__body">
              <p className="journey__title">Seleccionar ventana</p>
              <p className="journey__desc">Elige la aplicación objetivo.</p>
            </div>
            <span className="journey__active-dot" aria-hidden="true" />
          </li>

          <li className="journey__item journey__item--available">
            <span className="journey__index" aria-hidden="true">
              02
            </span>
            <div className="journey__body">
              <p className="journey__title">Sesión manual</p>
              <p className="journey__desc">Clics izquierdo/derecho y capturas vinculadas.</p>
              <p className="journey__ready">Disponible</p>
            </div>
          </li>

          <li className="journey__item journey__item--available">
            <span className="journey__index" aria-hidden="true">
              03
            </span>
            <div className="journey__body">
              <p className="journey__title">Captura puntual</p>
              <p className="journey__desc">PNG + session.json y session.md en local.</p>
              <p className="journey__ready">Disponible</p>
            </div>
          </li>

          <li className="journey__item journey__item--available">
            <span className="journey__index" aria-hidden="true">
              04
            </span>
            <div className="journey__body">
              <p className="journey__title">Revisión de sesión</p>
              <p className="journey__desc">Paquete local v0.2/v0.3 y review.json.</p>
              <p className="journey__ready">Disponible</p>
            </div>
          </li>

          <li className="journey__item journey__item--available">
            <span className="journey__index" aria-hidden="true">
              05
            </span>
            <div className="journey__body">
              <p className="journey__title">Captura retroactiva</p>
              <p className="journey__desc">Búfer en memoria, marcador y paquete v0.2/v0.3.</p>
              <p className="journey__ready">Disponible</p>
            </div>
          </li>
        </ol>
      </section>

      <section className="scope-card" aria-label="Alcance del prototipo">
        <div className="scope-card__head">
          <span className="scope-card__icon">
            <IconShield size={16} />
          </span>
          <h2 className="scope-card__title">Alcance actual</h2>
        </div>
        <p className="scope-card__text">
          La sesión manual, la captura puntual, la captura retroactiva opt-in y la revisión local
          de paquetes v0.2/v0.3 están disponibles. La grabación continua sigue planificada.
        </p>
      </section>

      <footer className="sidebar__footer">
        <span>TRACE {APP_VERSION}</span>
        <span>Windows</span>
      </footer>
    </aside>
  );
}
