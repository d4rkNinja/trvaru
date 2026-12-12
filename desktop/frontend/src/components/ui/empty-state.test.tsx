import { render, screen } from "@testing-library/react"
import { describe, expect, it } from "vitest"

import { EmptyState } from "./empty-state"

describe("EmptyState", () => {
  it("renders a labelled region with title, description, and action", () => {
    render(
      <EmptyState
        label="Recent activity"
        title="No recent activity"
        description="No credential activity was recorded in this period."
        action={<button type="button">Refresh</button>}
      />,
    )
    expect(
      screen.getByRole("region", { name: "Recent activity" }),
    ).toBeInTheDocument()
    expect(
      screen.getByRole("heading", { name: "No recent activity" }),
    ).toBeInTheDocument()
    expect(
      screen.getByText("No credential activity was recorded in this period."),
    ).toBeInTheDocument()
    expect(screen.getByRole("button", { name: "Refresh" })).toBeInTheDocument()
  })

  it("keeps the icon decorative", () => {
    const { container } = render(
      <EmptyState title="Nothing recorded" description="No records in this period." />,
    )
    const icon = container.querySelector("[aria-hidden='true']")
    expect(icon).not.toBeNull()
  })
})
