import { render, screen } from "@testing-library/react"
import userEvent from "@testing-library/user-event"
import { describe, expect, it, vi } from "vitest"
import { ProjectsInventory } from "./ProjectsInventory"
import type { ProjectSummary } from "@/features/projects/service"

const NOW = "2026-01-01T00:00:00.000Z"

function project(id: string, name: string, extra: Partial<ProjectSummary> = {}): ProjectSummary {
  return {
    id,
    vaultId: "vault_1",
    name,
    environmentCount: 2,
    variableCount: 3,
    revision: 1,
    createdAt: NOW,
    updatedAt: NOW,
    ...extra,
  }
}

describe("ProjectsInventory list interactions", () => {
  it("shows the empty state with a single create action", async () => {
    const user = userEvent.setup()
    const onCreate = vi.fn()
    render(
      <ProjectsInventory
        projects={[]}
        loading={false}
        onOpenProject={vi.fn()}
        onCreate={onCreate}
      />,
    )
    expect(screen.getByText("No projects yet")).toBeInTheDocument()
    await user.click(screen.getByRole("button", { name: "Create project" }))
    expect(onCreate).toHaveBeenCalledTimes(1)
  })

  it("uses one fixed row height with name/state first and truncated long names", () => {
    const longName = "Checkout fulfillment and reconciliation pipeline for regional storefronts"
    const onOpenProject = vi.fn()
    render(
      <ProjectsInventory
        projects={[project("proj_1", longName, { description: "Nightly reconciliation" })]}
        loading={false}
        onOpenProject={onOpenProject}
        onCreate={vi.fn()}
      />,
    )
    const name = screen.getByText(longName)
    const row = name.closest("tr")
    if (!row) throw new Error("project name is not inside a table row")
    // Fixed rhythm: one density row plus the hairline border, uniform at
    // every width (the header shares the same rhythm).
    expect(row.className).toContain("h-(--density-row)")
    // Name first with full text available; description on the second line.
    expect(name).toHaveClass("truncate")
    expect(name).toHaveAttribute("title", longName)
    const description = screen.getByText("Nightly reconciliation")
    expect(description).toHaveClass("truncate")
  })

  it("falls back to recorded counts when a project has no description", () => {
    render(
      <ProjectsInventory
        projects={[project("proj_1", "API service")]}
        loading={false}
        onOpenProject={vi.fn()}
        onCreate={vi.fn()}
      />,
    )
    expect(screen.getByText("2 environments · 3 variables")).toBeInTheDocument()
  })

  it("opens the project from its row action", async () => {
    const user = userEvent.setup()
    const onOpenProject = vi.fn()
    render(
      <ProjectsInventory
        projects={[project("proj_1", "API service")]}
        loading={false}
        onOpenProject={onOpenProject}
        onCreate={vi.fn()}
      />,
    )
    await user.click(screen.getByRole("button", { name: "Open" }))
    expect(onOpenProject).toHaveBeenCalledWith("API service")
  })
})
