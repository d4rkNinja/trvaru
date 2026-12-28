import { beforeEach, describe, expect, it, vi } from "vitest"

vi.mock("@tauri-apps/api/core", () => ({
  invoke: vi.fn(),
  isTauri: vi.fn(() => true),
}))

import { invoke } from "@tauri-apps/api/core"
import { createTauriStorageService } from "./service"

const profileFixture = {
  id: "work",
  current: true,
  keyFile: "C:\\vaults\\work.key",
  storage: { kind: "file", dataFile: "C:\\vaults\\work.vault" },
  databaseId: null,
  defaultVaultId: null,
  keyFilePresent: true,
  storagePresent: true,
}

describe("storage service profile operations", () => {
  beforeEach(() => {
    vi.mocked(invoke).mockReset()
  })

  it("profile_status invokes the exact command and returns the summary", async () => {
    vi.mocked(invoke).mockResolvedValue(profileFixture)
    const service = createTauriStorageService()
    await expect(service.profileStatus("work")).resolves.toEqual(profileFixture)
    expect(invoke).toHaveBeenCalledWith("profile_status", {
      request: { profileId: "work" },
    })
  })

  it("profile_register sends camelCase transport fields and parses the receipt", async () => {
    vi.mocked(invoke).mockResolvedValue(profileFixture)
    const service = createTauriStorageService()
    await expect(
      service.registerProfile({
        profileId: "work",
        kind: "file",
        dataFile: "C:\\vaults\\work.vault",
        keyFile: "C:\\vaults\\work.key",
        passphrase: "test-passphrase",
      }),
    ).resolves.toEqual(profileFixture)
    expect(invoke).toHaveBeenCalledWith("profile_register", {
      request: {
        profileId: "work",
        kind: "file",
        dataFile: "C:\\vaults\\work.vault",
        database: null,
        databaseCollection: null,
        vaultCollection: null,
        allowInsecureTransport: null,
        keyFile: "C:\\vaults\\work.key",
        passphrase: "test-passphrase",
        databaseUrl: null,
        configDir: null,
      },
    })
  })

  it("rejects a response that violates the secret-free contract", async () => {
    vi.mocked(invoke).mockResolvedValue({ ...profileFixture, passphrase: "leaked" })
    const service = createTauriStorageService()
    await expect(service.profileStatus("work")).rejects.toThrow(/secret-free/)
  })
})

describe("storage service migration operations", () => {
  beforeEach(() => {
    vi.mocked(invoke).mockReset()
  })

  const previewFixture = {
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

  it("migration_preview sends the full camelCase transport contract", async () => {
    vi.mocked(invoke).mockResolvedValue(previewFixture)
    const service = createTauriStorageService()
    await expect(
      service.migrationPreview({
        profileId: "work",
        kind: "postgresql",
        schema: "vault_schema",
        passphrase: "test-passphrase",
        sourceDatabaseUrl: "mongodb://source.internal/db",
        destinationDatabaseUrl: "postgresql://dest.internal/db",
      }),
    ).resolves.toEqual(previewFixture)
    expect(invoke).toHaveBeenCalledWith("migration_preview", {
      request: {
        profileId: "work",
        kind: "postgresql",
        dataFile: null,
        database: null,
        databaseCollection: null,
        vaultCollection: null,
        schema: "vault_schema",
        allowInsecureTransport: null,
        passphrase: "test-passphrase",
        sourceDatabaseUrl: "mongodb://source.internal/db",
        destinationDatabaseUrl: "postgresql://dest.internal/db",
        backupPath: null,
        configDir: null,
      },
    })
  })

  it("migration_run forwards the backup path", async () => {
    const receipt = {
      ...previewFixture,
      imported: true,
      newRouting: previewFixture.destinationRouting,
      backupPath: "C:\\backups\\mig.db",
      backupBytes: 5000,
      backupReadbackVerified: true,
    }
    vi.mocked(invoke).mockResolvedValue(receipt)
    const service = createTauriStorageService()
    await expect(
      service.migrationRun({
        profileId: "work",
        kind: "file",
        dataFile: "C:\\vaults\\moved.vault",
        passphrase: "test-passphrase",
        backupPath: "C:\\backups\\mig.db",
      }),
    ).resolves.toEqual(receipt)
    expect(invoke).toHaveBeenCalledWith("migration_run", {
      request: expect.objectContaining({
        kind: "file",
        dataFile: "C:\\vaults\\moved.vault",
        backupPath: "C:\\backups\\mig.db",
      }),
    })
  })

  it("postgres_compose_url returns the composed URL", async () => {
    vi.mocked(invoke).mockResolvedValue({ url: "postgresql://u@h:5432/db" })
    const service = createTauriStorageService()
    await expect(
      service.postgresComposeUrl({ host: "h", database: "db" }),
    ).resolves.toBe("postgresql://u@h:5432/db")
    expect(invoke).toHaveBeenCalledWith("postgres_compose_url", {
      request: { host: "h", database: "db" },
    })
  })
})
