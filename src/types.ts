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

export type AppView = "workspace" | "projects" | "review" | "settings";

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

export type ReplayPhase = "idle" | "active" | "paused" | "stopping" | "stopped";

export interface ReplayConfigView {
  durationMs: number;
  maxBytes: number;
  maxScreenshotBytes: number;
  maxScreenshots: number;
  maxEvents: number;
  maxPostContextMs: number;
}

export interface ReplayStatsView {
  liveEvents: number;
  liveScreenshots: number;
  livePngBytes: number;
  pendingEvents: number;
  pendingScreenshots: number;
  pendingPngBytes: number;
  retainedEvents: number;
  retainedScreenshots: number;
  retainedPngBytes: number;
}

export interface ReplayHotkeyView {
  configured: string;
  registered: boolean;
  conflict: boolean;
  message: string | null;
}

export interface ReplayPendingView {
  snapshotId: string;
  sessionId: string;
  label: string;
  markedAtMs: number;
  postContextMs: number;
  deadlineAtMs: number | null;
  contextOpen: boolean;
  capturedPostContextMs: number | null;
  unsavedSnapshot: boolean;
  recoveredOnClose: boolean;
}

export interface ReplayExportResult {
  bundleDirectory: string;
  sessionId: string;
  snapshotId: string;
  contractVersion: string;
  sessionJsonPath: string;
  sessionMarkdownPath: string;
  screenshotCount: number;
  clickCount: number;
  eventCount: number;
  markedAtMs: number;
  endedAtMs: number;
  postContextRequestedMs: number;
  postContextCapturedMs: number;
  capturedAt: string;
}

export interface ReplayState {
  phase: ReplayPhase;
  targetTitle: string | null;
  targetHandle: string | null;
  targetProcessId: number | null;
  elapsedMs: number;
  uiaEnabled: boolean;
  recoverUnmarkedOnClose: boolean;
  uiaCaptured: number;
  uiaDegraded: number;
  clicks: number;
  label: string;
  postContextMs: number;
  config: ReplayConfigView;
  stats: ReplayStatsView;
  hotkey: ReplayHotkeyView;
  pending: ReplayPendingView | null;
  stopReason: string | null;
  notice: string | null;
  exported: ReplayExportResult | null;
}

export interface StartReplayRequest {
  handle: string;
  processId: number;
  uiaEnabled?: boolean;
  recoverUnmarkedOnClose?: boolean;
  retentionSeconds?: number;
  maxTotalMb?: number;
  maxScreenshots?: number;
  hotkey?: string;
  label?: string;
  postContextMs?: number;
}

export interface MarkReplayRequest {
  label?: string;
  postContextMs?: number;
}

export interface UpdateReplayOptionsRequest {
  label?: string;
  postContextMs?: number;
  hotkey?: string;
}

export interface SaveReplaySnapshotRequest {
  destination: string;
}

export interface ReplayFormState {
  retentionSeconds: string;
  maxTotalMb: string;
  maxScreenshots: string;
  hotkey: string;
  label: string;
  postContextMs: string;
  uiaEnabled: boolean;
  recoverUnmarkedOnClose: boolean;
}
