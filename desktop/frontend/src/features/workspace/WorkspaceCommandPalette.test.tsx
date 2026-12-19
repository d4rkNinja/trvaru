import { render, screen } from "@testing-library/react"
import userEvent from "@testing-library/user-event"
import { describe, expect, it, vi } from "vitest"

import { WorkspaceCommandPalette } from "./WorkspaceCommandPalette"

describe("WorkspaceCommandPalette", () => {
  it("renders real navigation commands inside the cmdk context", async () => {
    const user = userEvent.setup()
    const onCommand = vi.fn()
    const onOpenChange = vi.fn()
    render(<WorkspaceCommandPalette open onOpenChange={onOpenChange} onCommand={onCommand} />)

    expect(screen.getByLabelText("Command search")).toBeInTheDocument()
    await user.click(screen.getByText("Credentials dashboard"))
    expect(onOpenChange).toHaveBeenCalledWith(false)
    expect(onCommand).toHaveBeenCalledWith("credentials-dashboard")
  })

  it.each(["runtime", "runtime activity", "usage"])(
    "finds Runtime Activity from %s and opens it on Enter",
    async (query) => {
      const user = userEvent.setup()
      const onCommand = vi.fn()
      const onOpenChange = vi.fn()
      render(<WorkspaceCommandPalette open onOpenChange={onOpenChange} onCommand={onCommand} />)

      const input = screen.getByLabelText("Command search")
      await user.click(input)
      await user.type(input, query)

      // One destination only, under its current sidebar label.
      expect(screen.queryByText("No matching command.")).not.toBeInTheDocument()
      const matches = screen.getAllByRole("option", { name: /Runtime Activity/ })
      expect(matches).toHaveLength(1)
      expect(screen.getByText("Runtime Activity")).toBeInTheDocument()

      await user.keyboard("{Enter}")
      expect(onOpenChange).toHaveBeenCalledWith(false)
      expect(onCommand).toHaveBeenCalledTimes(1)
      expect(onCommand).toHaveBeenCalledWith("usage")
    },
  )

  it("exposes a lock action rather than a decorative entry", async () => {
    const user = userEvent.setup()
    const onCommand = vi.fn()
    render(<WorkspaceCommandPalette open onOpenChange={() => {}} onCommand={onCommand} />)

    await user.click(screen.getByText("Lock vault"))
    expect(onCommand).toHaveBeenCalledWith("lock")
  })
})
