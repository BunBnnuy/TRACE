/**
 * Interfaz pública del catálogo de proyectos.
 *
 * El componente no importa Tauri, App ni el backend: el anfitrión inyecta
 * callbacks tipados. Las rutas de los paquetes solo existen en el backend; la
 * UI únicamente envía identificadores, filtros y entradas de proyecto.
 */

import type {
  CatalogReference,
  Page,
  Project,
  ProjectInput,
  ProjectSearch,
  ReferenceSearch,
  Registration,
  UnlinkReceipt,
} from "./contract";

export type CatalogInteractionPhase =
  | "idle"
  | "active"
  | "paused"
  | "stopping"
  | "stopped"
  | "exported";

export type CatalogReplayPhase = "idle" | "active" | "paused" | "stopping" | "stopped";

export type SearchProjectsHandler = (search: ProjectSearch) => Promise<Page<Project>>;
export type CreateProjectHandler = (input: ProjectInput) => Promise<Project>;
export type UpdateProjectHandler = (projectId: number, input: ProjectInput) => Promise<Project>;
export type ProjectLifecycleHandler = (projectId: number) => Promise<Project>;
export type ListReferencesHandler = (search: ReferenceSearch) => Promise<Page<CatalogReference>>;
export type VerifyReferenceHandler = (referenceId: number) => Promise<CatalogReference>;
export type VerifyProjectReferencesHandler = (
  projectId: number,
) => Promise<CatalogReference[]>;
export type VerifyAllReferencesHandler = () => Promise<CatalogReference[]>;
export type UnlinkReferenceHandler = (referenceId: number) => Promise<UnlinkReceipt>;
export type RegisterPackageHandler = (projectId: number) => Promise<Registration | null>;
export type OpenVerifiedSessionHandler = (referenceId: number) => Promise<void>;

export interface CatalogPageProps {
  interactionPhase: CatalogInteractionPhase;
  replayPhase: CatalogReplayPhase;
  onSearchProjects: SearchProjectsHandler;
  onCreateProject: CreateProjectHandler;
  onUpdateProject: UpdateProjectHandler;
  onArchiveProject: ProjectLifecycleHandler;
  onUnarchiveProject: ProjectLifecycleHandler;
  onListReferences: ListReferencesHandler;
  onVerifyReference: VerifyReferenceHandler;
  onVerifyProjectReferences: VerifyProjectReferencesHandler;
  onVerifyAllReferences: VerifyAllReferencesHandler;
  onUnlinkReference: UnlinkReferenceHandler;
  onRegisterSession: RegisterPackageHandler;
  onRegisterIncident: RegisterPackageHandler;
  onOpenVerifiedSession: OpenVerifiedSessionHandler;
  heading?: string;
}

export function interactionBlocksReview(phase: CatalogInteractionPhase): boolean {
  return phase === "active" || phase === "paused" || phase === "stopping";
}

export function replayBlocksReview(phase: CatalogReplayPhase): boolean {
  return phase === "active" || phase === "paused" || phase === "stopping";
}
