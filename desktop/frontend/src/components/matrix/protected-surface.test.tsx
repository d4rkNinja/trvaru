
import { render, screen } from "@testing-library/react"
import { describe, expect, it } from "vitest"

import { ProtectedSurface } from "./protected-surface"

describe("ProtectedSurface", () => {
  it("renders content above a decorative backdrop", () => {
    const { container } = render(
      <ProtectedSurface className="mx-auto max-w-md">
        <h1>Unlock vault</h1>
      </ProtectedSurface>,
    )
    expect(
      screen.getByRole("heading", { name: "Unlock vault" }),
    ).toBeInTheDocument()
    const backdrop = container.querySelector("[aria-hidden='true']")
    expect(backdrop).not.toBeNull()
    expect(container.firstElementChild?.className).toContain("mx-auto")
  })
})
