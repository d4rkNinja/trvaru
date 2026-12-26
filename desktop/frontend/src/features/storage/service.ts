import { invoke as tauriInvoke, isTauri } from "@tauri-apps/api/core"
import { listen as tauriListen } from "@tauri-apps/api/event"
import type {
  DatabasePingResult,
  DatabaseStatus,
  PostgresEndpointInfo,
  ProfileSummary,
  RegisterProfileInput,
  StorageMigrationInput,
  StorageMigrationPreview,
  StorageMigrationProgressEvent,
  StorageMigrationReceipt,
  StorageService,
  VaultMetadata,
} from "./contracts"
import { MIGRATION_PROGRESS_EVENT } from "./contracts"

function unavailable(): never {
  throw new Error("The Trvaru backend is not connected to this window.")
}

async function invoke<T>(command: string, args?: Record<string, unknown>): Promise<T> {
  if (!isTauri()) unavailable()
  return (await tauriInvoke(command, args)) as T
}

function profileSummary(value: unknown, operation: string): ProfileSummary {
  const record = value as Record<string, unknown> | null
  if (
    record === null ||
    typeof record !== "object" ||
    typeof record.id !== "string" ||
    typeof record.current !== "boolean" ||
    typeof record.keyFile !== "string" ||
    typeof record.storage !== "object" ||
    record.storage === null ||
    typeof record.keyFilePresent !== "boolean" ||
    // Null is valid: remote-database profiles are registered but uninspected.
    !(typeof record.storagePresent === "boolean" || record.storagePresent === null)
  ) {
    throw new Error(`The ${operation} response was malformed.`)
  }
  // The Rust transport is secret-free by construction; refuse to surface a
  // response that violates that contract instead of rendering it.
  if ("passphrase" in record || "databaseUrl" in record) {
    throw new Error(`The ${operation} response violated the secret-free contract.`)
  }
  return value as ProfileSummary
}

function migrationRequestArgs(input: StorageMigrationInput) {
  return {
    profileId: input.profileId,
    kind: input.kind,
    dataFile: input.dataFile ?? null,
    database: input.database ?? null,
    databaseCollection: input.databaseCollection ?? null,
    vaultCollection: input.vaultCollection ?? null,
    schema: input.schema ?? null,
    allowInsecureTransport: input.allowInsecureTransport ?? null,
    passphrase: input.passphrase,
    sourceDatabaseUrl: input.sourceDatabaseUrl ?? null,
    destinationDatabaseUrl: input.destinationDatabaseUrl ?? null,
    backupPath: input.backupPath ?? null,
    configDir: input.configDir ?? null,
  }
}

export function createTauriStorageService(): StorageService {
  return {
    listProfiles: () => invoke<ProfileSummary[]>("profile_list"),
    async profileStatus(profileId) {
      const value: unknown = await invoke("profile_status", {
        request: { profileId: profileId ?? null },
      })
      return profileSummary(value, "profile_status")
    },
    async registerProfile(input: RegisterProfileInput) {
      const value: unknown = await invoke("profile_register", {
        request: {
          profileId: input.profileId,
          kind: input.kind,
          dataFile: input.dataFile ?? null,
          database: input.database ?? null,
          databaseCollection: input.databaseCollection ?? null,
          vaultCollection: input.vaultCollection ?? null,
          allowInsecureTransport: input.allowInsecureTransport ?? null,
          keyFile: input.keyFile,
          passphrase: input.passphrase,
          databaseUrl: input.databaseUrl ?? null,
          configDir: input.configDir ?? null,
        },
      })
      return profileSummary(value, "profile_register")
    },
    databaseStatus: () => invoke<DatabaseStatus>("database_status"),
    async pingDatabase(databaseUrl?: string) {
      return await invoke<DatabasePingResult>("database_ping", {
        request: {
          databaseUrl: databaseUrl ?? null,
          allowInsecureTransport: false,
        },
      })
    },
    async useProfile(profileId) {
      return await invoke<ProfileSummary>("profile_use", { request: { profileId } })
    },
    async removeProfile(profileId) {
      await invoke("profile_remove", { request: { profileId } })
    },
    async renameProfile(profileId, newProfileId) {
      await invoke("profile_rename", { request: { profileId, newProfileId } })
    },
    async migrationPreview(input) {
      return await invoke<StorageMigrationPreview>("migration_preview", {
        request: migrationRequestArgs(input),
      })
    },
    async migrationRun(input) {
      return await invoke<StorageMigrationReceipt>("migration_run", {
        request: migrationRequestArgs(input),
      })
    },
    async subscribeMigrationProgress(handler) {
      if (!isTauri()) unavailable()
      return await tauriListen<StorageMigrationProgressEvent>(
        MIGRATION_PROGRESS_EVENT,
        (event) => handler(event.payload),
      )
    },
    async postgresComposeUrl(input) {
      const result = await invoke<{ url: string }>("postgres_compose_url", {
        request: input,
      })
      return result.url
    },
    async postgresEndpointInfo(url) {
      return await invoke<PostgresEndpointInfo | null>("postgres_endpoint_info", {
        request: { url },
      })
    },
    listVaults: () => invoke<VaultMetadata[]>("vault_admin_list"),
    async createVault(name) {
      await invoke("vault_admin_create", { request: { name } })
    },
    async useVault(vaultId) {
      await invoke("vault_admin_use", { request: { vaultId } })
    },
    async renameVault(vaultId, newName) {
      await invoke("vault_admin_rename", { request: { vaultId, newName } })
    },
    async removeVault(vaultId, confirmationName, expectedRevision) {
      await invoke("vault_admin_remove", {
        request: {
          vaultId,
          confirmationName,
          expectedVaultRevision: expectedRevision,
        },
      })
    },
    pickDirectory: () => invoke<string | null>("onboarding_pick_directory"),
    workspaceActive: () => invoke("workspace_active"),
    workspaceList: () => invoke("workspace_list"),
    workspaceInfo: (path) => invoke("workspace_info", { request: { path: path ?? null } }),
    workspaceOpen: (input) =>
      invoke("workspace_open", {
        request: {
          path: input.path,
          keyPath: input.keyPath ?? null,
          passphrase: input.passphrase ?? null,
          vaultId: input.vaultId ?? null,
          activate: input.activate ?? null,
        },
      }),
    workspaceVerify: (path, passphrase) =>
      invoke("workspace_verify", {
        request: { path: path ?? null, passphrase: passphrase ?? null },
      }),
    workspaceSwitch: (workspaceId) =>
      invoke("workspace_switch", { request: { workspaceId } }),
    workspaceExport: (input) =>
      invoke("workspace_export", {
        request: {
          workspace: input.workspace ?? null,
          output: input.output,
          mode: input.mode ?? "encrypted",
          overwrite: input.overwrite ?? false,
        },
      }),
    workspaceImport: (input) =>
      invoke("workspace_import", {
        request: {
          archive: input.archive,
          destination: input.destination,
          openAfter: input.openAfter ?? false,
          keyPath: input.keyPath ?? null,
        },
      }),
    workspaceMove: (input) =>
      invoke("workspace_move", {
        request: {
          source: input.source ?? null,
          destination: input.destination,
          removeSource: input.removeSource ?? false,
          confirmed: input.confirmed ?? false,
        },
      }),
    workspaceLocateKey: (input) =>
      invoke("workspace_locate_key", {
        request: {
          workspace: input.workspace ?? null,
          keyPath: input.keyPath,
        },
      }),
    workspaceMigrate: (input) =>
      invoke("workspace_migrate", {
        request: {
          legacyConfigDir: input.legacyConfigDir ?? null,
          workspacePath: input.workspacePath,
          profileId: input.profileId ?? null,
          databaseUrl: input.databaseUrl ?? null,
          allowInsecureTransport: input.allowInsecureTransport ?? false,
          recoveryPath: input.recoveryPath ?? null,
          openAfter: input.openAfter ?? false,
        },
      }),
  }
}
