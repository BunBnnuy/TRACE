export const SYNTHETIC_SESSION_ID = "TRACE-20261224-101530";

const SHA_A = "ab".repeat(32);
const SHA_B = "cd".repeat(32);

export function createV02Session() {
  return {
    contract_version: "0.2" as const,
    session_id: SYNTHETIC_SESSION_ID,
    title: "Sesión manual · App sintética",
    captured_at: "2026-12-24T10:15:30.000Z",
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
    screenshots: [
      {
        id: "captura-01",
        path: "screenshots/01-inicial.png",
        caption: "Captura sintética",
        width: 4,
        height: 4,
        sha256: SHA_A,
      },
      {
        id: "captura-02",
        path: "screenshots/02-tras-clic.png",
        caption: "Captura posterior sintética",
        width: 4,
        height: 4,
        sha256: SHA_B,
      },
    ],
    events: [
      {
        at_ms: 0,
        event: { type: "marker" as const, kind: "start" as const, label: "Inicio de la sesión manual" },
      },
      {
        at_ms: 0,
        event: { type: "screenshot" as const, screenshot_id: "captura-01" },
      },
      {
        at_ms: 1250,
        event: {
          type: "click" as const,
          button: "left" as const,
          x: 1,
          y: 2,
          target_width: 4,
          target_height: 4,
          hit: "child" as const,
          before_screenshot_id: "captura-01",
          after_capture: {
            status: "linked" as const,
            screenshot_id: "captura-02",
            captured_at_ms: 1720,
          },
        },
      },
      {
        at_ms: 1720,
        event: { type: "screenshot" as const, screenshot_id: "captura-02" },
      },
      {
        at_ms: 2500,
        event: { type: "marker" as const, kind: "end" as const, label: "Fin de la sesión manual" },
      },
    ],
  };
}

export function createV03Session() {
  return {
    contract_version: "0.3" as const,
    session_id: SYNTHETIC_SESSION_ID,
    title: "Sesión manual · App sintética",
    captured_at: "2026-12-24T10:15:30.000Z",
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
    uia_policy: {
      opt_in: true as const,
      target_scope: "target_window_and_pid" as const,
      collects_values: false as const,
      collects_keyboard: false as const,
      collects_text: false as const,
      collects_clipboard: false as const,
      collects_pointer_path: false as const,
      excludes_sensitive_text: true as const,
      excludes_passwords: true as const,
      excludes_editable_field_names: true as const,
    },
    screenshots: [
      {
        id: "captura-01",
        path: "screenshots/01-inicial.png",
        caption: "Captura sintética",
        width: 4,
        height: 4,
        sha256: SHA_A,
      },
      {
        id: "captura-02",
        path: "screenshots/02-tras-clic.png",
        caption: "Captura posterior sintética",
        width: 4,
        height: 4,
        sha256: SHA_B,
      },
    ],
    events: [
      {
        event_id: "evt_0001",
        at_ms: 0,
        event: { type: "marker" as const, kind: "start" as const, label: "Inicio de la sesión manual" },
      },
      {
        event_id: "evt_0002",
        at_ms: 0,
        event: { type: "screenshot" as const, screenshot_id: "captura-01" },
      },
      {
        event_id: "evt_0003",
        at_ms: 1250,
        event: {
          type: "click" as const,
          button: "left" as const,
          x: 1,
          y: 2,
          target_width: 4,
          target_height: 4,
          hit: "child" as const,
          before_screenshot_id: "captura-01",
          after_capture: {
            status: "linked" as const,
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
          type: "uia_observation" as const,
          click_event_id: "evt_0003",
          status: "captured" as const,
          control: {
            automation_id: "btnSave",
            control_type: "Button" as const,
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
        event: { type: "screenshot" as const, screenshot_id: "captura-02" },
      },
      {
        event_id: "evt_0006",
        at_ms: 2000,
        event: {
          type: "click" as const,
          button: "right" as const,
          x: 0,
          y: 0,
          target_width: 4,
          target_height: 4,
          hit: "target" as const,
          before_screenshot_id: "captura-02",
          after_capture: { status: "ambiguous_overlap" as const },
          uia_observation_id: "evt_0007",
        },
      },
      {
        event_id: "evt_0007",
        at_ms: 2000,
        event: {
          type: "uia_observation" as const,
          click_event_id: "evt_0006",
          status: "timeout" as const,
        },
      },
      {
        event_id: "evt_0008",
        at_ms: 2500,
        event: { type: "marker" as const, kind: "end" as const, label: "Fin de la sesión manual" },
      },
    ],
  };
}

export function createV02BundlePayload() {
  return {
    token: "token-v02-sintetico",
    bundleName: SYNTHETIC_SESSION_ID,
    contractVersion: "0.2",
    sessionId: SYNTHETIC_SESSION_ID,
    session: createV02Session(),
    review: {
      sessionId: SYNTHETIC_SESSION_ID,
      expected: "Guardado previo",
      observed: "",
      bugMarkers: [],
    },
  };
}

export function createV03BundlePayload() {
  return {
    token: "token-v03-sintetico",
    bundleName: SYNTHETIC_SESSION_ID,
    contractVersion: "0.3",
    sessionId: SYNTHETIC_SESSION_ID,
    session: createV03Session(),
    review: null,
  };
}

export function createExportedInteractionState() {
  return {
    phase: "exported",
    destination: "C:\\sintetico\\destino",
    targetTitle: "Ventana sintética",
    targetHandle: "0x123",
    targetProcessId: 42,
    elapsedMs: 2500,
    clicks: 1,
    screenshots: 2,
    initialCaptureAvailable: true,
    notice: null,
    stopReason: "user",
    exported: {
      bundleDirectory: "C:\\sintetico\\destino\\TRACE-20261224-101530",
      sessionId: SYNTHETIC_SESSION_ID,
      sessionJsonPath: "C:\\sintetico\\destino\\TRACE-20261224-101530\\session.json",
      sessionMarkdownPath: "C:\\sintetico\\destino\\TRACE-20261224-101530\\session.md",
      screenshotPaths: [
        "C:\\sintetico\\destino\\TRACE-20261224-101530\\screenshots\\01-inicial.png",
        "C:\\sintetico\\destino\\TRACE-20261224-101530\\screenshots\\02-tras-clic.png",
      ],
      screenshotCount: 2,
      clickCount: 1,
      durationMs: 2500,
      capturedAt: "2026-12-24T10:15:30.000Z",
      contractVersion: "0.2",
      uiaObservationCount: 0,
      uiaCapturedCount: 0,
      uiaDegradedCount: 0,
    },
    uiaEnabled: false,
    uiaCaptured: 0,
    uiaDegraded: 0,
  };
}
