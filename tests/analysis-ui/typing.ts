/**
 * Comprobaciones de tipado (se validan con `tsc --noEmit`, sin ejecutarse).
 * Cubren los callbacks, la submission confirmada y las props públicas.
 */

import { AnalysisPreview } from "../../src/features/analysis";
import type {
  AnalysisEvidenceNavigation,
  AnalysisPreviewData,
  AnalysisPreviewProps,
  AnalysisRequest,
  AnalysisSubmission,
  ModelResponse,
  NavigateAnalysisEvidenceHandler,
  PrepareAnalysisPreviewHandler,
  RunAnalysisHandler,
} from "../../src/features/analysis";
import {
  LOGS,
  PROVIDERS,
  SESSION_ID,
  SHOTS,
  makePreviewData,
  makeValidResponse,
} from "./fixtures";

const prepareHandler: PrepareAnalysisPreviewHandler = (request, options) => {
  const signal: AbortSignal = options.signal;
  void signal;
  const preview: AnalysisPreviewData = makePreviewData(request);
  return preview;
};

const prepareHandlerAsync: PrepareAnalysisPreviewHandler = async (request, options) => {
  if (options.signal.aborted) throw options.signal.reason;
  return makePreviewData(request);
};

const runHandler: RunAnalysisHandler = (submission, options) => {
  const exactText: string = submission.contextJson;
  void exactText;
  void options.signal;
  const response: ModelResponse = makeValidResponse(submission.request);
  return JSON.stringify(response);
};

const runHandlerObject: RunAnalysisHandler = async (submission: AnalysisSubmission) => {
  return makeValidResponse(submission.request);
};

const describeNavigation = (navigation: AnalysisEvidenceNavigation): string =>
  [
    navigation.evidence_id,
    navigation.kind,
    navigation.source_ref,
    navigation.trust,
    String(navigation.findingIndex),
    String(navigation.citationIndex),
  ].join("|");

const onNavigateEvidence: NavigateAnalysisEvidenceHandler = (navigation) => {
  void describeNavigation(navigation);
};

const props = {
  sessionId: SESSION_ID,
  screenshots: SHOTS,
  logEntries: LOGS,
  providers: PROVIDERS,
  onPreparePreview: prepareHandler,
  onRunAnalysis: runHandler,
  onNavigateEvidence,
  heading: "Vista previa del análisis",
  className: "clase-tipado",
} satisfies AnalysisPreviewProps;

const propsFromAsyncHandlers: AnalysisPreviewProps = {
  ...props,
  onPreparePreview: prepareHandlerAsync,
  onRunAnalysis: runHandlerObject,
};

const emptyRequest: AnalysisRequest = {
  selected_screenshots: [],
  selected_log_entries: [],
};

const component: typeof AnalysisPreview = AnalysisPreview;

// @ts-expect-error: el callback de preparación debe devolver AnalysisPreviewData, no un texto.
const invalidPrepareReturn: PrepareAnalysisPreviewHandler = () => "no es una vista previa";
// @ts-expect-error: la submission exige contextJson exacto y proveedor; no acepta accesos sueltos.
const invalidRunParameter: RunAnalysisHandler = (providerId: string) => makeValidResponse(emptyRequest);
// @ts-expect-error: el componente exige los callbacks de preparación y análisis.
const invalidProps: AnalysisPreviewProps = { sessionId: SESSION_ID, screenshots: SHOTS, logEntries: LOGS, providers: PROVIDERS };

export {
  component,
  emptyRequest,
  invalidPrepareReturn,
  invalidProps,
  invalidRunParameter,
  props,
  propsFromAsyncHandlers,
};
