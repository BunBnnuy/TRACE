import { useCallback, useRef } from "react";
import {
  IncidentExport,
  type ExportIncidentHandler,
  type IncidentExportSelectionHandler,
  type IncidentPrivacyScreenshotLoader,
} from "../features/incident-export";
import type {
  ReviewableSession,
  ReviewImageResource,
  ScreenshotImageLoader,
  SessionReviewDraft,
} from "../features/review";
import type { SavedApplicationLogs } from "../features/logs";
import type {
  IncidentExportResult,
  IncidentExportSelection,
} from "../features/incident-export";
import { chooseIncidentDestination, exportIncident } from "../lib/incident";
import {
  loadReviewScreenshotDetails,
  type ReviewScreenshotDetails,
} from "../lib/review";

interface IncidentExportSectionProps {
  token: string;
  session: ReviewableSession;
  savedReview: SessionReviewDraft | null;
  savedLogs: SavedApplicationLogs | null;
  hasPendingReviewChanges: boolean;
  onSelectionChange?: IncidentExportSelectionHandler;
  onExported?: (result: IncidentExportResult, selection: IncidentExportSelection) => void;
}

/**
 * Conecta `IncidentExport` con la sesión abierta por token, la revisión
 * persistida y el backend Tauri real. Las rutas viven solo en el backend.
 */
export function IncidentExportSection({
  token,
  session,
  savedReview,
  savedLogs,
  hasPendingReviewChanges,
  onSelectionChange,
  onExported,
}: IncidentExportSectionProps) {
  const screenshotCacheRef = useRef(new Map<string, Promise<ReviewScreenshotDetails>>());

  const handleChooseDestination = useCallback(() => chooseIncidentDestination(), []);
  const handleExportIncident = useCallback<ExportIncidentHandler>(
    (submission) => exportIncident(token, submission),
    [token],
  );
  const loadDetails = useCallback(
    (screenshotId: string): Promise<ReviewScreenshotDetails> => {
      const existing = screenshotCacheRef.current.get(screenshotId);
      if (existing) return existing;
      const pending = loadReviewScreenshotDetails(token, screenshotId);
      screenshotCacheRef.current.set(screenshotId, pending);
      void pending.catch(() => {
        if (screenshotCacheRef.current.get(screenshotId) === pending) {
          screenshotCacheRef.current.delete(screenshotId);
        }
      });
      return pending;
    },
    [token],
  );
  const loadThumbnail = useCallback<ScreenshotImageLoader>(
    async (screenshotId): Promise<ReviewImageResource> => {
      const details = await loadDetails(screenshotId);
      return { url: details.dataUrl };
    },
    [loadDetails],
  );
  const loadPrivacyScreenshot = useCallback<IncidentPrivacyScreenshotLoader>(
    async (screenshotId) => {
      const details = await loadDetails(screenshotId);
      const catalog = session.screenshots.find((shot) => shot.id === screenshotId);
      const width = details.width ?? catalog?.width;
      const height = details.height ?? catalog?.height;
      if (width === undefined || height === undefined) {
        throw new Error("La captura no declara dimensiones verificadas.");
      }
      return { url: details.dataUrl, width, height };
    },
    [loadDetails, session.screenshots],
  );

  return (
    <IncidentExport
      session={session}
      review={savedReview}
      savedLogs={savedLogs}
      hasPendingReviewChanges={hasPendingReviewChanges}
      loadScreenshotThumbnail={loadThumbnail}
      loadPrivacyScreenshot={loadPrivacyScreenshot}
      onChooseDestination={handleChooseDestination}
      onExportIncident={handleExportIncident}
      onSelectionChange={onSelectionChange}
      onExported={onExported}
      heading="Exportar incidente"
      className="review-page__incident-export"
    />
  );
}
