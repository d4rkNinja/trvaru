import { render, screen } from "@testing-library/react"
import { describe, expect, it } from "vitest"

import { SecurityStatus, type SecurityStatusKind } from "./security-status"

const EXPECTED: Record<SecurityStatusKind, string> = {
  allowed: "Allowed",
  denied: "Denied",
  warning: "Warning",
  error: "Error",
  locked: "Locked",
  expired: "Expired",
  active: "Active",
}

describe("SecurityStatus", () => {
  it.each(Object.entries(EXPECTED))("renders the %s label for kind %s", (kind, label) => {
    render(<SecurityStatus status={kind as SecurityStatusKind} />)
    expect(screen.getByText(label)).toBeInTheDocument()
  })

  it("renders a custom label instead of the default word", () => {
    render(<SecurityStatus status="warning" label="Expiring soon" />)
    expect(screen.getByText("Expiring soon")).toBeInTheDocument()
    expect(screen.queryByText("Warning")).not.toBeInTheDocument()
  })

  it("decorative icon is hidden from assistive technology", () => {
    const { container } = render(<SecurityStatus status="denied" />)
    const svg = container.querySelector("svg")
    expect(svg).not.toBeNull()
    expect(svg?.getAttribute("aria-hidden")).toBe("true")
  })

  it("every kind pairs text with a distinct semantic class, never color alone", () => {
    const classes = new Set<string>()
    for (const kind of Object.keys(EXPECTED) as SecurityStatusKind[]) {
      const { container, unmount } = render(<SecurityStatus status={kind} />)
      const span = container.querySelector("span")
      const statusClass = [...(span?.className.split(" ") ?? [])].find((c) =>
        c.startsWith("text-status-"),
      )
      expect(statusClass, kind).toBeTruthy()
      classes.add(statusClass ?? "")
      // Text label is always present regardless of color styling.
      expect(container.textContent).toContain(EXPECTED[kind])
      unmount()
    }
    expect(classes.size).toBe(Object.keys(EXPECTED).length)
  })
})
