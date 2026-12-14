import { render, screen } from "@testing-library/react"
import { describe, expect, it } from "vitest"

import { DistributionBar } from "./DistributionBar"

const rows = [
  { id: "organic", label: "Organic search", count: 42 },
  { id: "direct", label: "Direct", count: 25 },
  { id: "paid", label: "Paid search", count: 19 },
  { id: "social", label: "Social", count: 10 },
  { id: "referral", label: "Referral", count: 3 },
  { id: "other", label: "Other", count: 1 },
]

describe("DistributionBar", () => {
  it("renders one total with per-segment shares from engine counts", () => {
    render(
      <DistributionBar
        rows={rows}
        colors={{ organic: "var(--chart-1)", direct: "var(--chart-2)" }}
        unit="sessions"
        ariaLabel="Traffic by source"
      />,
    )
    expect(screen.getByText("Total")).toBeInTheDocument()
    expect(screen.getByText("100")).toBeInTheDocument()
    // Exact shares per row: 42 + 25 + 19 + 10 + 3 + 1 = 100.
    expect(screen.getByRole("img", { name: /Traffic by source/ }).getAttribute("aria-label")).toContain(
      "Organic search: 42 (42%)",
    )
    expect(screen.getByRole("img", { name: /Traffic by source/ }).getAttribute("aria-label")).toContain(
      "Other: 1 (1.0%)",
    )
    const legend = screen.getByText("Organic search", { selector: "li span" })
    expect(legend).toBeInTheDocument()
    expect(legend.parentElement?.textContent).toContain("42%")
  })

  it("groups categories past the cap into one Other segment", () => {
    render(
      <DistributionBar rows={rows} unit="sessions" maxSegments={3} ariaLabel="Traffic by source" />,
    )
    const label = screen.getByRole("img", { name: /Traffic by source/ }).getAttribute("aria-label") ?? ""
    expect(label).toContain("Other (3): 14 (14%)")
    expect(screen.getByText("The smallest categories are grouped as Other.")).toBeInTheDocument()
  })

  it("shows an honest empty state instead of a zero bar", () => {
    render(<DistributionBar rows={[]} unit="sessions" ariaLabel="Traffic by source" />)
    expect(screen.getByText("Nothing recorded")).toBeInTheDocument()
    expect(screen.queryByRole("img")).not.toBeInTheDocument()
  })

  it("shares divide the stated total, not the row sum", () => {
    render(
      <DistributionBar
        rows={[{ id: "successful", label: "Successful", count: 3 }]}
        total={4}
        unit="finished"
        ariaLabel="Success rate"
      />,
    )
    // 3 of 4 finished: the legend states the honest 75%, not 100%.
    expect(screen.getByRole("img", { name: /Success rate/ }).getAttribute("aria-label")).toContain(
      "Successful: 3 (75%)",
    )
    expect(screen.getByText("4")).toBeInTheDocument()
  })
})
