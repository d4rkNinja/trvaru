import { render, screen, within } from "@testing-library/react"
import userEvent from "@testing-library/user-event"
import { describe, expect, it, vi } from "vitest"

import { SessionVaultSwitchDialog } from "./SessionVaultSwitchDialog"

describe("session vault switch dialog", () => {
  it("states that the shell switch re-authenticates without changing the default vault", () => {
    render(
      <SessionVaultSwitchDialog
        open
        vaultName="Work"
        onOpenChange={vi.fn()}
        onConfirm={vi.fn()}
      />,
    )
    const dialog = screen.getByRole("alertdialog")
    expect(within(dialog).getByText("Switch to vault Work?")).toBeInTheDocument()
    expect(within(dialog).getByText(/scopes the next unlock to Work/)).toBeInTheDocument()
    expect(within(dialog).getByText(/master passphrase/)).toBeInTheDocument()
    expect(
      within(dialog).getByText(/does not change the default vault saved for this profile/),
    ).toBeInTheDocument()
  })

  it("does not switch when the confirmation is dismissed", async () => {
    const user = userEvent.setup()
    const onConfirm = vi.fn()
    const onOpenChange = vi.fn()
    render(
      <SessionVaultSwitchDialog
        open
        vaultName="Work"
        onOpenChange={onOpenChange}
        onConfirm={onConfirm}
      />,
    )
    await user.click(screen.getByRole("button", { name: "Stay in this vault" }))
    expect(onConfirm).not.toHaveBeenCalled()
    // Base UI passes close details as a second argument; only open matters here.
    expect(onOpenChange.mock.calls[0]?.[0]).toBe(false)
  })
})
