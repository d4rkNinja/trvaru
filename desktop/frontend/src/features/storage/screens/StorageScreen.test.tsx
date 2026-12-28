import { fireEvent, render, screen, waitFor, within } from "@testing-library/react"
import userEvent from "@testing-library/user-event"
import { beforeAll, describe, expect, it, vi } from "vitest"

import { APPEARANCE_STORAGE_KEY } from "@/features/appearance/config"
import { AppearanceProvider } from "@/features/appearance/provider"
import type { DatabaseStatus, ProfileSummary, StorageService, VaultMetadata } from "../contracts"
import type { WorkspaceInfo, WorkspaceListEntry } from "../contracts"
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

const workspaceInfo: WorkspaceInfo = {
  path: "D:\\Work\\Trvaru",
  workspaceId: "ws_1",
  label: "Work",
  formatVersion: 1,
  createdAt: NOW,
  updatedAt: NOW,
  active: true,
  ownerKeyMode: "workspace",
  ownerKeyPath: null,
  ownerKeyPresent: true,
  ownerKeyStatus: "present",
  profileId: "default",
  databaseId: "db-1",
  databaseRevision: 7,
  vaultCount: 2,
  storagePresent: true,
  anchorPresent: true,
  corrupted: false,
  fileCount: 12,
  totalBytes: 4096,
}

const workspaceEntry: WorkspaceListEntry = {
  workspaceId: "ws_1",
  label: "Work",
  path: "D:\\Work\\Trvaru",
  active: true,
  exists: true,
  ownerKeyPresent: true,
  lastOpenedAt: NOW,
}

const otherWorkspace: WorkspaceListEntry = {
  workspaceId: "ws_2",
  label: "Archive",
  path: "E:\\Archive\\Trvaru",
  active: false,
  exists: true,
  ownerKeyPresent: true,
  lastOpenedAt: NOW,
}

function workspaceService(overrides: Partial<StorageService> = {}): StorageService {
  return makeService({
    workspaceActive: vi.fn(async () => ({ workspaceId: "ws_1", path: "D:\\Work\\Trvaru", label: "Work" })),
    workspaceList: vi.fn(async () => [workspaceEntry, otherWorkspace]),
    workspaceInfo: vi.fn(async () => workspaceInfo),
    ...overrides,
  })
}

async function openWorkspaceSection(user: ReturnType<typeof userEvent.setup>) {
  await openTab(user, "Workspace & Storage")
}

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
    renameProfile: vi.fn(async () => undefined),
    pickDirectory: vi.fn(async () => null),
    workspaceActive: vi.fn(async () => null),
    workspaceList: vi.fn(async () => []),
    workspaceInfo: vi.fn(async () => {
      throw new Error("no active workspace")
    }),
    workspaceOpen: vi.fn(async () => {
      throw new Error("not used")
    }),
    workspaceVerify: vi.fn(async () => ({
      ok: true,
      unlocked: false,
      authenticated: false,
      mode: "structural" as const,
      checks: [],
    })),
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
    const databaseSection = screen.getByRole("heading", { name: "Storage & Database" }).closest("section")
    expect(databaseSection).not.toBeNull()
    expect(within(databaseSection as HTMLElement).getAllByText("Present")).toHaveLength(1)
    expect(
      within(databaseSection as HTMLElement).getByText("The database is structurally readable."),
    ).toBeInTheDocument()

    const copyButtons = await screen.findAllByRole("button", { name: "Copy storage location" })
    expect(copyButtons.length).toBeGreaterThan(0)
    fireEvent.click(copyButtons[0])
    await waitFor(() => expect(writeText).toHaveBeenCalledWith("/test/trvaru.db"))
    expect(await screen.findByRole("button", { name: "storage location copied" })).toBeInTheDocument()
  })

  it("gives present, missing and unreadable database states one label each", async () => {
    const cases: Array<{ label: string; status: DatabaseStatus }> = [
      { label: "Present", status: database },
      {
        label: "Missing",
        status: {
          ...database,
          storagePresent: false,
          databasePresent: false,
          malformed: false,
          detail: "database file is absent",
        },
      },
      {
        label: "Unreadable",
        status: {
          ...database,
          databasePresent: false,
          malformed: true,
          detail: "database file is unreadable or malformed",
        },
      },
    ]
    for (const entry of cases) {
      const { unmount } = render(
        <AppearanceProvider><UpdatesProvider>
          <StorageScreen
            service={makeService({ databaseStatus: vi.fn(async () => entry.status) })}
            onProfileChanged={vi.fn()}
            onVaultChanged={vi.fn()}
          />
        </UpdatesProvider></AppearanceProvider>,
      )
      const section = await waitFor(() => {
        const element = screen.getByRole("heading", { name: "Storage & Database" }).closest("section")
        expect(element).not.toBeNull()
        return element as HTMLElement
      })
      expect(await within(section).findByText(entry.label)).toBeInTheDocument()
      expect(within(section).getAllByText(entry.label)).toHaveLength(1)
      unmount()
    }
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

  it("leads the Workspace section with the active workspace name and location", async () => {
    const user = userEvent.setup()
    render(<AppearanceProvider><UpdatesProvider><StorageScreen
        service={workspaceService()}
        onProfileChanged={vi.fn()}
        onVaultChanged={vi.fn()}
      /></UpdatesProvider></AppearanceProvider>,
    )
    expect((await screen.findAllByText("Local file")).length).toBeGreaterThan(0)
    await openWorkspaceSection(user)

    // Active name and location lead; Switch/Verify act on it, Transfer and
    // Advanced name their own targets.
    expect(await screen.findByText("Active workspace")).toBeInTheDocument()
    expect(screen.getAllByText("Work").length).toBeGreaterThan(0)
    expect(screen.getByText("Verify active workspace")).toBeInTheDocument()
    expect(screen.getByText("Back up active workspace")).toBeInTheDocument()
    expect(screen.getByText("Move workspace")).toBeInTheDocument()
    expect(screen.getByText("Migrate legacy installation")).toBeInTheDocument()
  })

  it("switches workspaces only after naming the selected workspace, and cancel changes nothing", async () => {
    const user = userEvent.setup()
    const workspaceSwitch = vi.fn(async () => ({
      path: "E:\\Archive\\Trvaru",
      workspaceId: "ws_2",
      label: "Archive",
      formatVersion: 1,
      ownerKeyMode: "workspace",
      ownerKeyPath: null,
      ownerKeyPresent: true,
      unlocked: true,
      active: true,
    }))
    render(<AppearanceProvider><UpdatesProvider><StorageScreen
        service={workspaceService({ workspaceSwitch })}
        onProfileChanged={vi.fn()}
        onVaultChanged={vi.fn()}
      /></UpdatesProvider></AppearanceProvider>,
    )
    await openWorkspaceSection(user)
    // Scoped to the Archive row: "(active)" also annotates the active entry.
    const row = (await screen.findByText("Archive")).closest("li")
    if (!row) throw new Error("Archive workspace row missing")
    await user.click(within(row).getByRole("button", { name: "Switch" }))
    const dialog = await screen.findByRole("dialog")
    expect(within(dialog).getByText(/Switch to “Archive”/)).toBeInTheDocument()
    expect(within(dialog).getByText(/only the active pointer changes/)).toBeInTheDocument()
    expect(workspaceSwitch).not.toHaveBeenCalled()

    await user.click(within(dialog).getByRole("button", { name: "Cancel" }))
    await waitFor(() => expect(screen.queryByRole("dialog")).not.toBeInTheDocument())
    expect(workspaceSwitch).not.toHaveBeenCalled()
  })

  it("switch confirmation stays open on failure and reports the new active workspace on success", async () => {
    const user = userEvent.setup()
    const workspaceSwitch = vi
      .fn<StorageService["workspaceSwitch"]>()
      .mockRejectedValueOnce(new Error("switch unavailable"))
      .mockResolvedValueOnce({
        path: "E:\\Archive\\Trvaru",
        workspaceId: "ws_2",
        label: "Archive",
        formatVersion: 1,
        ownerKeyMode: "workspace",
        ownerKeyPath: null,
        ownerKeyPresent: true,
        unlocked: true,
        active: true,
      })
    render(<AppearanceProvider><UpdatesProvider><StorageScreen
        service={workspaceService({ workspaceSwitch })}
        onProfileChanged={vi.fn()}
        onVaultChanged={vi.fn()}
      /></UpdatesProvider></AppearanceProvider>,
    )
    await openWorkspaceSection(user)
    const row = (await screen.findByText("Archive")).closest("li")
    if (!row) throw new Error("Archive workspace row missing")
    await user.click(within(row).getByRole("button", { name: "Switch" }))
    let dialog = await screen.findByRole("dialog")
    await user.click(within(dialog).getByRole("button", { name: "Switch workspace" }))
    // Recoverable: the dialog stays open with the named workspace.
    expect(await within(dialog).findByText("Switch failed")).toBeInTheDocument()
    expect(within(dialog).getByText("switch unavailable")).toBeInTheDocument()
    expect(workspaceSwitch).toHaveBeenCalledTimes(1)

    await user.click(within(dialog).getByRole("button", { name: "Switch workspace" }))
    await waitFor(() => expect(screen.queryByRole("dialog")).not.toBeInTheDocument())
    dialog = screen.queryByRole("dialog") as never
    expect(dialog).toBeNull()
    expect(await screen.findByText(/now the active workspace/)).toBeInTheDocument()
  })

  it("move previews source and destination, stays open on existing destination, and reports what changed", async () => {
    const user = userEvent.setup()
    const workspaceMove = vi
      .fn<StorageService["workspaceMove"]>()
      .mockRejectedValueOnce(new Error("relocation destination already exists; nothing was overwritten"))
      .mockResolvedValueOnce({
        workspaceId: "ws_1",
        source: "D:\\Work\\Trvaru",
        destination: "E:\\Portable\\Trvaru",
        files: 12,
        bytes: 4096,
        verified: true,
        sourceRemoved: false,
      })
    render(<AppearanceProvider><UpdatesProvider><StorageScreen
        service={workspaceService({ workspaceMove })}
        onProfileChanged={vi.fn()}
        onVaultChanged={vi.fn()}
      /></UpdatesProvider></AppearanceProvider>,
    )
    await openWorkspaceSection(user)
    await user.click(await screen.findByRole("button", { name: "Move workspace" }))
    const dialog = await screen.findByRole("dialog")
    expect(within(dialog).getByText(/copies “Work” to a new directory/)).toBeInTheDocument()
    // Both names appear in the dialog description and the From/To preview.
    expect(within(dialog).getAllByText(/D:\\Work\\Trvaru/).length).toBeGreaterThan(0)

    await user.type(within(dialog).getByLabelText(/Destination directory/), "E:\\Portable\\Trvaru")
    await user.click(within(dialog).getByRole("button", { name: "Move workspace" }))
    // Recoverable existing destination: the dialog stays open with both
    // paths intact and names what was preserved.
    expect(await within(dialog).findByText("Move failed")).toBeInTheDocument()
    expect(within(dialog).getByText(/nothing was overwritten/)).toBeInTheDocument()
    expect(within(dialog).getByLabelText(/Destination directory/)).toHaveValue("E:\\Portable\\Trvaru")
    expect(workspaceMove).toHaveBeenCalledWith({
      source: "D:\\Work\\Trvaru",
      destination: "E:\\Portable\\Trvaru",
      removeSource: false,
      confirmed: false,
    })

    await user.click(within(dialog).getByRole("button", { name: "Move workspace" }))
    expect(await within(dialog).findByText("Move complete.")).toBeInTheDocument()
    expect(within(dialog).getByText(/kept at D:\\Work\\Trvaru/)).toBeInTheDocument()
    await user.click(within(dialog).getByRole("button", { name: "Done" }))
    await waitFor(() => expect(screen.queryByRole("dialog")).not.toBeInTheDocument())
    expect(await screen.findByText(/the original is still at/)).toBeInTheDocument()
  })

  it("move requires explicit confirmation before removing the original", async () => {
    const user = userEvent.setup()
    const workspaceMove = vi.fn(async () => ({
      workspaceId: "ws_1",
      source: "D:\\Work\\Trvaru",
      destination: "E:\\Portable\\Trvaru",
      files: 12,
      bytes: 4096,
      verified: true,
      sourceRemoved: true,
    }))
    render(<AppearanceProvider><UpdatesProvider><StorageScreen
        service={workspaceService({ workspaceMove })}
        onProfileChanged={vi.fn()}
        onVaultChanged={vi.fn()}
      /></UpdatesProvider></AppearanceProvider>,
    )
    await openWorkspaceSection(user)
    await user.click(await screen.findByRole("button", { name: "Move workspace" }))
    const dialog = await screen.findByRole("dialog")
    await user.type(within(dialog).getByLabelText(/Destination directory/), "E:\\Portable\\Trvaru")
    // The engine demands both flags for removal; the UI keeps them separate
    // so removal is never implied by the move itself.
    await user.click(within(dialog).getByRole("checkbox", { name: /Remove the original after the copy verifies/ }))
    await user.click(within(dialog).getByRole("button", { name: "Move and remove original" }))
    await waitFor(() =>
      expect(workspaceMove).toHaveBeenCalledWith({
        source: "D:\\Work\\Trvaru",
        destination: "E:\\Portable\\Trvaru",
        removeSource: true,
        confirmed: false,
      }),
    )
  })

  it("import shows the archive and vacant destination, keeps both on failure, and cancels cleanly", async () => {
    const user = userEvent.setup()
    const workspaceImport = vi.fn(async () => ({
      path: "D:\\Portable\\Trvaru",
      workspaceId: "ws_9",
      files: 12,
      bytes: 4096,
      ownerKeyPresent: false,
      keySupplied: false,
      keyNote: null,
      opened: false,
      activationRequested: false,
      activated: false,
      status: "imported" as const,
      activationFailure: null,
    }))
    render(<AppearanceProvider><UpdatesProvider><StorageScreen
        service={workspaceService({ workspaceImport })}
        onProfileChanged={vi.fn()}
        onVaultChanged={vi.fn()}
      /></UpdatesProvider></AppearanceProvider>,
    )
    await openWorkspaceSection(user)
    await user.click(await screen.findByRole("button", { name: "Import workspace archive" }))
    let dialog = await screen.findByRole("dialog")
    expect(within(dialog).getByText(/must not exist yet; nothing is overwritten/)).toBeInTheDocument()

    await user.type(within(dialog).getByLabelText("Archive file"), "D:\\Backups\\trvaru-ws.zip")
    await user.type(within(dialog).getByLabelText(/Destination directory/), "D:\\Portable\\Trvaru")
    // Cancel before submitting: nothing was called, dialog closes.
    await user.click(within(dialog).getByRole("button", { name: "Cancel" }))
    await waitFor(() => expect(screen.queryByRole("dialog")).not.toBeInTheDocument())
    expect(workspaceImport).not.toHaveBeenCalled()

    await user.click(await screen.findByRole("button", { name: "Import workspace archive" }))
    dialog = await screen.findByRole("dialog")
    await user.type(within(dialog).getByLabelText("Archive file"), "D:\\Backups\\trvaru-ws.zip")
    await user.type(within(dialog).getByLabelText(/Destination directory/), "D:\\Portable\\Trvaru")
    await user.click(within(dialog).getByRole("button", { name: "Import workspace" }))
    expect(await within(dialog).findByText("Import complete.")).toBeInTheDocument()
    expect(within(dialog).getByText("unchanged")).toBeInTheDocument()
    await user.click(within(dialog).getByRole("button", { name: "Done" }))
    await waitFor(() =>
      expect(workspaceImport).toHaveBeenCalledWith({
        archive: "D:\\Backups\\trvaru-ws.zip",
        destination: "D:\\Portable\\Trvaru",
        openAfter: false,
      }),
    )
  })

  it("reports a requested-open import that did not activate as imported but not opened", async () => {
    const user = userEvent.setup()
    // StorageScreen forwards onProfileChanged as WorkspaceSection's
    // onWorkspaceChanged callback, so that is the observable seam here.
    const onProfileChanged = vi.fn()
    const workspaceImport = vi.fn(async () => ({
      path: "D:\\Portable\\Trvaru",
      workspaceId: "ws_9",
      files: 12,
      bytes: 4096,
      ownerKeyPresent: false,
      keySupplied: false,
      keyNote: null,
      opened: false,
      activationRequested: true,
      activated: false,
      status: "imported-not-opened" as const,
      activationFailure: "missing-owner-key" as const,
    }))
    render(<AppearanceProvider><UpdatesProvider><StorageScreen
        service={workspaceService({ workspaceImport })}
        onProfileChanged={onProfileChanged}
        onVaultChanged={vi.fn()}
      /></UpdatesProvider></AppearanceProvider>,
    )
    await openWorkspaceSection(user)
    await user.click(await screen.findByRole("button", { name: "Import workspace archive" }))
    const dialog = await screen.findByRole("dialog")
    await user.type(within(dialog).getByLabelText("Archive file"), "D:\\Backups\\trvaru-ws.zip")
    await user.type(within(dialog).getByLabelText(/Destination directory/), "D:\\Portable\\Trvaru")
    await user.click(
      within(dialog).getByRole("checkbox", {
        name: /Open and activate the imported workspace after verification/,
      }),
    )
    await user.click(within(dialog).getByRole("button", { name: "Import workspace" }))
    expect(await within(dialog).findByText("Imported, but not opened.")).toBeInTheDocument()
    expect(within(dialog).getByText("Activation is still pending")).toBeInTheDocument()
    expect(within(dialog).getByText(/are preserved/)).toBeInTheDocument()
    expect(within(dialog).getByText(/Locate owner key/)).toBeInTheDocument()
    expect(within(dialog).queryByText("Import complete.")).not.toBeInTheDocument()
    expect(onProfileChanged).not.toHaveBeenCalled()
    await waitFor(() =>
      expect(workspaceImport).toHaveBeenCalledWith({
        archive: "D:\\Backups\\trvaru-ws.zip",
        destination: "D:\\Portable\\Trvaru",
        openAfter: true,
      }),
    )
  })

  it("export targets the active workspace explicitly and blocks accidental overwrite", async () => {
    const user = userEvent.setup()
    const workspaceExport = vi.fn(async () => ({
      path: "D:\\Work\\Trvaru\\exports\\trvaru-workspace-2026-12-14.zip",
      workspaceId: "ws_1",
      mode: "encrypted",
      files: 12,
      bytes: 4096,
      archiveBytes: 2048,
    }))
    render(<AppearanceProvider><UpdatesProvider><StorageScreen
        service={workspaceService({ workspaceExport })}
        onProfileChanged={vi.fn()}
        onVaultChanged={vi.fn()}
      /></UpdatesProvider></AppearanceProvider>,
    )
    await openWorkspaceSection(user)
    await user.click(await screen.findByRole("button", { name: "Back up active workspace" }))
    const dialog = await screen.findByRole("dialog")
    // Scope is explicit: the active workspace name and path, not a chooser.
    expect(within(dialog).getByText(/exports “Work” at/)).toBeInTheDocument()
    const outputInput = within(dialog).getByLabelText("Archive output path")
    expect((outputInput as HTMLInputElement).value).toContain("exports/trvaru-workspace-")
    await user.click(within(dialog).getByRole("button", { name: "Back up workspace" }))
    await waitFor(() => expect(workspaceExport).toHaveBeenCalledTimes(1))
    const exportCall = (workspaceExport as unknown as { mock: { calls: unknown[][] } }).mock.calls[0]?.[0] as {
      workspace: string
      output: string
      mode: string
      overwrite: boolean
    }
    expect(exportCall.workspace).toBe("D:\\Work\\Trvaru")
    expect(exportCall.output).toContain("exports/trvaru-workspace-")
    expect(exportCall.mode).toBe("encrypted")
    expect(exportCall.overwrite).toBe(false)
    expect(await within(dialog).findByText("Export complete.")).toBeInTheDocument()
  })

  it("migrate keeps the legacy source preserved and reports what was copied", async () => {
    const user = userEvent.setup()
    const workspaceMigrate = vi.fn(async () => ({
      workspaceId: "ws_3",
      path: "D:\\Portable\\Trvaru",
      profileId: "default",
      databaseId: "db-1",
      vaults: 2,
      keyCopied: true,
      anchorCopied: true,
      recoveryCopied: false,
      backupPath: "C:\\Users\\test\\AppData\\Trvaru",
      migrated: true,
      alreadyMigrated: false,
      sourcePreserved: true,
      opened: false,
    }))
    render(<AppearanceProvider><UpdatesProvider><StorageScreen
        service={workspaceService({ workspaceMigrate })}
        onProfileChanged={vi.fn()}
        onVaultChanged={vi.fn()}
      /></UpdatesProvider></AppearanceProvider>,
    )
    await openWorkspaceSection(user)
    await user.click(await screen.findByRole("button", { name: "Migrate legacy installation" }))
    const dialog = await screen.findByRole("dialog")
    expect(within(dialog).getByText(/never deletes it/)).toBeInTheDocument()
    await user.type(within(dialog).getByLabelText("New workspace directory"), "D:\\Portable\\Trvaru")
    await user.click(within(dialog).getByRole("button", { name: "Migrate installation" }))
    expect(await within(dialog).findByText("Migration complete.")).toBeInTheDocument()
    expect(within(dialog).getByText(/preserved — nothing was deleted/)).toBeInTheDocument()
    expect(within(dialog).getByText(/2 vault\(s\), owner key, revision anchor/)).toBeInTheDocument()
    await user.click(within(dialog).getByRole("button", { name: "Done" }))
    expect(await screen.findByText(/the legacy installation is preserved/)).toBeInTheDocument()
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

    // Heading hierarchy: the page owns one h1, the Appearance region is
    // h2, and its nested groups demote to h3 instead of repeating h2.
    expect(screen.getAllByRole("heading", { level: 1 })).toHaveLength(1)
    expect(screen.getByRole("heading", { level: 2, name: "Appearance" })).toBeInTheDocument()
    for (const title of ["Theme", "Visual style", "Accent color", "Typography", "Size and density", "Motion", "Reset"]) {
      expect(screen.getByRole("heading", { level: 3, name: title })).toBeInTheDocument()
      expect(screen.queryByRole("heading", { level: 2, name: title })).not.toBeInTheDocument()
    }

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
