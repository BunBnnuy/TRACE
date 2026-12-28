import type {
  CatalogErrorDto,
  CatalogReference,
  PackageContract,
  Page,
  Project,
  ReferenceKind,
  ReferenceState,
  Registration,
} from "../../src/features/catalog";
import { createV03BundlePayload } from "../review/fixtures";

export const PRIVATE_SENTINELS = [
  "C:\\Usuarios\\PersonaPrivada\\AppData\\Local\\com.trace.qa\\trace-catalog.sqlite3",
  "C:\\Usuarios\\PersonaPrivada\\Paquetes\\TRACE-20261224-101530",
  "RUTA_PRIVADA_9F3A",
  "private_root",
  "privateRoot",
  "PersonaPrivada",
] as const;

const SOURCE_HASH = "a".repeat(64);
const PACKAGE_HASH = "b".repeat(64);
const MANIFEST_HASH = "c".repeat(64);

export function createProject(overrides: Partial<Project> = {}): Project {
  const status = overrides.status ?? "active";
  return {
    id: 1,
    name: "Checkout QA",
    description: "Regresión de pagos",
    environment: "Windows 11 Pro 23H2",
    version: "2.4.0",
    status,
    reference_count: 0,
    created_at: "2026-12-20T09:00:00Z",
    updated_at: "2026-12-24T10:00:00Z",
    archived_at: status === "archived" ? "2026-12-26T12:00:00Z" : null,
    ...overrides,
  };
}

export function createReference(overrides: Partial<CatalogReference> = {}): CatalogReference {
  const state = overrides.state ?? "verified";
  const defaultReason =
    state === "verified"
      ? null
      : state === "missing"
        ? "missing_root"
        : "package_digest_mismatch";
  return {
    id: 101,
    project_id: 1,
    kind: "validated_session_package",
    contract_version: "0.3",
    session_id: "TRACE-20261224-101530",
    source_session_sha256: SOURCE_HASH,
    package_sha256: PACKAGE_HASH,
    manifest_sha256: null,
    captured_at: "2026-12-24T10:15:30Z",
    screenshot_count: 2,
    event_count: 8,
    log_entry_count: 0,
    has_filtered_logs: false,
    state,
    registered_at: "2026-12-24T10:30:00Z",
    checked_at: "2026-12-24T11:00:00Z",
    ...overrides,
    state_reason:
      overrides.state_reason !== undefined ? overrides.state_reason : defaultReason,
  };
}

export function defaultProjects(): Project[] {
  return [
    createProject({ id: 1, name: "Checkout QA", reference_count: 3 }),
    createProject({
      id: 2,
      name: "Devoluciones QA",
      description: "Flujo de devoluciones sintético",
      environment: "Windows 11 QA",
      version: "2.4.1",
    }),
    createProject({
      id: 3,
      name: "Facturación QA",
      description: null,
      environment: "Windows 11 QA",
      version: "3.0.0",
    }),
    createProject({
      id: 4,
      name: "Inventario QA",
      description: "Control de stock sintético",
      environment: "Windows 10 QA",
      version: "1.8.0",
    }),
    createProject({
      id: 5,
      name: "Pedidos QA",
      description: "Alta de pedidos sintética",
      environment: "Windows 11 QA",
      version: "2.5.0",
    }),
    createProject({
      id: 6,
      name: "Portal antiguo",
      description: "Proyecto archivado sintético",
      environment: "Windows 10 22H2",
      version: "0.8.0",
      status: "archived",
      reference_count: 1,
    }),
    createProject({
      id: 7,
      name: "Seguridad QA",
      description: "Revisión de permisos sintética",
      environment: "Windows 11 QA",
      version: "4.2.0",
    }),
  ];
}

export function defaultReferences(): CatalogReference[] {
  return [
    createReference({
      id: 101,
      project_id: 1,
      kind: "validated_session_package",
      contract_version: "0.3",
      session_id: "TRACE-20261224-101530",
      state: "verified",
      screenshot_count: 2,
      event_count: 8,
      checked_at: "2026-12-24T11:00:00Z",
    }),
    createReference({
      id: 102,
      project_id: 1,
      kind: "validated_session_package",
      contract_version: "0.2",
      session_id: "TRACE-20261223-090000",
      state: "missing",
      state_reason: "missing_root",
      screenshot_count: 2,
      event_count: 6,
      package_sha256: "d".repeat(64),
      checked_at: "2026-12-24T11:05:00Z",
    }),
    createReference({
      id: 103,
      project_id: 1,
      kind: "exported_incident_package",
      contract_version: "0.3",
      session_id: "TRACE-INC-20261222",
      state: "modified",
      state_reason: "manifest_digest_mismatch",
      screenshot_count: 1,
      event_count: null,
      log_entry_count: 2,
      has_filtered_logs: true,
      manifest_sha256: MANIFEST_HASH,
      package_sha256: "e".repeat(64),
      checked_at: "2026-12-24T11:10:00Z",
    }),
    createReference({
      id: 104,
      project_id: 6,
      kind: "validated_session_package",
      contract_version: "0.2",
      session_id: "TRACE-ARCHIVADA-02",
      state: "verified",
      screenshot_count: 1,
      event_count: 4,
      package_sha256: "f".repeat(64),
      checked_at: "2026-12-26T12:10:00Z",
    }),
  ];
}

export function createPage<T>(
  items: T[],
  page = 1,
  pageSize = 5,
  totalItems = items.length,
): Page<T> {
  return {
    items,
    page,
    page_size: pageSize,
    total_items: totalItems,
    total_pages: totalItems === 0 ? 0 : Math.ceil(totalItems / pageSize),
  };
}

function clone<T>(value: T): T {
  return JSON.parse(JSON.stringify(value)) as T;
}

function catalogError(code: string, message: string): CatalogErrorDto {
  return { code, message };
}

export interface RegistrationSpec {
  cancel?: boolean;
  deduplicated?: boolean;
  overrides?: Partial<CatalogReference>;
  error?: CatalogErrorDto;
}

export interface CatalogMockBackend {
  handle(command: string, args: unknown): Promise<unknown>;
  queue(kind: "session" | "incident", spec?: RegistrationSpec): void;
  queueReviewSession(sessionId: string): void;
  setReferenceState(id: number, state: ReferenceState, reason?: string | null): void;
  setOpenReviewError(error: unknown): void;
  setUnlinkError(error: unknown): void;
  setSearchError(error: unknown): void;
  snapshot(): { projects: Project[]; references: CatalogReference[] };
}

export interface CatalogMockSeed {
  projects?: Project[];
  references?: CatalogReference[];
}

export function createCatalogBackend(seed: CatalogMockSeed = {}): CatalogMockBackend {
  const projects = clone(seed.projects ?? defaultProjects());
  let references = clone(seed.references ?? defaultReferences());
  let nextProjectId = Math.max(0, ...projects.map((project) => project.id)) + 1;
  let nextReferenceId = Math.max(0, ...references.map((reference) => reference.id)) + 1;
  let openReviewError: unknown = null;
  let unlinkError: unknown = null;
  let searchError: unknown = null;
  let openReviewTokens = 0;
  const reviewSessionQueue: string[] = [];
  const registrationQueues: Record<"session" | "incident", RegistrationSpec[]> = {
    session: [],
    incident: [],
  };

  function projectWithCount(project: Project): Project {
    return clone({
      ...project,
      reference_count: references.filter((reference) => reference.project_id === project.id)
        .length,
    });
  }

  function requireProject(projectId: number): Project {
    const project = projects.find((candidate) => candidate.id === projectId);
    if (!project) {
      throw catalogError("project_not_found", "el proyecto no existe en el catálogo");
    }
    return project;
  }

  function requireReference(referenceId: number): CatalogReference {
    const reference = references.find((candidate) => candidate.id === referenceId);
    if (!reference) {
      throw catalogError("reference_not_found", "la referencia no existe en el catálogo");
    }
    return reference;
  }

  function normalizeInput(input: any): {
    name: string;
    description: string | null;
    environment: string;
    version: string;
  } {
    const name = typeof input?.name === "string" ? input.name.trim() : "";
    const environment = typeof input?.environment === "string" ? input.environment.trim() : "";
    const version = typeof input?.version === "string" ? input.version.trim() : "";
    if (!name || !environment || !version) {
      throw catalogError(
        "invalid_project_field",
        "campo de proyecto inválido: el nombre, el entorno y la versión son obligatorios",
      );
    }
    const rawDescription =
      typeof input?.description === "string" ? input.description.trim() : "";
    return {
      name,
      description: rawDescription.length > 0 ? rawDescription : null,
      environment,
      version,
    };
  }

  function verifyReferenceInternal(reference: CatalogReference): CatalogReference {
    const updated: CatalogReference = {
      ...clone(reference),
      checked_at: "2026-12-28T10:00:00Z",
    };
    references = references.map((candidate) =>
      candidate.id === updated.id ? clone(updated) : candidate,
    );
    return updated;
  }

  function paginate<T>(
    items: T[],
    requestedPage: number | undefined,
    requestedPageSize: number | undefined,
  ): Page<T> {
    const page = requestedPage ?? 1;
    const pageSize = requestedPageSize ?? 20;
    const totalItems = items.length;
    const totalPages = totalItems === 0 ? 0 : Math.ceil(totalItems / pageSize);
    const start = (page - 1) * pageSize;
    return {
      items: items.slice(start, start + pageSize),
      page,
      page_size: pageSize,
      total_items: totalItems,
      total_pages: totalPages,
    };
  }

  function registration(
    kind: "session" | "incident",
    projectId: number,
  ): Registration | null {
    const spec = registrationQueues[kind].shift() ?? {};
    if (spec.error) throw clone(spec.error);
    const project = requireProject(projectId);
    if (project.status === "archived") {
      throw catalogError(
        "project_archived",
        "el proyecto está archivado y no admite esa modificación",
      );
    }
    if (spec.cancel) return null;
    const referenceKind: ReferenceKind =
      kind === "session" ? "validated_session_package" : "exported_incident_package";
    if (spec.deduplicated) {
      const existing = references.find(
        (reference) =>
          reference.project_id === projectId && reference.kind === referenceKind,
      );
      if (existing) {
        return { reference: clone(existing), deduplicated: true };
      }
    }
    const id = nextReferenceId++;
    const contract: PackageContract = "0.3";
    const reference = createReference({
      contract_version: contract,
      session_id:
        kind === "session" ? `TRACE-REG-${id}` : `TRACE-INC-REG-${id}`,
      manifest_sha256: kind === "incident" ? MANIFEST_HASH : null,
      captured_at: kind === "session" ? "2026-12-28T09:00:00Z" : null,
      screenshot_count: kind === "session" ? 2 : 1,
      event_count: kind === "session" ? 5 : null,
      log_entry_count: kind === "incident" ? 1 : 0,
      has_filtered_logs: kind === "incident",
      state: "verified",
      state_reason: null,
      checked_at: null,
      ...spec.overrides,
      id,
      project_id: projectId,
      kind: referenceKind,
    });
    references.push(clone(reference));
    return { reference, deduplicated: false };
  }

  async function handle(command: string, args: unknown): Promise<unknown> {
    const a = (args ?? {}) as Record<string, any>;
    switch (command) {
      case "search_catalog_projects": {
        if (searchError) throw clone(searchError);
        const search = a.search ?? {};
        const text = typeof search.text === "string" ? search.text.trim().toLowerCase() : "";
        const status = search.status ?? "active";
        const textMatches = (project: Project): boolean => {
          if (!text) return true;
          const sessions = references
            .filter((reference) => reference.project_id === project.id)
            .map((reference) => reference.session_id);
          return [
            project.name,
            project.description ?? "",
            project.environment,
            project.version,
            ...sessions,
          ]
            .join(" ")
            .toLowerCase()
            .includes(text);
        };
        const filtered = projects
          .filter((project) => status === "all" || project.status === status)
          .filter(textMatches)
          .sort(
            (left, right) =>
              left.name.localeCompare(right.name, "es", { sensitivity: "base" }) ||
              left.id - right.id,
          )
          .map(projectWithCount);
        return paginate(filtered, search.page, search.page_size);
      }
      case "create_catalog_project": {
        const input = normalizeInput(a.input);
        const now = "2026-12-28T10:00:00Z";
        const created: Project = {
          id: nextProjectId++,
          ...input,
          status: "active",
          reference_count: 0,
          created_at: now,
          updated_at: now,
          archived_at: null,
        };
        projects.push(created);
        return projectWithCount(created);
      }
      case "update_catalog_project": {
        const project = requireProject(a.projectId);
        if (project.status === "archived") {
          throw catalogError(
            "project_archived",
            "el proyecto está archivado y no admite esa modificación",
          );
        }
        const input = normalizeInput(a.input);
        Object.assign(project, input, { updated_at: "2026-12-28T10:05:00Z" });
        return projectWithCount(project);
      }
      case "archive_catalog_project": {
        const project = requireProject(a.projectId);
        if (project.status === "active") {
          const now = "2026-12-28T10:10:00Z";
          project.status = "archived";
          project.archived_at = now;
          project.updated_at = now;
        }
        return projectWithCount(project);
      }
      case "unarchive_catalog_project": {
        const project = requireProject(a.projectId);
        if (project.status === "archived") {
          project.status = "active";
          project.archived_at = null;
          project.updated_at = "2026-12-28T10:15:00Z";
        }
        return projectWithCount(project);
      }
      case "get_catalog_project": {
        return projectWithCount(requireProject(a.projectId));
      }
      case "list_catalog_references": {
        const search = a.search ?? {};
        requireProject(search.project_id);
        const text =
          typeof search.text === "string" ? search.text.trim().toLowerCase() : "";
        const state = search.state ?? "all";
        const filtered = references
          .filter((reference) => reference.project_id === search.project_id)
          .filter((reference) => state === "all" || reference.state === state)
          .filter((reference) => {
            if (!text) return true;
            return (
              reference.session_id.toLowerCase().includes(text) ||
              reference.contract_version.toLowerCase().includes(text)
            );
          })
          .sort((left, right) => left.id - right.id)
          .map(clone);
        return paginate(filtered, search.page, search.page_size);
      }
      case "get_catalog_reference": {
        return clone(requireReference(a.referenceId));
      }
      case "verify_catalog_reference": {
        const reference = requireReference(a.referenceId);
        return clone(verifyReferenceInternal(reference));
      }
      case "verify_catalog_project_references": {
        requireProject(a.projectId);
        const list = references
          .filter((reference) => reference.project_id === a.projectId)
          .sort((left, right) => left.id - right.id)
          .map((reference) => clone(verifyReferenceInternal(reference)));
        return list;
      }
      case "verify_all_catalog_references": {
        return references
          .slice()
          .sort((left, right) => left.id - right.id)
          .map((reference) => clone(verifyReferenceInternal(reference)));
      }
      case "unlink_catalog_reference": {
        if (unlinkError) throw clone(unlinkError);
        const reference = requireReference(a.referenceId);
        references = references.filter((candidate) => candidate.id !== reference.id);
        return {
          reference_id: reference.id,
          project_id: reference.project_id,
          kind: reference.kind,
          session_id: reference.session_id,
          originals_preserved: true,
        };
      }
      case "choose_and_register_catalog_session": {
        return registration("session", a.projectId);
      }
      case "choose_and_register_catalog_incident": {
        return registration("incident", a.projectId);
      }
      case "open_catalog_reference_in_review": {
        if (openReviewError !== null) throw clone(openReviewError);
        const reference = requireReference(a.referenceId);
        if (reference.kind !== "validated_session_package") {
          throw catalogError(
            "reference_not_reviewable",
            "Solo las sesiones validadas se pueden abrir en revisión.",
          );
        }
        if (reference.state !== "verified") {
          throw catalogError(
            "reference_not_verified",
            "La referencia no supera la verificación de integridad y no se puede abrir en revisión.",
          );
        }
        const payload = createV03BundlePayload();
        openReviewTokens += 1;
        const sessionId = reviewSessionQueue.shift();
        if (sessionId) {
          payload.sessionId = sessionId;
          payload.bundleName = sessionId;
          payload.session.session_id = sessionId;
        }
        return { ...payload, token: `token-catalogo-v03-${openReviewTokens}` };
      }
      default:
        throw `Comando de catálogo no simulado en la prueba de UI: ${command}`;
    }
  }

  return {
    handle,
    queue(kind, spec = {}) {
      registrationQueues[kind].push(spec);
    },
    queueReviewSession(sessionId) {
      reviewSessionQueue.push(sessionId);
    },
    setReferenceState(id, state, reason = null) {
      references = references.map((reference) =>
        reference.id === id
          ? {
              ...reference,
              state,
              state_reason: state === "verified" ? null : reason ?? "package_digest_mismatch",
            }
          : reference,
      );
    },
    setOpenReviewError(error) {
      openReviewError = error;
    },
    setUnlinkError(error) {
      unlinkError = error;
    },
    setSearchError(error) {
      searchError = error;
    },
    snapshot() {
      return clone({
        projects: projects.map(projectWithCount),
        references,
      });
    },
  };
}
