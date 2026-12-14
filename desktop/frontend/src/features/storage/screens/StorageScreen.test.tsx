import { fireEvent, render, screen, waitFor, within } from "@testing-library/react"
import userEvent from "@testing-library/user-event"
import { beforeAll, describe, expect, it, vi } from "vitest"

import { APPEARANCE_STORAGE_KEY } from "@/features/appearance/config"
import { AppearanceProvider } from "@/features/appearance/provider"
import type { DatabaseStatus, ProfileSummary, StorageService, VaultMetadata } from "../contracts"
import { UpdatesProvider } from "@/features/updates/updates"
import { StorageScreen } from "./StorageScreen"

const NOW = "2026-01-01T00:00:00.000Z"

// jsdom has no layout or scrolling: the section navigator calls
// scrollTo/scrollIntoView and reads getBoundingClientRect. Stub them so the
// navigation click is a harmless no-op instead of a thrown TypeError.
beforeAll(() => {
  Element.prototype.scrollTo = vi.fn()
  Element.prototype.scrollIntoView = vi.fn()
  vi.stubGlobal(
    "ResizeObserver",
    class {
      observe() {}
      unobserve() {}
      disconnect() {}
    },
  )
  vi.stubGlobal("IntersectionObserver", class {
    observe() {}
    unobserve() {}
    disconnect() {}
  })
})

const database: DatabaseStatus = {
  profileId: "default",
  backend: "file",
  databaseId: "db-1",
  defaultVaultId: "vault_1",
  storageLocation: "/test/trvaru.db",
  storagePresent: true,
  databasePresent: true,
  databaseRevision: 4,
  vaultCount: 1,
  malformed: false,
  detail: "ok",
}

const profile: ProfileSummary = {
  id: "default",
  current: true,
  keyFile: "/test/owner.key",
  storage: { kind: "file", dataFile: "/test/trvaru.db" },
  databaseId: "db-1",
  defaultVaultId: "vault_1",
  keyFilePresent: true,
  storagePresent: true,
}

const otherProfile: ProfileSummary = {
  ...profile,
  id: "work",
  current: false,
  keyFile: "/test/work.key",
  storage: { kind: "file", dataFile: "/test/work.db" },
}

const vault: VaultMetadata = {
  id: "vault_1",
  databaseId: "database_1",
  name: "Work",
  active: false,
  default: false,
  createdAt: NOW,
  updatedAt: NOW,
  vaultRevision: 4,
  databaseRevision: 4,
  credentialCount: 2,
  folderCount: 1,
  tagCount: 0,
  noteCount: 3,
  historyCount: 0,
}

const activeVault: VaultMetadata = { ...vault, id: "vault_2", name: "Personal", active: true, default: true }

function makeService(overrides: Partial<StorageService> = {}): StorageService {
  return {
    listProfiles: vi.fn(async () => [profile, otherProfile]),
    databaseStatus: vi.fn(async () => database),
    listVaults: vi.fn(async () => [vault, activeVault]),
    createVault: vi.fn(async () => undefined),
    renameVault: vi.fn(async () => undefined),
    useVault: vi.fn(async () => undefined),
    useProfile: vi.fn(async () => profile),
    removeVault: vi.fn(async () => undefined),
    removeProfile: vi.fn(async () => undefined),
    pickDirectory: vi.fn(async () => null),
    workspaceActive: vi.fn(async () => null),
    workspaceList: vi.fn(async () => []),
    workspaceInfo: vi.fn(async () => {
      throw new Error("no active workspace")
    }),
    workspaceOpen: vi.fn(async () => {
      throw new Error("not used")
    }),
    workspaceVerify: vi.fn(async () => ({ ok: true, unlocked: false, checks: [] })),
    workspaceSwitch: vi.fn(async () => {
      throw new Error("not used")
    }),
    workspaceExport: vi.fn(async () => ({
      path: "",
      workspaceId: "",
      mode: "encrypted",
      files: 0,
      bytes: 0,
      archiveBytes: 0,
    })),
    ...overrides,
  } as unknown as StorageService
}

// Settings is one long scroll now: "opening" a section means clicking its
// entry in the in-page navigator (or the narrow-width jump select). All
// sections mount together, so the click is navigation, not tab switching --
// the jsdom scroll stub below makes the smooth scroll a no-op.
async function openTab(user: ReturnType<typeof userEvent.setup>, name: string) {
  await user.click(screen.getByRole("button", { name }))
}

describe("settings screen", () => {
  it("shows structured storage status with honest inspection wording and copy actions", async () => {
    const writeText = vi.fn(async () => undefined)
    Object.defineProperty(navigator, "clipboard", {
      configurable: true,
      value: { writeText },
    })
    expect(navigator.clipboard?.writeText).toBe(writeText)
    render(
      <AppearanceProvider><UpdatesProvider>
        <StorageScreen service={makeService()} onProfileChanged={vi.fn()} onVaultChanged={vi.fn()} />
      </UpdatesProvider></AppearanceProvider>,
    )

    expect((await screen.findAllByText("Local file")).length).toBeGreaterThan(0)
    expect(screen.getByText(/not authenticated verification/)).toBeInTheDocument()
    expect(screen.getAllByText("Present").length).toBeGreaterThan(0)

    const copyButtons = await screen.findAllByRole("button", { name: "Copy storage location" })
    expect(copyButtons.length).toBeGreaterThan(0)
    fireEvent.click(copyButtons[0])
    await waitFor(() => expect(writeText).toHaveBeenCalledWith("/test/trvaru.db"))
    expect(await screen.findByRole("button", { name: "storage location copied" })).toBeInTheDocument()
  })

  it("keeps profiles honest: current profile is protected and removal explains unregistering", async () => {
    const user = userEvent.setup()
    const removeProfile = vi.fn(async () => undefined)
    const onProfileChanged = vi.fn()
    render(<AppearanceProvider><UpdatesProvider><StorageScreen
        service={makeService({ removeProfile })}
        onProfileChanged={onProfileChanged}
        onVaultChanged={vi.fn()}
      /></UpdatesProvider></AppearanceProvider>,
    )
    expect((await screen.findAllByText("Local file")).length).toBeGreaterThan(0)
    await openTab(user, "Profiles")

    expect(await screen.findByText("Current profile")).toBeInTheDocument()
    expect(screen.getByText(/Registering another profile/)).toBeInTheDocument()

    // The current profile cannot be removed from its own menu.
    await user.click(screen.getByRole("button", { name: "Actions for profile default" }))
    expect(await screen.findByText(/switch to another profile to remove this one/i)).toBeInTheDocument()
    await user.keyboard("{Escape}")

    // Removing a non-current profile explains that nothing is deleted.
    await user.click(screen.getByRole("button", { name: "Actions for profile work" }))
    await user.click(await screen.findByRole("menuitem", { name: /Remove profile/ }))
    const dialog = await screen.findByRole("alertdialog")
    expect(within(dialog).getByText(/only unregisters the profile/)).toBeInTheDocument()
    expect(within(dialog).getByText(/nothing is deleted/)).toBeInTheDocument()
    expect(removeProfile).not.toHaveBeenCalled()
    await user.click(within(dialog).getByRole("button", { name: "Cancel" }))
    await waitFor(() => expect(screen.queryByRole("alertdialog")).not.toBeInTheDocument())
    expect(removeProfile).not.toHaveBeenCalled()
  })

  it("switches profiles only after confirmation and then locks via the callback", async () => {
    const user = userEvent.setup()
    const useProfile = vi.fn(async () => otherProfile)
    const onProfileChanged = vi.fn()
    render(<AppearanceProvider><UpdatesProvider><StorageScreen
        service={makeService({ useProfile })}
        onProfileChanged={onProfileChanged}
        onVaultChanged={vi.fn()}
      /></UpdatesProvider></AppearanceProvider>,
    )
    expect((await screen.findAllByText("Local file")).length).toBeGreaterThan(0)
    await openTab(user, "Profiles")

    await user.click(screen.getByRole("button", { name: "Actions for profile work" }))
    await user.click(await screen.findByRole("menuitem", { name: "Use profile" }))
    const dialog = await screen.findByRole("alertdialog")
    expect(within(dialog).getByText(/locks this workspace/)).toBeInTheDocument()
    expect(useProfile).not.toHaveBeenCalled()
    await user.click(within(dialog).getByRole("button", { name: "Switch profile" }))
    await waitFor(() => expect(useProfile).toHaveBeenCalledWith("work"))
    await waitFor(() => expect(onProfileChanged).toHaveBeenCalledTimes(1))
  })

  it("states that switching a vault saves the default before unlock, and cancelling changes nothing", async () => {
    const user = userEvent.setup()
    const useVault = vi.fn(async () => undefined)
    const onVaultChanged = vi.fn()
    render(<AppearanceProvider><UpdatesProvider><StorageScreen
        service={makeService({ useVault })}
        onProfileChanged={vi.fn()}
        onVaultChanged={onVaultChanged}
      /></UpdatesProvider></AppearanceProvider>,
    )
    expect((await screen.findAllByText("Local file")).length).toBeGreaterThan(0)
    await openTab(user, "Vault Management")
    await screen.findByText("Work")

    await user.click(screen.getByRole("button", { name: "Actions for vault Work" }))
    await user.click(await screen.findByRole("menuitem", { name: "Switch to vault" }))
    const dialog = await screen.findByRole("alertdialog")
    // The default is persisted by vault_admin_use before the unlock prompt,
    // so the dialog must not imply it changes only after a successful unlock.
    expect(
      within(dialog).getByText(/immediately saves Work as this profile's default vault, before you unlock it/),
    ).toBeInTheDocument()
    expect(within(dialog).getByText(/stays changed even if you do not finish unlocking/)).toBeInTheDocument()
    expect(useVault).not.toHaveBeenCalled()

    await user.click(within(dialog).getByRole("button", { name: "Cancel" }))
    await waitFor(() => expect(screen.queryByRole("alertdialog")).not.toBeInTheDocument())
    expect(useVault).not.toHaveBeenCalled()
    expect(onVaultChanged).not.toHaveBeenCalled()
  })

  it("switches vaults only after confirmation and then locks via the callback", async () => {
    const user = userEvent.setup()
    const useVault = vi.fn(async () => undefined)
    const onVaultChanged = vi.fn()
    render(<AppearanceProvider><UpdatesProvider><StorageScreen
        service={makeService({ useVault })}
        onProfileChanged={vi.fn()}
        onVaultChanged={onVaultChanged}
      /></UpdatesProvider></AppearanceProvider>,
    )
    expect((await screen.findAllByText("Local file")).length).toBeGreaterThan(0)
    await openTab(user, "Vault Management")
    await screen.findByText("Work")

    await user.click(screen.getByRole("button", { name: "Actions for vault Work" }))
    await user.click(await screen.findByRole("menuitem", { name: "Switch to vault" }))
    const dialog = await screen.findByRole("alertdialog")
    await user.click(within(dialog).getByRole("button", { name: "Switch vault" }))
    await waitFor(() => expect(useVault).toHaveBeenCalledWith("vault_1"))
    await waitFor(() => expect(onVaultChanged).toHaveBeenCalledWith("vault_1"))
  })

  it("requires the exact typed vault name before removal and passes revision to the engine", async () => {
    const user = userEvent.setup()
    const removeVault = vi.fn(async () => undefined)
    render(<AppearanceProvider><UpdatesProvider><StorageScreen
        service={makeService({ removeVault })}
        onProfileChanged={vi.fn()}
        onVaultChanged={vi.fn()}
      /></UpdatesProvider></AppearanceProvider>,
    )
    expect((await screen.findAllByText("Local file")).length).toBeGreaterThan(0)
    await openTab(user, "Vault Management")

    expect(await screen.findByText("Work")).toBeInTheDocument()
    expect(screen.getAllByText(/2 credentials/).length).toBeGreaterThan(0)
    expect(screen.getAllByText(/3 secure notes/).length).toBeGreaterThan(0)
    // Technical identifiers stay hidden until requested.
    expect(screen.queryByText("Vault identifier")).not.toBeInTheDocument()

    await user.click(screen.getByRole("button", { name: "Actions for vault Work" }))
    await user.click(await screen.findByRole("menuitem", { name: /Remove vault/ }))
    const dialog = await screen.findByRole("alertdialog")
    expect(within(dialog).getByText(/permanently deletes the vault/)).toBeInTheDocument()
    const confirm = within(dialog).getByRole("button", { name: "Remove vault" })
    expect(confirm).toBeDisabled()
    expect(removeVault).not.toHaveBeenCalled()

    await user.type(within(dialog).getByLabelText(/Type Work to confirm/), "Wor")
    expect(confirm).toBeDisabled()
    await user.type(within(dialog).getByLabelText(/Type Work to confirm/), "k")
    expect(confirm).not.toBeDisabled()
    await user.click(confirm)
    await waitFor(() => expect(removeVault).toHaveBeenCalledWith("vault_1", "Work", 4))
  })

  it("disables removal for the active/default vault and explains why", async () => {
    const user = userEvent.setup()
    render(
      <AppearanceProvider><UpdatesProvider>
        <StorageScreen service={makeService()} onProfileChanged={vi.fn()} onVaultChanged={vi.fn()} />
      </UpdatesProvider></AppearanceProvider>,
    )
    expect((await screen.findAllByText("Local file")).length).toBeGreaterThan(0)
    await openTab(user, "Vault Management")

    expect(await screen.findByText("Personal")).toBeInTheDocument()
    // Scoped to the vault row: "Active" also appears elsewhere on the
    // one-page settings (e.g. update availability), so query within the row.
    const personalItem = screen.getByText("Personal").closest("li")
    expect(personalItem).not.toBeNull()
    expect(within(personalItem as HTMLElement).getByText("Active")).toBeInTheDocument()
    expect(within(personalItem as HTMLElement).getByText("Default")).toBeInTheDocument()
    expect(screen.getByText(/Active and default vault/)).toBeInTheDocument()

    await user.click(screen.getByRole("button", { name: "Actions for vault Personal" }))
    const remove = await screen.findByRole("menuitem", { name: /Remove vault/ })
    expect(remove).toHaveAttribute("aria-disabled", "true")
  })

  it("creates and renames vaults through dialogs, never inline inputs", async () => {
    const user = userEvent.setup()
    const createVault = vi.fn(async () => undefined)
    const renameVault = vi.fn(async () => undefined)
    render(<AppearanceProvider><UpdatesProvider><StorageScreen
        service={makeService({ createVault, renameVault })}
        onProfileChanged={vi.fn()}
        onVaultChanged={vi.fn()}
      /></UpdatesProvider></AppearanceProvider>,
    )
    expect((await screen.findAllByText("Local file")).length).toBeGreaterThan(0)
    await openTab(user, "Vault Management")
    await screen.findByText("Work")
    expect(screen.queryByLabelText(/Rename Work/)).not.toBeInTheDocument()

    await user.click(screen.getByRole("button", { name: "Create vault" }))
    const createDialog = await screen.findByRole("dialog")
    expect(within(createDialog).getByText(/becomes active and the default/)).toBeInTheDocument()
    await user.type(within(createDialog).getByLabelText("Vault name"), "Archive")
    await user.click(within(createDialog).getByRole("button", { name: "Create vault" }))
    await waitFor(() => expect(createVault).toHaveBeenCalledWith("Archive"))
    await waitFor(() => expect(screen.queryByRole("dialog")).not.toBeInTheDocument())

    await user.click(screen.getByRole("button", { name: "Actions for vault Work" }))
    await user.click(await screen.findByRole("menuitem", { name: /Rename vault/ }))
    const renameDialog = await screen.findByRole("dialog")
    const input = within(renameDialog).getByLabelText("Vault name")
    expect(input).toHaveValue("Work")
    await user.clear(input)
    await user.type(input, "Studio")
    await user.click(within(renameDialog).getByRole("button", { name: "Rename vault" }))
    await waitFor(() => expect(renameVault).toHaveBeenCalledWith("vault_1", "Studio"))
  })

  it("surfaces a vault listing failure instead of an empty list and retries", async () => {
    const user = userEvent.setup()
    const listVaults = vi
      .fn<StorageService["listVaults"]>()
      .mockRejectedValueOnce(new Error("vault listing unavailable"))
      .mockResolvedValueOnce([vault, activeVault])
    render(<AppearanceProvider><UpdatesProvider><StorageScreen
        service={makeService({ listVaults })}
        onProfileChanged={vi.fn()}
        onVaultChanged={vi.fn()}
      /></UpdatesProvider></AppearanceProvider>,
    )
    expect((await screen.findAllByText("Local file")).length).toBeGreaterThan(0)
    await openTab(user, "Vault Management")

    expect(await screen.findByText(/vault listing unavailable/)).toBeInTheDocument()
    expect(screen.queryByText("No vaults registered")).not.toBeInTheDocument()

    await user.click(screen.getByRole("button", { name: "Retry" }))
    expect(await screen.findByText("Work")).toBeInTheDocument()
    expect(screen.queryByText(/vault listing unavailable/)).not.toBeInTheDocument()
  })

  it("applies appearance choices immediately, persists them, and resets to defaults", async () => {
    localStorage.removeItem(APPEARANCE_STORAGE_KEY)
    const user = userEvent.setup()
    render(
      <AppearanceProvider>
        <AppearanceProvider><UpdatesProvider><StorageScreen service={makeService()} onProfileChanged={vi.fn()} onVaultChanged={vi.fn()} /></UpdatesProvider></AppearanceProvider>
      </AppearanceProvider>,
    )
    expect((await screen.findAllByText("Local file")).length).toBeGreaterThan(0)
    await openTab(user, "Appearance")

    // Theme preview cards apply and persist immediately.
    await user.click(screen.getByRole("button", { name: "Dark theme (Carbon)" }))
    await waitFor(() => expect(document.documentElement.dataset.theme).toBe("dark"))
    let saved = JSON.parse(localStorage.getItem(APPEARANCE_STORAGE_KEY) ?? "{}")
    expect(saved.theme).toBe("dark")

    // Accent swatches are named controls.
    await user.click(screen.getByRole("button", { name: "Electric Blue accent" }))
    await waitFor(() => expect(document.documentElement.dataset.accent).toBe("electric-blue"))

    // The preview is explicitly demonstration-only and inert.
    expect(screen.getByLabelText("Appearance preview (demonstration data)")).toBeInTheDocument()
    expect(screen.getByText(/controls here do nothing/)).toBeInTheDocument()

    // Reset restores defaults and persists them.
    await user.click(screen.getByRole("button", { name: "Reset appearance" }))
    saved = JSON.parse(localStorage.getItem(APPEARANCE_STORAGE_KEY) ?? "{}")
    expect(saved.theme).toBe("system")
    expect(saved.accent).toBe("mono")
    expect(screen.getByText("Appearance is already at its defaults.")).toBeInTheDocument()
  })
})
