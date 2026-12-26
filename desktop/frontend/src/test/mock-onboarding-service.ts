import { vi } from "vitest"

import type {
  OnboardingGeneratePassphraseRequest,
  OnboardingImportWorkspaceReceipt,
  OnboardingImportWorkspaceRequest,
  OnboardingInitializationRequest,
  OnboardingInitializeRequest,
  OnboardingInitializationResult,
  OnboardingProgressEventPayload,
  OnboardingRegisterExistingRequest,
  OnboardingService,
  PostgresComposeUrlRequest,
} from "@/features/onboarding"

export interface MockOnboardingService extends OnboardingService {
  initializeRequests: OnboardingInitializeRequest[]
  registerExistingRequests: OnboardingRegisterExistingRequest[]
  importWorkspaceRequests: OnboardingImportWorkspaceRequest[]
  progressHandlers: ((event: OnboardingProgressEventPayload) => void)[]
  emitProgress: (event: OnboardingProgressEventPayload) => void
}

export const importedWorkspaceResult: OnboardingImportWorkspaceReceipt = {
  path: "/tmp/imported-workspace",
  workspaceId: "ws_test_imported",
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

export const registeredExistingResult: OnboardingInitializationResult = {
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
}

export const completedInitializationResult: OnboardingInitializationResult = {
  status: "completed",
  outcome: "created",
  profileId: "default",
  databaseId: "database-1",
  vaultId: "vault-1",
  storageType: "local",
  storageLocation: "/tmp/trvaru/container.kvx",
  keyFile: "/tmp/trvaru/owner.key",
  recoveryFile: "/tmp/trvaru/recovery.kvx",
  recoveryReady: true,
  verification: {
    keyFileAuthenticated: true,
    datastoreReadbackAuthenticated: true,
    recoveryKitAuthenticated: true,
    profileSelected: true,
  },
}

export function createMockOnboardingService({
  available = true,
  initializeImplementation,
  registerExistingImplementation,
  importWorkspaceImplementation,
  statusResult,
  defaultsResult,
}: {
  available?: boolean
  initializeImplementation?: (
    request: OnboardingInitializationRequest,
  ) => Promise<OnboardingInitializationResult>
  registerExistingImplementation?: (
    request: OnboardingRegisterExistingRequest,
  ) => Promise<OnboardingInitializationResult>
  importWorkspaceImplementation?: (
    request: OnboardingImportWorkspaceRequest,
  ) => Promise<OnboardingImportWorkspaceReceipt>
  statusResult?: Awaited<ReturnType<OnboardingService["status"]>>
  defaultsResult?: Awaited<ReturnType<OnboardingService["defaults"]>>
} = {}): MockOnboardingService {
  const initializeRequests: OnboardingInitializeRequest[] = []
  const registerExistingRequests: OnboardingRegisterExistingRequest[] = []
  const importWorkspaceRequests: OnboardingImportWorkspaceRequest[] = []
  const progressHandlers: ((event: OnboardingProgressEventPayload) => void)[] = []
  const unavailable = new Error("backend unavailable")

  return {
    isBackendAvailable: () => available,
    status: vi.fn(
      async () =>
        statusResult ?? {
          state: "not-configured" as const,
          canInitialize: true,
        },
    ),
    defaults: vi.fn(
      async () =>
        defaultsResult ?? {
          profileId: "default",
          storage: {
            type: "local" as const,
            dataFile: "/tmp/trvaru/container.kvx",
          },
          keyFile: "/tmp/trvaru/owner.key",
          recoveryFile: "/tmp/trvaru/recovery.kvx",
          vault: { name: "Personal" },
        },
    ),
    validateStorage: vi.fn(async () => ({ valid: true, issues: [] })),
    testConnection: vi.fn(async () => ({
      connected: true,
      transactionCapable: true,
      state: "available",
      detail: "",
    })),
    generatePassphrase: vi.fn(
      async ({ reference, length }: OnboardingGeneratePassphraseRequest) => ({
        passphrase: `${reference}!Aa9${"mQ2#".repeat(32)}`.slice(
          0,
          Math.max(length, 24),
        ),
      }),
    ),
    validatePassphrase: vi.fn(async () => ({
      valid: true,
      issues: [],
      strength: { score: 3 as const, label: "strong" as const, feedback: [] },
    })),
    validateVault: vi.fn(async () => ({ valid: true, issues: [] })),
    validateRecovery: vi.fn(async () => ({
      valid: true,
      issues: [],
      strength: { score: 3 as const, label: "strong" as const, feedback: [] },
    })),
    preview: vi.fn(async () => ({
      valid: true,
      issues: [],
      plan: {
        profileId: "default",
        storageType: "local" as const,
        storageLocation: "/tmp/trvaru/container.kvx",
        keyFile: "/tmp/trvaru/owner.key",
        vaultName: "Personal",
        recoveryFile: "/tmp/trvaru/recovery.kvx",
      },
    })),
    initialize: vi.fn(async (request: OnboardingInitializeRequest) => {
      initializeRequests.push(request)
      if (!available) {
        throw unavailable
      }
      return initializeImplementation
        ? initializeImplementation(request)
        : completedInitializationResult
    }),
    registerExisting: vi.fn(async (request: OnboardingRegisterExistingRequest) => {
      registerExistingRequests.push(request)
      if (!available) {
        throw unavailable
      }
      return registerExistingImplementation
        ? registerExistingImplementation(request)
        : registeredExistingResult
    }),
    importWorkspace: vi.fn(async (request: OnboardingImportWorkspaceRequest) => {
      importWorkspaceRequests.push(request)
      if (!available) {
        throw unavailable
      }
      return importWorkspaceImplementation
        ? importWorkspaceImplementation(request)
        : importedWorkspaceResult
    }),
    cancelInitialization: vi.fn(async () => {}),
    inspectIncomplete: vi.fn(async () => ({
      state: "none" as const,
      retrySafe: true,
      artifacts: [],
      guidance: [],
    })),
    postgresComposeUrl: vi.fn(
      async (request: PostgresComposeUrlRequest) => ({
        url:
          `postgresql://` +
          (request.username !== undefined
            ? `${encodeURIComponent(request.username)}${request.password !== undefined ? `:${encodeURIComponent(request.password)}` : ""}@`
            : "") +
          `${request.host}${request.port !== undefined ? `:${request.port}` : ""}` +
          `/${request.database}` +
          (request.sslMode !== undefined ? `?sslmode=${request.sslMode}` : ""),
      }),
    ),
    postgresEndpointInfo: vi.fn(async () => null),
    pickDirectory: vi.fn(async () => {
      if (!available) {
        throw unavailable
      }
      return { path: null }
    }),
    pickFile: vi.fn(async () => {
      if (!available) {
        throw unavailable
      }
      return { path: null }
    }),
    subscribeProgress: vi.fn(async (handler) => {
      progressHandlers.push(handler)
      return () => {}
    }),
    initializeRequests,
    registerExistingRequests,
    importWorkspaceRequests,
    progressHandlers,
    emitProgress: (event) => {
      for (const handler of progressHandlers) {
        handler(event)
      }
    },
  }
}
