import { useEffect, useRef, useState, type FormEvent } from "react"
import { Eye, EyeOff, TriangleAlert } from "lucide-react"

import { Alert, AlertDescription, AlertTitle } from "@/components/ui/alert"
import { Button } from "@/components/ui/button"
import {
  InputGroup,
  InputGroupAddon,
  InputGroupButton,
  InputGroupInput,
} from "@/components/ui/input-group"
import { Label } from "@/components/ui/label"
import { Spinner } from "@/components/ui/spinner"
import { EncryptedMatrixField } from "@/components/matrix/encrypted-matrix-field"
import { ProtectedSurface } from "@/components/matrix/protected-surface"
import { LockMatrix, type LockMatrixState } from "@/components/matrix/matrix"
import { APP_VERSION_LABEL } from "@/lib/app-version"
import { useClearOnWindowChange } from "@/hooks/use-clear-on-window-change"
import { shortId } from "@/features/dashboard/shared/format"
import type { CredentialAccessStatus } from "../contracts"
import { CredentialServiceError, type CredentialService } from "../service"
import { createTauriStorageService } from "@/features/storage/service"
import type { VaultMetadata } from "@/features/storage/contracts"

type UnlockPhase = "idle" | "processing" | "success" | "error" | "select-vault"

/** Per the engine contract: success only once Rust reports an unlocked
 * session with all three routing ids present, never on promise resolution
 * alone. */
function isConfirmedUnlock(status: CredentialAccessStatus): boolean {
  return (
    status.locked === false &&
    Boolean(status.profileId) &&
    Boolean(status.databaseId) &&
    Boolean(status.vaultId)
  )
}

export function UnlockScreen({
  service,
  vaultId,
  profileId,
  storageKind,
  storageLocation,
  storageFilePresent,
  keyFilePresent,
  onUnlocked,
  onForgotPassphrase,
  onStartOver,
}: {
  service: CredentialService
  /** Vault selected for this unlock; credential operations stay scoped to it. */
  vaultId?: string
  /** Resolved profile id this unlock targets, when the engine reports it. */
  profileId?: string
  /** provider datastore id ("file" / "mongodb" / "postgresql" / "neon") for the stored profile this unlock targets. */
  storageKind?: string
  /**
   * Non-secret stored location (local data-file path, or database/collection).
   * Shown so the user can tell which vault on disk this unlock belongs to.
   */
  storageLocation?: string
  /**
   * Engine-verified presence of the local storage file. `false` means the
   * profile points at a file absent on this computer; the screen must not
   * claim a stored vault exists and must block submit.
   */
  storageFilePresent?: boolean
  /**
   * Engine-verified presence of the owner key file. `false` blocks submit
   * until the key file is restored.
   */
  keyFilePresent?: boolean
  onUnlocked: (status: CredentialAccessStatus) => void
  /** Opens the recovery-based master passphrase reset flow when provided. */
  onForgotPassphrase?: () => void
  /**
   * Routes to setup for a new profile when the stored vault cannot be opened
   * (lost passphrase, or data left by an older installation). Setup itself
   * refuses to overwrite the existing profile; discarding old data stays a
   * separate, explicit decision there.
   */
  onStartOver?: () => void
}) {
  const [passphrase, setPassphrase] = useState("")
  const [showPassphrase, setShowPassphrase] = useState(false)
  const [databaseUrl, setDatabaseUrl] = useState("")
  const [phase, setPhase] = useState<UnlockPhase>("idle")
  const [error, setError] = useState<string | null>(null)
  const [authFailures, setAuthFailures] = useState(0)
  const [vaultChoices, setVaultChoices] = useState<VaultMetadata[] | null>(null)
  const [selectionBusy, setSelectionBusy] = useState(false)
  const successTimer = useRef<number | null>(null)

  // Losing focus or hiding the window re-masks the secrets, matching every
  // other secret surface. Non-secret fields keep their values.
  useClearOnWindowChange(() => {
    setPassphrase("")
    setDatabaseUrl("")
    setShowPassphrase(false)
  })

  useEffect(
    () => () => {
      if (successTimer.current !== null) window.clearTimeout(successTimer.current)
    },
    [],
  )

  const busy = phase === "processing" || phase === "success" || phase === "select-vault"
  const storageMissing = storageFilePresent === false
  const keyMissing = keyFilePresent === false && !storageMissing
  const missingFile = storageMissing || keyFilePresent === false
  const isRemote =
    storageKind === "mongodb" || storageKind === "mongo" || storageKind === "remote" ||
    storageKind === "postgresql" || storageKind === "neon"
  const providerLabel =
    storageKind === "postgresql"
      ? "PostgreSQL"
      : storageKind === "neon"
        ? "Neon"
        : "MongoDB"
  const urlPlaceholder = storageKind === "postgresql" || storageKind === "neon"
    ? "postgresql://…"
    : "mongodb://…"
  const profileLabel = profileId ?? "the current profile"
  const lockState: LockMatrixState =
    phase === "success"
      ? "success"
      : phase === "processing"
        ? "processing"
        : phase === "error"
          ? "error"
          : "idle"

  async function submit(event: FormEvent) {
    event.preventDefault()
    if (busy) return
    if (isRemote && databaseUrl.trim().length === 0) {
      setPhase("error")
      setError(
        `Profile ${profileLabel} uses ${providerLabel} storage. Enter its connection URL below; it is required for this unlock and is never saved.`,
      )
      return
    }
    setPhase("processing")
    setError(null)
    try {
      const status = await service.unlock({
        passphrase,
        ...(vaultId ? { vaultId } : {}),
        ...(databaseUrl.trim().length > 0 ? { databaseUrl } : {}),
      })
      // The engine authenticated the catalog but resolved no vault: this
      // profile has no default and the database holds several vaults. Offer
      // the vault choice in place instead of dead-ending the unlock.
      if (status.vaultSelectionRequired) {
        setPassphrase("")
        setDatabaseUrl("")
        try {
          const choices = await createTauriStorageService().listVaults()
          if (choices.length === 0) {
            setPhase("error")
            setError(
              "This database contains no vaults to open. The vault was not opened.",
            )
            return
          }
          setVaultChoices(choices)
          setPhase("select-vault")
        } catch {
          setPhase("error")
          setError(
            "The database opened, but its vaults could not be listed. Choose a vault from vault settings, then try again.",
          )
        }
        return
      }
      if (!isConfirmedUnlock(status)) {
        setPhase("error")
        setError("Unlock did not complete. The vault is still locked, so nothing was opened.")
        return
      }
      // Success is visible only because Rust confirmed the unlock. The
      // secret fields are cleared before the beat, so no passphrase lingers
      // on screen while the mark settles.
      setPassphrase("")
      setDatabaseUrl("")
      setPhase("success")
      successTimer.current = window.setTimeout(() => onUnlocked(status), 420)
    } catch (cause) {
      const isAuthFailure =
        cause instanceof CredentialServiceError && cause.category === "authentication"
      const isNotFound =
        cause instanceof CredentialServiceError && cause.category === "not-found"
      if (isAuthFailure) setAuthFailures((count) => count + 1)
      setPhase("error")
      setError(
        isAuthFailure
          ? "Incorrect passphrase. The vault stays locked; check the passphrase and try again."
          : isNotFound
            ? "The stored vault or owner key file could not be found on this device."
            : cause instanceof Error
              ? cause.message
              : "Unlock failed.",
      )
    }
  }

  async function chooseVault(vault: VaultMetadata) {
    if (selectionBusy) return
    setSelectionBusy(true)
    setError(null)
    try {
      // `vault_admin_use` selects in the engine and persists the choice as
      // this profile's default; confirm by re-reading engine status rather
      // than trusting the selection call alone.
      await createTauriStorageService().useVault(vault.id)
      const status = await service.status()
      if (!isConfirmedUnlock(status)) {
        setVaultChoices(null)
        setPhase("error")
        setError(
          "The vault selection did not take effect. The vault was not opened.",
        )
        return
      }
      setPassphrase("")
      setDatabaseUrl("")
      setPhase("success")
      successTimer.current = window.setTimeout(() => onUnlocked(status), 420)
    } catch (cause) {
      setPhase("error")
      setError(
        cause instanceof Error
          ? cause.message
          : "The selected vault could not be opened.",
      )
    } finally {
      setSelectionBusy(false)
    }
  }

  return (
    <div className="relative h-full overflow-hidden">
      <EncryptedMatrixField className="z-0" />
      <div className="relative z-10 h-full overflow-x-clip overflow-y-auto">
        <div className="flex min-h-full flex-col px-6 py-10">
          <ProtectedSurface className="mx-auto my-auto w-full max-w-md">
          <header className="mb-8 space-y-3">
            <div className="flex items-center gap-4" aria-hidden="true">
              <LockMatrix state={lockState} />
              <p className="font-display text-4xl leading-none font-medium tracking-wide">
                Trvaru
              </p>
            </div>
            <h1 className="text-3xl font-semibold tracking-tight">Unlock vault</h1>
            <p className="text-sm leading-6 text-muted-foreground">
              {isRemote
                ? `Unlock ${providerLabel} profile ${profileLabel}. Enter the master passphrase and the connection URL for this session; the URL is required and never saved.`
                : vaultId
                  ? "Enter the master passphrase for the selected vault. Access stays scoped to it until you lock or switch."
                  : "Enter the master passphrase to unlock credential access for this session."}
            </p>
            <p role="status" aria-live="polite" className="sr-only">
              {phase === "processing"
                ? "Unlocking. The engine is verifying the passphrase."
                : phase === "success"
                  ? "Vault unlocked."
                  : phase === "error"
                    ? "Unlock failed. The vault is still locked."
                    : ""}
            </p>
            {profileId ? (
              <p
                className="font-technical pt-1 text-xs break-all text-muted-foreground"
                title="Profile identifier"
              >
                Profile {profileId}
              </p>
            ) : null}
            {vaultId ? (
              <p
                className="font-technical pt-1 text-xs break-all text-muted-foreground"
                title="Selected vault identifier"
              >
                Selected vault {shortId(vaultId)}
              </p>
            ) : null}
            {storageMissing ? (
              <Alert variant="destructive">
                <TriangleAlert aria-hidden="true" />
                <AlertTitle>Vault file not found</AlertTitle>
                <AlertDescription>
                  {storageLocation ? (
                    <>
                      This device has a profile pointing at{" "}
                      <span className="break-all">{storageLocation}</span>, but
                      that file is not on this computer, so there is no vault
                      here to unlock. Restore the file, or set up or register
                      a vault instead.
                    </>
                  ) : (
                    <>
                      This device has a profile, but its vault file is not on
                      this computer, so there is no vault here to unlock.
                      Restore the file, or set up or register a vault instead.
                    </>
                  )}
                </AlertDescription>
              </Alert>
            ) : keyMissing ? (
              <Alert variant="destructive">
                <TriangleAlert aria-hidden="true" />
                <AlertTitle>Owner key file not found</AlertTitle>
                <AlertDescription>
                  The owner key file needed to unlock this vault is missing
                  from this computer. Unlock cannot proceed until it is
                  restored.
                </AlertDescription>
              </Alert>
            ) : null}
            {!storageMissing && storageLocation ? (
              <p
                className="font-technical pt-1 text-xs break-all text-muted-foreground"
                title={storageLocation}
              >
                Stored vault: {storageLocation}
                {isRemote ? " (remote database)" : ""}
              </p>
            ) : !storageMissing && !keyMissing ? (
              <p className="pt-1 text-caption text-muted-foreground">
                This unlocks the vault stored on this computer. If the
                passphrase does not work, use the options below the form.
              </p>
            ) : null}
          </header>
          {phase === "select-vault" && vaultChoices ? (
            <div className="grid gap-4">
              <div>
                <h2 className="text-base font-medium">Choose a vault</h2>
                <p className="pt-1 text-caption text-muted-foreground">
                  This profile has no default vault, and the database holds
                  more than one. Your choice becomes this profile&apos;s
                  default.
                </p>
              </div>
              <div className="grid gap-2" role="list">
                {vaultChoices.map((vault) => (
                  <Button
                    key={vault.id}
                    type="button"
                    variant="outline"
                    disabled={selectionBusy}
                    onClick={() => void chooseVault(vault)}
                    size="row"
                    className="h-auto justify-start text-left"
                  >
                    <span className="grid gap-0.5">
                      <span>{vault.name}</span>
                      <span className="font-technical text-xs text-muted-foreground">
                        {vault.credentialCount} credentials · vault{" "}
                        {shortId(vault.id)}
                      </span>
                    </span>
                  </Button>
                ))}
              </div>
              {error ? (
                <Alert variant="destructive">
                  <TriangleAlert aria-hidden="true" />
                  <AlertTitle>Vault selection failed</AlertTitle>
                  <AlertDescription>{error}</AlertDescription>
                </Alert>
              ) : null}
            </div>
          ) : (
          <form onSubmit={submit} className="grid gap-4">
            <div className="grid gap-2">
              <Label htmlFor="unlock-passphrase">Master passphrase</Label>
              <InputGroup>
                <InputGroupInput
                  id="unlock-passphrase"
                  type={showPassphrase ? "text" : "password"}
                  value={passphrase}
                  onChange={(event) => setPassphrase(event.target.value)}
                  autoComplete="current-password"
                  autoCapitalize="off"
                  autoCorrect="off"
                  spellCheck={false}
                  autoFocus
                  required
                  disabled={busy}
                  aria-invalid={phase === "error" || undefined}
                />
                <InputGroupAddon align="inline-end">
                  <InputGroupButton
                    type="button"
                    size="icon-xs"
                    aria-label={showPassphrase ? "Hide passphrase" : "Show passphrase"}
                    aria-pressed={showPassphrase}
                    disabled={busy}
                    onClick={() => setShowPassphrase((current) => !current)}
                  >
                    {showPassphrase ? (
                      <EyeOff aria-hidden="true" />
                    ) : (
                      <Eye aria-hidden="true" />
                    )}
                  </InputGroupButton>
                </InputGroupAddon>
              </InputGroup>
            </div>

            {isRemote ? (
              <div className="grid gap-2">
                <Label htmlFor="unlock-database-url">
                  {providerLabel} connection URL (required for profile {profileLabel})
                </Label>
                <InputGroup>
                  <InputGroupInput
                    id="unlock-database-url"
                    type={showPassphrase ? "text" : "password"}
                    value={databaseUrl}
                    onChange={(event) => setDatabaseUrl(event.target.value)}
                    autoComplete="off"
                    autoCapitalize="off"
                    autoCorrect="off"
                    spellCheck={false}
                    placeholder={urlPlaceholder}
                    required
                    disabled={busy}
                    aria-invalid={phase === "error" || undefined}
                  />
                  <InputGroupAddon align="inline-end">
                    <InputGroupButton
                      type="button"
                      size="icon-xs"
                      aria-label={showPassphrase ? "Hide connection URI" : "Show connection URI"}
                      aria-pressed={showPassphrase}
                      disabled={busy}
                      onClick={() => setShowPassphrase((current) => !current)}
                    >
                      {showPassphrase ? (
                        <EyeOff aria-hidden="true" />
                      ) : (
                        <Eye aria-hidden="true" />
                      )}
                    </InputGroupButton>
                  </InputGroupAddon>
                </InputGroup>
                <p className="text-caption text-muted-foreground">
                  Required to reach this {providerLabel} profile. Used once for this
                  unlock session and never saved.
                </p>
              </div>
            ) : null}

            {error ? (
              <Alert variant="destructive">
                <TriangleAlert aria-hidden="true" />
                <AlertTitle>Unlock failed</AlertTitle>
                <AlertDescription>{error}</AlertDescription>
              </Alert>
            ) : null}
            <Button
              type="submit"
              disabled={
                busy ||
                missingFile ||
                passphrase.length === 0 ||
                (isRemote && databaseUrl.trim().length === 0)
              }
            >
              {phase === "processing" ? (
                <>
                  <Spinner /> Unlocking…
                </>
              ) : phase === "success" ? (
                "Unlocked"
              ) : (
                "Unlock"
              )}
            </Button>
            {onForgotPassphrase ? (
              <div className="text-center">
                <Button
                  type="button"
                  variant="link"
                  size="sm"
                  muted
                  onClick={onForgotPassphrase}
                  disabled={busy}
                >
                  Forgot master passphrase?
                </Button>
              </div>
            ) : null}
          </form>
          )}
          {onStartOver ? (
            <div className="mt-8 border-t pt-5">
              <p className="text-caption text-muted-foreground">
                {authFailures > 0
                  ? "Still locked out? The vault above keeps its own passphrase. "
                  : "Not your vault, or you don't remember its passphrase? "}
                {missingFile
                  ? "You can set up or register a vault instead. There is no vault file on this computer to overwrite."
                  : "You can set up a new vault instead. Setup never overwrites the stored vault above; it stays on disk until you remove it yourself in Settings."}
              </p>
              <div className="mt-2">
                <Button
                  type="button"
                  variant="outline"
                  size="sm"
                  disabled={busy}
                  onClick={onStartOver}
                >
                  Set up a new vault instead
                </Button>
              </div>
            </div>
          ) : null}
          </ProtectedSurface>
          <footer className="mx-auto mt-10 flex w-full max-w-md flex-wrap items-center gap-x-3 gap-y-1 text-xs text-muted-foreground">
          <span>Locked</span>
          <span aria-hidden="true">·</span>
          <span>{isRemote ? "Remote database" : "On this device"}</span>
          <span aria-hidden="true">·</span>
          <span className="font-technical">{APP_VERSION_LABEL}</span>
          <span aria-hidden="true">·</span>
          <span>Encrypted locally</span>
          </footer>
        </div>
      </div>
    </div>
  )
}
