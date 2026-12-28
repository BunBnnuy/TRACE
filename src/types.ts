export interface WindowInfo {
  handle: string;
  title: string;
  processId: number;
  processName: string | null;
  isMinimized: boolean;
  isForeground: boolean;
  width: number;
  height: number;
}

export type LoadPhase = "loading" | "ready" | "error";

export type AppView = "workspace" | "review" | "settings";

export interface CaptureRequest {
  handle: string;
  processId: number;
  destination: string;
}

export interface CaptureResult {
  bundleDirectory: string;
  sessionId: string;
  sessionJsonPath: string;
  sessionMarkdownPath: string;
  screenshotPath: string;
  width: number;
  height: number;
  sha256: string;
  capturedAt: string;
}

export interface CompletedCapture extends CaptureResult {
  targetTitle: string;
  targetProcessId: number;
}

export type InteractionPhase =
  | "idle"
  | "active"
  | "paused"
  | "stopping"
  | "stopped"
  | "exported";

export type InteractionStopReason =
  | "user"
  | "target_closed"
  | "app_closed"
  | "limit_reached";

export interface InteractionExportResult {
  bundleDirectory: string;
  sessionId: string;
  sessionJsonPath: string;
  sessionMarkdownPath: string;
  screenshotPaths: string[];
  screenshotCount: number;
  clickCount: number;
  durationMs: number;
  capturedAt: string;
  contractVersion: string;
  uiaObservationCount: number;
  uiaCapturedCount: number;
  uiaDegradedCount: number;
}

export interface InteractionState {
  phase: InteractionPhase;
  destination: string | null;
  targetTitle: string | null;
  targetHandle: string | null;
  targetProcessId: number | null;
  elapsedMs: number;
  clicks: number;
  screenshots: number;
  initialCaptureAvailable: boolean;
  notice: string | null;
  stopReason: InteractionStopReason | null;
  exported: InteractionExportResult | null;
  uiaEnabled: boolean;
  uiaCaptured: number;
  uiaDegraded: number;
}

export interface StartInteractionRequest {
  handle: string;
  processId: number;
  destination: string;
  uiaEnabled?: boolean;
}
