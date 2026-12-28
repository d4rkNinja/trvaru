import { useMemo, useState } from "react"
import { Check, Cloud, Database, HardDrive, Loader2 } from "lucide-react"

import { Button } from "@/components/ui/button"
import { Checkbox } from "@/components/ui/checkbox"
import { CopyValue } from "@/components/ui/copy-value"
import {
  Dialog,
  DialogContent,
  DialogDescription,
  DialogFooter,
  DialogHeader,
  DialogTitle,
} from "@/components/ui/dialog"
import { Input } from "@/components/ui/input"
import { Label } from "@/components/ui/label"
import { NativeSelect, NativeSelectOption } from "@/components/ui/native-select"
import { RadioGroup, RadioGroupItem } from "@/components/ui/radio-group"
import { SecretInput } from "@/features/onboarding/components/SecretInput"
import { cn } from "@/lib/utils"

import {
  MIGRATION_STAGES,
  type MigrationDestinationKind,
  type ProfileSummary,
  type PostgresEndpointInfo,
  type StorageMigrationInput,
  type StorageMigrationPreview,
  type StorageMigrationReceipt,
  type StorageService,
} from "../contracts"

const STAGE_LABELS: Record<string, string> = {
  "acquire-transition-lock": "Taking the write lock for this profile",
  "authenticate-source": "Authenticating the source database",
  "classify-destination": "Checking the destination",
  "write-verified-backup": "Writing a verified encrypted backup",
  "import-snapshot": "Copying records to the destination",
  "verify-destination": "Verifying the destination copy",
  "recheck-source": "Re-checking that the source is unchanged",
  "switch-routing": "Switching the profile routing",
}

function stageLabel(stage: string): string {
  return STAGE_LABELS[stage] ?? stage
}

function errorMessage(error: unknown): string {
  if (error && typeof error === "object" && "message" in error) {
    const message = (error as { message?: unknown }).message
    if (typeof message === "string" && message.length > 0) return message
  }
  return typeof error === "string" && error.length > 0
    ? error
    : "The operation failed."
}

function errorCategory(error: unknown): string | null {
  if (error && typeof error === "object" && "category" in error) {
    const category = (error as { category?: unknown }).category
    if (typeof category === "string" && category.length > 0) return category
  }
  return null
}

function formatBytes(bytes: number): string {
  if (!Number.isFinite(bytes) || bytes < 0) return "unknown"
  if (bytes < 1024) return `${bytes} B`
  const units = ["KiB", "MiB", "GiB", "TiB"]
  let value = bytes / 1024
  let unit = 0
  while (value >= 1024 && unit < units.length - 1) {
    value /= 1024
    unit += 1
  }
  return `${value.toFixed(1)} ${units[unit]}`
}

const DESTINATION_OPTIONS: {
  value: MigrationDestinationKind
  label: string
  icon: typeof HardDrive
  description: string
}[] = [
  {
    value: "file",
    label: "Local encrypted container",
    icon: HardDrive,
    description: "Move the encrypted database to a file on this device.",
  },
  {
    value: "mongodb",
    label: "User-managed MongoDB",
    icon: Cloud,
    description: "Move to your own transaction-capable MongoDB deployment.",
  },
  {
    value: "postgresql",
    label: "PostgreSQL server",
    icon: Database,
    description: "Move to your own PostgreSQL server with a dedicated Trvaru schema.",
  },
  {
    value: "neon",
    label: "Neon serverless Postgres",
    icon: Cloud,
    description: "Move to a Neon project endpoint; transport is always encrypted.",
  },
]

type PostgresInputMode = "url" | "manual"

type Step = "form" | "preview" | "running" | "done"

export function MoveStorageDialog({
  profile,
  service,
  onOpenChange,
  onMigrated,
}: {
  profile: ProfileSummary | null
  service: StorageService
  onOpenChange: (open: boolean) => void
  /** Called once a migration completed so settings data refreshes. */
  onMigrated: () => void
}) {
  if (profile === null) return null
  // Keyed remount per profile resets every field without an effect.
  return (
    <MoveStorageDialogInner
      key={profile.id}
      profile={profile}
      service={service}
      onOpenChange={onOpenChange}
      onMigrated={onMigrated}
    />
  )
}

function MoveStorageDialogInner({
  profile,
  service,
  onOpenChange,
  onMigrated,
}: {
  profile: ProfileSummary
  service: StorageService
  onOpenChange: (open: boolean) => void
  onMigrated: () => void
}) {
  const [step, setStep] = useState<Step>("form")
  const [kind, setKind] = useState<MigrationDestinationKind>("file")
  const [dataFile, setDataFile] = useState("")
  const [database, setDatabase] = useState("")
  const [databaseCollection, setDatabaseCollection] = useState("")
  const [vaultCollection, setVaultCollection] = useState("")
  const [schema, setSchema] = useState("")
  const [destinationUrl, setDestinationUrl] = useState("")
  const [sourceUrl, setSourceUrl] = useState("")
  const [passphrase, setPassphrase] = useState("")
  const [backupPath, setBackupPath] = useState("")
  const [allowInsecure, setAllowInsecure] = useState(false)
  const [postgresMode, setPostgresMode] = useState<PostgresInputMode>("url")
  const [pgHost, setPgHost] = useState("")
  const [pgPort, setPgPort] = useState("")
  const [pgDatabase, setPgDatabase] = useState("")
  const [pgUsername, setPgUsername] = useState("")
  const [pgPassword, setPgPassword] = useState("")
  const [pgSslMode, setPgSslMode] = useState("verify-full")
  const [pgSslRootCert, setPgSslRootCert] = useState("")
  const [endpointInfo, setEndpointInfo] = useState<PostgresEndpointInfo | null>(null)
  const [endpointError, setEndpointError] = useState<string | null>(null)
  const [endpointBusy, setEndpointBusy] = useState(false)
  const [preview, setPreview] = useState<StorageMigrationPreview | null>(null)
  const [receipt, setReceipt] = useState<StorageMigrationReceipt | null>(null)
  const [progress, setProgress] = useState<{ stage: string; sequence: number; total: number } | null>(
    null,
  )
  const [submitting, setSubmitting] = useState(false)
  const [error, setError] = useState<string | null>(null)
  const [category, setCategory] = useState<string | null>(null)

  const sourceRemote = profile.storage.kind !== "file" && profile.storage.kind !== "local"
  const destinationRemote = kind !== "file"

  async function resolvedDestinationUrl(): Promise<string | null> {
    if (kind === "postgresql" && postgresMode === "manual") {
      return await service.postgresComposeUrl({
        host: pgHost.trim(),
        port: pgPort.trim() ? Number(pgPort.trim()) : undefined,
        database: pgDatabase.trim(),
        username: pgUsername.trim() || undefined,
        password: pgPassword || undefined,
        sslMode: pgSslMode,
        sslRootCert: pgSslRootCert.trim() || undefined,
      })
    }
    return destinationUrl.trim() || null
  }

  function migrationInput(destinationDatabaseUrl: string | null): StorageMigrationInput {
    return {
      profileId: profile.id,
      kind,
      dataFile: kind === "file" ? dataFile.trim() || null : null,
      database: kind === "mongodb" ? database.trim() || null : null,
      databaseCollection: kind === "mongodb" ? databaseCollection.trim() || null : null,
      vaultCollection: kind === "mongodb" ? vaultCollection.trim() || null : null,
      schema: kind === "postgresql" || kind === "neon" ? schema.trim() || null : null,
      allowInsecureTransport: kind === "neon" ? false : allowInsecure || null,
      passphrase,
      sourceDatabaseUrl: sourceRemote ? sourceUrl.trim() || null : null,
      destinationDatabaseUrl,
      backupPath: backupPath.trim() || null,
      configDir: null,
    }
  }

  async function runPreview() {
    if (submitting) return
    setSubmitting(true)
    setError(null)
    setCategory(null)
    try {
      const url = await resolvedDestinationUrl()
      const result = await service.migrationPreview(migrationInput(url))
      setPreview(result)
      if (result.destinationState === "conflicting") {
        setCategory("conflict")
      }
      setStep("preview")
    } catch (failure) {
      setError(errorMessage(failure))
      setCategory(errorCategory(failure))
    } finally {
      setSubmitting(false)
    }
  }

  async function runMigration() {
    if (submitting) return
    setSubmitting(true)
    setError(null)
    setCategory(null)
    setStep("running")
    setProgress(null)
    let unsubscribe: (() => void) | null = null
    try {
      unsubscribe = await service
        .subscribeMigrationProgress((event) => {
          setProgress({ stage: event.stage, sequence: event.sequence, total: event.total })
        })
        .catch(() => null)
      const url = await resolvedDestinationUrl()
      const result = await service.migrationRun(migrationInput(url))
      setReceipt(result)
      setStep("done")
    } catch (failure) {
      setError(errorMessage(failure))
      setCategory(errorCategory(failure))
      setStep("preview")
    } finally {
      unsubscribe?.()
      setSubmitting(false)
    }
  }

  async function inspectEndpoint() {
    const url = destinationUrl.trim()
    if (!url || endpointBusy) return
    setEndpointBusy(true)
    setEndpointError(null)
    try {
      setEndpointInfo(await service.postgresEndpointInfo(url))
    } catch (failure) {
      setEndpointError(errorMessage(failure))
      setEndpointInfo(null)
    } finally {
      setEndpointBusy(false)
    }
  }

  const formValid = useMemo(() => {
    if (passphrase.length === 0) return false
    if (sourceRemote && sourceUrl.trim().length === 0) return false
    if (kind === "file") return dataFile.trim().length > 0
    if (kind === "mongodb") return destinationUrl.trim().length > 0
    if (kind === "neon") return destinationUrl.trim().length > 0
    if (postgresMode === "url") return destinationUrl.trim().length > 0
    return pgHost.trim().length > 0 && pgDatabase.trim().length > 0
  }, [
    passphrase,
    sourceRemote,
    sourceUrl,
    kind,
    dataFile,
    destinationUrl,
    postgresMode,
    pgHost,
    pgDatabase,
  ])

  const runValid = backupPath.trim().length > 0

  function close() {
    if (submitting) return
    onOpenChange(false)
  }

  const currentIndex = progress ? Math.min(progress.sequence, progress.total) : 0

  return (
    <Dialog open onOpenChange={(next) => !next && close()}>
      <DialogContent className="max-w-xl">
        <DialogHeader>
          <DialogTitle>
            Move storage for {profile.id}
          </DialogTitle>
          <DialogDescription>
            Copies the encrypted database to a different storage provider and
            switches this profile's routing. Records stay encrypted; the
            source is never deleted, and a verified backup is written first.
          </DialogDescription>
        </DialogHeader>

        {step === "form" ? (
          <div className="grid gap-4">
            <div className="grid gap-2">
              <Label>Destination</Label>
              <RadioGroup
                value={kind}
                disabled={submitting}
                onValueChange={(next) => {
                  if (
                    next === "file" ||
                    next === "mongodb" ||
                    next === "postgresql" ||
                    next === "neon"
                  ) {
                    setKind(next)
                    setAllowInsecure(false)
                    setEndpointInfo(null)
                    setEndpointError(null)
                  }
                }}
                gap="3"
                aria-label="Destination storage"
              >
                {DESTINATION_OPTIONS.map((option) => (
                  <label
                    key={option.value}
                    className={cn(
                      "flex cursor-pointer items-start gap-3 rounded-surface border bg-card p-3 transition-colors outline-none hover:bg-hover has-focus-visible:ring-2 has-focus-visible:ring-ring/50",
                      kind === option.value && "border-ring bg-selected",
                    )}
                  >
                    <RadioGroupItem
                      value={option.value}
                      aria-label={option.label}
                      className="mt-0.5"
                    />
                    <span className="grid min-w-0 flex-1 gap-0.5">
                      <span className="flex items-center gap-2 text-sm font-medium">
                        <option.icon className="size-4 text-muted-foreground" aria-hidden="true" />
                        {option.label}
                      </span>
                      <span className="text-caption text-muted-foreground">
                        {option.description}
                      </span>
                    </span>
                  </label>
                ))}
              </RadioGroup>
              <p className="text-caption text-muted-foreground">
                The destination must differ from the profile's current
                routing.
              </p>
            </div>

            {kind === "file" ? (
              <div className="grid gap-2">
                <Label htmlFor="move-data-file">Data file path</Label>
                <Input
                  id="move-data-file"
                  value={dataFile}
                  disabled={submitting}
                  onChange={(event) => setDataFile(event.target.value)}
                  placeholder="C:\\Trvaru\\moved.db"
                />
                <p className="text-caption text-muted-foreground">
                  The destination file must not exist yet; migration never
                  overwrites an occupied file.
                </p>
              </div>
            ) : null}

            {kind === "mongodb" ? (
              <div className="grid gap-2">
                <SecretInput
                  id="move-destination-url"
                  label="Destination connection URL"
                  value={destinationUrl}
                  disabled={submitting}
                  onChange={setDestinationUrl}
                  placeholder="mongodb://db.internal:27017/Trvaru?replicaSet=rs0"
                  description="Used for this operation only; never written to the profile configuration."
                />
                <div className="grid gap-2 sm:grid-cols-3">
                  <div className="grid gap-2">
                    <Label htmlFor="move-mongo-database">Database</Label>
                    <Input
                      id="move-mongo-database"
                      value={database}
                      disabled={submitting}
                      onChange={(event) => setDatabase(event.target.value)}
                      placeholder="Trvaru"
                    />
                  </div>
                  <div className="grid gap-2">
                    <Label htmlFor="move-mongo-databases">Database collection</Label>
                    <Input
                      id="move-mongo-databases"
                      value={databaseCollection}
                      disabled={submitting}
                      onChange={(event) => setDatabaseCollection(event.target.value)}
                      placeholder="databases"
                    />
                  </div>
                  <div className="grid gap-2">
                    <Label htmlFor="move-mongo-vaults">Vault collection</Label>
                    <Input
                      id="move-mongo-vaults"
                      value={vaultCollection}
                      disabled={submitting}
                      onChange={(event) => setVaultCollection(event.target.value)}
                      placeholder="vaults"
                    />
                  </div>
                </div>
              </div>
            ) : null}

            {kind === "postgresql" ? (
              <div className="grid gap-3">
                <RadioGroup
                  value={postgresMode}
                  disabled={submitting}
                  onValueChange={(next) => {
                    if (next === "url" || next === "manual") setPostgresMode(next)
                  }}
                  gap="3"
                  aria-label="PostgreSQL connection input"
                >
                  <label className="flex cursor-pointer items-center gap-2">
                    <RadioGroupItem value="url" aria-label="Connection URL" />
                    <span className="text-sm">Connection URL</span>
                  </label>
                  <label className="flex cursor-pointer items-center gap-2">
                    <RadioGroupItem value="manual" aria-label="Manual fields" />
                    <span className="text-sm">Manual fields</span>
                  </label>
                </RadioGroup>
                {postgresMode === "url" ? (
                  <SecretInput
                    id="move-destination-url"
                    label="Destination connection URL"
                    value={destinationUrl}
                    disabled={submitting}
                    onChange={setDestinationUrl}
                    placeholder="postgresql://vault@db.internal:5432/Trvaru?sslmode=verify-full"
                    description="Used for this operation only; never written to the profile configuration."
                  />
                ) : (
                  <div className="grid gap-2 sm:grid-cols-2">
                    <div className="grid gap-2">
                      <Label htmlFor="move-pg-host">Host</Label>
                      <Input
                        id="move-pg-host"
                        value={pgHost}
                        disabled={submitting}
                        onChange={(event) => setPgHost(event.target.value)}
                        placeholder="db.internal"
                      />
                    </div>
                    <div className="grid gap-2">
                      <Label htmlFor="move-pg-port">Port</Label>
                      <Input
                        id="move-pg-port"
                        value={pgPort}
                        disabled={submitting}
                        onChange={(event) => setPgPort(event.target.value)}
                        inputMode="numeric"
                        placeholder="5432"
                      />
                    </div>
                    <div className="grid gap-2">
                      <Label htmlFor="move-pg-database">Database</Label>
                      <Input
                        id="move-pg-database"
                        value={pgDatabase}
                        disabled={submitting}
                        onChange={(event) => setPgDatabase(event.target.value)}
                        placeholder="Trvaru"
                      />
                    </div>
                    <div className="grid gap-2">
                      <Label htmlFor="move-pg-username">Username</Label>
                      <Input
                        id="move-pg-username"
                        value={pgUsername}
                        disabled={submitting}
                        onChange={(event) => setPgUsername(event.target.value)}
                        autoComplete="off"
                      />
                    </div>
                    <SecretInput
                      id="move-pg-password"
                      label="Password"
                      value={pgPassword}
                      disabled={submitting}
                      onChange={setPgPassword}
                      description="Composed into the URL by the engine; held in memory only."
                    />
                    <div className="grid gap-2">
                      <Label htmlFor="move-pg-sslmode">TLS mode</Label>
                      <NativeSelect
                        id="move-pg-sslmode"
                        className="w-full"
                        value={pgSslMode}
                        disabled={submitting}
                        onChange={(event) => setPgSslMode(event.target.value)}
                      >
                        <NativeSelectOption value="verify-full">
                          verify-full (recommended)
                        </NativeSelectOption>
                        <NativeSelectOption value="verify-ca">verify-ca</NativeSelectOption>
                        <NativeSelectOption value="require">require</NativeSelectOption>
                        <NativeSelectOption value="disable">
                          disable (loopback only)
                        </NativeSelectOption>
                      </NativeSelect>
                    </div>
                    <div className="grid gap-2 sm:col-span-2">
                      <Label htmlFor="move-pg-sslrootcert">CA certificate path (optional)</Label>
                      <Input
                        id="move-pg-sslrootcert"
                        value={pgSslRootCert}
                        disabled={submitting}
                        onChange={(event) => setPgSslRootCert(event.target.value)}
                        placeholder="C:\\Trvaru\\ca.pem"
                      />
                    </div>
                  </div>
                )}
                <div className="grid gap-2">
                  <Label htmlFor="move-pg-schema">Schema</Label>
                  <Input
                    id="move-pg-schema"
                    value={schema}
                    disabled={submitting}
                    onChange={(event) => setSchema(event.target.value)}
                    placeholder="trvaru"
                  />
                </div>
              </div>
            ) : null}

            {kind === "neon" ? (
              <div className="grid gap-2">
                <SecretInput
                  id="move-destination-url"
                  label="Neon connection string"
                  value={destinationUrl}
                  disabled={submitting}
                  onChange={(value) => {
                    setDestinationUrl(value)
                    setEndpointInfo(null)
                  }}
                  placeholder="postgresql://vault@ep-…-pooler.region.aws.neon.tech/dbname"
                  description="Used for this operation only; never written to the profile configuration."
                />
                <div className="grid gap-2">
                  <Label htmlFor="move-neon-schema">Schema</Label>
                  <Input
                    id="move-neon-schema"
                    value={schema}
                    disabled={submitting}
                    onChange={(event) => setSchema(event.target.value)}
                    placeholder="trvaru"
                  />
                </div>
                <div className="flex flex-wrap items-center gap-2">
                  <Button
                    type="button"
                    variant="outline"
                    size="sm"
                    disabled={submitting || endpointBusy || destinationUrl.trim().length === 0}
                    onClick={() => void inspectEndpoint()}
                  >
                    {endpointBusy ? "Inspecting…" : "Inspect endpoint"}
                  </Button>
                  {endpointInfo ? (
                    <span className="text-caption text-muted-foreground">
                      {endpointInfo.host}/{endpointInfo.database} —{" "}
                      {endpointInfo.endpoint === "pooler" ? "pooled endpoint" : "direct endpoint"}
                    </span>
                  ) : null}
                  {endpointError ? (
                    <span className="text-caption text-status-error">{endpointError}</span>
                  ) : null}
                </div>
              </div>
            ) : null}

            {sourceRemote ? (
              <SecretInput
                id="move-source-url"
                label={`Source ${profile.storage.kind} connection URL`}
                value={sourceUrl}
                disabled={submitting}
                onChange={setSourceUrl}
                description="The current storage is remote; the engine needs its connection URL to authenticate and copy the database. Used for this operation only."
              />
            ) : null}

            <SecretInput
              id="move-passphrase"
              label="Owner key passphrase"
              value={passphrase}
              disabled={submitting}
              onChange={setPassphrase}
              description="Authenticates the source snapshot, including the anti-rollback anchor, before anything is copied."
            />

            <div className="grid gap-2">
              <Label htmlFor="move-backup">Backup file path</Label>
              <Input
                id="move-backup"
                value={backupPath}
                disabled={submitting}
                onChange={(event) => setBackupPath(event.target.value)}
                placeholder="C:\\Trvaru\\backups\\migration-backup.db"
              />
              <p className="text-caption text-muted-foreground">
                A verified encrypted backup of the source is written here
                before any records are copied. The path must not exist yet.
              </p>
            </div>

            {destinationRemote && kind !== "neon" ? (
              <label className="flex items-center gap-2 text-sm">
                <Checkbox
                  checked={allowInsecure}
                  disabled={submitting}
                  onCheckedChange={(checked) => setAllowInsecure(checked === true)}
                />
                Allow unencrypted transport (loopback and local test servers only)
              </label>
            ) : null}

            {error ? (
              <p className="text-sm text-status-error" role="alert">
                {error}
              </p>
            ) : null}
          </div>
        ) : null}

        {step === "preview" && preview ? (
          <div className="grid gap-3">
            {preview.destinationState === "conflicting" ? (
              <div className="grid gap-1 rounded-surface border border-status-error/40 p-3" role="alert">
                <p className="text-sm font-medium text-status-error">
                  Destination already holds different records
                </p>
                <p className="text-sm text-muted-foreground">
                  {preview.destinationDetail || "Migration never overwrites or deletes destination content. Nothing was written."}
                </p>
              </div>
            ) : null}
            {preview.destinationState === "identical" ? (
              <p className="rounded-surface border p-3 text-sm text-muted-foreground">
                The destination already holds this exact snapshot — an
                earlier run was interrupted after copying. Continuing skips
                the copy and verifies the destination instead.
              </p>
            ) : null}
            <dl className="grid gap-2 text-sm">
              <div className="flex justify-between gap-3">
                <dt className="text-muted-foreground">Vaults to copy</dt>
                <dd className="font-medium">{preview.vaultCount}</dd>
              </div>
              <div className="flex justify-between gap-3">
                <dt className="text-muted-foreground">Database revision</dt>
                <dd className="font-medium">{preview.databaseRevision}</dd>
              </div>
              <div className="flex justify-between gap-3">
                <dt className="text-muted-foreground">Encrypted bytes</dt>
                <dd className="font-medium">{formatBytes(preview.encryptedBytes)}</dd>
              </div>
              <div className="flex justify-between gap-3">
                <dt className="text-muted-foreground">Destination</dt>
                <dd className="min-w-0 font-medium">
                  <CopyValue value={preview.destinationSummary} label="destination" />
                </dd>
              </div>
            </dl>
            <p className="text-caption text-muted-foreground">
              Routing switches only after the destination copy is verified.
              The source stays intact either way.
            </p>
            {error ? (
              <p className="text-sm text-status-error" role="alert">
                {error}
                {category === "source-changed"
                  ? " The destination holds a stale copy; inspect it and retry, or remove that copy manually before migrating again."
                  : ""}
                {category === "ambiguous"
                  ? " The import outcome could not be proven — inspect the destination before retrying; an identical destination is safe to continue onto."
                  : ""}
              </p>
            ) : null}
          </div>
        ) : null}

        {step === "running" ? (
          <div className="grid gap-3" aria-live="polite">
            <p className="flex items-center gap-2 text-sm text-muted-foreground">
              <Loader2 className="size-4 animate-spin motion-reduce:animate-none" aria-hidden="true" />
              Migrating storage — keep this window open.
            </p>
            <ol className="grid gap-1.5">
              {MIGRATION_STAGES.map((stage, index) => {
                const position = index + 1
                const done = position < currentIndex
                const active = progress !== null && position === currentIndex
                return (
                  <li
                    key={stage}
                    className={cn(
                      "flex items-center gap-2 text-sm",
                      done || active ? "text-foreground" : "text-muted-foreground",
                    )}
                  >
                    <span
                      aria-hidden="true"
                      className={cn(
                        "flex size-5 items-center justify-center rounded-full border text-caption",
                        done && "border-status-allowed bg-status-allowed/10 text-status-allowed",
                        active && "border-ring",
                      )}
                    >
                      {done ? <Check className="size-3" /> : position}
                    </span>
                    {stageLabel(stage)}
                  </li>
                )
              })}
            </ol>
          </div>
        ) : null}

        {step === "done" && receipt ? (
          <div className="grid gap-3">
            <p className="text-sm font-medium">
              {receipt.imported
                ? "Storage migrated and the profile now routes to the destination."
                : "The destination already held this snapshot; the profile now routes to it."}
            </p>
            <dl className="grid gap-2 text-sm">
              <div className="flex justify-between gap-3">
                <dt className="text-muted-foreground">Backup</dt>
                <dd className="min-w-0 font-medium">
                  <CopyValue value={receipt.backupPath} label="backup path" />
                </dd>
              </div>
              <div className="flex justify-between gap-3">
                <dt className="text-muted-foreground">Backup verified</dt>
                <dd className="font-medium">{receipt.backupReadbackVerified ? "Yes" : "No"}</dd>
              </div>
              <div className="flex justify-between gap-3">
                <dt className="text-muted-foreground">Encrypted bytes</dt>
                <dd className="font-medium">{formatBytes(receipt.encryptedBytes)}</dd>
              </div>
            </dl>
            <p className="text-caption text-muted-foreground">
              The source storage still holds a copy and was not modified. To
              roll back, run this flow again and move storage back to the
              previous location shown above.
            </p>
          </div>
        ) : null}

        <DialogFooter>
          {step === "form" ? (
            <>
              <Button type="button" variant="outline" disabled={submitting} onClick={close}>
                Cancel
              </Button>
              <Button
                type="button"
                disabled={submitting || !formValid}
                onClick={() => void runPreview()}
              >
                {submitting ? "Checking…" : "Preview migration"}
              </Button>
            </>
          ) : null}
          {step === "preview" ? (
            <>
              <Button
                type="button"
                variant="outline"
                disabled={submitting}
                onClick={() => {
                  setStep("form")
                  setError(null)
                  setCategory(null)
                }}
              >
                Back
              </Button>
              <Button
                type="button"
                disabled={submitting || !runValid || preview?.destinationState === "conflicting"}
                onClick={() => void runMigration()}
              >
                {submitting ? "Starting…" : "Move storage"}
              </Button>
            </>
          ) : null}
          {step === "done" ? (
            <Button
              type="button"
              onClick={() => {
                onMigrated()
                onOpenChange(false)
              }}
            >
              Done
            </Button>
          ) : null}
        </DialogFooter>
      </DialogContent>
    </Dialog>
  )
}
