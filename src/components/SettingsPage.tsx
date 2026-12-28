import { CliDiscoveryPanel } from "../features/cli-discovery";
import {
  chooseCliLocations,
  clearCliLocations,
  discoverCliTools,
  releaseCliDiscovery,
} from "../lib/cliDiscovery";

export function SettingsPage() {
  return (
    <main className="content">
      <section className="hero" aria-labelledby="settings-page-title">
        <p className="eyebrow">Configuración</p>
        <h1 id="settings-page-title">Detección local de herramientas</h1>
        <p className="hero__lead">
          Configura la búsqueda local de archivos candidatos de CLIs de IA en este equipo.
          Esta vista solo detecta presencia en disco: no ejecuta herramientas, no abre
          credenciales y no activa proveedores, modelos ni conexiones de red. Para el análisis
          con IA, añade aquí el archivo nativo <code>claude.exe</code> o su carpeta: la
          ubicación queda en memoria del backend para resolver Claude Code.
        </p>
      </section>

      <CliDiscoveryPanel
        onDiscoverCliTools={discoverCliTools}
        onChooseCliLocations={chooseCliLocations}
        onClearCliLocations={clearCliLocations}
        onRelease={releaseCliDiscovery}
      />
    </main>
  );
}
