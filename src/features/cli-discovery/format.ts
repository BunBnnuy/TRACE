/**
 * Presentación en español de los datos ya validados de `trace-cli`.
 *
 * Todos los textos son estáticos o se construyen con nombres canónicos,
 * extensiones admitidas e índices. Nunca se interpola una ruta, un valor de
 * entorno ni un mensaje crudo del sistema operativo.
 */

import {
  CliDiscoveryContractError,
  CliDiscoveryHostError,
  parseCliDiscoveryError,
  type CandidateKind,
  type CliDiscoveryErrorCode,
  type CliTool,
  type DiscoveryDiagnostic,
  type LocationRef,
  type ToolStatus,
} from "./contract";

export const CLI_TOOL_LABELS: Readonly<Record<CliTool, string>> = {
  codex: "Codex",
  opencode: "OpenCode",
  claude_code: "Claude Code",
  gemini_cli: "Gemini CLI",
};

export const CANDIDATE_KIND_LABELS: Readonly<Record<CandidateKind, string>> = {
  executable: "Ejecutable",
  shim: "Shim",
};

export const TOOL_STATUS_LABELS: Readonly<Record<ToolStatus, string>> = {
  detected: "Detectado en disco",
  not_found: "No encontrado en las ubicaciones revisadas",
};

export function cliToolLabel(tool: CliTool): string {
  return CLI_TOOL_LABELS[tool];
}

export function candidateKindLabel(kind: CandidateKind): string {
  return CANDIDATE_KIND_LABELS[kind];
}

export function candidateKindDetail(kind: CandidateKind): string {
  return kind === "executable"
    ? "Clasificado como ejecutable solo por su extensión (.exe o .com); no se comprobó que funcione."
    : "Clasificado como shim solo por su extensión (.cmd, .bat o .ps1); no se abrió, interpretó ni ejecutó.";
}

export function toolStatusLabel(status: ToolStatus): string {
  return TOOL_STATUS_LABELS[status];
}

export function formatLocationRef(origin: LocationRef): string {
  return origin.source === "path_entry"
    ? `PATH (entrada ${origin.index + 1})`
    : `Ubicación explícita ${origin.index + 1}`;
}

export function describeDuplicateOrigins(origins: readonly LocationRef[]): string {
  if (origins.length === 0) return "";
  return `También referenciado desde ${origins.map(formatLocationRef).join(", ")}`;
}

function pathSubject(entryIndex: number): string {
  return `PATH (entrada ${entryIndex + 1})`;
}

function explicitSubject(locationIndex: number): string {
  return `Ubicación explícita ${locationIndex + 1}`;
}

/** Explica un diagnóstico con texto estático, índices y nombres canónicos. */
export function describeDiagnostic(diagnostic: DiscoveryDiagnostic): string {
  switch (diagnostic.code) {
    case "path_environment_missing":
      return "No se recibió la variable PATH del proceso; solo se revisaron las ubicaciones explícitas añadidas.";
    case "no_supported_path_extensions":
      return "PATHEXT no incluía extensiones admitidas (.exe, .com, .cmd, .bat o .ps1); no se buscaron archivos por extensión dentro de carpetas.";
    case "path_entry_relative":
      return `${pathSubject(diagnostic.entry_index)} se omitió: es una ruta relativa o depende del directorio o la unidad actual.`;
    case "path_entry_non_local":
      return `${pathSubject(diagnostic.entry_index)} se omitió: apunta a una ubicación de red, dispositivo, URI o unidad remota.`;
    case "path_entry_invalid":
      return `${pathSubject(diagnostic.entry_index)} se omitió: su sintaxis no es válida o el texto no es Unicode.`;
    case "path_entry_not_found":
      return `${pathSubject(diagnostic.entry_index)} se omitió: la carpeta no existe o su unidad local no está accesible.`;
    case "path_entry_not_directory":
      return `${pathSubject(diagnostic.entry_index)} se omitió: existe, pero no es una carpeta.`;
    case "path_entry_reparse_point":
      return `${pathSubject(diagnostic.entry_index)} se omitió: es un enlace simbólico o punto de unión y no se siguió.`;
    case "path_entry_unreadable":
      return `${pathSubject(diagnostic.entry_index)} se omitió: no se pudieron consultar sus metadatos.`;
    case "explicit_location_relative":
      return `${explicitSubject(diagnostic.location_index)} se omitió: es una ruta relativa o depende del directorio o la unidad actual.`;
    case "explicit_location_non_local":
      return `${explicitSubject(diagnostic.location_index)} se omitió: apunta a una ubicación de red, dispositivo, URI o unidad remota.`;
    case "explicit_location_invalid":
      return `${explicitSubject(diagnostic.location_index)} se omitió: su sintaxis no es válida o el texto no es Unicode.`;
    case "explicit_location_not_found":
      return `${explicitSubject(diagnostic.location_index)} se omitió: la ubicación no existe o su unidad local no está accesible.`;
    case "explicit_location_reparse_point":
      return `${explicitSubject(diagnostic.location_index)} se omitió: es un enlace simbólico o punto de unión y no se siguió.`;
    case "explicit_location_unreadable":
      return `${explicitSubject(diagnostic.location_index)} se omitió: no se pudieron consultar sus metadatos.`;
    case "explicit_file_not_regular":
      return `${explicitSubject(diagnostic.location_index)} se omitió: no es un archivo ni una carpeta regular.`;
    case "explicit_file_unsupported_name":
      return `${explicitSubject(diagnostic.location_index)} se omitió: el archivo no tiene el nombre base de Codex, OpenCode, Claude Code ni Gemini CLI.`;
    case "explicit_file_unsupported_extension":
      return `${explicitSubject(diagnostic.location_index)} se omitió: el nombre corresponde a ${cliToolLabel(diagnostic.tool)} pero la extensión no está admitida (.exe, .com, .cmd, .bat o .ps1).`;
    case "duplicate_location":
      return `Origen duplicado: ${formatLocationRef(diagnostic.source)} ya estaba representado por ${formatLocationRef(diagnostic.related)}; se procesó de nuevo solo para registrar referencias repetidas.`;
    case "candidate_not_regular_file":
      return `Candidato ${cliToolLabel(diagnostic.tool)}${diagnostic.extension} en ${formatLocationRef(diagnostic.source)}: la ruta existe pero no es un archivo regular; se omitió.`;
    case "candidate_reparse_point":
      return `Candidato ${cliToolLabel(diagnostic.tool)}${diagnostic.extension} en ${formatLocationRef(diagnostic.source)}: es un enlace simbólico o punto de unión; no se siguió.`;
    case "candidate_unreadable":
      return `Candidato ${cliToolLabel(diagnostic.tool)}${diagnostic.extension} en ${formatLocationRef(diagnostic.source)}: no se pudieron consultar sus metadatos; se omitió.`;
  }
}

function formatCounts(supplied: number | undefined, max: number | undefined): string | null {
  if (supplied === undefined || max === undefined) return null;
  return `se recibieron ${supplied} y el máximo admitido es ${max}`;
}

/**
 * Traduce un error del contrato o del puente a un mensaje estático.
 *
 * Cualquier error desconocido (texto del sistema, objeto con campos extra,
 * ruta privada) usa el mensaje de respaldo y nunca se muestra en crudo.
 */
export function describeCliDiscoveryError(error: unknown, fallback: string): string {
  let code: CliDiscoveryErrorCode | null = null;
  let supplied: number | undefined;
  let max: number | undefined;

  if (error instanceof CliDiscoveryContractError) {
    return fallback;
  }
  if (error instanceof CliDiscoveryHostError) {
    code = error.code;
    supplied = error.supplied;
    max = error.max;
  } else {
    const parsed = parseCliDiscoveryError(error);
    if (!parsed) return fallback;
    code = parsed.code;
    supplied = parsed.supplied;
    max = parsed.max;
  }

  const counts = formatCounts(supplied, max);
  switch (code) {
    case "too_many_path_entries":
      return counts
        ? `PATH contiene demasiadas entradas: ${counts}. Reduce PATH o usa ubicaciones opcionales.`
        : "PATH supera el máximo de entradas admitido por la detección local.";
    case "too_many_explicit_locations":
      return counts
        ? `Se recibieron demasiadas ubicaciones explícitas: ${counts}. Quita alguna antes de volver a intentarlo.`
        : "Se superó el máximo de ubicaciones explícitas admitido.";
    case "too_many_path_ext_entries":
      return counts
        ? `PATHEXT contiene demasiadas entradas: ${counts}. Revisa la variable antes de volver a intentarlo.`
        : "PATHEXT supera el máximo de entradas admitido por la detección local.";
    case "explicit_location_limit_reached":
      return counts
        ? `La selección supera el máximo de ubicaciones explícitas: ${counts}. No se añadió ninguna ubicación nueva.`
        : "La selección supera el máximo de ubicaciones explícitas y no se añadió nada.";
    case "native_location_picker_unavailable":
      return "El selector nativo de ubicaciones no se puede abrir en este entorno.";
    case "native_location_picker_failed":
      return "No se pudo abrir o leer el selector nativo de ubicaciones. Vuelve a intentarlo.";
    case "discovery_task_failed":
      return "La detección local se interrumpió de forma inesperada. Vuelve a intentarlo.";
    case "native_bridge_unavailable":
      return "Abre TRACE como aplicación de escritorio para usar la detección local de CLIs.";
  }
}
