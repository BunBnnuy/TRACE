/**
 * Punto de entrada público de `src/features/cli-discovery/`.
 *
 * Panel React reutilizable para la detección local de candidatos CLI descrita
 * por `crates/trace-cli`. No importa App, Tauri ni el backend: el anfitrión
 * aporta los callbacks tipados y conserva las rutas privadas.
 */

export { CliDiscoveryPanel } from "./CliDiscoveryPanel";
export type {
  ChooseCliLocationsHandler,
  ClearCliLocationsHandler,
  CliDiscoveryPanelProps,
  CliLocationPickerMode,
  DiscoverCliToolsHandler,
  ReleaseCliDiscoveryHandler,
} from "./integration";

export {
  CANDIDATE_KINDS,
  CLI_DISCOVERY_CONTRACT_VERSION,
  CLI_DISCOVERY_ERROR_CODES,
  CLI_DISCOVERY_MAX_EXPLICIT_LOCATIONS,
  CLI_TOOLS,
  CliDiscoveryContractError,
  CliDiscoveryHostError,
  DIAGNOSTIC_CODES,
  LOCATION_SOURCES,
  TOOL_STATUSES,
  parseCliDiscoveryError,
  parseDiscoveryReport,
  parseLocationRef,
  validateCliLocationCount,
  validateDiscoveryReport,
} from "./contract";
export type {
  CandidateKind,
  CliCandidate,
  CliDiscoveryError,
  CliDiscoveryErrorCode,
  CliLocationCountView,
  CliTool,
  DiagnosticCode,
  DiscoveryDiagnostic,
  DiscoveryReport,
  DiscoverySummary,
  ExplicitLocationRef,
  ExtensionDescriptor,
  LocationRef,
  PathEntryLocation,
  ToolDiscovery,
  ToolStatus,
} from "./contract";

export {
  CANDIDATE_KIND_LABELS,
  CLI_TOOL_LABELS,
  TOOL_STATUS_LABELS,
  candidateKindDetail,
  candidateKindLabel,
  cliToolLabel,
  describeCliDiscoveryError,
  describeDiagnostic,
  describeDuplicateOrigins,
  formatLocationRef,
  toolStatusLabel,
} from "./format";
