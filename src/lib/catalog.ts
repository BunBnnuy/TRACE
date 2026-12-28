import { invoke, isTauri } from "@tauri-apps/api/core";
import {
  CatalogHostError,
  parseCatalogError,
  validateCatalogReference,
  validateCatalogReferences,
  validateProject,
  validateProjectPage,
  validateReferencePage,
  validateRegistration,
  validateUnlinkReceipt,
  type CatalogReference,
  type Page,
  type Project,
  type ProjectInput,
  type ProjectSearch,
  type ReferenceSearch,
  type Registration,
  type UnlinkReceipt,
} from "../features/catalog";
import { parseOpenedReviewBundle, type OpenedReviewBundle } from "./review";

const BRIDGE_UNAVAILABLE =
  "Abre TRACE como aplicación de escritorio para usar el catálogo local de proyectos.";

function requireTauri(): void {
  if (!isTauri()) {
    throw new CatalogHostError("native_bridge_unavailable", BRIDGE_UNAVAILABLE);
  }
}

/**
 * Convierte fallos nativos en errores seguros del contrato.
 *
 * Solo se acepta el DTO `{ code, message }` exacto; un texto crudo del sistema
 * o un objeto con campos extra (por ejemplo una ruta) se sustituye por un
 * mensaje estático.
 */
function normalizeHostError(error: unknown, fallbackMessage: string): CatalogHostError {
  if (error instanceof CatalogHostError) return error;
  const parsed = parseCatalogError(error);
  if (parsed) return parsed;
  return new CatalogHostError("native_bridge_error", fallbackMessage);
}

async function invokeCatalog<T>(
  command: string,
  args: Record<string, unknown> | undefined,
  fallbackMessage: string,
  validate: (payload: unknown) => T,
): Promise<T> {
  requireTauri();
  let payload: unknown;
  try {
    payload = args === undefined ? await invoke<unknown>(command) : await invoke<unknown>(command, args);
  } catch (error) {
    throw normalizeHostError(error, fallbackMessage);
  }
  return validate(payload);
}

export async function searchCatalogProjects(search: ProjectSearch): Promise<Page<Project>> {
  return invokeCatalog(
    "search_catalog_projects",
    { search },
    "No se pudieron cargar los proyectos del catálogo local.",
    validateProjectPage,
  );
}

export async function createCatalogProject(input: ProjectInput): Promise<Project> {
  return invokeCatalog(
    "create_catalog_project",
    { input },
    "No se pudo crear el proyecto en el catálogo local.",
    validateProject,
  );
}

export async function updateCatalogProject(
  projectId: number,
  input: ProjectInput,
): Promise<Project> {
  return invokeCatalog(
    "update_catalog_project",
    { projectId, input },
    "No se pudo actualizar el proyecto en el catálogo local.",
    validateProject,
  );
}

export async function archiveCatalogProject(projectId: number): Promise<Project> {
  return invokeCatalog(
    "archive_catalog_project",
    { projectId },
    "No se pudo archivar el proyecto.",
    validateProject,
  );
}

export async function unarchiveCatalogProject(projectId: number): Promise<Project> {
  return invokeCatalog(
    "unarchive_catalog_project",
    { projectId },
    "No se pudo restaurar el proyecto.",
    validateProject,
  );
}

export async function getCatalogProject(projectId: number): Promise<Project> {
  return invokeCatalog(
    "get_catalog_project",
    { projectId },
    "No se pudo consultar el proyecto en el catálogo local.",
    validateProject,
  );
}

export async function listCatalogReferences(
  search: ReferenceSearch,
): Promise<Page<CatalogReference>> {
  return invokeCatalog(
    "list_catalog_references",
    { search },
    "No se pudieron cargar las referencias del proyecto.",
    validateReferencePage,
  );
}

export async function getCatalogReference(referenceId: number): Promise<CatalogReference> {
  return invokeCatalog(
    "get_catalog_reference",
    { referenceId },
    "No se pudo consultar la referencia en el catálogo local.",
    validateCatalogReference,
  );
}

export async function verifyCatalogReference(referenceId: number): Promise<CatalogReference> {
  return invokeCatalog(
    "verify_catalog_reference",
    { referenceId },
    "No se pudo comprobar la integridad de la referencia.",
    validateCatalogReference,
  );
}

export async function verifyCatalogProjectReferences(
  projectId: number,
): Promise<CatalogReference[]> {
  return invokeCatalog(
    "verify_catalog_project_references",
    { projectId },
    "No se pudieron comprobar las referencias del proyecto.",
    validateCatalogReferences,
  );
}

export async function verifyAllCatalogReferences(): Promise<CatalogReference[]> {
  return invokeCatalog(
    "verify_all_catalog_references",
    undefined,
    "No se pudieron comprobar las referencias registradas.",
    validateCatalogReferences,
  );
}

export async function unlinkCatalogReference(referenceId: number): Promise<UnlinkReceipt> {
  return invokeCatalog(
    "unlink_catalog_reference",
    { referenceId },
    "No se pudo desvincular la referencia del catálogo.",
    validateUnlinkReceipt,
  );
}

async function chooseAndRegister(
  command: "choose_and_register_catalog_session" | "choose_and_register_catalog_incident",
  projectId: number,
  fallbackMessage: string,
): Promise<Registration | null> {
  requireTauri();
  let payload: unknown;
  try {
    payload = await invoke<unknown>(command, { projectId });
  } catch (error) {
    throw normalizeHostError(error, fallbackMessage);
  }
  if (payload === null || payload === undefined) return null;
  return validateRegistration(payload);
}

/** Abre el selector nativo en el backend y registra una única sesión v0.2/v0.3. */
export async function chooseAndRegisterCatalogSession(
  projectId: number,
): Promise<Registration | null> {
  return chooseAndRegister(
    "choose_and_register_catalog_session",
    projectId,
    "No se pudo registrar la sesión seleccionada.",
  );
}

/** Abre el selector nativo en el backend y registra un único paquete exportado. */
export async function chooseAndRegisterCatalogIncident(
  projectId: number,
): Promise<Registration | null> {
  return chooseAndRegister(
    "choose_and_register_catalog_incident",
    projectId,
    "No se pudo registrar el paquete exportado seleccionado.",
  );
}

/**
 * Pide al backend abrir en revisión una sesión verificada por su ID.
 * El backend verifica de nuevo la integridad y resuelve la ruta privada.
 */
export async function openCatalogReferenceInReview(
  referenceId: number,
): Promise<OpenedReviewBundle> {
  requireTauri();
  let payload: unknown;
  try {
    payload = await invoke<unknown>("open_catalog_reference_in_review", { referenceId });
  } catch (error) {
    throw normalizeHostError(
      error,
      "No se pudo abrir la sesión verificada en revisión.",
    );
  }
  return parseOpenedReviewBundle(payload);
}
