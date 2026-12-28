/**
 * Interfaz pública de integración del panel de detección local de CLIs.
 *
 * El componente no importa App, Tauri ni el backend: el anfitrión inyecta
 * callbacks tipados. Las ubicaciones opcionales solo se eligen mediante el
 * selector nativo del backend y la UI recibe el conteo, nunca rutas.
 */

import type { CliLocationCountView, DiscoveryReport } from "./contract";

export type CliLocationPickerMode = "files" | "folders";

/** Acción explícita de detección: debe devolver el `DiscoveryReport` validado. */
export type DiscoverCliToolsHandler = () =>
  | DiscoveryReport
  | Promise<DiscoveryReport>;

/** Abre el selector nativo en modo archivos o carpetas; `null` si se cancela. */
export type ChooseCliLocationsHandler = (
  mode: CliLocationPickerMode,
) =>
  | CliLocationCountView
  | null
  | Promise<CliLocationCountView | null>;

/** Elimina las ubicaciones explícitas y el último informe privado. */
export type ClearCliLocationsHandler = () =>
  | CliLocationCountView
  | Promise<CliLocationCountView>;

/** Liberación best-effort al desmontar el panel (por ejemplo, al salir de Configuración). */
export type ReleaseCliDiscoveryHandler = () => void | Promise<void>;

export interface CliDiscoveryPanelProps {
  onDiscoverCliTools: DiscoverCliToolsHandler;
  onChooseCliLocations: ChooseCliLocationsHandler;
  onClearCliLocations: ClearCliLocationsHandler;
  onRelease?: ReleaseCliDiscoveryHandler;
  /** Título visible. Por defecto «Detección local de CLIs de IA». */
  heading?: string;
  /** Clase adicional para la raíz `.trace-cli-discovery`. */
  className?: string;
}
