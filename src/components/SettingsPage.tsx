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
          credenciales y no activa proveedores, modelos ni conexiones de red.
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
