import { useEffect, useState } from "react"
import {
  CircleCheck,
  Database,
  LoaderCircle,
  TriangleAlert,
  Zap,
} from "lucide-react"

import { Alert, AlertDescription, AlertTitle } from "@/components/ui/alert"
import { Button } from "@/components/ui/button"
import { Checkbox } from "@/components/ui/checkbox"
import { FieldDescription, FieldError } from "@/components/ui/field"
import { Input } from "@/components/ui/input"
import { Label } from "@/components/ui/label"
import {
  NativeSelect,
  NativeSelectOption,
} from "@/components/ui/native-select"
import { RadioGroup, RadioGroupItem } from "@/components/ui/radio-group"
import type {
  OnboardingConnectionCheckState,
  OnboardingDraft,
  OnboardingImportState,
  OnboardingPickerOutcome,
  OnboardingSecretDraft,
  OnboardingStepValidationState,
  PostgresEndpointInfoResult,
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
  "storage.schema",
  "storage.host",
  "storage.port",
  "storage.username",
  "storage.sslMode",
  "storage.caCert",
  "storage.connectTimeout",
  "postgresPassword",
  "databaseUrl",
  "import.archive",
  "import.destination",
]

const POSTGRES_SSL_MODES = [
  { value: "prefer", label: "prefer — TLS when available" },
  { value: "require", label: "require — TLS mandatory" },
  { value: "verify-ca", label: "verify-ca — verify the server certificate" },
  { value: "verify-full", label: "verify-full — verify certificate and hostname" },
  { value: "disable", label: "disable — loopback or insecure opt-in only" },
] as const

export function StorageStep({
  draft,
  databaseUrl,
  postgresPassword,
  validation,
  connectionCheck,
  importState,
  disabled = false,
  onDraftChange,
  onSecretsChange,
  onPickFile,
  onPickArchive,
  onPickDestination,
  onTestConnection,
  onInspectEndpoint,
  onImport,
}: {
  draft: OnboardingDraft
  databaseUrl: string
  postgresPassword: string
  validation: OnboardingStepValidationState
  connectionCheck: OnboardingConnectionCheckState
  importState: OnboardingImportState
  disabled?: boolean
  onDraftChange: (patch: Partial<OnboardingDraft>) => void
  onSecretsChange: (patch: Partial<OnboardingSecretDraft>) => void
  onPickFile: () => Promise<OnboardingPickerOutcome>
  onPickArchive: () => Promise<OnboardingPickerOutcome>
  onPickDestination: () => Promise<OnboardingPickerOutcome>
  onTestConnection: () => Promise<boolean>
  onInspectEndpoint: (url: string) => Promise<PostgresEndpointInfoResult | null>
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
  const schemaIssue = firstIssueForField(validation.issues, "storage.schema")
  const hostIssue = firstIssueForField(validation.issues, "storage.host")
  const portIssue = firstIssueForField(validation.issues, "storage.port")
  const usernameIssue = firstIssueForField(validation.issues, "storage.username")
  const passwordIssue = firstIssueForField(validation.issues, "postgresPassword")
  const databaseUrlIssue = firstIssueForField(validation.issues, "databaseUrl")
  const archiveIssue = firstIssueForField(validation.issues, "import.archive")
  const destinationIssue = firstIssueForField(validation.issues, "import.destination")
  const remainingIssues = unmappedIssues(validation.issues, STORAGE_FIELDS)

  const isPostgres = draft.storageType === "postgresql"
  const isNeon = draft.storageType === "neon"
  const manualPostgres = isPostgres && draft.postgresInputMode === "fields"
  // The URL is required to test: typed directly in URL mode, composed from
  // the manual fields (host + database are the minimum) otherwise.
  const canTestConnection =
    draft.storageType !== "local" &&
    (manualPostgres
      ? draft.postgresHost.trim().length > 0 &&
        draft.postgresDatabase.trim().length > 0
      : databaseUrl.trim().length > 0)

  // Neon endpoint readout: non-secret host/database/direct-vs-pooler facts
  // from the engine's URL parser. It degrades to "unparseable" silently —
  // field validation is the honest signal, never a fabricated endpoint.
  const [endpointInspection, setEndpointInspection] = useState<{
    neon: boolean
    url: string
    info: PostgresEndpointInfoResult | null
  } | null>(null)
  useEffect(() => {
    let cancelled = false
    const timer = setTimeout(() => {
      void (async () => {
        const active = isNeon && databaseUrl.trim().length > 0
        const info = active ? await onInspectEndpoint(databaseUrl) : null
        if (!cancelled) {
          setEndpointInspection({ neon: isNeon, url: databaseUrl, info })
        }
      })()
    }, 400)
    return () => {
      cancelled = true
      clearTimeout(timer)
    }
  }, [isNeon, databaseUrl, onInspectEndpoint])
  const currentInspection =
    endpointInspection?.neon === isNeon && endpointInspection.url === databaseUrl
      ? endpointInspection
      : null
  const endpointInfo = isNeon ? (currentInspection?.info ?? null) : null
  const endpointChecking = isNeon && databaseUrl.trim().length > 0 && currentInspection === null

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
      ) : draft.storageType === "mongodb" ? (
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
            value={databaseUrl}
            onChange={(databaseUrl) => onSecretsChange({ databaseUrl })}
            placeholder="mongodb+srv://…"
            disabled={disabled}
            autoComplete="off"
            error={databaseUrlIssue?.message ?? null}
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
        </div>
      ) : isPostgres ? (
        <div className="flex flex-col gap-4 border-t pt-4">
          <div>
            <h3 className="flex items-center gap-2 text-section-title font-semibold">
              <Database className="size-4 text-muted-foreground" aria-hidden="true" />
              PostgreSQL settings
            </h3>
            <p className="mt-1 text-caption text-muted-foreground">
              The schema name is non-secret configuration. The connection
              details are used only to validate, test, and{" "}
              {draft.mode === "existing" ? "register" : "initialize"} storage;
              they are never saved. Remote servers are required to use TLS
              with certificate and hostname verification.
            </p>
          </div>

          <div className="grid gap-4 md:grid-cols-2">
            <div className="flex flex-col gap-2">
              <Label htmlFor="postgres-schema">Schema</Label>
              <Input
                id="postgres-schema"
                value={draft.postgresSchema}
                onChange={(event) =>
                  onDraftChange({ postgresSchema: event.target.value })
                }
                placeholder="trvaru"
                disabled={disabled}
                aria-invalid={schemaIssue ? true : undefined}
                aria-describedby={describedBy(
                  "postgres-schema-help",
                  schemaIssue ? "postgres-schema-error" : null,
                )}
                autoComplete="off"
              />
              <FieldDescription id="postgres-schema-help">
                The schema holding Trvaru's tables. It is created inside a
                single transaction the first time a vault is written.
              </FieldDescription>
              {schemaIssue ? (
                <FieldError id="postgres-schema-error">{schemaIssue.message}</FieldError>
              ) : null}
            </div>
            <div className="flex flex-col gap-2">
              <Label id="postgres-input-mode-label">Connection entry</Label>
              <RadioGroup
                value={draft.postgresInputMode}
                disabled={disabled}
                onValueChange={(value) => {
                  if (value === "url" || value === "fields") {
                    onDraftChange({ postgresInputMode: value })
                  }
                }}
                aria-labelledby="postgres-input-mode-label"
                gap="3"
              >
                <label className="flex cursor-pointer items-center gap-2 text-sm">
                  <RadioGroupItem value="url" aria-label="Enter a connection URL" />
                  Connection URL
                </label>
                <label className="flex cursor-pointer items-center gap-2 text-sm">
                  <RadioGroupItem value="fields" aria-label="Enter connection fields" />
                  Manual fields
                </label>
              </RadioGroup>
              <FieldDescription>
                {manualPostgres
                  ? "The engine assembles the connection URL from these fields; the webview never builds the credential string."
                  : "Paste the full postgresql:// connection URL."}
              </FieldDescription>
            </div>
          </div>

          {manualPostgres ? (
            <div className="flex flex-col gap-4">
              <div className="grid gap-4 md:grid-cols-3">
                <div className="flex flex-col gap-2 md:col-span-2">
                  <Label htmlFor="postgres-host">Host</Label>
                  <Input
                    id="postgres-host"
                    value={draft.postgresHost}
                    onChange={(event) =>
                      onDraftChange({ postgresHost: event.target.value })
                    }
                    placeholder="db.internal or 127.0.0.1"
                    disabled={disabled}
                    aria-invalid={hostIssue ? true : undefined}
                    aria-describedby={describedBy(
                      hostIssue ? "postgres-host-error" : null,
                    )}
                    autoComplete="off"
                  />
                  {hostIssue ? (
                    <FieldError id="postgres-host-error">{hostIssue.message}</FieldError>
                  ) : null}
                </div>
                <div className="flex flex-col gap-2">
                  <Label htmlFor="postgres-port">Port</Label>
                  <Input
                    id="postgres-port"
                    value={draft.postgresPort}
                    onChange={(event) =>
                      onDraftChange({ postgresPort: event.target.value })
                    }
                    placeholder="5432"
                    disabled={disabled}
                    inputMode="numeric"
                    aria-invalid={portIssue ? true : undefined}
                    aria-describedby={describedBy(
                      portIssue ? "postgres-port-error" : null,
                    )}
                    autoComplete="off"
                  />
                  {portIssue ? (
                    <FieldError id="postgres-port-error">{portIssue.message}</FieldError>
                  ) : null}
                </div>
              </div>
              <div className="grid gap-4 md:grid-cols-3">
                <div className="flex flex-col gap-2">
                  <Label htmlFor="postgres-database">Database</Label>
                  <Input
                    id="postgres-database"
                    value={draft.postgresDatabase}
                    onChange={(event) =>
                      onDraftChange({ postgresDatabase: event.target.value })
                    }
                    placeholder="trvaru"
                    disabled={disabled}
                    aria-invalid={databaseIssue ? true : undefined}
                    aria-describedby={describedBy(
                      databaseIssue ? "postgres-database-error" : null,
                    )}
                    autoComplete="off"
                  />
                  {databaseIssue ? (
                    <FieldError id="postgres-database-error">{databaseIssue.message}</FieldError>
                  ) : null}
                </div>
                <div className="flex flex-col gap-2">
                  <Label htmlFor="postgres-username">Username</Label>
                  <Input
                    id="postgres-username"
                    value={draft.postgresUsername}
                    onChange={(event) =>
                      onDraftChange({ postgresUsername: event.target.value })
                    }
                    placeholder="trvaru_app"
                    disabled={disabled}
                    aria-invalid={usernameIssue ? true : undefined}
                    aria-describedby={describedBy(
                      usernameIssue ? "postgres-username-error" : null,
                    )}
                    autoComplete="off"
                  />
                  {usernameIssue ? (
                    <FieldError id="postgres-username-error">
                      {usernameIssue.message}
                    </FieldError>
                  ) : null}
                </div>
                <div className="flex flex-col gap-2">
                  <SecretInput
                    id="postgres-password"
                    label="Password"
                    value={postgresPassword}
                    onChange={(postgresPassword) =>
                      onSecretsChange({ postgresPassword })
                    }
                    placeholder="••••••••"
                    disabled={disabled}
                    error={passwordIssue?.message ?? null}
                    description="Composed into the connection URL by the engine; never saved."
                  />
                </div>
              </div>
              <div className="grid gap-4 md:grid-cols-3">
                <div className="flex flex-col gap-2">
                  <Label htmlFor="postgres-ssl-mode">TLS mode</Label>
                  <NativeSelect
                    id="postgres-ssl-mode"
                    className="w-full"
                    value={draft.postgresSslMode}
                    disabled={disabled}
                    onChange={(event) =>
                      onDraftChange({
                        postgresSslMode:
                          event.target.value as OnboardingDraft["postgresSslMode"],
                      })
                    }
                  >
                    {POSTGRES_SSL_MODES.map((mode) => (
                      <NativeSelectOption key={mode.value} value={mode.value}>
                        {mode.label}
                      </NativeSelectOption>
                    ))}
                  </NativeSelect>
                </div>
                <div className="flex flex-col gap-2">
                  <Label htmlFor="postgres-ca-cert">CA certificate PEM</Label>
                  <Input
                    id="postgres-ca-cert"
                    value={draft.postgresCaCertPath}
                    onChange={(event) =>
                      onDraftChange({ postgresCaCertPath: event.target.value })
                    }
                    placeholder="/path/to/ca.pem (optional)"
                    disabled={disabled}
                    autoComplete="off"
                  />
                  <FieldDescription>
                    Extra trust anchor for a private CA; public roots are
                    already verified.
                  </FieldDescription>
                </div>
                <div className="flex flex-col gap-2">
                  <Label htmlFor="postgres-timeout">Connect timeout (seconds)</Label>
                  <Input
                    id="postgres-timeout"
                    value={draft.postgresConnectTimeout}
                    onChange={(event) =>
                      onDraftChange({ postgresConnectTimeout: event.target.value })
                    }
                    placeholder="10"
                    disabled={disabled}
                    inputMode="numeric"
                    autoComplete="off"
                  />
                </div>
              </div>
            </div>
          ) : (
            <SecretInput
              id="postgres-uri"
              label="PostgreSQL connection URL"
              value={databaseUrl}
              onChange={(databaseUrl) => onSecretsChange({ databaseUrl })}
              placeholder="postgresql://user@host:5432/db?sslmode=verify-full"
              disabled={disabled}
              autoComplete="off"
              error={databaseUrlIssue?.message ?? null}
              description="Never written to the profile configuration, browser storage, logs, progress events, or the review summary."
            />
          )}

          <div className="flex items-start gap-3 border-t pt-4">
            <Checkbox
              id="postgres-allow-insecure"
              checked={draft.postgresAllowInsecureTransport}
              disabled={disabled}
              onCheckedChange={(checked) =>
                onDraftChange({ postgresAllowInsecureTransport: checked === true })
              }
              aria-describedby="postgres-allow-insecure-help"
            />
            <div className="flex flex-col gap-1">
              <Label htmlFor="postgres-allow-insecure" relaxed>
                Allow insecure remote transport
              </Label>
              <FieldDescription id="postgres-allow-insecure-help">
                Leave this off for normal deployments. Trvaru checks transport
                encryption before connecting and may still reject an insecure
                remote deployment even when this is enabled.
              </FieldDescription>
            </div>
          </div>

          {draft.postgresAllowInsecureTransport ? (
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
        </div>
      ) : (
        <div className="flex flex-col gap-4 border-t pt-4">
          <div>
            <h3 className="flex items-center gap-2 text-section-title font-semibold">
              <Zap className="size-4 text-muted-foreground" aria-hidden="true" />
              Neon settings
            </h3>
            <p className="mt-1 text-caption text-muted-foreground">
              Serverless PostgreSQL with TLS always enforced — no insecure
              transport option exists. Pooled (-pooler) endpoints run in
              transaction mode and are fully supported. The connection string
              is used only to validate, test, and{" "}
              {draft.mode === "existing" ? "register" : "initialize"} storage;
              it is never saved.
            </p>
          </div>

          <div className="grid gap-4 md:grid-cols-2">
            <div className="flex flex-col gap-2">
              <Label htmlFor="neon-schema">Schema</Label>
              <Input
                id="neon-schema"
                value={draft.neonSchema}
                onChange={(event) =>
                  onDraftChange({ neonSchema: event.target.value })
                }
                placeholder="trvaru"
                disabled={disabled}
                aria-invalid={schemaIssue ? true : undefined}
                aria-describedby={describedBy(
                  schemaIssue ? "neon-schema-error" : null,
                )}
                autoComplete="off"
              />
              {schemaIssue ? (
                <FieldError id="neon-schema-error">{schemaIssue.message}</FieldError>
              ) : null}
            </div>
          </div>

          <SecretInput
            id="neon-uri"
            label="Neon connection string"
            value={databaseUrl}
            onChange={(databaseUrl) => onSecretsChange({ databaseUrl })}
            placeholder="postgresql://user@ep-…-pooler.region.aws.neon.tech/db?sslmode=require"
            disabled={disabled}
            autoComplete="off"
            error={databaseUrlIssue?.message ?? null}
            description="Never written to the profile configuration, browser storage, logs, progress events, or the review summary."
          />

          {endpointChecking ? (
            <p className="text-caption text-muted-foreground" role="status">
              Reading endpoint details…
            </p>
          ) : endpointInfo ? (
            <dl className="grid gap-1 text-caption text-muted-foreground sm:grid-cols-[auto_1fr]">
              <dt className="font-medium text-foreground">Endpoint</dt>
              <dd className="font-mono text-xs break-all">{endpointInfo.host}</dd>
              <dt className="font-medium text-foreground">Database</dt>
              <dd className="font-mono text-xs break-all">{endpointInfo.database}</dd>
              <dt className="font-medium text-foreground">Mode</dt>
              <dd>
                {endpointInfo.endpoint === "pooler"
                  ? "Pooled (PgBouncer transaction mode) — supported"
                  : "Direct connection"}
              </dd>
            </dl>
          ) : null}
        </div>
      )}

      {draft.storageType !== "local" ? (
        <div className="flex flex-col gap-2 border-t pt-4 sm:flex-row sm:items-center">
          <Button
            type="button"
            variant="outline"
            disabled={
              disabled ||
              connectionCheck.status === "pending" ||
              !canTestConnection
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
              {connectionCheck.probeState &&
              connectionCheck.probeState !== "available" ? (
                <p className="text-caption text-muted-foreground">
                  Engine probe: <code>{connectionCheck.probeState}</code>
                </p>
              ) : null}
              {connectionCheck.status === "failed" ? (
                <div className="flex flex-wrap gap-2">
                  <Button
                    type="button"
                    variant="outline"
                    size="sm"
                    disabled={disabled}
                    onClick={() => {
                      const target = isPostgres
                        ? manualPostgres
                          ? "postgres-host"
                          : "postgres-uri"
                        : isNeon
                          ? "neon-uri"
                          : "mongo-uri"
                      document.getElementById(target)?.focus()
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
