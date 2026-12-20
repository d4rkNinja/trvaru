export type StorageRouting = {
  kind: string
  dataFile?: string | null
  database?: string | null
  databaseCollection?: string | null
  vaultCollection?: string | null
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
   * Verified local-file presence, or null for MongoDB profiles, which a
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
  /** Null when storage was not inspected (MongoDB without a URI). */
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
  /** Backend actually checked: "mongodb" for a MongoDB probe, "file" for a local profile check. */
  backend: "mongodb" | "file"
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
  mongoUri?: string | null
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
  pingDatabase(mongoUri?: string): Promise<DatabasePingResult>
  useProfile(profileId: string): Promise<ProfileSummary>
  removeProfile(profileId: string): Promise<void>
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
    mongoUri?: string | null
    allowInsecureTransport?: boolean
    recoveryPath?: string | null
    openAfter?: boolean
  }): Promise<WorkspaceMigrationReceipt>
}
