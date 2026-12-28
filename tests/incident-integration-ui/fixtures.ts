import type {
  InteractionSessionV02,
  ScreenshotReference,
  SessionReviewDraft,
  UiaInteractionSession,
} from "../../src/features/review";
import type {
  IncidentExportResult,
  IncidentExportedLogEntry,
  IncidentExportedScreenshot,
} from "../../src/features/incident-export";

export const V02_SESSION_ID = "TRACE-20261224-101530";
export const V03_SESSION_ID = "TRACE-20261224-111530";
export const V02_BUNDLE_TOKEN = "token-incidente-v02-sintetico";
export const V03_BUNDLE_TOKEN = "token-incidente-v03-sintetico";
export const ZIP_SHA = "cd".repeat(32);

const SHA_A = "ab".repeat(32);
const SHA_B = "ef".repeat(32);

function screenshot(
  id: string,
  path: string,
  caption: string,
  sha256: string,
): ScreenshotReference {
  return { id, path, caption, width: 4, height: 4, sha256 };
}

const SCREENSHOTS: ScreenshotReference[] = [
  screenshot("captura-01", "screenshots/01-inicial.png", "Captura sintética", SHA_A),
  screenshot(
    "captura-02",
    "screenshots/02-tras-clic.png",
    "Captura posterior sintética",
    SHA_B,
  ),
];

function policyFields() {
  return {
    environment: { os_version: "Windows 10.0", os_build: "26300" },
    application: { name: "app-sintetica.exe", executable: "app-sintetica.exe" },
    capture_policy: {
      minimum_log_level: "info" as const,
      max_uia_nodes: 100,
      redact_secrets: true as const,
    },
    interaction_policy: {
      buttons: ["left", "right"] as ["left", "right"],
      target_scope: "target_and_children" as const,
      relative_coordinates: true as const,
      collects_keyboard: false as const,
      collects_text: false as const,
      collects_clipboard: false as const,
      collects_pointer_path: false as const,
    },
  };
}

export function createV02Session(sessionId: string = V02_SESSION_ID): InteractionSessionV02 {
  return {
    contract_version: "0.2",
    session_id: sessionId,
    title: "Sesión manual · App sintética",
    captured_at: "2026-12-24T10:15:30.000Z",
    ...policyFields(),
    screenshots: SCREENSHOTS,
    events: [
      {
        at_ms: 0,
        event: { type: "marker", kind: "start", label: "Inicio de la sesión manual" },
      },
      {
        at_ms: 0,
        event: { type: "screenshot", screenshot_id: "captura-01" },
      },
      {
        at_ms: 1250,
        event: {
          type: "click",
          button: "left",
          x: 1,
          y: 2,
          target_width: 4,
          target_height: 4,
          hit: "child",
          before_screenshot_id: "captura-01",
          after_capture: {
            status: "linked",
            screenshot_id: "captura-02",
            captured_at_ms: 1720,
          },
        },
      },
      {
        at_ms: 1720,
        event: { type: "screenshot", screenshot_id: "captura-02" },
      },
      {
        at_ms: 2500,
        event: { type: "marker", kind: "end", label: "Fin de la sesión manual" },
      },
    ],
  };
}

export function createV03Session(sessionId: string = V03_SESSION_ID): UiaInteractionSession {
  return {
    contract_version: "0.3",
    session_id: sessionId,
    title: "Sesión manual UIA · App sintética",
    captured_at: "2026-12-24T11:15:30.000Z",
    ...policyFields(),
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
    screenshots: SCREENSHOTS,
    events: [
      {
        event_id: "evt_0001",
        at_ms: 0,
        event: { type: "marker", kind: "start", label: "Inicio de la sesión manual" },
      },
      {
        event_id: "evt_0002",
        at_ms: 0,
        event: { type: "screenshot", screenshot_id: "captura-01" },
      },
      {
        event_id: "evt_0003",
        at_ms: 1250,
        event: {
          type: "click",
          button: "left",
          x: 1,
          y: 2,
          target_width: 4,
          target_height: 4,
          hit: "child",
          before_screenshot_id: "captura-01",
          after_capture: {
            status: "linked",
            screenshot_id: "captura-02",
            captured_at_ms: 1720,
          },
          uia_observation_id: "evt_0004",
        },
      },
      {
        event_id: "evt_0004",
        at_ms: 1300,
        event: {
          type: "uia_observation",
          click_event_id: "evt_0003",
          status: "captured",
          control: {
            automation_id: "btnSave",
            control_type: "Button",
            name: "Guardar cambios",
            state: {
              enabled: true,
              focused: true,
              selected: true,
              expanded: true,
              checked: true,
              offscreen: false,
              read_only: true,
            },
            rect: { x: 0, y: 0, width: 3, height: 2 },
          },
        },
      },
      {
        event_id: "evt_0005",
        at_ms: 1720,
        event: { type: "screenshot", screenshot_id: "captura-02" },
      },
      {
        event_id: "evt_0006",
        at_ms: 2500,
        event: { type: "marker", kind: "end", label: "Fin de la sesión manual" },
      },
    ],
  };
}

export function createV02BundlePayload() {
  return {
    token: V02_BUNDLE_TOKEN,
    bundleName: V02_SESSION_ID,
    contractVersion: "0.2",
    sessionId: V02_SESSION_ID,
    session: createV02Session(),
    review: {
      sessionId: V02_SESSION_ID,
      expected: "Esperado persistido",
      observed: "Observado persistido",
      bugMarkers: [{ eventIndex: 2, atMs: 1250, note: "nota persistida" }],
    } satisfies SessionReviewDraft,
  };
}

export function createV03BundlePayload() {
  return {
    token: V03_BUNDLE_TOKEN,
    bundleName: V03_SESSION_ID,
    contractVersion: "0.3",
    sessionId: V03_SESSION_ID,
    session: createV03Session(),
    review: null,
  };
}

function exportedScreenshot(shot: ScreenshotReference): IncidentExportedScreenshot {
  return {
    screenshot_id: shot.id,
    package_path: shot.path,
    width: shot.width ?? 4,
    height: shot.height ?? 4,
    sha256: shot.sha256 ?? SHA_B,
  };
}

export function createExportResult(
  session: { session_id: string; contract_version: "0.2" | "0.3"; screenshots: ScreenshotReference[] },
  selectedIds: readonly string[],
  selectedLogEntries: readonly IncidentExportedLogEntry[] = [],
  zipSha: string = ZIP_SHA,
): IncidentExportResult {
  const selected = new Set(selectedIds);
  const packageDirName = `trace-incident-${session.session_id}`;
  return {
    package_dir: `C:\\host\\destino\\${packageDirName}`,
    package_dir_name: packageDirName,
    package_token: `analysis-package-test-${session.session_id}`,
    zip_path: `C:\\host\\destino\\${packageDirName}.zip`,
    zip_file_name: `${packageDirName}.zip`,
    zip_sha256: zipSha,
    session_id: session.session_id,
    contract_version: session.contract_version,
    selected_screenshots: session.screenshots
      .filter((shot) => selected.has(shot.id))
      .map(exportedScreenshot),
    selected_log_entries: [...selectedLogEntries],
  };
}
