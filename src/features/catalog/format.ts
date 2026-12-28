import {
  CatalogContractError,
  CatalogHostError,
  type PackageContract,
  type ProjectStatus,
  type ProjectStatusFilter,
  type ReferenceKind,
  type ReferenceState,
  type ReferenceStateFilter,
} from "./contract";

export const PROJECT_STATUS_LABELS: Record<ProjectStatus, string> = {
  active: "Activo",
  archived: "Archivado",
};

export const PROJECT_STATUS_FILTER_LABELS: Record<ProjectStatusFilter, string> = {
  active: "Activos",
  archived: "Archivados",
  all: "Todos",
};

export const REFERENCE_KIND_LABELS: Record<ReferenceKind, string> = {
  validated_session_package: "Sesión validada",
  exported_incident_package: "Incidente exportado",
};

export const REFERENCE_STATE_LABELS: Record<ReferenceState, string> = {
  verified: "Verificada",
  missing: "Ausente",
  modified: "Modificada",
};

export const REFERENCE_STATE_FILTER_LABELS: Record<ReferenceStateFilter, string> = {
  all: "Todos los estados",
  verified: "Verificadas",
  missing: "Ausentes",
  modified: "Modificadas",
};

export function contractLabel(version: PackageContract): string {
  return `Contrato v${version}`;
}

const REASON_LABELS: Record<string, string> = {
  missing_root: "No se encontró la carpeta del paquete",
  invalid_root: "La carpeta del paquete ya no es un directorio local seguro",
  missing_session_json: "Falta session.json en el paquete",
  missing_manifest: "Falta manifest.json en el paquete exportado",
  unsafe_session_path: "La ruta interna de session.json no es segura",
  unsafe_manifest_path: "La ruta interna de manifest.json no es segura",
  session_not_regular: "session.json ya no es un archivo regular",
  manifest_not_regular: "manifest.json ya no es un archivo regular",
  session_too_large: "session.json supera el límite de tamaño permitido",
  session_unreadable: "No se pudo leer session.json",
  manifest_unreadable: "No se pudo leer manifest.json",
  contract_version_mismatch: "Cambió la versión de contrato del paquete",
  session_identity_mismatch: "Cambió el identificador de sesión del paquete",
  manifest_digest_mismatch: "Cambió el resumen SHA-256 de manifest.json",
  package_digest_mismatch: "Cambió el resumen SHA-256 del paquete",
  source_session_digest_mismatch: "Cambió el resumen SHA-256 de la sesión de origen",
  kind_mismatch: "Cambió el tipo de paquete registrado",
  unsupported_contract: "El paquete declara un contrato no admitido",
  invalid_counts: "Los recuentos del paquete ya no son coherentes",
};

export function referenceReasonLabel(reason: string): string {
  if (REASON_LABELS[reason]) return REASON_LABELS[reason];
  if (reason.startsWith("unsafe_")) return "El paquete contiene una ruta interna no segura";
  if (reason.startsWith("invalid_")) return "El paquete ya no cumple el contrato esperado";
  return "Motivo estático de integridad";
}

export function formatCatalogTimestamp(value: string): string {
  const date = new Date(value);
  if (Number.isNaN(date.getTime())) return value;
  try {
    return new Intl.DateTimeFormat("es-ES", {
      dateStyle: "short",
      timeStyle: "short",
    }).format(date);
  } catch {
    return value;
  }
}

const CATALOG_ERROR_MESSAGES: Record<string, string> = {
  project_archived:
    "El proyecto está archivado. Restáuralo para editarlo o registrar paquetes; puedes seguir comprobando y desvinculando referencias.",
  path_already_linked:
    "La ruta elegida ya está vinculada con otro contenido en este proyecto. Desvincula primero la referencia anterior antes de volver a registrarla.",
  invalid_session_package:
    "La carpeta elegida no contiene una sesión TRACE válida con contrato v0.2 o v0.3.",
  invalid_incident_package:
    "La carpeta elegida no contiene un paquete de incidente exportado válido.",
  invalid_package_root:
    "La carpeta elegida no es una raíz de paquete local regular y segura.",
  project_not_found: "El proyecto ya no existe en el catálogo local.",
  reference_not_found: "La referencia ya no existe en el catálogo local.",
  database_open:
    "No se pudo abrir la base de datos local del catálogo. No se modificó ningún archivo.",
  database_error:
    "No se pudo completar la operación en la base de datos local del catálogo. Vuelve a intentarlo.",
  unsupported_schema_version:
    "La base de datos del catálogo usa una versión de esquema más reciente que esta aplicación.",
  migration_failed:
    "No se pudo actualizar el esquema de la base de datos del catálogo. Los cambios se revirtieron.",
  interaction_active:
    "Hay una sesión manual grabando o en pausa. Detén la sesión antes de abrir otra sesión en revisión.",
  replay_active:
    "Hay una captura retroactiva en curso. Detenla antes de abrir otra sesión en revisión.",
  reference_not_verified:
    "La referencia no supera la verificación de integridad y no se puede abrir en revisión. Se actualizó su estado en el catálogo.",
  reference_not_reviewable:
    "Solo las sesiones validadas v0.2/v0.3 se pueden abrir en revisión.",
  review_open_failed:
    "No se pudo abrir la sesión verificada en revisión. Comprueba que el paquete sigue disponible.",
  catalog_task_failed:
    "No se pudo completar la operación del catálogo. Vuelve a intentarlo.",
  native_picker_failed:
    "No se pudo abrir el selector nativo de paquetes. Vuelve a intentarlo.",
  native_picker_unavailable:
    "El selector nativo de paquetes solo está disponible en Windows.",
  native_bridge_unavailable:
    "Abre TRACE como aplicación de escritorio para usar el catálogo local de proyectos.",
  review_open_in_progress:
    "Ya se está abriendo un paquete en revisión. Espera a que termine.",
};

export function describeCatalogError(error: unknown, fallback: string): string {
  if (error instanceof CatalogHostError) {
    return CATALOG_ERROR_MESSAGES[error.code] ?? (error.message || fallback);
  }
  if (error instanceof CatalogContractError) {
    return "El motor nativo devolvió una respuesta que no cumple el contrato del catálogo. No se mostraron datos.";
  }
  return fallback;
}

export interface CatalogUiError {
  code: string | null;
  message: string;
}

export function toCatalogUiError(caught: unknown, fallback: string): CatalogUiError {
  if (caught instanceof CatalogHostError) {
    return {
      code: caught.code,
      message: describeCatalogError(caught, fallback),
    };
  }
  if (caught instanceof CatalogContractError) {
    return {
      code: "contract_error",
      message: describeCatalogError(caught, fallback),
    };
  }
  return { code: null, message: fallback };
}

export function describeVerificationSummary(prefix: string, references: readonly { state: ReferenceState }[]): string {
  const verified = references.filter((reference) => reference.state === "verified").length;
  const missing = references.filter((reference) => reference.state === "missing").length;
  const modified = references.filter((reference) => reference.state === "modified").length;
  return `${prefix}: ${references.length} ${references.length === 1 ? "referencia" : "referencias"} · ${verified} ${verified === 1 ? "verificada" : "verificadas"} · ${missing} ${missing === 1 ? "ausente" : "ausentes"} · ${modified} ${modified === 1 ? "modificada" : "modificadas"}.`;
}
