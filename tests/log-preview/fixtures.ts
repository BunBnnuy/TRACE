import type { LogPreview, LogPreviewEntry } from "../../src/features/logs";

const SYNTHETIC_LIMITS = {
  max_bytes_per_file: 2_097_152,
  max_total_bytes: 8_388_608,
  max_line_bytes: 16_384,
  max_entries: 2_000,
  max_sources: 16,
  max_message_chars: 2_000,
} as const;

export function createExactPreview(): LogPreview {
  const entries: LogPreviewEntry[] = [
    {
      entry_id: "log-000001",
      at_ms: 0,
      timestamp_utc: "2026-12-28T10:00:00Z",
      timestamp_offset_minutes: 0,
      level: "info",
      original_level: "INFO",
      source_id: "source-01",
      message: "Inicio de sesión sintética",
      anonymized: false,
      message_truncated: false,
      correlated_evidence: [],
    },
    {
      entry_id: "log-000002",
      at_ms: 1_250,
      timestamp_utc: "2026-12-28T10:00:01.250Z",
      timestamp_offset_minutes: 120,
      level: "warning",
      original_level: "WARN",
      source_id: "source-01",
      message: "Aviso sintético password=[REDACTADO]",
      anonymized: true,
      message_truncated: false,
      correlated_evidence: [
        {
          at_ms: 1_250,
          kind: "action",
          label: "Acción sintética usuario=[DATO]",
        },
      ],
    },
  ];

  return {
    contract_version: "0.1",
    session_id: "sesion-logs-sintetica-01",
    session: {
      started_at_utc: "2026-12-28T10:00:00Z",
      ended_at_utc: "2026-12-28T10:00:10Z",
      duration_ms: 10_000,
    },
    policy: {
      filters: { minimum_level: "info" },
      limits: { ...SYNTHETIC_LIMITS },
    },
    entries,
    sources: [
      {
        source_id: "source-01",
        format: "text",
        status: { state: "processed", truncated: false },
        bytes_read: 180,
        bytes_processed: 180,
        entries_included: 2,
        lines_omitted: 1,
      },
      {
        source_id: "source-02",
        status: { state: "skipped", reason: "non_local_path" },
        bytes_read: 0,
        bytes_processed: 0,
        entries_included: 0,
        lines_omitted: 0,
      },
    ],
    omissions: {
      total: 2,
      by_reason: [
        { reason: "non_local_path", count: 1 },
        { reason: "below_minimum_level", count: 1 },
      ],
      details: [
        { source_id: "source-02", reason: "non_local_path" },
        { source_id: "source-01", line: 3, reason: "below_minimum_level" },
      ],
      details_truncated: false,
    },
    uncertainties: [],
    summary: {
      selected_sources: 2,
      processed_sources: 1,
      skipped_sources: 1,
      truncated_sources: 0,
      bytes_read: 180,
      entries_included: 2,
      lines_omitted: 1,
      source_omissions: 1,
      omitted_total: 2,
      anonymized_entries: 1,
      correlated_entries: 1,
      uncertainty_count: 0,
    },
  };
}

export function createProximityPreview(): LogPreview {
  const manyCandidates = Array.from({ length: 8 }, (_, index) => ({
    at_ms: 3_990 - index * 10,
    kind: (["action", "marker", "screenshot", "uia"] as const)[index % 4],
    label: `Candidato sintético ${index + 1}`,
    delta_ms: 10 + index * 10,
    match_kind: "proximity" as const,
  }));

  const entries: LogPreviewEntry[] = [
    {
      entry_id: "log-000001",
      at_ms: 1_000,
      timestamp_utc: "2026-12-28T10:00:01Z",
      timestamp_offset_minutes: 0,
      level: "error",
      original_level: "ERROR",
      source_id: "source-01",
      message: "Excepción tras clic sintético",
      anonymized: false,
      message_truncated: false,
      correlated_evidence: [
        {
          at_ms: 1_180,
          kind: "log",
          label: "Evento sintético posterior",
          delta_ms: -180,
          match_kind: "proximity",
        },
      ],
    },
    {
      entry_id: "log-000002",
      at_ms: 2_000,
      timestamp_utc: "2026-12-28T10:00:02Z",
      timestamp_offset_minutes: 0,
      level: "warning",
      original_level: "WARN",
      source_id: "source-01",
      message: "Registro con empate sintético",
      anonymized: false,
      message_truncated: false,
      correlated_evidence: [
        {
          at_ms: 2_180,
          kind: "screenshot",
          label: "Captura sintética posterior",
          delta_ms: -180,
          match_kind: "proximity",
          tie: true,
        },
        {
          at_ms: 1_820,
          kind: "action",
          label: "Acción sintética anterior",
          delta_ms: 180,
          match_kind: "proximity",
          tie: true,
        },
      ],
    },
    {
      entry_id: "log-000003",
      at_ms: 3_000,
      timestamp_utc: "2026-12-28T10:00:03Z",
      timestamp_offset_minutes: 0,
      level: "error",
      original_level: "FATAL",
      source_id: "source-02",
      message: "Fallo con evidencia exacta anonimizado [REDACTADO]",
      anonymized: true,
      message_truncated: true,
      correlated_evidence: [
        {
          at_ms: 3_000,
          kind: "marker",
          label: "Marcador sintético exacto",
          label_truncated: true,
          delta_ms: 0,
          match_kind: "exact",
        },
      ],
    },
    {
      entry_id: "log-000004",
      at_ms: 4_000,
      timestamp_utc: "2026-12-28T10:00:04Z",
      timestamp_offset_minutes: 0,
      level: "info",
      original_level: "NOTICE",
      source_id: "source-02",
      message: "Entrada con muchos candidatos sintéticos",
      anonymized: false,
      message_truncated: false,
      correlated_evidence: manyCandidates,
      correlated_evidence_truncated: true,
    },
  ];

  return {
    contract_version: "0.1",
    session_id: "sesion-logs-sintetica-02",
    session: {
      started_at_utc: "2026-12-28T10:00:00Z",
      ended_at_utc: "2026-12-28T10:00:10Z",
      duration_ms: 10_000,
    },
    policy: {
      filters: { minimum_level: "warning" },
      limits: { ...SYNTHETIC_LIMITS },
      proximity_window_ms: 180,
    },
    entries,
    sources: [
      {
        source_id: "source-01",
        format: "text",
        status: { state: "processed", truncated: true, unexamined_bytes: 512 },
        bytes_read: 2_048,
        bytes_processed: 1_536,
        entries_included: 2,
        lines_omitted: 3,
      },
      {
        source_id: "source-02",
        format: "jsonl",
        status: { state: "processed", truncated: false },
        bytes_read: 900,
        bytes_processed: 900,
        entries_included: 2,
        lines_omitted: 0,
      },
      {
        source_id: "source-03",
        status: { state: "skipped", reason: "unsupported_extension" },
        bytes_read: 0,
        bytes_processed: 0,
        entries_included: 0,
        lines_omitted: 0,
      },
    ],
    omissions: {
      total: 4,
      by_reason: [
        { reason: "unsupported_extension", count: 1 },
        { reason: "below_minimum_level", count: 2 },
        { reason: "line_too_long", count: 1 },
      ],
      details: [
        { source_id: "source-03", reason: "unsupported_extension" },
        { source_id: "source-01", line: 1, reason: "below_minimum_level" },
        { source_id: "source-01", line: 2, reason: "below_minimum_level" },
        { source_id: "source-01", line: 8, reason: "line_too_long" },
      ],
      details_truncated: true,
    },
    uncertainties: [
      {
        kind: "source_truncated",
        unexamined_bytes: 512,
        partial_trailing_line_discarded: true,
        source_id: "source-01",
      },
      {
        kind: "unusual_timezone_offset",
        offset_minutes: 900,
        source_id: "source-01",
        line: 2,
        entry_id: "log-000002",
      },
      {
        kind: "submillisecond_timestamp",
        source_id: "source-02",
        line: 3,
        entry_id: "log-000003",
      },
      {
        kind: "level_collapsed",
        original_level: "FATAL",
        normalized_level: "error",
        source_id: "source-02",
        line: 3,
        entry_id: "log-000003",
      },
      {
        kind: "message_truncated",
        max_chars: 2_000,
        source_id: "source-02",
        line: 3,
        entry_id: "log-000003",
      },
      { kind: "total_byte_budget_exhausted" },
      { kind: "max_entries_reached", max_entries: 2_000 },
      { kind: "omission_details_truncated", max_details: 512 },
    ],
    summary: {
      selected_sources: 3,
      processed_sources: 2,
      skipped_sources: 1,
      truncated_sources: 1,
      bytes_read: 2_948,
      entries_included: 4,
      lines_omitted: 3,
      source_omissions: 1,
      omitted_total: 4,
      anonymized_entries: 2,
      correlated_entries: 4,
      uncertainty_count: 8,
    },
  };
}

export function createMalformedPreview(): unknown {
  const preview = createExactPreview();
  return {
    ...preview,
    entries: [
      {
        ...preview.entries[0],
        level: "trace",
      },
    ],
  };
}
