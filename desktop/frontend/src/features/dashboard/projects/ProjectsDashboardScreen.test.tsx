import { fireEvent, render, screen, within } from "@testing-library/react"
import userEvent from "@testing-library/user-event"
import { beforeEach, describe, expect, it, vi } from "vitest"
import type { DashboardService } from "../service"
import { PROJECTS_LAYOUT_KEY } from "../shared"
import { ProjectsDashboardScreen } from "./ProjectsDashboardScreen"
import { projectsDashboard } from "../__fixtures__/dashboard"

function fakeService(
  dashboard: typeof projectsDashboard = projectsDashboard,
): DashboardService {
  return {
    credentialsDashboard: vi.fn(),
    projectsDashboard: vi.fn(async () => dashboard),
  } as unknown as DashboardService
}

describe("ProjectsDashboardScreen", () => {
  beforeEach(() => {
    localStorage.clear()
  })

  it("renders the success denominator and coverage, and deep-links to Usage", async () => {
    const onOpenUsage = vi.fn()
    render(
      <ProjectsDashboardScreen
        service={fakeService()}
        vaultId="vault-1"
        vaultLabel="Work"
        projects={[]}
        onOpenExecution={vi.fn()}
        onOpenUsage={onOpenUsage}
      />,
    )
    expect(await screen.findByText(/Retained 1 of 2,000 usage events/)).toBeInTheDocument()
    const buttons = await screen.findAllByRole("button", { name: /Open in Usage/i })
    expect(buttons.length).toBeGreaterThan(0)
    fireEvent.click(buttons[0])
    expect(onOpenUsage).toHaveBeenCalled()
  })

  it("shows onboarding guidance instead of zero charts when no projects exist", async () => {
    const onOpenInventory = vi.fn()
    const empty = {
      ...projectsDashboard,
      overview: { ...projectsDashboard.overview, totalProjects: 0 },
    }
    render(
      <ProjectsDashboardScreen
        service={fakeService(empty)}
        vaultId="vault-1"
        projects={[]}
        onOpenExecution={vi.fn()}
        onOpenInventory={onOpenInventory}
      />,
    )
    const create = await screen.findByRole("button", { name: /Create first project/i })
    fireEvent.click(create)
    expect(onOpenInventory).toHaveBeenCalledTimes(1)
  })

  it("keeps the full project table available and adds one hidden detail row per project", async () => {
    render(
      <ProjectsDashboardScreen
        service={fakeService()}
        vaultId="vault-1"
        projects={[]}
        onOpenExecution={vi.fn()}
      />,
    )
    const toggle = await screen.findByRole("button", { name: "Show details for Checkout" })
    const table = toggle.closest("table")
    if (!(table instanceof HTMLTableElement)) throw new Error("toggle is not inside the project table")
    for (const header of [
      "Project",
      "Environments",
      "Variables",
      "Linked credentials",
      "Executions",
      "Last execution",
      "Findings",
      "Open",
    ]) {
      expect(within(table).getByRole("columnheader", { name: header })).toBeInTheDocument()
    }
    const details = document.getElementById(toggle.getAttribute("aria-controls") ?? "")
    expect(details).toHaveAttribute("hidden")
    expect(toggle).toHaveAttribute("aria-expanded", "false")
  })

  it("opens secondary project metrics from the row toggle", async () => {
    const user = userEvent.setup()
    const onOpenProject = vi.fn()
    render(
      <ProjectsDashboardScreen
        service={fakeService()}
        vaultId="vault-1"
        projects={[]}
        onOpenExecution={vi.fn()}
        onOpenProject={onOpenProject}
      />,
    )
    const toggle = await screen.findByRole("button", { name: "Show details for Checkout" })
    const details = document.getElementById(toggle.getAttribute("aria-controls") ?? "")
    if (!(details instanceof HTMLTableRowElement)) throw new Error("detail row missing")

    await user.click(toggle)
    expect(toggle).toHaveAttribute("aria-expanded", "true")
    expect(details).not.toHaveAttribute("hidden")
    expect(within(details).getByText("Linked credentials")).toBeInTheDocument()
    expect(within(details).getByText("Executions")).toBeInTheDocument()
    expect(within(details).getByText("Findings")).toBeInTheDocument()

    await user.click(within(details).getByRole("button", { name: "Open project" }))
    expect(onOpenProject).toHaveBeenCalledWith("Checkout")
  })

  it("toggles project details from the keyboard", async () => {
    const user = userEvent.setup()
    render(
      <ProjectsDashboardScreen
        service={fakeService()}
        vaultId="vault-1"
        projects={[]}
        onOpenExecution={vi.fn()}
      />,
    )
    const toggle = await screen.findByRole("button", { name: "Show details for Checkout" })
    toggle.focus()
    await user.keyboard("{Enter}")
    expect(toggle).toHaveAttribute("aria-expanded", "true")
    await user.keyboard(" ")
    expect(toggle).toHaveAttribute("aria-expanded", "false")
  })

  it("truncates a long project name while keeping the full accessible label", async () => {
    const longName = "Checkout fulfillment and reconciliation pipeline"
    const dashboard = {
      ...projectsDashboard,
      configurations: [{ ...projectsDashboard.configurations[0], name: longName }],
    }
    render(
      <ProjectsDashboardScreen
        service={fakeService(dashboard)}
        vaultId="vault-1"
        projects={[]}
        onOpenExecution={vi.fn()}
      />,
    )
    const toggle = await screen.findByRole("button", { name: `Show details for ${longName}` })
    const name = screen.getByText(longName)
    expect(name).toHaveClass("truncate", "max-w-44")
    expect(name).toHaveAttribute("title", longName)
    expect(toggle).toHaveAccessibleName(`Show details for ${longName}`)
  })

  it("ranks slowest projects by timed-run averages and excludes untimed-only projects", async () => {
    const dashboard = {
      ...projectsDashboard,
      duration: {
        ...projectsDashboard.duration,
        recorded: 2,
        averageMs: 6000,
        medianMs: 6000,
        p95Ms: 8000,
        longestMs: 8000,
      },
      projects: [
        {
          projectId: "proj-b",
          name: "Project B",
          executions: 1,
          deliveries: 1,
          denied: 0,
          durationMs: 4000,
          timedExecutions: 1,
          lastRecordedAt: projectsDashboard.projects[0].lastRecordedAt,
        },
        {
          projectId: "proj-a",
          name: "Project A",
          executions: 4,
          deliveries: 1,
          denied: 3,
          durationMs: 8000,
          timedExecutions: 1,
          lastRecordedAt: projectsDashboard.projects[0].lastRecordedAt,
        },
        {
          projectId: "proj-c",
          name: "Project C",
          executions: 2,
          deliveries: 0,
          denied: 2,
          durationMs: 0,
          timedExecutions: 0,
          lastRecordedAt: projectsDashboard.projects[0].lastRecordedAt,
        },
      ],
    }
    const stored = JSON.parse(localStorage.getItem(PROJECTS_LAYOUT_KEY) ?? "{}") as {
      hidden?: string[]
      order?: string[]
    }
    localStorage.setItem(
      PROJECTS_LAYOUT_KEY,
      JSON.stringify({ ...stored, hidden: (stored.hidden ?? []).filter((id) => id !== "duration") }),
    )
    render(
      <ProjectsDashboardScreen
        service={fakeService(dashboard)}
        vaultId="vault-1"
        projects={[]}
        onOpenExecution={vi.fn()}
      />,
    )
    expect(await screen.findByText(/Slowest projects/)).toBeInTheDocument()
    // A counts only its one timed run: avg 8s · 1 timed runs, ranked first.
    // Dividing by all 4 executions would show 2s and rank A below B.
    const slowest = screen.getByText(/Slowest projects/).closest("div")
    expect(slowest).not.toBeNull()
    const items = within(slowest!).getAllByRole("listitem")
    expect(items).toHaveLength(2)
    expect(items[0]).toHaveTextContent("Project A")
    expect(items[0]).toHaveTextContent(/avg\s+8\.0\s*s\s*·\s*1 timed runs/)
    expect(items[1]).toHaveTextContent("Project B")
    expect(items[1]).toHaveTextContent(/avg\s+4\.0\s*s\s*·\s*1 timed runs/)
    // C has no duration samples, so it never enters the ranking.
    expect(items.map((item) => item.textContent)).not.toContain("Project C")
    expect(slowest!.textContent).not.toContain("Project C")
  })

  it("renders outcome and success shares as animated distribution bars", async () => {
    const dashboard = {
      ...projectsDashboard,
      outcomes: [
        { id: "completed", label: "Completed", count: 7, active: false },
        { id: "failed", label: "Failed", count: 2, active: false },
        { id: "denied", label: "Denied", count: 1, active: false },
      ],
      overview: {
        ...projectsDashboard.overview,
        successfulExecutions: 7,
        failedExecutions: 3,
        finishedExecutions: 10,
        successRate: 0.7,
      },
    }
    // Success rate is hidden by default; unhide it so its bar renders.
    const stored = JSON.parse(localStorage.getItem(PROJECTS_LAYOUT_KEY) ?? "{}") as {
      hidden?: string[]
      order?: string[]
    }
    localStorage.setItem(
      PROJECTS_LAYOUT_KEY,
      JSON.stringify({ ...stored, hidden: (stored.hidden ?? []).filter((id) => id !== "success-rate") }),
    )
    render(
      <ProjectsDashboardScreen
        service={fakeService(dashboard)}
        vaultId="vault-1"
        projects={[]}
        onOpenExecution={vi.fn()}
      />,
    )
    // Outcomes widget: one strip, shares of the 10 recorded executions.
    const outcomes = await screen.findByRole("img", { name: /Distribution of execution outcomes/ })
    expect(outcomes.getAttribute("aria-label")).toContain("Completed: 7 (70%)")
    expect(outcomes.getAttribute("aria-label")).toContain("Denied: 1 (10%)")
    // Success-rate widget: shares divide the finished total, not the row sum.
    const success = await screen.findByRole("img", { name: /Success rate: 70%/ })
    expect(success.getAttribute("aria-label")).toContain("Successful: 7 (70%)")
    expect(success.getAttribute("aria-label")).toContain("Not successful: 3 (30%)")
  })
})
