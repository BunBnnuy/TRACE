import type { DiscoveryReport } from "../../src/features/cli-discovery";

export const PRIVATE_SENTINELS = [
  "C:\\Usuarios\\PersonaPrivada\\AppData\\Local\\Programas\\codex.exe",
  "PersonaPrivada",
  "AppData\\Local\\Programas",
  "token-secreto-123",
  "contenido-sintetico-que-trace-cli-no-debe-leer",
] as const;

export function createInitialReport(): DiscoveryReport {
  return {
    contract_version: "0.1",
    tools: [
      {
        tool: "codex",
        status: "detected",
        selected_candidate_id: "codex-01",
        candidates: [
          {
            candidate_id: "codex-01",
            tool: "codex",
            kind: "executable",
            extension: ".exe",
            origin: { source: "path_entry", index: 0 },
            duplicate_origins: [{ source: "explicit_location", index: 0 }],
            selected: true,
          },
          {
            candidate_id: "codex-02",
            tool: "codex",
            kind: "shim",
            extension: ".cmd",
            origin: { source: "explicit_location", index: 0 },
            selected: false,
          },
        ],
      },
      {
        tool: "opencode",
        status: "detected",
        selected_candidate_id: "opencode-01",
        candidates: [
          {
            candidate_id: "opencode-01",
            tool: "opencode",
            kind: "shim",
            extension: ".cmd",
            origin: { source: "explicit_location", index: 1 },
            selected: true,
          },
        ],
      },
      {
        tool: "claude_code",
        status: "not_found",
        candidates: [],
      },
      {
        tool: "gemini_cli",
        status: "detected",
        selected_candidate_id: "gemini_cli-01",
        candidates: [
          {
            candidate_id: "gemini_cli-01",
            tool: "gemini_cli",
            kind: "executable",
            extension: ".com",
            origin: { source: "path_entry", index: 2 },
            selected: true,
          },
        ],
      },
    ],
    effective_extensions: [
      { extension: ".com", kind: "executable" },
      { extension: ".exe", kind: "executable" },
      { extension: ".cmd", kind: "shim" },
      { extension: ".ps1", kind: "shim" },
    ],
    diagnostics: [
      { code: "path_entry_relative", entry_index: 1 },
      { code: "path_entry_non_local", entry_index: 3 },
      {
        code: "explicit_file_unsupported_extension",
        location_index: 0,
        tool: "claude_code",
      },
      {
        code: "candidate_reparse_point",
        tool: "codex",
        extension: ".cmd",
        source: { source: "explicit_location", index: 1 },
      },
      {
        code: "duplicate_location",
        source: { source: "explicit_location", index: 2 },
        related: { source: "path_entry", index: 0 },
      },
    ],
    summary: {
      detected_tools: 3,
      not_found_tools: 1,
      candidates: 4,
      duplicate_candidate_references: 1,
      diagnostics: 5,
    },
  };
}

export function createRefreshedReport(): DiscoveryReport {
  return {
    contract_version: "0.1",
    tools: [
      {
        tool: "codex",
        status: "detected",
        selected_candidate_id: "codex-01",
        candidates: [
          {
            candidate_id: "codex-01",
            tool: "codex",
            kind: "shim",
            extension: ".cmd",
            origin: { source: "explicit_location", index: 0 },
            selected: true,
          },
        ],
      },
      {
        tool: "opencode",
        status: "not_found",
        candidates: [],
      },
      {
        tool: "claude_code",
        status: "detected",
        selected_candidate_id: "claude_code-01",
        candidates: [
          {
            candidate_id: "claude_code-01",
            tool: "claude_code",
            kind: "executable",
            extension: ".exe",
            origin: { source: "explicit_location", index: 1 },
            selected: true,
          },
        ],
      },
      {
        tool: "gemini_cli",
        status: "not_found",
        candidates: [],
      },
    ],
    effective_extensions: [],
    diagnostics: [{ code: "no_supported_path_extensions" }],
    summary: {
      detected_tools: 2,
      not_found_tools: 2,
      candidates: 2,
      duplicate_candidate_references: 0,
      diagnostics: 1,
    },
  };
}

/** Informe válido en apariencia que añade campos de ruta privados. */
export function createHostileReportWithPaths(): unknown {
  const report = createInitialReport() as unknown as Record<string, unknown>;
  report.path = PRIVATE_SENTINELS[0];
  const tools = report.tools as Array<Record<string, unknown>>;
  const candidates = tools[0].candidates as Array<Record<string, unknown>>;
  candidates[0].path = PRIVATE_SENTINELS[0];
  candidates[0].executable_path = PRIVATE_SENTINELS[0];
  return report;
}
