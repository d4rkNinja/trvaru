import { act, fireEvent, render, screen, waitFor, within } from "@testing-library/react"
import userEvent from "@testing-library/user-event"
import { describe, expect, it, vi } from "vitest"

import { formatBucketLabel, formatTimestamp } from "@/lib/format"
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

    // Returning to All activity restores the credential filter and its
    // query instead of clearing it behind the executions view.
    await user.click(screen.getByRole("tab", { name: "All activity" }))
    expect(await screen.findByText(/Credential: API key/)).toBeInTheDocument()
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

  it("shows a known zero on the Failed card for a success-only period", async () => {
    // Backend emits only nonzero outcome buckets: with just a completed
    // bucket loaded, failed and timed-out are known zeros, not missing
    // data, and the strip agrees ("none in period", ok tone).
    render(<UsageScreen service={makeService()} dashboardService={makeDashboardService()} />)
    expect(await screen.findByText("/bin/echo")).toBeInTheDocument()
    const failedHint = screen.getByText("incl. non-zero exits; timed out and denied counted separately")
    const failedCard = failedHint.closest("div")
    expect(failedCard?.textContent).toContain("0")
    expect(failedCard?.textContent).not.toContain("unavailable")
    // Unfinished may also say "none in period"; the Failures indicator is one of them.
    expect(screen.getAllByText("none in period").length).toBeGreaterThan(0)
  })

  it("counts non-zero exits as failed while keeping timed out and denied separate", async () => {
    // Backend outcome mapping: completed rows with a nonzero exit (or a
    // failure classification) land in the failed bucket, so the card
    // explains nonzero exits instead of claiming spawn/timeout/signal.
    // Timed-out and denied keep their own statuses and strip parts.
    const dashboard = {
      ...projFixture,
      range: { ...projFixture.range, bucket: "day" as const },
      overview: { ...projFixture.overview, executions: 25, denied: 1, successfulExecutions: 2, failedExecutions: 23, finishedExecutions: 25 },
      outcomes: [
        { id: "completed", label: "Successful", count: 2, active: false },
        { id: "failed", label: "Failed", count: 22, active: false },
        { id: "timed-out", label: "Timed out", count: 1, active: false },
        { id: "denied", label: "Denied", count: 1, active: false },
      ],
    }
    const dashboardService = makeDashboardService({
      projectsDashboard: vi.fn(async () => dashboard),
    })
    render(<UsageScreen service={makeService()} dashboardService={dashboardService} />)
    expect(await screen.findByText("/bin/echo")).toBeInTheDocument()
    const failedCard = screen
      .getByText("incl. non-zero exits; timed out and denied counted separately")
      .closest("div")
    expect(failedCard?.textContent).toContain("22")
    expect(screen.getByText("22 failed, 1 timed out, 1 denied")).toBeInTheDocument()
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

    // Search applies only to Executions. On All activity it must not
    // appear active (no control, chip, or Clear filters claim), while
    // the unfiltered event stream still loads.
    await user.click(screen.getByRole("tab", { name: "All activity" }))
    expect(await screen.findByText("execution-requested")).toBeInTheDocument()
    expect(screen.queryByLabelText("Search executions")).not.toBeInTheDocument()
    expect(screen.queryByText(/Search: “no-such-run”/)).not.toBeInTheDocument()
    expect(screen.queryByRole("button", { name: "Clear filters" })).not.toBeInTheDocument()

    // Returning to Executions restores the search and its empty result.
    await user.click(screen.getByRole("tab", { name: "Executions" }))
    expect(screen.getByLabelText("Search executions")).toHaveValue("no-such-run")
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

  it("clears the run-configuration filter when the Project chip is removed", async () => {
    const user = userEvent.setup()
    const configuredRun: UsageExecution = {
      ...execution,
      id: "exec_configured",
      executable: "/bin/configured-run",
      runConfigurationId: "runconfig_backend",
      runConfigurationName: "Backend build",
    }
    const adHocRun: UsageExecution = {
      ...execution,
      id: "exec_adhoc",
      projectId: "project_2",
      projectName: "Frontend",
      executable: "/bin/ad-hoc-run",
    }
    const bothRuns = [configuredRun, adHocRun]
    const listExecutionPage = vi.fn<ProjectsService["listExecutionPage"]>(async (filters) => {
      const rows = filters?.projectId
        ? bothRuns.filter((row) => row.projectId === filters.projectId)
        : bothRuns
      return executionPage(rows)
    })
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
      {
        id: "project_2",
        vaultId: "vault_1",
        name: "Frontend",
        description: "",
        environmentCount: 1,
        variableCount: 1,
        revision: 1,
        createdAt: "2026-01-01T00:00:00.000Z",
        updatedAt: "2026-01-01T00:00:00.000Z",
      },
    ])
    render(
      <UsageScreen
        service={makeService({
          listProjects,
          listExecutionPage,
          listEnvironments: vi.fn(async () => []),
          listRunConfigurations: vi.fn(async () => [
            {
              id: "runconfig_backend",
              projectId: "project_1",
              name: "Backend build",
              description: "",
              executable: "/bin/configured-run",
              arguments: [],
              environmentNames: ["dev"],
              isDefault: true,
              revision: 1,
              createdAt: "2026-01-01T00:00:00.000Z",
              updatedAt: "2026-01-01T00:00:00.000Z",
            } as never,
          ]),
        })}
        dashboardService={makeDashboardService()}
        initialProjectId="project_1"
      />,
    )
    expect(await screen.findByText("/bin/configured-run")).toBeInTheDocument()

    await user.click(screen.getByLabelText("Run configuration"))
    await user.click(await screen.findByRole("option", { name: "Backend build" }))
    expect(await screen.findByText(/Run config: Backend build/)).toBeInTheDocument()
    expect(screen.queryByText("/bin/ad-hoc-run")).not.toBeInTheDocument()

    await user.click(screen.getByRole("button", { name: "Remove filter Project: Backend" }))

    await waitFor(() => expect(screen.getByText("/bin/ad-hoc-run")).toBeInTheDocument())
    expect(screen.getByText("/bin/configured-run")).toBeInTheDocument()
    expect(screen.queryByText(/Project: Backend/)).not.toBeInTheDocument()
    expect(screen.queryByText(/Run config: Backend build/)).not.toBeInTheDocument()
    expect(screen.getByLabelText("Run configuration")).toBeDisabled()
    expect(screen.getByLabelText("Run configuration")).toHaveTextContent(/Any configuration/i)

    // Directly switching projects must also drop the previous project's
    // configuration instead of carrying its id across the switch.
    await user.click(screen.getByLabelText("Project"))
    await user.click(await screen.findByRole("option", { name: "Backend" }))
    await waitFor(() => expect(screen.getByText("/bin/configured-run")).toBeInTheDocument())
    await user.click(screen.getByLabelText("Run configuration"))
    await user.click(await screen.findByRole("option", { name: "Backend build" }))
    expect(await screen.findByText(/Run config: Backend build/)).toBeInTheDocument()

    await user.click(screen.getByLabelText("Project"))
    await user.click(await screen.findByRole("option", { name: "Frontend" }))

    expect(await screen.findByText("/bin/ad-hoc-run")).toBeInTheDocument()
    expect(screen.queryByText(/Run config: Backend build/)).not.toBeInTheDocument()
    expect(screen.queryByText("/bin/configured-run")).not.toBeInTheDocument()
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

  it("keeps the event-type filter on load-more pages", async () => {
    const user = userEvent.setup()
    // 63 filtered events interleaved with completed/failed ones: page one
    // holds 50 requested events, page two the remaining 13. A load-more
    // that drops the type filter would surface completed/failed rows.
    const requested = (sequence: number): UsageEvent => ({
      ...event,
      id: `event_req_${sequence}`,
      sequence,
      eventType: "execution-requested",
      status: "requested",
    })
    const pageOne = Array.from({ length: 50 }, (_, index) => requested(index + 1))
    const pageTwo = Array.from({ length: 13 }, (_, index) => requested(index + 51))
    const interleaved: UsageEvent[] = []
    for (let index = 0; index < pageTwo.length; index += 1) {
      interleaved.push(pageTwo[index])
      interleaved.push({ ...requested(900 + index), eventType: "process-exited", status: "completed" })
      interleaved.push({ ...requested(950 + index), eventType: "process-exited", status: "failed" })
    }
    const listUsageEvents = vi.fn<ProjectsService["listUsageEvents"]>((query) => {
      // Emulate the engine: exact event-type filter, then cursor paging.
      const filtered =
        query?.eventType === "execution-requested"
          ? [...pageOne, ...pageTwo]
          : [...pageOne, ...interleaved, ...pageTwo]
      const limit = query?.limit ?? 50
      const start = query?.cursor
        ? filtered.findIndex((row) => row.id === query.cursor) + 1
        : 0
      const items = filtered.slice(start, start + limit)
      const nextCursor =
        start + limit < filtered.length ? items[items.length - 1].id : undefined
      return Promise.resolve({ items, nextCursor })
    })
    render(
      <UsageScreen
        service={makeService({ listUsageEvents })}
        dashboardService={makeDashboardService()}
      />,
    )
    await screen.findByText("/bin/echo")
    // Pause polling so the seeded set cannot shift mid-walk.
    await user.click(screen.getByRole("button", { name: /Pause/ }))
    await user.click(screen.getByRole("tab", { name: "All activity" }))
    await user.click(screen.getByLabelText("Filter events by type"))
    await user.click(await screen.findByRole("option", { name: "execution-requested" }))
    expect((await screen.findAllByText("50 events loaded")).length).toBeGreaterThan(0)
    expect(listUsageEvents).toHaveBeenLastCalledWith(
      expect.objectContaining({ eventType: "execution-requested", limit: 50 }),
    )

    await user.click(screen.getByRole("button", { name: "Load more events" }))
    expect(await screen.findByText("63 events")).toBeInTheDocument()
    expect(listUsageEvents).toHaveBeenLastCalledWith(
      expect.objectContaining({
        eventType: "execution-requested",
        cursor: "event_req_50",
        limit: 50,
      }),
    )
    const visibleTypes = screen
      .getAllByRole("row")
      .slice(1)
      .map((row) => within(row).getAllByRole("cell")[1]?.textContent)
    expect(visibleTypes).toHaveLength(63)
    expect(new Set(visibleTypes)).toEqual(new Set(["execution-requested"]))
    expect(new Set(visibleTypes)).not.toContain("process-exited")
    const visibleStatuses = screen
      .getAllByRole("row")
      .slice(1)
      .map((row) => within(row).getAllByRole("cell")[2]?.textContent?.trim())
    expect(new Set(visibleStatuses)).toEqual(new Set(["requested"]))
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

  it("preserves loaded event pages, inspection, and scroll across a live refresh tick", async () => {
    vi.useFakeTimers({ shouldAdvanceTime: true })
    const user = userEvent.setup({ advanceTimers: vi.advanceTimersByTime })
    try {
      const seeded: UsageEvent[] = Array.from({ length: 120 }, (_, index) => ({
        ...event,
        id: `event_seed_${index + 1}`,
        sequence: index + 1,
        eventType: "execution-requested",
        status: "requested",
        executionId: `exec_${index + 1}`,
      }))
      const olderEvent = seeded[75]
      const newerEvent: UsageEvent = {
        ...event,
        id: "event_seed_newer",
        sequence: 121,
        eventType: "execution-requested",
        status: "requested",
        executionId: "exec_newer",
      }
      let currentRowsRef = [...seeded]
      const listUsageEvents = vi.fn<ProjectsService["listUsageEvents"]>((query) => {
        const limit = query?.limit ?? 50
        const start = query?.cursor
          ? currentRowsRef.findIndex((row) => row.id === query.cursor) + 1
          : 0
        const items = currentRowsRef.slice(start, start + limit)
        const nextCursor =
          start + limit < currentRowsRef.length ? items[items.length - 1].id : undefined
        return Promise.resolve({ items, nextCursor })
      })
      const getExecution = vi.fn(async (executionId: string) => ({
        execution: {
          ...execution,
          id: executionId,
          executable: `/bin/${executionId}`,
          arguments: [],
          workingDirectory: "C:\\work\\api",
          environmentIds: ["env-1"],
          environmentRevisions: [1],
          credentialReferences: [],
          authorizedVariableCount: 0,
          deliveredVariableCount: 0,
        },
        timeline: [event],
      }))
      render(
        <UsageScreen
          service={makeService({
            listUsageEvents,
            getExecution: getExecution as never,
          })}
          dashboardService={makeDashboardService()}
        />,
      )
      await screen.findByText("/bin/echo")
      await user.click(screen.getByRole("tab", { name: "All activity" }))
      expect((await screen.findAllByText("50 events loaded")).length).toBeGreaterThan(0)

      // Load page two so the older row under inspection is beyond page one.
      await user.click(screen.getByRole("button", { name: "Load more events" }))
      expect(await screen.findAllByText("100 events loaded")).toBeTruthy()
      const eventRowCount = () =>
        screen
          .getAllByRole("row")
          .filter((row) => within(row).queryByRole("button", { name: /Open execution details for event/ }))
          .length
      await waitFor(() => expect(eventRowCount()).toBe(100))

      // Inspect an older row and move the page scroller to its context.
      const olderRow = screen
        .getAllByRole("row")
        .find((row) =>
          within(row)
            .queryAllByRole("button")
            .some((button) => button.textContent?.includes(olderEvent.executionId ?? "")),
        )
      expect(olderRow).toBeTruthy()
      const inspectButton = within(olderRow!).getByRole("button", {
        name: "Open execution details for event execution-requested",
      })
      const scroller = inspectButton.closest(".overflow-y-auto") as HTMLElement | null
      expect(scroller).not.toBeNull()
      let storedScrollTop = 0
      let storedScrollHeight = 1000
      Object.defineProperty(scroller!, "scrollHeight", {
        configurable: true,
        get: () => storedScrollHeight,
      })
      Object.defineProperty(scroller!, "scrollTop", {
        configurable: true,
        get: () => storedScrollTop,
        set: (next: number) => {
          storedScrollTop = next
        },
      })
      scroller!.scrollTop = 400
      fireEvent.scroll(scroller!)
      await user.click(inspectButton)
      expect(await screen.findByText("Execution context")).toBeInTheDocument()
      expect(getExecution).toHaveBeenCalledWith(olderEvent.executionId)
      const callsAfterInspection = listUsageEvents.mock.calls.length

      // A fresh record lands, then the 15-second live tick fires with the
      // detail sheet still open on the older row.
      currentRowsRef = [newerEvent, ...seeded]
      await act(async () => {
        vi.advanceTimersByTime(15_000)
      })
      // The open sheet survived the tick; close it to inspect the merged
      // rows behind it.
      expect(screen.getByText("Execution context")).toBeInTheDocument()
      await user.click(screen.getAllByRole("button", { name: "Close" }).at(-1)!)

      // Both loaded pages survive and the fresher row merges at the head.
      // Settle the merged render before counting rows.
      await waitFor(() => expect(eventRowCount()).toBe(101))
      expect(screen.queryByRole("button", { name: "Load more events" })).toBeInTheDocument()
      const eventRows = screen
        .getAllByRole("row")
        .filter((row) => within(row).queryByRole("button", { name: /Open execution details for event/ }))
      const visibleIds = eventRows.map((row) => within(row).getByRole("button").textContent)
      expect(visibleIds).toContain(olderEvent.executionId)
      expect(visibleIds[0]).toContain(newerEvent.executionId)
      // The scroller keeps the older row at the same offset: the inserted
      // row's height (the scrollHeight delta) shifts scrollTop equally.
      expect(storedScrollTop).toBe(400 + Math.max(0, storedScrollHeight - 1000))

      // Pause stops automatic reads entirely, even past another tick.
      await user.click(screen.getByRole("button", { name: /Pause/ }))
      const callsWhilePaused = listUsageEvents.mock.calls.length
      expect(callsWhilePaused).toBeGreaterThan(callsAfterInspection)
      await act(async () => {
        vi.advanceTimersByTime(15_000)
      })
      expect(listUsageEvents.mock.calls.length).toBe(callsWhilePaused)
    } finally {
      vi.useRealTimers()
    }
  })

  it("narrows All activity to the selected interval and restores the range on clear", async () => {
    const user = userEvent.setup()
    // Two day buckets inside the default last-7-days period: today and
    // yesterday at UTC midnight, matching the engine's bucket starts.
    const dayMs = 24 * 60 * 60 * 1000
    const todayStart = new Date(Date.now())
    todayStart.setUTCHours(0, 0, 0, 0)
    const jan1Start = new Date(todayStart.getTime() - dayMs).toISOString()
    const jan2Start = todayStart.toISOString()
    const jan1Execution: UsageExecution = {
      ...execution,
      id: "exec_jan1",
      executable: "/bin/jan1-run",
      requestedAt: new Date(Date.parse(jan1Start) + 10 * 60 * 60 * 1000).toISOString(),
    }
    const jan2Execution: UsageExecution = {
      ...execution,
      id: "exec_jan2",
      executable: "/bin/jan2-run",
      requestedAt: new Date(Date.parse(jan2Start) + 10 * 60 * 60 * 1000).toISOString(),
    }
    const jan1Event: UsageEvent = {
      ...event,
      id: "event_jan1",
      sequence: 1,
      timestamp: jan1Execution.requestedAt,
      executionId: "exec_jan1",
    }
    const jan2Event: UsageEvent = {
      ...event,
      id: "event_jan2",
      sequence: 2,
      timestamp: new Date(Date.now()).toISOString(),
      executionId: "exec_jan2",
    }
    const intervalDashboard: ProjectsDashboard = {
      ...projFixture,
      range: { since: jan1Start, until: jan2Start, bucket: "day" },
      outcomeSeries: {
        buckets: [
          {
            start: jan1Start,
            label: "01-01",
            completed: 1,
            failed: 0,
            denied: 0,
            cancelled: 0,
            timedOut: 0,
            interrupted: 0,
            terminated: 0,
            active: 0,
            other: 0,
          },
          {
            start: jan2Start,
            label: "01-02",
            completed: 1,
            failed: 0,
            denied: 0,
            cancelled: 0,
            timedOut: 0,
            interrupted: 0,
            terminated: 0,
            active: 0,
            other: 0,
          },
        ],
      },
    }
    const listExecutionPage = vi.fn<ProjectsService["listExecutionPage"]>(async () =>
      executionPage([jan2Execution, jan1Execution]),
    )
    const listUsageEvents = vi.fn<ProjectsService["listUsageEvents"]>((query) => {
      // Emulate the engine listing: exact since/until bounds, then paging.
      const since = query?.since ? Date.parse(query.since) : Number.NEGATIVE_INFINITY
      const until = query?.until ? Date.parse(query.until) : Number.POSITIVE_INFINITY
      const rows = [jan2Event, jan1Event].filter((row) => {
        const at = Date.parse(row.timestamp)
        return at >= since && at <= until
      })
      const limit = query?.limit ?? 50
      const start = query?.cursor ? rows.findIndex((row) => row.id === query.cursor) + 1 : 0
      const items = rows.slice(start, start + limit)
      const nextCursor = start + limit < rows.length ? items[items.length - 1].id : undefined
      return Promise.resolve({ items, nextCursor })
    })
    render(
      <UsageScreen
        service={makeService({ listExecutionPage, listUsageEvents })}
        dashboardService={makeDashboardService({
          projectsDashboard: vi.fn(async () => intervalDashboard),
        })}
      />,
    )
    await screen.findByText("/bin/jan2-run")
    expect(screen.getByText("/bin/jan1-run")).toBeInTheDocument()

    // Pause polling so the two-bucket fixture stays fixed.
    await user.click(screen.getByRole("button", { name: /Pause/ }))

    // Select the Jan 1 interval through the keyboard-accessible selector.
    // The option shows the bucket start in the reader's local zone (the
    // engine label "01-01" is UTC text), so derive the expectation from
    // the same formatter the rows use; on a host east of UTC the tick
    // may even fall on the previous local day.
    const jan1Label = formatBucketLabel(jan1Start, "01-01")
    await user.click(screen.getByLabelText("Inspect interval"))
    await user.click(await screen.findByRole("option", { name: jan1Label }))
    expect(await screen.findByText(new RegExp(`Explorer narrowed to ${jan1Label.replace(":", "\\:")}`))).toBeInTheDocument()
    expect(screen.queryByText("/bin/jan2-run")).not.toBeInTheDocument()
    expect(screen.getByText("/bin/jan1-run")).toBeInTheDocument()

    // All activity agrees with the chip: only the Jan 1 event is listed,
    // and the query carried the interval bounds.
    await user.click(screen.getByRole("tab", { name: "All activity" }))
    expect((await screen.findAllByText("1 events")).length).toBeGreaterThan(0)
    expect(listUsageEvents).toHaveBeenLastCalledWith(
      expect.objectContaining({
        since: jan1Start,
        until: new Date(Date.parse(jan1Start) + dayMs - 1).toISOString(),
        limit: 50,
      }),
    )
    const eventRows = screen
      .getAllByRole("row")
      .filter((row) => within(row).queryByRole("button", { name: /Open execution details for event/ }))
    expect(eventRows).toHaveLength(1)
    expect(within(eventRows[0]).getByText(formatTimestamp(jan1Event.timestamp))).toBeInTheDocument()
    expect(within(eventRows[0]).queryByText(formatTimestamp(jan2Event.timestamp))).not.toBeInTheDocument()
    expect(screen.getByText(`Interval: ${jan1Label}`)).toBeInTheDocument()

    // Clearing the interval restores the original period range for both
    // the executions rows and the All activity query.
    await user.click(screen.getByRole("button", { name: `Remove filter Interval: ${jan1Label}` }))
    expect((await screen.findAllByText("2 events")).length).toBeGreaterThan(0)
    expect(screen.queryByText(`Interval: ${jan1Label}`)).not.toBeInTheDocument()
    expect(listUsageEvents).toHaveBeenLastCalledWith(
      expect.not.objectContaining({
        since: jan1Start,
        until: new Date(Date.parse(jan1Start) + dayMs - 1).toISOString(),
      }),
    )
    const restoredRows = screen
      .getAllByRole("row")
      .filter((row) => within(row).queryByRole("button", { name: /Open execution details for event/ }))
    expect(restoredRows).toHaveLength(2)
    await user.click(screen.getByRole("tab", { name: "Executions" }))
    expect(await screen.findByText("/bin/jan2-run")).toBeInTheDocument()
    expect(screen.getByText("/bin/jan1-run")).toBeInTheDocument()
  })

  // Regression: with Today frozen partway through its final hour bucket,
  // selecting that bucket must not surface events recorded after the
  // frozen period end — neither in the first page nor on Load more — and
  // switching period must clear the selection. The dashboard fixture
  // stands in for the frozen period: range "today" at a fixed now yields
  // an hour bucket from local midnight; the screen's own period request
  // is what the interval must intersect.
  it("intersects the final Today interval with the frozen period end, first page and load-more", async () => {
    const user = userEvent.setup()
    vi.useFakeTimers({ shouldAdvanceTime: true })
    try {
      // Freeze "now" at 07:30 local inside the 07:00 hour bucket.
      const frozen = new Date()
      frozen.setHours(7, 30, 0, 0)
      const bucketStart = new Date(frozen)
      bucketStart.setMinutes(0, 0, 0)
      const bucketStartIso = bucketStart.toISOString()
      const periodEndIso = frozen.toISOString()
      const beforePause = new Date(frozen.getTime() - 20 * 60_000)
      const afterPause = new Date(frozen.getTime() + 52 * 60_000) // 08:22, same bucket

      const mkEvent = (id: string, sequence: number, at: Date): UsageEvent => ({
        ...event,
        id,
        sequence,
        executionId: `exec_${id}`,
        timestamp: at.toISOString(),
      })
      // Newest-first, as the engine returns them. Enough rows to force a
      // second page inside the bucket so the load-more path is exercised.
      const preRows = Array.from({ length: 55 }, (_, index) =>
        mkEvent(
          `pre_${index}`,
          100 - index,
          new Date(beforePause.getTime() - index * 1000),
        ),
      )
      const lateEvent = mkEvent("late_after_pause", 200, afterPause)
      const allRows = [lateEvent, ...preRows]

      const intervalDashboard: ProjectsDashboard = {
        ...projFixture,
        range: { since: bucketStartIso, until: periodEndIso, bucket: "hour" },
        outcomeSeries: {
          buckets: [
            {
              start: bucketStartIso,
              label: "07:00",
              completed: 55,
              failed: 0,
              denied: 0,
              cancelled: 0,
              timedOut: 0,
              interrupted: 0,
              terminated: 0,
              active: 0,
              other: 0,
            },
          ],
        },
      }
      const listUsageEvents = vi.fn<ProjectsService["listUsageEvents"]>((query) => {
        // Emulate the engine listing: exact since/until bounds, then paging.
        const since = query?.since ? Date.parse(query.since) : Number.NEGATIVE_INFINITY
        const until = query?.until ? Date.parse(query.until) : Number.POSITIVE_INFINITY
        const rows = allRows.filter((row) => {
          const at = Date.parse(row.timestamp)
          return at >= since && at <= until
        })
        const limit = query?.limit ?? 50
        const start = query?.cursor ? rows.findIndex((row) => row.id === query.cursor) + 1 : 0
        const items = rows.slice(start, start + limit)
        const nextCursor = start + limit < rows.length ? items[items.length - 1].id : undefined
        return Promise.resolve({ items, nextCursor })
      })

      vi.setSystemTime(frozen)
      render(
        <UsageScreen
          service={makeService({ listUsageEvents })}
          dashboardService={makeDashboardService({
            projectsDashboard: vi.fn(async () => intervalDashboard),
          })}
        />,
      )
      // Land on Today with the clock frozen at 07:30.
      await user.click(screen.getByLabelText("Dashboard period"))
      await user.click(await screen.findByRole("option", { name: "Today" }))
      expect(screen.queryByText(/Explorer narrowed/)).not.toBeInTheDocument()
      await screen.findByLabelText("Inspect interval")

      // Pause: the applied period (and its until) stops advancing.
      await user.click(screen.getByRole("button", { name: /Pause/ }))

      // Unfiltered All activity honors the frozen period: no late event.
      // The clock drifts slightly under fake timers, so capture the
      // applied period end from the actual query instead of assuming it.
      await user.click(screen.getByRole("tab", { name: "All activity" }))
      expect((await screen.findAllByText("50 events loaded")).length).toBeGreaterThan(0)
      expect(listUsageEvents).toHaveBeenLastCalledWith(
        expect.objectContaining({ since: expect.any(String), until: expect.any(String) }),
      )
      const appliedUntil = listUsageEvents.mock.calls.at(-1)?.[0]?.until
      expect(appliedUntil).toBeTruthy()
      expect(Date.parse(appliedUntil as string)).toBeLessThan(Date.parse(afterPause.toISOString()))
      expect(screen.queryByText(formatTimestamp(afterPause.toISOString()))).not.toBeInTheDocument()

      // Narrow to the final (current) hour bucket. The query must end at
      // the frozen period end, not the bucket end, on the first page…
      // The option names the bucket in local zone (date + clock), so it
      // matches the row timestamps beside it rather than the engine's
      // UTC "07:00" label.
      const bucketLabel = formatBucketLabel(bucketStartIso, "07:00")
      await user.click(screen.getByLabelText("Inspect interval"))
      await user.click(await screen.findByRole("option", { name: bucketLabel }))
      expect(
        await screen.findByText(new RegExp(`Explorer narrowed to ${bucketLabel.replace(":", "\\:")}`)),
      ).toBeInTheDocument()
      expect(screen.getByText(`Interval: ${bucketLabel}`)).toBeInTheDocument()
      await waitFor(() =>
        expect(listUsageEvents).toHaveBeenLastCalledWith(
          expect.objectContaining({
            since: bucketStartIso,
            until: appliedUntil,
            limit: 50,
          }),
        ),
      )
      expect((await screen.findAllByText("50 events loaded")).length).toBeGreaterThan(0)
      expect(screen.queryByText(formatTimestamp(afterPause.toISOString()))).not.toBeInTheDocument()

      // …and on the paginated load-more, which shares the same bounds.
      await user.click(screen.getByRole("button", { name: "Load more events" }))
      expect((await screen.findAllByText(/loaded/)).some((el) => /55/.test(el.textContent ?? ""))).toBe(true)
      expect(listUsageEvents).toHaveBeenLastCalledWith(
        expect.objectContaining({ since: bucketStartIso, until: appliedUntil, cursor: "pre_49" }),
      )
      expect(screen.queryByText(formatTimestamp(afterPause.toISOString()))).not.toBeInTheDocument()
      const eventRows = screen
        .getAllByRole("row")
        .filter((row) => within(row).queryByRole("button", { name: /Open execution details for event/ }))
      expect(eventRows).toHaveLength(55)

      // Switching period clears the now-invalid interval selection: the
      // chip disappears and the query falls back to the new period bounds.
      await user.click(screen.getByLabelText("Dashboard period"))
      await user.click(await screen.findByRole("option", { name: "Last 24 hours" }))
      await waitFor(() => expect(screen.queryByText(`Interval: ${bucketLabel}`)).not.toBeInTheDocument())
      expect(screen.queryByText(/Explorer narrowed/)).not.toBeInTheDocument()
      await waitFor(() =>
        expect(listUsageEvents).toHaveBeenLastCalledWith(
          expect.not.objectContaining({ since: bucketStartIso }),
        ),
      )
      // The period has genuinely advanced (unpaused range switch): the
      // later event is now inside the applied period and may appear.
      expect(listUsageEvents.mock.calls.length).toBeGreaterThan(0)
    } finally {
      vi.useRealTimers()
    }
  })
})
