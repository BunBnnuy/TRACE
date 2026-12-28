import type {
  InteractionSessionV02,
  InteractionTimelineEvent,
  ReviewableSession,
  ScreenshotReference,
  SessionReviewDraft,
  UiaInteractionSession,
  UiaTimelineEvent,
} from "../../src/features/review";
import type {
  IncidentExportResult,
  IncidentExportedLogEntry,
  IncidentExportedScreenshot,
} from "../../src/features/incident-export";

export const SYNTHETIC_SESSION_ID = "TRACE-20261228-101500";
export const SYNTHETIC_V03_SESSION_ID = "TRACE-20261228-101600";

export const SHA_A = "aa".repeat(32);
export const SHA_B = "bb".repeat(32);
export const SHA_C = "cc".repeat(32);
export const SHA_D = "dd".repeat(32);
export const SHA_E = "ee".repeat(32);
export const ZIP_SHA = "12".repeat(32);

function makeScreenshot(
  id: string,
  path: string,
  caption: string,
  sha256: string,
): ScreenshotReference {
  return { id, path, caption, width: 4, height: 4, sha256 };
}

const DEFAULT_V02_SCREENSHOTS: ScreenshotReference[] = [
  makeScreenshot("cap-b", "capturas/02-b.png", "Captura B sintética", SHA_B),
  makeScreenshot("cap-a", "capturas/01-a.png", "Captura A sintética", SHA_A),
  makeScreenshot("cap-c", "capturas/03-c.png", "Captura C sintética", SHA_C),
];

export interface SyntheticV02Options {
  sessionId?: string;
  capturedAt?: string;
  title?: string;
  screenshots?: ScreenshotReference[];
  events?: InteractionTimelineEvent[];
}

export function createV02Session(options: SyntheticV02Options = {}): InteractionSessionV02 {
  const screenshots = options.screenshots ?? DEFAULT_V02_SCREENSHOTS;
  const autoEvents: InteractionTimelineEvent[] = [
    {
      at_ms: 0,
      event: { type: "marker", kind: "start", label: "Inicio sintético" },
    },
    ...screenshots.map((screenshot, index) => ({
      at_ms: index * 50,
      event: { type: "screenshot" as const, screenshot_id: screenshot.id },
    })),
    {
      at_ms: screenshots.length * 50 + 50,
      event: { type: "marker", kind: "end", label: "Fin sintético" },
    },
  ];
  return {
    contract_version: "0.2",
    session_id: options.sessionId ?? SYNTHETIC_SESSION_ID,
    title: options.title ?? "Sesión manual · App sintética",
    captured_at: options.capturedAt ?? "2026-12-28T10:15:00.000Z",
    environment: { os_version: "Windows 10.0", os_build: "26300" },
    application: { name: "app-sintetica.exe", executable: "app-sintetica.exe" },
    capture_policy: {
      minimum_log_level: "info",
      max_uia_nodes: 100,
      redact_secrets: true,
    },
    interaction_policy: {
      buttons: ["left", "right"],
      target_scope: "target_and_children",
      relative_coordinates: true,
      collects_keyboard: false,
      collects_text: false,
      collects_clipboard: false,
      collects_pointer_path: false,
    },
    screenshots,
    events: options.events ?? autoEvents,
  };
}

export interface SyntheticV03Options {
  sessionId?: string;
  capturedAt?: string;
  title?: string;
  screenshots?: ScreenshotReference[];
}

const DEFAULT_V03_SCREENSHOT = makeScreenshot(
  "cap-v3",
  "capturas/v3.png",
  "Captura v0.3 sintética",
  SHA_D,
);

export function createV03Session(options: SyntheticV03Options = {}): UiaInteractionSession {
  const screenshots = options.screenshots ?? [DEFAULT_V03_SCREENSHOT];
  const events: UiaTimelineEvent[] = [
    {
      event_id: "evt_0001",
      at_ms: 0,
      event: { type: "marker", kind: "start", label: "Inicio sintético v0.3" },
    },
    ...screenshots.map((screenshot, index) => ({
      event_id: `evt_${String(index + 2).padStart(4, "0")}`,
      at_ms: index * 50,
      event: { type: "screenshot" as const, screenshot_id: screenshot.id },
    })),
    {
      event_id: `evt_${String(screenshots.length + 2).padStart(4, "0")}`,
      at_ms: screenshots.length * 50 + 50,
      event: { type: "marker", kind: "end", label: "Fin sintético v0.3" },
    },
  ];
  return {
    contract_version: "0.3",
    session_id: options.sessionId ?? SYNTHETIC_V03_SESSION_ID,
    title: options.title ?? "Sesión manual UIA · App sintética",
    captured_at: options.capturedAt ?? "2026-12-28T10:16:00.000Z",
    environment: { os_version: "Windows 10.0", os_build: "26300" },
    application: { name: "app-sintetica.exe", executable: "app-sintetica.exe" },
    capture_policy: {
      minimum_log_level: "info",
      max_uia_nodes: 100,
      redact_secrets: true,
    },
    interaction_policy: {
      buttons: ["left", "right"],
      target_scope: "target_and_children",
      relative_coordinates: true,
      collects_keyboard: false,
      collects_text: false,
      collects_clipboard: false,
      collects_pointer_path: false,
    },
    uia_policy: {
      opt_in: true,
      target_scope: "target_window_and_pid",
      collects_values: false,
      collects_keyboard: false,
      collects_text: false,
      collects_clipboard: false,
      collects_pointer_path: false,
      excludes_sensitive_text: true,
      excludes_passwords: true,
      excludes_editable_field_names: true,
    },
    screenshots,
    events,
  };
}

export function createThumbnailSession(): InteractionSessionV02 {
  return createV02Session({
    screenshots: [
      makeScreenshot("cap-a", "capturas/01-a.png", "Miniatura A", SHA_A),
      makeScreenshot("cap-b", "capturas/02-b.png", "Miniatura B", SHA_B),
      makeScreenshot("cap-c", "capturas/03-c.png", "Miniatura C", SHA_C),
      makeScreenshot("cap-d", "capturas/04-d.png", "Miniatura D", SHA_D),
    ],
  });
}

export function createSessionWithShots(
  sessionId: string,
  shots: Array<{ id: string; path: string; caption: string; sha256: string }>,
): InteractionSessionV02 {
  return createV02Session({
    sessionId,
    screenshots: shots.map((shot) =>
      makeScreenshot(shot.id, shot.path, shot.caption, shot.sha256),
    ),
  });
}

export function createSyntheticReview(
  sessionId: string = SYNTHETIC_SESSION_ID,
  overrides: Partial<SessionReviewDraft> = {},
): SessionReviewDraft {
  return {
    sessionId,
    expected: "Esperado sintético\nsegunda línea",
    observed: "Observado sintético",
    bugMarkers: [
      { eventIndex: 3, atMs: 100, note: "" },
      { eventIndex: 1, atMs: 0, note: "nota sintética" },
    ],
    ...overrides,
  };
}

function exportedScreenshot(
  screenshot: ScreenshotReference,
): IncidentExportedScreenshot {
  return {
    screenshot_id: screenshot.id,
    package_path: screenshot.path,
    width: screenshot.width ?? 4,
    height: screenshot.height ?? 4,
    sha256: screenshot.sha256 ?? SHA_E,
  };
}

export function makeIncidentExportResult(
  session: ReviewableSession,
  selectedScreenshotIds: readonly string[],
  options: {
    zipSha256?: string;
    selectedLogEntries?: readonly IncidentExportedLogEntry[];
  } = {},
): IncidentExportResult {
  const selected = new Set(selectedScreenshotIds);
  const packageDirName = `trace-incident-${session.session_id}`;
  return {
    package_dir: `C:\\host\\salida\\${packageDirName}`,
    package_dir_name: packageDirName,
    package_token: `analysis-package-test-${session.session_id}`,
    zip_path: `C:\\host\\salida\\${packageDirName}.zip`,
    zip_file_name: `${packageDirName}.zip`,
    zip_sha256: options.zipSha256 ?? ZIP_SHA,
    session_id: session.session_id,
    contract_version: session.contract_version,
    selected_screenshots: session.screenshots
      .filter((screenshot) => selected.has(screenshot.id))
      .map(exportedScreenshot),
    selected_log_entries: [...(options.selectedLogEntries ?? [])],
  };
}
