import { useMemo, type FormEvent } from "react"
import { ShieldCheck, TriangleAlert } from "lucide-react"

import { EncryptedMatrixField } from "@/components/matrix/encrypted-matrix-field"
import { ProtectedSurface } from "@/components/matrix/protected-surface"
import { Alert, AlertDescription, AlertTitle } from "@/components/ui/alert"
import {
  ONBOARDING_STEPS,
  type DetectedVaultPaths,
  type OnboardingInitializationResult,
} from "../contracts"
import { OnboardingFooter } from "../components/OnboardingFooter"
import { OnboardingHeader } from "../components/OnboardingHeader"
import { OnboardingStepHeader } from "../components/OnboardingStepHeader"
import { OnboardingStepper } from "../components/OnboardingStepper"
import { InitializationOverlay } from "../components/InitializationOverlay"
import { useOnboardingFlow } from "../hooks/use-onboarding-flow"
import {
  createTauriOnboardingService,
  type OnboardingService,
} from "../service"
import { CompletionStep } from "../steps/CompletionStep"
import { RecoveryStep } from "../steps/RecoveryStep"
import { ReviewStep } from "../steps/ReviewStep"
import { SecurityStep } from "../steps/SecurityStep"
import { StorageStep } from "../steps/StorageStep"
import { VaultStep } from "../steps/VaultStep"
import { WelcomeStep } from "../steps/WelcomeStep"
import {
  ONBOARDING_EXISTING_STEP_COPY,
  ONBOARDING_IMPORT_STEP_COPY,
  ONBOARDING_STEP_COPY,
} from "./onboarding-copy"

export function OnboardingScreen({
  service: providedService,
  onCompleted,
}: {
  service?: OnboardingService
  onCompleted?: (
    destination?: "credentials" | "projects",
    identity?: Pick<
      OnboardingInitializationResult,
      "profileId" | "storageType" | "storageLocation" | "vaultId" | "becameCurrent"
    >,
  ) => void
}) {
  const service = useMemo(
    () => providedService ?? createTauriOnboardingService(),
    [providedService],
  )
  const flow = useOnboardingFlow(service)
  const { state } = flow
  const currentStepIndex = ONBOARDING_STEPS.findIndex(
    (step) => step.id === state.currentStep,
  )
  // The stepper already lists only the steps that exist in the active mode
  // (existing-vault registration has no recovery step), so it is the single
  // source of truth for position and total instead of a second count.
  const activeStepCount = flow.stepperSteps.length
  const activeStepNumber =
    flow.stepperSteps.find((step) => step.id === state.currentStep)?.number ??
    currentStepIndex + 1
  const copy =
    state.draft.mode === "existing"
      ? ONBOARDING_EXISTING_STEP_COPY[state.currentStep]
      : state.draft.mode === "import"
        ? ONBOARDING_IMPORT_STEP_COPY[state.currentStep]
        : ONBOARDING_STEP_COPY[state.currentStep]
  const initializing = state.initialization.phase === "submitting"
  const completed = state.initialization.phase === "completed"

  function useDetectedVault(selection: DetectedVaultPaths): void {
    // Routing stays in the reducer: switch the draft to existing-vault
    // registration, then land on the step where only the master passphrase is
    // still missing (the owner key file remains editable there).
    flow.updateDraft("welcome", {
      mode: "existing",
      storageType: "local",
      localDataFile: selection.dataFile,
      keyFile: selection.keyFile,
      ...(selection.recoveryFile === undefined
        ? {}
        : { recoveryFile: selection.recoveryFile }),
    })
    flow.goToStep("security")
  }

  function startFresh(): void {
    // Only the form's intent changes. Retained files stay untouched on disk.
    flow.updateDraft("welcome", { mode: "create" })
    flow.goToStep("storage")
  }

  function renderStep() {
    switch (state.currentStep) {
      case "welcome":
        return (
          <WelcomeStep
            draft={state.draft}
            disabled={initializing}
            onDraftChange={(patch) => flow.updateDraft("welcome", patch)}
          />
        )
      case "storage":
        return (
          <StorageStep
            draft={state.draft}
            databaseUrl={state.secrets.databaseUrl}
            postgresPassword={state.secrets.postgresPassword}
            validation={state.validation.storage}
            connectionCheck={state.connectionCheck}
            importState={state.importState}
            disabled={initializing}
            onDraftChange={(patch) => flow.updateDraft("storage", patch)}
            onSecretsChange={(patch) => flow.updateSecrets("storage", patch)}
            onPickFile={() => flow.pickFile("local-data-file")}
            onPickArchive={() => flow.pickFile("workspace-archive-file")}
            onPickDestination={() =>
              flow.pickDirectory("local-storage-directory")
            }
            onTestConnection={flow.testRemoteConnection}
            onInspectEndpoint={flow.inspectPostgresEndpoint}
            onImport={flow.importArchive}
          />
        )
      case "security":
        return (
          <SecurityStep
            service={service}
            draft={state.draft}
            secrets={state.secrets}
            validation={state.validation.security}
            disabled={initializing}
            onDraftChange={(patch) => flow.updateDraft("security", patch)}
            onSecretsChange={(patch) => flow.updateSecrets("security", patch)}
            onPickFile={() => flow.pickFile("owner-key-file")}
          />
        )
      case "vault":
        return (
          <VaultStep
            draft={state.draft}
            validation={state.validation.vault}
            disabled={initializing}
            onDraftChange={(patch) => flow.updateDraft("vault", patch)}
          />
        )
      case "recovery":
        return (
          <RecoveryStep
            service={service}
            draft={state.draft}
            secrets={state.secrets}
            validation={state.validation.recovery}
            disabled={initializing}
            onDraftChange={(patch) => flow.updateDraft("recovery", patch)}
            onSecretsChange={(patch) => flow.updateSecrets("recovery", patch)}
            onPickFile={() => flow.pickFile("recovery-kit-file")}
          />
        )
      case "review":
        return (
          <ReviewStep
            draft={state.draft}
            preview={state.preview}
            validation={state.validation.review}
            backendPhase={state.backend.phase}
            initialization={state.initialization}
            masterSecretPresent={state.secrets.masterPassphrase.length > 0}
            recoverySecretPresent={state.secrets.recoveryPassphrase.length > 0}
            remoteSecretPresent={
              state.secrets.databaseUrl.length > 0 ||
              state.secrets.postgresPassword.length > 0
            }
            canValidate={flow.canValidatePreview}
            service={service}
            onValidatePreview={flow.validatePreview}
            onNavigateToStep={flow.goToStep}
            onUseDetectedVault={useDetectedVault}
            onStartFresh={startFresh}
          />
        )
      case "completion":
        return (
          <CompletionStep
            result={state.initialization.result}
            draft={state.draft}
            service={service}
            onOpenWorkspace={(destination) =>
              onCompleted?.(
                destination,
                state.initialization.result
                  ? {
                      profileId: state.initialization.result.profileId,
                      storageType: state.initialization.result.storageType,
                      storageLocation:
                        state.initialization.result.storageLocation,
                      vaultId: state.initialization.result.vaultId,
                      becameCurrent: state.initialization.result.becameCurrent,
                    }
                  : undefined,
              )
            }
          />
        )
    }
  }

  const onReview = state.currentStep === "review"
  const reviewReady =
    onReview &&
    flow.canInitialize &&
    state.preview.status === "valid" &&
    state.preview.revision === state.formRevision
  const existingMode =
    state.draft.mode === "existing" || state.draft.mode === "import"
  const primaryLabel = onReview
    ? reviewReady
      ? existingMode
        ? "Register existing vault"
        : "Create vault"
      : "Review configuration"
    : state.currentStep === "welcome"
      ? state.draft.mode === "import"
        ? "Continue with archive import"
        : existingMode
          ? "Continue with existing vault"
          : "Begin setup"
      : state.currentStep === "recovery"
        ? "Configure recovery"
        : "Continue"
  const validationPending =
    (state.currentStep === "storage" && state.validation.storage.status === "pending") ||
    (state.currentStep === "security" && state.validation.security.status === "pending") ||
    (state.currentStep === "vault" && state.validation.vault.status === "pending") ||
    (state.currentStep === "recovery" && state.validation.recovery.status === "pending")
  const primaryPending =
    validationPending || (onReview && state.preview.status === "pending")
  // A tested non-transaction-capable remote deployment is not merely an
  // invalid form value: its outcome is recorded by the engine probe, so
  // Continue is disabled until the user edits the connection (including the
  // URL, which clears this recorded state) or selects local storage.
  const blockedByIncapableRemote =
    state.currentStep === "storage" &&
    state.draft.storageType !== "local" &&
    state.connectionCheck.status === "failed" &&
    state.connectionCheck.transactionCapable === false
  const primaryDisabled = primaryPending || blockedByIncapableRemote

  function onSubmit(event: FormEvent<HTMLFormElement>): void {
    event.preventDefault()
    if (onReview) {
      if (reviewReady) {
        void flow.initialize()
      } else {
        void flow.validatePreview()
      }
      return
    }
    void flow.goNext()
  }

  return (
    <main className="relative h-full overflow-hidden bg-background text-foreground">
      <EncryptedMatrixField className="z-0" />
      <div className="relative z-10 h-full overflow-x-clip overflow-y-auto">
        {/* One centered element: the whole setup block (header, alerts,
            stepper, step form) is a single column centered in the window on
            both axes. It grows beyond the viewport on short windows and
            scrolls; it never hugs the top edge or stretches. */}
        <div className="flex min-h-full flex-col px-(--spacing-page-x) py-6 lg:px-(--spacing-page-x-lg)">
          <ProtectedSurface className="mx-auto my-auto w-full max-w-5xl">
            <OnboardingHeader backendPhase={state.backend.phase} />

        {state.backend.phase !== "available" ? (
          <Alert className="mb-6" data-testid="backend-foundation-warning">
            <ShieldCheck aria-hidden="true" />
            <AlertTitle>Setup cannot finish without the engine</AlertTitle>
            <AlertDescription>
              {state.backend.message ??
                "The Trvaru engine is not fully available to this window."}{" "}
              Validation, encryption, and initialization only happen in the
              engine — nothing entered in this window alone creates or approves
              a vault.
            </AlertDescription>
          </Alert>
        ) : null}

        {state.backend.status !== null &&
        (state.backend.status.state !== "not-configured" ||
          !state.backend.status.canInitialize) ? (
          state.backend.status.storageFilePresent === false ||
          state.backend.status.keyFilePresent === false ? (
            <Alert className="mb-6" variant="destructive">
              <TriangleAlert aria-hidden="true" />
              <AlertTitle>Configured vault files are missing on this computer</AlertTitle>
              <AlertDescription>
                {state.backend.status.message ??
                  "This device has a Trvaru profile, but its vault or owner key file is not on this computer."}{" "}
                Restore those files to use the existing profile, or use “Use an
                existing vault” on the first step to register a vault whose
                files are present. Setup never overwrites the registered
                profile.
              </AlertDescription>
            </Alert>
          ) : state.backend.status.canAddProfile ? (
            <Alert className="mb-6">
              <ShieldCheck aria-hidden="true" />
              <AlertTitle>Adding a profile beside the existing setup</AlertTitle>
              <AlertDescription>
                {state.backend.status.message ??
                  "Trvaru is already configured. You can add another profile without overwriting it."}{" "}
                Choose a new profile id and new storage, owner key, and recovery
                files below. Occupied destinations are refused by the engine.
              </AlertDescription>
            </Alert>
          ) : (
            <Alert className="mb-6">
              <TriangleAlert aria-hidden="true" />
              <AlertTitle>Existing or incomplete installation detected</AlertTitle>
              <AlertDescription>
                {state.backend.status.message ??
                  "Setup will not overwrite what already exists. Inspect the incomplete installation for safe recovery guidance before trying again."}
              </AlertDescription>
            </Alert>
          )
        ) : null}

        <div className="grid items-start gap-6 pt-2 lg:grid-cols-[13rem_minmax(0,1fr)] lg:gap-6">
          <aside className="min-w-0 lg:sticky lg:top-4">
            <OnboardingStepper
              steps={flow.stepperSteps}
              onSelect={flow.goToStep}
              navigationDisabled={initializing}
            />
          </aside>

          <form
            onSubmit={onSubmit}
            noValidate
            className="flex min-w-0 flex-1 flex-col"
            aria-label={`${ONBOARDING_STEPS[currentStepIndex].title} step`}
          >
            <OnboardingStepHeader
              step={activeStepNumber}
              total={activeStepCount}
              heading={copy.heading}
              summary={copy.summary}
            />

            <div
              key={state.currentStep}
              className="mt-6 motion-reduce:animate-none"
            >
              {renderStep()}
            </div>

            {!initializing && !completed ? (
              <OnboardingFooter
                canGoBack={currentStepIndex > 0}
                primaryLabel={primaryLabel}
                primaryDisabled={primaryDisabled}
                primaryPending={primaryPending}
                completionStep={state.currentStep === "completion"}
                onBack={flow.goBack}
              />
            ) : null}
          </form>
          </div>
          </ProtectedSurface>
        </div>
      </div>

      {initializing ? (
        <InitializationOverlay
          latestProgress={flow.latestProgress}
          subscriptionError={flow.progressSubscriptionError}
          cancellation={state.initialization.cancellation}
          onCancelRequest={() => void flow.cancelInitialization()}
        />
      ) : null}
    </main>
  )
}
