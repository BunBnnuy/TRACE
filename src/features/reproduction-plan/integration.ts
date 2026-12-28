/**
 * Interfaz pública del visor del plan de reproducción declarativo.
 *
 * El componente no importa Tauri ni el backend, no lee archivos, no abre
 * diálogos y no ejecuta acciones: solo presenta un plan ya validado e informa
 * del resultado de guardar sus documentos. El anfitrión aporta el token opaco
 * del paquete, la sesión y la selección vigente, y traduce los callbacks a los
 * comandos Rust de `trace-repro`.
 */

import type {
  PublishedReproductionPlan,
  ReproductionPlanPayload,
} from "./contract";

/** Acción explícita para guardar Markdown y JSON junto al paquete exportado. */
export type SaveReproductionPlanHandler = () => void | Promise<void>;

export interface ReproductionPlanPreviewProps {
  /** Plan validado y metadatos de `reproduction-plan.md` y `reproduction-plan.json`. */
  payload: ReproductionPlanPayload;
  /** `true` mientras el backend publica los archivos; deshabilita el botón. */
  saving?: boolean;
  /** Resultado ya publicado, si el guardado se completó. */
  saved?: PublishedReproductionPlan | null;
  /** Error estático traducido del último intento de guardado. */
  saveError?: string | null;
  /** Callback del botón «Guardar plan junto al paquete». */
  onSave: SaveReproductionPlanHandler;
  /** Título visible; por defecto «Plan de reproducción declarativo». */
  heading?: string;
  /** Clase CSS adicional para la raíz `.trace-repro`. */
  className?: string;
}
