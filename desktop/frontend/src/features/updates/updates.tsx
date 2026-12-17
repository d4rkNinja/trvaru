import {
  useCallback,
  useEffect,
  useMemo,
  useRef,
  useState,
  type ReactNode,
} from "react"
import { isTauri } from "@tauri-apps/api/core"
import { listen } from "@tauri-apps/api/event"
import { ArrowUpRight, Check, CircleAlert, Copy, Download, RefreshCw, RotateCw, ShieldCheck } from "lucide-react"

import { BrandIcon } from "@/components/brand"
import { Badge } from "@/components/ui/badge"
import { MetadataList, MetadataRow } from "@/components/layout/metadata"
import { Button } from "@/components/ui/button"
import {
  Dialog,
  DialogContent,
  DialogDescription,
  DialogFooter,
  DialogHeader,
  DialogTitle,
} from "@/components/ui/dialog"
import { Progress, ProgressLabel, ProgressValue } from "@/components/ui/progress"
import { Spinner } from "@/components/ui/spinner"
import { Switch } from "@/components/ui/switch"
import { MarkdownPreview } from "@/features/notes/components/MarkdownPreview"
import { KAVERIX_CHECK_UPDATES_EVENT } from "@/features/workspace/app-lifecycle"

import {
  loadUpdatePreferences,
  saveUpdatePreferences,
  updaterService,
  type UpdatePreferences,
  type UpdaterStatus,
} from "./update-preferences"
import {
  UpdatesContext,
  useUpdates,
  type ProgressEvent,
  type UpdatesContextValue,
} from "./updates-context"

function formatBytes(value: number | null | undefined): string {
  if (typeof value !== "number" || !Number.isFinite(value)) return "Unknown size"
  if (value < 1024) return `${value} B`
  const units = ["KB", "MB", "GB"]
  let size = value
  let unit = "B"
  for (const next of units) {
    if (size < 1024) break
    size /= 1024
    unit = next
  }
  return `${size >= 10 ? size.toFixed(0) : size.toFixed(1)} ${unit}`
}

function formatDate(value: string | null, emptyLabel = "Not checked yet"): string {
  if (!value) return emptyLabel
  const date = new Date(value)
  return Number.isNaN(date.getTime()) ? value : date.toLocaleString()
}

function errorMessage(error: unknown): string {
  if (typeof error === "object" && error !== null && "message" in error) return String((error as { message: unknown }).message)
  return error instanceof Error ? error.message : String(error)
}

function channelLabel(channel: string | undefined): string {
  switch (channel) {
    case "beta": return "Beta"
    case "stable": return "Stable"
    case "development": return "Development"
    default: return channel && channel.length > 0 ? channel : "Unknown"
  }
}

function checkStateLabel(status: UpdaterStatus | null): string {
  switch (status?.checkState) {
    case "checking": return "Checking"
    case "up-to-date": return "Up to date"
    case "update-available":
      return status.update ? `Update available: ${status.update.version}` : "Update available"
    case "check-failed": return "Check failed"
    default: return "Not checked"
  }
}

function installerKindLabel(kind: string | undefined): string {
  switch (kind) {
    case "appimage": return "AppImage"
    case "deb": return "Debian package"
    case "rpm": return "RPM package"
    case "nsis": return "Windows installer"
    case "msi": return "Windows MSI"
    case "app": return "macOS application"
    default: return "unknown installer format"
  }
}

function updateFormatNotice(status: UpdaterStatus | null): string | null {
  if (!status) return null
  if (!status.selfUpdatable) {
    return "Trvaru cannot determine a supported installer format for this installation, so in-app updates are unavailable."
  }
  if (status.packageCompatible === false) {
    return `The available update is a ${installerKindLabel(status.updatePackageKind ?? undefined)} but this installation is a ${installerKindLabel(status.installerKind)}. Trvaru never substitutes one installer format for another.`
  }
  return null
}

/** Scrollable safe-Markdown body for release notes. Raw HTML stays text. */
function ReleaseNotes({
  notes,
  empty,
  maxHeight,
}: {
  notes: string | null
  empty: string
  maxHeight: "max-h-48" | "max-h-72"
}) {
  return (
    <div
      role="region"
      aria-label="Release notes"
      tabIndex={0}
      className={`${maxHeight} overflow-y-auto rounded-control bg-muted p-3 [scrollbar-gutter:stable]`}
    >
      <MarkdownPreview content={notes ?? empty} />
    </div>
  )
}

function UpdateFormatNotice({ status }: { status: UpdaterStatus | null }) {
  const reason = updateFormatNotice(status)
  if (!reason) return null
  return (
    <div role="status" className="rounded-control bg-muted p-3 text-sm">
      {reason}{" "}
      {status?.manualDownloadUrl ? (
        <a
          className="underline underline-offset-2"
          href={status.manualDownloadUrl}
          target="_blank"
          rel="noreferrer"
        >
          Download installer
        </a>
      ) : null}
    </div>
  )
}

export function UpdatesProvider({ children }: { children: ReactNode }) {
  const [status, setStatus] = useState<UpdaterStatus | null>(null)
  const [preferences, setPreferences] = useState<UpdatePreferences>(() => loadUpdatePreferences())
  const [preferencesError, setPreferencesError] = useState<string | null>(null)
  const preferencesRef = useRef(preferences)
  const [progress, setProgress] = useState<ProgressEvent | null>(null)
  const [error, setError] = useState<string | null>(null)
  const [updateOpen, setUpdateOpen] = useState(false)
  const [whatsNewOpen, setWhatsNewOpen] = useState(false)
  const checking = useRef(false)

  useEffect(() => {
    preferencesRef.current = preferences
  }, [preferences])

  const updatePreferences = useCallback((patch: Partial<UpdatePreferences>) => {
    const next = { ...preferencesRef.current, ...patch }
    preferencesRef.current = next
    setPreferences(next)
    try {
      saveUpdatePreferences(next)
      setPreferencesError(null)
    } catch {
      // Storage can be unavailable (private mode, quota, disabled cookies).
      // The in-memory preference still applies for this session, but it must
      // not be reported as saved.
      setPreferencesError(
        "This update preference applies for this session, but it could not be saved on this device.",
      )
    }
  }, [])

  const check = useCallback(async (manual = false) => {
    if (checking.current) return
    checking.current = true
    setError(null)
    try {
      const next = await updaterService.check()
      setStatus(next)
      if (next.update) {
        if (manual || next.update.version !== preferences.dismissedVersion) setUpdateOpen(true)
        if (preferences.automaticallyDownload && next.selfUpdatable !== false && !next.downloaded) {
          try {
            setStatus(await updaterService.download())
          } catch (downloadError) {
            setError(errorMessage(downloadError))
          }
        }
      }
    } catch (checkError) {
      setError(errorMessage(checkError))
      void updaterService.status().then(setStatus).catch(() => undefined)
    } finally {
      checking.current = false
    }
  }, [preferences.automaticallyDownload, preferences.dismissedVersion])

  const download = useCallback(async () => {
    setError(null)
    try {
      setStatus(await updaterService.download())
    } catch (downloadError) {
      setError(errorMessage(downloadError))
      throw downloadError
    }
  }, [])

  const install = useCallback(async () => {
    setError(null)
    try {
      let next = status
      if (!next?.downloaded) next = await updaterService.download()
      if (next?.update) {
        updatePreferences({
          pendingWhatsNew: {
            version: next.update.version,
            notes: next.update.notes,
            date: next.update.date,
          },
        })
      }
      next = await updaterService.install()
      setStatus(next)
    } catch (installError) {
      setError(errorMessage(installError))
      void updaterService.status().then(setStatus).catch(() => undefined)
    }
  }, [status, updatePreferences])

  const restart = useCallback(async () => {
    setError(null)
    try {
      await updaterService.restart()
    } catch (restartError) {
      setError(errorMessage(restartError))
    }
  }, [])

  useEffect(() => {
    void updaterService.status().then((next) => {
      setStatus(next)
      const pending = preferences.pendingWhatsNew
      if (
        preferences.showReleaseNotes &&
        pending &&
        pending.version === next.currentVersion &&
        preferences.acknowledgedWhatsNewVersion !== pending.version
      ) {
        setWhatsNewOpen(true)
      }
    }).catch((statusError) => setError(errorMessage(statusError)))
    // Initial status and What’s New reconciliation run once at application start.
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [])

  useEffect(() => {
    // Startup and periodic checks run in the background without blocking
    // onboarding, unlock, or workspace initialization. Changing the persisted
    // preference immediately starts or stops future checks.
    if (!preferences.automaticallyCheck) return undefined
    const startup = window.setTimeout(() => void check(false), 2500)
    const interval = window.setInterval(() => void check(false), 6 * 60 * 60 * 1000)
    return () => {
      window.clearTimeout(startup)
      window.clearInterval(interval)
    }
  }, [check, preferences.automaticallyCheck])

  // Application-menu "Check for Updates" arrives as a shell event; run the
  // same manual check the Updates settings section uses.
  useEffect(() => {
    const manualCheck = () => {
      void check(true)
    }
    window.addEventListener(KAVERIX_CHECK_UPDATES_EVENT, manualCheck)
    return () => window.removeEventListener(KAVERIX_CHECK_UPDATES_EVENT, manualCheck)
  }, [check])

  useEffect(() => {
    if (!isTauri()) return undefined
    let dispose: (() => void) | undefined
    void listen<ProgressEvent>("trvaru://updater-progress", (event) => {
      setProgress(event.payload)
      if (event.payload.state === "error") setError(event.payload.error ?? "The update operation failed.")
    }).then((unlisten) => {
      dispose = unlisten
    }).catch(() => undefined)
    return () => dispose?.()
  }, [])

  const value = useMemo<UpdatesContextValue>(() => ({
    status,
    preferences,
    progress,
    error,
    check,
    download,
    install,
    restart,
    openUpdateDialog: () => setUpdateOpen(true),
    updatePreferences,
    preferencesError,
  }), [status, preferences, progress, error, check, download, install, restart, updatePreferences, preferencesError])

  const update = status?.update ?? null
  const totalBytes = progress?.totalBytes ?? status?.totalBytes ?? update?.downloadSize ?? null
  const downloadedBytes = progress?.downloadedBytes ?? status?.downloadedBytes ?? 0
  const percent = totalBytes ? Math.min(100, Math.round((downloadedBytes / totalBytes) * 100)) : null
  const busy = status?.phase === "checking" || status?.phase === "downloading" || status?.phase === "installing"
  const automaticInstallerRestart = status?.installerRestartBehavior === "automatic"
  const manualRestartRequired = status?.restartRequired === true && !automaticInstallerRestart
  const selfUpdatable = status?.selfUpdatable !== false

  return (
    <UpdatesContext.Provider value={value}>
      {children}
      <Dialog open={updateOpen} onOpenChange={setUpdateOpen}>
        <DialogContent size="lg" framed>
          <DialogHeader>
            <DialogTitle>{manualRestartRequired ? "Restart Trvaru" : "Update available"}</DialogTitle>
            <DialogDescription>
              Signed updates are verified by Trvaru before installation.
            </DialogDescription>
          </DialogHeader>
          {update ? (
            <div className="space-y-4">
              <div className="grid grid-cols-2 gap-3 text-sm">
                <div><div className="text-muted-foreground">Current</div><div className="font-medium">{status?.currentVersion}</div></div>
                <div><div className="text-muted-foreground">Available</div><div className="font-medium">{update.version}</div></div>
                <div><div className="text-muted-foreground">Release date</div><div>{formatDate(update.date, "Unavailable")}</div></div>
                <div><div className="text-muted-foreground">Download size</div><div>{formatBytes(update.downloadSize ?? totalBytes)}</div></div>
              </div>
              {automaticInstallerRestart && !status?.restartRequired ? (
                <div className="rounded-control bg-muted p-3 text-sm">
                  Trvaru will close when installation starts and reopen automatically when the verified installer finishes.
                </div>
              ) : null}
              <UpdateFormatNotice status={status} />
              {busy || status?.downloaded ? (
                <div className="space-y-2">
                  <Progress value={percent ?? 0}>
                    <ProgressLabel>{status?.phase === "installing" ? "Installing" : status?.downloaded ? "Verified" : "Downloading"}</ProgressLabel>
                    <ProgressValue>{() => percent === null ? formatBytes(downloadedBytes) : `${percent}%`}</ProgressValue>
                  </Progress>
                  <div className="flex items-center gap-2 text-xs text-muted-foreground">
                    <ShieldCheck className="size-3.5" aria-hidden="true" />
                    {status?.downloaded ? "Signature verification passed" : "Signature is verified before installation"}
                  </div>
                </div>
              ) : null}
              {update.notes ? (
                <ReleaseNotes
                  notes={update.notes}
                  empty="Release notes are available in the full changelog."
                  maxHeight="max-h-48"
                />
              ) : null}
              {error ? <div className="rounded-control border border-destructive/30 bg-destructive/10 p-3 text-sm text-destructive">{error}</div> : null}
              {status && status.activeExecutions > 0 ? <div className="rounded-control bg-muted p-3 text-sm">Installation is paused because {status.activeExecutions} managed execution{status.activeExecutions === 1 ? " is" : "s are"} active.</div> : null}
            </div>
          ) : <div className="text-sm text-muted-foreground">No update metadata is available.</div>}
          <DialogFooter>
            <Button type="button" variant="outline" onClick={() => {
              if (update) updatePreferences({ dismissedVersion: update.version })
              setUpdateOpen(false)
            }}>Remind me later</Button>
            <Button type="button" variant="outline" render={<a href="https://github.com/d4rkNinja/trvaru/releases" target="_blank" rel="noreferrer" />}>
              Full changelog <ArrowUpRight aria-hidden="true" />
            </Button>
            {manualRestartRequired ? (
              <Button type="button" onClick={() => void restart()} disabled={(status?.activeExecutions ?? 0) > 0}>
                <RotateCw aria-hidden="true" /> Restart Trvaru
              </Button>
            ) : (
              <Button type="button" onClick={() => void install()} disabled={!update || busy || !selfUpdatable || status?.packageCompatible === false || (status?.activeExecutions ?? 0) > 0}>
                <Download aria-hidden="true" /> {status?.downloaded ? "Install update" : "Download and install"}
              </Button>
            )}
          </DialogFooter>
        </DialogContent>
      </Dialog>
      <Dialog open={whatsNewOpen} onOpenChange={(open) => {
        setWhatsNewOpen(open)
        if (!open && preferences.pendingWhatsNew) updatePreferences({ acknowledgedWhatsNewVersion: preferences.pendingWhatsNew.version, pendingWhatsNew: null })
      }}>
        <DialogContent size="lg" framed>
          <DialogHeader>
            <DialogTitle>What’s new in Trvaru {preferences.pendingWhatsNew?.version ?? status?.currentVersion}</DialogTitle>
            <DialogDescription>This notice is shown once for this installed version.</DialogDescription>
          </DialogHeader>
          <ReleaseNotes
            notes={preferences.pendingWhatsNew?.notes ?? null}
            empty="Release notes are available in the full changelog."
            maxHeight="max-h-72"
          />
          <DialogFooter>
            <Button type="button" variant="outline" render={<a href="https://github.com/d4rkNinja/trvaru/releases" target="_blank" rel="noreferrer" />}>Complete changelog <ArrowUpRight aria-hidden="true" /></Button>
            <Button type="button" onClick={() => {
              if (preferences.pendingWhatsNew) updatePreferences({ acknowledgedWhatsNewVersion: preferences.pendingWhatsNew.version, pendingWhatsNew: null })
              setWhatsNewOpen(false)
            }}>Continue</Button>
          </DialogFooter>
        </DialogContent>
      </Dialog>
    </UpdatesContext.Provider>
  )
}

function UpdatesStatusIcon({ checkState, className }: { checkState: UpdaterStatus["checkState"] | undefined; className?: string }) {
  if (checkState === "up-to-date") {
    return <Check className={className ?? "size-4 shrink-0 text-muted-foreground"} aria-hidden="true" />
  }
  if (checkState === "update-available") {
    return <Download className={className ?? "size-4 shrink-0"} aria-hidden="true" />
  }
  if (checkState === "check-failed") {
    return <CircleAlert className={className ?? "size-4 shrink-0 text-destructive"} aria-hidden="true" />
  }
  if (checkState === "checking") {
    return <Spinner className={className ?? "size-4 shrink-0"} />
  }
  return null
}

/**
 * Compact Updates summary for the top of Settings: installed version,
 * channel, and one clear status with the check/retry action beside it.
 * The Updates section below keeps only supporting detail (failure text,
 * manual-install guidance, preferences) so the status, the action, and
 * the timestamps each appear exactly once. Every value derives from the
 * engine's `checkState`, so a failed request can never render "Up to
 * date".
 */
export function UpdatesSummaryPanel() {
  const { status, check, openUpdateDialog } = useUpdates()
  const busy = status?.phase === "checking"
  const checkState = status?.checkState ?? "not-checked"
  const failed = checkState === "check-failed"
  const checkDisabled = busy || !status?.configured
  return (
    <div>
      {/* One compact title row: identity on the left, the single action
          beside it. The label switches to Retry after a failure instead
          of adding a second control. Flat text block (AS-002): the
          Settings surface is the one region; no box inside it. */}
      <div className="flex flex-wrap items-center gap-x-3 gap-y-2">
        <div className="flex min-w-0 flex-wrap items-center gap-2">
          <Download className="size-4 shrink-0 text-muted-foreground" aria-hidden="true" />
          <span className="text-sm text-muted-foreground">Updates</span>
          <span className="font-mono text-sm font-medium tabular-nums">
            {status?.currentVersion ?? "Unavailable"}
          </span>
          <Badge variant="outline">{channelLabel(status?.releaseChannel)}</Badge>
        </div>
        <Button
          type="button"
          size="sm"
          variant="outline"
          className="ms-auto"
          disabled={checkDisabled}
          onClick={() => void check(true)}
        >
          {busy ? <Spinner className="size-4" /> : <RefreshCw aria-hidden="true" />}
          {busy ? "Checking" : failed ? "Retry" : "Check for updates"}
        </Button>
      </div>
      <div className="mt-(--spacing-group)" role="status" aria-live="polite">
        <div className="flex min-w-0 flex-wrap items-center gap-2 text-sm">
          <UpdatesStatusIcon checkState={checkState} />
          <span className={failed ? "font-medium text-destructive" : "font-medium"}>
            {checkStateLabel(status)}
          </span>
          {checkState === "update-available" && status?.update ? (
            <Button type="button" size="sm" variant="outline" onClick={openUpdateDialog}>
              View update
            </Button>
          ) : null}
        </div>
      </div>
      {status && !status.configured ? (
        <p className="mt-(--spacing-group) text-sm text-muted-foreground">
          Signed updater support is not configured for this build.{" "}
          {status.manualDownloadUrl ? (
            <a
              className="underline underline-offset-2"
              href={status.manualDownloadUrl}
              target="_blank"
              rel="noreferrer"
            >
              Download installer
            </a>
          ) : null}
        </p>
      ) : null}
      {/* Last failed attempt stays beside the last success so a failed
          request can never read as the current state. */}
      <p className="mt-(--spacing-group) text-xs text-muted-foreground">
        Last successful check: {formatDate(status?.lastCheckedAt ?? null, "Never")}
        {status?.lastAttemptAt && status.lastAttemptAt !== status.lastCheckedAt ? (
          <> · Last attempt: {formatDate(status.lastAttemptAt, "Never")}</>
        ) : null}
      </p>
    </div>
  )
}

export function UpdatesSettingsSection() {
  const { status, error, preferences, updatePreferences, preferencesError } = useUpdates()
  const failed = (status?.checkState ?? "not-checked") === "check-failed"
  const detail = error ?? status?.lastError ?? null
  return (
    <div className="space-y-4">
      {/* Detail section: the summary panel above already shows version,
          channel, status, timestamps, and the check action, so this
          section keeps only the full failure text, the manual-install
          guidance, and the preferences. */}
      {detail ? (
        <p
          className={failed ? "text-sm text-destructive" : "text-sm text-muted-foreground"}
          role={failed ? "alert" : undefined}
        >
          {detail}
        </p>
      ) : null}

      <UpdateFormatNotice status={status} />

      {/* Preferences are plain divided rows, not a card per field. */}
      <section aria-label="Update preferences" className="border-t">
        {[
          ["automaticallyCheck", "Automatically check for updates", "Check in the background after startup and periodically while Trvaru is open."],
          ["automaticallyDownload", "Automatically download updates", "Download and verify signed updates in the background; installation still requires your confirmation."],
          ["showReleaseNotes", "Show release notes after updates", "Show the one-time What’s New dialog after an update is installed."],
        ].map(([key, label, description]) => (
          <label key={key} className="flex items-center justify-between gap-4 border-b py-(--spacing-section) last:border-b-0">
            <span className="min-w-0">
              <span className="block text-sm font-medium">{label}</span>
              <span className="block text-xs text-muted-foreground">{description}</span>
            </span>
            <Switch
              checked={preferences[key as keyof UpdatePreferences] === true}
              onCheckedChange={(checked) => updatePreferences({ [key]: checked })}
              aria-label={label}
            />
          </label>
        ))}
      </section>
      {preferencesError ? (
        <div role="status" className="text-sm text-destructive">
          {preferencesError}
        </div>
      ) : null}
    </div>
  )
}

export function AboutTrvaruScreen() {
  const { status, error, check, openUpdateDialog } = useUpdates()
  const [copied, setCopied] = useState(false)
  const detail = error ?? status?.lastError ?? null
  const links: Array<[string, string]> = [
    ["Website", "https://trvaru.com/"],
    ["Downloads", "https://trvaru.com/download"],
    ["GitHub", "https://github.com/d4rkNinja/trvaru"],
    ["Documentation", "https://trvaru.com/docs"],
    ["Changelog", "https://github.com/d4rkNinja/trvaru/releases"],
    ["Report an issue", "https://github.com/d4rkNinja/trvaru/issues"],
    ["Security disclosure", "https://github.com/d4rkNinja/trvaru/security"],
  ]
  const copySystemInformation = async () => {
    const lines = [
      `Application: Trvaru ${status?.currentVersion ?? "unknown"}`,
      `Channel: ${channelLabel(status?.releaseChannel)} (${status?.buildProfile ?? "unknown"})`,
      `Platform: ${status?.targetOs ?? "unknown"} ${status?.targetArch ?? "unknown"}`,
      `Updater configured: ${status?.configured ? "yes" : "no"}`,
      `Check status: ${checkStateLabel(status)}`,
      `Last attempt: ${status?.lastAttemptAt ?? "never"}`,
      `Last successful check: ${status?.lastCheckedAt ?? "never"}`,
      `Update phase: ${status?.phase ?? "unknown"}`,
      `Active managed executions: ${status?.activeExecutions ?? 0}`,
      `User agent: ${navigator.userAgent}`,
    ]
    await navigator.clipboard.writeText(lines.join("\n"))
    setCopied(true)
    window.setTimeout(() => setCopied(false), 1600)
  }
  return (
    <div className="space-y-6">
      <section className="flex items-start gap-4">
        <div className="flex size-12 items-center justify-center rounded-overlay bg-primary text-primary-foreground"><BrandIcon className="size-6" /></div>
        <div className="min-w-0 flex-1">
          <h3 className="text-panel-title font-semibold">Trvaru</h3>
          <p className="mt-1 max-w-2xl text-sm text-muted-foreground">A local-first secrets firewall and credential management system designed for developers, applications, and AI agents.</p>
        </div>
      </section>
      <MetadataList>
        <MetadataRow label="Version" value={status?.currentVersion ?? "Unavailable"} mono />
        <MetadataRow
          label="Build"
          value={`${status?.buildProfile ?? "unknown"} · ${status?.targetOs ?? "unknown"} ${status?.targetArch ?? ""}`.trim()}
        />
        <MetadataRow label="Release channel" value={channelLabel(status?.releaseChannel)} />
        <MetadataRow label="Update status" value={checkStateLabel(status)} />
        <MetadataRow label="Last attempt" value={formatDate(status?.lastAttemptAt ?? null, "Never")} />
        <MetadataRow label="Last successful check" value={formatDate(status?.lastCheckedAt ?? null, "Never")} />
      </MetadataList>
      <div className="flex flex-wrap gap-2">
        <Button type="button" variant="outline" size="sm" disabled={!status?.configured || status?.phase === "checking"} onClick={() => void check(true)}><RefreshCw aria-hidden="true" /> {status?.checkState === "check-failed" ? "Retry" : "Check for updates"}</Button>
        {status?.update ? <Button type="button" size="sm" onClick={openUpdateDialog}><Download aria-hidden="true" /> View update</Button> : null}
        <Button type="button" variant="outline" size="sm" onClick={() => void copySystemInformation()}><Copy aria-hidden="true" /> {copied ? "Copied" : "Copy system information"}</Button>
      </div>
      {detail ? <div className="rounded-control border border-destructive/30 bg-destructive/10 p-3 text-sm text-destructive">{detail}</div> : null}
      <section>
        <h4 className="text-sm font-medium">Resources</h4>
        <div className="mt-2 grid gap-1 @min-[44rem]:grid-cols-2">
          {links.map(([label, href]) => <a key={href} className="flex items-center justify-between rounded-control px-2 py-2 text-sm outline-hidden hover:bg-hover focus-visible:ring-2 focus-visible:ring-ring/50" href={href} target="_blank" rel="noreferrer"><span>{label}</span><ArrowUpRight className="size-4 text-muted-foreground" aria-hidden="true" /></a>)}
        </div>
      </section>
      <section className="space-y-2 text-sm">
        <h4 className="font-medium">Developer</h4>
        <p className="text-muted-foreground">
          Developed and maintained by <a className="rounded-control text-foreground underline underline-offset-2 outline-hidden focus-visible:ring-2 focus-visible:ring-ring/50" href="https://github.com/d4rkNinja" target="_blank" rel="noreferrer">d4rkNinja</a> and the Trvaru contributors.
        </p>
        <p className="text-muted-foreground">
          Public maintainer bio: building security-first AI dev tools.
        </p>
        <h4 className="pt-2 font-medium">License and acknowledgements</h4>
        <p className="text-muted-foreground">Trvaru is distributed under the MIT license. It is built with Rust, Tauri, React, Ratatui, Base UI, shadcn/ui, Lucide, and other open-source components. Complete dependency inventories are recorded in Cargo.lock and desktop/frontend/package-lock.json; review those lockfiles and the upstream projects for authoritative license texts.</p>
      </section>
    </div>
  )
}
