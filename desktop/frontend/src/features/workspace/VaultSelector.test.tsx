import { render, screen, within } from "@testing-library/react"
import userEvent from "@testing-library/user-event"
import { describe, expect, it, vi } from "vitest"

import { VaultSelector } from "./VaultSelector"
import type { VaultSummary } from "@/features/credentials/contracts"

function vault(id: string): VaultSummary {
  return { id, databaseId: "db_preview", createdAt: "2026-12-06T09:00:00Z" }
}

const TWO_VAULTS = [vault("vault_primary"), vault("vault_secondary")]
const NAMES = { vault_primary: "Primary QA", vault_secondary: "Secondary QA" }

async function openSwitcher(user: ReturnType<typeof userEvent.setup>) {
  render(
    <VaultSelector
      vaults={TWO_VAULTS}
      activeVaultId="vault_primary"
      vaultNames={NAMES}
      onRequestSwitch={vi.fn()}
    />,
  )
  await user.click(screen.getByRole("button", { name: /Open vault switcher/ }))
  return screen.getByRole("dialog")
}

describe("vault switcher search", () => {
  it("matches a case-insensitive partial display name", async () => {
    const user = userEvent.setup()
    const dialog = await openSwitcher(user)

    await user.type(within(dialog).getByLabelText("Search vaults"), "secondary")
    expect(within(dialog).getByText("Secondary QA")).toBeInTheDocument()
    expect(within(dialog).queryByText("Primary QA")).not.toBeInTheDocument()
  })

  it("matches regardless of query case", async () => {
    const user = userEvent.setup()
    const dialog = await openSwitcher(user)

    await user.type(within(dialog).getByLabelText("Search vaults"), "SECONDARY")
    expect(within(dialog).getByText("Secondary QA")).toBeInTheDocument()
  })

  it("clears the search to show both vaults again", async () => {
    const user = userEvent.setup()
    const dialog = await openSwitcher(user)
    const search = within(dialog).getByLabelText("Search vaults")

    await user.type(search, "secondary")
    expect(within(dialog).queryByText("Primary QA")).not.toBeInTheDocument()
    await user.clear(search)
    expect(within(dialog).getByText("Primary QA")).toBeInTheDocument()
    expect(within(dialog).getByText("Secondary QA")).toBeInTheDocument()
  })

  it("shows the empty state only when nothing matches", async () => {
    const user = userEvent.setup()
    const dialog = await openSwitcher(user)

    await user.type(within(dialog).getByLabelText("Search vaults"), "zzz-no-such-vault")
    expect(within(dialog).getByText("No vault found.")).toBeInTheDocument()
  })

  it("selects the filtered row with arrow keys and Enter", async () => {
    const user = userEvent.setup()
    const onRequestSwitch = vi.fn()
    render(
      <VaultSelector
        vaults={TWO_VAULTS}
        activeVaultId="vault_primary"
        vaultNames={NAMES}
        onRequestSwitch={onRequestSwitch}
      />,
    )
    await user.click(screen.getByRole("button", { name: /Open vault switcher/ }))
    const dialog = screen.getByRole("dialog")

    await user.type(within(dialog).getByLabelText("Search vaults"), "secondary")
    await user.keyboard("{ArrowDown}{Enter}")
    expect(onRequestSwitch).toHaveBeenCalledWith("vault_secondary")
  })

  it("renders readable labels and a title without mojibake", async () => {
    const user = userEvent.setup()
    render(
      <VaultSelector
        vaults={TWO_VAULTS}
        activeVaultId="vault_primary"
        vaultNames={NAMES}
        onRequestSwitch={vi.fn()}
      />,
    )
    const trigger = screen.getByRole("button", { name: /Open vault switcher/ })
    expect(trigger.getAttribute("title")).toBe(
      "Vault vault_primary \u2014 unlocked. Switch vault",
    )
    expect(trigger.getAttribute("title")).not.toContain("\u00e2")

    await user.click(trigger)
    const dialog = screen.getByRole("dialog")
    expect(within(dialog).getByPlaceholderText("Search vaults\u2026")).toBeInTheDocument()
  })
})
