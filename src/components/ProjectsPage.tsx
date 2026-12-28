import {
  CatalogPage,
  type CatalogInteractionPhase,
  type CatalogReplayPhase,
  type OpenVerifiedSessionHandler,
} from "../features/catalog";
import {
  archiveCatalogProject,
  chooseAndRegisterCatalogIncident,
  chooseAndRegisterCatalogSession,
  createCatalogProject,
  listCatalogReferences,
  searchCatalogProjects,
  unarchiveCatalogProject,
  unlinkCatalogReference,
  updateCatalogProject,
  verifyAllCatalogReferences,
  verifyCatalogProjectReferences,
  verifyCatalogReference,
} from "../lib/catalog";

interface ProjectsPageProps {
  interactionPhase: CatalogInteractionPhase;
  replayPhase: CatalogReplayPhase;
  onOpenVerifiedSession: OpenVerifiedSessionHandler;
}

export function ProjectsPage({
  interactionPhase,
  replayPhase,
  onOpenVerifiedSession,
}: ProjectsPageProps) {
  return (
    <CatalogPage
      interactionPhase={interactionPhase}
      replayPhase={replayPhase}
      onSearchProjects={searchCatalogProjects}
      onCreateProject={createCatalogProject}
      onUpdateProject={updateCatalogProject}
      onArchiveProject={archiveCatalogProject}
      onUnarchiveProject={unarchiveCatalogProject}
      onListReferences={listCatalogReferences}
      onVerifyReference={verifyCatalogReference}
      onVerifyProjectReferences={verifyCatalogProjectReferences}
      onVerifyAllReferences={verifyAllCatalogReferences}
      onUnlinkReference={unlinkCatalogReference}
      onRegisterSession={chooseAndRegisterCatalogSession}
      onRegisterIncident={chooseAndRegisterCatalogIncident}
      onOpenVerifiedSession={onOpenVerifiedSession}
    />
  );
}
