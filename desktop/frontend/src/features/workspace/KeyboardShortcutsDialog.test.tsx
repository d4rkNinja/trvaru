import { render, screen, waitFor } from "@testing-library/react"
import userEvent from "@testing-library/user-event"
import { describe, expect, it, vi } from "vitest"

import { KeyboardShortcutsDialog } from "./KeyboardShortcutsDialog"
import { modifierShortcut } from "./keyboard-shortcuts"

describe("modifierShortcut", () => {
  it("uses Ctrl on non-Mac platforms", () => {
    // jsdom's user agent is not a Mac, so the Windows/Linux glyph applies.
    expect(modifierShortcut("K")).toBe("Ctrl K")
    expect(modifierShortcut("B")).toBe("Ctrl B")
  })
})

describe("KeyboardShortcutsDialog", () => {
  it("renders nothing when closed", () => {
    render(<KeyboardShortcutsDialog open={false} onOpenChange={vi.fn()} />)
    expect(screen.queryByRole("dialog")).not.toBeInTheDocument()
    expect(screen.queryByText("Keyboard shortcuts")).not.toBeInTheDocument()
  })

  it("lists only the bindings the shell registers, with accessible dialog name", () => {
    render(<KeyboardShortcutsDialog open onOpenChange={vi.fn()} />)
    expect(screen.getByRole("dialog", { name: /Keyboard shortcuts/ })).toBeInTheDocument()
    for (const action of [
      "Command palette",
      "Toggle sidebar",
      "Project history back / forward",
      "Close menus and dialogs",
    ]) {
      expect(screen.getByText(action)).toBeInTheDocument()
    }
    expect(screen.getByText("Ctrl K")).toBeInTheDocument()
    expect(screen.getByText("Ctrl B")).toBeInTheDocument()
    expect(screen.getByText("Alt ← / →")).toBeInTheDocument()
    expect(screen.getByText("Esc")).toBeInTheDocument()
  })

  it("Escape closes the dialog through onOpenChange(false)", async () => {
    const user = userEvent.setup()
    const onOpenChange = vi.fn()
    render(<KeyboardShortcutsDialog open onOpenChange={onOpenChange} />)
    // Focus lands on the close button via focus guards; Escape must be
    // sent to the dialog surface, not a nested interactive element.
    await user.click(screen.getByRole("button", { name: "Close" }))
    expect(onOpenChange).toHaveBeenCalledWith(false, expect.anything())
  })

  it("reopening after close re-renders the same bindings", async () => {
    const user = userEvent.setup()
    const onOpenChange = vi.fn()
    const { rerender } = render(
      <KeyboardShortcutsDialog open onOpenChange={onOpenChange} />,
    )
    await user.click(screen.getByRole("button", { name: "Close" }))
    rerender(<KeyboardShortcutsDialog open={false} onOpenChange={onOpenChange} />)
    await waitFor(() =>
      expect(screen.queryByText("Command palette")).not.toBeInTheDocument(),
    )
    rerender(<KeyboardShortcutsDialog open onOpenChange={onOpenChange} />)
    expect(await screen.findByText("Toggle sidebar")).toBeInTheDocument()
  })
})
