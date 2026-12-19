import { useState } from "react"
import { CircleCheck, Database, LoaderCircle, TriangleAlert } from "lucide-react"

import { Alert, AlertDescription, AlertTitle } from "@/components/ui/alert"
import { Button } from "@/components/ui/button"
import { Checkbox } from "@/components/ui/checkbox"
import { FieldDescription, FieldError } from "@/components/ui/field"
import { Input } from "@/components/ui/input"
import { Label } from "@/components/ui/label"
import type {
  OnboardingConnectionCheckState,
  OnboardingDraft,
  OnboardingImportState,
  OnboardingPickerOutcome,
  OnboardingStepValidationState,
} from "../contracts"
import {
  firstIssueForField,
  sanitizeDisplayText,
  unmappedIssues,
} from "../contracts/validation"
import { describedBy } from "@/lib/utils"
import { ArtifactPathField } from "../components/ArtifactPathField"
import { SecretInput } from "../components/SecretInput"
import { StorageSelector } from "../components/StorageSelector"
import { StepValidationFeedback } from "../components/StepValidationFeedback"

const STORAGE_FIELDS = [
  "storage.dataFile",
  "storage.database",
  "storage.databaseCollection",
  "storage.vaultCollection",
  "mongoUri",
  "import.archive",
  "import.destination",
]

export function StorageStep({
  draft,
  mongoUri,
  validation,
  connectionCheck,
  importState,
  disabled = false,
  onDraftChange,
  onMongoUriChange,
  onPickFile,
  onPickArchive,
  onPickDestination,
  onTestConnection,
  onImport,
}: {
  draft: OnboardingDraft
  mongoUri: string
  validation: OnboardingStepValidationState
  connectionCheck: OnboardingConnectionCheckState
  importState: OnboardingImportState
  disabled?: boolean
  onDraftChange: (patch: Partial<OnboardingDraft>) => void
  onMongoUriChange: (value: string) => void
  onPickFile: () => Promise<OnboardingPickerOutcome>
  onPickArchive: () => Promise<OnboardingPickerOutcome>
  onPickDestination: () => Promise<OnboardingPickerOutcome>
  onTestConnection: () => Promise<boolean>
  onImport: () => Promise<boolean>
}) {
  const [pickerMessage, setPickerMessage] = useState<string | null>(null)
  const [archivePickerMessage, setArchivePickerMessage] = useState<string | null>(null)
  const [destinationPickerMessage, setDestinationPickerMessage] = useState<string | null>(null)
  const dataFileIssue = firstIssueForField(validation.issues, "storage.dataFile")
  const databaseIssue = firstIssueForField(validation.issues, "storage.database")
  const databaseCollectionIssue = firstIssueForField(
    validation.issues,
    "storage.databaseCollection",
  )
  const vaultCollectionIssue = firstIssueForField(
    validation.issues,
    "storage.vaultCollection",
  )
  const mongoUriIssue = firstIssueForField(validation.issues, "mongoUri")
  const archiveIssue = firstIssueForField(validation.issues, "import.archive")
  const destinationIssue = firstIssueForField(validation.issues, "import.destination")
  const remainingIssues = unmappedIssues(validation.issues, STORAGE_FIELDS)

  async function chooseDataFile(): Promise<void> {
    setPickerMessage(null)
    const outcome = await onPickFile()
    if (outcome.status === "unavailable" || outcome.status === "error") {
      setPickerMessage(
        `${outcome.message} Enter the protected destination path manually instead.`,
      )
    }
  }

  async function chooseArchive(): Promise<void> {
    setArchivePickerMessage(null)
    const outcome = await onPickArchive()
    if (outcome.status === "unavailable" || outcome.status === "error") {
      setArchivePickerMessage(
        `${outcome.message} Enter the archive path manually instead.`,
      )
    }
  }

  async function chooseDestination(): Promise<void> {
    setDestinationPickerMessage(null)
    const outcome = await onPickDestination()
    if (outcome.status === "unavailable" || outcome.status === "error") {
      setDestinationPickerMessage(
        `${outcome.message} Enter the destination folder path manually instead.`,
      )
    }
  }

  const importing = importState.phase === "importing"
  const importLocked = importing || draft.importCompleted

  if (draft.mode === "import") {
    return (
      <div className="flex flex-col gap-4">
        <ArtifactPathField
          inputId="import-archive-file"
          label="Workspace archive"
          tooltipContent="The Trvaru workspace export archive (.zip) you produced with Settings → Export. Trvaru verifies its integrity index before unpacking anything."
          value={draft.importArchive}
          placeholder="/path/to/trvaru-workspace-2026-01-01.zip"
          disabled={disabled || importLocked}
          error={archiveIssue?.message ?? null}
          pickerMessage={archivePickerMessage}
          onChange={(importArchive) =>
            onDraftChange({ importArchive, importCompleted: false })
          }
          onPickFile={chooseArchive}
        />

        <div className="flex flex-col gap-2">
          <Label htmlFor="import-destination">New workspace folder</Label>
          <div className="flex items-center gap-2">
            <Input
              id="import-destination"
              value={draft.importDestination}
              onChange={(event) =>
                onDraftChange({
                  importDestination: event.target.value,
                  importCompleted: false,
                })
              }
              placeholder="/path/to/Trvaru-workspace"
              disabled={disabled || importLocked}
              aria-invalid={destinationIssue ? true : undefined}
              aria-describedby={describedBy(
                "import-destination-help",
                destinationIssue ? "import-destination-error" : null,
              )}
              autoComplete="off"
            />
            <Button
              type="button"
              variant="outline"
              disabled={disabled || importLocked}
              onClick={() => {
                void chooseDestination()
              }}
            >
              Choose folder
            </Button>
          </div>
          <FieldDescription id="import-destination-help">
            A folder that does not exist yet. Choose folder picks a parent
            and appends “Trvaru-workspace”; the archive is unpacked there
            after verification. An occupied destination is refused and
            nothing is overwritten.
          </FieldDescription>
          {destinationIssue ? (
            <FieldError id="import-destination-error">
              {destinationIssue.message}
            </FieldError>
          ) : null}
          {destinationPickerMessage ? (
            <p className="text-caption text-muted-foreground" role="status">
              {destinationPickerMessage}
            </p>
          ) : null}
        </div>

        <div className="flex flex-col gap-2 border-t pt-4 sm:flex-row sm:items-center">
          <Button
            type="button"
            variant="outline"
            disabled={
              disabled ||
              draft.importCompleted ||
              importing ||
              draft.importArchive.trim().length === 0 ||
              draft.importDestination.trim().length === 0
            }
            onClick={() => {
              void onImport()
            }}
          >
            {importing ? (
              <LoaderCircle className="motion-safe:animate-spin motion-reduce:animate-none" aria-hidden="true" />
            ) : null}
            {draft.importCompleted
              ? "Archive imported"
              : importing
                ? "Importing archive…"
                : "Import archive"}
          </Button>
          <p className="text-caption text-muted-foreground">
            Verifies every archived file, then unpacks. Afterwards you prove
            the master passphrase on the next step — the archive itself
            contains no usable owner key.
          </p>
        </div>

        {importState.phase === "failed" && importState.message ? (
          <Alert variant="destructive">
            <TriangleAlert aria-hidden="true" />
            <AlertTitle>Import failed safely</AlertTitle>
            <AlertDescription>
              {sanitizeDisplayText(importState.message, 320)}
            </AlertDescription>
          </Alert>
        ) : null}

        <StepValidationFeedback
          message={validation.message}
          authoritative={validation.authoritative}
          status={validation.status}
          issues={remainingIssues}
        />
      </div>
    )
  }

  return (
    <div className="flex flex-col gap-4">
      <StorageSelector
        value={draft.storageType}
        disabled={disabled}
        onChange={(storageType) => onDraftChange({ storageType })}
      />

      {importState.receipt && draft.importCompleted ? (
        <Alert>
          <CircleCheck aria-hidden="true" />
          <AlertTitle>Archive imported</AlertTitle>
          <AlertDescription>
            {importState.receipt.files} files ({importState.receipt.bytes}{" "}
            bytes) were unpacked to{" "}
            <span className="font-mono text-xs break-all">
              {sanitizeDisplayText(importState.receipt.path)}
            </span>
            . Registration below proves the master passphrase for this
            imported vault.
          </AlertDescription>
        </Alert>
      ) : null}

      {draft.storageType === "local" ? (
        <ArtifactPathField
          inputId="storage-data-file"
          label={
            draft.mode === "existing"
              ? "Existing encrypted container file"
              : "Encrypted container file"
          }
          tooltipContent={
            draft.mode === "existing"
              ? "The container file of a vault that was already initialized. Registration only reads it to prove your owner key belongs to it — nothing is created or overwritten."
              : "A single protected file that will hold the encrypted database on this device. It is created during initialization, not when you choose the path."
          }
          value={draft.localDataFile}
          placeholder="/path/to/Trvaru/container.kvx"
          disabled={disabled}
          error={dataFileIssue?.message ?? null}
          pickerMessage={pickerMessage}
          onChange={(localDataFile) => onDraftChange({ localDataFile })}
          onPickFile={chooseDataFile}
        />
      ) : (
        <div className="flex flex-col gap-4 border-t pt-4">
          <div>
            <h3 className="flex items-center gap-2 text-section-title font-semibold">
              <Database className="size-4 text-muted-foreground" aria-hidden="true" />
              MongoDB settings
            </h3>
            <p className="mt-1 text-caption text-muted-foreground">
              Database and collection names are non-secret configuration. The
              connection URI is used only to validate, test, and{" "}
              {draft.mode === "existing" ? "register" : "initialize"} storage;
              it is never saved. MongoDB must be a replica set or sharded
              cluster: a standalone mongod does not support the transactions
              Trvaru requires, while a single-member replica set does.
            </p>
          </div>

          <div className="grid gap-4 md:grid-cols-3">
            <div className="flex flex-col gap-2">
              <Label htmlFor="mongo-database">Database</Label>
              <Input
                id="mongo-database"
                value={draft.mongoDatabase}
                onChange={(event) =>
                  onDraftChange({ mongoDatabase: event.target.value })
                }
                placeholder="Trvaru"
                disabled={disabled}
                aria-invalid={databaseIssue ? true : undefined}
                aria-describedby={describedBy(
                  databaseIssue ? "mongo-database-error" : null,
                )}
                autoComplete="off"
              />
              {databaseIssue ? (
                <FieldError id="mongo-database-error">{databaseIssue.message}</FieldError>
              ) : null}
            </div>
            <div className="flex flex-col gap-2">
              <Label htmlFor="mongo-database-collection">Database collection</Label>
              <Input
                id="mongo-database-collection"
                value={draft.mongoDatabaseCollection}
                onChange={(event) =>
                  onDraftChange({ mongoDatabaseCollection: event.target.value })
                }
                placeholder="databases"
                disabled={disabled}
                aria-invalid={databaseCollectionIssue ? true : undefined}
                aria-describedby={describedBy(
                  databaseCollectionIssue ? "mongo-database-collection-error" : null,
                )}
                autoComplete="off"
              />
              {databaseCollectionIssue ? (
                <FieldError id="mongo-database-collection-error">
                  {databaseCollectionIssue.message}
                </FieldError>
              ) : null}
            </div>
            <div className="flex flex-col gap-2">
              <Label htmlFor="mongo-vault-collection">Vault collection</Label>
              <Input
                id="mongo-vault-collection"
                value={draft.mongoVaultCollection}
                onChange={(event) =>
                  onDraftChange({ mongoVaultCollection: event.target.value })
                }
                placeholder="vaults"
                disabled={disabled}
                aria-invalid={vaultCollectionIssue ? true : undefined}
                aria-describedby={describedBy(
                  vaultCollectionIssue ? "mongo-vault-collection-error" : null,
                )}
                autoComplete="off"
              />
              {vaultCollectionIssue ? (
                <FieldError id="mongo-vault-collection-error">
                  {vaultCollectionIssue.message}
                </FieldError>
              ) : null}
            </div>
          </div>

          <SecretInput
            id="mongo-uri"
            label="MongoDB connection URI"
            value={mongoUri}
            onChange={onMongoUriChange}
            placeholder="mongodb+srv://…"
            disabled={disabled}
            autoComplete="off"
            error={mongoUriIssue?.message ?? null}
            description="Never written to the profile configuration, browser storage, logs, progress events, or the review summary."
          />

          <div className="flex items-start gap-3 border-t pt-4">
            <Checkbox
              id="mongo-allow-insecure"
              checked={draft.mongoAllowInsecureTransport}
              disabled={disabled}
              onCheckedChange={(checked) =>
                onDraftChange({ mongoAllowInsecureTransport: checked === true })
              }
              aria-describedby="mongo-allow-insecure-help"
            />
            <div className="flex flex-col gap-1">
              <Label htmlFor="mongo-allow-insecure" relaxed>
                Allow insecure remote transport
              </Label>
              <FieldDescription id="mongo-allow-insecure-help">
                Leave this off for normal deployments. Trvaru checks transport
                encryption before connecting and may still reject an insecure
                remote deployment even when this is enabled.
              </FieldDescription>
            </div>
          </div>

          {draft.mongoAllowInsecureTransport ? (
            <Alert variant="destructive">
              <TriangleAlert aria-hidden="true" />
              <AlertTitle>Insecure transport explicitly enabled</AlertTitle>
              <AlertDescription>
                Zero-knowledge encryption protects content confidentiality, but
                insecure transport still exposes metadata and is inappropriate for
                normal remote deployments.
              </AlertDescription>
            </Alert>
          ) : null}

          <div className="flex flex-col gap-2 sm:flex-row sm:items-center">
            <Button
              type="button"
              variant="outline"
              disabled={
                disabled ||
                connectionCheck.status === "pending" ||
                mongoUri.length === 0
              }
              onClick={() => {
                void onTestConnection()
              }}
            >
              {connectionCheck.status === "pending" ? (
                <LoaderCircle className="motion-safe:animate-spin motion-reduce:animate-none" aria-hidden="true" />
              ) : null}
              Test connection
            </Button>
            {connectionCheck.message ? (
              <div className="flex flex-col gap-2">
                <p
                  className={
                    connectionCheck.status === "failed"
                      ? "text-sm text-destructive"
                      : "text-sm text-muted-foreground"
                  }
                  role={connectionCheck.status === "failed" ? "alert" : "status"}
                >
                  {connectionCheck.message}
                </p>
                {connectionCheck.status === "failed" ? (
                  <div className="flex flex-wrap gap-2">
                    <Button
                      type="button"
                      variant="outline"
                      size="sm"
                      disabled={disabled}
                      onClick={() => {
                        document.getElementById("mongo-uri")?.focus()
                      }}
                    >
                      Edit connection
                    </Button>
                    <Button
                      type="button"
                      variant="outline"
                      size="sm"
                      disabled={disabled}
                      onClick={() => onDraftChange({ storageType: "local" })}
                    >
                      Use Local file instead
                    </Button>
                  </div>
                ) : null}
              </div>
            ) : (
              <p className="text-sm text-muted-foreground">
                Optional advance check.{" "}
                {draft.mode === "existing"
                  ? "Registration always performs its own connection and binding verification."
                  : "Initialization always performs its own connection and transaction verification."}
              </p>
            )}
          </div>
        </div>
      )}

      <StepValidationFeedback
        message={validation.message}
        authoritative={validation.authoritative}
        status={validation.status}
        issues={remainingIssues}
      />
    </div>
  )
}
