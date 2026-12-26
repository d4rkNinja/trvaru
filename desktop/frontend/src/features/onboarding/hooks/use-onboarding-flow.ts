import { useCallback, useEffect, useMemo, useReducer, useRef } from "react"

import {
  ONBOARDING_STEPS,
  type OnboardingDirectoryPickPurpose,
  type OnboardingDraft,
  type OnboardingFilePickPurpose,
  type OnboardingPassphraseStrength,
  type OnboardingPickerOutcome,
  type OnboardingSecretDraft,
  type OnboardingStepDescriptor,
  type OnboardingStepId,
  type OnboardingStorageType,
  type OnboardingValidationResult,
  type ValidatableOnboardingStepId,
} from "../contracts"
import {
  normalizeOnboardingError,
  type OnboardingService,
} from "../service"
import { collectConvenienceIssues } from "./convenience-validation"
import {
  createInitialOnboardingFlowState,
  getOnboardingStepIndex,
  isEditableStep,
  isValidatableOnboardingStep,
  onboardingFlowReducer,
} from "./onboarding-flow-reducer"
import {
  buildInitializationRequest,
  buildPostgresUrlParts,
  buildRegisterExistingRequest,
  buildStorageConfig,
  createOnboardingOperationId,
} from "./request-mapping"
import { useOnboardingProgress } from "./use-onboarding-progress"

const FORM_CHECK_MESSAGE =
  "Resolve the checks below to continue. They are preliminary — the Trvaru backend performs the authoritative validation."
const BACKEND_VALIDATION_UNAVAILABLE_MESSAGE =
  "Validation is unavailable right now. You can keep reviewing the steps, but initialization stays disabled until validation succeeds."
const PREVIEW_UNAVAILABLE_MESSAGE =
  "The backend cannot check the setup plan right now, so initialization is disabled — this window will not pretend the plan is valid."

function remoteProviderLabel(type: OnboardingStorageType): string {
  switch (type) {
    case "mongodb":
      return "MongoDB"
    case "postgresql":
      return "PostgreSQL"
    case "neon":
      return "Neon"
    default:
      return "the remote datastore"
  }
}

function transactionRequiredMessage(type: OnboardingStorageType): string {
  if (type === "mongodb") {
    return "This MongoDB deployment is not transaction-capable and cannot be used. Trvaru requires a replica set with transaction support: a standalone mongod is unsupported, while a single-member replica set is different. Edit the connection URI or choose Local file instead."
  }
  const provider = remoteProviderLabel(type)
  return `This ${provider} deployment rejected the write-free transaction probe and cannot be used. Trvaru requires transactional writes so the database catalog and vault records stay consistent. Edit the connection or choose Local file instead.`
}

/**
 * Actionable, provider-labelled guidance for a failed engine probe. The
 * typed ProbeState selects the advice; the sanitized engine detail is
 * appended for real diagnostics (server version, schema state) and can
 * never contain the URL or credentials.
 */
function probeFailureMessage(
  probeState: string,
  detail: string,
  type: OnboardingStorageType,
): string {
  const provider = remoteProviderLabel(type)
  const guidance = (() => {
    switch (probeState) {
      case "timeout":
        return `The ${provider} server did not answer before the connection timed out. Check the host, port, and firewall, or raise the connect timeout.`
      case "tls-failure":
        return `${provider} TLS verification failed: the server certificate could not be verified. For a private certificate authority, provide its PEM file as the root certificate.`
      case "not-authorized":
        return `${provider} rejected the credentials in the connection URL. Check the username and password.`
      case "database-missing":
        return `The database named in the connection URL does not exist on this ${provider} server. Create it first or fix the name.`
      case "permission-denied":
        return `The ${provider} role in the connection URL lacks required privileges — CREATE on the database when the schema must be initialized, or USAGE plus read/write on an initialized schema.`
      case "invalid":
        return "The connection URL is invalid or its transport is not permitted by the transport policy."
      case "disconnected":
        return `The backend could not reach the ${provider} deployment. Check the host and port, then edit the connection or choose Local file instead.`
      default:
        return `The backend could not connect to the ${provider} deployment. Edit the connection or choose Local file instead.`
    }
  })()
  return detail.length > 0 ? `${guidance} ${detail}` : guidance
}

interface BackendValidationOutcome {
  result: OnboardingValidationResult
  strength: OnboardingPassphraseStrength | null
}

export function useOnboardingFlow(service: OnboardingService) {
  const [state, dispatch] = useReducer(
    onboardingFlowReducer,
    undefined,
    createInitialOnboardingFlowState,
  )
  const inputEpochRef = useRef(0)
  const validationInFlightRef = useRef(new Set<ValidatableOnboardingStepId>())
  const previewInFlightRef = useRef(false)
  const initializationInFlightRef = useRef(false)
  const cancellationInFlightRef = useRef(false)
  const connectionInFlightRef = useRef(false)
  const importInFlightRef = useRef(false)

  const {
    latestProgress,
    progressSubscriptionError,
    beginOperation,
    endOperation,
  } = useOnboardingProgress(service, service.isBackendAvailable())

  useEffect(() => {
    let cancelled = false

    async function probeBackend(): Promise<void> {
      if (!service.isBackendAvailable()) {
        await Promise.resolve()
        if (!cancelled) {
          dispatch({
            type: "backend-probe-settled",
            backend: {
              phase: "unavailable",
              status: null,
              message:
                "The Trvaru backend is not connected to this window, so setup cannot initialize.",
            },
          })
        }
        return
      }

      const [statusProbe, defaultsProbe] = await Promise.allSettled([
        service.status(),
        service.defaults(),
      ])
      if (cancelled) {
        return
      }

      const status =
        statusProbe.status === "fulfilled" ? statusProbe.value : null
      const failures = [statusProbe, defaultsProbe].filter(
        (probe): probe is PromiseRejectedResult => probe.status === "rejected",
      )
      const normalizedFailures = failures.map((failure) =>
        normalizeOnboardingError(failure.reason),
      )
      const phase =
        statusProbe.status === "fulfilled" &&
        defaultsProbe.status === "fulfilled"
          ? "available"
          : normalizedFailures.length > 0 &&
              normalizedFailures.every(
                (failure) => failure.category === "backend-unavailable",
              )
            ? "unavailable"
            : "degraded"

      dispatch({
        type: "backend-probe-settled",
        backend: {
          phase,
          status,
          message:
            phase === "available"
              ? null
              : (normalizedFailures[0]?.message ??
                "One or more onboarding backend operations are unavailable."),
        },
      })

      if (defaultsProbe.status === "fulfilled") {
        dispatch({ type: "defaults-loaded", defaults: defaultsProbe.value })
      }
    }

    void probeBackend()
    return () => {
      cancelled = true
    }
  }, [service])

  const updateDraft = useCallback(
    (
      step: "welcome" | "storage" | "security" | "vault" | "recovery",
      patch: Partial<OnboardingDraft>,
    ) => {
      inputEpochRef.current += 1
      dispatch({ type: "update-draft", step, patch })
    },
    [],
  )

  const updateSecrets = useCallback(
    (
      step: "storage" | "security" | "vault" | "recovery",
      patch: Partial<OnboardingSecretDraft>,
    ) => {
      inputEpochRef.current += 1
      dispatch({ type: "update-secrets", step, patch })
    },
    [],
  )

  const getActiveSteps = useCallback(
    () =>
      ONBOARDING_STEPS.filter(
        (step) =>
          !(
            (state.draft.mode === "existing" || state.draft.mode === "import") &&
            step.id === "recovery"
          ),
      ),
    [state.draft.mode],
  )

  const stepPrerequisitesSatisfied = useCallback(
    (stepIndex: number): boolean => {
      const active = getActiveSteps()
      // stepIndex indexes the canonical ONBOARDING_STEPS list; only active
      // steps before the target count as prerequisites.
      return ONBOARDING_STEPS.slice(0, stepIndex).every((previousStep) => {
        if (!active.some((step) => step.id === previousStep.id)) {
          return true
        }
        if (
          previousStep.id !== "storage" &&
          previousStep.id !== "security" &&
          previousStep.id !== "vault" &&
          previousStep.id !== "recovery"
        ) {
          return true
        }
        return (
          state.stepOutcomes[previousStep.id] === "complete" ||
          state.validation[previousStep.id].status === "unavailable"
        )
      })
    },
    [getActiveSteps, state.stepOutcomes, state.validation],
  )

  const stepperSteps = useMemo<OnboardingStepDescriptor[]>(() => {
    return getActiveSteps().map((step, index) => {
      const beyondUnlocked = index > state.maxStepIndex
      const lockedForInitialization =
        state.initialization.phase === "submitting" ||
        (state.initialization.phase === "completed" && step.id !== "completion")
      const prerequisitesSatisfied = stepPrerequisitesSatisfied(index)
      const locked =
        beyondUnlocked || !prerequisitesSatisfied || lockedForInitialization
      // The outcome status is never masked by position: a current invalid or
      // in-progress step keeps its accurate outcome status, and the current
      // position is carried separately.
      const status = beyondUnlocked
        ? "upcoming"
        : state.stepOutcomes[step.id]

      return {
        id: step.id,
        number: index + 1,
        title: step.title,
        description: step.description,
        status,
        current: step.id === state.currentStep,
        locked,
      }
    })
  }, [
    getActiveSteps,
    state.currentStep,
    state.initialization.phase,
    state.maxStepIndex,
    state.stepOutcomes,
    stepPrerequisitesSatisfied,
  ])

  const goToStep = useCallback(
    (step: OnboardingStepId): boolean => {
      const targetIndex = getOnboardingStepIndex(step)
      const lockedForInitialization =
        state.initialization.phase === "submitting" ||
        (state.initialization.phase === "completed" && step !== "completion")
      if (
        targetIndex < 0 ||
        targetIndex > state.maxStepIndex ||
        !getActiveSteps().some((active) => active.id === step) ||
        !stepPrerequisitesSatisfied(targetIndex) ||
        lockedForInitialization
      ) {
        return false
      }
      dispatch({ type: "go-to-step", step })
      return true
    },
    [
      getActiveSteps,
      state.initialization.phase,
      state.maxStepIndex,
      stepPrerequisitesSatisfied,
    ],
  )

  const goBack = useCallback((): boolean => {
    const currentIndex = getOnboardingStepIndex(state.currentStep)
    if (currentIndex <= 0) {
      return false
    }
    const active = getActiveSteps()
    for (let index = currentIndex - 1; index >= 0; index -= 1) {
      const candidate = ONBOARDING_STEPS[index]
      if (active.some((step) => step.id === candidate.id)) {
        return goToStep(candidate.id)
      }
    }
    return false
  }, [getActiveSteps, goToStep, state.currentStep])

  /**
   * Resolves the secret connection URL for remote storage. URL-mode inputs
   * are used as typed; PostgreSQL manual fields are composed into a URL by
   * the engine (`postgres_compose_url`) so this webview never assembles a
   * credential-bearing string itself. `null` means the manual fields cannot
   * form a URL — callers treat it like an absent URL and let authoritative
   * validation attribute the error.
   */
  const resolveDatabaseUrl = useCallback(async (): Promise<string | null> => {
    if (
      state.draft.storageType !== "postgresql" ||
      state.draft.postgresInputMode === "url"
    ) {
      return state.secrets.databaseUrl
    }
    const parts = buildPostgresUrlParts(state.draft, state.secrets)
    if (parts === null) {
      return null
    }
    try {
      const result = await service.postgresComposeUrl(parts)
      return result.url
    } catch {
      return null
    }
  }, [service, state.draft, state.secrets])

  const invokeStepValidation = useCallback(async (
    step: Exclude<ValidatableOnboardingStepId, "review">,
  ): Promise<BackendValidationOutcome> => {
    if (step === "storage") {
      if (state.draft.mode === "import") {
        // Import mode never reaches storage validation as "import": a
        // successful unpack flips the draft to existing-vault registration
        // (see the import-completed reducer case), and before that the
        // Storage step's Import action is the only way forward. If the
        // step validates anyway (validation unavailable path), accepting
        // complete paths keeps the stepper honest without inventing an
        // engine check that does not exist.
        const complete =
          state.draft.importArchive.trim().length > 0 &&
          state.draft.importDestination.trim().length > 0
        return {
          result: { valid: complete, issues: [] },
          strength: null,
        }
      }
      const storage = buildStorageConfig(state.draft)
      if (state.draft.mode === "existing" && storage.type === "local") {
        // onboarding_validate_storage checks for a *new* file destination,
        // which an existing container obviously fails. Existential checks
        // (container present, key bound) belong to registration itself.
        return {
          result: {
            valid: storage.dataFile.trim().length > 0,
            issues: [],
          },
          strength: null,
        }
      }
      const resolvedUrl =
        storage.type === "local" ? "" : ((await resolveDatabaseUrl()) ?? "")
      const result = await service.validateStorage({
        storage,
        ...(storage.type !== "local" && resolvedUrl.length > 0
          ? { databaseUrl: resolvedUrl }
          : {}),
        // Destination proof belongs with storage validation: the engine
        // rejects an occupied or uncreatable key/recovery path here, before
        // the Security/Recovery secret steps, for both storage kinds.
        ...(state.draft.keyFile.trim().length > 0 &&
        state.draft.recoveryFile.trim().length > 0
          ? {
              keyFile: state.draft.keyFile,
              recoveryFile: state.draft.recoveryFile,
            }
          : {}),
      })
      // Belt and braces: a failed standalone/transaction probe recorded on
      // this step also blocks progression even if storage validation was
      // unavailable or raced the probe. Editing the URL or storage type
      // clears the recorded check in the reducer.
      if (
        storage.type !== "local" &&
        state.connectionCheck.status === "failed" &&
        state.connectionCheck.transactionCapable === false
      ) {
        return {
          result: {
            valid: false,
            issues: [
              {
                field: "databaseUrl",
                code: "unsupported-storage",
                message: transactionRequiredMessage(storage.type),
              },
            ],
          },
          strength: null,
        }
      }
      return { result, strength: null }
    }

    if (step === "security") {
      if (state.draft.mode === "existing") {
        // The existing passphrase is only proved by registration itself;
        // creation-strength policy checks do not apply to it.
        return {
          result: {
            valid: state.secrets.masterPassphrase.length > 0,
            issues: [],
          },
          strength: null,
        }
      }
      const result = await service.validatePassphrase({
        passphrase: state.secrets.masterPassphrase,
        passphraseConfirmation: state.secrets.masterPassphraseConfirmation,
      })
      return { result, strength: result.strength }
    }

    if (step === "vault") {
      if (state.draft.mode === "existing" || state.draft.mode === "import") {
        return { result: { valid: true, issues: [] }, strength: null }
      }
      const result = await service.validateVault({
        vault: { name: state.draft.vaultName },
      })
      return { result, strength: null }
    }

    const result = await service.validateRecovery({
      recoveryFile: state.draft.recoveryFile,
      masterPassphrase: state.secrets.masterPassphrase,
      recoveryPassphrase: state.secrets.recoveryPassphrase,
      recoveryPassphraseConfirmation:
        state.secrets.recoveryPassphraseConfirmation,
    })
    return { result, strength: result.strength }
  }, [service, state.connectionCheck, state.draft, state.secrets, resolveDatabaseUrl])

  // Setup has two remote-datastore entry points: creating a new database
  // and registering an existing one. Both must prove transaction capability
  // immediately before submission, not merely when the Storage step was
  // first validated; the deployment can change between those moments.
  // The engine still probes authoritatively during initialization and
  // registration, but this interface-level recheck fails closed before any
  // setup mutation and records the tested configuration as blocked.
  const recheckRemoteTransactionCapability = useCallback(async (): Promise<boolean> => {
    const storage = buildStorageConfig(state.draft)
    if (storage.type === "local") {
      return true
    }
    const url = await resolveDatabaseUrl()
    if (url === null || url.length === 0) {
      return true
    }

    const startEpoch = inputEpochRef.current
    let result: Awaited<ReturnType<OnboardingService["testConnection"]>>
    try {
      result = await service.testConnection({
        storage,
        databaseUrl: url,
      })
    } catch (error) {
      if (inputEpochRef.current !== startEpoch) {
        return false
      }
      const normalized = normalizeOnboardingError(error)
      if (normalized.category === "backend-unavailable") {
        dispatch({
          type: "connection-check-settled",
          status: "unavailable",
          transactionCapable: null,
          probeState: null,
          message: `The backend is not connected, so ${remoteProviderLabel(storage.type)} transaction capability was not rechecked before setup.`,
        })
        dispatch({
          type: "preview-settled",
          status: "unavailable",
          authoritative: false,
          revision: state.formRevision,
          result: null,
          issues: [],
          message: PREVIEW_UNAVAILABLE_MESSAGE,
        })
      } else {
        dispatch({
          type: "connection-check-settled",
          status: "failed",
          transactionCapable: null,
          probeState: null,
          message: normalized.message,
        })
        dispatch({
          type: "preview-settled",
          status: "invalid",
          authoritative: true,
          revision: state.formRevision,
          result: null,
          issues: normalized.issues,
          message: normalized.message,
        })
      }
      return false
    }

    if (inputEpochRef.current !== startEpoch) {
      return false
    }
    const usable = result.connected && result.transactionCapable
    const failureMessage = !result.connected
      ? probeFailureMessage(result.state, result.detail, storage.type)
      : transactionRequiredMessage(storage.type)
    dispatch({
      type: "connection-check-settled",
      status: usable ? "succeeded" : "failed",
      transactionCapable: result.transactionCapable,
      probeState: result.state,
      message: !result.connected
        ? failureMessage
        : result.transactionCapable
          ? "The backend connected and verified transaction capability."
          : `${failureMessage} Continue is disabled for this tested configuration.`,
    })
    if (!usable) {
      dispatch({
        type: "preview-settled",
        status: "invalid",
        authoritative: true,
        revision: state.formRevision,
        result: null,
        issues: [
          {
            field: "databaseUrl",
            code: result.connected ? "unsupported-storage" : "connection",
            message: failureMessage,
          },
        ],
        message: `Setup did not start because the current ${remoteProviderLabel(storage.type)} configuration was rechecked and rejected. Return to Storage to edit the connection or choose Local file.`,
      })
    }
    return usable
  }, [service, state.draft, state.formRevision, state.secrets, resolveDatabaseUrl])

  const validatePreview = useCallback(async (): Promise<boolean> => {
    if (previewInFlightRef.current) {
      return false
    }

    const revision = state.formRevision
    const startEpoch = inputEpochRef.current
    const localIssues = collectConvenienceIssues(
      "review",
      state.draft,
      state.secrets,
    )
    if (localIssues.length > 0) {
      dispatch({
        type: "preview-settled",
        status: "invalid",
        authoritative: false,
        revision,
        result: null,
        issues: localIssues,
        message: FORM_CHECK_MESSAGE,
      })
      return false
    }

    if (!service.isBackendAvailable()) {
      dispatch({
        type: "preview-settled",
        status: "unavailable",
        authoritative: false,
        revision,
        result: null,
        issues: [],
        message: PREVIEW_UNAVAILABLE_MESSAGE,
      })
      return false
    }

    if (state.draft.mode === "existing" || state.draft.mode === "import") {
      // No engine preview exists for registering an existing vault: the
      // registration call itself is the proof. Treat complete form inputs
      // as the preview so review unlocks the final action, and let
      // registration surface authoritative failures. (A successful import
      // already flipped the draft to "existing", so "import" here is only
      // reachable if the user went back before importing.)
      //
      // Remote registration is the exception to “the call itself is the
      // proof” for transaction capability: registering a profile against a
      // transaction-incapable deployment must never become a usable
      // backend, so the preview rechecks capability before it marks this
      // plan valid.
      if (!(await recheckRemoteTransactionCapability())) {
        return false
      }
      if (inputEpochRef.current !== startEpoch) {
        return false
      }
      dispatch({
        type: "preview-settled",
        status: "valid",
        authoritative: true,
        revision,
        result: {
          valid: true,
          issues: [],
          plan: {
            profileId: state.draft.profileId,
            storageType: state.draft.storageType,
            storageLocation:
              state.draft.storageType === "mongodb"
                ? state.draft.mongoDatabase
                : state.draft.storageType === "postgresql"
                  ? state.draft.postgresSchema
                  : state.draft.storageType === "neon"
                    ? state.draft.neonSchema
                    : state.draft.localDataFile,
            keyFile: state.draft.keyFile,
            recoveryFile: "",
            vaultName: "",
          },
        },
        issues: [],
        message: null,
      })
      return true
    }

    previewInFlightRef.current = true
    dispatch({ type: "preview-started", revision })
    try {
      const result = await service.preview(
        buildInitializationRequest(
          state.draft,
          state.secrets,
          (await resolveDatabaseUrl()) ?? "",
        ),
      )
      if (inputEpochRef.current !== startEpoch) {
        return false
      }
      dispatch({
        type: "preview-settled",
        status: result.valid ? "valid" : "invalid",
        authoritative: true,
        revision,
        result,
        issues: result.issues,
        message: result.valid
          ? null
          : "The setup plan is invalid. Review the highlighted fields before continuing.",
      })
      return result.valid
    } catch (error) {
      if (inputEpochRef.current !== startEpoch) {
        return false
      }
      const normalized = normalizeOnboardingError(error)
      const unavailable = normalized.category === "backend-unavailable"
      dispatch({
        type: "preview-settled",
        status: unavailable ? "unavailable" : "invalid",
        authoritative: !unavailable,
        revision,
        result: null,
        issues: normalized.issues,
        message: unavailable ? PREVIEW_UNAVAILABLE_MESSAGE : normalized.message,
      })
      return false
    } finally {
      previewInFlightRef.current = false
    }
  }, [
    recheckRemoteTransactionCapability,
    resolveDatabaseUrl,
    service,
    state.draft,
    state.formRevision,
    state.secrets,
  ])

  const validateStep = useCallback(
    async (step: ValidatableOnboardingStepId): Promise<boolean> => {
      if (step === "review") {
        return validatePreview()
      }
      if (validationInFlightRef.current.has(step)) {
        return false
      }

      // A recorded failed transaction probe (standalone deployment) blocks
      // progression before any backend call, so Continue cannot slip past
      // even when backend validation is unavailable. Editing the URI or
      // storage type clears the recorded check in the reducer.
      if (
        step === "storage" &&
        state.draft.storageType !== "local" &&
        state.connectionCheck.status === "failed" &&
        state.connectionCheck.transactionCapable === false
      ) {
        dispatch({
          type: "validation-settled",
          step,
          status: "invalid",
          authoritative: true,
          issues: [
            {
              field: "databaseUrl",
              code: "unsupported-storage",
              message: transactionRequiredMessage(state.draft.storageType),
            },
          ],
          message:
            "This step is invalid. Review the highlighted fields before continuing.",
          strength: null,
          outcome: "invalid",
          advance: false,
        })
        return false
      }

      const localIssues = collectConvenienceIssues(step, state.draft, state.secrets)
      if (localIssues.length > 0) {
        dispatch({
          type: "validation-settled",
          step,
          status: "invalid",
          authoritative: false,
          issues: localIssues,
          message: FORM_CHECK_MESSAGE,
          strength: null,
          outcome: "invalid",
          advance: false,
        })
        return false
      }

      if (!service.isBackendAvailable()) {
        dispatch({
          type: "validation-settled",
          step,
          status: "unavailable",
          authoritative: false,
          issues: [],
          message: BACKEND_VALIDATION_UNAVAILABLE_MESSAGE,
          strength: null,
          outcome: "in-progress",
          advance: true,
        })
        return true
      }

      validationInFlightRef.current.add(step)
      const startEpoch = inputEpochRef.current
      dispatch({ type: "validation-started", step })
      try {
        const { result, strength } = await invokeStepValidation(step)
        if (inputEpochRef.current !== startEpoch) {
          return false
        }
        dispatch({
          type: "validation-settled",
          step,
          status: result.valid ? "valid" : "invalid",
          authoritative: true,
          issues: result.issues,
          message: result.valid
            ? null
            : "This step is invalid. Review the highlighted fields before continuing.",
          strength,
          outcome: result.valid ? "complete" : "invalid",
          advance: result.valid,
        })
        return result.valid
      } catch (error) {
        if (inputEpochRef.current !== startEpoch) {
          return false
        }
        const normalized = normalizeOnboardingError(error)
        if (normalized.category === "backend-unavailable") {
          dispatch({
            type: "validation-settled",
            step,
            status: "unavailable",
            authoritative: false,
            issues: [],
            message: BACKEND_VALIDATION_UNAVAILABLE_MESSAGE,
            strength: null,
            outcome: "in-progress",
            advance: true,
          })
          return true
        }
        dispatch({
          type: "validation-settled",
          step,
          status: "invalid",
          authoritative: true,
          issues: normalized.issues,
          message: normalized.message,
          strength: null,
          outcome: "invalid",
          advance: false,
        })
        return false
      } finally {
        validationInFlightRef.current.delete(step)
      }
    },
    [
      invokeStepValidation,
      service,
      state.connectionCheck,
      state.draft,
      state.secrets,
      validatePreview,
    ],
  )

  const goNext = useCallback(async (): Promise<boolean> => {
    if (state.currentStep === "welcome") {
      dispatch({ type: "complete-step-and-advance", step: "welcome" })
      return true
    }
    if (
      state.currentStep === "completion" ||
      state.initialization.phase === "submitting"
    ) {
      return false
    }
    if (isValidatableOnboardingStep(state.currentStep)) {
      return validateStep(state.currentStep)
    }
    return false
  }, [state.currentStep, state.initialization.phase, validateStep])

  const validateCurrentStep = useCallback(async (): Promise<boolean> => {
    if (isValidatableOnboardingStep(state.currentStep)) {
      return validateStep(state.currentStep)
    }
    return false
  }, [state.currentStep, validateStep])

  const initialize = useCallback(async (): Promise<boolean> => {
    if (
      initializationInFlightRef.current ||
      state.initialization.phase === "submitting" ||
      state.initialization.phase === "completed"
    ) {
      return false
    }

    const localIssues = collectConvenienceIssues(
      "review",
      state.draft,
      state.secrets,
    )
    if (localIssues.length > 0) {
      dispatch({
        type: "preview-settled",
        status: "invalid",
        authoritative: false,
        revision: state.formRevision,
        result: null,
        issues: localIssues,
        message: FORM_CHECK_MESSAGE,
      })
      return false
    }

    if (!service.isBackendAvailable()) {
      dispatch({
        type: "preview-settled",
        status: "unavailable",
        authoritative: false,
        revision: state.formRevision,
        result: null,
        issues: [],
        message: PREVIEW_UNAVAILABLE_MESSAGE,
      })
      return false
    }

    // canInitialize gates *creating* a vault. Registering an existing one
    // is allowed exactly when an installation already exists, so in
    // existing mode only the incomplete state blocks.
    const blockedByBackend =
      state.draft.mode === "existing"
        ? state.backend.status?.state === "incomplete"
        : state.backend.status?.canInitialize === false
    if (
      state.validation.review.status !== "valid" ||
      !state.validation.review.authoritative ||
      state.preview.revision !== state.formRevision ||
      blockedByBackend
    ) {
      dispatch({
        type: "preview-settled",
        status: blockedByBackend ? "invalid" : "unavailable",
        authoritative: false,
        revision: state.formRevision,
        result: null,
        issues: [],
        message: blockedByBackend
          ? (state.backend.status?.message ??
            "The backend reports an existing or incomplete installation. Setup is disabled.")
          : "The backend must validate your current setup plan before initialization can start.",
      })
      return false
    }

    if (!(await recheckRemoteTransactionCapability())) {
      return false
    }

    initializationInFlightRef.current = true
    const existingMode =
      state.draft.mode === "existing" || state.draft.mode === "import"
    const operationId = existingMode ? null : createOnboardingOperationId()
    if (operationId !== null) {
      beginOperation(operationId)
    }
    dispatch({ type: "initialization-started" })
    let succeeded = false
    try {
      const resolvedUrl = (await resolveDatabaseUrl()) ?? ""
      const result = existingMode
        ? await service.registerExisting(
            buildRegisterExistingRequest(
              state.draft,
              state.secrets,
              resolvedUrl,
            ),
          )
        : await service.initialize({
            ...buildInitializationRequest(
              state.draft,
              state.secrets,
              resolvedUrl,
            ),
            operationId: operationId as string,
          })
      succeeded = true
      dispatch({ type: "initialization-succeeded", result })
      return true
    } catch (error) {
      const normalized = normalizeOnboardingError(error)
      dispatch({
        type: "initialization-failed",
        category: normalized.category,
        message: normalized.message,
      })
      return false
    } finally {
      inputEpochRef.current += 1
      dispatch({
        type: "secrets-cleared",
        invalidateForRetry: !succeeded,
      })
      if (operationId !== null) {
        endOperation(operationId)
      }
      initializationInFlightRef.current = false
    }
  }, [
    beginOperation,
    endOperation,
    service,
    state.backend.status,
    state.draft,
    state.formRevision,
    recheckRemoteTransactionCapability,
    resolveDatabaseUrl,
    state.initialization.phase,
    state.preview.revision,
    state.secrets,
    state.validation.review,
  ])

  const cancelInitialization = useCallback(async (): Promise<boolean> => {
    if (
      cancellationInFlightRef.current ||
      state.initialization.phase !== "submitting" ||
      state.initialization.cancellation.phase === "requesting" ||
      state.initialization.cancellation.phase === "requested"
    ) {
      return false
    }

    cancellationInFlightRef.current = true
    dispatch({ type: "cancellation-request-started" })
    try {
      await service.cancelInitialization()
      dispatch({ type: "cancellation-request-accepted" })
      return true
    } catch (error) {
      const normalized = normalizeOnboardingError(error)
      dispatch({
        type: "cancellation-request-failed",
        message: normalized.message,
      })
      return false
    } finally {
      cancellationInFlightRef.current = false
    }
  }, [
    service,
    state.initialization.cancellation.phase,
    state.initialization.phase,
  ])

  const testRemoteConnection = useCallback(async (): Promise<boolean> => {
    if (
      connectionInFlightRef.current ||
      state.draft.storageType === "local"
    ) {
      return false
    }
    // Manual-fields mode has no typed URL; resolve it through the engine's
    // composer first. A null resolution means the fields cannot form a URL
    // and fails the check honestly instead of probing a wrong target.
    const url = await resolveDatabaseUrl()
    if (url === null) {
      dispatch({
        type: "connection-check-settled",
        status: "failed",
        transactionCapable: null,
        probeState: "invalid",
        message:
          "The entered PostgreSQL fields cannot form a connection URL. Check the host, database, and port.",
      })
      return false
    }
    if (url.length === 0) {
      return false
    }

    connectionInFlightRef.current = true
    const startEpoch = inputEpochRef.current
    dispatch({ type: "connection-check-started" })

    if (!service.isBackendAvailable()) {
      dispatch({
        type: "connection-check-settled",
        status: "unavailable",
        transactionCapable: null,
        probeState: null,
        message: `The backend is not connected, so no ${remoteProviderLabel(state.draft.storageType)} connection was attempted.`,
      })
      connectionInFlightRef.current = false
      return false
    }

    try {
      const storage = buildStorageConfig(state.draft)
      if (storage.type === "local") {
        return false
      }
      const result = await service.testConnection({
        storage,
        databaseUrl: url,
      })
      if (inputEpochRef.current !== startEpoch) {
        return false
      }
      // A connected-but-not-transaction-capable deployment (such as a
      // standalone mongod) is a failed check: continuing to the next
      // step must stay blocked until the connection is edited or a
      // local file is chosen instead.
      const usable = result.connected && result.transactionCapable
      dispatch({
        type: "connection-check-settled",
        status: usable ? "succeeded" : "failed",
        transactionCapable: result.transactionCapable,
        probeState: result.state,
        message: !result.connected
          ? probeFailureMessage(result.state, result.detail, storage.type)
          : result.transactionCapable
            ? "The backend connected and verified transaction capability."
            : `${transactionRequiredMessage(storage.type)} Continue is disabled for this tested configuration.`,
      })
      return usable
    } catch (error) {
      if (inputEpochRef.current !== startEpoch) {
        return false
      }
      const normalized = normalizeOnboardingError(error)
      dispatch({
        type: "connection-check-settled",
        status:
          normalized.category === "backend-unavailable"
            ? "unavailable"
            : "failed",
        transactionCapable: null,
        probeState: null,
        message: normalized.message,
      })
      return false
    } finally {
      connectionInFlightRef.current = false
    }
  }, [service, state.draft, state.secrets.databaseUrl, resolveDatabaseUrl])

  /**
   * Non-secret endpoint readout for Neon/PostgreSQL URLs (host, database,
   * direct vs pooler). Returns null for unparseable input or a backend
   * failure — the field's own validation is the honest signal, never a
   * fabricated endpoint.
   */
  const inspectPostgresEndpoint = useCallback(
    async (url: string) => {
      if (!service.isBackendAvailable() || url.trim().length === 0) {
        return null
      }
      try {
        return await service.postgresEndpointInfo({ url })
      } catch {
        return null
      }
    },
    [service],
  )

  const pickFile = useCallback(
    async (
      purpose: OnboardingFilePickPurpose,
    ): Promise<OnboardingPickerOutcome> => {
      const defaultPath =
        purpose === "local-data-file"
          ? state.draft.localDataFile
          : purpose === "owner-key-file"
            ? state.draft.keyFile
            : purpose === "workspace-archive-file"
              ? state.draft.importArchive
              : state.draft.recoveryFile

      try {
        const result = await service.pickFile({
          purpose,
          // Save prompts are the artifact-creation default; the import
          // archive already exists, so it must be picked in open mode.
          ...(purpose === "workspace-archive-file" ? { mode: "open" as const } : {}),
          ...(defaultPath.length > 0 ? { defaultPath } : {}),
        })
        if (result.path === null) {
          return { status: "cancelled" }
        }
        if (purpose === "local-data-file") {
          updateDraft("storage", { localDataFile: result.path })
        } else if (purpose === "owner-key-file") {
          updateDraft("security", { keyFile: result.path })
        } else if (purpose === "workspace-archive-file") {
          updateDraft("storage", { importArchive: result.path })
        } else {
          updateDraft("recovery", { recoveryFile: result.path })
        }
        return { status: "picked", path: result.path }
      } catch (error) {
        const normalized = normalizeOnboardingError(error)
        return {
          status:
            normalized.category === "backend-unavailable"
              ? "unavailable"
              : "error",
          message:
            normalized.category === "backend-unavailable"
              ? "The file picker is unavailable because the setup backend is not connected."
              : normalized.message,
        }
      }
    },
    [
      service,
      state.draft.keyFile,
      state.draft.localDataFile,
      state.draft.recoveryFile,
      state.draft.importArchive,
      updateDraft,
    ],
  )

  const importArchive = useCallback(async (): Promise<boolean> => {
    if (
      importInFlightRef.current ||
      state.draft.importArchive.trim().length === 0 ||
      state.draft.importDestination.trim().length === 0
    ) {
      return false
    }
    if (!service.isBackendAvailable()) {
      dispatch({
        type: "import-failed",
        message:
          "The Trvaru backend is not connected to this window, so the archive cannot be imported.",
      })
      return false
    }

    importInFlightRef.current = true
    const startEpoch = inputEpochRef.current
    dispatch({ type: "import-started" })
    try {
      const receipt = await service.importWorkspace({
        archive: state.draft.importArchive,
        destination: state.draft.importDestination,
      })
      if (inputEpochRef.current !== startEpoch) {
        return false
      }
      dispatch({ type: "import-completed", receipt })
      return true
    } catch (error) {
      if (inputEpochRef.current !== startEpoch) {
        return false
      }
      const normalized = normalizeOnboardingError(error)
      dispatch({ type: "import-failed", message: normalized.message })
      return false
    } finally {
      importInFlightRef.current = false
    }
  }, [service, state.draft.importArchive, state.draft.importDestination])

  const pickDirectory = useCallback(
    async (
      purpose: OnboardingDirectoryPickPurpose,
    ): Promise<OnboardingPickerOutcome> => {
      try {
        const result = await service.pickDirectory({ purpose })
        if (result.path === null) {
          return { status: "cancelled" }
        }
        if (purpose === "local-storage-directory") {
          // Import destination: the picker chooses a parent folder; the
          // workspace folder name is appended so the destination stays
          // vacant (the engine refuses occupied destinations).
          updateDraft("storage", {
            importDestination: `${result.path.replace(/[\\/]+$/, "")}/Trvaru-workspace`,
          })
        }
        return { status: "picked", path: result.path }
      } catch (error) {
        const normalized = normalizeOnboardingError(error)
        return {
          status:
            normalized.category === "backend-unavailable"
              ? "unavailable"
              : "error",
          message:
            normalized.category === "backend-unavailable"
              ? "The directory picker is unavailable because the setup backend is not connected."
              : normalized.message,
        }
      }
    },
    [service, updateDraft],
  )

  const canValidatePreview =
    state.preview.status !== "pending" &&
    state.initialization.phase !== "submitting"
  const canInitialize =
    service.isBackendAvailable() &&
    state.validation.review.status === "valid" &&
    state.validation.review.authoritative &&
    state.preview.revision === state.formRevision &&
    (state.draft.mode === "existing" || state.draft.mode === "import"
      ? state.backend.status?.state !== "incomplete"
      : state.backend.status?.canInitialize !== false) &&
    state.initialization.phase !== "submitting" &&
    state.initialization.phase !== "completed"

  return {
    state,
    stepperSteps,
    latestProgress,
    progressSubscriptionError,
    updateDraft,
    updateSecrets,
    goToStep,
    goBack,
    goNext,
    validateStep,
    validateCurrentStep,
    validatePreview,
    initialize,
    cancelInitialization,
    testRemoteConnection,
    inspectPostgresEndpoint,
    importArchive,
    pickFile,
    pickDirectory,
    canValidatePreview,
    canInitialize,
    isEditableStep,
  }
}
