import { fireEvent, render, screen } from "@testing-library/react"
import { describe, expect, it, vi } from "vitest"

import { DashboardRangeFilter } from "./DashboardFilters"

const baseProps = {
  preset: "custom" as const,
  onPresetChange: () => {},
}

describe("DashboardRangeFilter custom range validation", () => {
  it("rejects a custom range longer than 90 days without applying it", () => {
    const onCustomChange = vi.fn()
    render(
      <DashboardRangeFilter
        {...baseProps}
        custom={{ since: "2026-01-01", until: "2026-06-01" }}
        onCustomChange={onCustomChange}
      />,
    )

    expect(screen.getByRole("alert")).toHaveTextContent("90 days or less")
    const apply = screen.getByRole("button", { name: "Apply" })
    expect(apply).toBeDisabled()

    fireEvent.click(apply)
    expect(onCustomChange).not.toHaveBeenCalled()
  })

  it("applies a custom range within the 90 day bound", () => {
    const onCustomChange = vi.fn()
    render(
      <DashboardRangeFilter
        {...baseProps}
        custom={{ since: "2026-03-01", until: "2026-03-10" }}
        onCustomChange={onCustomChange}
      />,
    )

    expect(screen.queryByRole("alert")).not.toBeInTheDocument()
    const apply = screen.getByRole("button", { name: "Apply" })
    expect(apply).toBeEnabled()

    fireEvent.click(apply)
    expect(onCustomChange).toHaveBeenCalledWith({ since: "2026-03-01", until: "2026-03-10" })
  })
})
