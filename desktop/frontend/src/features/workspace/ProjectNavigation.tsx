import {
  useCallback,
  useEffect,
  useMemo,
  useRef,
  useState,
  type KeyboardEvent as ReactKeyboardEvent,
} from "react"
import {
  Activity,
  Bot,
  ChevronDown,
  ChevronRight,
  Copy,
  FolderGit2,
  LayoutDashboard,
  Pencil,
  Play,
  Plus,
  Search,
  Settings2,
  Star,
  Trash2,
  X,
} from "lucide-react"

import { Button } from "@/components/ui/button"
import {
  ContextMenu,
  ContextMenuContent,
  ContextMenuItem,
  ContextMenuSeparator,
  ContextMenuTrigger,
} from "@/components/ui/context-menu"
import { Input } from "@/components/ui/input"
import { Skeleton } from "@/components/ui/skeleton"
import {
  Popover,
  PopoverContent,
  PopoverTrigger,
} from "@/components/ui/popover"
import {
  SidebarGroup,
  SidebarGroupAction,
  SidebarGroupContent,
  SidebarGroupLabel,
  SidebarMenu,
  SidebarMenuButton,
  SidebarMenuItem,
  useSidebarCollapsed,
} from "@/components/ui/sidebar"
import { EntityIcon } from "@/components/pickers"
import type { EnvironmentSummary, ProjectSummary } from "@/features/projects/service"
import type { ProjectEnvironmentsEntry } from "./use-project-environments"
import { cn } from "@/lib/utils"

/**
 * Contextual project navigation for the application sidebar.
 *
 * A searchable, expandable project/environment explorer. Project rows open
 * the project workspace; environment rows open that environment's
 * configuration. Mutations stay with the single authoritative dialogs in
 * the projects workspace (the sidebar signals requests; it never runs a
 * second create/edit flow). Environments load lazily per expanded project
 * (no batch endpoint exists) and are highlighted — never silently selected
 * — when an external navigation lands on them.
 */
export type ProjectsDestination = "dashboard" | "inventory" | "workspace"

export type ProjectSidebarAction =
  | { kind: "open-project"; project: ProjectSummary }
  | { kind: "open-environment"; project: ProjectSummary; environment: EnvironmentSummary }
  | { kind: "edit-project"; project: ProjectSummary }
  | { kind: "duplicate-project"; project: ProjectSummary }
  | { kind: "remove-project"; project: ProjectSummary }
  | { kind: "project-usage"; project: ProjectSummary }
  | { kind: "create-environment"; project: ProjectSummary }
  | { kind: "rename-environment"; project: ProjectSummary; environment: EnvironmentSummary }
  | { kind: "clone-environment"; project: ProjectSummary; environment: EnvironmentSummary }
  | { kind: "remove-environment"; project: ProjectSummary; environment: EnvironmentSummary }
  | { kind: "set-default-environment"; project: ProjectSummary; environment: EnvironmentSummary }
  | { kind: "manage-environment"; project: ProjectSummary; environment: EnvironmentSummary }
  | { kind: "environment-usage"; project: ProjectSummary; environment: EnvironmentSummary }
  | { kind: "agent-instructions"; project: ProjectSummary; environment: EnvironmentSummary }

type VisibleRow =
  | { kind: "project"; id: string; project: ProjectSummary }
  | { kind: "environment"; id: string; project: ProjectSummary; environment: EnvironmentSummary }

function readExpansion(vaultId: string | undefined): ReadonlySet<string> {
  if (!vaultId) return new Set()
  try {
    const raw = localStorage.getItem("kavrix.sidebar.project-expansion.v1")
    const parsed = raw ? (JSON.parse(raw) as Record<string, unknown>) : {}
    const rows = parsed[vaultId]
    return new Set(Array.isArray(rows) ? rows.filter((row): row is string => typeof row === "string") : [])
  } catch {
    return new Set()
  }
}

function writeExpansion(vaultId: string | undefined, expanded: ReadonlySet<string>) {
  if (!vaultId) return
  try {
    const raw = localStorage.getItem("kavrix.sidebar.project-expansion.v1")
    const parsed = raw ? (JSON.parse(raw) as Record<string, unknown>) : {}
    parsed[vaultId] = [...expanded]
    localStorage.setItem("kavrix.sidebar.project-expansion.v1", JSON.stringify(parsed))
  } catch {
    // Expansion is a presentation preference; storage failure never blocks navigation.
  }
}

export function ProjectNavigation({
  projects,
  loading,
  error,
  destination,
  vaultId,
  selectedProject,
  selectedEnvironment,
  routeSuppressed = false,
  onSelectProject,
  onSelectEnvironment,
  environmentsByProject,
  onLoadEnvironments,
  onEnsureEnvironments,
  onOpenDashboard,
  onOpenAllProjects,
  onCreate,
  onAction,
}: {
  projects: ProjectSummary[]
  loading: boolean
  /** Inventory load failure; rendered honestly instead of an empty list. */
  error?: string | null
  destination: ProjectsDestination
  /** Active vault scopes persisted expansion without storing vault content. */
  vaultId?: string
  selectedProject: string
  /** Selected environment name within the selected project, if any. */
  selectedEnvironment?: string | null
  /** True while a management screen owns the route: no projects-mode row
   * may render selected, so the sidebar keeps one active location. */
  routeSuppressed?: boolean
  onSelectProject: (name: string) => void
  onSelectEnvironment: (projectName: string, environmentName: string) => void
  environmentsByProject: Record<string, ProjectEnvironmentsEntry>
  onLoadEnvironments: (projectId: string) => void
  /** Search fetches every project's environments once so matches reveal. */
  onEnsureEnvironments: () => Promise<void>
  onOpenDashboard: () => void
  onOpenAllProjects: () => void
  onCreate: () => void
  onAction: (action: ProjectSidebarAction) => void
}) {
  const [query, setQuery] = useState("")
  const [expanded, setExpandedState] = useState<ReadonlySet<string>>(() => readExpansion(vaultId))
  const [focusId, setFocusId] = useState<string | null>(null)
  const rowRefs = useRef(new Map<string, HTMLElement>())
  const setExpanded = useCallback(
    (update: (current: ReadonlySet<string>) => ReadonlySet<string>) => {
      setExpandedState((current) => {
        const next = update(current)
        writeExpansion(vaultId, next)
        return next
      })
    },
    [vaultId],
  )

  const collapsed = useSidebarCollapsed()
  const needle = query.trim().toLowerCase()
  const searching = needle.length > 0

  // Search needs environment names; fetch them once per search session.
  useEffect(() => {
    if (!searching) return
    void onEnsureEnvironments()
  }, [searching, onEnsureEnvironments])

  const envsOf = useCallback(
    (project: ProjectSummary): EnvironmentSummary[] | null => {
      const entry = environmentsByProject[project.id]
      return entry?.status === "ready" ? entry.environments : null
    },
    [environmentsByProject],
  )

  const matchesSearch = useCallback(
    (project: ProjectSummary): { projectMatch: boolean; envs: EnvironmentSummary[] } => {
      if (!searching) return { projectMatch: true, envs: envsOf(project) ?? [] }
      const projectMatch =
        project.name.toLowerCase().includes(needle) ||
        (project.description?.toLowerCase().includes(needle) ?? false)
      const envs = (envsOf(project) ?? []).filter((environment) =>
        environment.name.toLowerCase().includes(needle),
      )
      return { projectMatch, envs }
    },
    [searching, needle, envsOf],
  )

  const visibleProjects = useMemo(
    () =>
      projects
        .map((project) => ({ project, ...matchesSearch(project) }))
        .filter((row) => row.projectMatch || row.envs.length > 0),
    [projects, matchesSearch],
  )

  useEffect(() => {
    setExpandedState(readExpansion(vaultId))
  }, [vaultId])

  useEffect(() => {
    if (loading) return
    const known = new Set(projects.map((project) => project.id))
    setExpanded((current) => {
      const kept = [...current].filter((id) => known.has(id))
      return kept.length === current.size ? current : new Set(kept)
    })
  }, [loading, projects, setExpanded])

  // External navigation sync: the selected project/env always expands and
  // its project row is highlighted distinctly from the active destination.
  const selectedProjectRow = projects.find((project) => project.name === selectedProject) ?? null
  useEffect(() => {
    if (!selectedProjectRow) return
    setExpanded((current) => {
      if (current.has(selectedProjectRow.id)) return current
      const next = new Set(current)
      next.add(selectedProjectRow.id)
      return next
    })
    onLoadEnvironments(selectedProjectRow.id)
  }, [selectedProjectRow, onLoadEnvironments])

  const isExpanded = (project: ProjectSummary) =>
    searching ? true : expanded.has(project.id)

  function toggleExpanded(project: ProjectSummary) {
    const willExpand = !expanded.has(project.id)
    setExpanded((current) => {
      const next = new Set(current)
      if (next.has(project.id)) next.delete(project.id)
      else next.add(project.id)
      return next
    })
    if (willExpand) onLoadEnvironments(project.id)
  }

  const visibleRows = useMemo<VisibleRow[]>(() => {
    const rows: VisibleRow[] = []
    for (const { project, envs } of visibleProjects) {
      rows.push({ kind: "project", id: `project:${project.id}`, project })
      if (isExpanded(project)) {
        for (const environment of envs) {
          rows.push({
            kind: "environment",
            id: `environment:${environment.id}`,
            project,
            environment,
          })
        }
      }
    }
    return rows
  }, [visibleProjects, expanded, searching])

  function focusRow(id: string) {
    setFocusId(id)
    rowRefs.current.get(id)?.focus()
  }

  function onListKeyDown(event: ReactKeyboardEvent<HTMLDivElement>) {
    const index = visibleRows.findIndex((row) => row.id === focusId)
    if (index < 0) return
    if (event.key === "Home" || event.key === "End") {
      event.preventDefault()
      const next = event.key === "Home" ? visibleRows[0] : visibleRows[visibleRows.length - 1]
      if (next) focusRow(next.id)
      return
    }
    if (event.key === "ArrowDown" || event.key === "ArrowUp") {
      event.preventDefault()
      const delta = event.key === "ArrowDown" ? 1 : -1
      const next = visibleRows[Math.min(Math.max(index + delta, 0), visibleRows.length - 1)]
      if (next) focusRow(next.id)
      return
    }
    if (event.key === "ArrowRight") {
      const row = visibleRows[index]
      if (row.kind === "project" && !expanded.has(row.project.id)) {
        toggleExpanded(row.project)
      }
      return
    }
    if (event.key === "ArrowLeft") {
      const row = visibleRows[index]
      if (row.kind === "project" && expanded.has(row.project.id)) {
        toggleExpanded(row.project)
      }
    }
  }

  function clearSearch() {
    setQuery("")
  }

  const showEmptyFilter = !loading && visibleProjects.length === 0 && searching

  // Rail flyout open state is per-project popover state owned here so only
  // one project flyout is open at a time and switching projects closes it.
  const [flyoutProjectId, setFlyoutProjectId] = useState<string | null>(null)

  if (collapsed) {
    return (
      <div className="flex min-h-0 flex-1 flex-col">
        <SidebarGroup className="shrink-0 pb-0">
          <SidebarGroupContent>
            <SidebarMenu>
              <SidebarMenuItem>
                <SidebarMenuButton
                  isActive={destination === "dashboard" && !routeSuppressed}
                  aria-current={destination === "dashboard" && !routeSuppressed ? "page" : undefined}
                  tooltip="Projects dashboard"
                  onClick={onOpenDashboard}
                >
                  <LayoutDashboard aria-hidden="true" />
                </SidebarMenuButton>
              </SidebarMenuItem>
              <SidebarMenuItem>
                <SidebarMenuButton
                  isActive={destination === "inventory" && !routeSuppressed}
                  aria-current={destination === "inventory" && !routeSuppressed ? "page" : undefined}
                  tooltip="All projects"
                  onClick={onOpenAllProjects}
                >
                  <FolderGit2 aria-hidden="true" />
                </SidebarMenuButton>
              </SidebarMenuItem>
            </SidebarMenu>
          </SidebarGroupContent>
        </SidebarGroup>
        <SidebarGroup className="min-h-0 flex-1 pt-1">
          <SidebarGroupAction aria-label="New project" onClick={onCreate}>
            <Plus />
          </SidebarGroupAction>
          <SidebarGroupContent className="flex min-h-0 flex-1 flex-col">
            <div className="no-scrollbar min-h-0 flex-1 overflow-x-clip overflow-y-auto">
              <SidebarMenu>
                {loading ? (
                  <SidebarMenuItem aria-busy="true">
                    <div className="flex justify-center px-2 py-1">
                      <Skeleton className="size-9 rounded-control" />
                    </div>
                  </SidebarMenuItem>
                ) : error && projects.length === 0 ? null : projects.length === 0 ? (
                  <SidebarMenuItem>
                    <SidebarMenuButton
                      tooltip="No projects yet — create a project"
                      aria-label="No projects yet. Create a project"
                      onClick={onCreate}
                    >
                      <Plus aria-hidden="true" />
                    </SidebarMenuButton>
                  </SidebarMenuItem>
                ) : (
                  projects.map((project) => {
                    const flyoutOpen = flyoutProjectId === project.id
                    const projectActive =
                      destination === "workspace" &&
                      project.name === selectedProject &&
                      !routeSuppressed
                    const associated = project.name === selectedProject && !projectActive
                    return (
                      <SidebarMenuItem key={project.id}>
                        <Popover
                          open={flyoutOpen}
                          onOpenChange={(next) => setFlyoutProjectId(next ? project.id : null)}
                        >
                          <PopoverTrigger
                            render={
                              <SidebarMenuButton
                                isActive={projectActive || flyoutOpen}
                                aria-current={projectActive ? "page" : undefined}
                                aria-haspopup="menu"
                                aria-expanded={flyoutOpen}
                                aria-label={
                                  associated
                                    ? `${project.name} (current project). Open project menu.`
                                    : `${project.name}. Open project menu.`
                                }
                                tooltip={project.name}
                                onClick={() => {
                                  onAction({ kind: "open-project", project })
                                  onSelectProject(project.name)
                                }}
                              >
                                <EntityIcon icon={project.icon} color={project.color?.trim()} className="size-4" />
                              </SidebarMenuButton>
                            }
                          />
                          <PopoverContent side="right" align="start" sideOffset={8} className="w-64 p-1.5">
                            <div className="flex items-center gap-2 px-2 py-1.5">
                              <EntityIcon icon={project.icon} color={project.color?.trim()} className="size-4 shrink-0" />
                              <span className="min-w-0 truncate text-control font-medium">{project.name}</span>
                              {associated ? (
                                <span className="shrink-0 text-xs text-muted-foreground">Current project</span>
                              ) : null}
                            </div>
                            <RailFlyoutEnvironmentList
                              project={project}
                              envEntry={environmentsByProject[project.id]}
                              selectedEnvironment={
                                project.name === selectedProject ? (selectedEnvironment ?? null) : null
                              }
                              workspaceActive={destination === "workspace" && projectActive}
                              onSelectEnvironment={(environment) => {
                                setFlyoutProjectId(null)
                                onAction({ kind: "open-environment", project, environment })
                                onSelectEnvironment(project.name, environment.name)
                              }}
                              onAction={onAction}
                              onClose={() => setFlyoutProjectId(null)}
                            />
                          </PopoverContent>
                        </Popover>
                      </SidebarMenuItem>
                    )
                  })
                )}
              </SidebarMenu>
            </div>
          </SidebarGroupContent>
        </SidebarGroup>
      </div>
    )
  }

  return (
    <div className="flex min-h-0 flex-1 flex-col">
      <SidebarGroup className="shrink-0 pb-0">
        <SidebarGroupContent>
          <SidebarMenu>
            <SidebarMenuItem>
              <SidebarMenuButton
                isActive={destination === "dashboard" && !routeSuppressed}
                aria-current={destination === "dashboard" && !routeSuppressed ? "page" : undefined}
                tooltip="Projects dashboard"
                onClick={onOpenDashboard}
              >
                <LayoutDashboard aria-hidden="true" />
                <span>Dashboard</span>
              </SidebarMenuButton>
            </SidebarMenuItem>
            <SidebarMenuItem>
              <SidebarMenuButton
                isActive={destination === "inventory" && !routeSuppressed}
                aria-current={destination === "inventory" && !routeSuppressed ? "page" : undefined}
                tooltip="All projects"
                onClick={onOpenAllProjects}
              >
                <FolderGit2 aria-hidden="true" />
                <span>All Projects</span>
              </SidebarMenuButton>
            </SidebarMenuItem>
          </SidebarMenu>
        </SidebarGroupContent>
      </SidebarGroup>

      <div className="px-3 pb-2">
        <div className="relative">
          <Search
            className="pointer-events-none absolute top-1/2 left-2.5 size-3.5 -translate-y-1/2 text-muted-foreground"
            aria-hidden="true"
          />
          <Input
            aria-label="Search projects and environments"
            placeholder="Search projects…"
            className="pr-8 pl-8 text-sm"
            value={query}
            onChange={(event) => setQuery(event.target.value)}
            onKeyDown={(event) => {
              if (event.key === "Escape") clearSearch()
            }}
          />
          {searching ? (
            <Button
              type="button"
              variant="ghost"
              size="icon-xs"
              aria-label="Clear search"
              className="absolute top-1/2 right-1.5 -translate-y-1/2"
              onClick={clearSearch}
            >
              <X aria-hidden="true" />
            </Button>
          ) : null}
        </div>
      </div>

      <SidebarGroup className="min-h-0 flex-1 pt-0">
        <SidebarGroupLabel>Projects</SidebarGroupLabel>
        <SidebarGroupAction aria-label="New project" onClick={onCreate}>
          <Plus />
        </SidebarGroupAction>
        <SidebarGroupContent className="flex min-h-0 flex-1 flex-col">
          <div className="no-scrollbar min-h-0 flex-1 overflow-x-clip overflow-y-auto">
            <div onKeyDown={onListKeyDown}>
              <SidebarMenu>
                {loading ? (
                  <SidebarMenuItem aria-busy="true">
                    <Skeleton className="h-8 w-full" />
                  </SidebarMenuItem>
                ) : error && projects.length === 0 ? (
                  <li className="px-2 py-3 text-sm text-muted-foreground">
                    {error}
                  </li>
                ) : projects.length === 0 ? (
                  <li className="mx-1 my-2 grid justify-items-start gap-2 rounded-control border border-dashed px-3 py-3">
                    <FolderGit2 className="size-4 text-muted-foreground" aria-hidden="true" />
                    <div className="grid gap-0.5">
                      <p className="text-sm font-medium">No projects yet</p>
                      <p className="text-xs text-muted-foreground">Group environments and runtime secret configuration by project.</p>
                    </div>
                    <Button type="button" size="sm" variant="outline" onClick={onCreate}>
                      <Plus aria-hidden="true" /> Create project
                    </Button>
                  </li>
                ) : showEmptyFilter ? (
                  <li className="px-2 py-3 text-sm text-muted-foreground">
                    No project or environment matches the search.
                    <Button
                      type="button"
                      variant="link"
                      size="sm"
                      className="h-auto px-1 py-0 text-primary"
                      onClick={clearSearch}
                    >
                      Clear search
                    </Button>
                  </li>
                ) : (
                  visibleProjects.map(({ project, envs }) => (
                    <ProjectRow
                      key={project.id}
                      project={project}
                      envEntry={environmentsByProject[project.id]}
                      filteredEnvironments={searching ? envs : null}
                      isExpanded={isExpanded(project)}
                      projectActive={
                        destination === "workspace" &&
                        project.name === selectedProject &&
                        !routeSuppressed
                      }
                      associated={
                        project.name === selectedProject &&
                        !(
                          destination === "workspace" &&
                          project.name === selectedProject &&
                          !routeSuppressed
                        )
                      }
                      selectedEnvironment={
                        project.name === selectedProject ? (selectedEnvironment ?? null) : null
                      }
                      workspaceActive={destination === "workspace"}
                      registerRef={(id, element) => {
                        if (element) rowRefs.current.set(id, element)
                        else rowRefs.current.delete(id)
                      }}
                      focusId={focusId}
                      onFocusRow={focusRow}
                      onToggleExpand={() => toggleExpanded(project)}
                      onSelectProject={() => {
                        onAction({ kind: "open-project", project })
                        onSelectProject(project.name)
                      }}
                      onSelectEnvironment={(environment) => {
                        onAction({ kind: "open-environment", project, environment })
                        onSelectEnvironment(project.name, environment.name)
                      }}
                      onAction={onAction}
                    />
                  ))
                )}
              </SidebarMenu>
            </div>
          </div>
        </SidebarGroupContent>
      </SidebarGroup>
    </div>
  )
}

function ProjectRow({
  project,
  envEntry,
  filteredEnvironments,
  isExpanded,
  projectActive,
  associated,
  selectedEnvironment,
  workspaceActive,
  registerRef,
  focusId,
  onFocusRow,
  onToggleExpand,
  onSelectProject,
  onSelectEnvironment,
  onAction,
}: {
  project: ProjectSummary
  envEntry?: ProjectEnvironmentsEntry
  /** Non-null while searching: only these environments render. */
  filteredEnvironments: EnvironmentSummary[] | null
  isExpanded: boolean
  projectActive: boolean
  associated: boolean
  selectedEnvironment: string | null
  workspaceActive: boolean
  registerRef: (id: string, element: HTMLElement | null) => void
  focusId: string | null
  onFocusRow: (id: string) => void
  onToggleExpand: () => void
  onSelectProject: () => void
  onSelectEnvironment: (environment: EnvironmentSummary) => void
  onAction: (action: ProjectSidebarAction) => void
}) {
  const rowId = `project:${project.id}`
  const color = project.color?.trim()
  const envs: EnvironmentSummary[] =
    filteredEnvironments ??
    (envEntry?.status === "ready" ? envEntry.environments : [])
  const entryLoading = envEntry?.status === "loading"
  const entryError = envEntry?.status === "error" ? envEntry.message : null

  const row = (
    <div className="relative flex items-center">
      <SidebarMenuButton
        ref={(element) => registerRef(rowId, element)}
        isActive={projectActive}
        activeMark={false}
        aria-current={projectActive ? "page" : undefined}
        aria-label={
          associated ? `${project.name} (current project)` : undefined
        }
        title={associated ? `${project.name} — current project` : undefined}
        tooltip={project.name}
        className={cn(
          "min-w-0 flex-1 gap-1.5 pr-8 pl-8",
          associated && "ring-1 ring-primary/60 ring-inset",
        )}
        data-focused={focusId === rowId || undefined}
        onFocus={() => onFocusRow(rowId)}
        onClick={onSelectProject}
      >
        <EntityIcon icon={project.icon} color={color} className="size-4 shrink-0" />
        <span>{project.name}</span>
        <span
          aria-hidden="true"
          className="ml-auto shrink-0 text-xs text-muted-foreground tabular-nums"
        >
          {project.environmentCount}
        </span>
      </SidebarMenuButton>
      {project.environmentCount === 0 ? (
        <span
          aria-hidden="true"
          className="absolute top-1/2 left-2 flex size-4 -translate-y-1/2 items-center justify-center"
        >
          <span className="size-1 rounded-full bg-muted-foreground/50" />
        </span>
      ) : (
        <Button
          type="button"
          variant="ghost"
          size="icon-sm"
          className="absolute top-1/2 left-1.5 z-10 size-5 shrink-0 -translate-y-1/2 text-muted-foreground"
          aria-label={isExpanded ? `Collapse ${project.name}` : `Expand ${project.name}`}
          aria-expanded={isExpanded}
          onClick={onToggleExpand}
        >
          {isExpanded ? (
            <ChevronDown className="size-3.5" aria-hidden="true" />
          ) : (
            <ChevronRight className="size-3.5" aria-hidden="true" />
          )}
        </Button>
      )}
    </div>
  )

  return (
    <>
      <SidebarMenuItem>
        <ContextMenu>
          <ContextMenuTrigger render={row} />
          <ContextMenuContent>
            <ContextMenuItem onClick={onSelectProject}>
              <FolderGit2 /> Open project
            </ContextMenuItem>
            <ContextMenuItem onClick={() => onAction({ kind: "create-environment", project })}>
              <Plus /> New environment
            </ContextMenuItem>
            <ContextMenuSeparator />
            <ContextMenuItem onClick={() => onAction({ kind: "edit-project", project })}>
              <Pencil /> Rename / edit project…
            </ContextMenuItem>
            <ContextMenuItem onClick={() => onAction({ kind: "duplicate-project", project })}>
              <Copy /> Duplicate project…
            </ContextMenuItem>
            <ContextMenuItem onClick={() => onAction({ kind: "project-usage", project })}>
              <Activity /> View project usage
            </ContextMenuItem>
            <ContextMenuSeparator />
            <ContextMenuItem variant="destructive" onClick={() => onAction({ kind: "remove-project", project })}>
              <Trash2 /> Delete project…
            </ContextMenuItem>
          </ContextMenuContent>
        </ContextMenu>
      </SidebarMenuItem>
      {isExpanded ? (
        <li className="ml-4 border-l border-sidebar-border pl-2.5">
          {entryLoading ? (
            <div className="px-2 py-1.5" aria-busy="true">
              <Skeleton className="h-6 w-full" />
            </div>
          ) : entryError ? (
            <p className="px-2 py-1.5 text-xs text-muted-foreground">{entryError}</p>
          ) : project.environmentCount === 0 ? (
            <p className="px-2 py-1.5 text-xs text-muted-foreground">No environments yet.</p>
          ) : (
            <ul className="flex flex-col gap-0.5 py-0.5">
              {envs.map((environment) => (
                <EnvironmentRow
                  key={environment.id}
                  project={project}
                  environment={environment}
                  active={workspaceActive && projectActive && selectedEnvironment === environment.name}
                  registerRef={registerRef}
                  focusId={focusId}
                  onFocusRow={onFocusRow}
                  onSelect={() => onSelectEnvironment(environment)}
                  onAction={onAction}
                />
              ))}
            </ul>
          )}
        </li>
      ) : null}
    </>
  )
}

/**
 * Environment list inside a rail project flyout. Mirrors the expanded-tree
 * rows (default star, variable count, context menu) at flyout density;
 * selecting an environment closes the flyout through the caller's handler.
 */
function RailFlyoutEnvironmentList({
  project,
  envEntry,
  selectedEnvironment,
  workspaceActive,
  onSelectEnvironment,
  onAction,
  onClose,
}: {
  project: ProjectSummary
  envEntry?: ProjectEnvironmentsEntry
  selectedEnvironment: string | null
  workspaceActive: boolean
  onSelectEnvironment: (environment: EnvironmentSummary) => void
  onAction: (action: ProjectSidebarAction) => void
  onClose: () => void
}) {
  const entryLoading = envEntry?.status === "loading"
  const entryError = envEntry?.status === "error" ? envEntry.message : null
  const envs = envEntry?.status === "ready" ? envEntry.environments : []

  if (entryLoading) {
    return (
      <div className="grid gap-1 px-1 py-1" aria-busy="true">
        <Skeleton className="h-8 w-full" />
        <Skeleton className="h-8 w-full" />
      </div>
    )
  }
  if (entryError) {
    return <p className="px-2 py-1.5 text-xs text-muted-foreground">{entryError}</p>
  }
  if (envs.length === 0) {
    return (
      <div className="grid gap-1 px-2 py-1.5">
        <p className="text-xs text-muted-foreground">No environments yet.</p>
        <Button
          type="button"
          variant="ghost"
          size="sm"
          className="justify-start"
          onClick={() => {
            onClose()
            onAction({ kind: "create-environment", project })
          }}
        >
          <Plus aria-hidden="true" /> New environment
        </Button>
      </div>
    )
  }
  return (
    <ul className="flex flex-col gap-0.5 py-0.5" role="menu" aria-label={`Environments in ${project.name}`}>
      {envs.map((environment) => {
        const active = workspaceActive && selectedEnvironment === environment.name
        return (
          <li key={environment.id}>
            <ContextMenu>
              <ContextMenuTrigger
                render={
                  <button
                    type="button"
                    role="menuitem"
                    aria-current={active ? "page" : undefined}
                    onClick={() => onSelectEnvironment(environment)}
                    className={cn(
                      "flex h-8 w-full items-center gap-2 rounded-control px-2 text-left text-control outline-hidden hover:bg-hover hover:text-accent-foreground focus-visible:ring-2 focus-visible:ring-ring/50",
                      active && "bg-accent text-accent-foreground",
                    )}
                  >
                    <Settings2 aria-hidden="true" className="size-4 shrink-0" />
                    <span className="min-w-0 flex-1 truncate">{environment.name}</span>
                    {environment.isDefault ? (
                      <Star className="size-3 shrink-0 fill-current text-muted-foreground" aria-label="Default environment" />
                    ) : null}
                    {environment.variableCount > 0 ? (
                      <span
                        className="shrink-0 text-xs text-muted-foreground tabular-nums"
                        title={`${environment.variableCount} variables${environment.sensitiveCount > 0 ? `, ${environment.sensitiveCount} sensitive` : ""}`}
                      >
                        {environment.variableCount}
                      </span>
                    ) : null}
                  </button>
                }
              />
              <ContextMenuContent>
                <ContextMenuItem onClick={() => onSelectEnvironment(environment)}>
                  <Settings2 /> Open environment
                </ContextMenuItem>
                <ContextMenuSeparator />
                <ContextMenuItem
                  onClick={() => {
                    onClose()
                    onAction({ kind: "rename-environment", project, environment })
                  }}
                >
                  <Pencil /> Rename environment…
                </ContextMenuItem>
                <ContextMenuItem
                  onClick={() => {
                    onClose()
                    onAction({ kind: "clone-environment", project, environment })
                  }}
                >
                  <Copy /> Clone environment…
                </ContextMenuItem>
                <ContextMenuItem
                  onClick={() => {
                    onClose()
                    onAction({ kind: "manage-environment", project, environment })
                  }}
                >
                  <Settings2 /> Manage variables
                </ContextMenuItem>
                <ContextMenuItem
                  disabled={environment.isDefault}
                  onClick={() => {
                    onClose()
                    onAction({ kind: "set-default-environment", project, environment })
                  }}
                >
                  <Star /> Set as default environment
                </ContextMenuItem>
                <ContextMenuItem
                  onClick={() => {
                    onClose()
                    onAction({ kind: "environment-usage", project, environment })
                  }}
                >
                  <Play /> View execution history
                </ContextMenuItem>
                <ContextMenuItem
                  onClick={() => {
                    onClose()
                    onAction({ kind: "agent-instructions", project, environment })
                  }}
                >
                  <Bot /> Copy agent instructions
                </ContextMenuItem>
                <ContextMenuSeparator />
                <ContextMenuItem
                  variant="destructive"
                  onClick={() => {
                    onClose()
                    onAction({ kind: "remove-environment", project, environment })
                  }}
                >
                  <Trash2 /> Delete environment…
                </ContextMenuItem>
              </ContextMenuContent>
            </ContextMenu>
          </li>
        )
      })}
    </ul>
  )
}

const ENVIRONMENT_ROW_ID = (id: string) => `environment:${id}`

function EnvironmentRow({
  project,
  environment,
  active,
  registerRef,
  focusId,
  onFocusRow,
  onSelect,
  onAction,
}: {
  project: ProjectSummary
  environment: EnvironmentSummary
  active: boolean
  registerRef: (id: string, element: HTMLElement | null) => void
  focusId: string | null
  onFocusRow: (id: string) => void
  onSelect: () => void
  onAction: (action: ProjectSidebarAction) => void
}) {
  const rowId = ENVIRONMENT_ROW_ID(environment.id)
  const row = (
    <div className="flex items-center">
      <SidebarMenuButton
        ref={(element) => registerRef(rowId, element)}
        size="sm"
        isActive={active}
        aria-current={active ? "page" : undefined}
        tooltip={`${project.name} / ${environment.name}`}
        className="min-w-0 flex-1 gap-1.5 px-2"
        data-focused={focusId === rowId || undefined}
        onFocus={() => onFocusRow(rowId)}
        onClick={onSelect}
      >
        <Settings2 aria-hidden="true" className="size-4 shrink-0" />
        <span>{environment.name}</span>
        {environment.isDefault ? (
          <Star
            className="size-3 shrink-0 fill-current text-muted-foreground"
            aria-label="Default environment"
          />
        ) : null}
        <span
          className="ml-auto shrink-0 pr-1 text-xs text-muted-foreground tabular-nums"
          title={`${environment.variableCount} variables${environment.sensitiveCount > 0 ? `, ${environment.sensitiveCount} sensitive` : ""}`}
        >
          {environment.variableCount > 0 ? environment.variableCount : null}
        </span>
      </SidebarMenuButton>
    </div>
  )

  return (
    <li>
      <ContextMenu>
        <ContextMenuTrigger render={row} />
        <ContextMenuContent>
          <ContextMenuItem onClick={() => onAction({ kind: "open-environment", project, environment })}>
            <Settings2 /> Open environment
          </ContextMenuItem>
          <ContextMenuSeparator />
          <ContextMenuItem onClick={() => onAction({ kind: "rename-environment", project, environment })}>
            <Pencil /> Rename environment…
          </ContextMenuItem>
          <ContextMenuItem onClick={() => onAction({ kind: "clone-environment", project, environment })}>
            <Copy /> Clone environment…
          </ContextMenuItem>
          <ContextMenuItem onClick={() => onAction({ kind: "manage-environment", project, environment })}>
            <Settings2 /> Manage variables
          </ContextMenuItem>
          <ContextMenuItem
            disabled={environment.isDefault}
            onClick={() => onAction({ kind: "set-default-environment", project, environment })}
          >
            <Star /> Set as default environment
          </ContextMenuItem>
          <ContextMenuItem onClick={() => onAction({ kind: "environment-usage", project, environment })}>
            <Play /> View execution history
          </ContextMenuItem>
          <ContextMenuItem onClick={() => onAction({ kind: "agent-instructions", project, environment })}>
            <Bot /> Copy agent instructions
          </ContextMenuItem>
          <ContextMenuSeparator />
          <ContextMenuItem variant="destructive" onClick={() => onAction({ kind: "remove-environment", project, environment })}>
            <Trash2 /> Delete environment…
          </ContextMenuItem>
        </ContextMenuContent>
      </ContextMenu>
    </li>
  )
}
