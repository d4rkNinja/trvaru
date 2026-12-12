import { render, screen } from "@testing-library/react"
import userEvent from "@testing-library/user-event"
import { describe, expect, it, vi } from "vitest"

import type { EnvironmentSummary } from "../service"
import { EnvironmentTabs, type EnvironmentTabActions } from "./EnvironmentTabs"

const environment: EnvironmentSummary = {
  id: "env_development",
  projectId: "project_1",
  vaultId: "vault_1",
  name: "development",
  variableCount: 2,
  sensitiveCount: 1,
  revision: 0,
  createdAt: "2026-01-01T00:00:00.000Z",
  updatedAt: "2026-01-01T00:00:00.000Z",
  isDefault: false,
}

function actions(): EnvironmentTabActions {
  return {
    onSelect: vi.fn(),
    onCreate: vi.fn(),
    onRename: vi.fn(),
    onClone: vi.fn(),
    onRemove: vi.fn(),
    onSetDefault: vi.fn(),
  }
}

describe("EnvironmentTabs", () => {
  it("opens the environment actions menu without crashing", async () => {
    const user = userEvent.setup()
    const handlers = actions()
    render(
      <EnvironmentTabs
        environments={[environment]}
        activeId={environment.id}
        actions={handlers}
      />,
    )
    await user.click(
      screen.getByRole("button", { name: "Actions for development" }),
    )
    expect(await screen.findByRole("menuitem", { name: /Rename/ })).toBeInTheDocument()
    expect(screen.getByRole("menuitem", { name: /Clone/ })).toBeInTheDocument()
    await user.click(screen.getByRole("menuitem", { name: /Clone/ }))
    expect(handlers.onClone).toHaveBeenCalledWith(environment)
  })
})
