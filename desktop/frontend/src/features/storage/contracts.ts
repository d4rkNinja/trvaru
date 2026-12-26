export type StorageRouting = {
  kind: string
  dataFile?: string | null
  database?: string | null
  databaseCollection?: string | null
  vaultCollection?: string | null
  schema?: string | null
}

export type ProfileSummary = {
  id: string
  current: boolean
  keyFile: string
  storage: StorageRouting
  databaseId?: string | null
  defaultVaultId?: string | null
  keyFilePresent: boolean
  /**
   * Verified local-file presence, or null for remote-database profiles, which a
   * list/status call never inspects. Null means "registered, reachability
   * unknown" and must never render as present.
   */
  storagePresent: boolean | null
}

export type DatabaseStatus = {
  profileId: string
  backend: string
  databaseId?: string | null
  defaultVaultId?: string | null
  storageLocation: string
  /** Null when storage was not inspected (remote datastore without a URL). */
  storagePresent: boolean | null
  databasePresent: boolean
  databaseRevision?: number | null
  vaultCount?: number | null
  malformed: boolean
  detail: string
}

export type VaultMetadata = {
  id: string
  databaseId: string
  name: string
  active: boolean
  default: boolean
  createdAt: string
  updatedAt: string
  vaultRevision: number
  databaseRevision: number
  credentialCount: number
  folderCount: number
  tagCount: number
  noteCount: number
  historyCount: number
}

export type DatabasePingResult = {
  ok: boolean
  transactionCapable: boolean
  state: "available" | "disconnected" | "not-authorized" | "invalid"
  /**
   * Backend actually checked: a datastore id ("mongodb" / "postgresql" /
   * "neon") for a remote probe, "file" for a local profile check.
   */
  backend: string
  detail: string
}

export type RegisterProfileInput = {
  profileId: string
  kind: string
  dataFile?: string | null
  database?: string | null
  databaseCollection?: string | null
  vaultCollection?: string | null
  allowInsecureTransport?: boolean | null
  keyFile: string
  passphrase: string
  databaseUrl?: string | null
  configDir?: string | null
}

export type ActiveWorkspace = {
  workspaceId: string
  path: string
  label: string
}

export type WorkspaceListEntry = {
  workspaceId: string
  label: string
  path: string
  active: boolean
  exists: boolean
  ownerKeyPresent?: boolean | null
  lastOpenedAt: string
}

export type WorkspaceInfo = {
  path: string
  workspaceId: string
  label: string
  formatVersion: number
  createdAt: string
  updatedAt: string
  active: boolean
  ownerKeyMode: string
  ownerKeyPath?: string | null
  ownerKeyPresent: boolean
  ownerKeyStatus: string
  profileId?: string | null
  databaseId?: string | null
  databaseRevision?: number | null
  vaultCount?: number | null
  storagePresent: boolean
  anchorPresent: boolean
  corrupted: boolean
  fileCount: number
  totalBytes: number
}

export type WorkspaceSummary = {
  path: string
  workspaceId: string
  label: string
  formatVersion: number
  profileId?: string | null
  databaseId?: string | null
  ownerKeyMode: string
  ownerKeyPath?: string | null
  ownerKeyPresent: boolean
  unlocked: boolean
  active: boolean
}

export type WorkspaceCheck = {
  name: string
  status: string
  detail: string
}

export type WorkspaceVerification = {
  ok: boolean
  workspaceId?: string | null
  ownerKey?: string | null
  unlocked: boolean
  authenticated: boolean
  mode: "authenticated" | "structural"
  checks: WorkspaceCheck[]
}

export type WorkspaceExport = {
  path: string
  workspaceId: string
  mode: string
  files: number
  bytes: number
  archiveBytes: number
}

/** Secret-free import receipt shared by the import UI. */
export type WorkspaceImportReceipt = {
  path: string
  workspaceId: string
  files: number
  bytes: number
  ownerKeyPresent: boolean
  keySupplied: boolean
  keyNote: string | null
  opened: boolean
  activationRequested: boolean
  activated: boolean
  status: "imported" | "imported-and-opened" | "imported-not-opened"
  activationFailure: "missing-owner-key" | "incorrect-owner-key" | "locked-owner-key" | null
}

/** Secret-free relocation receipt shared by the move UI. */
export type WorkspaceRelocationReceipt = {
  workspaceId: string
  source: string
  destination: string
  files: number
  bytes: number
  verified: boolean
  sourceRemoved: boolean
}

/** Secret-free migration receipt shared by the migrate UI. */
export type WorkspaceMigrationReceipt = {
  workspaceId: string
  path: string
  profileId: string
  databaseId: string
  vaults: number
  keyCopied: boolean
  anchorCopied: boolean
  recoveryCopied: boolean
  backupPath: string
  migrated: boolean
  alreadyMigrated: boolean
  sourcePreserved: boolean
  opened: boolean
}

export type WorkspaceOpenInput = {
  path: string
  keyPath?: string | null
  passphrase?: string | null
  vaultId?: string | null
  activate?: boolean | null
}

export interface StorageService {
  listProfiles(): Promise<ProfileSummary[]>
  profileStatus(profileId?: string | null): Promise<ProfileSummary>
  registerProfile(input: RegisterProfileInput): Promise<ProfileSummary>
  databaseStatus(): Promise<DatabaseStatus>
  pingDatabase(databaseUrl?: string): Promise<DatabasePingResult>
  useProfile(profileId: string): Promise<ProfileSummary>
  removeProfile(profileId: string): Promise<void>
  renameProfile(profileId: string, newProfileId: string): Promise<void>
  listVaults(): Promise<VaultMetadata[]>
  createVault(name: string): Promise<void>
  useVault(vaultId: string): Promise<void>
  renameVault(vaultId: string, newName: string): Promise<void>
  removeVault(vaultId: string, confirmationName: string, expectedRevision: number): Promise<void>
  pickDirectory(): Promise<string | null>
  workspaceActive(): Promise<ActiveWorkspace | null>
  workspaceList(): Promise<WorkspaceListEntry[]>
  workspaceInfo(path?: string | null): Promise<WorkspaceInfo>
  workspaceOpen(input: WorkspaceOpenInput): Promise<WorkspaceSummary>
  workspaceVerify(path?: string | null, passphrase?: string | null): Promise<WorkspaceVerification>
  workspaceSwitch(workspaceId: string): Promise<WorkspaceSummary>
  workspaceExport(input: {
    workspace?: string | null
    output: string
    mode?: string
    overwrite?: boolean
  }): Promise<WorkspaceExport>
  workspaceImport(input: {
    archive: string
    destination: string
    keyPath?: string | null
    openAfter?: boolean
  }): Promise<WorkspaceImportReceipt>
  workspaceMove(input: {
    source?: string | null
    destination: string
    removeSource?: boolean
    confirmed?: boolean
  }): Promise<WorkspaceRelocationReceipt>
  workspaceLocateKey(input: {
    workspace?: string | null
    keyPath: string
  }): Promise<{ workspaceId: string; location: string; databaseId: string; matchesWorkspace: boolean }>
  workspaceMigrate(input: {
    legacyConfigDir?: string | null
    workspacePath: string
    profileId?: string | null
    databaseUrl?: string | null
    allowInsecureTransport?: boolean
    recoveryPath?: string | null
    openAfter?: boolean
  }): Promise<WorkspaceMigrationReceipt>
  /** Preview a cross-provider storage migration; reads only. */
  migrationPreview(input: StorageMigrationInput): Promise<StorageMigrationPreview>
  /**
   * Run a confirmed storage migration. Emits `MIGRATION_PROGRESS_EVENT`
   * stages between stages; the source is never deleted.
   */
  migrationRun(input: StorageMigrationInput): Promise<StorageMigrationReceipt>
  /** Subscribe to migration stage progress. */
  subscribeMigrationProgress(
    handler: (event: StorageMigrationProgressEvent) => void,
  ): Promise<() => void>
  /**
   * Compose a `postgresql://` URL in Rust from manual fields. The result
   * embeds the password and is held in memory only.
   */
  postgresComposeUrl(input: PostgresComposeUrlInput): Promise<string>
  /**
   * Extract non-secret endpoint facts (host, database, direct/pooler) from
   * a PostgreSQL URL. Returns null when the URL is not parseable.
   */
  postgresEndpointInfo(url: string): Promise<PostgresEndpointInfo | null>
}

/** Destination datastore a profile's encrypted database can be moved to. */
export type MigrationDestinationKind = "file" | "mongodb" | "postgresql" | "neon"

/**
 * One storage-migration request. The passphrase and any connection URLs are
 * per-operation secrets: sent once for the preview or run, never persisted.
 */
export type StorageMigrationInput = {
  /** Existing profile whose routed storage is the migration source. */
  profileId: string
  /** Destination datastore. */
  kind: MigrationDestinationKind
  dataFile?: string | null
  database?: string | null
  databaseCollection?: string | null
  vaultCollection?: string | null
  schema?: string | null
  allowInsecureTransport?: boolean | null
  /** Key-file passphrase; authenticates the source snapshot. */
  passphrase: string
  /** Connection URL for a remote source profile. */
  sourceDatabaseUrl?: string | null
  /** Connection URL for a remote destination. */
  destinationDatabaseUrl?: string | null
  /** Create-only backup artifact path; required for the run. */
  backupPath?: string | null
  configDir?: string | null
}

/** Observed state of the destination namespace for this database. */
export type MigrationDestinationState = "empty" | "identical" | "conflicting"

/** Secret-free preview of a planned storage migration. */
export type StorageMigrationPreview = {
  profileId: string
  databaseId: string
  databaseRevision: number
  vaultCount: number
  encryptedBytes: number
  vaultRevisions: number[]
  destinationState: MigrationDestinationState
  destinationSummary: string
  destinationDetail: string
  previousRouting: StorageRouting
  destinationRouting: StorageRouting
}

/** Secret-free migration receipt; the source is never deleted. */
export type StorageMigrationReceipt = {
  profileId: string
  databaseId: string
  databaseRevision: number
  vaultCount: number
  encryptedBytes: number
  /** False when an interrupted earlier run already committed the import. */
  imported: boolean
  previousRouting: StorageRouting
  newRouting: StorageRouting
  backupPath: string
  backupBytes: number
  backupReadbackVerified: boolean
}

/** Stage progress emitted as `trvaru://storage-migration-progress`. */
export type StorageMigrationProgressEvent = {
  stage: string
  sequence: number
  total: number
}

export const MIGRATION_PROGRESS_EVENT = "trvaru://storage-migration-progress"

export const MIGRATION_STAGES = [
  "acquire-transition-lock",
  "authenticate-source",
  "classify-destination",
  "write-verified-backup",
  "import-snapshot",
  "verify-destination",
  "recheck-source",
  "switch-routing",
] as const

/** Non-secret fields of a manually entered PostgreSQL connection. */
export type PostgresComposeUrlInput = {
  host: string
  port?: number
  database: string
  username?: string
  /** Secret input; embedded in the composed URL and never persisted. */
  password?: string
  sslMode?: string
  sslRootCert?: string
  connectTimeoutSeconds?: number
}

/** Non-secret endpoint readout; `endpoint` distinguishes Neon's pooler. */
export type PostgresEndpointInfo = {
  host: string
  database: string
  endpoint: "direct" | "pooler"
}
