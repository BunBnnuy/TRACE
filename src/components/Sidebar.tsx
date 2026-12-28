import { APP_VERSION } from "../config";
import { IconLock, IconShield, TraceMark } from "./Icons";

export function Sidebar() {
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

          <li className="journey__item journey__item--future">
            <span className="journey__index" aria-hidden="true">
              04
            </span>
            <div className="journey__body">
              <p className="journey__title">Captura retroactiva</p>
              <p className="journey__soon">
                <IconLock size={11} />
                Próximamente
              </p>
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
          La sesión manual y la captura puntual ya guardan evidencia local. La grabación continua
          y la captura retroactiva siguen planificadas.
        </p>
      </section>

      <footer className="sidebar__footer">
        <span>TRACE {APP_VERSION}</span>
        <span>Windows</span>
      </footer>
    </aside>
  );
}
