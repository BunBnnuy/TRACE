import { useCallback, useEffect, useId, useRef, useState, type FormEvent } from "react";
import {
  IconAlert,
  IconCheck,
  IconFolder,
  IconHistory,
  IconLock,
  IconRecord,
  IconRefresh,
  IconSearch,
  IconShield,
} from "../../components/Icons";
import {
  DEFAULT_CATALOG_PAGE_SIZE,
  PROJECT_STATUS_FILTERS,
  REFERENCE_STATE_FILTERS,
  validateCatalogReference,
  validateCatalogReferences,
  validateProject,
  validateProjectPage,
  validateReferencePage,
  validateRegistration,
  validateUnlinkReceipt,
  type CatalogReference,
  type Page,
  type Project,
  type ProjectInput,
  type ProjectSearch,
  type ProjectStatusFilter,
  type ReferenceStateFilter,
  type Registration,
} from "./contract";
import {
  PROJECT_STATUS_FILTER_LABELS,
  PROJECT_STATUS_LABELS,
  REFERENCE_KIND_LABELS,
  REFERENCE_STATE_FILTER_LABELS,
  REFERENCE_STATE_LABELS,
  contractLabel,
  describeVerificationSummary,
  formatCatalogTimestamp,
  referenceReasonLabel,
  toCatalogUiError,
  type CatalogUiError,
} from "./format";
import { interactionBlocksReview, replayBlocksReview, type CatalogPageProps } from "./integration";
import "./catalog.css";

const PAGE_SIZE_OPTIONS = [5, 10, 20] as const;

const PENDING_CREATE = "Creando proyecto…";
const PENDING_UPDATE = "Guardando proyecto…";
const PENDING_ARCHIVE = "Archivando proyecto…";
const PENDING_UNARCHIVE = "Restaurando proyecto…";
const PENDING_REGISTER_SESSION = "Esperando la selección nativa de una sesión v0.2/v0.3…";
const PENDING_REGISTER_INCIDENT = "Esperando la selección nativa de un paquete exportado…";
const PENDING_VERIFY_REFERENCE = "Comprobando la integridad de la referencia…";
const PENDING_VERIFY_PROJECT = "Comprobando las referencias del proyecto…";
const PENDING_VERIFY_ALL = "Comprobando todas las referencias registradas…";
const PENDING_UNLINK = "Desvinculando la referencia del catálogo…";
const PENDING_OPEN_REVIEW = "Abriendo la sesión verificada en revisión…";

interface ProjectFormState {
  name: string;
  description: string;
  environment: string;
  version: string;
}

const EMPTY_FORM: ProjectFormState = {
  name: "",
  description: "",
  environment: "",
  version: "",
};

interface ReferenceQuery {
  projectId: number | null;
  text: string | null;
  state: ReferenceStateFilter;
  page: number;
  page_size: number;
}

function normalizeSearch(text: string): string | null {
  const trimmed = text.trim();
  return trimmed.length > 0 ? trimmed : null;
}

function buildProjectSearch(
  text: string,
  status: ProjectStatusFilter,
  page: number,
  pageSize: number,
): ProjectSearch {
  return {
    text: normalizeSearch(text),
    status,
    page,
    page_size: pageSize,
  };
}

function projectMatchesFilter(project: Project, filter: ProjectStatusFilter): boolean {
  return filter === "all" || project.status === filter;
}

export function CatalogPage({
  interactionPhase,
  replayPhase,
  onSearchProjects,
  onCreateProject,
  onUpdateProject,
  onArchiveProject,
  onUnarchiveProject,
  onListReferences,
  onVerifyReference,
  onVerifyProjectReferences,
  onVerifyAllReferences,
  onUnlinkReference,
  onRegisterSession,
  onRegisterIncident,
  onOpenVerifiedSession,
  heading = "Proyectos y referencias",
}: CatalogPageProps) {
  const baseId = useId();
  const formHeadingId = `${baseId}-form`;
  const projectsHeadingId = `${baseId}-projects`;
  const referencesHeadingId = `${baseId}-references`;
  const unlinkTitleId = `${baseId}-unlink-title`;
  const unlinkDescriptionId = `${baseId}-unlink-description`;

  const [form, setForm] = useState<ProjectFormState>(EMPTY_FORM);
  const [editingProjectId, setEditingProjectId] = useState<number | null>(null);

  const [projectSearchText, setProjectSearchText] = useState("");
  const [projectStatusFilter, setProjectStatusFilter] = useState<ProjectStatusFilter>("active");
  const [projectPageSize, setProjectPageSize] = useState(DEFAULT_CATALOG_PAGE_SIZE);
  const [appliedProjectSearch, setAppliedProjectSearch] = useState<ProjectSearch>({
    text: null,
    status: "active",
    page: 1,
    page_size: DEFAULT_CATALOG_PAGE_SIZE,
  });
  const [projectPage, setProjectPage] = useState<Page<Project> | null>(null);
  const [projectsLoading, setProjectsLoading] = useState(true);
  const [selectedProject, setSelectedProject] = useState<Project | null>(null);

  const [referenceSearchText, setReferenceSearchText] = useState("");
  const [referenceStateFilter, setReferenceStateFilter] = useState<ReferenceStateFilter>("all");
  const [referencePageSize, setReferencePageSize] = useState(DEFAULT_CATALOG_PAGE_SIZE);
  const [referenceQuery, setReferenceQuery] = useState<ReferenceQuery>({
    projectId: null,
    text: null,
    state: "all",
    page: 1,
    page_size: DEFAULT_CATALOG_PAGE_SIZE,
  });
  const [referencePage, setReferencePage] = useState<Page<CatalogReference> | null>(null);
  const [referencesLoading, setReferencesLoading] = useState(false);
  const [referenceReloadKey, setReferenceReloadKey] = useState(0);

  const [pending, setPending] = useState<string | null>(null);
  const [error, setError] = useState<CatalogUiError | null>(null);
  const [restoreTarget, setRestoreTarget] = useState<Pick<Project, "id" | "name"> | null>(null);
  const [statusMessage, setStatusMessage] = useState<string | null>(null);
  const [unlinkCandidate, setUnlinkCandidate] = useState<CatalogReference | null>(null);

  const mountedRef = useRef(true);
  const projectRequestRef = useRef(0);
  const referenceRequestRef = useRef(0);
  const preferredProjectRef = useRef<Project | null>(null);
  const selectedProjectId = selectedProject?.id ?? null;

  useEffect(() => {
    mountedRef.current = true;
    return () => {
      mountedRef.current = false;
      projectRequestRef.current += 1;
      referenceRequestRef.current += 1;
    };
  }, []);

  const loadProjects = useCallback(
    async (search: ProjectSearch, preferred: Project | null) => {
      const requestId = ++projectRequestRef.current;
      setProjectsLoading(true);
      try {
        const page = validateProjectPage(await onSearchProjects(search));
        if (!mountedRef.current || requestId !== projectRequestRef.current) return;
        setProjectPage(page);
        setSelectedProject((current) => {
          if (preferred) {
            return page.items.find((item) => item.id === preferred.id) ?? preferred;
          }
          return (
            page.items.find((item) => item.id === current?.id) ??
            page.items[0] ??
            null
          );
        });
      } catch (caught) {
        if (!mountedRef.current || requestId !== projectRequestRef.current) return;
        setError(
          toCatalogUiError(
            caught,
            "No se pudieron cargar los proyectos del catálogo local. Vuelve a intentarlo.",
          ),
        );
      } finally {
        if (mountedRef.current && requestId === projectRequestRef.current) {
          setProjectsLoading(false);
        }
      }
    },
    [onSearchProjects],
  );

  useEffect(() => {
    const preferred = preferredProjectRef.current;
    preferredProjectRef.current = null;
    void loadProjects(appliedProjectSearch, preferred);
  }, [appliedProjectSearch, loadProjects]);

  useEffect(() => {
    if (selectedProjectId === null) {
      setReferencePage(null);
      setReferencesLoading(false);
      return;
    }
    if (referenceQuery.projectId !== selectedProjectId) {
      setReferenceSearchText("");
      setReferenceStateFilter("all");
      setReferencePageSize(DEFAULT_CATALOG_PAGE_SIZE);
      setReferencePage(null);
      setReferencesLoading(true);
      setReferenceQuery({
        projectId: selectedProjectId,
        text: null,
        state: "all",
        page: 1,
        page_size: DEFAULT_CATALOG_PAGE_SIZE,
      });
      return;
    }

    const requestId = ++referenceRequestRef.current;
    setReferencesLoading(true);
    void (async () => {
      try {
        const page = validateReferencePage(
          await onListReferences({
            project_id: selectedProjectId,
            text: referenceQuery.text,
            state: referenceQuery.state,
            page: referenceQuery.page,
            page_size: referenceQuery.page_size,
          }),
        );
        if (!mountedRef.current || requestId !== referenceRequestRef.current) return;
        setReferencePage(page);
      } catch (caught) {
        if (!mountedRef.current || requestId !== referenceRequestRef.current) return;
        setError(
          toCatalogUiError(
            caught,
            "No se pudieron cargar las referencias del proyecto. Vuelve a intentarlo.",
          ),
        );
      } finally {
        if (mountedRef.current && requestId === referenceRequestRef.current) {
          setReferencesLoading(false);
        }
      }
    })();
  }, [selectedProjectId, referenceQuery, referenceReloadKey, onListReferences]);

  const anyBusy = pending !== null || projectsLoading || referencesLoading;
  const manualCaptureBlocked = interactionBlocksReview(interactionPhase);
  const replayCaptureBlocked = replayBlocksReview(replayPhase);
  const recordingBlocked = manualCaptureBlocked || replayCaptureBlocked;
  const captureBlockKind = manualCaptureBlocked
    ? replayCaptureBlocked
      ? "both"
      : "manual"
    : replayCaptureBlocked
      ? "replay"
      : null;
  const formBusy = pending === PENDING_CREATE || pending === PENDING_UPDATE;
  const registerDisabled =
    anyBusy || selectedProject === null || selectedProject.status === "archived";
  const liveMessage =
    pending ??
    (projectsLoading
      ? "Cargando proyectos del catálogo local…"
      : referencesLoading
        ? "Cargando referencias del proyecto…"
        : statusMessage ?? "Catálogo local listo. Sin comprobaciones automáticas.");

  function reloadProjectsKeeping(project: Project | null) {
    const keep =
      project && projectMatchesFilter(project, appliedProjectSearch.status ?? "active")
        ? project
        : null;
    preferredProjectRef.current = keep;
    setAppliedProjectSearch((previous) => ({ ...previous }));
  }

  function resetProjectForm() {
    setForm(EMPTY_FORM);
    setEditingProjectId(null);
  }

  function showOperationError(
    caught: unknown,
    fallback: string,
    archiveTarget: Pick<Project, "id" | "name"> | null = null,
  ) {
    const uiError = toCatalogUiError(caught, fallback);
    setError(uiError);
    setRestoreTarget(uiError.code === "project_archived" ? archiveTarget : null);
  }

  function handleStartEdit(project: Project) {
    if (pending !== null || project.status === "archived") return;
    setEditingProjectId(project.id);
    setForm({
      name: project.name,
      description: project.description ?? "",
      environment: project.environment,
      version: project.version,
    });
    setError(null);
    setRestoreTarget(null);
    setStatusMessage(null);
  }

  function handleCancelEdit() {
    if (formBusy) return;
    resetProjectForm();
  }

  async function handleSubmitProject(event: FormEvent<HTMLFormElement>) {
    event.preventDefault();
    if (pending !== null) return;
    const editingId = editingProjectId;
    const input: ProjectInput = {
      name: form.name,
      description: form.description.trim().length > 0 ? form.description : null,
      environment: form.environment,
      version: form.version,
    };
    setPending(editingId !== null ? PENDING_UPDATE : PENDING_CREATE);
    setError(null);
    setRestoreTarget(null);
    setStatusMessage(null);
    try {
      if (editingId !== null) {
        const updated = validateProject(await onUpdateProject(editingId, input));
        if (!mountedRef.current) return;
        resetProjectForm();
        preferredProjectRef.current = updated;
        setAppliedProjectSearch((previous) => ({ ...previous }));
        setStatusMessage(`Proyecto «${updated.name}» actualizado.`);
      } else {
        const created = validateProject(await onCreateProject(input));
        if (!mountedRef.current) return;
        resetProjectForm();
        setProjectSearchText("");
        setProjectStatusFilter("active");
        preferredProjectRef.current = created;
        setAppliedProjectSearch({
          text: null,
          status: "active",
          page: 1,
          page_size: projectPageSize,
        });
        setStatusMessage(`Proyecto «${created.name}» creado.`);
      }
    } catch (caught) {
      if (!mountedRef.current) return;
      const target =
        editingId !== null
          ? {
              id: editingId,
              name:
                projectPage?.items.find((item) => item.id === editingId)?.name ??
                (selectedProject?.id === editingId ? selectedProject.name : "Proyecto"),
            }
          : null;
      showOperationError(caught, "No se pudo guardar el proyecto.", target);
    } finally {
      if (mountedRef.current) setPending(null);
    }
  }

  async function handleArchive(project: Project) {
    if (pending !== null) return;
    setPending(PENDING_ARCHIVE);
    setError(null);
    setRestoreTarget(null);
    setStatusMessage(null);
    try {
      const archived = validateProject(await onArchiveProject(project.id));
      if (!mountedRef.current) return;
      if (editingProjectId === archived.id) resetProjectForm();
      preferredProjectRef.current = projectMatchesFilter(
        archived,
        appliedProjectSearch.status ?? "active",
      )
        ? archived
        : null;
      setAppliedProjectSearch((previous) => ({ ...previous }));
      setStatusMessage(
        `Proyecto «${archived.name}» archivado. Sus referencias se conservan.`,
      );
    } catch (caught) {
      if (!mountedRef.current) return;
      setError(toCatalogUiError(caught, "No se pudo archivar el proyecto."));
    } finally {
      if (mountedRef.current) setPending(null);
    }
  }

  async function handleUnarchive(project: Pick<Project, "id" | "name">) {
    if (pending !== null) return;
    setPending(PENDING_UNARCHIVE);
    setError(null);
    setRestoreTarget(null);
    setStatusMessage(null);
    try {
      const restored = validateProject(await onUnarchiveProject(project.id));
      if (!mountedRef.current) return;
      preferredProjectRef.current = projectMatchesFilter(
        restored,
        appliedProjectSearch.status ?? "active",
      )
        ? restored
        : null;
      setAppliedProjectSearch((previous) => ({ ...previous }));
      setStatusMessage(`Proyecto «${restored.name}» restaurado y editable de nuevo.`);
    } catch (caught) {
      if (!mountedRef.current) return;
      setError(toCatalogUiError(caught, "No se pudo restaurar el proyecto."));
    } finally {
      if (mountedRef.current) setPending(null);
    }
  }

  function handleSelectProject(project: Project) {
    if (anyBusy) return;
    setSelectedProject(project);
    setUnlinkCandidate(null);
  }

  function handleProjectSearchSubmit(event: FormEvent<HTMLFormElement>) {
    event.preventDefault();
    if (anyBusy) return;
    setError(null);
    setStatusMessage(null);
    setAppliedProjectSearch(
      buildProjectSearch(projectSearchText, projectStatusFilter, 1, projectPageSize),
    );
  }

  function handleProjectStatusChange(nextStatus: ProjectStatusFilter) {
    if (anyBusy) return;
    setProjectStatusFilter(nextStatus);
    setError(null);
    setStatusMessage(null);
    setAppliedProjectSearch(
      buildProjectSearch(projectSearchText, nextStatus, 1, projectPageSize),
    );
  }

  function handleProjectPageSizeChange(nextSize: number) {
    if (anyBusy) return;
    setProjectPageSize(nextSize);
    setError(null);
    setStatusMessage(null);
    setAppliedProjectSearch(
      buildProjectSearch(projectSearchText, projectStatusFilter, 1, nextSize),
    );
  }

  function handleClearProjectFilters() {
    if (anyBusy) return;
    setProjectSearchText("");
    setProjectStatusFilter("active");
    setError(null);
    setStatusMessage(null);
    setAppliedProjectSearch(buildProjectSearch("", "active", 1, projectPageSize));
  }

  function goToProjectPage(page: number) {
    if (anyBusy) return;
    setAppliedProjectSearch((previous) => ({ ...previous, page }));
  }

  function applyReferenceFilters(next: {
    text: string;
    state: ReferenceStateFilter;
    page: number;
    pageSize: number;
  }) {
    if (!selectedProject || anyBusy) return;
    setError(null);
    setStatusMessage(null);
    setReferenceQuery({
      projectId: selectedProject.id,
      text: normalizeSearch(next.text),
      state: next.state,
      page: next.page,
      page_size: next.pageSize,
    });
  }

  function handleReferenceSearchSubmit(event: FormEvent<HTMLFormElement>) {
    event.preventDefault();
    applyReferenceFilters({
      text: referenceSearchText,
      state: referenceStateFilter,
      page: 1,
      pageSize: referencePageSize,
    });
  }

  function handleReferenceStateChange(nextState: ReferenceStateFilter) {
    if (!selectedProject || anyBusy) return;
    setReferenceStateFilter(nextState);
    applyReferenceFilters({
      text: referenceSearchText,
      state: nextState,
      page: 1,
      pageSize: referencePageSize,
    });
  }

  function handleReferencePageSizeChange(nextSize: number) {
    if (!selectedProject || anyBusy) return;
    setReferencePageSize(nextSize);
    applyReferenceFilters({
      text: referenceSearchText,
      state: referenceStateFilter,
      page: 1,
      pageSize: nextSize,
    });
  }

  function handleClearReferenceFilters() {
    if (!selectedProject || anyBusy) return;
    setReferenceSearchText("");
    setReferenceStateFilter("all");
    applyReferenceFilters({
      text: "",
      state: "all",
      page: 1,
      pageSize: referencePageSize,
    });
  }

  function goToReferencePage(page: number) {
    if (!selectedProject || anyBusy) return;
    applyReferenceFilters({
      text: referenceSearchText,
      state: referenceStateFilter,
      page,
      pageSize: referencePageSize,
    });
  }

  async function handleRegister(kind: "session" | "incident") {
    if (!selectedProject || selectedProject.status === "archived" || pending !== null) return;
    const project = selectedProject;
    setPending(kind === "session" ? PENDING_REGISTER_SESSION : PENDING_REGISTER_INCIDENT);
    setError(null);
    setRestoreTarget(null);
    setStatusMessage(null);
    try {
      const raw: Registration | null =
        kind === "session"
          ? await onRegisterSession(project.id)
          : await onRegisterIncident(project.id);
      if (!mountedRef.current) return;
      if (raw === null) {
        setStatusMessage("Selección cancelada; no se registró ningún paquete.");
        return;
      }
      const registration = validateRegistration(raw);
      const reference = registration.reference;
      setStatusMessage(
        registration.deduplicated
          ? "El paquete ya estaba vinculado a este proyecto: se reutilizó la referencia existente (deduplicada)."
          : `Se registró y validó ${
              reference.kind === "validated_session_package"
                ? "la sesión validada"
                : "el paquete de incidente exportado"
            } ${reference.session_id}.`,
      );
      setReferenceReloadKey((key) => key + 1);
      reloadProjectsKeeping(project);
    } catch (caught) {
      if (!mountedRef.current) return;
      showOperationError(
        caught,
        "No se pudo registrar el paquete seleccionado.",
        project,
      );
    } finally {
      if (mountedRef.current) setPending(null);
    }
  }

  async function handleVerifyReference(reference: CatalogReference) {
    if (pending !== null) return;
    setPending(PENDING_VERIFY_REFERENCE);
    setError(null);
    setStatusMessage(null);
    try {
      const updated = validateCatalogReference(await onVerifyReference(reference.id));
      if (!mountedRef.current) return;
      setReferencePage((previous) =>
        previous
          ? {
              ...previous,
              items: previous.items.map((item) => (item.id === updated.id ? updated : item)),
            }
          : previous,
      );
      if (referenceQuery.state !== "all" && referenceQuery.state !== updated.state) {
        setReferenceReloadKey((key) => key + 1);
      }
      const reason =
        updated.state_reason !== null ? ` · ${referenceReasonLabel(updated.state_reason)}` : "";
      setStatusMessage(
        `Integridad comprobada: ${updated.session_id} · ${REFERENCE_STATE_LABELS[updated.state]}${reason}.`,
      );
    } catch (caught) {
      if (!mountedRef.current) return;
      setError(
        toCatalogUiError(caught, "No se pudo comprobar la integridad de la referencia."),
      );
    } finally {
      if (mountedRef.current) setPending(null);
    }
  }

  function applyVerifiedRowsToPage(updated: readonly CatalogReference[]) {
    const byId = new Map(updated.map((reference) => [reference.id, reference]));
    setReferencePage((previous) =>
      previous
        ? {
            ...previous,
            items: previous.items.map((item) => byId.get(item.id) ?? item),
          }
        : previous,
    );
  }

  async function handleVerifyProject(project: Project) {
    if (pending !== null) return;
    setPending(PENDING_VERIFY_PROJECT);
    setError(null);
    setStatusMessage(null);
    try {
      const updated = validateCatalogReferences(await onVerifyProjectReferences(project.id));
      if (!mountedRef.current) return;
      if (referenceQuery.projectId === project.id && referenceQuery.state === "all") {
        applyVerifiedRowsToPage(updated);
      } else if (referenceQuery.projectId === project.id) {
        setReferenceReloadKey((key) => key + 1);
      }
      setStatusMessage(describeVerificationSummary("Proyecto comprobado", updated));
    } catch (caught) {
      if (!mountedRef.current) return;
      setError(
        toCatalogUiError(caught, "No se pudieron comprobar las referencias del proyecto."),
      );
    } finally {
      if (mountedRef.current) setPending(null);
    }
  }

  async function handleVerifyAll() {
    if (pending !== null) return;
    setPending(PENDING_VERIFY_ALL);
    setError(null);
    setStatusMessage(null);
    try {
      const updated = validateCatalogReferences(await onVerifyAllReferences());
      if (!mountedRef.current) return;
      if (referenceQuery.state === "all") {
        applyVerifiedRowsToPage(updated);
      } else {
        setReferenceReloadKey((key) => key + 1);
      }
      setStatusMessage(describeVerificationSummary("Comprobación completa", updated));
    } catch (caught) {
      if (!mountedRef.current) return;
      setError(toCatalogUiError(caught, "No se pudieron comprobar las referencias registradas."));
    } finally {
      if (mountedRef.current) setPending(null);
    }
  }

  async function handleUnlinkConfirm() {
    const candidate = unlinkCandidate;
    if (!candidate || pending !== null) return;
    setPending(PENDING_UNLINK);
    setError(null);
    setStatusMessage(null);
    try {
      const receipt = validateUnlinkReceipt(await onUnlinkReference(candidate.id));
      if (!mountedRef.current) return;
      setUnlinkCandidate(null);
      setStatusMessage(
        `Referencia ${receipt.session_id} desvinculada del catálogo. Los archivos originales se conservan intactos y no se modificaron.`,
      );
      setReferenceReloadKey((key) => key + 1);
      if (selectedProject) reloadProjectsKeeping(selectedProject);
    } catch (caught) {
      if (!mountedRef.current) return;
      setUnlinkCandidate(null);
      setError(toCatalogUiError(caught, "No se pudo desvincular la referencia del catálogo."));
    } finally {
      if (mountedRef.current) setPending(null);
    }
  }

  async function handleOpenVerifiedSession(reference: CatalogReference) {
    if (
      pending !== null ||
      reference.kind !== "validated_session_package" ||
      reference.state !== "verified" ||
      recordingBlocked
    ) {
      return;
    }
    setPending(PENDING_OPEN_REVIEW);
    setError(null);
    setStatusMessage(null);
    try {
      await onOpenVerifiedSession(reference.id);
    } catch (caught) {
      if (!mountedRef.current) return;
      setError(
        toCatalogUiError(
          caught,
          "No se pudo abrir la sesión verificada en revisión. Vuelve a intentarlo.",
        ),
      );
      setReferenceReloadKey((key) => key + 1);
    } finally {
      if (mountedRef.current) setPending(null);
    }
  }

  const projectFiltersActive =
    normalizeSearch(projectSearchText) !== null ||
    projectStatusFilter !== "active" ||
    projectPageSize !== DEFAULT_CATALOG_PAGE_SIZE;
  const referenceFiltersActive =
    normalizeSearch(referenceSearchText) !== null ||
    referenceStateFilter !== "all" ||
    referencePageSize !== DEFAULT_CATALOG_PAGE_SIZE;
  const projectPageNumber = projectPage?.page ?? appliedProjectSearch.page ?? 1;
  const projectTotalPages = projectPage?.total_pages ?? 0;
  const referencePageNumber = referencePage?.page ?? referenceQuery.page;
  const referenceTotalPages = referencePage?.total_pages ?? 0;

  return (
    <main className="content trace-catalog" aria-busy={anyBusy}>
      <section className="trace-catalog__hero" aria-labelledby="projects-page-title">
        <div className="trace-catalog__hero-copy">
          <p className="eyebrow">Catálogo local</p>
          <h1 id="projects-page-title">{heading}</h1>
          <p className="trace-catalog__lead">
            Organiza proyectos QA con su entorno y versión, y registra de forma explícita
            sesiones TRACE v0.2/v0.3 o paquetes de incidente exportados. La base SQLite vive en
            los datos locales de la aplicación; las rutas privadas solo existen en el backend.
            TRACE no escanea directorios ni comprueba integridad automáticamente.
          </p>
        </div>
        <div className="trace-catalog__privacy-row" aria-label="Límites de privacidad y seguridad">
          <span className="trace-catalog__privacy-tag">
            <IconShield size={13} />
            Rutas privadas solo backend
          </span>
          <span className="trace-catalog__privacy-tag">
            <IconLock size={13} />
            Registro explícito por selector nativo
          </span>
          <span className="trace-catalog__privacy-tag">
            <IconHistory size={13} />
            Integridad solo bajo demanda
          </span>
        </div>
      </section>

      <div className="trace-catalog__live" role="status" aria-live="polite">
        <span>{liveMessage}</span>
      </div>

      {error ? (
        <div className="trace-catalog__alert" role="alert">
          <IconAlert size={16} />
          <div className="trace-catalog__alert-body">
            <p className="trace-catalog__alert-code">
              Código: <code>{error.code ?? "error"}</code>
            </p>
            <p className="trace-catalog__alert-message">{error.message}</p>
            {error.code === "project_archived" && restoreTarget ? (
              <button
                type="button"
                className="trace-catalog__button trace-catalog__button--secondary"
                onClick={() => void handleUnarchive(restoreTarget)}
                disabled={anyBusy}
              >
                <IconHistory size={13} />
                <span>Restaurar proyecto</span>
              </button>
            ) : null}
          </div>
        </div>
      ) : null}

      <div className="trace-catalog__layout">
        <div className="trace-catalog__column">
          <section className="trace-catalog__card" aria-labelledby={formHeadingId}>
            <div className="trace-catalog__card-head">
              <div>
                <p className="trace-catalog__kicker">
                  {editingProjectId !== null ? "Edición" : "Alta"}
                </p>
                <h2 id={formHeadingId}>
                  {editingProjectId !== null ? "Editar proyecto" : "Nuevo proyecto"}
                </h2>
              </div>
              {editingProjectId !== null ? (
                <button
                  type="button"
                  className="trace-catalog__button trace-catalog__button--ghost"
                  onClick={handleCancelEdit}
                  disabled={formBusy}
                >
                  Cancelar edición
                </button>
              ) : null}
            </div>

            <form className="trace-catalog__form" onSubmit={handleSubmitProject} noValidate>
              <label className="trace-catalog__field">
                <span>Nombre</span>
                <input
                  name="name"
                  value={form.name}
                  onChange={(event) =>
                    setForm((previous) => ({ ...previous, name: event.target.value }))
                  }
                  maxLength={200}
                  required
                  autoComplete="off"
                  placeholder="Ej. Checkout QA"
                  disabled={formBusy}
                />
              </label>
              <label className="trace-catalog__field">
                <span>Descripción (opcional)</span>
                <input
                  name="description"
                  value={form.description}
                  onChange={(event) =>
                    setForm((previous) => ({ ...previous, description: event.target.value }))
                  }
                  maxLength={1000}
                  autoComplete="off"
                  placeholder="Qué flujo o regresión cubre"
                  disabled={formBusy}
                />
              </label>
              <div className="trace-catalog__field-grid">
                <label className="trace-catalog__field">
                  <span>Entorno</span>
                  <input
                    name="environment"
                    value={form.environment}
                    onChange={(event) =>
                      setForm((previous) => ({
                        ...previous,
                        environment: event.target.value,
                      }))
                    }
                    maxLength={120}
                    required
                    autoComplete="off"
                    placeholder="Windows 11 Pro 23H2"
                    disabled={formBusy}
                  />
                </label>
                <label className="trace-catalog__field">
                  <span>Versión</span>
                  <input
                    name="version"
                    value={form.version}
                    onChange={(event) =>
                      setForm((previous) => ({ ...previous, version: event.target.value }))
                    }
                    maxLength={80}
                    required
                    autoComplete="off"
                    placeholder="2.4.0"
                    disabled={formBusy}
                  />
                </label>
              </div>
              <div className="trace-catalog__form-actions">
                <button
                  type="submit"
                  className="trace-catalog__button trace-catalog__button--primary"
                  disabled={formBusy || projectsLoading}
                >
                  {formBusy ? <IconRefresh size={14} className="icon-spin" /> : null}
                  <span>{editingProjectId !== null ? "Guardar cambios" : "Crear proyecto"}</span>
                </button>
                {editingProjectId !== null ? (
                  <span className="trace-catalog__hint">
                    Los proyectos archivados deben restaurarse antes de editarse.
                  </span>
                ) : null}
              </div>
            </form>
          </section>

          <section
            className="trace-catalog__card trace-catalog__projects-panel"
            aria-labelledby={projectsHeadingId}
            aria-busy={projectsLoading}
          >
            <div className="trace-catalog__card-head">
              <div>
                <p className="trace-catalog__kicker">Búsqueda y paginación</p>
                <h2 id={projectsHeadingId}>Proyectos QA</h2>
              </div>
              <span className="trace-catalog__count">
                {projectsLoading && !projectPage
                  ? "Cargando…"
                  : `${projectPage?.total_items ?? 0} en total`}
              </span>
            </div>

            <form
              className="trace-catalog__filters"
              onSubmit={handleProjectSearchSubmit}
              aria-label="Buscar proyectos"
            >
              <label className="trace-catalog__field trace-catalog__field--grow">
                <span>Buscar proyecto</span>
                <input
                  type="search"
                  name="project-search"
                  value={projectSearchText}
                  onChange={(event) => setProjectSearchText(event.target.value)}
                  maxLength={200}
                  placeholder="Nombre, entorno, versión o sesión"
                  disabled={projectsLoading || pending !== null}
                />
              </label>
              <label className="trace-catalog__field">
                <span>Estado</span>
                <select
                  name="project-status"
                  value={projectStatusFilter}
                  onChange={(event) =>
                    handleProjectStatusChange(event.target.value as ProjectStatusFilter)
                  }
                  disabled={projectsLoading || pending !== null}
                >
                  {PROJECT_STATUS_FILTERS.map((status) => (
                    <option key={status} value={status}>
                      {PROJECT_STATUS_FILTER_LABELS[status]}
                    </option>
                  ))}
                </select>
              </label>
              <label className="trace-catalog__field trace-catalog__field--compact">
                <span>Por página</span>
                <select
                  name="project-page-size"
                  value={projectPageSize}
                  onChange={(event) =>
                    handleProjectPageSizeChange(Number(event.target.value))
                  }
                  disabled={projectsLoading || pending !== null}
                >
                  {PAGE_SIZE_OPTIONS.map((size) => (
                    <option key={size} value={size}>
                      {size}
                    </option>
                  ))}
                </select>
              </label>
              <div className="trace-catalog__filter-actions">
                <button
                  type="submit"
                  className="trace-catalog__button trace-catalog__button--primary"
                  disabled={projectsLoading || pending !== null}
                >
                  <IconSearch size={14} />
                  <span>Buscar</span>
                </button>
                {projectFiltersActive ? (
                  <button
                    type="button"
                    className="trace-catalog__button trace-catalog__button--ghost"
                    onClick={handleClearProjectFilters}
                    disabled={projectsLoading || pending !== null}
                  >
                    Limpiar
                  </button>
                ) : null}
              </div>
            </form>

            {projectPage && projectPage.items.length > 0 ? (
              <ul className="trace-catalog__project-list" aria-label="Proyectos del catálogo">
                {projectPage.items.map((project) => {
                  const archived = project.status === "archived";
                  const selected = project.id === selectedProject?.id;
                  return (
                    <li key={project.id}>
                      <article
                        className={`trace-catalog__project${
                          selected ? " trace-catalog__project--selected" : ""
                        }${archived ? " trace-catalog__project--archived" : ""}`}
                        data-project-id={project.id}
                        data-project-status={project.status}
                      >
                        <div className="trace-catalog__project-head">
                          <button
                            type="button"
                            className="trace-catalog__project-name"
                            onClick={() => handleSelectProject(project)}
                            aria-pressed={selected}
                            disabled={anyBusy}
                          >
                            {project.name}
                          </button>
                          <span
                            className={`trace-catalog__pill trace-catalog__pill--${project.status}`}
                          >
                            {PROJECT_STATUS_LABELS[project.status]}
                          </span>
                        </div>
                        <p className="trace-catalog__project-description">
                          {project.description ?? "Sin descripción."}
                        </p>
                        <dl className="trace-catalog__facts">
                          <div>
                            <dt>Entorno</dt>
                            <dd>{project.environment}</dd>
                          </div>
                          <div>
                            <dt>Versión</dt>
                            <dd>{project.version}</dd>
                          </div>
                          <div>
                            <dt>Referencias</dt>
                            <dd>{project.reference_count}</dd>
                          </div>
                          <div>
                            <dt>Actualizado</dt>
                            <dd>{formatCatalogTimestamp(project.updated_at)}</dd>
                          </div>
                        </dl>
                        {archived ? (
                          <p className="trace-catalog__project-note">
                            Proyecto archivado: restáuralo para editarlo o registrar paquetes.
                          </p>
                        ) : null}
                        <div className="trace-catalog__item-actions">
                          <button
                            type="button"
                            className="trace-catalog__button trace-catalog__button--secondary"
                            onClick={() => handleSelectProject(project)}
                            disabled={anyBusy}
                            aria-pressed={selected}
                          >
                            {selected ? "Seleccionado" : "Ver referencias"}
                          </button>
                          <button
                            type="button"
                            className="trace-catalog__button trace-catalog__button--ghost"
                            onClick={() => handleStartEdit(project)}
                            disabled={archived || anyBusy}
                            title={
                              archived
                                ? "Restaura el proyecto para poder editarlo"
                                : "Editar nombre, descripción, entorno y versión"
                            }
                          >
                            Editar
                          </button>
                          {archived ? (
                            <button
                              type="button"
                              className="trace-catalog__button trace-catalog__button--secondary"
                              onClick={() => void handleUnarchive(project)}
                              disabled={anyBusy}
                            >
                              <IconHistory size={13} />
                              <span>Restaurar</span>
                            </button>
                          ) : (
                            <button
                              type="button"
                              className="trace-catalog__button trace-catalog__button--ghost"
                              onClick={() => void handleArchive(project)}
                              disabled={anyBusy}
                            >
                              <IconLock size={13} />
                              <span>Archivar</span>
                            </button>
                          )}
                        </div>
                      </article>
                    </li>
                  );
                })}
              </ul>
            ) : projectsLoading ? (
              <p className="trace-catalog__empty">Cargando proyectos…</p>
            ) : (
              <p className="trace-catalog__empty">
                No hay proyectos para esta búsqueda. Crea uno nuevo o cambia los filtros.
              </p>
            )}

            <div className="trace-catalog__pager" aria-label="Paginación de proyectos">
              <button
                type="button"
                className="trace-catalog__button trace-catalog__button--ghost"
                onClick={() => goToProjectPage(projectPageNumber - 1)}
                disabled={anyBusy || projectPageNumber <= 1}
                aria-label="Página anterior de proyectos"
              >
                Anterior
              </button>
              <span>
                Página {projectTotalPages === 0 ? 0 : projectPageNumber} de {projectTotalPages}
              </span>
              <button
                type="button"
                className="trace-catalog__button trace-catalog__button--ghost"
                onClick={() => goToProjectPage(projectPageNumber + 1)}
                disabled={anyBusy || projectTotalPages === 0 || projectPageNumber >= projectTotalPages}
                aria-label="Página siguiente de proyectos"
              >
                Siguiente
              </button>
            </div>
          </section>
        </div>

        <div className="trace-catalog__column">
          <section
            className="trace-catalog__card trace-catalog__references-panel"
            aria-labelledby={referencesHeadingId}
            aria-busy={referencesLoading}
          >
            <div className="trace-catalog__card-head">
              <div>
                <p className="trace-catalog__kicker">Referencias registradas</p>
                <h2 id={referencesHeadingId}>Referencias del proyecto</h2>
              </div>
              {selectedProject ? (
                <span
                  className={`trace-catalog__pill trace-catalog__pill--${selectedProject.status}`}
                >
                  {PROJECT_STATUS_LABELS[selectedProject.status]}
                </span>
              ) : null}
            </div>

            {selectedProject ? (
              <>
                <div className="trace-catalog__selected-summary">
                  <div>
                    <strong>{selectedProject.name}</strong>
                    <p>{selectedProject.description ?? "Sin descripción."}</p>
                  </div>
                  <dl className="trace-catalog__facts">
                    <div>
                      <dt>Entorno</dt>
                      <dd>{selectedProject.environment}</dd>
                    </div>
                    <div>
                      <dt>Versión</dt>
                      <dd>{selectedProject.version}</dd>
                    </div>
                    <div>
                      <dt>Referencias</dt>
                      <dd>{selectedProject.reference_count}</dd>
                    </div>
                  </dl>
                </div>

                {selectedProject.status === "archived" ? (
                  <p className="trace-catalog__archived-note" role="note">
                    <IconLock size={14} />
                    <span>
                      Este proyecto está archivado: restáuralo para editar sus datos o registrar
                      paquetes nuevos. Puedes comprobar y desvincular sus referencias.
                    </span>
                  </p>
                ) : null}

                {recordingBlocked ? (
                  <p
                    className="trace-catalog__recording-note"
                    role="note"
                    data-capture-block={captureBlockKind ?? undefined}
                  >
                    <IconRecord size={12} />
                    <span>
                      {captureBlockKind === "both"
                        ? "Hay una sesión manual y una captura retroactiva en curso. Detenlas antes de abrir otra sesión verificada en revisión; las altas y comprobaciones del catálogo siguen disponibles."
                        : captureBlockKind === "replay"
                          ? "Hay una captura retroactiva en curso. Detenla antes de abrir una sesión verificada en revisión; las altas y comprobaciones del catálogo siguen disponibles."
                          : "Hay una sesión manual grabando o en pausa. Detén la sesión antes de abrir otra sesión verificada en revisión; las altas y comprobaciones del catálogo siguen disponibles."}
                    </span>
                  </p>
                ) : null}

                <div className="trace-catalog__registration-actions">
                  <button
                    type="button"
                    className="trace-catalog__button trace-catalog__button--primary"
                    onClick={() => void handleRegister("session")}
                    disabled={registerDisabled}
                    title={
                      selectedProject.status === "archived"
                        ? "Restaura el proyecto para registrar paquetes"
                        : "Elegir una carpeta con session.json v0.2/v0.3"
                    }
                  >
                    <IconFolder size={14} />
                    <span>Registrar sesión v0.2/v0.3</span>
                  </button>
                  <button
                    type="button"
                    className="trace-catalog__button trace-catalog__button--secondary"
                    onClick={() => void handleRegister("incident")}
                    disabled={registerDisabled}
                    title={
                      selectedProject.status === "archived"
                        ? "Restaura el proyecto para registrar paquetes"
                        : "Elegir una carpeta con manifest.json exportado"
                    }
                  >
                    <IconFolder size={14} />
                    <span>Registrar paquete exportado</span>
                  </button>
                </div>
                <p className="trace-catalog__hint">
                  Cada botón abre el selector nativo de una única carpeta. La ruta queda solo en
                  el backend; no se escanean directorios padres ni se descubren paquetes.
                </p>

                <div className="trace-catalog__integrity-actions">
                  <button
                    type="button"
                    className="trace-catalog__button trace-catalog__button--secondary"
                    onClick={() => void handleVerifyProject(selectedProject)}
                    disabled={anyBusy}
                  >
                    <IconShield size={14} />
                    <span>Comprobar proyecto</span>
                  </button>
                  <button
                    type="button"
                    className="trace-catalog__button trace-catalog__button--secondary"
                    onClick={() => void handleVerifyAll()}
                    disabled={anyBusy}
                  >
                    <IconShield size={14} />
                    <span>Comprobar todo</span>
                  </button>
                </div>
                <p className="trace-catalog__hint">
                  Las comprobaciones de integridad son manuales y locales. Un estado ausente o
                  modificado queda marcado en la referencia sin borrar ni alterar los originales.
                </p>

                <form
                  className="trace-catalog__filters trace-catalog__filters--references"
                  onSubmit={handleReferenceSearchSubmit}
                  aria-label="Filtrar referencias"
                >
                  <label className="trace-catalog__field trace-catalog__field--grow">
                    <span>Buscar referencia</span>
                    <input
                      type="search"
                      name="reference-search"
                      value={referenceSearchText}
                      onChange={(event) => setReferenceSearchText(event.target.value)}
                      maxLength={200}
                      placeholder="Sesión o versión de contrato"
                      disabled={anyBusy}
                    />
                  </label>
                  <label className="trace-catalog__field">
                    <span>Integridad</span>
                    <select
                      name="reference-state"
                      value={referenceStateFilter}
                      onChange={(event) =>
                        handleReferenceStateChange(event.target.value as ReferenceStateFilter)
                      }
                      disabled={anyBusy}
                    >
                      {REFERENCE_STATE_FILTERS.map((state) => (
                        <option key={state} value={state}>
                          {REFERENCE_STATE_FILTER_LABELS[state]}
                        </option>
                      ))}
                    </select>
                  </label>
                  <label className="trace-catalog__field trace-catalog__field--compact">
                    <span>Por página</span>
                    <select
                      name="reference-page-size"
                      value={referencePageSize}
                      onChange={(event) =>
                        handleReferencePageSizeChange(Number(event.target.value))
                      }
                      disabled={anyBusy}
                    >
                      {PAGE_SIZE_OPTIONS.map((size) => (
                        <option key={size} value={size}>
                          {size}
                        </option>
                      ))}
                    </select>
                  </label>
                  <div className="trace-catalog__filter-actions">
                    <button
                      type="submit"
                      className="trace-catalog__button trace-catalog__button--secondary"
                      disabled={anyBusy}
                    >
                      <IconSearch size={14} />
                      <span>Filtrar</span>
                    </button>
                    {referenceFiltersActive ? (
                      <button
                        type="button"
                        className="trace-catalog__button trace-catalog__button--ghost"
                        onClick={handleClearReferenceFilters}
                        disabled={anyBusy}
                      >
                        Limpiar
                      </button>
                    ) : null}
                  </div>
                </form>

                {referencePage && referencePage.items.length > 0 ? (
                  <ul className="trace-catalog__reference-list" aria-label="Referencias del proyecto">
                    {referencePage.items.map((reference) => {
                      const isSession = reference.kind === "validated_session_package";
                      const canOpen =
                        isSession &&
                        reference.state === "verified" &&
                        !recordingBlocked &&
                        pending === null;
                      const openTitle = !isSession
                        ? "Los paquetes exportados solo se consultan en el catálogo"
                        : reference.state !== "verified"
                          ? "Solo se pueden abrir en revisión las sesiones en estado verificado"
                          : captureBlockKind === "replay"
                            ? "Detén la captura retroactiva en curso antes de abrir otra sesión en revisión"
                            : recordingBlocked
                              ? "Detén la sesión manual en curso antes de abrir otra sesión en revisión"
                              : "Abrir esta sesión verificada en la pantalla de revisión";
                      return (
                        <li key={reference.id}>
                          <article
                            className={`trace-catalog__reference trace-catalog__reference--${reference.state}`}
                            data-reference-id={reference.id}
                            data-reference-kind={reference.kind}
                            data-reference-state={reference.state}
                          >
                            <header className="trace-catalog__reference-head">
                              <div>
                                <p className="trace-catalog__kicker">
                                  {REFERENCE_KIND_LABELS[reference.kind]} ·{" "}
                                  {contractLabel(reference.contract_version)}
                                </p>
                                <h3>
                                  <code>{reference.session_id}</code>
                                </h3>
                              </div>
                              <span
                                className={`trace-catalog__pill trace-catalog__pill--${reference.state}`}
                              >
                                {REFERENCE_STATE_LABELS[reference.state]}
                              </span>
                            </header>

                            {reference.state === "verified" ? (
                              <p className="trace-catalog__verified-line">
                                <IconCheck size={13} />
                                <span>
                                  Integridad verificada en la última comprobación explícita.
                                </span>
                              </p>
                            ) : (
                              <p className="trace-catalog__reason">
                                <strong>{REFERENCE_STATE_LABELS[reference.state]}:</strong>{" "}
                                {referenceReasonLabel(reference.state_reason ?? "")}{" "}
                                <code>{reference.state_reason}</code>
                              </p>
                            )}

                            <dl className="trace-catalog__facts trace-catalog__facts--reference">
                              <div>
                                <dt>Capturas</dt>
                                <dd>{reference.screenshot_count}</dd>
                              </div>
                              {reference.event_count !== null ? (
                                <div>
                                  <dt>Eventos</dt>
                                  <dd>{reference.event_count}</dd>
                                </div>
                              ) : null}
                              <div>
                                <dt>Logs filtrados</dt>
                                <dd>
                                  {reference.has_filtered_logs
                                    ? `${reference.log_entry_count} entradas`
                                    : "Sin logs"}
                                </dd>
                              </div>
                              <div>
                                <dt>Registrada</dt>
                                <dd>{formatCatalogTimestamp(reference.registered_at)}</dd>
                              </div>
                              <div>
                                <dt>Comprobada</dt>
                                <dd>
                                  {reference.checked_at
                                    ? formatCatalogTimestamp(reference.checked_at)
                                    : "Sin comprobar"}
                                </dd>
                              </div>
                            </dl>

                            <p className="trace-catalog__hashes">
                              Paquete SHA-256:{" "}
                              <code title={reference.package_sha256}>
                                {reference.package_sha256.slice(0, 16)}…
                              </code>
                            </p>

                            <div className="trace-catalog__item-actions">
                              <button
                                type="button"
                                className="trace-catalog__button trace-catalog__button--secondary"
                                onClick={() => void handleVerifyReference(reference)}
                                disabled={anyBusy}
                              >
                                <IconRefresh size={13} />
                                <span>Comprobar</span>
                              </button>
                              {isSession ? (
                                <button
                                  type="button"
                                  className="trace-catalog__button trace-catalog__button--primary"
                                  onClick={() => void handleOpenVerifiedSession(reference)}
                                  disabled={!canOpen || anyBusy}
                                  title={openTitle}
                                >
                                  Abrir en revisión
                                </button>
                              ) : (
                                <span className="trace-catalog__non-reviewable">
                                  Solo lectura en el catálogo
                                </span>
                              )}
                              <button
                                type="button"
                                className="trace-catalog__button trace-catalog__button--danger"
                                onClick={() => {
                                  setError(null);
                                  setUnlinkCandidate(reference);
                                }}
                                disabled={anyBusy}
                              >
                                Desvincular
                              </button>
                            </div>

                            {isSession && reference.state !== "verified" ? (
                              <p className="trace-catalog__inline-note">
                                Solo se pueden abrir en revisión las sesiones en estado verificado.
                              </p>
                            ) : null}
                            {isSession && reference.state === "verified" && recordingBlocked ? (
                              <p className="trace-catalog__inline-note">
                                Apertura bloqueada mientras haya una sesión manual o una captura
                                retroactiva en curso.
                              </p>
                            ) : null}
                          </article>
                        </li>
                      );
                    })}
                  </ul>
                ) : referencesLoading ? (
                  <p className="trace-catalog__empty">Cargando referencias…</p>
                ) : (
                  <p className="trace-catalog__empty">
                    {referencePage && referencePage.total_items > 0
                      ? "No hay referencias en esta página."
                      : referenceFiltersActive
                        ? "No hay referencias que coincidan con los filtros."
                        : "Este proyecto todavía no tiene referencias. Registra una sesión validada o un paquete exportado con el selector nativo."}
                  </p>
                )}

                <div className="trace-catalog__pager" aria-label="Paginación de referencias">
                  <button
                    type="button"
                    className="trace-catalog__button trace-catalog__button--ghost"
                    onClick={() => goToReferencePage(referencePageNumber - 1)}
                    disabled={anyBusy || referencePageNumber <= 1}
                    aria-label="Página anterior de referencias"
                  >
                    Anterior
                  </button>
                  <span>
                    Página {referenceTotalPages === 0 ? 0 : referencePageNumber} de{" "}
                    {referenceTotalPages}
                  </span>
                  <button
                    type="button"
                    className="trace-catalog__button trace-catalog__button--ghost"
                    onClick={() => goToReferencePage(referencePageNumber + 1)}
                    disabled={
                      anyBusy ||
                      referenceTotalPages === 0 ||
                      referencePageNumber >= referenceTotalPages
                    }
                    aria-label="Página siguiente de referencias"
                  >
                    Siguiente
                  </button>
                </div>
              </>
            ) : (
              <p className="trace-catalog__empty">
                Selecciona o crea un proyecto para consultar sus referencias.
              </p>
            )}
          </section>
        </div>
      </div>

      {unlinkCandidate ? (
        <div className="trace-catalog__modal-backdrop">
          <section
            className="trace-catalog__modal"
            role="alertdialog"
            aria-modal="true"
            aria-labelledby={unlinkTitleId}
            aria-describedby={unlinkDescriptionId}
          >
            <div className="trace-catalog__modal-icon" aria-hidden="true">
              <IconAlert size={18} />
            </div>
            <h2 id={unlinkTitleId}>Desvincular referencia</h2>
            <p id={unlinkDescriptionId} className="trace-catalog__modal-warning">
              Solo se quitará esta referencia del catálogo. El paquete original no se borrará ni
              modificará: los archivos y directorios del disco quedan intactos.
            </p>
            <dl className="trace-catalog__facts">
              <div>
                <dt>Sesión</dt>
                <dd>
                  <code>{unlinkCandidate.session_id}</code>
                </dd>
              </div>
              <div>
                <dt>Tipo</dt>
                <dd>{REFERENCE_KIND_LABELS[unlinkCandidate.kind]}</dd>
              </div>
            </dl>
            <div className="trace-catalog__modal-actions">
              <button
                type="button"
                className="trace-catalog__button trace-catalog__button--secondary"
                onClick={() => setUnlinkCandidate(null)}
                disabled={pending !== null}
              >
                Cancelar
              </button>
              <button
                type="button"
                className="trace-catalog__button trace-catalog__button--danger-solid"
                onClick={() => void handleUnlinkConfirm()}
                disabled={pending !== null}
              >
                {pending === PENDING_UNLINK ? "Desvinculando…" : "Confirmar desvinculación"}
              </button>
            </div>
          </section>
        </div>
      ) : null}
    </main>
  );
}
