import { CatalogPage, type CatalogInteractionPhase, type OpenVerifiedSessionHandler } from "../features/catalog";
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
  onOpenVerifiedSession: OpenVerifiedSessionHandler;
}

export function ProjectsPage({ interactionPhase, onOpenVerifiedSession }: ProjectsPageProps) {
  return (
    <CatalogPage
      interactionPhase={interactionPhase}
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
