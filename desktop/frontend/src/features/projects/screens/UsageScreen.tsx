import { useEffect, useLayoutEffect, useMemo, useRef, useState } from "react"
import {
  Activity,
  ArrowDown,
  ArrowUp,
  ArrowUpDown,
  Download,
  Pause,
  Play,
  RefreshCw,
  Search,
  SlidersHorizontal,
  TriangleAlert,
  X,
} from "lucide-react"

import { PageBody } from "@/components/layout/page"
import { displayZoneName, formatBucketLabel, formatBucketTick, formatTimestamp } from "@/lib/format"
import { executionStatusVariant, recordedOutcomeVariant } from "@/lib/execution-status"
import { useVisibleRefresh } from "@/hooks/use-visible-refresh"
import { Alert, AlertAction, AlertDescription, AlertTitle } from "@/components/ui/alert"
import { Badge } from "@/components/ui/badge"
import { Button } from "@/components/ui/button"
import {
  DropdownMenu,
  DropdownMenuCheckboxItem,
  DropdownMenuContent,
  DropdownMenuItem,
  DropdownMenuTrigger,
} from "@/components/ui/dropdown-menu"
import { Empty, EmptyDescription, EmptyHeader, EmptyMedia, EmptyTitle } from "@/components/ui/empty"
import { Input } from "@/components/ui/input"
import {
  Select,
  SelectContent,
  SelectItem,
  SelectTrigger,
  SelectValue,
} from "@/components/ui/select"
import { Skeleton } from "@/components/ui/skeleton"
import {
  Table,
  TableBody,
  TableCell,
  TableHead,
  TableHeader,
  TableRow,
} from "@/components/ui/table"
import { Tabs, TabsContent, TabsList, TabsTrigger } from "@/components/ui/tabs"
import {
  ChartFrame,
  DashboardFilterSelect,
  DashboardHeader,
  DashboardRangeFilter,
  DEFAULT_REFRESH_MS,
  DistributionBar,
  DistributionChart,
  EmptyAnalytics,
  FilterBar,
  LiveStatusIndicator,
  MetricStrip,
  OUTCOME_COLORS,
  ResponsiveDataTable,
  SEMANTIC_COLORS,
  StatusIndicator,
  TimeSeriesChart,
  formatCount,
  formatDuration,
  formatDurationTick,
  percentChange,
  useAnalyticsResource,
  useAutoRefresh,
  useDashboardRange,
  type LiveState,
  type MetricGroupDef,
} from "@/features/dashboard/shared"
import { shortId } from "@/features/dashboard/shared/format"
import type { DashboardService } from "@/features/dashboard/service"
import type { VaultMode } from "@/features/workspace/use-vault-mode"
import { ExecutionDetailSheet } from "../components/ExecutionDetailSheet"
import type {
  EnvironmentSummary,
  ProjectSummary,
  ProjectsService,
  UsageEvent,
  UsageExecution,
  UsageStats,
} from "../service"
import { buildActivityExport, type ActivityExportFormat } from "./activity-export"

const PAGE_SIZE = 10
const EVENTS_PAGE_SIZE = 50
const EXECUTIONS_PAGE_SIZE = 200

/** Mirrors the engine's active-status vocabulary (analytics ACTIVE_STATUSES). */
const ACTIVE_STATUSES = new Set([
  "requested",
  "resolving",
  "awaiting-authorization",
  "awaiting-approval",
  "authorized",
  "starting",
  "running",
])

type ExplorerView = "executions" | "running" | "events" | "credentials" | "agents" | "policy"
type ExecSortKey = "requestedAt" | "projectName" | "executable" | "status" | "durationMs"
type SortDir = "asc" | "desc"
type ChartMetric = "executions" | "deliveries" | "activity" | "durationMs"
type OptionalColumn = "started" | "runConfiguration" | "agent" | "source" | "injections"

const OPTIONAL_COLUMNS: OptionalColumn[] = [
  "started",
  "runConfiguration",
  "agent",
  "source",
  "injections",
]
const COLUMNS_STORAGE_KEY = "trvaru.runtime.execution-columns.v1"

function readVisibleColumns(): ReadonlySet<OptionalColumn> {
  try {
    const raw = localStorage.getItem(COLUMNS_STORAGE_KEY)
    if (!raw) return new Set(OPTIONAL_COLUMNS)
    const parsed: unknown = JSON.parse(raw)
    if (!Array.isArray(parsed)) return new Set(OPTIONAL_COLUMNS)
    return new Set(
      parsed.filter(
        (entry): entry is OptionalColumn =>
          typeof entry === "string" && (OPTIONAL_COLUMNS as string[]).includes(entry),
      ),
    )
  } catch {
    return new Set(OPTIONAL_COLUMNS)
  }
}

function writeVisibleColumns(columns: ReadonlySet<OptionalColumn>) {
  try {
    localStorage.setItem(COLUMNS_STORAGE_KEY, JSON.stringify([...columns]))
  } catch {
    // A storage failure only loses the preference for the next session.
  }
}

const CHART_METRICS: Array<{ id: ChartMetric; label: string }> = [
  { id: "executions", label: "Executions" },
  { id: "deliveries", label: "Deliveries (variables)" },
  { id: "activity", label: "Executions + deliveries" },
  { id: "durationMs", label: "Duration" },
]

const ENGINE_EVENT_TYPES = ["execution-requested", "process-started", "process-exited"]

const EXPLORER_VIEWS: Array<{ id: ExplorerView; label: string }> = [
  { id: "executions", label: "Executions" },
  { id: "running", label: "Unfinished records" },
  { id: "events", label: "All activity" },
  { id: "credentials", label: "Secret injections" },
  { id: "agents", label: "Agents" },
  { id: "policy", label: "Policy" },
]

function downloadTextFile(fileName: string, mimeType: string, contents: string): void {
  const blob = new Blob([contents], { type: mimeType })
  const url = URL.createObjectURL(blob)
  try {
    const anchor = document.createElement("a")
    anchor.href = url
    anchor.download = fileName
    anchor.click()
  } finally {
    URL.revokeObjectURL(url)
  }
}

/**
 * Runtime Activity & Execution Monitor.
 *
 * Every number comes from the Rust usage/analytics services over recorded
 * managed executions and their credential references. Trvaru records those
 * executions (with timeline events); it does not record credential reveal or
 * copy, and denials rejected before a durable execution context exists are not persisted —
 * so counts derived from records remain lower bounds, unfinished records are
 * never presented as live processes, and empty views state their coverage
 * gap instead of charting invented zeros.
 */
export function UsageScreen({
  service,
  dashboardService,
  vaultId,
  vaultLabel,
  mode = "projects",
  initialProjectId,
  initialEnvironmentId,
  initialCredentialId,
  onOpenProject,
  onOpenProjects,
  onOpenCredentials,
}: {
  service: ProjectsService
  dashboardService?: DashboardService
  vaultId?: string
  vaultLabel?: string
  /** Workspace mode: credential mode leads with credential usage, project mode with executions. */
  mode?: VaultMode
  /** Pre-filters the investigation when it is opened from a project. */
  initialProjectId?: string
  /** Pre-filters the investigation when it is opened from an environment. */
  initialEnvironmentId?: string
  /** Pre-filters the investigation when it is opened from a credential. */
  initialCredentialId?: string
  /** Opens the project that owns a selected execution. */
  onOpenProject?: (projectName: string) => void
  /** Opens the projects workspace (where managed executions are run). */
  onOpenProjects?: () => void
  /** Opens the credentials workspace. */
  onOpenCredentials?: () => void
}) {
  const range = useDashboardRange("7d")
  const request = range.request
  const [paused, setPaused] = useState(false)
  // One automatic timer: the visible-refresh hook supplies the manual nonce,
  // while the auto-refresh hook owns cadence, pause, and the hidden-window
  // guard. Pausing therefore stops every automatic read.
  const [refreshNonce, requestRefresh] = useVisibleRefresh(30_000, false)
  const auto = useAutoRefresh({
    intervalMs: DEFAULT_REFRESH_MS,
    paused,
    onPausedChange: setPaused,
    onTick: () => {
      requestRefresh()
      // Slide the window forward with the clock; a fixed custom window keeps
      // its own bounds and is labelled historical instead.
      range.refresh()
    },
  })
  // Fixed at mount for the historical/live distinction; comparing against it
  // keeps Date.now() out of render.
  const [openedAt] = useState(() => Date.now())

  const [stats, setStats] = useState<UsageStats | null>(null)
  const [statsError, setStatsError] = useState<string | null>(null)
  const [projects, setProjects] = useState<ProjectSummary[]>([])
  const [environments, setEnvironments] = useState<EnvironmentSummary[]>([])
  const [projectId, setProjectId] = useState(initialProjectId ?? "")
  const [environmentId, setEnvironmentId] = useState(initialEnvironmentId ?? "")
  const [status, setStatus] = useState("")
  const [search, setSearch] = useState("")
  const [credentialFilter, setCredentialFilter] = useState(initialCredentialId ?? "")
  const [runConfigFilter, setRunConfigFilter] = useState("")
  const [agentFilter, setAgentFilter] = useState("")
  const [executableFilter, setExecutableFilter] = useState("")
  const [durationFilter, setDurationFilter] = useState("")
  const [eventTypeFilter, setEventTypeFilter] = useState("")
  const [runConfigurations, setRunConfigurations] = useState<Array<{ id: string; name: string }>>([])
  const [metricsExpanded, setMetricsExpanded] = useState(false)
  const [analyticsExpanded, setAnalyticsExpanded] = useState(true)
  const [visibleColumns, setVisibleColumns] = useState<ReadonlySet<OptionalColumn>>(
    readVisibleColumns,
  )
  // A clipped interval picked from the runtime timeline. It narrows
  // executions locally and bounds the All activity event query to the
  // same bucket, so the chip, rows, and explorer copy agree on scope.
  const [windowSelection, setWindowSelection] = useState<{ start: string; label: string } | null>(
    null,
  )
  const [executions, setExecutions] = useState<UsageExecution[]>([])
  const [executionsTotal, setExecutionsTotal] = useState<number | undefined>(undefined)
  const [execLoading, setExecLoading] = useState(true)
  const [execError, setExecError] = useState<string | null>(null)
  const executionsRequestId = useRef(0)
  const [selectedExecution, setSelectedExecution] = useState<string | null>(null)
  const [view, setView] = useState<ExplorerView>("executions")
  const [chartMetric, setChartMetric] = useState<ChartMetric>("executions")
  const [usageScope, setUsageScope] = useState<"projects" | "environments">("projects")
  const [sortKey, setSortKey] = useState<ExecSortKey>("requestedAt")
  const [sortDir, setSortDir] = useState<SortDir>("desc")
  const [page, setPage] = useState(0)
  // Clearing the project selection empties the dependent lists in the same
  // commit (render-adjust; the empty initializers already cover mount).
  // The run-configuration value must clear with any project change: configs
  // belong to one project, so keeping the old value in either the cleared
  // state or a directly switched project silently hides every run that
  // does not carry the previous project's configuration id.
  const [prevProjectIdForLists, setPrevProjectIdForLists] = useState(projectId)
  if (prevProjectIdForLists !== projectId) {
    setPrevProjectIdForLists(projectId)
    setRunConfigFilter("")
    if (!projectId) {
      setEnvironments([])
      setRunConfigurations([])
    }
  }

  // An interval picked under one period must not survive a period switch:
  // the new period's buckets start at different instants, so a carried-over
  // selection would narrow the explorer to a stale window (and, once
  // intersected with the new period, could invert to an empty query the
  // user never asked for). Detect the switch during render — the same
  // commit as the preset/custom change — and clear it. Sliding presets
  // keep the preset identity, so a live Today tick never clears a valid
  // in-period selection; the query bounds alone advance with the period.
  const [prevRangeIdentityForWindow, setPrevRangeIdentityForWindow] = useState(
    JSON.stringify([range.preset, range.custom?.since ?? "", range.custom?.until ?? ""]),
  )
  const rangeIdentityForWindow = JSON.stringify([
    range.preset,
    range.custom?.since ?? "",
    range.custom?.until ?? "",
  ])
  if (prevRangeIdentityForWindow !== rangeIdentityForWindow) {
    setPrevRangeIdentityForWindow(rangeIdentityForWindow)
    setWindowSelection(null)
  }

  const [events, setEvents] = useState<UsageEvent[]>([])
  const [eventsCursor, setEventsCursor] = useState<string | undefined>(undefined)
  const [eventsLoading, setEventsLoading] = useState(false)
  const [eventsLoadingMore, setEventsLoadingMore] = useState(false)
  const [eventsError, setEventsError] = useState<string | null>(null)
  const [eventsLoaded, setEventsLoaded] = useState(false)
  // Monotonic id for event requests. The page effect and load-more share it,
  // so a response issued under an older filter set can never append rows or
  // move the cursor once that filter set has been replaced.
  const eventsRequestId = useRef(0)
  // Query identity for loaded event pages. A refresh nonce or sliding
  // preset window is the same query and merges into the loaded pages; a
  // changed filter, custom window, or selected interval is a new query
  // and resets pagination.
  const eventsQueryKey = JSON.stringify([
    view,
    projectId,
    environmentId,
    credentialFilter,
    eventTypeFilter,
    range.preset,
    range.custom?.since ?? "",
    range.custom?.until ?? "",
    windowSelection?.start ?? "",
  ])
  const loadedEventsQueryKey = useRef(eventsQueryKey)
  const scrollRef = useRef<HTMLDivElement | null>(null)
  const eventsRefreshAnchor = useRef<{ scrollTop: number; height: number } | null>(null)
  const [eventsRefreshEpoch, setEventsRefreshEpoch] = useState(0)

  const dashboardQuery = request
    ? {
        ...request,
        vaultId,
        projectId: projectId || undefined,
        environmentId: environmentId || undefined,
      }
    : null
  const projectsResource = useAnalyticsResource(
    dashboardService && dashboardQuery
      ? () => dashboardService.projectsDashboard(dashboardQuery)
      : null,
    [dashboardService, vaultId, request?.since, request?.until, request?.bucket, projectId, environmentId, refreshNonce],
  )
  const credentialsResource = useAnalyticsResource(
    dashboardService && dashboardQuery
      ? () => dashboardService.credentialsDashboard(dashboardQuery)
      : null,
    [dashboardService, vaultId, request?.since, request?.until, request?.bucket, projectId, environmentId, refreshNonce],
  )
  const projectsDashboard = projectsResource.data
  const credentialsDashboard = credentialsResource.data
  const dashboardsLoading = projectsResource.loading || credentialsResource.loading

  // The clipped interval's engine bounds. Events are queried inside the
  // bucket; executions filter locally by the same half-open range. The
  // bucket end is exclusive, while the event listing includes its `until`
  // bound, so the query ends one millisecond before the next bucket.
  //
  // The bucket is always intersected with the applied period: the final
  // bucket of a live period (e.g. Today's current hour) extends past the
  // period's `until`, and while paused that `until` is frozen — an event
  // recorded later inside the bucket must not leak into the narrowed
  // explorer until the period itself advances past it. The same
  // intersection also keeps a late-arriving bucket start from preceding
  // the period's `since`. When the intersection is empty (selection
  // outside the applied period, e.g. after the range moved underneath
  // it), the query bounds invert so the engine can only return no rows.
  const intervalWindowMs = request?.bucket === "hour" ? 3_600_000 : 86_400_000
  const intervalStartMs = windowSelection ? Date.parse(windowSelection.start) : null
  const periodSinceMs = request?.since ? Date.parse(request.since) : null
  const periodUntilMs = request?.until ? Date.parse(request.until) : null
  const hasInterval = intervalStartMs !== null && Number.isFinite(intervalStartMs)
  const intervalStartBoundMs = hasInterval
    ? Math.max(
        intervalStartMs,
        periodSinceMs !== null && Number.isFinite(periodSinceMs) ? periodSinceMs : intervalStartMs,
      )
    : null
  const intervalEndBoundMs = hasInterval
    ? Math.min(
        intervalStartMs + intervalWindowMs - 1,
        periodUntilMs !== null && Number.isFinite(periodUntilMs)
          ? periodUntilMs
          : intervalStartMs + intervalWindowMs - 1,
      )
    : null
  const intervalSince = intervalStartBoundMs !== null ? new Date(intervalStartBoundMs).toISOString() : request?.since
  const intervalUntil = intervalEndBoundMs !== null ? new Date(intervalEndBoundMs).toISOString() : request?.until

  function refreshAll() {
    range.refresh()
    // refreshNonce is a dependency of every evidence resource below; one
    // increment performs a single bounded reload per resource.
    requestRefresh()
  }

  // Lifetime statistics (status vocabulary + all-time totals for empty states).
  useEffect(() => {
    let cancelled = false
    ;(async () => {
      try {
        const next = await service.usageStats()
        if (!cancelled) {
          setStats(next)
          setStatsError(null)
        }
      } catch (cause) {
        if (!cancelled) {
          setStats(null)
          setStatsError(cause instanceof Error ? cause.message : "Usage statistics could not be loaded.")
        }
      }
    })()
    return () => {
      cancelled = true
    }
  }, [service, refreshNonce])

  useEffect(() => {
    let cancelled = false
    service
      .listProjects()
      .then((rows) => { if (!cancelled) setProjects(rows) })
      .catch(() => { if (!cancelled) setProjects([]) })
    return () => {
      cancelled = true
    }
  }, [service, refreshNonce])

  // No project selected: the environment list is empty by derivation
  // (render-adjust below), so the effect only fetches when a project is
  // actually chosen.
  useEffect(() => {
    if (!projectId) return
    const project = projects.find((item) => item.id === projectId)
    if (!project) return
    let cancelled = false
    service
      .listEnvironments(project.name)
      .then((rows) => { if (!cancelled) setEnvironments(rows) })
      .catch(() => { if (!cancelled) setEnvironments([]) })
    return () => { cancelled = true }
  }, [projectId, projects, service])

  // Executions honor project/environment/status server-side and the
  // selected period via since/until. The screen follows every engine page
  // to exhaustion so search, local filters, sorting, export, and the
  // displayed total operate on the complete matching set—not whichever
  // single page happened to be fetched first. Text and the remaining
  // explorer filters still apply locally after that complete load.
  useEffect(() => {
    const requestId = ++executionsRequestId.current
    let cancelled = false
    const isCurrent = () => !cancelled && requestId === executionsRequestId.current
    ;(async () => {
      setExecLoading(true)
      setExecutionsTotal(undefined)
      try {
        const collected: UsageExecution[] = []
        const seen = new Set<string>()
        let cursor: string | undefined
        let total: number | undefined
        // The engine guarantees cursor progress for a fixed snapshot, but
        // bound the loop defensively: repeated cursors fail closed rather
        // than looping forever or presenting a partial set as complete.
        for (let pageIndex = 0; pageIndex < 100; pageIndex += 1) {
          const pageResult = await service.listExecutionPage({
            projectId: projectId || undefined,
            environmentId: environmentId || undefined,
            status: status || undefined,
            since: request?.since,
            until: request?.until,
            limit: EXECUTIONS_PAGE_SIZE,
            cursor,
          })
          if (!isCurrent()) return
          total = pageResult.total
          for (const row of pageResult.items) {
            if (!seen.has(row.id)) {
              seen.add(row.id)
              collected.push(row)
            }
          }
          if (!pageResult.nextCursor) break
          if (pageResult.nextCursor === cursor) throw new Error("Execution pagination did not advance.")
          cursor = pageResult.nextCursor
          if (pageIndex === 99) throw new Error("Execution pagination exceeded the page limit.")
        }
        if (!isCurrent()) return
        if (total !== collected.length) {
          throw new Error(
            `Execution pagination returned ${collected.length} of ${total ?? "?" } matching executions.`,
          )
        }
        setExecutions(collected)
        setExecutionsTotal(total)
        setExecError(null)
      } catch (cause) {
        if (!isCurrent()) return
        setExecutions([])
        setExecutionsTotal(undefined)
        setExecError(cause instanceof Error ? cause.message : "Executions could not be loaded.")
      } finally {
        if (isCurrent()) setExecLoading(false)
      }
    })()
    return () => {
      cancelled = true
      executionsRequestId.current += 1
    }
  }, [service, projectId, environmentId, status, request?.since, request?.until, refreshNonce])

  // Timeline events load only when their view is open, cursor-paginated.
  // A new query resets pagination. A same-query refresh (nonce or sliding
  // preset window) merges a fresh first page into the pages already
  // loaded, preserving rows, their tail cursor, and scroll position.
  // Event rows are immutable records, so fresher rows at the head never
  // rewrite older loaded rows; the merge is anchored on the previously
  // loaded first row.
  useEffect(() => {
    if (view !== "events") return
    const requestId = ++eventsRequestId.current
    let cancelled = false
    const isCurrent = () => !cancelled && requestId === eventsRequestId.current
    // The recorded key names the pages currently loaded. A refresh that
    // merges into them keeps it; a reset replaces the pages, so the
    // recorded key follows the new query once its first page commits.
    const isRefreshOfLoadedPages = loadedEventsQueryKey.current === eventsQueryKey
    if (!isRefreshOfLoadedPages) {
      loadedEventsQueryKey.current = eventsQueryKey
    }
    ;(async () => {
      // A reset supersedes any load-more still in flight for the old query.
      // A same-query refresh shares the request id instead, so it reads
      // the latest loaded rows and tail cursor when its page resolves.
      if (!isRefreshOfLoadedPages) {
        setEventsLoading(true)
        setEvents([])
        setEventsCursor(undefined)
        setEventsLoaded(false)
      }
      setEventsLoadingMore(false)
      setEventsError(null)
      try {
        const pageResult = await service.listUsageEvents({
          projectId: projectId || undefined,
          environmentId: environmentId || undefined,
          credentialId: credentialFilter || undefined,
          eventType: eventTypeFilter || undefined,
          since: intervalSince,
          until: intervalUntil,
          limit: EVENTS_PAGE_SIZE,
        })
        if (!isCurrent()) return
        if (isRefreshOfLoadedPages) {
          // Anchor on the rows visible when the refresh completes, not
          // when it was issued: a load-more may have appended meanwhile.
          const scroller = scrollRef.current
          const anchoredScrollTop = scroller?.scrollTop ?? 0
          const anchoredScrollHeight = scroller?.scrollHeight ?? 0
          let mergedLength = 0
          setEvents((current) => {
            if (current.length === 0) {
              mergedLength = pageResult.items.length
              return pageResult.items
            }
            const loadedIds = new Set(current.map((row) => row.id))
            const anchorIndex = pageResult.items.findIndex((row) => row.id === current[0].id)
            // Fresher rows sit above the loaded head. Keep every loaded
            // row from that anchor onward, skipping duplicates.
            const inserted =
              anchorIndex >= 0
                ? pageResult.items.slice(0, anchorIndex)
                : pageResult.items.filter((row) => !loadedIds.has(row.id))
            const merged = [...inserted, ...current]
            mergedLength = merged.length
            return merged
          })
          // The tail cursor only moves when this refresh loaded the whole
          // set (no cursor was pending); otherwise it still names the last
          // loaded row and remains valid after fresher rows are inserted.
          if (mergedLength <= pageResult.items.length) {
            setEventsCursor(pageResult.nextCursor)
          }
          eventsRefreshAnchor.current = { scrollTop: anchoredScrollTop, height: anchoredScrollHeight }
          setEventsRefreshEpoch((epoch) => epoch + 1)
        } else {
          setEvents(pageResult.items)
          setEventsCursor(pageResult.nextCursor)
        }
        setEventsLoaded(true)
      } catch (cause) {
        if (isCurrent()) {
          setEventsError(cause instanceof Error ? cause.message : "Events could not be loaded.")
          setEventsLoaded(true)
        }
      } finally {
        if (isCurrent()) setEventsLoading(false)
      }
    })()
    return () => {
      cancelled = true
      // Also invalidate load-more: its rows belong to the replaced loaded set.
      eventsRequestId.current += 1
    }
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [service, eventsQueryKey, request?.since, request?.until, refreshNonce])

  // Commit the refreshed rows first, then restore the scroller by the
  // height the merge added above the previously loaded head. When nothing
  // was added above, the pending offset is zero and scrollTop is unchanged.
  // The pending anchor is consumed imperatively so no render-phase or
  // post-commit state churn is needed.
  useLayoutEffect(() => {
    const restored = eventsRefreshAnchor.current
    if (!restored || eventsRefreshEpoch === 0) return
    eventsRefreshAnchor.current = null
    const scroller = scrollRef.current
    if (scroller) {
      const addedHeight = Math.max(0, scroller.scrollHeight - restored.height)
      scroller.scrollTop = restored.scrollTop + addedHeight
    }
  }, [events, eventsRefreshEpoch])

  // The recorded query identity is advanced inside the events effect
  // itself, only on a reset run. A nonce-only re-run must not overwrite
  // it, or the next query change would be misread as a refresh of pages
  // it does not belong to.

  async function loadMoreEvents() {
    if (!eventsCursor || eventsLoadingMore) return
    const requestId = eventsRequestId.current
    setEventsLoadingMore(true)
    setEventsError(null)
    try {
      const pageResult = await service.listUsageEvents({
        projectId: projectId || undefined,
        environmentId: environmentId || undefined,
        credentialId: credentialFilter || undefined,
        eventType: eventTypeFilter || undefined,
        since: intervalSince,
        until: intervalUntil,
        limit: EVENTS_PAGE_SIZE,
        cursor: eventsCursor,
      })
      if (requestId !== eventsRequestId.current) return
      setEvents((current) => {
        const seen = new Set(current.map((event) => event.id))
        return [...current, ...pageResult.items.filter((event) => !seen.has(event.id))]
      })
      setEventsCursor(pageResult.nextCursor)
    } catch (cause) {
      if (requestId !== eventsRequestId.current) return
      setEventsError(cause instanceof Error ? cause.message : "More events could not be loaded.")
    } finally {
      // A superseded request must not clear the loading flag of a newer one.
      if (requestId === eventsRequestId.current) setEventsLoadingMore(false)
    }
  }

  // No project selected: the run-configuration list is empty by
  // derivation (render-adjust below), so the effect only fetches when a
  // project is actually chosen.
  useEffect(() => {
    if (!projectId) return
    const project = projects.find((item) => item.id === projectId)
    if (!project) return
    let cancelled = false
    service
      .listRunConfigurations?.(project.name)
      .then((rows) => {
        if (!cancelled) setRunConfigurations(rows.map((row) => ({ id: row.id, name: row.name })))
      })
      .catch(() => {
        if (!cancelled) setRunConfigurations([])
      })
    return () => { cancelled = true }
  }, [service, projectId, projects, refreshNonce])

  // Run-configuration and agent filters read the widened list fields the
  // engine now returns on usage_list rows (ids only; client-side filter
  // over the period-fetched set, exactly like status/search).
  const runConfigurationLabel = useMemo(() => {
    const current = new Map(runConfigurations.map((row) => [row.id, row.name]))
    return (execution: UsageExecution) => {
      if (!execution.runConfigurationId) return "Ad-hoc"
      return execution.runConfigurationName ?? current.get(execution.runConfigurationId) ?? shortId(execution.runConfigurationId)
    }
  }, [runConfigurations])
  const runConfigurationOptions = useMemo(
    () =>
      [...new Set(executions.map((execution) => execution.runConfigurationId).filter(Boolean) as string[])]
        .sort()
        .map((id) => {
          const row = executions.find((execution) => execution.runConfigurationId === id)
          return { value: id, label: row ? runConfigurationLabel(row) : shortId(id) }
        }),
    [executions, runConfigurationLabel],
  )
  const agentOptions = useMemo(() => {
    const ids = new Set<string>()
    for (const execution of executions) if (execution.agentId) ids.add(execution.agentId)
    for (const agent of projectsDashboard?.agents ?? []) if (agent.agentId) ids.add(agent.agentId)
    return [...ids]
      .sort()
      .map((id) => ({ value: id, label: projectsDashboard?.agents.find((a) => a.agentId === id)?.label ?? shortId(id) }))
  }, [executions, projectsDashboard])

  const executableOptions = useMemo(
    () => [...new Set(executions.map((execution) => execution.executable))].sort().map((value) => ({ value, label: value })),
    [executions],
  )

  const filteredExecutions = useMemo(() => {
    const needle = search.trim().toLowerCase()
    const windowStart = intervalStartMs
    const windowMs = intervalWindowMs
    return executions.filter((execution) => {
      if (windowStart !== null) {
        const at = Date.parse(execution.requestedAt)
        if (!Number.isFinite(at) || at < windowStart || at >= windowStart + windowMs) return false
      }
      if (status && execution.status !== status) return false
      if (runConfigFilter && execution.runConfigurationId !== runConfigFilter) return false
      if (agentFilter && execution.agentId !== agentFilter) return false
      if (executableFilter && execution.executable !== executableFilter) return false
      if (durationFilter) {
        const duration = execution.durationMs
        if (duration === undefined) return false
        if (durationFilter === "under-1s" && duration >= 1_000) return false
        if (durationFilter === "1-10s" && (duration < 1_000 || duration >= 10_000)) return false
        if (durationFilter === "10-60s" && (duration < 10_000 || duration >= 60_000)) return false
        if (durationFilter === "over-60s" && duration < 60_000) return false
      }
      if (!needle) return true
      return [execution.executable, execution.projectName, ...execution.environmentNames]
        .join(" ")
        .toLowerCase()
        .includes(needle)
    })
  }, [executions, status, search, runConfigFilter, agentFilter, executableFilter, durationFilter, intervalStartMs, intervalWindowMs])

  const sortedExecutions = useMemo(() => {
    const direction = sortDir === "asc" ? 1 : -1
    return filteredExecutions.slice().sort((left, right) => {
      let compared = 0
      switch (sortKey) {
        case "projectName":
          compared = left.projectName.localeCompare(right.projectName)
          break
        case "executable":
          compared = left.executable.localeCompare(right.executable)
          break
        case "status":
          compared = left.status.localeCompare(right.status)
          break
        case "durationMs":
          compared = (left.durationMs ?? -1) - (right.durationMs ?? -1)
          break
        default:
          compared = left.requestedAt.localeCompare(right.requestedAt)
      }
      return compared * direction
    })
  }, [filteredExecutions, sortKey, sortDir])

  const totalPages = Math.max(1, Math.ceil(sortedExecutions.length / PAGE_SIZE))
  const currentPage = Math.min(page, totalPages - 1)
  const pagedExecutions = sortedExecutions.slice(
    currentPage * PAGE_SIZE,
    (currentPage + 1) * PAGE_SIZE,
  )

  // A data refresh replaces the execution rows with a new array identity for
  // the same query, so the reset keys on the query itself: only a changed
  // filter or period selection starts over at the first page.
  const executionsQueryKey = JSON.stringify([
    projectId,
    environmentId,
    range.preset,
    range.custom?.since ?? "",
    range.custom?.until ?? "",
    status,
    search,
    windowSelection?.start ?? "",
  ])

  // The page reset adjusts during render on query-key change (same commit
  // as the filter change, instead of a post-commit effect render).
  const [prevExecutionsQueryKey, setPrevExecutionsQueryKey] = useState(executionsQueryKey)
  if (prevExecutionsQueryKey !== executionsQueryKey) {
    setPrevExecutionsQueryKey(executionsQueryKey)
    setPage(0)
  }

  const statusOptions = useMemo(() => {
    if (stats) return stats.byStatus.map((item) => item.id)
    return [...new Set(executions.map((item) => item.status))].sort()
  }, [stats, executions])

  const environmentOptions = useMemo(
    () => environments.map((environment) => ({ value: environment.id, label: environment.name })),
    [environments],
  )
  const projectOptions = useMemo(
    () => projects.map((project) => ({ value: project.id, label: project.name })),
    [projects],
  )
  const credentialOptions = useMemo(
    () =>
      (credentialsDashboard?.ranking ?? []).map((row) => ({
        value: row.credentialId,
        label: row.name,
      })),
    [credentialsDashboard],
  )

  // Each explorer filter belongs to one view: credential/event-type apply
  // only to All activity, while search/status/run-configuration/agent/
  // executable/duration apply only to Executions. Values persist across
  // tab switches but must never be claimed (chip/clear/count) on a view
  // they do not filter. Project, environment, period, and the selected
  // interval apply to both views.
  const eventFiltersActive = view === "events" && Boolean(credentialFilter || eventTypeFilter)
  const executionFiltersActive = view === "executions" && Boolean(
    status || search.trim() || runConfigFilter || agentFilter || executableFilter || durationFilter,
  )
  const explorerFiltersActive = executionFiltersActive || eventFiltersActive
  const globalFiltersActive = Boolean(projectId || environmentId)
  const anyFiltersActive = explorerFiltersActive || globalFiltersActive || windowSelection !== null

  function clearExplorerFilters() {
    // Clear only the filters the current view claims. Hidden filters from
    // the other view belong to that view and survive until it is active.
    if (view === "executions") {
      setStatus("")
      setSearch("")
      setRunConfigFilter("")
      setAgentFilter("")
      setExecutableFilter("")
      setDurationFilter("")
    } else if (view === "events") {
      setCredentialFilter("")
      setEventTypeFilter("")
    }
    setWindowSelection(null)
  }
  function clearAllFilters() {
    clearExplorerFilters()
    setProjectId("")
    setEnvironmentId("")
  }

  function toggleColumn(column: OptionalColumn) {
    setVisibleColumns((current) => {
      const next = new Set(current)
      if (next.has(column)) next.delete(column)
      else next.add(column)
      writeVisibleColumns(next)
      return next
    })
  }

  const retentionNote = useMemo(() => {
    const current = projectsDashboard?.retention ?? credentialsDashboard?.retention
    if (!current) return undefined
    return `Retention: ${formatCount(current.retainedExecutions)} of ${formatCount(current.maxExecutions)} executions and ${formatCount(current.retainedEvents)} of ${formatCount(current.maxEvents)} events retained in this vault; oldest records roll off first, so older history may be absent.`
  }, [projectsDashboard, credentialsDashboard])

  function exportFiltered(format: ActivityExportFormat) {
    const exported = buildActivityExport(filteredExecutions, format, {
      exportedAt: new Date().toISOString(),
      vaultId,
      retentionNote,
    })
    downloadTextFile(exported.fileName, exported.mimeType, exported.contents)
  }

  function toggleSort(key: ExecSortKey) {
    if (key === sortKey) {
      setSortDir((current) => (current === "asc" ? "desc" : "asc"))
    } else {
      setSortKey(key)
      setSortDir(key === "requestedAt" ? "desc" : "asc")
    }
  }

  function sortHeader(label: string, key: ExecSortKey) {
    const active = sortKey === key
    return (
      <Button
        type="button"
        variant="ghost"
        size="xs"
        className="-ml-1"
        onClick={() => toggleSort(key)}
      >
        {label}
        {active ? (
          sortDir === "asc" ? (
            <ArrowUp aria-hidden="true" />
          ) : (
            <ArrowDown aria-hidden="true" />
          )
        ) : (
          <ArrowUpDown className="text-muted-foreground" aria-hidden="true" />
        )}
      </Button>
    )
  }

  const outcomes = projectsDashboard?.outcomes ?? []
  // The backend emits only nonzero outcome buckets, so an absent bucket in
  // a loaded dashboard is a known zero, not missing data. Failed is the
  // engine outcome for runs that did not succeed: status failed, plus
  // completed runs with a nonzero exit or a failure classification (the
  // child exited, so rows still show status completed with their exit
  // code). Timed-out and denied keep their own statuses and cards.
  const outcomeCount = (id: string) =>
    projectsDashboard ? (outcomes.find((outcome) => outcome.id === id)?.count ?? 0) : undefined
  const completedCount = outcomeCount("completed")
  const failedCount = outcomeCount("failed")
  const timedOutCount = outcomeCount("timed-out")
  const overview = projectsDashboard?.overview
  const duration = projectsDashboard?.duration
  const activeProjectsCount = projectsDashboard
    ? projectsDashboard.projects.filter((row) => row.executions > 0).length
    : undefined
  // Unfinished = engine active count in the window (dashboard), falling
  // back to non-terminal statuses among loaded rows. Never "running":
  // Trvaru does not verify process liveness for stored records.
  const unfinishedCount =
    overview?.activeExecutions ??
    (execError || (execLoading && executions.length === 0)
      ? undefined
      : executions.filter((execution) => ACTIVE_STATUSES.has(execution.status)).length)
  const lastActivity = [projectsDashboard?.overview.lastRecordedAt, credentialsDashboard?.overview.lastRecordedAt]
    .filter((value): value is string => Boolean(value))
    .sort()
    .at(-1)
  // Strip total spans every non-success terminal outcome; a loaded
  // dashboard with no such buckets is a known zero. The Failed card alone
  // counts only the failed outcome, so the strip names its parts.
  const recordedFailures = projectsDashboard
    ? projectsDashboard.outcomes
        .filter((outcome) =>
          ["failed", "denied", "timed-out", "interrupted", "terminated"].includes(outcome.id),
        )
        .reduce((sum, outcome) => sum + outcome.count, 0)
    : undefined
  const deniedCount = overview?.denied
  const executionsDelta = projectsDashboard
    ? percentChange(
        projectsDashboard.series.totals.executions,
        projectsDashboard.series.previous?.executions ?? null,
      )
    : null
  const metricsUnavailable = !projectsDashboard && !credentialsDashboard && !dashboardsLoading
  const metricValue = (value: number | undefined) =>
    value === undefined ? "unavailable" : formatCount(value)

  // Server series points for the activity chart; bucketed by requested time.
  // Tick text is re-rendered from the bucket start in the reader's local
  // zone (the engine label is UTC); the full local label rides along for
  // tooltips so a hovered bucket names its date as well as its clock.
  const chartPoints = useMemo(
    () =>
      (projectsDashboard?.series.buckets ?? []).map((bucket) => ({
        start: bucket.start,
        label: formatBucketTick(bucket.start, bucket.label, projectsDashboard?.range.bucket),
        tooltipLabel: formatBucketLabel(bucket.start, bucket.label),
        executions: bucket.executions,
        deliveries: bucket.deliveries,
        durationMs: bucket.durationMs,
      })),
    [projectsDashboard],
  )
  const chartMetricLabel = CHART_METRICS.find((entry) => entry.id === chartMetric)?.label ?? "Executions"
  const chartHasData =
    chartMetric === "activity"
      ? chartPoints.some((point) => point.executions > 0 || point.deliveries > 0)
      : chartPoints.some((point) => point[chartMetric] > 0)
  const activitySeries =
    chartMetric === "activity"
      ? [
          { id: "executions", label: "Executions", color: SEMANTIC_COLORS.recorded },
          { id: "deliveries", label: "Deliveries", color: SEMANTIC_COLORS.secondary },
        ]
      : [
          {
            id: chartMetric,
            label: chartMetricLabel,
            color: chartMetric === "durationMs" ? SEMANTIC_COLORS.secondary : SEMANTIC_COLORS.recorded,
          },
        ]

  const credentialRanking = useMemo(
    () =>
      (credentialsDashboard?.ranking ?? []).map((row) => ({
        id: row.credentialId,
        label: row.name,
        count: row.references,
      })),
    [credentialsDashboard],
  )
  const projectDistribution = useMemo(
    () =>
      (projectsDashboard?.projects ?? []).map((row) => ({
        id: row.projectId,
        label: row.name,
        count: row.executions,
      })),
    [projectsDashboard],
  )
  const environmentDistribution = useMemo(
    () =>
      (projectsDashboard?.environments ?? []).map((row) => ({
        id: row.id,
        label: `${row.projectName} / ${row.environmentName}${row.missing ? " (removed)" : ""}`,
        count: row.executions,
      })),
    [projectsDashboard],
  )
  const activeDistribution = usageScope === "projects" ? projectDistribution : environmentDistribution
  const hasEnvironments = environmentDistribution.some((row) => row.count > 0)

  const findings = [
    ...(projectsDashboard?.attention ?? []).map((finding) => ({
      key: `project-${finding.projectId}-${finding.kind}`,
      name: finding.projectName,
      detail: finding.detail,
    })),
    ...(credentialsDashboard?.health ?? []).map((finding) => ({
      key: `credential-${finding.credentialId}-${finding.kind}`,
      name: finding.name,
      detail: finding.detail,
    })),
  ]

  const credentialAccessRows = (credentialsDashboard?.recent ?? []).filter(
    (row) => row.operation !== "updated",
  )
  const recordedAgents = (projectsDashboard?.agents ?? []).filter((row) => row.agentId)

  const retention = projectsDashboard?.retention ?? credentialsDashboard?.retention
  const firstLoadError =
    statsError ??
    (projectsResource.error ? projectsResource.error : null) ??
    (credentialsResource.error ? credentialsResource.error : null)
  // Live means auto-refresh is reading records for a window that still
  // extends to now; a finished custom window is historical, and a failed read
  // is stale rather than live. Polling is never presented as a stream.
  const windowEnded = request?.until ? Date.parse(request.until) < openedAt - 60_000 : false
  const liveState: LiveState = auto.paused
    ? "paused"
    : firstLoadError
      ? "disconnected"
      : windowEnded
        ? "historical"
        : "live"

  const metricGroups: MetricGroupDef[] = [
    {
      id: "period",
      label: "Selected period · managed executions",
      metrics: [
        {
          id: "executions",
          label: "Executions",
          value: projectsDashboard ? formatCount(projectsDashboard.overview.executions) : "unavailable",
          hint:
            executionsDelta !== null
              ? (executionsDelta > 0 ? "+" : "") + executionsDelta + "% vs previous period"
              : "managed runs in period",
          spark: projectsDashboard?.series.buckets.map((bucket) => bucket.executions),
          sparkLabel: "Executions per bucket",
          tone: metricsUnavailable ? "attention" : "default",
        },
        {
          id: "completed",
          label: "Completed",
          value: metricValue(completedCount),
          hint: "finished runs",
          tone: metricsUnavailable ? "attention" : "default",
        },
        {
          id: "failed",
          label: "Failed",
          value: metricValue(failedCount),
          hint:
            "incl. non-zero exits; timed out and denied counted separately",
          tone: metricsUnavailable ? "attention" : "default",
        },
        {
          id: "denied",
          label: "Denied",
          value: overview ? formatCount(overview.denied) : "unavailable",
          hint: "recorded denials; lower bound",
          tone: metricsUnavailable ? "attention" : "default",
        },
        {
          id: "injections",
          label: "Injections",
          value: overview ? formatCount(overview.deliveries) : "unavailable",
          hint: "variables delivered to processes",
          tone: metricsUnavailable ? "attention" : "default",
        },
        {
          id: "unfinished",
          label: "Unfinished",
          value: unfinishedCount !== undefined ? formatCount(unfinishedCount) : "unavailable",
          hint: "no terminal record; liveness unverified",
          tone: metricsUnavailable ? "attention" : "default",
        },
      ],
    },
    ...(metricsExpanded
      ? [
          {
            id: "more",
            label: "More recorded signals",
            metrics: [
              {
                id: "references",
                label: "Credential references",
                value: credentialsDashboard
                  ? formatCount(credentialsDashboard.overview.recordedReferences)
                  : "unavailable",
                hint: "in tracked executions",
                tone: metricsUnavailable ? "attention" : "default",
              },
              {
                id: "active-projects",
                label: "Active projects",
                value: activeProjectsCount !== undefined ? formatCount(activeProjectsCount) : "unavailable",
                hint: "with executions in period",
                tone: metricsUnavailable ? "attention" : "default",
              },
              {
                id: "agent-identities",
                label: "Agent identities",
                value: overview ? formatCount(overview.recordedAgentIdentities) : "unavailable",
                hint: "distinct recorded agents",
                tone: metricsUnavailable ? "attention" : "default",
              },
              {
                id: "median-duration",
                label: "Median duration",
                value:
                  duration?.medianMs != null
                    ? formatDuration(duration.medianMs)
                    : duration
                      ? "no timed runs"
                      : "unavailable",
                hint: duration?.p95Ms != null ? "p95 " + formatDuration(duration.p95Ms) : "finished executions",
                tone: metricsUnavailable ? "attention" : "default",
              },
              {
                id: "last-activity",
                label: "Last activity",
                value: lastActivity ? formatTimestamp(lastActivity) : metricsUnavailable ? "unavailable" : "none",
                hint:
                  stats?.firstEventAt && stats.totalExecutions > 0
                    ? "first " + formatTimestamp(stats.firstEventAt)
                    : undefined,
                compact: true,
                tone: metricsUnavailable ? "attention" : "default",
              },
            ],
          } satisfies MetricGroupDef,
        ]
      : []),
  ]

  const noActivityRecorded =
    stats !== null &&
    stats.totalExecutions === 0 &&
    executions.length === 0 &&
    !execError &&
    !anyFiltersActive

  const executionChart = (
    <ChartFrame
      title="Execution activity"
      description={`Managed executions per period bucket, by requested time. Times in ${displayZoneName()}.`}
      actions={
        <Select
          value={chartMetric}
          onValueChange={(value) => setChartMetric(value as ChartMetric)}
        >
          <SelectTrigger size="sm" className="w-36 max-w-full min-w-0" aria-label="Activity chart metric">
            <SelectValue>{chartMetricLabel}</SelectValue>
          </SelectTrigger>
          <SelectContent>
            {CHART_METRICS.map((metric) => (
              <SelectItem key={metric.id} value={metric.id}>
                {metric.label}
              </SelectItem>
            ))}
          </SelectContent>
        </Select>
      }
    >
      {!projectsDashboard ? (
        <EmptyAnalytics
          title={projectsResource.error ? "Activity unavailable" : "Loading activity"}
          description={
            projectsResource.error ??
            "Execution activity could not be read for this period."
          }
        />
      ) : !chartHasData ? (
        <EmptyAnalytics
          title="No executions recorded in this period"
          description="Managed executions run from the Projects workspace are recorded here."
        />
      ) : (
        <TimeSeriesChart
          points={chartPoints}
          series={activitySeries}
          kind={chartMetric === "activity" ? "line" : "area"}
          height={220}
          xKey="start"
          valueFormatter={chartMetric === "durationMs" ? formatDuration : formatCount}
          tickFormatter={chartMetric === "durationMs" ? formatDurationTick : undefined}
          ariaLabel={`Execution activity (${chartMetricLabel.toLowerCase()}) over the selected period`}
        />
      )}
    </ChartFrame>
  )

  const outcomesChart = (
    <ChartFrame
      title="Execution outcomes"
      description="Recorded executions by outcome in this period."
      footer={
        <p>
          Denied counts only executions recorded with a denied status; attempts stopped before a
          durable execution context exists are not persisted, so denied is a lower bound and its absence is not
          evidence that nothing was denied.
        </p>
      }
    >
      {!projectsDashboard ? (
        <EmptyAnalytics
          title={projectsResource.error ? "Outcomes unavailable" : "Loading outcomes"}
          description={
            projectsResource.error ?? "Outcome breakdown could not be read for this period."
          }
        />
      ) : (
        <DistributionBar
          rows={outcomes
            .filter((outcome) => outcome.count > 0)
            .map((outcome) => ({ id: outcome.id, label: outcome.label, count: outcome.count }))}
          colors={OUTCOME_COLORS}
          unit="executions"
          unitSingular="execution"
          ariaLabel="Executions by recorded outcome"
        />
      )}
    </ChartFrame>
  )

  const outcomeSeriesFields = [
    { id: "completed", label: "Completed" },
    { id: "failed", label: "Failed" },
    { id: "denied", label: "Denied" },
    { id: "cancelled", label: "Cancelled" },
    { id: "timedOut", label: "Timed out", colorKey: "timed-out" },
    { id: "interrupted", label: "Interrupted" },
    { id: "terminated", label: "Terminated" },
    { id: "active", label: "Active (unfinished)" },
    { id: "other", label: "Other" },
  ] as const
  const outcomeSeriesPoints = useMemo(
    () =>
      (projectsDashboard?.outcomeSeries.buckets ?? []).map((bucket) => ({
        start: bucket.start,
        label: formatBucketTick(bucket.start, bucket.label, projectsDashboard?.range.bucket),
        tooltipLabel: formatBucketLabel(bucket.start, bucket.label),
        completed: bucket.completed,
        failed: bucket.failed,
        denied: bucket.denied,
        cancelled: bucket.cancelled,
        timedOut: bucket.timedOut,
        interrupted: bucket.interrupted,
        terminated: bucket.terminated,
        active: bucket.active,
        other: bucket.other,
      })),
    [projectsDashboard],
  )
  const outcomeSeries = outcomeSeriesFields.filter((field) =>
    outcomeSeriesPoints.some((point) => point[field.id] > 0),
  )
  const outcomeSeriesChart = (
    <ChartFrame
      title="Outcomes over time"
      description={`Recorded executions per period bucket, stacked by outcome. Times in ${displayZoneName()}. The active segment has no terminal record; it is not verified as running.`}
      actions={
        <Select
          value={windowSelection?.start ?? "all"}
          onValueChange={(value) => {
            if (value === "all") {
              setWindowSelection(null)
              return
            }
            const bucket = outcomeSeriesPoints.find((point) => point.start === value)
            if (bucket) setWindowSelection({ start: bucket.start, label: bucket.tooltipLabel })
          }}
        >
          <SelectTrigger size="sm" className="w-40 max-w-full min-w-0" aria-label="Inspect interval">
            <SelectValue>{windowSelection?.label ?? "All intervals"}</SelectValue>
          </SelectTrigger>
          <SelectContent>
            <SelectItem value="all">All intervals</SelectItem>
            {outcomeSeriesPoints
              .filter(
                (point) =>
                  point.completed + point.failed + point.denied + point.cancelled + point.timedOut +
                    point.interrupted + point.terminated + point.active + point.other > 0,
              )
              .map((point) => (
                <SelectItem key={point.start} value={point.start}>
                  {point.tooltipLabel}
                </SelectItem>
              ))}
          </SelectContent>
        </Select>
      }
      footer={
        windowSelection ? (
          <p className="flex flex-wrap items-center gap-2">
            Explorer narrowed to {windowSelection.label}.
            <Button type="button" variant="ghost" size="xs" onClick={() => setWindowSelection(null)}>
              Reset selection
            </Button>
          </p>
        ) : (
          <p>Select a bar to narrow the explorer to that interval.</p>
        )
      }
    >
      {!projectsDashboard ? (
        <EmptyAnalytics
          title={projectsResource.error ? "Outcome series unavailable" : "Loading outcome series"}
          description={
            projectsResource.error ?? "Per-period outcomes could not be read for this period."
          }
        />
      ) : outcomeSeries.length === 0 ? (
        <EmptyAnalytics
          title="No outcomes recorded in this period"
          description="Managed executions run from the Projects workspace are recorded here."
        />
      ) : (
        <TimeSeriesChart
          points={outcomeSeriesPoints}
          series={outcomeSeries.map((field) => ({
            id: field.id,
            label: field.label,
            color: OUTCOME_COLORS["colorKey" in field ? field.colorKey : field.id],
          }))}
          kind="bar"
          stacked
          height={220}
          xKey="start"
          valueFormatter={formatCount}
          ariaLabel="Recorded executions stacked by outcome over time"
          onPointSelect={(point) => {
            const start = typeof point.start === "string" ? point.start : null
            if (!start) return
            const bucket = outcomeSeriesPoints.find((entry) => entry.start === start)
            setWindowSelection({
              start,
              label: bucket?.tooltipLabel ?? formatBucketLabel(start),
            })
          }}
        />
      )}
    </ChartFrame>
  )

  const durationChart = (
    <ChartFrame
      title="Duration distribution"
      description="Finished executions by duration bucket in this period (engine aggregation over the full retained window, not just loaded rows)."
      footer={
        duration && duration.recorded > 0 ? (
          <p>
            Median {duration.medianMs != null ? formatDuration(duration.medianMs) : "—"}
            {duration.p95Ms != null ? ` · p95 ${formatDuration(duration.p95Ms)}` : ""}
            {duration.longestMs != null ? ` · longest ${formatDuration(duration.longestMs)}` : ""}
            {` · ${formatCount(duration.recorded)} timed executions`}
          </p>
        ) : undefined
      }
    >
      {!projectsDashboard ? (
        <EmptyAnalytics
          title={projectsResource.error ? "Durations unavailable" : "Loading durations"}
          description={
            projectsResource.error ?? "Duration distribution could not be read for this period."
          }
        />
      ) : !duration || duration.recorded === 0 ? (
        <EmptyAnalytics
          title="No timed executions recorded"
          description="Durations come from finished managed executions; none finished in this period."
        />
      ) : (
        <DistributionChart
          rows={duration.buckets}
          ariaLabel="Executions by duration bucket"
          emptyTitle="No timed executions recorded"
          emptyDescription="Durations come from finished managed executions; none finished in this period."
          height={200}
        />
      )}
    </ChartFrame>
  )

  const usageChart = (
    <ChartFrame
      title="Project & environment activity"
      description="Recorded executions attributed to projects or environments in this period."
      actions={
        hasEnvironments ? (
          <Select
            value={usageScope}
            onValueChange={(value) => setUsageScope(value as "projects" | "environments")}
          >
            <SelectTrigger size="sm" className="w-40 max-w-full min-w-0" aria-label="Activity grouping">
              <SelectValue>{usageScope === "projects" ? "By project" : "By environment"}</SelectValue>
            </SelectTrigger>
            <SelectContent>
              <SelectItem value="projects">By project</SelectItem>
              <SelectItem value="environments">By environment</SelectItem>
            </SelectContent>
          </Select>
        ) : undefined
      }
    >
      {!projectsDashboard ? (
        <EmptyAnalytics
          title={projectsResource.error ? "Activity unavailable" : "Loading activity"}
          description={
            projectsResource.error ?? "Project activity could not be read for this period."
          }
        />
      ) : (
        <DistributionChart
          rows={activeDistribution}
          ariaLabel={
            usageScope === "projects"
              ? "Executions by project"
              : "Executions by environment"
          }
          emptyTitle="No project activity recorded"
          emptyDescription="No managed executions ran in this period."
          height={200}
        />
      )}
    </ChartFrame>
  )

  const credentialChart = (
    <ChartFrame
      title="Credential usage ranking"
      description="Credentials referenced by managed executions in this period. Values are never shown."
    >
      {!credentialsDashboard ? (
        <EmptyAnalytics
          title={credentialsResource.error ? "Credential usage unavailable" : "Loading credential usage"}
          description={
            credentialsResource.error ??
            "Credential references could not be read for this period."
          }
        />
      ) : (
        <DistributionChart
          rows={credentialRanking}
          ariaLabel="Credential references by credential"
          emptyTitle="No credential references recorded"
          emptyDescription="Credential references are recorded when a managed execution injects credential-backed variables."
          height={200}
        />
      )}
    </ChartFrame>
  )

  return (
    <div ref={scrollRef} className="flex min-h-0 min-w-0 flex-1 flex-col overflow-x-clip overflow-y-auto">
      <DashboardHeader
        title="Runtime Activity & Execution Monitor"
        description="Recorded managed executions, credential references, and timeline events for this vault."
        vaultLabel={vaultLabel}
        updatedAt={projectsDashboard?.generatedAt ?? credentialsDashboard?.generatedAt ?? null}
        refreshing={dashboardsLoading || execLoading}
        onRefresh={refreshAll}
      >
        <DashboardRangeFilter
          preset={range.preset}
          onPresetChange={range.setPreset}
          custom={range.custom}
          onCustomChange={range.setCustom}
        />
        <DashboardFilterSelect
          label="Project"
          value={projectId}
          onChange={(next) => {
            setProjectId(next)
            setEnvironmentId("")
          }}
          options={projectOptions}
          allLabel="All projects"
        />
        <DashboardFilterSelect
          label="Environment"
          value={environmentId}
          onChange={setEnvironmentId}
          options={environmentOptions}
          allLabel="All environments"
          disabled={!projectId || environmentOptions.length === 0}
        />
        {view === "executions" ? (
          <>
            <DashboardFilterSelect
              label="Run configuration"
              value={runConfigFilter}
              onChange={setRunConfigFilter}
              options={runConfigurationOptions}
              allLabel="Any configuration"
              disabled={!projectId || runConfigurationOptions.length === 0}
            />
            <DashboardFilterSelect
              label="Agent"
              value={agentFilter}
              onChange={setAgentFilter}
              options={agentOptions}
              allLabel="Any agent"
              disabled={agentOptions.length === 0}
            />
          </>
        ) : null}
        <div className="grid gap-1">
          <span className="text-xs text-muted-foreground">Export</span>
          <DropdownMenu>
            <DropdownMenuTrigger
              render={
                <Button
                  type="button"
                  variant="outline"
                  size="sm"
                  className="h-8"
                  disabled={filteredExecutions.length === 0}
                  aria-label="Export filtered executions"
                />
              }
            >
              <Download /> Export
            </DropdownMenuTrigger>
            <DropdownMenuContent align="end">
              <DropdownMenuItem onClick={() => exportFiltered("json")}>
                Execution records (JSON)
              </DropdownMenuItem>
              <DropdownMenuItem onClick={() => exportFiltered("csv")}>
                Execution records (CSV)
              </DropdownMenuItem>
              <DropdownMenuItem onClick={() => exportFiltered("markdown")}>
                Execution records (Markdown)
              </DropdownMenuItem>
            </DropdownMenuContent>
          </DropdownMenu>
        </div>
      </DashboardHeader>

      <div className="flex min-w-0 flex-col gap-(--spacing-group) border-b px-(--spacing-page-x) py-(--spacing-group) @max-[28rem]:px-(--spacing-page-x-compact)">
        <LiveStatusIndicator
          state={liveState}
          lastUpdatedAt={lastActivity ? formatTimestamp(lastActivity) : null}
          lastLabel="Last event"
          intervalLabel={auto.paused ? undefined : DEFAULT_REFRESH_MS / 1000 + "s"}
          actions={
            <>
              <Button
                type="button"
                variant="outline"
                size="xs"
                aria-pressed={auto.paused}
                onClick={() => auto.setPaused(!auto.paused)}
              >
                {auto.paused ? <Play aria-hidden="true" /> : <Pause aria-hidden="true" />}
                {auto.paused ? "Resume" : "Pause"}
              </Button>
              <Button type="button" variant="ghost" size="xs" onClick={refreshAll}>
                <RefreshCw aria-hidden="true" /> Refresh
              </Button>
            </>
          }
        />
        <div className="flex flex-wrap items-center gap-x-4 gap-y-1">
          <StatusIndicator
            tone="neutral"
            label="Unfinished records"
            detail={
              unfinishedCount === undefined
                ? "unavailable"
                : unfinishedCount === 0
                  ? "none in period"
                  : formatCount(unfinishedCount) + " not confirmed live"
            }
          />
          <StatusIndicator
            tone={recordedFailures === undefined ? "neutral" : recordedFailures > 0 ? "danger" : "ok"}
            label="Failures"
            detail={
              recordedFailures === undefined
                ? "unavailable"
                : recordedFailures === 0
                  ? "none in period"
                  : [
                      failedCount !== undefined && failedCount > 0
                        ? formatCount(failedCount) + " failed"
                        : null,
                      timedOutCount !== undefined && timedOutCount > 0
                        ? formatCount(timedOutCount) + " timed out"
                        : null,
                      deniedCount !== undefined && deniedCount > 0
                        ? formatCount(deniedCount) + " denied"
                        : null,
                    ]
                      .filter((part): part is string => part !== null)
                      .join(", ") ||
                    // Interrupted/terminated only: keep the total honest
                    // without implying failed, timed-out, or denied counts.
                    formatCount(recordedFailures) + " interrupted or terminated"
            }
          />
          <StatusIndicator
            tone="info"
            label="Coverage"
            detail={
              retention
                ? formatCount(retention.retainedExecutions) + " of " + formatCount(retention.maxExecutions) + " executions retained"
                : "retention unavailable"
            }
          />
        </div>
      </div>

      <PageBody>
        <FilterBar
          chips={[
            ...(projectId
              ? [{
                  id: "project",
                  label: "Project: " + (projects.find((p) => p.id === projectId)?.name ?? shortId(projectId)),
                  onRemove: () => {
                    setProjectId("")
                    setEnvironmentId("")
                  },
                }]
              : []),
            ...(environmentId
              ? [{
                  id: "environment",
                  label: "Environment: " + (environments.find((e) => e.id === environmentId)?.name ?? shortId(environmentId)),
                  onRemove: () => setEnvironmentId(""),
                }]
              : []),
            ...(view === "executions" && runConfigFilter
              ? [{
                  id: "run-config",
                  label: "Run config: " + (runConfigurationOptions.find((option) => option.value === runConfigFilter)?.label ?? shortId(runConfigFilter)),
                  onRemove: () => setRunConfigFilter(""),
                }]
              : []),
            ...(view === "executions" && agentFilter
              ? [{
                  id: "agent",
                  label: "Agent: " + (agentOptions.find((a) => a.value === agentFilter)?.label ?? shortId(agentFilter)),
                  onRemove: () => setAgentFilter(""),
                }]
              : []),
            ...(view === "executions" && executableFilter
              ? [{ id: "executable", label: "Executable: " + executableFilter, onRemove: () => setExecutableFilter("") }]
              : []),
            ...(view === "executions" && durationFilter
              ? [{ id: "duration", label: "Duration: " + durationFilter, onRemove: () => setDurationFilter("") }]
              : []),
            ...(windowSelection
              ? [{ id: "window", label: "Interval: " + windowSelection.label, onRemove: () => setWindowSelection(null) }]
              : []),
            ...(view === "events" && eventTypeFilter
              ? [{ id: "event-type", label: "Event: " + eventTypeFilter, onRemove: () => setEventTypeFilter("") }]
              : []),
            ...(view === "executions" && status ? [{ id: "status", label: "Status: " + status, onRemove: () => setStatus("") }] : []),
            ...(view === "events" && credentialFilter
              ? [{
                  id: "credential",
                  label: "Credential: " + (credentialOptions.find((c) => c.value === credentialFilter)?.label ?? shortId(credentialFilter)),
                  onRemove: () => setCredentialFilter(""),
                }]
              : []),
            ...(view === "executions" && search.trim()
              ? [{ id: "search", label: "Search: “" + search.trim() + "”", onRemove: () => setSearch("") }]
              : []),
          ]}
          summary={
            view === "events"
              ? formatCount(events.length) + " event" + (events.length === 1 ? "" : "s") + " loaded"
              : executionsTotal !== undefined && executionsTotal !== filteredExecutions.length
                ? formatCount(filteredExecutions.length) + " of " + formatCount(executionsTotal) + " executions match"
                : formatCount(filteredExecutions.length) + " execution" + (filteredExecutions.length === 1 ? "" : "s") + " match"
          }
          onClearAll={clearAllFilters}
        />
        {firstLoadError ? (
          <Alert variant="destructive">
            <AlertTitle>Some usage data could not be loaded</AlertTitle>
            <AlertDescription>{firstLoadError}</AlertDescription>
            <AlertAction>
              <Button type="button" variant="outline" size="sm" onClick={refreshAll}>
                Retry
              </Button>
            </AlertAction>
          </Alert>
        ) : null}

        {noActivityRecorded ? (
          <Empty className="m-0">
            <EmptyHeader>
              <EmptyMedia variant="icon"><Activity /></EmptyMedia>
              <EmptyTitle>No activity recorded yet</EmptyTitle>
              <EmptyDescription>
                Trvaru records managed executions run from the Projects workspace: the executable,
                environments, credential references (identities only, never values), duration, and
                outcome, plus the timeline events each run produces. Nothing has been recorded in
                this vault yet.
              </EmptyDescription>
            </EmptyHeader>
            {onOpenProjects || onOpenCredentials ? (
              <div className="flex flex-wrap justify-center gap-2">
                {onOpenProjects ? (
                  <Button type="button" size="sm" onClick={onOpenProjects}>
                    Open projects workspace
                  </Button>
                ) : null}
                {onOpenCredentials ? (
                  <Button type="button" variant="outline" size="sm" onClick={onOpenCredentials}>
                    Open credentials
                  </Button>
                ) : null}
              </div>
            ) : null}
            <p className="max-w-md text-center text-xs text-muted-foreground">
              Credential reveal and copy are not recorded. Denied attempts rejected before a
              durable execution context exists are not persisted either, so recorded denials are a lower bound.
            </p>
          </Empty>
        ) : (
          <>
            {dashboardsLoading && !projectsDashboard && !credentialsDashboard ? (
              <div className="grid grid-cols-2 gap-2 @sm:grid-cols-4" aria-busy="true">
                {Array.from({ length: 4 }, (_, index) => <Skeleton key={index} className="h-16 w-full" />)}
              </div>
            ) : (
            <MetricStrip groups={metricGroups} columns={6} />
            )}
            {!dashboardsLoading || projectsDashboard || credentialsDashboard ? (
              <div className="flex justify-end">
                <Button type="button" variant="ghost" size="sm" aria-expanded={metricsExpanded} onClick={() => setMetricsExpanded((current) => !current)}>
                  {metricsExpanded ? "Fewer metrics" : "More metrics"}
                </Button>
              </div>
            ) : null}

            {findings.length > 0 ? (
              <section aria-label="Needs attention" className="grid gap-2 rounded-surface border p-3">
                <h2 className="flex items-center gap-2 text-sm font-medium">
                  <TriangleAlert className="size-4 text-status-warning" aria-hidden="true" />
                  Needs attention
                  <span className="text-xs font-normal text-muted-foreground tabular-nums">
                    {findings.length} reported by the analytics service
                  </span>
                </h2>
                <ul className="grid gap-1">
                  {findings.slice(0, 5).map((finding) => (
                    <li key={finding.key} className="flex flex-wrap gap-x-2 text-xs">
                      <span className="font-medium">{finding.name}</span>
                      <span className="text-muted-foreground">{finding.detail}</span>
                    </li>
                  ))}
                </ul>
                {findings.length > 5 ? (
                  <p className="text-xs text-muted-foreground">
                    Showing 5 of {findings.length} findings.
                  </p>
                ) : null}
              </section>
            ) : null}

            <div className="flex items-center justify-between gap-2">
              <div>
                <h2 className="text-sm font-medium">Runtime analytics</h2>
                <p className="text-xs text-muted-foreground">Compact evidence charts; collapse them to keep execution records dominant.</p>
              </div>
              <Button type="button" variant="outline" size="sm" aria-expanded={analyticsExpanded} onClick={() => setAnalyticsExpanded((current) => !current)}>
                {analyticsExpanded ? "Hide charts" : "Show charts"}
              </Button>
            </div>

            {analyticsExpanded ? (
            <div className="grid gap-4 @min-[62rem]:grid-cols-2">
              {mode === "credentials" ? (
                <>
                  {credentialChart}
                  {executionChart}
                  {outcomeSeriesChart}
                  {outcomesChart}
                  {durationChart}
                  {usageChart}
                </>
              ) : (
                <>
                  {executionChart}
                  {outcomeSeriesChart}
                  {outcomesChart}
                  {durationChart}
                  {usageChart}
                  {credentialChart}
                </>
              )}
            </div>
            ) : null}

            <ChartFrame
              title="Activity explorer"
              description="Recorded executions and timeline events. Details open on demand and never expose credential values."
              footer={
                retention ? (
                  <p>
                    Retention in this vault: {formatCount(retention.retainedExecutions)} of{" "}
                    {formatCount(retention.maxExecutions)} executions and{" "}
                    {formatCount(retention.retainedEvents)} of {formatCount(retention.maxEvents)}{" "}
                    events retained; oldest records roll off first. Events carry project and
                    execution linkage; environment snapshots live on each execution.
                  </p>
                ) : undefined
              }
            >
              <Tabs
                value={view}
                onValueChange={(value) => setView(value as ExplorerView)}
                gap="lg"
              >
                <div className="flex flex-wrap items-end gap-2">
                  <TabsList variant="line" aria-label="Activity views" className="max-w-full overflow-x-auto">
                    {EXPLORER_VIEWS.map((entry) => (
                      <TabsTrigger key={entry.id} value={entry.id}>
                        {entry.label}
                      </TabsTrigger>
                    ))}
                  </TabsList>
                  <div className="flex-1" />
                  {view === "executions" ? (
                    <>
                      <Select
                        value={status || "all"}
                        onValueChange={(value) => setStatus(!value || value === "all" ? "" : value)}
                      >
                        <SelectTrigger size="sm" className="w-44 max-w-full min-w-0" aria-label="Filter by status">
                          <SelectValue>{status || "Any status"}</SelectValue>
                        </SelectTrigger>
                        <SelectContent>
                          <SelectItem value="all">Any status</SelectItem>
                          {statusOptions.map((option) => (
                            <SelectItem key={option} value={option}>
                              {option}
                            </SelectItem>
                          ))}
                        </SelectContent>
                      </Select>
                      <Select
                        value={executableFilter || "all"}
                        onValueChange={(value) => setExecutableFilter(!value || value === "all" ? "" : value)}
                        disabled={executableOptions.length === 0}
                      >
                        <SelectTrigger size="sm" className="w-40 max-w-full min-w-0" aria-label="Filter by executable">
                          <SelectValue>{executableFilter || "Any executable"}</SelectValue>
                        </SelectTrigger>
                        <SelectContent>
                          <SelectItem value="all">Any executable</SelectItem>
                          {executableOptions.map((option) => (
                            <SelectItem key={option.value} value={option.value}>{option.label}</SelectItem>
                          ))}
                        </SelectContent>
                      </Select>
                      <Select value={durationFilter || "all"} onValueChange={(value) => setDurationFilter(!value || value === "all" ? "" : value)}>
                        <SelectTrigger size="sm" className="w-36 max-w-full min-w-0" aria-label="Filter by duration">
                          <SelectValue>{durationFilter || "Any duration"}</SelectValue>
                        </SelectTrigger>
                        <SelectContent>
                          <SelectItem value="all">Any duration</SelectItem>
                          <SelectItem value="under-1s">Under 1s</SelectItem>
                          <SelectItem value="1-10s">1–10s</SelectItem>
                          <SelectItem value="10-60s">10–60s</SelectItem>
                          <SelectItem value="over-60s">Over 60s</SelectItem>
                        </SelectContent>
                      </Select>
                      <div className="relative w-56 max-w-full">
                        <Search className="pointer-events-none absolute top-1/2 left-2 size-3.5 -translate-y-1/2 text-muted-foreground" />
                        <Input
                          aria-label="Search executions"
                          placeholder="Search executable, project, environment…"
                          iconStart
                          compact
                          value={search}
                          onChange={(event) => setSearch(event.target.value)}
                        />
                      </div>
                    </>
                  ) : null}
                  {view === "events" ? (
                    <>
                    <Select
                      value={eventTypeFilter || "all"}
                      onValueChange={(value) => setEventTypeFilter(!value || value === "all" ? "" : value)}
                    >
                      <SelectTrigger size="sm" className="w-48 max-w-full min-w-0" aria-label="Filter events by type">
                        <SelectValue>{eventTypeFilter || "All event types"}</SelectValue>
                      </SelectTrigger>
                      <SelectContent>
                        <SelectItem value="all">All event types</SelectItem>
                        {ENGINE_EVENT_TYPES.map((eventType) => (
                          <SelectItem key={eventType} value={eventType}>{eventType}</SelectItem>
                        ))}
                      </SelectContent>
                    </Select>
                    <Select
                      value={credentialFilter || "all"}
                      onValueChange={(value) =>
                        setCredentialFilter(!value || value === "all" ? "" : value)
                      }
                      disabled={credentialOptions.length === 0}
                    >
                      <SelectTrigger size="sm" className="w-44 max-w-full min-w-0" aria-label="Filter events by credential">
                        <SelectValue>
                          {credentialFilter
                            ? (credentialOptions.find((option) => option.value === credentialFilter)?.label ??
                              "Selected credential")
                            : "All credentials"}
                        </SelectValue>
                      </SelectTrigger>
                      <SelectContent>
                        <SelectItem value="all">All credentials</SelectItem>
                        {credentialOptions.map((option) => (
                          <SelectItem key={option.value} value={option.value}>
                            {option.label}
                          </SelectItem>
                        ))}
                      </SelectContent>
                    </Select>
                    </>
                  ) : null}
                  {view === "executions" ? (
                    <DropdownMenu>
                      <DropdownMenuTrigger
                        render={
                          <Button type="button" variant="outline" size="sm" aria-label="Choose explorer columns" />
                        }
                      >
                        <SlidersHorizontal /> Columns
                      </DropdownMenuTrigger>
                      <DropdownMenuContent align="end" className="w-52">
                        <DropdownMenuCheckboxItem
                          checked={visibleColumns.has("started")}
                          onCheckedChange={() => toggleColumn("started")}
                        >
                          Started
                        </DropdownMenuCheckboxItem>
                        <DropdownMenuCheckboxItem
                          checked={visibleColumns.has("runConfiguration")}
                          onCheckedChange={() => toggleColumn("runConfiguration")}
                        >
                          Run configuration
                        </DropdownMenuCheckboxItem>
                        <DropdownMenuCheckboxItem
                          checked={visibleColumns.has("agent")}
                          onCheckedChange={() => toggleColumn("agent")}
                        >
                          Agent
                        </DropdownMenuCheckboxItem>
                        <DropdownMenuCheckboxItem
                          checked={visibleColumns.has("injections")}
                          onCheckedChange={() => toggleColumn("injections")}
                        >
                          Injections
                        </DropdownMenuCheckboxItem>
                        <DropdownMenuCheckboxItem
                          checked={visibleColumns.has("source")}
                          onCheckedChange={() => toggleColumn("source")}
                        >
                          Source
                        </DropdownMenuCheckboxItem>
                      </DropdownMenuContent>
                    </DropdownMenu>
                  ) : null}
                  {anyFiltersActive ? (
                    <Button type="button" variant="ghost" size="sm" onClick={clearAllFilters}>
                      <X className="size-3.5" aria-hidden="true" /> Clear filters
                    </Button>
                  ) : null}
                </div>

                <TabsContent value="executions" className="mt-0">
                  {execLoading && executions.length === 0 ? (
                    <div className="grid gap-2" aria-busy="true">
                      {Array.from({ length: 5 }, (_, index) => <Skeleton key={index} className="h-9 w-full" />)}
                    </div>
                  ) : execError && executions.length === 0 ? (
                    <Empty className="m-0">
                      <EmptyHeader>
                        <EmptyMedia variant="icon"><Activity /></EmptyMedia>
                        <EmptyTitle>Executions could not be loaded</EmptyTitle>
                        <EmptyDescription>
                          The backend did not return usage records. Retry when the service is available.
                        </EmptyDescription>
                      </EmptyHeader>
                      <Button type="button" variant="outline" size="sm" onClick={refreshAll}>
                        Retry
                      </Button>
                    </Empty>
                  ) : executions.length === 0 ? (
                    <Empty className="m-0">
                      <EmptyHeader>
                        <EmptyTitle>No executions match the current period and filters</EmptyTitle>
                        <EmptyDescription>
                          Adjust the period or filters, or clear them to see recorded runs.
                        </EmptyDescription>
                      </EmptyHeader>
                      {anyFiltersActive ? (
                        <Button type="button" variant="outline" size="sm" onClick={clearAllFilters}>
                          Clear filters
                        </Button>
                      ) : null}
                    </Empty>
                  ) : filteredExecutions.length === 0 ? (
                    <Empty className="m-0">
                      <EmptyHeader>
                        <EmptyTitle>No executions match the filters</EmptyTitle>
                        <EmptyDescription>Adjust or clear the filters to see recorded runs.</EmptyDescription>
                      </EmptyHeader>
                      <Button type="button" variant="outline" size="sm" onClick={clearAllFilters}>
                        Clear filters
                      </Button>
                    </Empty>
                  ) : (
                    <div className="grid gap-2">
                      <Table wide stickyHeader>
                        <TableHeader>
                          <TableRow>
                            <TableHead>ID</TableHead>
                            <TableHead
                              aria-sort={
                                sortKey === "requestedAt"
                                  ? sortDir === "asc"
                                    ? "ascending"
                                    : "descending"
                                  : undefined
                              }
                            >
                              {sortHeader("Requested", "requestedAt")}
                            </TableHead>
                            {visibleColumns.has("started") ? <TableHead>Started</TableHead> : null}
                            <TableHead
                              aria-sort={
                                sortKey === "projectName"
                                  ? sortDir === "asc"
                                    ? "ascending"
                                    : "descending"
                                  : undefined
                              }
                            >
                              {sortHeader("Project", "projectName")}
                            </TableHead>
                            <TableHead
                              aria-sort={
                                sortKey === "executable"
                                  ? sortDir === "asc"
                                    ? "ascending"
                                    : "descending"
                                  : undefined
                              }
                            >
                              {sortHeader("Executable", "executable")}
                            </TableHead>
                            <TableHead
                              aria-sort={
                                sortKey === "status"
                                  ? sortDir === "asc"
                                    ? "ascending"
                                    : "descending"
                                  : undefined
                              }
                            >
                              {sortHeader("Status", "status")}
                            </TableHead>
                            <TableHead
                              className="text-right"
                              aria-sort={
                                sortKey === "durationMs"
                                  ? sortDir === "asc"
                                    ? "ascending"
                                    : "descending"
                                  : undefined
                              }
                            >
                              <span className="inline-flex [&>button]:flex-row-reverse">
                                {sortHeader("Duration", "durationMs")}
                              </span>
                            </TableHead>
                            {visibleColumns.has("runConfiguration") ? (
                              <TableHead>Run configuration</TableHead>
                            ) : null}
                            {visibleColumns.has("agent") ? <TableHead>Agent</TableHead> : null}
                            {visibleColumns.has("injections") ? <TableHead className="text-right">Injections</TableHead> : null}
                            {visibleColumns.has("source") ? <TableHead>Source</TableHead> : null}
                            <TableHead className="text-right">Exit</TableHead>
                          </TableRow>
                        </TableHeader>
                        <TableBody>
                          {pagedExecutions.map((execution) => (
                            <TableRow key={execution.id}>
                              <TableCell>
                                <span
                                  className="font-mono text-xs text-muted-foreground"
                                  title={execution.id}
                                >
                                  {shortId(execution.id)}
                                </span>
                              </TableCell>
                              <TableCell family="technical" tone="muted" numeric className="max-w-40">
                                <span className="block truncate" title={formatTimestamp(execution.requestedAt)}>
                                  {formatTimestamp(execution.requestedAt)}
                                </span>
                              </TableCell>
                              {visibleColumns.has("started") ? (
                                <TableCell family="technical" tone="muted" numeric className="max-w-40">
                                  <span
                                    className="block truncate"
                                    title={execution.startedAt ? formatTimestamp(execution.startedAt) : undefined}
                                  >
                                    {execution.startedAt ? formatTimestamp(execution.startedAt) : "—"}
                                  </span>
                                </TableCell>
                              ) : null}
                              <TableCell>
                                <div className="max-w-48">
                                  <div className="truncate font-medium" title={execution.projectName}>
                                    {execution.projectName}
                                  </div>
                                  <div
                                    className="truncate text-xs text-muted-foreground"
                                    title={execution.environmentNames.join(", ") || "no environment"}
                                  >
                                    {execution.environmentNames.join(", ") || "no environment"}
                                  </div>
                                </div>
                              </TableCell>
                              <TableCell>
                                <div className="max-w-64">
                                  <Button
                                    type="button"
                                    variant="link"
                                    size="sm"
                                    technical
                                    className="max-w-full min-w-0 justify-start text-left"
                                    aria-label={`Open execution details for ${execution.executable}`}
                                    onClick={() => setSelectedExecution(execution.id)}
                                  >
                                    {execution.executable}
                                  </Button>
                                </div>
                              </TableCell>
                              <TableCell>
                                <Badge variant={executionStatusVariant(execution.status)}>
                                  {execution.status}
                                </Badge>
                              </TableCell>
                              <TableCell numeric className="text-right">
                                {formatDuration(execution.durationMs)}
                              </TableCell>
                              {visibleColumns.has("runConfiguration") ? (
                                <TableCell>
                                  {execution.runConfigurationId ? (
                                    <span
                                      className="font-mono text-xs text-muted-foreground"
                                      title={execution.runConfigurationId}
                                    >
                                      {runConfigurationLabel(execution)}
                                    </span>
                                  ) : (
                                    <span className="text-xs text-muted-foreground">Ad-hoc</span>
                                  )}
                                </TableCell>
                              ) : null}
                              {visibleColumns.has("agent") ? (
                                <TableCell tone="muted">
                                  {execution.agentId ?? "—"}
                                </TableCell>
                              ) : null}
                              {visibleColumns.has("injections") ? (
                                <TableCell numeric className="text-right" title={`${execution.authorizedVariableCount ?? 0} authorized, ${execution.credentialReferenceCount ?? 0} credential references`}>
                                  {execution.deliveredVariableCount ?? "—"}
                                </TableCell>
                              ) : null}
                              {visibleColumns.has("source") ? (
                                <TableCell tone="muted">
                                  {execution.requestSource ?? "—"}
                                </TableCell>
                              ) : null}
                              <TableCell numeric className="text-right">
                                {execution.exitCode ?? "—"}
                              </TableCell>
                            </TableRow>
                          ))}
                        </TableBody>
                      </Table>
                      {sortedExecutions.length > PAGE_SIZE ? (
                        <div className="flex items-center justify-between gap-2 text-xs text-muted-foreground">
                          <span className="tabular-nums">
                            Page {currentPage + 1} of {totalPages} · {sortedExecutions.length}
                            {executionsTotal !== undefined && executionsTotal !== sortedExecutions.length
                              ? ` of ${formatCount(executionsTotal)}`
                              : ""}{" "}
                            executions
                          </span>
                          <div className="flex gap-1">
                            <Button
                              type="button"
                              variant="outline"
                              size="sm"
                              disabled={currentPage === 0}
                              onClick={() => setPage((current) => Math.max(0, current - 1))}
                            >
                              Previous
                            </Button>
                            <Button
                              type="button"
                              variant="outline"
                              size="sm"
                              disabled={currentPage >= totalPages - 1}
                              onClick={() =>
                                setPage((current) => Math.min(totalPages - 1, current + 1))
                              }
                            >
                              Next
                            </Button>
                          </div>
                        </div>
                      ) : (
                        <p className="text-xs text-muted-foreground tabular-nums">
                          {sortedExecutions.length}
                          {executionsTotal !== undefined && executionsTotal !== sortedExecutions.length
                            ? ` of ${formatCount(executionsTotal)}`
                            : ""}{" "}
                          executions
                        </p>
                      )}
                    </div>
                  )}
                </TabsContent>

                <TabsContent value="running" className="mt-0">
                  <div className="grid gap-3">
                    <p className="max-w-prose text-xs text-muted-foreground">
                      Records without a terminal outcome. Trvaru does not verify process liveness
                      for stored executions, so nothing here is presented as a confirmed running
                      process — records older than the engine staleness bound are marked{" "}
                      <span className="font-medium text-foreground">stale</span>. There are no stop or
                      restart controls for recorded executions.
                    </p>
                    {!projectsDashboard && executions.every((e) => !ACTIVE_STATUSES.has(e.status)) ? (
                      <Empty className="m-0">
                        <EmptyHeader>
                          <EmptyTitle>No unfinished executions recorded</EmptyTitle>
                          <EmptyDescription>
                            Every loaded execution reached a terminal outcome, or the engine has not
                            returned activity for this period yet.
                          </EmptyDescription>
                        </EmptyHeader>
                      </Empty>
                    ) : (
                      <Table wide>
                        <TableHeader>
                          <TableRow>
                            <TableHead>Recorded status</TableHead>
                            <TableHead>Project</TableHead>
                            <TableHead>Executable</TableHead>
                            <TableHead>Started</TableHead>
                            <TableHead className="text-right">Age</TableHead>
                            <TableHead>Freshness</TableHead>
                          </TableRow>
                        </TableHeader>
                        <TableBody>
                          {(projectsDashboard?.active ?? []).map((row) => (
                            <TableRow key={row.executionId}>
                              <TableCell>
                                <Badge variant={executionStatusVariant(row.status)}>{row.status}</Badge>
                              </TableCell>
                              <TableCell>
                                <div className="max-w-48">
                                  <div className="truncate font-medium" title={row.projectName}>
                                    {row.projectName}
                                  </div>
                                  <div
                                    className="truncate text-xs text-muted-foreground"
                                    title={row.environmentNames.join(", ") || "no environment"}
                                  >
                                    {row.environmentNames.join(", ") || "no environment"}
                                  </div>
                                </div>
                              </TableCell>
                              <TableCell>
                                <div className="max-w-64">
                                  <Button
                                    type="button"
                                    variant="link"
                                    size="sm"
                                    technical
                                    className="max-w-full min-w-0 justify-start text-left"
                                    aria-label={`Open execution details for ${row.executable}`}
                                    onClick={() => setSelectedExecution(row.executionId)}
                                  >
                                    {row.executable}
                                  </Button>
                                </div>
                              </TableCell>
                              <TableCell family="technical" tone="muted" numeric className="max-w-40">
                                <span className="block truncate" title={formatTimestamp(row.startedAt ?? row.requestedAt)}>
                                  {formatTimestamp(row.startedAt ?? row.requestedAt)}
                                </span>
                              </TableCell>
                              <TableCell numeric className="text-right">
                                {formatDuration(row.ageMs)}
                              </TableCell>
                              <TableCell>
                                {row.stale ? (
                                  <Badge variant="outline">stale — unverified</Badge>
                                ) : (
                                  <Badge variant="secondary">within bound — unverified</Badge>
                                )}
                              </TableCell>
                            </TableRow>
                          ))}
                          {!projectsDashboard
                            ? executions
                                .filter((execution) => ACTIVE_STATUSES.has(execution.status))
                                .map((execution) => (
                                  <TableRow key={execution.id}>
                                    <TableCell>
                                      <Badge variant={executionStatusVariant(execution.status)}>
                                        {execution.status}
                                      </Badge>
                                    </TableCell>
                                    <TableCell>
                                      <div className="max-w-48">
                                        <div className="truncate font-medium" title={execution.projectName}>
                                          {execution.projectName}
                                        </div>
                                        <div
                                          className="truncate text-xs text-muted-foreground"
                                          title={execution.environmentNames.join(", ") || "no environment"}
                                        >
                                          {execution.environmentNames.join(", ") || "no environment"}
                                        </div>
                                      </div>
                                    </TableCell>
                                    <TableCell>
                                      <div className="max-w-64">
                                        <Button
                                          type="button"
                                          variant="link"
                                          size="sm"
                                          technical
                                    className="max-w-full min-w-0 justify-start text-left"
                                          aria-label={`Open execution details for ${execution.executable}`}
                                          onClick={() => setSelectedExecution(execution.id)}
                                        >
                                          {execution.executable}
                                        </Button>
                                      </div>
                                    </TableCell>
                                    <TableCell family="technical" tone="muted" numeric className="max-w-40">
                                      <span
                                        className="block truncate"
                                        title={formatTimestamp(execution.startedAt ?? execution.requestedAt)}
                                      >
                                        {formatTimestamp(execution.startedAt ?? execution.requestedAt)}
                                      </span>
                                    </TableCell>
                                    <TableCell numeric className="text-right">—</TableCell>
                                    <TableCell>
                                      <Badge variant="outline">unverified</Badge>
                                    </TableCell>
                                  </TableRow>
                                ))
                            : null}
                        </TableBody>
                      </Table>
                    )}
                    {projectsDashboard && projectsDashboard.active.length === 0 ? (
                      <p className="text-xs text-muted-foreground">
                        No unfinished executions in this period. A record reaching this view means it
                        has not recorded a terminal outcome; it is not proof a process is alive.
                      </p>
                    ) : null}
                  </div>
                </TabsContent>

                <TabsContent value="events" className="mt-0">
                  {eventsLoading ? (
                    <div className="grid gap-2" aria-busy="true">
                      {Array.from({ length: 5 }, (_, index) => <Skeleton key={index} className="h-9 w-full" />)}
                    </div>
                  ) : eventsError && events.length === 0 ? (
                    <Empty className="m-0">
                      <EmptyHeader>
                        <EmptyTitle>Events could not be loaded</EmptyTitle>
                        <EmptyDescription>{eventsError}</EmptyDescription>
                      </EmptyHeader>
                      <Button type="button" variant="outline" size="sm" onClick={refreshAll}>
                        Retry
                      </Button>
                    </Empty>
                  ) : eventsLoaded && events.length === 0 ? (
                    <Empty className="m-0">
                      <EmptyHeader>
                        <EmptyTitle>No events match the current period and filters</EmptyTitle>
                        <EmptyDescription>
                          Timeline events are recorded for each managed execution. Adjust the
                          period or filters to see them.
                        </EmptyDescription>
                      </EmptyHeader>
                      {anyFiltersActive ? (
                        <Button type="button" variant="outline" size="sm" onClick={clearAllFilters}>
                          Clear filters
                        </Button>
                      ) : null}
                    </Empty>
                  ) : (
                    <div className="grid gap-2">
                      {eventsError ? (
                        <Alert variant="destructive">
                          <AlertDescription>{eventsError}</AlertDescription>
                          <AlertAction>
                            <Button
                              type="button"
                              variant="outline"
                              size="sm"
                              disabled={eventsLoadingMore}
                              onClick={() => void loadMoreEvents()}
                            >
                              Retry
                            </Button>
                          </AlertAction>
                        </Alert>
                      ) : null}
                      <Table wide>
                        <TableHeader>
                          <TableRow>
                            <TableHead>Time</TableHead>
                            <TableHead>Event</TableHead>
                            <TableHead>Status</TableHead>
                            <TableHead>Project</TableHead>
                            <TableHead>Execution</TableHead>
                            <TableHead>Credential</TableHead>
                            <TableHead>Agent</TableHead>
                          </TableRow>
                        </TableHeader>
                        <TableBody>
                          {events.map((event) => (
                            <TableRow key={event.id}>
                              <TableCell family="technical" tone="muted" numeric className="max-w-40">
                                <span className="block truncate" title={formatTimestamp(event.timestamp)}>
                                  {formatTimestamp(event.timestamp)}
                                </span>
                              </TableCell>
                              <TableCell strong className="max-w-48">
                                <span className="block truncate" title={event.eventType}>
                                  {event.eventType}
                                </span>
                              </TableCell>
                              <TableCell>
                                <Badge variant={recordedOutcomeVariant(event.status)}>
                                  {event.status}
                                </Badge>
                              </TableCell>
                              <TableCell>
                                {event.projectId
                                  ? (projects.find((project) => project.id === event.projectId)?.name ??
                                    shortId(event.projectId))
                                  : "—"}
                              </TableCell>
                              <TableCell>
                                {event.executionId ? (
                                  <Button
                                    type="button"
                                    variant="link"
                                    size="bare"
                                    technical
                                    aria-label={`Open execution details for event ${event.eventType}`}
                                    onClick={() => setSelectedExecution(event.executionId ?? null)}
                                  >
                                    {shortId(event.executionId)}
                                  </Button>
                                ) : (
                                  "—"
                                )}
                              </TableCell>
                              <TableCell>
                                {event.credentialId ? (
                                  <span title={event.credentialId} className="font-mono text-xs">
                                    {shortId(event.credentialId)}
                                  </span>
                                ) : (
                                  "—"
                                )}
                              </TableCell>
                              <TableCell>{event.agentId ?? "Not recorded"}</TableCell>
                            </TableRow>
                          ))}
                        </TableBody>
                      </Table>
                      {eventsCursor ? (
                        <div className="flex items-center justify-between gap-2">
                          <span className="text-xs text-muted-foreground tabular-nums">
                            {events.length} events loaded
                          </span>
                          <Button
                            type="button"
                            variant="outline"
                            size="sm"
                            disabled={eventsLoadingMore}
                            onClick={() => void loadMoreEvents()}
                          >
                            {eventsLoadingMore ? "Loading…" : "Load more events"}
                          </Button>
                        </div>
                      ) : (
                        <p className="text-xs text-muted-foreground tabular-nums">
                          {events.length} events
                        </p>
                      )}
                    </div>
                  )}
                </TabsContent>

                <TabsContent value="credentials" className="mt-0">
                  {!credentialsDashboard ? (
                    <EmptyAnalytics
                      title={credentialsResource.error ? "Credential access unavailable" : "Loading credential access"}
                      description={
                        credentialsResource.error ??
                        "Recorded credential access could not be read for this period."
                      }
                    />
                  ) : credentialAccessRows.length === 0 ? (
                    <EmptyAnalytics
                      title="No credential access recorded"
                      description="Managed executions record the credential references they used. Reveal and copy operations are not recorded, so they cannot appear here."
                    />
                  ) : (
                    <ResponsiveDataTable
                      rows={credentialAccessRows}
                      rowKey={(row) =>
                        [row.timestamp, row.credentialId ?? "none", row.operation, row.source, row.result].join("|")
                      }
                      ariaLabel="Recorded credential access"
                      pageSize={10}
                      persistedColumnsKey="trvaru.runtime.injection-columns.v1"
                      empty={
                        <EmptyAnalytics
                          title="No credential access recorded"
                          description="No managed execution referenced a credential in this period."
                        />
                      }
                      columns={[
                        {
                          id: "time",
                          header: "Time",
                          sortValue: (row) => row.timestamp,
                          cell: (row) => (
                            <span className="font-technical text-muted-foreground tabular-nums" title={formatTimestamp(row.timestamp)}>
                              {formatTimestamp(row.timestamp)}
                            </span>
                          ),
                        },
                        {
                          id: "credential",
                          header: "Credential",
                          sortValue: (row) => row.credentialName ?? row.credentialId ?? "",
                          cell: (row) => row.credentialName ?? (row.credentialId ? shortId(row.credentialId) : "—"),
                        },
                        {
                          id: "operation",
                          header: "Operation",
                          optional: true,
                          cell: (row) => <span className="text-xs text-muted-foreground">{row.operation}</span>,
                        },
                        {
                          id: "source",
                          header: "Source",
                          cell: (row) => row.source,
                        },
                        {
                          id: "result",
                          header: "Result",
                          align: "end",
                          cell: (row) => (
                            <Badge variant={recordedOutcomeVariant(row.result)}>{row.result}</Badge>
                          ),
                        },
                      ]}
                    />
                  )}
                </TabsContent>

                <TabsContent value="agents" className="mt-0">
                  {!projectsDashboard ? (
                    <EmptyAnalytics
                      title={projectsResource.error ? "Agent activity unavailable" : "Loading agent activity"}
                      description={
                        projectsResource.error ??
                        "Agent activity could not be read for this period."
                      }
                    />
                  ) : recordedAgents.length === 0 ? (
                    <EmptyAnalytics
                      title="No agent-attributed executions recorded"
                      description="Agent-attributed execution is not recorded. Managed executions run as your local user and Trvaru does not assert an agent identity for them, so there is no per-agent activity to chart."
                    />
                  ) : (
                    <div className="grid gap-3">
                      <DistributionChart
                        rows={recordedAgents.map((agent) => ({
                          id: agent.agentId ?? agent.label,
                          label: agent.label,
                          count: agent.executions,
                        }))}
                        ariaLabel="Executions by recorded agent identity"
                        emptyTitle="No agent-attributed executions recorded"
                        emptyDescription="Agent-attributed execution is not recorded for these runs."
                        height={180}
                      />
                      <Table wide>
                        <TableHeader>
                          <TableRow>
                            <TableHead>Agent</TableHead>
                            <TableHead className="text-right">Executions</TableHead>
                            <TableHead className="text-right">Deliveries</TableHead>
                            <TableHead className="text-right">Denied</TableHead>
                            <TableHead>Last activity</TableHead>
                          </TableRow>
                        </TableHeader>
                        <TableBody>
                          {recordedAgents.map((agent) => (
                            <TableRow key={agent.agentId ?? agent.label}>
                              <TableCell strong>{agent.label}</TableCell>
                              <TableCell numeric className="text-right">{agent.executions}</TableCell>
                              <TableCell numeric className="text-right">{agent.deliveries}</TableCell>
                              <TableCell numeric className="text-right">{agent.denied}</TableCell>
                              <TableCell tone="muted">
                                {agent.lastRecordedAt ? formatTimestamp(agent.lastRecordedAt) : "—"}
                              </TableCell>
                            </TableRow>
                          ))}
                        </TableBody>
                      </Table>
                    </div>
                  )}
                </TabsContent>

                <TabsContent value="policy" className="mt-0">
                  <div className="grid gap-3">
                    <p className="max-w-prose text-xs text-muted-foreground">
                      Authorization is enforced inside the engine before a credential is revealed or
                      injected. Executions that reach a recorded denied outcome are counted in the
                      Denied metric and the outcomes charts; attempts rejected before a durable
                      execution context exists are not persisted, so those counts are a lower bound.
                      Per-decision policy traces are not stored on execution records.
                    </p>
                    {projectsDashboard && projectsDashboard.policyDenials.length > 0 ? (
                      <Table wide>
                        <TableHeader>
                          <TableRow>
                            <TableHead>Denied group</TableHead>
                            <TableHead className="text-right">Recorded denials</TableHead>
                          </TableRow>
                        </TableHeader>
                        <TableBody>
                          {projectsDashboard.policyDenials.map((group) => (
                            <TableRow key={group.id}>
                              <TableCell strong>{group.label}</TableCell>
                              <TableCell numeric className="text-right">{group.denied}</TableCell>
                            </TableRow>
                          ))}
                        </TableBody>
                      </Table>
                    ) : (
                      <EmptyAnalytics
                        title="No recorded policy denials in this period"
                        description="Recorded denied executions would be listed here. Attempts rejected before a durable execution context exists are not persisted, so an empty list is not proof that nothing was denied."
                      />
                    )}
                  </div>
                </TabsContent>
              </Tabs>
            </ChartFrame>
          </>
        )}
      </PageBody>

      <ExecutionDetailSheet
        executionId={selectedExecution}
        service={service}
        onOpenChange={(open) => !open && setSelectedExecution(null)}
        onOpenProject={onOpenProject}
      />
    </div>
  )
}
