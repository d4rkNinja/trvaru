import { render, screen, within } from "@testing-library/react"
import userEvent from "@testing-library/user-event"
import { describe, expect, it, vi } from "vitest"

import type {
  ProfileSummary,
  StorageMigrationPreview,
  StorageMigrationReceipt,
  StorageService,
} from "../contracts"
import { MoveStorageDialog } from "./MoveStorageDialog"

const profile: ProfileSummary = {
  id: "work",
  current: true,
  keyFile: "C:\\vaults\\work.key",
  storage: { kind: "file", dataFile: "C:\\vaults\\work.vault" },
  databaseId: "db_1",
  defaultVaultId: null,
  keyFilePresent: true,
  storagePresent: true,
}

const previewFixture: StorageMigrationPreview = {
  profileId: "work",
  databaseId: "db_1",
  databaseRevision: 3,
  vaultCount: 2,
  encryptedBytes: 4096,
  vaultRevisions: [2, 1],
  destinationState: "empty",
  destinationSummary: "file container at C:\\vaults\\moved.vault",
  destinationDetail: "destination is empty",
  previousRouting: { kind: "file", dataFile: "C:\\vaults\\work.vault" },
  destinationRouting: { kind: "file", dataFile: "C:\\vaults\\moved.vault" },
}

const receiptFixture: StorageMigrationReceipt = {
  profileId: "work",
  databaseId: "db_1",
  databaseRevision: 3,
  vaultCount: 2,
  encryptedBytes: 4096,
  imported: true,
  previousRouting: previewFixture.previousRouting,
  newRouting: previewFixture.destinationRouting,
  backupPath: "C:\\backups\\mig.db",
  backupBytes: 5000,
  backupReadbackVerified: true,
}

function stubService(overrides: Partial<StorageService> = {}): StorageService {
  return {
    migrationPreview: vi.fn(async () => previewFixture),
    migrationRun: vi.fn(async () => receiptFixture),
    subscribeMigrationProgress: vi.fn(async () => () => {}),
    ...overrides,
  } as unknown as StorageService
}

describe("move storage dialog", () => {
  it("previews then runs a file migration and reports the receipt", async () => {
    const user = userEvent.setup()
    const service = stubService()
    const onMigrated = vi.fn()
    render(
      <MoveStorageDialog
        profile={profile}
        service={service}
        onOpenChange={vi.fn()}
        onMigrated={onMigrated}
      />,
    )
    const dialog = screen.getByRole("dialog")
    await user.type(
      within(dialog).getByLabelText("Data file path"),
      "C:\\vaults\\moved.vault",
    )
    await user.type(
      within(dialog).getByLabelText("Owner key passphrase"),
      "test-passphrase",
    )
    await user.type(
      within(dialog).getByLabelText("Backup file path"),
      "C:\\backups\\mig.db",
    )
    await user.click(within(dialog).getByRole("button", { name: "Preview migration" }))

    expect(await screen.findByText("Vaults to copy")).toBeInTheDocument()
    const confirm = screen.getByRole("button", { name: "Move storage" })
    expect(confirm).toBeEnabled()
    await user.click(confirm)

    expect(
      await screen.findByText(/profile now routes to the destination/),
    ).toBeInTheDocument()
    expect(service.migrationPreview).toHaveBeenCalledWith(
      expect.objectContaining({
        profileId: "work",
        kind: "file",
        dataFile: "C:\\vaults\\moved.vault",
        passphrase: "test-passphrase",
      }),
    )
    expect(service.migrationRun).toHaveBeenCalledWith(
      expect.objectContaining({ backupPath: "C:\\backups\\mig.db" }),
    )
    await user.click(screen.getByRole("button", { name: "Done" }))
    expect(onMigrated).toHaveBeenCalled()
  })

  it("blocks confirmation on a conflicting destination", async () => {
    const user = userEvent.setup()
    const service = stubService({
      migrationPreview: vi.fn(async () => ({
        ...previewFixture,
        destinationState: "conflicting" as const,
        destinationDetail: "destination holds different records",
      })),
    })
    render(
      <MoveStorageDialog
        profile={profile}
        service={service}
        onOpenChange={vi.fn()}
        onMigrated={vi.fn()}
      />,
    )
    const dialog = screen.getByRole("dialog")
    await user.type(
      within(dialog).getByLabelText("Data file path"),
      "C:\\vaults\\occupied.vault",
    )
    await user.type(
      within(dialog).getByLabelText("Owner key passphrase"),
      "test-passphrase",
    )
    await user.type(
      within(dialog).getByLabelText("Backup file path"),
      "C:\\backups\\mig.db",
    )
    await user.click(within(dialog).getByRole("button", { name: "Preview migration" }))

    expect(
      await screen.findByText(/already holds different records/),
    ).toBeInTheDocument()
    expect(screen.getByRole("button", { name: "Move storage" })).toBeDisabled()
    expect(service.migrationRun).not.toHaveBeenCalled()
  })

  it("shows a typed source-changed error with the stale-copy guidance", async () => {
    const user = userEvent.setup()
    const service = stubService({
      migrationRun: vi.fn(async () => {
        throw {
          category: "source-changed",
          code: "SRC",
          message: "the source changed after authentication; routing was not switched",
        }
      }),
    })
    render(
      <MoveStorageDialog
        profile={profile}
        service={service}
        onOpenChange={vi.fn()}
        onMigrated={vi.fn()}
      />,
    )
    const dialog = screen.getByRole("dialog")
    await user.type(
      within(dialog).getByLabelText("Data file path"),
      "C:\\vaults\\moved.vault",
    )
    await user.type(
      within(dialog).getByLabelText("Owner key passphrase"),
      "test-passphrase",
    )
    await user.type(
      within(dialog).getByLabelText("Backup file path"),
      "C:\\backups\\mig.db",
    )
    await user.click(within(dialog).getByRole("button", { name: "Preview migration" }))
    await user.click(await screen.findByRole("button", { name: "Move storage" }))

    expect(
      await screen.findByText(/destination holds a stale copy/, { exact: false }),
    ).toBeInTheDocument()
  })

  it("never offers or sends insecure transport for a Neon destination", async () => {
    const user = userEvent.setup()
    const service = stubService()
    render(
      <MoveStorageDialog
        profile={profile}
        service={service}
        onOpenChange={vi.fn()}
        onMigrated={vi.fn()}
      />,
    )
    const dialog = screen.getByRole("dialog")

    await user.click(
      within(dialog).getByRole("radio", { name: "User-managed MongoDB" }),
    )
    expect(
      within(dialog).getByText(/Allow unencrypted transport/),
    ).toBeInTheDocument()
    await user.click(within(dialog).getByRole("checkbox"))

    await user.click(
      within(dialog).getByRole("radio", { name: "Neon serverless Postgres" }),
    )
    expect(
      within(dialog).queryByText(/Allow unencrypted transport/),
    ).not.toBeInTheDocument()

    await user.click(
      within(dialog).getByRole("radio", { name: "User-managed MongoDB" }),
    )
    expect(within(dialog).getByRole("checkbox")).not.toBeChecked()
    await user.click(
      within(dialog).getByRole("radio", { name: "Neon serverless Postgres" }),
    )

    await user.type(
      within(dialog).getByLabelText("Neon connection string"),
      "postgresql://vault@ep-test-pooler.east.aws.neon.tech/trvaru?sslmode=require",
    )
    await user.type(
      within(dialog).getByLabelText("Owner key passphrase"),
      "test-passphrase",
    )
    await user.type(
      within(dialog).getByLabelText("Backup file path"),
      "C:\\backups\\mig.db",
    )
    await user.click(within(dialog).getByRole("button", { name: "Preview migration" }))

    expect(await screen.findByText("Vaults to copy")).toBeInTheDocument()
    expect(service.migrationPreview).toHaveBeenCalledWith(
      expect.objectContaining({
        kind: "neon",
        allowInsecureTransport: false,
        destinationDatabaseUrl:
          "postgresql://vault@ep-test-pooler.east.aws.neon.tech/trvaru?sslmode=require",
      }),
    )
  })

  it("asks for a source connection URL when the profile is remote", () => {
    render(
      <MoveStorageDialog
        profile={{
          ...profile,
          storage: { kind: "postgresql", schema: "trvaru" },
          storagePresent: null,
        }}
        service={stubService()}
        onOpenChange={vi.fn()}
        onMigrated={vi.fn()}
      />,
    )
    expect(
      screen.getByLabelText(/Source postgresql connection URL/, {
        selector: "input",
      }),
    ).toBeInTheDocument()
  })
})
