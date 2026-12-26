import type {
  OnboardingDraft,
  OnboardingInitializationRequest,
  OnboardingRegisterExistingRequest,
  OnboardingSecretDraft,
  OnboardingStorageConfig,
  PostgresComposeUrlRequest,
} from "../contracts"

export function buildStorageConfig(
  draft: OnboardingDraft,
): OnboardingStorageConfig {
  if (draft.storageType === "local") {
    return {
      type: "local",
      dataFile: draft.localDataFile,
    }
  }
  if (draft.storageType === "postgresql") {
    return {
      type: "postgresql",
      schema: draft.postgresSchema,
      allowInsecureTransport: draft.postgresAllowInsecureTransport,
    }
  }
  if (draft.storageType === "neon") {
    return {
      type: "neon",
      schema: draft.neonSchema,
      // Neon transport policy requires TLS regardless; the flag stays false
      // so a stale insecure opt-in can never be replayed against it.
      allowInsecureTransport: false,
    }
  }

  return {
    type: "mongodb",
    database: draft.mongoDatabase,
    databaseCollection: draft.mongoDatabaseCollection,
    vaultCollection: draft.mongoVaultCollection,
    allowInsecureTransport: draft.mongoAllowInsecureTransport,
  }
}

/** Manual-fields PostgreSQL entry resolved into parts for engine URL assembly. */
export function buildPostgresUrlParts(
  draft: OnboardingDraft,
  secrets: OnboardingSecretDraft,
): PostgresComposeUrlRequest | null {
  const port = draft.postgresPort.trim()
  const timeout = draft.postgresConnectTimeout.trim()
  const parsedPort = port.length === 0 ? undefined : Number.parseInt(port, 10)
  const parsedTimeout =
    timeout.length === 0 ? undefined : Number.parseInt(timeout, 10)
  if (
    (parsedPort !== undefined &&
      (!Number.isSafeInteger(parsedPort) || parsedPort < 1 || parsedPort > 65535)) ||
    (parsedTimeout !== undefined &&
      (!Number.isSafeInteger(parsedTimeout) || parsedTimeout < 0 || parsedTimeout > 600))
  ) {
    return null
  }
  return {
    host: draft.postgresHost.trim(),
    ...(parsedPort === undefined ? {} : { port: parsedPort }),
    database: draft.postgresDatabase.trim(),
    ...(draft.postgresUsername.trim().length === 0
      ? {}
      : { username: draft.postgresUsername.trim() }),
    ...(secrets.postgresPassword.length === 0
      ? {}
      : { password: secrets.postgresPassword }),
    sslMode: draft.postgresSslMode,
    ...(draft.postgresCaCertPath.trim().length === 0
      ? {}
      : { sslRootCert: draft.postgresCaCertPath.trim() }),
    ...(parsedTimeout === undefined
      ? {}
      : { connectTimeoutSeconds: parsedTimeout }),
  }
}

export function buildInitializationRequest(
  draft: OnboardingDraft,
  secrets: OnboardingSecretDraft,
  databaseUrl?: string,
): OnboardingInitializationRequest {
  const storage = buildStorageConfig(draft)
  const url = databaseUrl ?? secrets.databaseUrl
  return {
    ...(draft.additionalProfile ? { additionalProfile: true } : {}),
    profileId: draft.profileId,
    storage,
    keyFile: draft.keyFile,
    recoveryFile: draft.recoveryFile,
    vault: { name: draft.vaultName },
    masterPassphrase: secrets.masterPassphrase,
    masterPassphraseConfirmation: secrets.masterPassphraseConfirmation,
    recoveryPassphrase: secrets.recoveryPassphrase,
    recoveryPassphraseConfirmation: secrets.recoveryPassphraseConfirmation,
    ...(storage.type !== "local" && url.length > 0
      ? { databaseUrl: url }
      : {}),
  }
}

/**
 * Builds the existing-vault registration request. The existing master
 * passphrase is sent once, as-is: registration only proves it opens the
 * supplied owner key file; no replacement passphrase is created.
 */
export function buildRegisterExistingRequest(
  draft: OnboardingDraft,
  secrets: OnboardingSecretDraft,
  databaseUrl?: string,
): OnboardingRegisterExistingRequest {
  const storage = buildStorageConfig(draft)
  const url = databaseUrl ?? secrets.databaseUrl
  return {
    profileId: draft.profileId,
    storage,
    keyFile: draft.keyFile,
    passphrase: secrets.masterPassphrase,
    ...(storage.type !== "local" && url.length > 0
      ? { databaseUrl: url }
      : {}),
  }
}

export function createOnboardingOperationId(): string {
  const cryptography = globalThis.crypto
  if (typeof cryptography?.randomUUID === "function") {
    return cryptography.randomUUID()
  }
  if (typeof cryptography?.getRandomValues === "function") {
    const bytes = new Uint8Array(16)
    cryptography.getRandomValues(bytes)
    bytes[6] = (bytes[6] & 0x0f) | 0x40
    bytes[8] = (bytes[8] & 0x3f) | 0x80
    const hex = Array.from(bytes, (byte) => byte.toString(16).padStart(2, "0"))
    return `${hex.slice(0, 4).join("")}-${hex.slice(4, 6).join("")}-${hex
      .slice(6, 8)
      .join("")}-${hex.slice(8, 10).join("")}-${hex.slice(10, 16).join("")}`
  }
  throw new Error("Cryptographically secure operation identifiers are unavailable")
}
