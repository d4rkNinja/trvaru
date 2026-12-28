export const ONBOARDING_OPERATIONS = {
  status: "onboarding_status",
  defaults: "onboarding_defaults",
  validateStorage: "onboarding_validate_storage",
  testConnection: "onboarding_test_connection",
  generatePassphrase: "onboarding_generate_passphrase",
  validatePassphrase: "onboarding_validate_passphrase",
  validateVault: "onboarding_validate_vault",
  validateRecovery: "onboarding_validate_recovery",
  preview: "onboarding_preview",
  initialize: "onboarding_initialize",
  cancelInitialization: "onboarding_cancel_initialization",
  inspectIncomplete: "onboarding_inspect_incomplete",
} as const

export const ONBOARDING_PICKER_OPERATIONS = {
  pickDirectory: "onboarding_pick_directory",
  pickFile: "onboarding_pick_file",
} as const

/**
 * Provider-agnostic PostgreSQL URL helpers shared by the storage step's
 * manual-fields mode and the Neon endpoint readout. URL assembly happens in
 * Rust so the webview never builds a credential-bearing string itself.
 */
export const POSTGRES_OPERATIONS = {
  composeUrl: "postgres_compose_url",
  endpointInfo: "postgres_endpoint_info",
} as const

/** Non-secret fields of a manually entered PostgreSQL connection. */
export interface PostgresComposeUrlRequest {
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

export interface PostgresComposeUrlResult {
  /** Secret output: the assembled URL contains the password. */
  url: string
}

export interface PostgresEndpointInfoRequest {
  /** Secret input; parsed in memory only. */
  url: string
}

/** Non-secret endpoint readout; `endpoint` distinguishes Neon's pooler. */
export interface PostgresEndpointInfoResult {
  host: string
  database: string
  endpoint: "direct" | "pooler"
}

export const ONBOARDING_PROGRESS_EVENT = "onboarding://progress"

export const ONBOARDING_PROGRESS_STAGES = [
  "validating-configuration",
  "preparing-protected-storage",
  "generating-encryption-keys",
  "creating-owner-key",
  "creating-encrypted-database",
  "creating-vault",
  "preparing-recovery-kit",
  "verifying-initialization",
  "publishing-configuration",
  "completing-setup",
] as const

export type OnboardingOperationName =
  (typeof ONBOARDING_OPERATIONS)[keyof typeof ONBOARDING_OPERATIONS]

export type OnboardingProgressStage =
  (typeof ONBOARDING_PROGRESS_STAGES)[number]

export type OnboardingStorageType =
  | "local"
  | "mongodb"
  | "postgresql"
  | "neon"

export interface OnboardingLocalStorageConfig {
  type: "local"
  dataFile: string
}

export interface OnboardingMongoStorageConfig {
  type: "mongodb"
  database: string
  databaseCollection: string
  vaultCollection: string
  allowInsecureTransport: boolean
}

export interface OnboardingPostgresStorageConfig {
  type: "postgresql"
  schema: string
  allowInsecureTransport: boolean
}

export interface OnboardingNeonStorageConfig {
  type: "neon"
  schema: string
  allowInsecureTransport: boolean
}

export type OnboardingRemoteStorageConfig =
  | OnboardingMongoStorageConfig
  | OnboardingPostgresStorageConfig
  | OnboardingNeonStorageConfig

export type OnboardingStorageConfig =
  | OnboardingLocalStorageConfig
  | OnboardingRemoteStorageConfig

export interface OnboardingVaultMetadata {
  name: string
}

/**
 * Secret fields in this request are intentionally narrow. They may be sent only
 * to onboarding_validate/initialize operations that require them and must never
 * be persisted by the frontend.
 */
export interface OnboardingInitializationRequest {
  /** True only when adding a profile beside an existing installation. */
  additionalProfile?: boolean
  profileId: string
  storage: OnboardingStorageConfig
  keyFile: string
  recoveryFile: string
  vault: OnboardingVaultMetadata
  masterPassphrase: string
  masterPassphraseConfirmation: string
  recoveryPassphrase: string
  recoveryPassphraseConfirmation: string
  databaseUrl?: string
  configDir?: string
}

export interface OnboardingStatusRequest {
  profileId?: string
}

export interface OnboardingDefaultsRequest {
  profileId?: string
}

export interface OnboardingValidateStorageRequest {
  storage: OnboardingStorageConfig
  databaseUrl?: string
  /**
   * File destinations validated alongside storage before any secret step.
   * The engine proves them vacant and creatably parented (application-owned
   * default chains included) so an unusable path fails on the Storage step,
   * never after passphrase entry.
   */
  keyFile?: string
  recoveryFile?: string
}

export interface OnboardingTestConnectionRequest {
  storage: OnboardingRemoteStorageConfig
  databaseUrl: string
}

export interface OnboardingValidatePassphraseRequest {
  passphrase: string
  passphraseConfirmation: string
}

export interface OnboardingGeneratePassphraseRequest {
  /** Memorable 8-character base word made of letters or digits. */
  reference: string
  length: number
}

export interface OnboardingGeneratePassphraseResult {
  passphrase: string
}

export interface OnboardingValidateVaultRequest {
  vault: OnboardingVaultMetadata
}

export interface OnboardingValidateRecoveryRequest {
  recoveryFile: string
  masterPassphrase: string
  recoveryPassphrase: string
  recoveryPassphraseConfirmation: string
}

export type OnboardingPreviewRequest = OnboardingInitializationRequest
export interface OnboardingInitializeRequest extends OnboardingInitializationRequest {
  /** Non-secret correlation identifier generated by the invoking webview operation. */
  operationId: string
}

export interface OnboardingInspectIncompleteRequest {
  profileId?: string
  storage?: OnboardingStorageConfig
  keyFile?: string
  recoveryFile?: string
  configDir?: string
  /** Secret, in-memory-only server inspection credential for remote storage. */
  databaseUrl?: string
}

export interface OnboardingValidationIssue {
  field: string
  code: string
  message: string
}

export interface OnboardingValidationResult {
  valid: boolean
  issues: OnboardingValidationIssue[]
}

export type OnboardingPassphraseStrengthLabel =
  | "very-weak"
  | "weak"
  | "fair"
  | "strong"
  | "excellent"

export interface OnboardingPassphraseStrength {
  score: 0 | 1 | 2 | 3 | 4
  label: OnboardingPassphraseStrengthLabel
  feedback: string[]
}

export interface OnboardingPassphraseValidationResult
  extends OnboardingValidationResult {
  strength: OnboardingPassphraseStrength | null
}

export interface OnboardingConnectionTestResult {
  connected: boolean
  transactionCapable: boolean
  /**
   * Typed probe state from the engine ("available", "timeout",
   * "tlsFailure", "notAuthorized", "databaseMissing", "permissionDenied",
   * "disconnected", …) for actionable connection-test feedback.
   */
  state: string
  /** Sanitized probe detail; never contains the URL or credentials. */
  detail: string
}

export interface OnboardingPreviewPlan {
  profileId: string
  storageType: OnboardingStorageType
  storageLocation: string
  keyFile: string
  recoveryFile: string
  vaultName: string
}

export interface OnboardingPreviewResult extends OnboardingValidationResult {
  plan: OnboardingPreviewPlan | null
}

export interface OnboardingInitializationVerification {
  keyFileAuthenticated: boolean
  datastoreReadbackAuthenticated: boolean
  recoveryKitAuthenticated: boolean
  profileSelected: boolean
}

export interface OnboardingInitializationResult {
  /** True only when this setup made the new profile current. */
  becameCurrent?: boolean
  status: "completed"
  /**
   * How the vault became available. "created" means onboarding initialized a
   * new vault; "registered" means an already-initialized vault was bound to
   * a profile after proving owner-key access. Absent in older backends.
   */
  outcome?: "created" | "registered"
  profileId: string
  databaseId: string
  vaultId: string
  storageType: OnboardingStorageType
  storageLocation: string
  keyFile: string
  recoveryFile: string
  recoveryReady: boolean
  verification: OnboardingInitializationVerification
}

/**
 * Registers a profile for an already-initialized vault. The passphrase is a
 * per-operation secret: it proves the owner key file opens and binds to the
 * database in the selected storage, and is never persisted by the frontend.
 */
export interface OnboardingRegisterExistingRequest {
  profileId: string
  storage: OnboardingStorageConfig
  keyFile: string
  passphrase: string
  databaseUrl?: string
}

/**
 * Imports a Trvaru workspace export archive into a vacant destination via
 * the workspace engine (`workspace_import`). The archive is a portable ZIP
 * produced by Settings → Export; the destination must not exist. Onboarding
 * never sets `openAfter`: after unpacking, the user proves the master
 * passphrase against the imported owner key through the existing-vault
 * registration path, so this request carries no secret.
 */
export interface OnboardingImportWorkspaceRequest {
  archive: string
  destination: string
}

/** Secret-free import receipt (mirrors the workspace IPC DTO). */
export interface OnboardingImportWorkspaceReceipt {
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

export interface OnboardingStatusResult {
  state: "not-configured" | "configured" | "incomplete"
  canInitialize: boolean
  canAddProfile?: boolean
  profileId?: string
  profiles?: string[]
  /**
   * Whether the current profile's local vault file / owner key file were
   * verified present on disk by the engine. `false` means a profile exists
   * but the file is not on this computer — setup must say so instead of
   * claiming the installation is usable. Absent when not applicable
   * (remote datastore routing or no resolved profile).
   */
  storageFilePresent?: boolean
  keyFilePresent?: boolean
  message?: string
}

export interface OnboardingMongoDefaults {
  database: string
  databaseCollection: string
  vaultCollection: string
  allowInsecureTransport: boolean
}

export interface OnboardingPostgresDefaults {
  schema: string
}

export interface OnboardingDefaultsResult {
  profileId: string
  storage: OnboardingStorageConfig
  mongodb?: OnboardingMongoDefaults
  postgres?: OnboardingPostgresDefaults
  keyFile: string
  recoveryFile: string
  vault: OnboardingVaultMetadata
}

export interface OnboardingIncompleteArtifact {
  path: string
  artifactKind: string
  kind: string
  consistency: "consistent" | "inconsistent" | "unknown"
}

export type OnboardingRemoteServerState =
  | "not-applicable"
  | "unknown-uri-absent"
  | "unknown-identity-unavailable"
  | "conflicting-database-identities"
  | "unknown-inaccessible"
  | "absent"
  | "revision-0"
  | "revision-1"
  | "revision-2"
  | "malformed"
  | "mismatched"
  | "multiple-or-ambiguous"

export interface OnboardingRemoteServerInspection {
  state: OnboardingRemoteServerState
  databaseRevision: number | null
  databaseRecordsObserved: number | null
  malformedDatabaseRecordsObserved: number | null
  vaultRecordsObserved: number | null
  malformedVaultRecordsObserved: number | null
  consistency: "consistent" | "inconsistent" | "unknown"
}

export interface OnboardingIncompleteInspectionResult {
  state: "none" | "incomplete" | "ambiguous"
  retrySafe: boolean
  artifacts: OnboardingIncompleteArtifact[]
  guidance: string[]
  remoteServer?: OnboardingRemoteServerInspection
}

export interface OnboardingProgressEventPayload {
  operationId: string
  stage: OnboardingProgressStage
  index: number
  total: number
  message: string
}

export type OnboardingFailureCategory =
  | "validation"
  | "existing-installation"
  | "unsafe-destination"
  | "connection"
  | "unsupported-storage"
  | "authentication"
  | "cancelled"
  | "conflict"
  | "incomplete"
  | "ambiguous"
  | "storage"
  | "not-found"
  | "internal"

export type OnboardingClientErrorCategory =
  | OnboardingFailureCategory
  | "backend-unavailable"

export type OnboardingFilePickPurpose =
  | "local-data-file"
  | "owner-key-file"
  | "recovery-kit-file"
  | "workspace-archive-file"

export type OnboardingDirectoryPickPurpose =
  | "local-storage-directory"
  | "configuration-directory"

export interface OnboardingPickFileRequest {
  purpose: OnboardingFilePickPurpose
  defaultPath?: string
  /** Save is the historical artifact-creation default; open selects an existing file. */
  mode?: "open" | "save"
}

export interface OnboardingPickDirectoryRequest {
  purpose: OnboardingDirectoryPickPurpose
  defaultPath?: string
}

export interface OnboardingPickPathResult {
  path: string | null
}
