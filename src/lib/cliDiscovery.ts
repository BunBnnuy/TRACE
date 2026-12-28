import { invoke, isTauri } from "@tauri-apps/api/core";
import {
  CliDiscoveryContractError,
  CliDiscoveryHostError,
  parseCliDiscoveryError,
  validateCliLocationCount,
  validateDiscoveryReport,
  type CliLocationCountView,
  type CliLocationPickerMode,
  type DiscoveryReport,
} from "../features/cli-discovery";

const BRIDGE_UNAVAILABLE =
  "Abre TRACE como aplicación de escritorio para usar la detección local de CLIs.";

function requireTauri(): void {
  if (!isTauri()) {
    throw new CliDiscoveryHostError("native_bridge_unavailable");
  }
}

/**
 * Convierte cualquier fallo nativo en un error estático del contrato.
 *
 * Un texto del sistema operativo o un objeto con campos extra no se reenvía
 * nunca a la interfaz: se sustituye por un error de contrato sin detalles.
 */
function normalizeHostError(error: unknown): Error {
  if (
    error instanceof CliDiscoveryHostError ||
    error instanceof CliDiscoveryContractError
  ) {
    return error;
  }
  const parsed = parseCliDiscoveryError(error);
  if (parsed) {
    return new CliDiscoveryHostError(parsed.code, parsed.supplied, parsed.max);
  }
  return new CliDiscoveryContractError(
    "invocación nativa",
    BRIDGE_UNAVAILABLE,
  );
}

/** Acción explícita de detección: solo devuelve el informe validado sin rutas. */
export async function discoverCliTools(): Promise<DiscoveryReport> {
  requireTauri();
  try {
    const payload = await invoke<unknown>("discover_cli_tools");
    return validateDiscoveryReport(payload);
  } catch (error) {
    throw normalizeHostError(error);
  }
}

/** Abre el selector nativo en modo archivos o carpetas y devuelve solo el conteo. */
export async function chooseCliLocations(
  mode: CliLocationPickerMode,
): Promise<CliLocationCountView | null> {
  requireTauri();
  try {
    const payload = await invoke<unknown>("choose_cli_locations", { mode });
    if (payload === null || payload === undefined) return null;
    return validateCliLocationCount(payload);
  } catch (error) {
    throw normalizeHostError(error);
  }
}

/** Descarta las ubicaciones explícitas y el último resultado privado. */
export async function clearCliLocations(): Promise<CliLocationCountView> {
  requireTauri();
  try {
    const payload = await invoke<unknown>("clear_cli_locations");
    return validateCliLocationCount(payload);
  } catch (error) {
    throw normalizeHostError(error);
  }
}

/** Liberación best-effort al salir de la configuración o desmontar la vista. */
export async function releaseCliDiscovery(): Promise<void> {
  if (!isTauri()) return;
  try {
    await invoke("clear_cli_locations");
  } catch {
    // El estado también es solo memoria y se libera al cerrar la aplicación.
  }
}
