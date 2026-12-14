import { useCallback, useEffect, useState } from "react"
import {
  CheckIcon,
  ChevronDownIcon,
  CircleAlertIcon,
  CopyIcon,
  KeyRoundIcon,
  RefreshCwIcon,
  ShieldAlertIcon,
  ShieldCheckIcon,
  TriangleAlertIcon,
} from "lucide-react"

import { Alert, AlertDescription, AlertTitle } from "@/components/ui/alert"
import { Button } from "@/components/ui/button"
import { Collapsible, CollapsibleContent, CollapsibleTrigger } from "@/components/ui/collapsible"
import { Page, PageBody, PageHeader } from "@/components/layout/page"
import { DetailItem, DetailList, Section } from "@/components/layout/section"
import { HealthMatrix, type HealthCell } from "@/components/matrix/matrix"
import { SecurityStatus, type SecurityStatusKind } from "@/components/security-status"
import { cn } from "@/lib/utils"
import type {
  CryptoInformation,
  KeyStatus,
  SecurityInspection,
  SecurityService,
  SecurityVerification,
} from "../contracts"
import { normalizeSecurityError } from "../service"
import {
  ChangePassphraseDialog,
  CopyProtectedKeyDialog,
  CreateShareKeyDialog,
  VerifySecurityDialog,
} from "../components/SecurityDialogs"

type ActiveDialog = "verify" | "change" | "copy" | "share" | null

type IntegrityState = "unverified" | "verified" | "failed"

type StructureState = "valid" | "attention" | "incomplete"

interface ProtectionCheck {
  id: string
  label: string
  cell: HealthCell
  status: SecurityStatusKind
  word: string
  explanation: string
}

function cellStatus(cell: HealthCell): SecurityStatusKind {
  if (cell === "ok") return "allowed"
  if (cell === "warn") return "warning"
  if (cell === "bad") return "error"
  return "locked"
}

function armorWord(key: KeyStatus): string {
  return key.armorValid ? "Valid" : key.fileExists ? "Invalid" : "Unavailable"
}

function bindingWord(key: KeyStatus): string {
  return key.databaseBindingMatchesProfile === true
    ? "Matches this profile"
    : key.databaseBindingMatchesProfile === false
      ? "Does not match"
      : "Unknown"
}

function formatKdf(key: KeyStatus): string {
  if (key.kdfMemoryKib === null || key.kdfPasses === null || key.kdfParallelism === null) {
    return "Unreadable"
  }
  return `${key.kdfMemoryKib.toLocaleString()} KiB · ${key.kdfPasses} pass${
    key.kdfPasses === 1 ? "" : "es"
  } · parallelism ${key.kdfParallelism}`
}

function kdfWord(key: KeyStatus): string {
  return key.kdfMemoryKib === null ? "Unreadable" : key.kdfParametersSupported ? "Supported" : "Unsupported"
}

function anchorExplanation(key: KeyStatus): string {
  if (!key.anchorExists) return "Revision anchor file is missing."
  if (!key.anchorProtected) return "Revision anchor is present but not owner-protected."
  return "Revision anchor is present and owner-protected."
}

function protectionChecks(key: KeyStatus): ProtectionCheck[] {
  const rows: {
    id: string
    label: string
    cell: HealthCell
    word: string
    explanation: string
  }[] = [
    {
      id: "file-protection",
      label: "Key file protection",
      cell: key.fileProtected ? "ok" : key.fileExists ? "bad" : "idle",
      word: key.fileProtected ? "Protected" : key.fileExists ? "Unprotected" : "Missing",
      explanation: key.fileProtected
        ? "Owner-only filesystem protection was detected."
        : key.fileExists
          ? "Owner-only filesystem protection failed."
          : "The owner key file was not found.",
    },
    {
      id: "armor",
      label: "Armor validation",
      cell: key.armorValid ? "ok" : "bad",
      word: armorWord(key),
      explanation: key.armorValid
        ? "Armor grammar parses; contents are not decrypted here."
        : key.fileExists
          ? "Armor grammar is malformed or unsupported."
          : "Armor is unavailable because the key file is missing.",
    },
    {
      id: "binding",
      label: "Database binding",
      cell:
        key.databaseBindingMatchesProfile === true
          ? "ok"
          : key.databaseBindingMatchesProfile === false
            ? "bad"
            : "idle",
      word: bindingWord(key),
      explanation:
        key.databaseBindingMatchesProfile === true
          ? "Header matches profile; unauthenticated until verified."
          : key.databaseBindingMatchesProfile === false
            ? "Header does not match this profile."
            : "Binding is unknown from structural inspection.",
    },
    {
      id: "anchor",
      label: "Revision anchor",
      cell: key.anchorExists ? (key.anchorProtected ? "ok" : "warn") : "bad",
      word: !key.anchorExists ? "Missing" : key.anchorProtected ? "Present and protected" : "Present, unprotected",
      explanation: anchorExplanation(key),
    },
    {
      id: "kdf",
      label: "KDF parameters",
      cell: key.kdfMemoryKib === null ? "idle" : key.kdfParametersSupported ? "ok" : "warn",
      word: kdfWord(key),
      explanation:
        key.kdfMemoryKib === null
          ? "KDF parameters could not be read structurally."
          : key.kdfParametersSupported
            ? "Parameters are within supported admission bounds."
            : "Parameters are outside supported admission bounds.",
    },
  ]
  return rows.map((row) => ({ ...row, status: cellStatus(row.cell) }))
}

const INTEGRITY_COPY: Record<
  IntegrityState,
  { title: string; word: string; status: SecurityStatusKind; hint: string }
> = {
  unverified: {
    title: "Vault integrity not verified",
    word: "Unverified",
    status: "locked",
    hint: "No authenticated result is available in this session. Structural inspection below does not verify vault contents.",
  },
  verified: {
    title: "Vault integrity verified",
    word: "Verified",
    status: "allowed",
    hint: "The owner key, catalog, vault payloads, and revision anchor were authenticated.",
  },
  failed: {
    title: "Vault integrity check failed",
    word: "Failed",
    status: "error",
    hint: "At least one authenticated check did not verify. Do not treat this installation as verified; review the result and retry.",
  },
}

const STRUCTURE_COPY: Record<StructureState, { title: string; icon: typeof CheckIcon }> = {
  valid: { title: "Structure looks valid", icon: CheckIcon },
  attention: { title: "Structure needs attention", icon: TriangleAlertIcon },
  incomplete: { title: "Structure is incomplete", icon: CircleAlertIcon },
}

function integrityState(verification: SecurityVerification | null): IntegrityState {
  if (!verification) return "unverified"
  const verified =
    verification.result === "verified" &&
    verification.catalogVerified &&
    verification.vaultsVerified &&
    verification.revisionAnchorVerified &&
    verification.key.passphraseAuthenticated &&
    verification.key.bindingVerified &&
    verification.key.databaseAccessVerified
  return verified ? "verified" : "failed"
}

function structureState(checks: ProtectionCheck[]): StructureState {
  if (checks.length === 0) return "incomplete"
  if (checks.every((check) => check.cell === "ok")) return "valid"
  if (checks.some((check) => check.cell === "bad" || check.cell === "idle")) return "incomplete"
  return "attention"
}

function Evidence({ ok }: { ok: boolean }) {
  return (
    <SecurityStatus
      status={ok ? "allowed" : "error"}
      label={ok ? "Verified" : "Not verified"}
    />
  )
}

function CopyValue({ value, label }: { value: string; label: string }) {
  const [copied, setCopied] = useState(false)
  useEffect(() => {
    if (!copied) return
    const timer = setTimeout(() => setCopied(false), 2000)
    return () => clearTimeout(timer)
  }, [copied])
  return (
    <span className="flex min-w-0 items-start gap-1">
      <span className="min-w-0 font-mono text-xs break-all">{value}</span>
      <Button
        type="button"
        variant="ghost"
        size="icon-xs"
        aria-label={copied ? `${label} copied` : `Copy ${label}`}
        className="mt-px shrink-0"
        onClick={() => {
          void navigator.clipboard
            .writeText(value)
            .then(() => setCopied(true))
            .catch(() => undefined)
        }}
      >
        {copied ? (
          <CheckIcon aria-hidden="true" />
        ) : (
          <CopyIcon aria-hidden="true" />
        )}
      </Button>
      <span aria-live="polite" className="sr-only">
        {copied ? `${label} copied` : ""}
      </span>
    </span>
  )
}

function ActionRow({
  icon: Icon,
  title,
  description,
  buttonLabel,
  disabled = false,
  onAction,
}: {
  icon: typeof ShieldCheckIcon
  title: string
  description: string
  buttonLabel: string
  disabled?: boolean
  onAction: () => void
}) {
  return (
    <li className="flex flex-wrap items-center gap-3 px-3 py-2.5">
      <Icon className="size-4 shrink-0 text-muted-foreground" aria-hidden="true" />
      <div className="min-w-0 flex-1 basis-52">
        <p className="truncate text-sm leading-5 font-medium" title={title}>
          {title}
        </p>
        <p className="text-sm leading-5 text-muted-foreground">{description}</p>
      </div>
      <Button
        type="button"
        size="sm"
        variant="outline"
        disabled={disabled}
        onClick={onAction}
      >
        {buttonLabel}
      </Button>
    </li>
  )
}

const CHAIN: { title: string; detail: string }[] = [
  { title: "Master passphrase", detail: "Secret input for verification and rewrap operations." },
  { title: "Argon2id key derivation", detail: "Derives a key-encryption key; parameters are stored in the key file." },
  { title: "Owner key protection", detail: "XChaCha20-Poly1305 seal bound to database, slot, and format metadata." },
  { title: "Database root key", detail: "Random root, wrapped by the owner slot with HKDF-SHA256." },
  { title: "Purpose-specific separation", detail: "Catalog and vault keys stay separated by authenticated metadata." },
  { title: "Vault root keys", detail: "Each vault payload is sealed under its own vault root." },
]

function HierarchyChain() {
  return (
    <ol className="grid min-w-0 gap-0">
      {CHAIN.map((step, index) => (
        <li key={step.title} className="grid min-w-0 grid-cols-[1.5rem_minmax(0,1fr)] gap-2">
          <span className="flex flex-col items-center" aria-hidden="true">
            <span className="flex size-6 shrink-0 items-center justify-center rounded-full border text-xs leading-none font-medium tabular-nums">
              {index + 1}
            </span>
            {index < CHAIN.length - 1 ? (
              <span className="mt-0.5 min-h-3 w-px flex-1 bg-border" />
            ) : null}
          </span>
          <span className={cn("min-w-0", index < CHAIN.length - 1 && "pb-3")}>
            <span className="block truncate text-sm leading-5 font-medium" title={step.title}>
              {step.title}
            </span>
            <span className="block text-sm leading-5 text-muted-foreground">{step.detail}</span>
          </span>
        </li>
      ))}
    </ol>
  )
}

export function SecurityScreen({
  service,
  onPickKeyFile,
}: {
  service: SecurityService
  onPickKeyFile?: (defaultPath?: string, mode?: "open" | "save") => Promise<string | null>
}) {
  const [inspection, setInspection] = useState<SecurityInspection | null>(null)
  const [crypto, setCrypto] = useState<CryptoInformation | null>(null)
  const [loading, setLoading] = useState(true)
  const [error, setError] = useState<string | null>(null)
  const [techOpen, setTechOpen] = useState(false)
  const [dialog, setDialog] = useState<ActiveDialog>(null)
  const [lastAuthenticatedAt, setLastAuthenticatedAt] = useState<Date | null>(null)
  const [verification, setVerification] = useState<SecurityVerification | null>(null)

  // Async-only fetch for the mount effect; `refresh` below keeps the
  // synchronous resets for event handlers, and a service swap re-arms
  // them during render.
  const fetchInspection = useCallback(async () => {
    const [inspectionResult, cryptoResult] = await Promise.allSettled([
      service.inspect({}),
      service.cryptoInformation(),
    ])
    if (cryptoResult.status === "fulfilled") setCrypto(cryptoResult.value)
    if (inspectionResult.status === "fulfilled") {
      setInspection(inspectionResult.value)
    } else {
      setInspection(null)
      setError(normalizeSecurityError(inspectionResult.reason).message)
    }
    if (cryptoResult.status === "rejected" && inspectionResult.status === "rejected") {
      setError(normalizeSecurityError(cryptoResult.reason).message)
    }
    setLoading(false)
  }, [service])

  const refresh = useCallback(async () => {
    setLoading(true)
    setError(null)
    await fetchInspection()
  }, [fetchInspection])

  const [prevService, setPrevService] = useState(service)
  if (prevService !== service) {
    setPrevService(service)
    setLoading(true)
    setError(null)
  }

  useEffect(() => {
    let cancelled = false
    void Promise.allSettled([service.inspect({}), service.cryptoInformation()]).then(
      ([inspectionResult, cryptoResult]) => {
        if (cancelled) return
        if (cryptoResult.status === "fulfilled") setCrypto(cryptoResult.value)
        if (inspectionResult.status === "fulfilled") {
          setInspection(inspectionResult.value)
        } else {
          setInspection(null)
          setError(normalizeSecurityError(inspectionResult.reason).message)
        }
        if (cryptoResult.status === "rejected" && inspectionResult.status === "rejected") {
          setError(normalizeSecurityError(cryptoResult.reason).message)
        }
        setLoading(false)
      },
    )
    return () => {
      cancelled = true
    }
  }, [service])

  const status = inspection?.status ?? null
  const key = status?.key ?? null
  const unavailableReason =
    !loading && inspection
      ? !status
        ? "The inspection response did not include a security status."
        : !key
          ? "The inspection response did not include owner-key status."
          : null
      : null

  const checks = key ? protectionChecks(key) : []
  const passing = checks.filter((check) => check.cell === "ok").length
  const warnings = key && status ? Array.from(new Set([...status.warnings, ...key.warnings])) : []

  const integrity = integrityState(verification)
  const integrityCopy = INTEGRITY_COPY[integrity]
  const structure = structureState(checks)
  const structureCopy = STRUCTURE_COPY[structure]
  const StructureIcon = structureCopy.icon

  return (
    <Page>
      <PageHeader
        title={
          <span className="flex items-center gap-2">
            <ShieldCheckIcon className="size-5" aria-hidden="true" /> Security Control Center
          </span>
        }
        description="Owner-key protection, database binding, and revision integrity. Structural inspection is unauthenticated and is not proof of verification; authenticated verification requires the owner passphrase."
        actions={
          <Button
            type="button"
            variant="outline"
            size="sm"
            onClick={() => void refresh()}
            disabled={loading}
          >
            <RefreshCwIcon /> Refresh
          </Button>
        }
      />
      <PageBody>
        {error ? (
          <Alert variant="destructive">
            <AlertTitle>Security status unavailable</AlertTitle>
            <AlertDescription>{error}</AlertDescription>
          </Alert>
        ) : null}
        {loading && !status ? (
          <Alert>
            <AlertTitle>Loading security state</AlertTitle>
            <AlertDescription>Reading protected key and database metadata.</AlertDescription>
          </Alert>
        ) : null}
        {unavailableReason ? (
          <Alert>
            <AlertTitle>Owner-key status unavailable</AlertTitle>
            <AlertDescription>
              <span className="flex flex-wrap items-center justify-between gap-2">
                <span>{unavailableReason}</span>
                <Button type="button" variant="outline" size="sm" onClick={() => void refresh()}>
                  Retry
                </Button>
              </span>
            </AlertDescription>
          </Alert>
        ) : null}

        {status && key ? (
          <>
            <Section
              id="integrity"
              title="Vault integrity"
              description="Authenticated end-to-end verification with the owner passphrase. Only this result can claim vault integrity."
            >
              <div className="rounded-surface border bg-card">
                <div className="flex flex-wrap items-start justify-between gap-3 p-4">
                  <div className="min-w-0 space-y-1">
                    <div className="flex flex-wrap items-center gap-2">
                      <span className="text-panel-title font-semibold">{integrityCopy.title}</span>
                      <SecurityStatus status={integrityCopy.status} label={integrityCopy.word} />
                    </div>
                    <p className="max-w-prose text-sm leading-5 text-muted-foreground">
                      {lastAuthenticatedAt
                        ? `Ran ${lastAuthenticatedAt.toLocaleString()} in this session. ${integrityCopy.hint}`
                        : integrityCopy.hint}
                    </p>
                  </div>
                  <Button type="button" onClick={() => setDialog("verify")} disabled={loading}>
                    <ShieldCheckIcon aria-hidden="true" /> Verify integrity
                  </Button>
                </div>
                {verification && lastAuthenticatedAt ? (
                  <div className="border-t p-4">
                    <DetailList columns={3}>
                      <DetailItem label="Owner key" value={<Evidence ok={verification.key.passphraseAuthenticated} />} />
                      <DetailItem label="Catalog" value={<Evidence ok={verification.catalogVerified} />} />
                      <DetailItem label="Vault payloads" value={<Evidence ok={verification.vaultsVerified} />} />
                      <DetailItem label="Revision anchor" value={<Evidence ok={verification.revisionAnchorVerified} />} />
                      <DetailItem label="Vaults checked" value={verification.key.vaultCount} />
                      <DetailItem label="Database revision" value={verification.key.databaseRevision} />
                    </DetailList>
                  </div>
                ) : null}
              </div>
            </Section>

            <Section
              id="protection-matrix"
              title="Structure inspection"
              description="Unauthenticated metadata checks. They can show a well-formed installation, but they never decrypt or authenticate vault contents."
            >
              <div className="rounded-surface border">
                <div className="flex flex-wrap items-center justify-between gap-x-3 gap-y-1 p-3">
                  <span className="flex min-w-0 items-center gap-2">
                    <StructureIcon
                      className={cn(
                        "size-4 shrink-0",
                        structure === "valid" && "text-status-allowed",
                        structure === "attention" && "text-status-warning",
                        structure === "incomplete" && "text-status-error",
                      )}
                      aria-hidden="true"
                    />
                    <span className="text-sm leading-5 font-medium">{structureCopy.title}</span>
                  </span>
                  <span className="text-xs text-muted-foreground">
                    Unauthenticated · {passing} of {checks.length} checks pass
                  </span>
                </div>
                <div className="grid min-w-0 gap-3 border-t p-3">
                  <HealthMatrix cells={checks.map((check) => check.cell)} columns={checks.length} />
                  <ul className="grid min-w-0 gap-2">
                    {checks.map((check) => (
                      <li key={check.id} className="grid min-w-0 gap-0.5 border-t pt-2 first:border-t-0 first:pt-0">
                        <span className="flex flex-wrap items-center justify-between gap-x-3 gap-y-1">
                          <span className="min-w-0 truncate text-sm leading-5 font-medium">{check.label}</span>
                          <SecurityStatus status={check.status} label={check.word} />
                        </span>
                        <span className="text-sm leading-5 text-muted-foreground">{check.explanation}</span>
                      </li>
                    ))}
                  </ul>
                </div>
              </div>
            </Section>

            <Section
              id="actions"
              title="Key actions"
              description="Authenticated operations ask for the owner passphrase inside each flow."
            >
              <ul className="divide-y rounded-surface border">
                <ActionRow
                  icon={KeyRoundIcon}
                  title="Change passphrase"
                  description="Rewrap the existing owner key under a new passphrase. The key itself does not rotate."
                  buttonLabel="Change passphrase"
                  disabled={loading}
                  onAction={() => setDialog("change")}
                />
                <ActionRow
                  icon={CopyIcon}
                  title="Create protected copy"
                  description="Create another owner-protected copy for the same database authority."
                  buttonLabel="Create protected copy"
                  disabled={loading}
                  onAction={() => setDialog("copy")}
                />
                <ActionRow
                  icon={ShieldAlertIcon}
                  title="Create share key"
                  description="One-time whole-database bootstrap for a recipient. Not scoped or per-credential revocable."
                  buttonLabel="Create share key"
                  disabled={loading}
                  onAction={() => setDialog("share")}
                />
              </ul>
            </Section>

            {warnings.length > 0 ? (
              <Section id="warnings" title="Warnings" description="Actionable warnings returned by the security engine.">
                <Alert>
                  <TriangleAlertIcon aria-hidden="true" />
                  <AlertTitle>Security warnings</AlertTitle>
                  <AlertDescription>
                    <ul className="grid list-none gap-1 pl-0">
                      {warnings.map((warning) => (
                        <li key={warning} className="flex min-w-0 items-start gap-2">
                          <CircleAlertIcon className="mt-0.5 size-3.5 shrink-0" aria-hidden="true" />
                          <span className="min-w-0 break-words">{warning}</span>
                        </li>
                      ))}
                    </ul>
                  </AlertDescription>
                </Alert>
              </Section>
            ) : null}
          </>
        ) : null}

        <Section
          id="cryptographic-architecture"
          title="Cryptographic architecture"
          description="The actual key hierarchy used by the Rust engine. No keys or secrets are shown."
        >
          <div className="grid min-w-0 gap-4 @min-[62rem]:grid-cols-2">
            <HierarchyChain />
            <div className="min-w-0">
              <p className="text-sm leading-5 text-muted-foreground">
                The passphrase derives a wrapping key only. Independent random roots are then wrapped by slot or purpose so a copy of the database alone cannot open vault contents.
              </p>
              <p className="mt-3 text-sm leading-5 text-muted-foreground">
                Current suite values are listed under Technical details.
              </p>
            </div>
          </div>
        </Section>

        {crypto || key || inspection ? (
          <Section
            id="technical-details"
            title="Technical details"
            description="Identifiers, paths, key-derivation parameters, and the cryptographic suite. Disclosed on request; nothing here is secret."
          >
            <Collapsible open={techOpen} onOpenChange={setTechOpen}>
              <CollapsibleTrigger type="button">
                {techOpen ? "Hide technical details" : "Show technical details"}
                <ChevronDownIcon
                  className={`transition-transform motion-reduce:transition-none${techOpen ? " rotate-180" : ""}`}
                  aria-hidden="true"
                />
              </CollapsibleTrigger>
              <CollapsibleContent framed stack="4">
                {key ? (
                  <div className="grid gap-2">
                    <h4 className="text-xs font-medium text-muted-foreground">Owner key</h4>
                    <DetailList columns={2}>
                      <DetailItem label="Profile" value={<CopyValue value={key.profileId} label="Profile identifier" />} />
                      <DetailItem label="Key file" value={<CopyValue value={key.keyFile} label="Key file path" />} />
                      <DetailItem
                        label="Key slot"
                        value={key.keySlotId ? <CopyValue value={key.keySlotId} label="Key slot" /> : "Unreadable"}
                      />
                      <DetailItem label="Format version" value={key.formatVersion ?? "Unreadable"} />
                    </DetailList>
                  </div>
                ) : null}
                {key ? (
                  <div className="grid gap-2">
                    <h4 className="text-xs font-medium text-muted-foreground">Database binding</h4>
                    <DetailList columns={2}>
                      <DetailItem
                        label="Database identifier"
                        value={key.databaseId ? <CopyValue value={key.databaseId} label="Database identifier" /> : "Unreadable"}
                      />
                      <DetailItem label="Binding" value={bindingWord(key)} />
                      <DetailItem label="Revision anchor file" value={<CopyValue value={key.anchorFile} label="Revision anchor path" />} />
                      <DetailItem
                        label="Anchor protection"
                        value={
                          !key.anchorExists
                            ? "Missing"
                            : key.anchorProtected
                              ? "Present and protected"
                              : "Present but unprotected"
                        }
                      />
                    </DetailList>
                  </div>
                ) : null}
                {key ? (
                  <div className="grid gap-2">
                    <h4 className="text-xs font-medium text-muted-foreground">Key derivation (Argon2id)</h4>
                    <DetailList columns={4}>
                      <DetailItem label="Memory" value={key.kdfMemoryKib === null ? "Unreadable" : `${key.kdfMemoryKib.toLocaleString()} KiB`} />
                      <DetailItem label="Passes" value={key.kdfPasses ?? "Unreadable"} />
                      <DetailItem label="Parallelism" value={key.kdfParallelism ?? "Unreadable"} />
                      <DetailItem label="Admission" value={kdfWord(key)} />
                      <DetailItem
                        label="Current parameters"
                        value={
                          key.kdfMemoryKib === null
                            ? "Unreadable"
                            : <CopyValue value={formatKdf(key)} label="KDF parameters" />
                        }
                      />
                    </DetailList>
                  </div>
                ) : null}
                {crypto ? (
                  <div className="grid gap-2">
                    <h4 className="text-xs font-medium text-muted-foreground">Cryptographic suite</h4>
                    <DetailList columns={3}>
                      <DetailItem label="Authenticated encryption" value={crypto.authenticatedEncryption} mono />
                      <DetailItem label="Key derivation" value={crypto.keyDerivation} mono />
                      <DetailItem label="Purpose derivation" value={crypto.purposeDerivation} mono />
                      <DetailItem label="Revision authentication" value={crypto.revisionAuthentication} mono />
                      <DetailItem label="Integrity digest" value={crypto.integrityDigest} mono />
                      <DetailItem label="Randomness" value={crypto.randomness} mono />
                      <DetailItem label="Key / nonce / tag bytes" value={`${crypto.keyBytes} / ${crypto.nonceBytes} / ${crypto.authenticationTagBytes}`} />
                      <DetailItem label="Argon2id salt" value={`${crypto.argon2idSaltBytes} bytes`} />
                      <DetailItem label="HKDF salt" value={`${crypto.hkdfSaltBytes} bytes`} />
                      <DetailItem
                        label="Argon2id memory range"
                        value={`${crypto.argon2idMemoryKibRange.minimum.toLocaleString()}–${crypto.argon2idMemoryKibRange.maximum.toLocaleString()} KiB`}
                      />
                      <DetailItem
                        label="Argon2id passes range"
                        value={`${crypto.argon2idPassesRange.minimum}–${crypto.argon2idPassesRange.maximum}`}
                      />
                      <DetailItem
                        label="Argon2id parallelism range"
                        value={`${crypto.argon2idParallelismRange.minimum}–${crypto.argon2idParallelismRange.maximum}`}
                      />
                      <DetailItem label="Maximum envelope" value={`${crypto.maximumEnvelopeCiphertextBytes.toLocaleString()} bytes`} />
                      <DetailItem label="Envelope format" value={crypto.databaseEnvelopeFormat} mono />
                      <DetailItem label="Owner key versions" value={crypto.ownerKeyFileVersions.join(", ")} />
                      <DetailItem label="Revision anchor format" value={`v${crypto.revisionAnchorFormatVersion}`} />
                    </DetailList>
                  </div>
                ) : null}
                {status || inspection ? (
                  <div className="grid gap-2">
                    <h4 className="text-xs font-medium text-muted-foreground">Inspection model</h4>
                    <DetailList columns={3}>
                      {inspection ? (
                        <DetailItem label="Authenticated inspection" value={inspection.inspectionAuthenticated ? "Yes" : "No"} />
                      ) : null}
                      {status ? (
                        <DetailItem
                          label="Engine integrity report"
                          value={status.integrityVerification === "not-run" ? "Not run" : status.integrityVerification}
                        />
                      ) : null}
                      {inspection ? <DetailItem label="Vault isolation" value={inspection.vaultIsolation} /> : null}
                      {inspection ? <DetailItem label="Key hierarchy" value={inspection.keyHierarchy} /> : null}
                    </DetailList>
                  </div>
                ) : null}
              </CollapsibleContent>
            </Collapsible>
          </Section>
        ) : null}

        <VerifySecurityDialog
          open={dialog === "verify"}
          service={service}
          onOpenChange={(open) => setDialog(open ? "verify" : null)}
          onChanged={() => void refresh()}
          onVerified={(result) => {
            setVerification(result)
            setLastAuthenticatedAt(new Date())
          }}
        />
        <ChangePassphraseDialog
          open={dialog === "change"}
          service={service}
          onOpenChange={(open) => setDialog(open ? "change" : null)}
          onChanged={() => void refresh()}
        />
        <CopyProtectedKeyDialog
          open={dialog === "copy"}
          service={service}
          onOpenChange={(open) => setDialog(open ? "copy" : null)}
          onPickKeyFile={onPickKeyFile}
        />
        <CreateShareKeyDialog
          open={dialog === "share"}
          service={service}
          onOpenChange={(open) => setDialog(open ? "share" : null)}
          onPickKeyFile={onPickKeyFile}
        />
      </PageBody>
    </Page>
  )
}
