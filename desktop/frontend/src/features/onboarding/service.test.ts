import { describe, expect, it, vi } from "vitest"

import type {
  OnboardingInitializationRequest,
  OnboardingInitializeRequest,
} from "./contracts"
import { createTauriOnboardingService } from "./service"
import { completedInitializationResult } from "@/test/mock-onboarding-service"

const request: OnboardingInitializationRequest = {
  profileId: "default",
  storage: { type: "local", dataFile: "/tmp/trvaru/container.kvx" },
  keyFile: "/tmp/trvaru/owner.key",
  recoveryFile: "/tmp/trvaru/recovery.kvx",
  vault: { name: "Personal" },
  masterPassphrase: "master-secret-sentinel",
  masterPassphraseConfirmation: "master-secret-sentinel",
  recoveryPassphrase: "recovery-secret-sentinel",
  recoveryPassphraseConfirmation: "recovery-secret-sentinel",
}
const initializeRequest: OnboardingInitializeRequest = {
  ...request,
  operationId: "01234567-89ab-cdef-0123-456789abcdef",
}

describe("typed onboarding service transport", () => {
  it("invokes the exact initialization operation with one camelCase request envelope", async () => {
    const invokeFn = vi.fn(async () => completedInitializationResult)
    const service = createTauriOnboardingService({
      invokeFn: invokeFn as never,
      isTauriFn: () => true,
    })

    await expect(service.initialize(initializeRequest)).resolves.toEqual(
      completedInitializationResult,
    )
    expect(invokeFn).toHaveBeenCalledTimes(1)
    expect(invokeFn).toHaveBeenCalledWith("onboarding_initialize", {
      request: initializeRequest,
    })
  })

  it("uses only the narrow progress event and ignores payloads outside the contract", async () => {
    const listenerBox: {
      current: ((event: { payload: unknown }) => void) | null
    } = { current: null }
    const listenFn = vi.fn(
      async (_event: string, callback: (event: { payload: unknown }) => void) => {
        listenerBox.current = callback
        return () => {}
      },
    )
    const progressHandler = vi.fn()
    const service = createTauriOnboardingService({
      listenFn: listenFn as never,
      isTauriFn: () => true,
    })

    await service.subscribeProgress(progressHandler)
    expect(listenFn).toHaveBeenCalledWith(
      "onboarding://progress",
      expect.any(Function),
    )
    expect(listenerBox.current).not.toBeNull()

    listenerBox.current?.({
      payload: {
        operationId: initializeRequest.operationId,
        stage: "creating-vault",
        index: 6,
        total: 10,
        message: "Creating vault",
      },
    })
    listenerBox.current?.({
      payload: {
        operationId: initializeRequest.operationId,
        stage: "creating-vault",
        index: 6,
        total: 10,
        message: "Creating vault",
        secret: "master-secret-sentinel",
      },
    })

    expect(progressHandler).toHaveBeenCalledTimes(1)
    expect(progressHandler).toHaveBeenCalledWith({
      operationId: initializeRequest.operationId,
      stage: "creating-vault",
      index: 6,
      total: 10,
      message: "Creating vault",
    })
  })

  it("invokes the exact cancellation operation without a request envelope or secret-bearing state", async () => {
    const invokeFn = vi.fn(async () => null)
    const service = createTauriOnboardingService({
      invokeFn: invokeFn as never,
      isTauriFn: () => true,
    })

    await expect(service.cancelInitialization()).resolves.toBeUndefined()
    expect(invokeFn).toHaveBeenCalledTimes(1)
    expect(invokeFn).toHaveBeenCalledWith("onboarding_cancel_initialization")
  })

  it("rejects an unexpected cancellation response instead of treating it as cancellation evidence", async () => {
    const invokeFn = vi.fn(async () => ({ cancelled: true }))
    const service = createTauriOnboardingService({
      invokeFn: invokeFn as never,
      isTauriFn: () => true,
    })

    await expect(service.cancelInitialization()).rejects.toMatchObject({
      category: "internal",
      code: "MALFORMED_RESPONSE",
    })
  })

  it("fails closed as backend-unavailable outside Tauri without invoking commands", async () => {
    const invokeFn = vi.fn()
    const service = createTauriOnboardingService({
      invokeFn: invokeFn as never,
      isTauriFn: () => false,
    })

    await expect(service.status()).rejects.toMatchObject({
      category: "backend-unavailable",
    })
    expect(invokeFn).not.toHaveBeenCalled()
  })

type ServiceUnderTest = ReturnType<typeof createTauriOnboardingService>
type ServiceCall = (service: ServiceUnderTest) => Promise<unknown>

function serviceReturning(response: unknown): ServiceUnderTest {
  return createTauriOnboardingService({
    invokeFn: vi.fn(async () => response) as never,
    isTauriFn: () => true,
  })
}

async function expectMalformedResponse(
  call: ServiceCall,
  response: unknown,
): Promise<void> {
  await expect(call(serviceReturning(response))).rejects.toMatchObject({
    category: "internal",
    code: "MALFORMED_RESPONSE",
  })
}

function omitKey(value: object, key: string): unknown {
  const copy: Record<string, unknown> = { ...value }
  delete copy[key]
  return copy
}

function withExtraKey(value: unknown): unknown {
  return { ...(value as Record<string, unknown>), unexpectedTransportField: true }
}

const validValidation = { valid: true, issues: [] }
const validValidationWithIssue = {
  valid: false,
  issues: [{ field: "field", code: "invalid", message: "Safe validation feedback" }],
}
const validPassphraseValidation = {
  valid: true,
  issues: [],
  strength: { score: 3, label: "strong", feedback: ["Use a unique passphrase."] },
}
const validConnection = {
  connected: true,
  transactionCapable: true,
  state: "available",
  detail: "server answered ping",
}
const validStatus = {
  state: "not-configured",
  canInitialize: true,
  profileId: "default",
  message: "No existing installation was detected.",
}
const validConfiguredStatus = {
  state: "configured",
  canInitialize: true,
  canAddProfile: true,
  profileId: "default",
  profiles: ["default"],
  message: "Trvaru is already configured. You can add another profile without overwriting it.",
}
const validDefaults = {
  profileId: "default",
  storage: { type: "local", dataFile: "/tmp/trvaru/container.kvx" },
  keyFile: "/tmp/trvaru/owner.key",
  recoveryFile: "/tmp/trvaru/recovery.kvx",
  vault: { name: "Personal" },
}
const validPreview = {
  valid: true,
  issues: [],
  plan: {
    profileId: "default",
    storageType: "local",
    storageLocation: "/tmp/trvaru/container.kvx",
    keyFile: "/tmp/trvaru/owner.key",
    recoveryFile: "/tmp/trvaru/recovery.kvx",
    vaultName: "Personal",
  },
}
const validIncomplete = {
  state: "none",
  retrySafe: false,
  artifacts: [
    {
      path: "/tmp/trvaru/owner.key",
      artifactKind: "owner-key-file",
      kind: "protected-file",
      consistency: "consistent",
    },
  ],
  guidance: ["No incomplete artifacts were found."],
  remoteServer: {
    state: "revision-2",
    databaseRevision: 2,
    databaseRecordsObserved: 1,
    malformedDatabaseRecordsObserved: 0,
    vaultRecordsObserved: 1,
    malformedVaultRecordsObserved: 0,
    consistency: "consistent",
  },
}
const validPick = { path: "/tmp/trvaru/owner.key" }

const localStorageRequest = {
  storage: { type: "local" as const, dataFile: "/tmp/trvaru/container.kvx" },
}
const mongoStorage = {
  type: "mongodb" as const,
  database: "trvaru",
  databaseCollection: "databases",
  vaultCollection: "vaults",
  allowInsecureTransport: false,
}

const parserCases: Array<{
  name: string
  call: ServiceCall
  valid: unknown
  missing: unknown
  wrongType: unknown
  oversized?: unknown
  control?: unknown
}> = [
  {
    name: "status",
    call: (service) => service.status(),
    valid: validStatus,
    missing: omitKey(validStatus, "state"),
    wrongType: { ...validStatus, state: 3 },
    oversized: { ...validStatus, profileId: "x".repeat(1025) },
    control: { ...validStatus, message: "bad\u0001message" },
  },
  {
    name: "defaults",
    call: (service) => service.defaults(),
    valid: validDefaults,
    missing: omitKey(validDefaults, "profileId"),
    wrongType: { ...validDefaults, profileId: 3 },
    oversized: { ...validDefaults, keyFile: "x".repeat(1025) },
    control: { ...validDefaults, recoveryFile: "bad\u0007path" },
  },
  {
    name: "validateStorage",
    call: (service) => service.validateStorage(localStorageRequest),
    valid: validValidationWithIssue,
    missing: omitKey(validValidationWithIssue, "valid"),
    wrongType: { ...validValidationWithIssue, valid: "true" },
    oversized: {
      valid: false,
      issues: [{ field: "x".repeat(161), code: "invalid", message: "Safe" }],
    },
    control: {
      valid: false,
      issues: [{ field: "field", code: "invalid", message: "bad\u0001message" }],
    },
  },
  {
    name: "testConnection",
    call: (service) =>
      service.testConnection({ storage: mongoStorage, databaseUrl: "mongodb://localhost/test" }),
    valid: validConnection,
    missing: omitKey(validConnection, "connected"),
    wrongType: { ...validConnection, connected: "true" },
  },
  {
    name: "validatePassphrase",
    call: (service) =>
      service.validatePassphrase({
        passphrase: "master-secret-sentinel",
        passphraseConfirmation: "master-secret-sentinel",
      }),
    valid: validPassphraseValidation,
    missing: omitKey(validPassphraseValidation, "strength"),
    wrongType: { ...validPassphraseValidation, strength: "strong" },
    oversized: {
      ...validPassphraseValidation,
      strength: { score: 3, label: "strong", feedback: ["x".repeat(241)] },
    },
    control: {
      ...validPassphraseValidation,
      strength: { score: 3, label: "strong", feedback: ["bad\u0001feedback"] },
    },
  },
  {
    name: "validateVault",
    call: (service) => service.validateVault({ vault: { name: "Personal" } }),
    valid: validValidation,
    missing: omitKey(validValidation, "issues"),
    wrongType: { ...validValidation, issues: {} },
  },
  {
    name: "validateRecovery",
    call: (service) =>
      service.validateRecovery({
        recoveryFile: "/tmp/trvaru/recovery.kvx",
        masterPassphrase: "master-secret-sentinel",
        recoveryPassphrase: "recovery-secret-sentinel",
        recoveryPassphraseConfirmation: "recovery-secret-sentinel",
      }),
    valid: validPassphraseValidation,
    missing: omitKey(validPassphraseValidation, "strength"),
    wrongType: {
      ...validPassphraseValidation,
      strength: { score: "3", label: "strong", feedback: [] },
    },
  },
  {
    name: "preview",
    call: (service) => service.preview(request),
    valid: validPreview,
    missing: omitKey(validPreview, "plan"),
    wrongType: { ...validPreview, plan: "local" },
    oversized: {
      ...validPreview,
      plan: { ...validPreview.plan, vaultName: "x".repeat(257) },
    },
    control: {
      ...validPreview,
      plan: { ...validPreview.plan, keyFile: "bad\u0001path" },
    },
  },
  {
    name: "initialize",
    call: (service) => service.initialize(initializeRequest),
    valid: completedInitializationResult,
    missing: omitKey(completedInitializationResult, "verification"),
    wrongType: { ...completedInitializationResult, recoveryReady: "true" },
    oversized: { ...completedInitializationResult, keyFile: "x".repeat(1025) },
    control: { ...completedInitializationResult, storageLocation: "bad\u0001path" },
  },
  {
    name: "inspectIncomplete",
    call: (service) => service.inspectIncomplete(),
    valid: validIncomplete,
    missing: omitKey(validIncomplete, "retrySafe"),
    wrongType: { ...validIncomplete, retrySafe: "false" },
    oversized: {
      ...validIncomplete,
      artifacts: [{ ...validIncomplete.artifacts[0], path: "x".repeat(1025) }],
    },
    control: { ...validIncomplete, guidance: ["bad\u0001guidance"] },
  },
  {
    name: "pickDirectory",
    call: (service) => service.pickDirectory({ purpose: "local-storage-directory" }),
    valid: validPick,
    missing: omitKey(validPick, "path"),
    wrongType: { path: 3 },
    oversized: { path: "x".repeat(1025) },
    control: { path: "bad\u0001path" },
  },
  {
    name: "pickFile",
    call: (service) => service.pickFile({ purpose: "owner-key-file" }),
    valid: validPick,
    missing: omitKey(validPick, "path"),
    wrongType: { path: false },
    oversized: { path: "x".repeat(1025) },
    control: { path: "bad\u0001path" },
  },
]

for (const parserCase of parserCases) {
  it(`accepts a well-formed ${parserCase.name} response`, async () => {
    await expect(parserCase.call(serviceReturning(parserCase.valid))).resolves.toBeDefined()
  })

  it(`rejects missing, wrong-type, and extra fields in ${parserCase.name} responses`, async () => {
    await expectMalformedResponse(parserCase.call, parserCase.missing)
    await expectMalformedResponse(parserCase.call, parserCase.wrongType)
    await expectMalformedResponse(parserCase.call, withExtraKey(parserCase.valid))
  })

  if (parserCase.oversized !== undefined || parserCase.control !== undefined) {
    it(`rejects oversized and control-bearing strings in ${parserCase.name} responses`, async () => {
      if (parserCase.oversized !== undefined) {
        await expectMalformedResponse(parserCase.call, parserCase.oversized)
      }
      if (parserCase.control !== undefined) {
        await expectMalformedResponse(parserCase.call, parserCase.control)
      }
    })
  }
}

describe("inspectIncomplete remoteServer parser shape", () => {
  const baseInspection = omitKey(validIncomplete, "remoteServer") as Record<
    string,
    unknown
  >
  const validServer = validIncomplete.remoteServer

  it("accepts the optional remoteServer field when absent", async () => {
    const result = await serviceReturning(baseInspection).inspectIncomplete()
    expect(result.remoteServer).toBeUndefined()
  })

  it("parses a well-formed remoteServer inspection exactly", async () => {
    const result = await serviceReturning(validIncomplete).inspectIncomplete()
    expect(result.remoteServer).toEqual({
      state: "revision-2",
      databaseRevision: 2,
      databaseRecordsObserved: 1,
      malformedDatabaseRecordsObserved: 0,
      vaultRecordsObserved: 1,
      malformedVaultRecordsObserved: 0,
      consistency: "consistent",
    })
  })

  it("accepts null observation counts for inaccessible servers", async () => {
    const unknownServer = {
      state: "unknown-inaccessible",
      databaseRevision: null,
      databaseRecordsObserved: null,
      malformedDatabaseRecordsObserved: null,
      vaultRecordsObserved: null,
      malformedVaultRecordsObserved: null,
      consistency: "unknown",
    }
    const result = await serviceReturning({
      ...baseInspection,
      remoteServer: unknownServer,
    }).inspectIncomplete()
    expect(result.remoteServer).toEqual(unknownServer)
  })

  it("rejects a null remoteServer value instead of treating it as absent", async () => {
    await expectMalformedResponse(
      (service) => service.inspectIncomplete(),
      { ...baseInspection, remoteServer: null },
    )
  })

  it("rejects unknown or wrong-type server states", async () => {
    for (const state of ["rewritten-history", 3, null]) {
      await expectMalformedResponse(
        (service) => service.inspectIncomplete(),
        { ...baseInspection, remoteServer: { ...validServer, state } },
      )
    }
  })

  it("rejects missing keys inside remoteServer", async () => {
    await expectMalformedResponse(
      (service) => service.inspectIncomplete(),
      {
        ...baseInspection,
        remoteServer: omitKey(validServer, "consistency"),
      },
    )
    await expectMalformedResponse(
      (service) => service.inspectIncomplete(),
      {
        ...baseInspection,
        remoteServer: omitKey(validServer, "databaseRevision"),
      },
    )
  })

  it("rejects extra keys inside remoteServer", async () => {
    await expectMalformedResponse(
      (service) => service.inspectIncomplete(),
      {
        ...baseInspection,
        remoteServer: { ...validServer, serverVersion: "8.0.0" },
      },
    )
  })

  it("rejects wrong-type, negative, fractional, and oversized counts", async () => {
    for (const badCount of ["2", -1, 1.5, 1_000_001, Number.NaN]) {
      await expectMalformedResponse(
        (service) => service.inspectIncomplete(),
        {
          ...baseInspection,
          remoteServer: { ...validServer, databaseRecordsObserved: badCount },
        },
      )
    }
  })

  it("rejects wrong-type consistency values", async () => {
    for (const consistency of ["coherent", 1, null]) {
      await expectMalformedResponse(
        (service) => service.inspectIncomplete(),
        { ...baseInspection, remoteServer: { ...validServer, consistency } },
      )
    }
  })

  it("rejects secret-bearing keys nested inside remoteServer", async () => {
    await expectMalformedResponse(
      (service) => service.inspectIncomplete(),
      {
        ...baseInspection,
        remoteServer: { ...validServer, databaseUrl: "mongodb://localhost/x" },
      },
    )
  })

  it("parses configured status with additional-profile capability", async () => {
    await expect(
      serviceReturning(validConfiguredStatus).status(),
    ).resolves.toEqual(validConfiguredStatus)
  })

  it("rejects malformed additional-profile status fields", async () => {
    await expectMalformedResponse(
      (service) => service.status(),
      { ...validConfiguredStatus, canAddProfile: "true" },
    )
    await expectMalformedResponse(
      (service) => service.status(),
      { ...validConfiguredStatus, profiles: "default" },
    )
    await expectMalformedResponse(
      (service) => service.status(),
      { ...validConfiguredStatus, profiles: [""] },
    )
    await expectMalformedResponse(
      (service) => service.status(),
      { ...validConfiguredStatus, profiles: ["bad\u0001profile"] },
    )
    await expectMalformedResponse(
      (service) => service.status(),
      { ...validConfiguredStatus, profiles: ["x".repeat(129)] },
    )
    await expectMalformedResponse(
      (service) => service.status(),
      { ...validConfiguredStatus, storageFilePresent: "false" },
    )
    await expectMalformedResponse(
      (service) => service.status(),
      { ...validConfiguredStatus, keyFilePresent: 0 },
    )
  })

  it("parses configured status when the engine verifies profile files are missing", async () => {
    const missingStatus = {
      ...validConfiguredStatus,
      storageFilePresent: false,
      keyFilePresent: true,
      message:
        "This device has a Trvaru profile, but its vault file is not on this computer.",
    }
    await expect(
      serviceReturning(missingStatus).status(),
    ).resolves.toEqual(missingStatus)
  })

  it("maps existing-vault registration onto profile_register and adapts its result", async () => {
    const profileOut = {
      id: "second",
      current: true,
      keyFile: "/tmp/existing/owner.key",
      storage: {
        kind: "local",
        location: "/tmp/existing/container.kvx",
        dataFile: "/tmp/existing/container.kvx",
      },
      databaseId: "database-1",
      defaultVaultId: null,
      keyFilePresent: true,
      storagePresent: true,
      databasePresent: true,
    }
    const invokeFn = vi.fn(async () => profileOut)
    const service = createTauriOnboardingService({
      invokeFn: invokeFn as never,
      isTauriFn: () => true,
    })

    await expect(
      service.registerExisting({
        profileId: "second",
        storage: { type: "local", dataFile: "/tmp/existing/container.kvx" },
        keyFile: "/tmp/existing/owner.key",
        passphrase: "existing-master-secret",
      }),
    ).resolves.toMatchObject({
      status: "completed",
      outcome: "registered",
      profileId: "second",
      databaseId: "database-1",
      vaultId: "",
      storageType: "local",
      storageLocation: "/tmp/existing/container.kvx",
      keyFile: "/tmp/existing/owner.key",
      recoveryFile: "",
      recoveryReady: false,
      verification: {
        keyFileAuthenticated: true,
        datastoreReadbackAuthenticated: true,
        recoveryKitAuthenticated: false,
        profileSelected: true,
      },
    })
    expect(invokeFn).toHaveBeenCalledTimes(1)
    expect(invokeFn).toHaveBeenCalledWith("profile_register", {
      request: {
        profileId: "second",
        kind: "local",
        dataFile: "/tmp/existing/container.kvx",
        database: null,
        databaseCollection: null,
        vaultCollection: null,
        schema: null,
        allowInsecureTransport: null,
        keyFile: "/tmp/existing/owner.key",
        passphrase: "existing-master-secret",
        databaseUrl: null,
      },
    })
  })

  it("rejects malformed or secret-bearing registration results", async () => {
    const profileOut = {
      id: "second",
      current: true,
      keyFile: "/tmp/existing/owner.key",
      storage: { kind: "local", location: "/tmp/existing/container.kvx" },
      databaseId: "database-1",
      defaultVaultId: null,
      keyFilePresent: true,
      storagePresent: true,
      databasePresent: true,
    }
    await expectMalformedResponse(
      (service) =>
        service.registerExisting({
          profileId: "second",
          storage: { type: "local", dataFile: "/tmp/existing/container.kvx" },
          keyFile: "/tmp/existing/owner.key",
          passphrase: "existing-master-secret",
        }),
      { ...profileOut, passphrase: "leaked" },
    )
    await expectMalformedResponse(
      (service) =>
        service.registerExisting({
          profileId: "second",
          storage: { type: "local", dataFile: "/tmp/existing/container.kvx" },
          keyFile: "/tmp/existing/owner.key",
          passphrase: "existing-master-secret",
        }),
      { ...profileOut, current: "yes" },
    )
  })

  it("imports a workspace archive via workspace_import without opening afterwards", async () => {
    const receipt = {
      path: "/tmp/restored-workspace",
      workspaceId: "ws_imported_one",
      files: 9,
      bytes: 2048,
      ownerKeyPresent: false,
      keySupplied: false,
      keyNote: null,
      opened: false,
      activationRequested: false,
      activated: false,
      status: "imported",
      activationFailure: null,
    }
    const invokeFn = vi.fn(async () => receipt)
    const service = createTauriOnboardingService({
      invokeFn: invokeFn as never,
      isTauriFn: () => true,
    })

    await expect(
      service.importWorkspace({
        archive: "/tmp/trvaru-workspace-2026-01-01.zip",
        destination: "/tmp/restored-workspace",
      }),
    ).resolves.toEqual(receipt)
    expect(invokeFn).toHaveBeenCalledTimes(1)
    expect(invokeFn).toHaveBeenCalledWith("workspace_import", {
      request: {
        archive: "/tmp/trvaru-workspace-2026-01-01.zip",
        destination: "/tmp/restored-workspace",
        openAfter: false,
        keyPath: null,
      },
    })
  })

  it("maps workspace failure categories onto onboarding categories", async () => {
    const conflictService = createTauriOnboardingService({
      invokeFn: vi.fn(async () => {
        throw {
          category: "conflict",
          code: "CONFLICT",
          message: "import destination already exists; nothing was overwritten",
        }
      }) as never,
      isTauriFn: () => true,
    })
    await expect(
      conflictService.importWorkspace({
        archive: "/tmp/archive.zip",
        destination: "/tmp/occupied",
      }),
    ).rejects.toMatchObject({
      category: "conflict",
      message: "import destination already exists; nothing was overwritten",
    })

    const unsafeService = createTauriOnboardingService({
      invokeFn: vi.fn(async () => {
        throw {
          category: "unsafe",
          code: "UNSAFE",
          message: "archive path is a link",
        }
      }) as never,
      isTauriFn: () => true,
    })
    await expect(
      unsafeService.importWorkspace({
        archive: "/tmp/link.zip",
        destination: "/tmp/restored-workspace",
      }),
    ).rejects.toMatchObject({
      category: "unsafe-destination",
      message: "archive path is a link",
    })
  })

  it("rejects malformed import receipts instead of treating them as success", async () => {
    const receipt = {
      path: "/tmp/restored-workspace",
      workspaceId: "ws_imported_one",
      files: 9,
      bytes: 2048,
      ownerKeyPresent: false,
      keySupplied: false,
      keyNote: null,
      opened: false,
      activationRequested: false,
      activated: false,
      status: "imported",
      activationFailure: null,
    }
    await expectMalformedResponse(
      (service) =>
        service.importWorkspace({
          archive: "/tmp/archive.zip",
          destination: "/tmp/restored-workspace",
        }),
      { ...receipt, masterPassphrase: "leaked" },
    )
    await expectMalformedResponse(
      (service) =>
        service.importWorkspace({
          archive: "/tmp/archive.zip",
          destination: "/tmp/restored-workspace",
        }),
      { ...receipt, files: "nine" },
    )
  })
})

})
