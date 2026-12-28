import { useCallback, useRef } from "react";
import {
  IncidentExport,
  type ExportIncidentHandler,
} from "../features/incident-export";
import type {
  ReviewableSession,
  ReviewImageResource,
  ScreenshotImageLoader,
  SessionReviewDraft,
} from "../features/review";
import type { SavedApplicationLogs } from "../features/logs";
import type { IncidentExportResult } from "../features/incident-export";
import { chooseIncidentDestination, exportIncident } from "../lib/incident";
import { loadReviewScreenshot } from "../lib/review";

interface IncidentExportSectionProps {
  token: string;
  session: ReviewableSession;
  savedReview: SessionReviewDraft | null;
  savedLogs: SavedApplicationLogs | null;
  hasPendingReviewChanges: boolean;
  onExported?: (result: IncidentExportResult) => void;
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
  onExported,
}: IncidentExportSectionProps) {
  const thumbnailCacheRef = useRef(new Map<string, Promise<ReviewImageResource>>());

  const handleChooseDestination = useCallback(() => chooseIncidentDestination(), []);
  const handleExportIncident = useCallback<ExportIncidentHandler>(
    (submission) => exportIncident(token, submission),
    [token],
  );
  const loadThumbnail = useCallback<ScreenshotImageLoader>(
    (screenshotId) => {
      const existing = thumbnailCacheRef.current.get(screenshotId);
      if (existing) return existing;
      const pending = loadReviewScreenshot(token, screenshotId).then((url) => ({ url }));
      thumbnailCacheRef.current.set(screenshotId, pending);
      void pending.catch(() => {
        if (thumbnailCacheRef.current.get(screenshotId) === pending) {
          thumbnailCacheRef.current.delete(screenshotId);
        }
      });
      return pending;
    },
    [token],
  );

  return (
    <IncidentExport
      session={session}
      review={savedReview}
      savedLogs={savedLogs}
      hasPendingReviewChanges={hasPendingReviewChanges}
      loadScreenshotThumbnail={loadThumbnail}
      onChooseDestination={handleChooseDestination}
      onExportIncident={handleExportIncident}
      onExported={onExported}
      heading="Exportar incidente"
      className="review-page__incident-export"
    />
  );
}
