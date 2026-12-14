import { fireEvent, render, screen, within } from "@testing-library/react"
import userEvent from "@testing-library/user-event"
import { beforeEach, describe, expect, it, vi } from "vitest"
import type { DashboardService } from "../service"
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
})
