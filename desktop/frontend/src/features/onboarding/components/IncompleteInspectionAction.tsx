import { useState } from "react"
import { LoaderCircle, SearchCheck, TriangleAlert } from "lucide-react"

import { Alert, AlertDescription, AlertTitle } from "@/components/ui/alert"
import { Button } from "@/components/ui/button"
import type { DetectedVaultPaths, OnboardingDraft } from "../contracts/form"
import { storageProviderLabel } from "../contracts/form"
import type { OnboardingIncompleteInspectionResult } from "../contracts"
import { sanitizeDisplayText } from "../contracts/validation"
import { normalizeOnboardingError, type OnboardingService } from "../service"
import { buildStorageConfig } from "../hooks/request-mapping"
import { SecretInput } from "./SecretInput"

const INSPECTION_STATE_LABELS: Record<
  OnboardingIncompleteInspectionResult["state"],
  string
> = {
  none: "no incomplete setup found",
  incomplete: "incomplete setup found",
  ambiguous: "inspection result is uncertain",
}

const DATA_FILE_ARTIFACT = "data-file"
const OWNER_KEY_ARTIFACT = "owner-key-file"
const RECOVERY_KIT_ARTIFACT = "recovery-kit"
const REMOTE_DATABASE_ARTIFACTS = new Set([
  "mongodb-database",
  "postgres-database",
])

function artifactPaths(
  artifacts: OnboardingIncompleteInspectionResult["artifacts"],
  artifactKind: string,
): string[] {
  return artifacts
    .filter((artifact) => artifact.artifactKind === artifactKind)
    .map((artifact) => artifact.path)
}

function uniquePath(paths: string[]): string | null {
  return paths.length === 1 ? paths[0] : null
}

/**
 * Only a single container file plus a single owner key file identify one
 * vault. Several candidates are ambiguous and must be chosen by the operator
 * instead of guessing.
 */
function detectedVaultPaths(
  artifacts: OnboardingIncompleteInspectionResult["artifacts"],
): DetectedVaultPaths | null {
  const dataFile = uniquePath(artifactPaths(artifacts, DATA_FILE_ARTIFACT))
  const keyFile = uniquePath(artifactPaths(artifacts, OWNER_KEY_ARTIFACT))
  if (dataFile === null || keyFile === null) {
    return null
  }
  const recoveryFile = uniquePath(
    artifactPaths(artifacts, RECOVERY_KIT_ARTIFACT),
  )
  return {
    dataFile,
    keyFile,
    ...(recoveryFile === null ? {} : { recoveryFile }),
  }
}

export function IncompleteInspectionAction({
  draft,
  service,
  onUseDetected,
  onStartFresh,
}: {
  draft: OnboardingDraft
  service: OnboardingService
  /**
   * Omitted where navigation is no longer possible (for example the completion
   * screen); the detected paths are then informational only and no action is
   * offered.
   */
  onUseDetected?: (selection: DetectedVaultPaths) => void
  onStartFresh?: () => void
}) {
  const [pending, setPending] = useState(false)
  const [inspection, setInspection] =
    useState<OnboardingIncompleteInspectionResult | null>(null)
  const [errorMessage, setErrorMessage] = useState<string | null>(null)
  const [remoteInspectionUrl, setRemoteInspectionUrl] = useState("")
  const detectedVault = inspection
    ? detectedVaultPaths(inspection.artifacts)
    : null
  const remoteDatabaseDetected =
    inspection !== null &&
    inspection.artifacts.some((artifact) =>
      REMOTE_DATABASE_ARTIFACTS.has(artifact.artifactKind),
    )
  const providerLabel = storageProviderLabel(draft.storageType)
  const ambiguousLocalArtifacts =
    inspection !== null &&
    detectedVault === null &&
    (artifactPaths(inspection.artifacts, DATA_FILE_ARTIFACT).length > 1 ||
      artifactPaths(inspection.artifacts, OWNER_KEY_ARTIFACT).length > 1)

  async function inspect(): Promise<void> {
    setPending(true)
    setErrorMessage(null)
    try {
      const result = await service.inspectIncomplete({
        profileId: draft.profileId,
        storage: buildStorageConfig(draft),
        keyFile: draft.keyFile,
        recoveryFile: draft.recoveryFile,
        ...(draft.storageType !== "local" && remoteInspectionUrl.length > 0
          ? { databaseUrl: remoteInspectionUrl }
          : {}),
      })
      setInspection(result)
    } catch (error) {
      setInspection(null)
      setErrorMessage(normalizeOnboardingError(error).message)
    } finally {
      // The one-time server-inspection credential is dropped immediately after
      // the IPC operation settles. JavaScript string erasure is best-effort,
      // but retaining it in React state would be an avoidable copy.
      setRemoteInspectionUrl("")
      setPending(false)
    }
  }

  return (
    <div className="border border-dashed p-3">
      <div className="flex flex-col gap-3">
        <div>
          <h4 className="text-sm font-medium">Incomplete setup inspection</h4>
          <p className="mt-1 text-caption text-muted-foreground">
            Inspection examines files left behind by an interrupted setup without
            decrypting them; it cannot prove a passphrase is correct. If you
            supply the connection URL, it is used once for a server lookup, held
            only in memory, and never stored.
          </p>
        </div>
        {draft.storageType !== "local" ? (
          <SecretInput
            id="remote-inspection-url"
            label={`${providerLabel} connection URL for one-time inspection`}
            value={remoteInspectionUrl}
            onChange={setRemoteInspectionUrl}
            description="Optional. Used only for this inspection, never persisted or returned. Leave empty to receive an explicit server-state-unknown result."
            placeholder={
              draft.storageType === "mongodb"
                ? "mongodb://…"
                : "postgresql://…"
            }
            disabled={pending || !service.isBackendAvailable()}
            autoComplete="off"
          />
        ) : null}
        <div>
          <Button
            type="button"
            variant="outline"
            disabled={pending || !service.isBackendAvailable()}
            onClick={() => {
              void inspect()
            }}
          >
            {pending ? (
              <LoaderCircle className="motion-safe:animate-spin motion-reduce:animate-none" aria-hidden="true" />
            ) : (
              <SearchCheck aria-hidden="true" />
            )}
            Inspect incomplete setup
          </Button>
        </div>
      </div>

      {errorMessage ? (
        <Alert className="mt-3" variant="destructive">
          <TriangleAlert aria-hidden="true" />
          <AlertTitle>Inspection failed safely</AlertTitle>
          <AlertDescription>{errorMessage}</AlertDescription>
        </Alert>
      ) : null}

      {inspection ? (
        <div className="mt-3 rounded-control bg-muted/50 p-3" role="status">
          <p className="text-sm font-medium">
            Backend inspection: {INSPECTION_STATE_LABELS[inspection.state]}
          </p>
          <ul className="mt-2 list-inside list-disc space-y-1 text-caption text-muted-foreground">
            {inspection.guidance.map((item) => (
              <li key={item}>{sanitizeDisplayText(item, 320)}</li>
            ))}
          </ul>
          {inspection.artifacts.length > 0 ? (
            <ul className="mt-3 space-y-1 text-xs break-words text-muted-foreground">
              {inspection.artifacts.map((artifact) => (
                <li key={`${artifact.artifactKind}:${artifact.path}`}>
                  <span className="font-medium text-foreground">
                    {sanitizeDisplayText(artifact.artifactKind, 96)}
                  </span>{" "}
                  · {sanitizeDisplayText(artifact.kind, 96)} · {artifact.consistency} ·{" "}
                  {sanitizeDisplayText(artifact.path, 320)}
                </li>
              ))}
            </ul>
          ) : null}
        </div>
      ) : null}

      {detectedVault && onUseDetected && onStartFresh ? (
        <div className="mt-3 rounded-control border bg-background p-3">
          <p className="text-sm font-medium">Detected vault artifacts</p>
          <p className="mt-1 text-caption text-muted-foreground">
            These paths were found on disk. Using them only fills the form: the
            engine still proves the master passphrase, the owner-key binding,
            and the container database when you register.
          </p>
          <dl className="mt-2 space-y-1 text-xs">
            <div className="flex flex-col gap-(--spacing-group-tight) sm:flex-row sm:gap-2">
              <dt className="shrink-0 font-medium">Encrypted container</dt>
              <dd className="min-w-0 font-mono break-all text-muted-foreground">
                {sanitizeDisplayText(detectedVault.dataFile, 320)}
              </dd>
            </div>
            <div className="flex flex-col gap-(--spacing-group-tight) sm:flex-row sm:gap-2">
              <dt className="shrink-0 font-medium">Owner key file</dt>
              <dd className="min-w-0 font-mono break-all text-muted-foreground">
                {sanitizeDisplayText(detectedVault.keyFile, 320)}
              </dd>
            </div>
            {detectedVault.recoveryFile ? (
              <div className="flex flex-col gap-(--spacing-group-tight) sm:flex-row sm:gap-2">
                <dt className="shrink-0 font-medium">Recovery kit</dt>
                <dd className="min-w-0 font-mono break-all text-muted-foreground">
                  {sanitizeDisplayText(detectedVault.recoveryFile, 320)}
                </dd>
              </div>
            ) : null}
          </dl>
          <div className="mt-3 flex flex-wrap gap-2">
            <Button
              type="button"
              disabled={pending}
              onClick={() => onUseDetected(detectedVault)}
            >
              Use detected vault
            </Button>
            <Button
              type="button"
              variant="outline"
              disabled={pending}
              onClick={onStartFresh}
            >
              Start fresh with new locations
            </Button>
          </div>
          <p className="mt-2 text-caption text-muted-foreground">
            Starting fresh only changes what this form will create. It does not
            delete, move, or overwrite the retained files; remove them yourself
            only after you no longer need them.
          </p>
        </div>
      ) : null}

      {inspection !== null && detectedVault === null && remoteDatabaseDetected ? (
        <p className="mt-3 text-caption text-muted-foreground">
          A remote database was detected. Registering it needs a connection
          URL, so no local path prefill is offered; enter the datastore details
          and URL on the storage step.
        </p>
      ) : null}

      {ambiguousLocalArtifacts ? (
        <p className="mt-3 text-caption text-muted-foreground">
          More than one container file or owner key file was detected, so no
          single vault can be chosen automatically. Pick the correct paths
          yourself.
        </p>
      ) : null}
    </div>
  )
}
