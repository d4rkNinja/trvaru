import { act, render, screen, within } from "@testing-library/react"
import userEvent from "@testing-library/user-event"
import { describe, expect, it, vi } from "vitest"

import { formatTimestamp } from "@/lib/format"
import { credentialsDashboard as credFixture, projectsDashboard as projFixture } from "@/features/dashboard/__fixtures__/dashboard"
import type { ProjectsDashboard } from "@/features/dashboard/contracts"
import type { DashboardService } from "@/features/dashboard/service"
import type { ProjectsService, UsageEvent, UsageExecution, UsageStats } from "../service"
import { UsageScreen } from "./UsageScreen"
import { buildActivityExport } from "./activity-export"

const execution: UsageExecution = {
  id: "exec_1",
  projectId: "project_1",
  projectName: "Backend",
  environmentNames: ["dev"],
  executable: "/bin/echo",
  status: "completed",
  requestedAt: "2026-01-01T00:00:00.000Z",
  durationMs: 12,
  exitCode: 0,
}

const stats: UsageStats = {
  totalEvents: 3,
  totalExecutions: 1,
  byProject: [{ id: "project_1", count: 1 }],
  byEnvironment: [],
  byCredential: [],
  byStatus: [{ id: "completed", count: 1 }],
  firstEventAt: "2026-01-01T00:00:00.000Z",
  lastEventAt: "2026-01-01T00:01:00.000Z",
}

const event: UsageEvent = {
  id: "event_1",
  executionId: "exec_1",
  sequence: 1,
  eventType: "execution-requested",
  resourceType: "execution",
  resourceId: "exec_1",
  projectId: "project_1",
  vaultId: "vault_1",
  status: "requested",
  timestamp: "2026-01-01T00:00:00.000Z",
}

function executionPage(rows: UsageExecution[]) {
  return { items: rows, total: rows.length }
}

function makeService(overrides: Partial<ProjectsService> = {}): ProjectsService {
  return {
    isBackendAvailable: () => true,
    usageStats: vi.fn(async () => stats),
    listProjects: vi.fn(async () => []),
    listExecutions: vi.fn(async () => [execution]),
    listExecutionPage: vi.fn(async () => executionPage([execution])),
    listUsageEvents: vi.fn(async () => ({ items: [event] })),
    ...overrides,
  } as unknown as ProjectsService
}

function makeDashboardService(overrides: Partial<DashboardService> = {}): DashboardService {
  return {
    isBackendAvailable: () => true,
    projectsDashboard: vi.fn(async () => projFixture),
    credentialsDashboard: vi.fn(async () => credFixture),
    ...overrides,
  } as unknown as DashboardService
}

describe("usage screen", () => {
  it("renders only backend-provided statistics and execution rows", async () => {
    const user = userEvent.setup()
    render(<UsageScreen service={makeService()} dashboardService={makeDashboardService()} />)
    expect(await screen.findByText("/bin/echo")).toBeInTheDocument()
    // Overview metrics come from the analytics dashboards, not invented totals.
    expect(screen.getAllByText("Completed").length).toBeGreaterThan(0)
    expect(screen.queryByText("Credential references")).not.toBeInTheDocument()
    await user.click(screen.getByRole("button", { name: "More metrics" }))
    expect(screen.getByText("Credential references")).toBeInTheDocument()
    expect(screen.getByText(`first ${formatTimestamp(stats.firstEventAt)}`)).toBeInTheDocument()
    expect(screen.queryByText(/2026-01-01T00:00:00/)).not.toBeInTheDocument()
    expect(screen.getByText("completed")).toBeInTheDocument()
    expect(screen.getByText("12 ms")).toBeInTheDocument()
    // Coverage honesty is stated on the screen, never hidden behind zeros.
    expect(screen.getByText(/denied is a lower bound/)).toBeInTheDocument()
  })

  it("requests the explorer with the selected period instead of filtering a full history", async () => {
    const listExecutionPage = vi.fn(async () => executionPage([execution]))
    render(
      <UsageScreen
        service={makeService({ listExecutionPage })}
        dashboardService={makeDashboardService()}
      />,
    )
    await screen.findByText("/bin/echo")
    expect(listExecutionPage).toHaveBeenCalledWith(
      expect.objectContaining({ since: expect.any(String), until: expect.any(String) }),
    )
  })

  it("does not claim event-only credential filters on the executions view", async () => {
    const user = userEvent.setup()
    render(<UsageScreen service={makeService()} dashboardService={makeDashboardService()} />)
    await screen.findByText("/bin/echo")
    await user.click(screen.getByRole("tab", { name: "All activity" }))
    await user.click(await screen.findByLabelText("Filter events by credential"))
    await user.click(await screen.findByRole("option", { name: "API key" }))
    expect(await screen.findByText(/Credential: API key/)).toBeInTheDocument()
    await user.click(screen.getByRole("tab", { name: "Executions" }))
    expect(screen.queryByText(/Credential: API key/)).not.toBeInTheDocument()
    // The credential filter is events-only, so no applicable filter remains
    // and the executions view must not claim one.
    expect(screen.queryByLabelText("Active filters")).not.toBeInTheDocument()
    expect(screen.getByText("/bin/echo")).toBeInTheDocument()
  })

  it("reports unavailable statistics instead of fabricating zero counts", async () => {
    const service = makeService({
      usageStats: vi.fn(async () => { throw new Error("stats offline") }),
      listExecutionPage: vi.fn(async () => { throw new Error("executions offline") }),
    })
    const dashboardService = makeDashboardService({
      projectsDashboard: vi.fn(async () => { throw new Error("analytics offline") }),
      credentialsDashboard: vi.fn(async () => { throw new Error("analytics offline") }),
    })
    render(<UsageScreen service={service} dashboardService={dashboardService} />)
    expect(await screen.findByText("Some usage data could not be loaded")).toBeInTheDocument()
    expect(await screen.findByText("Executions could not be loaded")).toBeInTheDocument()
    expect(screen.getAllByText("unavailable").length).toBeGreaterThan(0)
    expect(screen.queryByText("0")).not.toBeInTheDocument()
  })

  it("shows the first-run empty state with next actions when nothing is recorded", async () => {
    const user = userEvent.setup()
    const onOpenProjects = vi.fn()
    render(
      <UsageScreen
        service={makeService({
          usageStats: vi.fn(async () => ({ ...stats, totalEvents: 0, totalExecutions: 0 })),
          listExecutionPage: vi.fn(async () => executionPage([])),
        })}
        dashboardService={makeDashboardService()}
        onOpenProjects={onOpenProjects}
      />,
    )
    expect(await screen.findByText("No activity recorded yet")).toBeInTheDocument()
    expect(screen.getByText(/Credential reveal and copy/)).toBeInTheDocument()
    await user.click(screen.getByRole("button", { name: "Open projects workspace" }))
    expect(onOpenProjects).toHaveBeenCalledTimes(1)
  })

  it("starts pre-filtered when opened from a project", async () => {
    const listExecutionPage = vi.fn(async () => executionPage([execution]))
    render(
      <UsageScreen
        service={makeService({ listExecutionPage })}
        dashboardService={makeDashboardService()}
        initialProjectId="project_1"
      />,
    )
    await screen.findByText("/bin/echo")
    expect(listExecutionPage).toHaveBeenCalledWith(expect.objectContaining({ projectId: "project_1" }))
  })

  it("finds an older-than-seven-days run across pages after widening the period", async () => {
    const user = userEvent.setup()
    // 20 days old: outside the default 7-day window, inside Last 30 days.
    const olderRun: UsageExecution = {
      ...execution,
      id: "exec_older",
      executable: "/bin/older-run",
      requestedAt: new Date(Date.now() - 20 * 24 * 60 * 60 * 1000).toISOString(),
    }
    const recentRun: UsageExecution = { ...execution, id: "exec_recent", executable: "/bin/recent-run" }
    const listExecutionPage = vi.fn<ProjectsService["listExecutionPage"]>(async (filters) => {
      const since = filters?.since ? Date.parse(filters.since) : Number.NEGATIVE_INFINITY
      if (since > Date.parse(olderRun.requestedAt)) return executionPage([recentRun])
      // The widened range returns two engine pages; the older run is on the
      // second one, so only cursor-following can find it.
      return filters?.cursor
        ? { items: [olderRun], total: 2 }
        : { items: [recentRun], total: 2, nextCursor: "cursor_older" }
    })
    render(
      <UsageScreen
        service={makeService({ listExecutionPage })}
        dashboardService={makeDashboardService()}
        initialProjectId="project_1"
      />,
    )
    expect(await screen.findByText("/bin/recent-run")).toBeInTheDocument()
    expect(screen.queryByText("/bin/older-run")).not.toBeInTheDocument()

    await user.click(screen.getByLabelText("Dashboard period"))
    await user.click(await screen.findByRole("option", { name: "Last 30 days" }))
    expect(await screen.findByText("/bin/older-run")).toBeInTheDocument()
    // Widening keeps the project filter and follows the second engine page.
    expect(listExecutionPage).toHaveBeenCalledWith(
      expect.objectContaining({ projectId: "project_1", cursor: "cursor_older", limit: 200 }),
    )
  })

  it("filters rows by search and clears back to the full list", async () => {
    const user = userEvent.setup()
    render(<UsageScreen service={makeService()} dashboardService={makeDashboardService()} />)
    await screen.findByText("/bin/echo")
    await user.type(screen.getByRole("textbox", { name: "Search executions" }), "no-such-run")
    expect(screen.queryByText("/bin/echo")).not.toBeInTheDocument()
    expect(screen.getByText("No executions match the filters")).toBeInTheDocument()
    await user.click(screen.getAllByRole("button", { name: "Clear filters" })[0])
    expect(await screen.findByText("/bin/echo")).toBeInTheDocument()
  })

  it("renders real execution fields through the table without selection affordances", async () => {
    render(<UsageScreen service={makeService()} dashboardService={makeDashboardService()} />)
    await screen.findByText("/bin/echo")
    expect(screen.getByText("Backend")).toBeInTheDocument()
    expect(screen.getByText("dev")).toBeInTheDocument()
    expect(screen.queryAllByRole("checkbox")).toHaveLength(0)
  })

  it("sorts the rendered execution rows from a table header", async () => {
    const user = userEvent.setup()
    const executions: UsageExecution[] = [
      { ...execution, id: "exec_2", executable: "/bin/zeta" },
      { ...execution, id: "exec_1", executable: "/bin/alpha" },
    ]
    render(
      <UsageScreen
        service={makeService({ listExecutionPage: vi.fn(async () => executionPage(executions)) })}
        dashboardService={makeDashboardService()}
      />,
    )
    await screen.findByText("/bin/zeta")
    await user.click(screen.getByRole("button", { name: "Executable" }))
    const operationLinks = screen.getAllByRole("button", { name: /^Open execution details for/ })
    expect(operationLinks.map((link) => link.textContent)).toEqual(["/bin/alpha", "/bin/zeta"])
  })

  it("sorts the full result set, not only the visible page", async () => {
    const user = userEvent.setup()
    // Twelve rows in descending order: the first page holds run-11..run-02.
    // A page-local sort would leave run-00/run-01 off screen entirely.
    const executions: UsageExecution[] = Array.from({ length: 12 }, (_, index) => ({
      ...execution,
      id: `exec_${index}`,
      executable: `/bin/run-${String(index).padStart(2, "0")}`,
    })).reverse()
    render(
      <UsageScreen
        service={makeService({ listExecutionPage: vi.fn(async () => executionPage(executions)) })}
        dashboardService={makeDashboardService()}
      />,
    )
    await screen.findByText("/bin/run-11")
    await user.click(screen.getByRole("button", { name: "Executable" }))
    const operationLinks = screen.getAllByRole("button", { name: /^Open execution details for/ })
    expect(operationLinks.map((link) => link.textContent)).toEqual(
      Array.from({ length: 10 }, (_, index) => `/bin/run-${String(index).padStart(2, "0")}`),
    )
  })

  it("lists timeline events in the Events view and paginates with the cursor", async () => {
    const user = userEvent.setup()
    const second: UsageEvent = { ...event, id: "event_2", sequence: 2, eventType: "process-started", status: "running" }
    const listUsageEvents = vi
      .fn<ProjectsService["listUsageEvents"]>()
      .mockResolvedValueOnce({ items: [event], nextCursor: "cursor-1" })
      .mockResolvedValueOnce({ items: [second] })
    render(
      <UsageScreen
        service={makeService({ listUsageEvents })}
        dashboardService={makeDashboardService()}
      />,
    )
    await screen.findByText("/bin/echo")
    await user.click(screen.getByRole("tab", { name: "All activity" }))
    expect(await screen.findByText("execution-requested")).toBeInTheDocument()
    expect(listUsageEvents).toHaveBeenCalledWith(expect.objectContaining({ limit: 50 }))
    await user.click(screen.getByRole("button", { name: "Load more events" }))
    expect(await screen.findByText("process-started")).toBeInTheDocument()
    expect(listUsageEvents).toHaveBeenLastCalledWith(expect.objectContaining({ cursor: "cursor-1" }))
  })

  it("states the agent and policy coverage gaps instead of empty charts", async () => {
    const user = userEvent.setup()
    render(<UsageScreen service={makeService()} dashboardService={makeDashboardService()} />)
    await screen.findByText("/bin/echo")
    await user.click(screen.getByRole("tab", { name: "Agents" }))
    expect(await screen.findByText("No agent-attributed executions recorded")).toBeInTheDocument()
    await user.click(screen.getByRole("tab", { name: "Policy" }))
    expect(await screen.findByText("No recorded policy denials in this period")).toBeInTheDocument()
    expect(screen.getByText(/Attempts rejected before a durable execution context exists/)).toBeInTheDocument()
    await user.click(screen.getByRole("tab", { name: "Secret injections" }))
    const table = await screen.findByRole("table")
    expect(within(table).getByText("API key")).toBeInTheDocument()
  })

  it("shows removable filter chips and a live match count", async () => {
    const user = userEvent.setup()
    const listProjects = vi.fn<ProjectsService["listProjects"]>(async () => [
      {
        id: "project_1",
        vaultId: "vault_1",
        name: "Backend",
        description: "",
        environmentCount: 1,
        variableCount: 1,
        revision: 1,
        createdAt: "2026-01-01T00:00:00.000Z",
        updatedAt: "2026-01-01T00:00:00.000Z",
      },
    ])
    const listEnvironments = vi.fn<ProjectsService["listEnvironments"]>(async () => [
      {
        id: "env_1",
        projectId: "project_1",
        vaultId: "vault_1",
        name: "dev",
        variableCount: 1,
        sensitiveCount: 0,
        revision: 1,
        createdAt: "2026-01-01T00:00:00.000Z",
        updatedAt: "2026-01-01T00:00:00.000Z",
        isDefault: true,
      },
    ])
    render(
      <UsageScreen
        service={makeService({ listProjects, listEnvironments })}
        dashboardService={makeDashboardService()}
        initialProjectId="project_1"
      />,
    )
    await screen.findByText("/bin/echo")
    expect(await screen.findByText(/Project: Backend/)).toBeInTheDocument()
    expect(screen.getByText(/execution.*match/)).toBeInTheDocument()
    await user.click(screen.getByRole("button", { name: "Remove filter Project: Backend" }))
    expect(screen.queryByText(/Project: Backend/)).not.toBeInTheDocument()
  })

  it("labels unfinished records as unverified, never as confirmed running processes", async () => {
    const user = userEvent.setup()
    const activeDashboard: ProjectsDashboard = {
      ...projFixture,
      range: projFixture.range as ProjectsDashboard["range"],
      overview: { ...projFixture.overview, activeExecutions: 1 },
      active: [
        {
          executionId: "exec_running",
          projectId: "proj-1",
          projectName: "Checkout",
          environmentNames: ["Development"],
          executable: "node server.js",
          status: "running",
          processId: null,
          runnerProcessId: 42,
          agentId: null,
          requestedAt: "2026-01-01T00:00:00.000Z",
          startedAt: "2026-01-01T00:00:01.000Z",
          ageMs: 120_000,
          stale: true,
        },
      ],
    }
    render(
      <UsageScreen
        service={makeService()}
        dashboardService={makeDashboardService({
          projectsDashboard: vi.fn(async () => activeDashboard),
        })}
      />,
    )
    await screen.findByText("/bin/echo")
    expect(screen.getByText("Unfinished")).toBeInTheDocument()
    await user.click(screen.getByRole("tab", { name: "Unfinished records" }))
    expect(await screen.findByText("stale — unverified")).toBeInTheDocument()
    expect(screen.getByText(/not proof a process is alive|does not verify process liveness/)).toBeInTheDocument()
    expect(screen.queryByRole("button", { name: /stop|restart/i })).not.toBeInTheDocument()
  })

  it("opens the inspection drawer with identity, injection, and policy sections", async () => {
    const user = userEvent.setup()
    const getExecution = vi.fn(async () => ({
      execution: {
        ...execution,
        correlationId: "corr-1",
        profileId: "profile-1",
        requestSource: "desktop",
        runConfigurationId: "runconfig_1",
        conflictStrategy: "lastWins" as const,
        overriddenVariableCount: 1,
        arguments: ["--serve"],
        workingDirectory: "C:\\work\\api",
        environmentIds: ["env-1"],
        environmentRevisions: [3],
        credentialReferences: [{ credentialId: "cred-1", credentialRevision: 2, fieldKey: "password" }],
        authorizedVariableCount: 3,
        deliveredVariableCount: 2,
        runnerProcessId: 99,
      },
      timeline: [event],
    }))
    render(
      <UsageScreen
        service={makeService({ getExecution: getExecution as never })}
        dashboardService={makeDashboardService()}
      />,
    )
    await screen.findByText("/bin/echo")
    await user.click(screen.getByRole("button", { name: "Open execution details for /bin/echo" }))
    expect(await screen.findByText("Execution context")).toBeInTheDocument()
    expect(screen.getByText("Secret injection")).toBeInTheDocument()
    expect(screen.getByText("Policy evaluation")).toBeInTheDocument()
    expect(screen.getByText(/not stored on execution records/)).toBeInTheDocument()
    expect(screen.getByText(/lastWins/)).toBeInTheDocument()
    expect(screen.getByText(/1 overridden/)).toBeInTheDocument()
    expect(screen.getByText("corr-1")).toBeInTheDocument()
  })

  it("exports sanitized metadata only, in csv and markdown", () => {
    const hostile: UsageExecution = {
      ...execution,
      id: "exec_hostile",
      projectName: "Backend | prod",
      executable: "echo \"hi\"\nrm -rf /",
      status: "failed",
    }
    const csv = buildActivityExport([hostile], "csv", { exportedAt: "2026-01-02T00:00:00.000Z" })
    expect(csv.fileName).toBe("trvaru-runtime-activity-2026-01-02.csv")
    expect(csv.contents).not.toContain("\nrm -rf")
    expect(csv.contents).toContain('"echo ""hi""rm -rf /"')
    // Coverage honesty travels with the export, not just the screen.
    expect(csv.contents).toContain("Denied attempts rejected before")
    expect(csv.contents).toContain("Absence of a row")

    const markdown = buildActivityExport([hostile], "markdown", {
      exportedAt: "2026-01-02T00:00:00.000Z",
    })
    expect(markdown.contents.startsWith("# Trvaru Runtime Activity export")).toBe(true)
    expect(markdown.contents).toContain("Backend \\| prod")

    const json = buildActivityExport([], "json", { exportedAt: "2026-01-02T00:00:00.000Z" })
    expect(JSON.parse(json.contents).executions).toEqual([])
  })

  it("orders charts by mode: credential usage first in credential mode", async () => {
    render(
      <UsageScreen service={makeService()} dashboardService={makeDashboardService()} mode="credentials" />,
    )
    await screen.findByText("/bin/echo")
    const headings = screen.getAllByRole("heading", { level: 3 }).map((node) => node.textContent)
    expect(headings.indexOf("Credential usage ranking")).toBeLessThan(headings.indexOf("Execution activity"))
    expect(headings.indexOf("Execution activity")).toBeGreaterThan(-1)
  })

  it("discards a load-more page that resolves after the filters changed", async () => {
    const user = userEvent.setup()
    const staleEvent: UsageEvent = {
      ...event,
      id: "event_stale",
      sequence: 9,
      eventType: "stale-page-marker",
      status: "completed",
    }
    const freshEvent: UsageEvent = {
      ...event,
      id: "event_fresh",
      sequence: 2,
      eventType: "process-started",
      status: "running",
    }
    let resolveStale: (page: { items: UsageEvent[]; nextCursor?: string }) => void = () => undefined
    const listUsageEvents = vi.fn<ProjectsService["listUsageEvents"]>((query) => {
      if (query?.cursor === "cursor-1") {
        // The operator's next page stays in flight until the test settles it.
        return new Promise<{ items: UsageEvent[]; nextCursor?: string }>((resolve) => {
          resolveStale = resolve
        })
      }
      if (query?.cursor === "cursor-2") return Promise.resolve({ items: [] })
      if (query?.projectId) return Promise.resolve({ items: [freshEvent], nextCursor: "cursor-2" })
      return Promise.resolve({ items: [event], nextCursor: "cursor-1" })
    })
    const listProjects = vi.fn<ProjectsService["listProjects"]>(async () => [
      {
        id: "project_1",
        vaultId: "vault_1",
        name: "Backend",
        description: "",
        environmentCount: 0,
        variableCount: 0,
        revision: 1,
        createdAt: "2026-01-01T00:00:00.000Z",
        updatedAt: "2026-01-01T00:00:00.000Z",
      },
    ])
    render(
      <UsageScreen
        service={makeService({
          listUsageEvents,
          listProjects,
          listEnvironments: vi.fn(async () => []),
        })}
        dashboardService={makeDashboardService()}
      />,
    )
    await screen.findByText("/bin/echo")
    await user.click(screen.getByRole("tab", { name: "All activity" }))
    expect(await screen.findByText("execution-requested")).toBeInTheDocument()

    await user.click(screen.getByRole("button", { name: "Load more events" }))
    // The Project filter changes while the next page is still in flight.
    await user.click(screen.getByLabelText("Project"))
    await user.click(await screen.findByRole("option", { name: "Backend" }))
    expect(await screen.findByText("process-started")).toBeInTheDocument()

    await act(async () => {
      resolveStale({ items: [staleEvent], nextCursor: "cursor-stale" })
    })

    // The stale page must neither append rows nor move the cursor.
    expect(screen.queryByText("stale-page-marker")).not.toBeInTheDocument()
    await user.click(screen.getByRole("button", { name: "Load more events" }))
    expect(listUsageEvents).toHaveBeenLastCalledWith(expect.objectContaining({ cursor: "cursor-2" }))
  })

  it("follows execution cursors until the engine reports the full matching set", async () => {
    const listExecutionPage = vi
      .fn<ProjectsService["listExecutionPage"]>()
      .mockResolvedValueOnce({
        items: [{ ...execution, id: "exec_page_1", executable: "/bin/page-one" }],
        total: 2,
        nextCursor: "exec_page_1",
      })
      .mockResolvedValueOnce({
        items: [{ ...execution, id: "exec_page_2", executable: "/bin/page-two" }],
        total: 2,
      })
    render(
      <UsageScreen
        service={makeService({ listExecutionPage })}
        dashboardService={makeDashboardService()}
      />,
    )
    expect(await screen.findByText("/bin/page-two")).toBeInTheDocument()
    expect(screen.getByText("/bin/page-one")).toBeInTheDocument()
    expect(listExecutionPage).toHaveBeenCalledTimes(2)
    expect(listExecutionPage).toHaveBeenLastCalledWith(
      expect.objectContaining({ cursor: "exec_page_1", limit: 200 }),
    )
  })

  it("keeps the executions page across a data refresh and resets it on a filter change", async () => {
    const user = userEvent.setup()
    const executions: UsageExecution[] = Array.from({ length: 12 }, (_, index) => ({
      ...execution,
      id: `exec_${index}`,
      executable: `/bin/run-${String(index).padStart(2, "0")}`,
    })).reverse()
    const { rerender } = render(
      <UsageScreen
        service={makeService({ listExecutionPage: vi.fn(async () => executionPage(executions)) })}
        dashboardService={makeDashboardService()}
      />,
    )
    await screen.findByText("/bin/run-11")
    await user.click(screen.getByRole("button", { name: "Next" }))
    expect(screen.getByText(/Page 2 of 2/)).toBeInTheDocument()
    expect(screen.getByText("/bin/run-00")).toBeInTheDocument()

    // A refresh resolves a new array identity for the same query.
    const refreshed = executions.map((row) =>
      row.id === "exec_0" ? { ...row, executable: "/bin/refreshed" } : row,
    )
    rerender(
      <UsageScreen
        service={makeService({ listExecutionPage: vi.fn(async () => executionPage(refreshed)) })}
        dashboardService={makeDashboardService()}
      />,
    )
    // Let the refreshed response and every effect it triggers settle before
    // asserting, so an intermediate render cannot satisfy the check.
    await act(async () => {})
    // The rows are replaced by the fresh response, but the page is preserved.
    expect(screen.getByText("/bin/refreshed")).toBeInTheDocument()
    expect(screen.queryByText("/bin/run-00")).not.toBeInTheDocument()
    expect(screen.getByText(/Page 2 of 2/)).toBeInTheDocument()

    await user.type(screen.getByRole("textbox", { name: "Search executions" }), "run-")
    expect(screen.getByText(/Page 1 of 2/)).toBeInTheDocument()
    expect(screen.getByText("/bin/run-11")).toBeInTheDocument()
  })
})
