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
  Settings2,
  Star,
  Trash2,
} from "lucide-react"

import { Button } from "@/components/ui/button"
import {
  ContextMenu,
  ContextMenuContent,
  ContextMenuItem,
  ContextMenuSeparator,
  ContextMenuTrigger,
} from "@/components/ui/context-menu"
import { Skeleton } from "@/components/ui/skeleton"
import { SearchInput } from "@/components/ui/search-input"
import {
  Popover,
  PopoverContent,
  PopoverTrigger,
} from "@/components/ui/popover"
import {
  SidebarGroup,
  SidebarGroupContent,
  SidebarGroupLabel,
  SidebarMenu,
  SidebarMenuButton,
  SidebarMenuItem,
  SidebarRailButton,
  SidebarTreeCount,
  SidebarTreeDisclosure,
  SidebarTreeRow,
  useSidebarCollapsed,
} from "@/components/ui/sidebar"
import { EntityIcon } from "@/components/pickers"
import type { EnvironmentSummary, ProjectSummary } from "@/features/projects/service"
import type { ProjectEnvironmentsEntry } from "./use-project-environments"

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
    const raw = localStorage.getItem("trvaru.sidebar.project-expansion.v1")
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
    const raw = localStorage.getItem("trvaru.sidebar.project-expansion.v1")
    const parsed = raw ? (JSON.parse(raw) as Record<string, unknown>) : {}
    parsed[vaultId] = [...expanded]
    localStorage.setItem("trvaru.sidebar.project-expansion.v1", JSON.stringify(parsed))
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

  // Vault switches swap the persisted expansion set during render (the
  // previous effect ran a frame later, flashing the old vault's rows).
  const [prevVaultId, setPrevVaultId] = useState(vaultId)
  if (prevVaultId !== vaultId) {
    setPrevVaultId(vaultId)
    setExpandedState(readExpansion(vaultId))
  }

  // Prune expansion ids that no longer resolve to a project (render-adjust
  // keyed on the projects list identity, persisted through the same wrapper
  // the old effect used so storage and state stay in step).
  const [prevProjects, setPrevProjects] = useState(projects)
  if (!loading && prevProjects !== projects) {
    setPrevProjects(projects)
    const known = new Set(projects.map((project) => project.id))
    const kept = [...expanded].filter((id) => known.has(id))
    if (kept.length !== expanded.size) {
      setExpanded(() => new Set(kept))
    }
  }

  // External navigation sync: the selected project/env always expands and
  // its project row is highlighted distinctly from the active destination.
  const selectedProjectRow = projects.find((project) => project.name === selectedProject) ?? null
  // Expansion adjust (render): the selected row expands in the same commit
  // that starts selecting it. Guarded by presence, so it settles after one
  // re-render and never fights a user collapse of a different row.
  if (selectedProjectRow && !expanded.has(selectedProjectRow.id)) {
    setExpanded((current) => {
      if (current.has(selectedProjectRow.id)) return current
      const next = new Set(current)
      next.add(selectedProjectRow.id)
      return next
    })
  }
  useEffect(() => {
    if (selectedProjectRow) onLoadEnvironments(selectedProjectRow.id)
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
      // Inlined (not isExpanded()) so the memo's deps are exact: searching
      // forces every project open; otherwise expansion state decides.
      if (searching || expanded.has(project.id)) {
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
        <SidebarGroup flush className="shrink-0">
          <SidebarGroupContent>
            <SidebarMenu>
              <SidebarMenuItem>
                <SidebarRailButton
                  isActive={destination === "dashboard" && !routeSuppressed}
                  aria-current={destination === "dashboard" && !routeSuppressed ? "page" : undefined}
                  aria-label="Projects dashboard"
                  tooltip="Projects dashboard"
                  onClick={onOpenDashboard}
                >
                  <LayoutDashboard aria-hidden="true" />
                </SidebarRailButton>
              </SidebarMenuItem>
              <SidebarMenuItem>
                <SidebarRailButton
                  isActive={destination === "inventory" && !routeSuppressed}
                  aria-current={destination === "inventory" && !routeSuppressed ? "page" : undefined}
                  aria-label="All projects"
                  tooltip="All projects"
                  onClick={onOpenAllProjects}
                >
                  <FolderGit2 aria-hidden="true" />
                </SidebarRailButton>
              </SidebarMenuItem>
            </SidebarMenu>
          </SidebarGroupContent>
        </SidebarGroup>
        <SidebarGroup raised className="min-h-0 flex-1">
          <div className="flex justify-center pb-1">
            <SidebarRailButton aria-label="New project" tooltip="New project" onClick={onCreate}>
              <Plus aria-hidden="true" />
            </SidebarRailButton>
          </div>
          <SidebarGroupContent className="flex min-h-0 flex-1 flex-col">
            <div className="no-scrollbar min-h-0 flex-1 overflow-x-clip overflow-y-auto">
              <SidebarMenu>
                {loading ? (
                  <SidebarMenuItem aria-busy="true">
                    <div className="flex justify-center px-2 py-1">
                      <Skeleton className="size-(--shell-nav-icon-size)" />
                    </div>
                  </SidebarMenuItem>
                ) : error && projects.length === 0 ? null : projects.length === 0 ? (
                  <SidebarMenuItem>
                    <SidebarRailButton
                      tooltip="No projects yet — create a project"
                      aria-label="No projects yet. Create a project"
                      onClick={onCreate}
                    >
                      <Plus aria-hidden="true" />
                    </SidebarRailButton>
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
                              <SidebarRailButton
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
                                <EntityIcon icon={project.icon} color={project.color?.trim()} />
                              </SidebarRailButton>
                            }
                          />
                          <PopoverContent side="right" align="start" sideOffset={8} padding="sm" className="w-64">
                            <div className="flex items-center gap-2 px-2 py-1">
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
      <SidebarGroup flush className="shrink-0">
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

      <div className="px-1 pb-2">
        <SearchInput
          ariaLabel="Search projects and environments"
          placeholder="Search projects…"
          value={query}
          onValueChange={setQuery}
          onClear={clearSearch}
        />
      </div>

      <SidebarGroup tight className="min-h-0 flex-1">
        <SidebarGroupLabel
          action={
            <Button type="button" variant="ghost" size="icon-sm" aria-label="New project" onClick={onCreate}>
              <Plus className="size-4" aria-hidden="true" />
            </Button>
          }
        >
          Projects
        </SidebarGroupLabel>
        <SidebarGroupContent className="flex min-h-0 flex-1 flex-col">
          <div className="no-scrollbar min-h-0 flex-1 overflow-x-clip overflow-y-auto">
            <div onKeyDown={onListKeyDown}>
              <div>
                {loading ? (
                  <div aria-busy="true" className="px-1 py-(--spacing-group-tight)">
                    <Skeleton className="h-(--shell-nav-height) w-full" />
                  </div>
                ) : error && projects.length === 0 ? (
                  <p className="px-2 py-2 text-xs text-muted-foreground">{error}</p>
                ) : projects.length === 0 ? (
                  <p className="px-2 py-2 text-xs text-muted-foreground">
                    No projects yet. Create one to group environments and runtime secret configuration.
                  </p>
                ) : showEmptyFilter ? (
                  <p className="px-2 py-2 text-xs text-muted-foreground">
                    No project or environment matches the search.{" "}
                    <Button
                      type="button"
                      variant="link"
                      size="bare-inline"
                      primary
                      onClick={clearSearch}
                    >
                      Clear search
                    </Button>
                  </p>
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
              </div>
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
    <SidebarTreeRow depth={0} selected={projectActive} associated={associated}>
      {project.environmentCount > 0 ? (
        <SidebarTreeDisclosure
          expanded={isExpanded}
          aria-label={isExpanded ? `Collapse ${project.name}` : `Expand ${project.name}`}
          onClick={onToggleExpand}
        >
          {isExpanded ? (
            <ChevronDown className="size-3" aria-hidden="true" />
          ) : (
            <ChevronRight className="size-3" aria-hidden="true" />
          )}
        </SidebarTreeDisclosure>
      ) : (
        <SidebarTreeDisclosure hasChildren={false} />
      )}
      {/* Row owns the hover/focus fill (see SidebarTreeRow); suppress inner ghost double-paint. */}
      <Button
        ref={(element) => registerRef(rowId, element)}
        type="button"
        variant="ghost"
        size="bare-inline"
        flush
        aria-current={projectActive ? "page" : undefined}
        aria-label={associated ? `${project.name} (current project)` : undefined}
        title={associated ? `${project.name} — current project` : project.name}
        className="min-w-0 flex-1 justify-start text-left"
        data-focused={focusId === rowId || undefined}
        onFocus={() => onFocusRow(rowId)}
        onClick={onSelectProject}
      >
        <EntityIcon icon={project.icon} color={color} className="size-4 shrink-0" />
        <span className="truncate">{project.name}</span>
        <SidebarTreeCount value={project.environmentCount} />
      </Button>
    </SidebarTreeRow>
  )

  return (
    <div>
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
      {isExpanded ? (
        <div>
          {entryLoading ? (
            <div className="py-(--spacing-group-tight) pl-5" aria-busy="true">
              <Skeleton className="h-(--shell-nav-height) w-full" />
            </div>
          ) : entryError ? (
            <p className="py-2 pl-6 text-xs text-muted-foreground">{entryError}</p>
          ) : project.environmentCount === 0 ? (
            <p className="py-2 pl-6 text-xs text-muted-foreground">No environments yet.</p>
          ) : (
            <div>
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
            </div>
          )}
        </div>
      ) : null}
    </div>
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
        <Skeleton className="h-(--shell-nav-height) w-full" />
        <Skeleton className="h-(--shell-nav-height) w-full" />
      </div>
    )
  }
  if (entryError) {
    return <p className="px-2 py-1 text-xs text-muted-foreground">{entryError}</p>
  }
  if (envs.length === 0) {
    return (
      <div className="grid gap-1 px-2 py-1">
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
    <ul className="flex flex-col gap-(--spacing-group-tight) py-(--spacing-group-tight)" role="menu" aria-label={`Environments in ${project.name}`}>
      {envs.map((environment) => {
        const active = workspaceActive && selectedEnvironment === environment.name
        return (
          <li key={environment.id}>
            <ContextMenu>
              <ContextMenuTrigger
                render={
                  <SidebarTreeRow depth={1} selected={active} className="w-full">
                    <SidebarTreeDisclosure hasChildren={false} />
                    <span
                      role="menuitem"
                      aria-current={active ? "page" : undefined}
                      tabIndex={0}
                      onClick={() => onSelectEnvironment(environment)}
                      onKeyDown={(event) => {
                        if (event.key === "Enter") onSelectEnvironment(environment)
                      }}
                      className="flex h-auto min-w-0 flex-1 cursor-pointer items-center gap-(--spacing-group) rounded-control px-1 py-0 text-left outline-hidden focus-visible:ring-2 focus-visible:ring-sidebar-ring"
                    >
                      <Settings2 aria-hidden="true" className="size-4 shrink-0" />
                      <span className="min-w-0 flex-1 truncate">{environment.name}</span>
                      {environment.isDefault ? (
                        <Star className="size-3.5 shrink-0 fill-current text-muted-foreground" aria-label="Default environment" />
                      ) : null}
                      {environment.variableCount > 0 ? (
                        <SidebarTreeCount
                          value={environment.variableCount}
                          title={`${environment.variableCount} variables${environment.sensitiveCount > 0 ? `, ${environment.sensitiveCount} sensitive` : ""}`}
                        />
                      ) : null}
                    </span>
                  </SidebarTreeRow>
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
    <SidebarTreeRow depth={1} selected={active}>
      <SidebarTreeDisclosure hasChildren={false} />
      {/* Row owns the hover/focus fill (see SidebarTreeRow); suppress inner ghost double-paint. */}
      <Button
        ref={(element) => registerRef(rowId, element)}
        type="button"
        variant="ghost"
        size="bare-inline"
        flush
        aria-current={active ? "page" : undefined}
        title={`${project.name} / ${environment.name}`}
        className="min-w-0 flex-1 justify-start text-left"
        data-focused={focusId === rowId || undefined}
        onFocus={() => onFocusRow(rowId)}
        onClick={onSelect}
      >
        <Settings2 aria-hidden="true" className="size-4 shrink-0" />
        <span className="truncate">{environment.name}</span>
        {environment.isDefault ? (
          <Star
            className="size-3.5 shrink-0 fill-current text-muted-foreground"
            aria-label="Default environment"
          />
        ) : null}
        <SidebarTreeCount
          value={environment.variableCount > 0 ? environment.variableCount : null}
          title={`${environment.variableCount} variables${environment.sensitiveCount > 0 ? `, ${environment.sensitiveCount} sensitive` : ""}`}
        />
      </Button>
    </SidebarTreeRow>
  )

  return (
    <div>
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
    </div>
  )
}
