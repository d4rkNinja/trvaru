import { useCallback, useEffect, useState } from "react"
import {
  Archive,
  FileUp,
  FolderInput,
  FolderOpen,
  FolderSymlink,
  RefreshCw,
  ShieldCheck,
} from "lucide-react"

import { DetailItem, DetailList, Section } from "@/components/layout/section"
import { MetadataList, MetadataRow } from "@/components/layout/metadata"
import { Alert, AlertDescription, AlertTitle } from "@/components/ui/alert"
import { Badge } from "@/components/ui/badge"
import { Button } from "@/components/ui/button"
import { Checkbox } from "@/components/ui/checkbox"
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
import type {
  StorageService,
  WorkspaceExport,
  WorkspaceImportReceipt,
  WorkspaceInfo,
  WorkspaceListEntry,
  WorkspaceMigrationReceipt,
  WorkspaceRelocationReceipt,
  WorkspaceVerification,
} from "../contracts"
import { CopyValue } from "@/components/ui/copy-value"

function errorMessage(error: unknown): string {
  if (error && typeof error === "object" && "message" in error) {
    const message = (error as { message?: unknown }).message
    if (typeof message === "string" && message.length > 0) return message
  }
  return typeof error === "string" && error.length > 0
    ? error
    : "The operation failed."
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

/**
 * Workspace & Storage settings section.
 *
 * The section opens on the active workspace name and location, groups the
 * remaining actions by intent (this workspace, archived copies, advanced
 * relocation and migration), and every action names the workspace it
 * affects. Move and Import show source and destination before confirmation,
 * stay open on recoverable errors, and report what actually changed.
 * All actions invoke the shared Rust engine; the UI maps inputs and
 * renders secret-free receipts.
 */
export function WorkspaceSection({
  service,
  divided = false,
  onWorkspaceChanged,
}: {
  service: StorageService
  divided?: boolean
  onWorkspaceChanged?: () => void
}) {
  const [info, setInfo] = useState<WorkspaceInfo | null>(null)
  const [workspaces, setWorkspaces] = useState<WorkspaceListEntry[]>([])
  const [busy, setBusy] = useState(false)
  const [message, setMessage] = useState<{ text: string; error: boolean } | null>(null)
  const [verification, setVerification] = useState<WorkspaceVerification | null>(null)
  // A recoverable in-dialog error stays with the dialog; a success receipt
  // replaces the form so the user sees what actually changed before closing.
  const [openDialog, setOpenDialog] = useState(false)
  const [openPath, setOpenPath] = useState("")
  const [openKeyPath, setOpenKeyPath] = useState("")
  const [openPassphrase, setOpenPassphrase] = useState("")
  const [openError, setOpenError] = useState<string | null>(null)

  const refresh = useCallback(async () => {
    setBusy(true)
    try {
      const active = await service.workspaceActive().catch(() => null)
      setInfo(active ? await service.workspaceInfo(active.path) : null)
      setWorkspaces(await service.workspaceList().catch(() => []))
      setMessage(null)
    } catch (error) {
      setMessage({ text: errorMessage(error), error: true })
    } finally {
      setBusy(false)
    }
  }, [service])

  useEffect(() => {
    let cancelled = false
    void (async () => {
      const active = await service.workspaceActive().catch(() => null)
      const nextInfo = active
        ? await service.workspaceInfo(active.path).catch(() => null)
        : null
      const nextList = await service.workspaceList().catch(() => [])
      if (cancelled) return
      setInfo(nextInfo)
      setWorkspaces(nextList)
    })()
    return () => {
      cancelled = true
    }
  }, [service])

  async function verify() {
    if (!info) return
    setBusy(true)
    try {
      const report = await service.workspaceVerify(info.path)
      setVerification(report)
      setMessage({
        text: report.ok
          ? `Verified the active workspace “${info.label}”.`
          : `Verification failed for the active workspace “${info.label}”; review the checks below.`,
        error: !report.ok,
      })
    } catch (error) {
      setMessage({ text: errorMessage(error), error: true })
    } finally {
      setBusy(false)
    }
  }

  async function pickDirectory(setter: (path: string) => void) {
    try {
      const picked = await service.pickDirectory()
      if (picked) setter(picked)
    } catch (error) {
      setMessage({ text: errorMessage(error), error: true })
    }
  }

  async function openWorkspace() {
    const path = openPath.trim()
    if (path.length === 0) return
    setBusy(true)
    try {
      const opened = await service.workspaceOpen({
        path,
        keyPath: openKeyPath.trim() || null,
        passphrase: openPassphrase || null,
      })
      setOpenDialog(false)
      setOpenPassphrase("")
      setOpenError(null)
      await refresh()
      onWorkspaceChanged?.()
      setMessage({
        text: `Opened “${opened.label}” at ${opened.path}; it is now the active workspace.`,
        error: false,
      })
    } catch (error) {
      // Recoverable: keep the dialog open with the failed source so the
      // user can fix the path or key and retry without retyping.
      setOpenError(errorMessage(error))
    } finally {
      setBusy(false)
    }
  }

  return (
    <Section
      title="Workspace & Storage"
      id="settings-workspace"
      divided={divided}
      description="The authoritative portable workspace on this machine. Application preferences stay local; vaults, projects, history, and policies belong to the workspace."
      actions={
        <>
          <Button type="button" size="sm" onClick={() => setOpenDialog(true)} disabled={busy}>
            <FolderOpen aria-hidden="true" /> Open workspace
          </Button>
          <Button
            type="button"
            variant="outline"
            size="sm"
            onClick={() => void refresh()}
            disabled={busy}
          >
            <RefreshCw aria-hidden="true" /> Refresh
          </Button>
        </>
      }
    >
      {message ? (
        <p
          role="status"
          className={`text-sm ${message.error ? "text-destructive" : "text-muted-foreground"}`}
        >
          {message.text}
        </p>
      ) : null}

      {info ? (
        <div className="flex min-w-0 flex-col gap-4">
          {/* The active workspace leads: name and location first, so every
              action below reads against a known scope. Switch and Verify
              act on this workspace; Transfer and Advanced name their own. */}
          <div className="min-w-0">
            <p className="text-sm text-muted-foreground">Active workspace</p>
            <p className="mt-(--spacing-group-tight) min-w-0 truncate text-lg font-semibold" title={info.label}>
              {info.label}
            </p>
            <p className="mt-(--spacing-group-tight) min-w-0 truncate text-sm text-muted-foreground" title={info.path}>
              <CopyValue value={info.path} label="active workspace location" />
            </p>
          </div>

          <div className="flex flex-wrap gap-2">
            <Button
              type="button"
              variant="outline"
              size="sm"
              onClick={() => void verify()}
              disabled={busy}
            >
              <ShieldCheck aria-hidden="true" /> Verify active workspace
            </Button>
          </div>

          {verification ? (
            <div className="rounded-surface border bg-card p-3 text-sm">
              <p className="font-medium">
                {verification.ok ? "Verification passed" : "Verification failed"}
              </p>
              <ul className="mt-2 flex flex-col gap-1 text-muted-foreground">
                {verification.checks.map((check) => (
                  <li key={check.name}>
                    <span className="font-medium text-foreground">{check.status}</span>{" "}
                    {check.name}: {check.detail}
                  </li>
                ))}
              </ul>
            </div>
          ) : null}

          <DetailList columns={2}>
            <DetailItem label="Workspace identifier" value={info.workspaceId} mono />
            <DetailItem label="Format version" value={String(info.formatVersion)} />
            <DetailItem label="Owner key" value={`${info.ownerKeyStatus}${info.ownerKeyPath ? ` - ${info.ownerKeyPath}` : ""}`} />
            <DetailItem label="Database" value={info.databaseId ?? "unknown"} />
            <DetailItem
              label="Database revision"
              value={
                info.databaseRevision === null || info.databaseRevision === undefined
                  ? "unknown"
                  : String(info.databaseRevision)
              }
            />
            <DetailItem
              label="Vaults"
              value={
                info.vaultCount === null || info.vaultCount === undefined
                  ? "unknown"
                  : String(info.vaultCount)
              }
            />
            <DetailItem
              label="Workspace size"
              value={`${formatBytes(info.totalBytes)} in ${info.fileCount} files`}
            />
            <DetailItem
              label="Storage state"
              value={
                info.corrupted
                  ? "encrypted records need attention"
                  : info.storagePresent
                    ? "present"
                    : "missing"
              }
            />
          </DetailList>

          <WorkspaceActions
            service={service}
            info={info}
            busy={busy}
            setBusy={setBusy}
            announce={setMessage}
            refresh={refresh}
            onWorkspaceChanged={onWorkspaceChanged}
          />

          <div className="min-w-0">
            <h3 className="text-sm font-semibold">Known workspaces</h3>
            {workspaces.length === 0 ? (
              <p className="mt-1 text-sm text-muted-foreground">
                No workspaces are known on this machine yet.
              </p>
            ) : (
              <ul className="mt-2 flex flex-col divide-y">
                {workspaces.map((entry) => (
                  <li
                    key={entry.workspaceId}
                    className="flex min-w-0 flex-wrap items-center justify-between gap-2 py-2"
                  >
                    <div className="min-w-0">
                      <p className="truncate text-sm font-medium">
                        {entry.label}
                        {entry.active ? " (active)" : ""}
                      </p>
                      <p className="truncate text-xs text-muted-foreground" title={entry.path}>
                        {entry.path}
                      </p>
                    </div>
                    <SwitchWorkspaceButton
                      service={service}
                      entry={entry}
                      busy={busy}
                      refresh={refresh}
                      announce={setMessage}
                      onWorkspaceChanged={onWorkspaceChanged}
                    />
                  </li>
                ))}
              </ul>
            )}
          </div>
        </div>
      ) : (
        <p className="text-sm text-muted-foreground">
          No portable workspace is active on this machine. Open one to make it
          authoritative; nothing is created or overwritten.
        </p>
      )}

      <OpenWorkspaceDialog
        open={openDialog}
        busy={busy}
        path={openPath}
        keyPath={openKeyPath}
        error={openError}
        onPathChange={setOpenPath}
        onKeyPathChange={setOpenKeyPath}
        onPassphraseChange={setOpenPassphrase}
        onBrowse={() => void pickDirectory(setOpenPath)}
        onOpenChange={(next) => {
          if (!busy) {
            setOpenDialog(next)
            if (!next) {
              setOpenError(null)
              setOpenPassphrase("")
            }
          }
        }}
        onSubmit={() => void openWorkspace()}
      />
    </Section>
  )
}

/* ------------------------------------------------------------------ */
/* Switch (acts on the listed workspace, names it before confirming)   */
/* ------------------------------------------------------------------ */

function SwitchWorkspaceButton({
  service,
  entry,
  busy,
  refresh,
  announce,
  onWorkspaceChanged,
}: {
  service: StorageService
  entry: WorkspaceListEntry
  busy: boolean
  refresh: () => Promise<void>
  announce: (message: { text: string; error: boolean }) => void
  onWorkspaceChanged?: () => void
}) {
  const [confirmOpen, setConfirmOpen] = useState(false)
  const [confirmBusy, setConfirmBusy] = useState(false)
  const [confirmError, setConfirmError] = useState<string | null>(null)

  async function confirm() {
    setConfirmBusy(true)
    try {
      const switched = await service.workspaceSwitch(entry.workspaceId)
      setConfirmOpen(false)
      setConfirmError(null)
      await refresh()
      onWorkspaceChanged?.()
      announce({
        text: `Switched to “${switched.label}” at ${switched.path}; it is now the active workspace.`,
        error: false,
      })
    } catch (error) {
      // Recoverable: the dialog stays open with the named workspace so
      // the user sees which switch failed and can retry or cancel.
      setConfirmError(errorMessage(error))
    } finally {
      setConfirmBusy(false)
    }
  }

  return (
    <>
      <Button
        type="button"
        variant="outline"
        size="sm"
        disabled={busy || entry.active || !entry.exists}
        title={
          entry.active
            ? `“${entry.label}” is already the active workspace`
            : !entry.exists
              ? `“${entry.label}” is not reachable at ${entry.path}`
              : `Make “${entry.label}” the active workspace`
        }
        onClick={() => {
          setConfirmError(null)
          setConfirmOpen(true)
        }}
      >
        {entry.active ? "Active" : "Switch"}
      </Button>
      <Dialog
        open={confirmOpen}
        onOpenChange={(next) => {
          if (!confirmBusy) {
            setConfirmOpen(next)
            if (!next) setConfirmError(null)
          }
        }}
      >
        <DialogContent>
          <DialogHeader>
            <DialogTitle>Switch to “{entry.label}”?</DialogTitle>
            <DialogDescription>
              This makes “{entry.label}” at{" "}
              <span className="font-mono text-xs break-all">{entry.path}</span> the active
              workspace on this machine. The current workspace keeps its data; only the
              active pointer changes.
            </DialogDescription>
          </DialogHeader>
          {confirmError ? (
            <Alert variant="destructive">
              <AlertTitle>Switch failed</AlertTitle>
              <AlertDescription>{confirmError}</AlertDescription>
            </Alert>
          ) : null}
          <DialogFooter>
            <Button
              type="button"
              variant="outline"
              disabled={confirmBusy}
              onClick={() => setConfirmOpen(false)}
            >
              Cancel
            </Button>
            <Button type="button" disabled={confirmBusy} onClick={() => void confirm()}>
              {confirmBusy ? "Switching…" : "Switch workspace"}
            </Button>
          </DialogFooter>
        </DialogContent>
      </Dialog>
    </>
  )
}

/* ------------------------------------------------------------------ */
/* Transfer (archived copies: Export from active, Import to a new home) */
/* ------------------------------------------------------------------ */

function WorkspaceActions({
  service,
  info,
  busy,
  setBusy,
  announce,
  refresh,
  onWorkspaceChanged,
}: {
  service: StorageService
  info: WorkspaceInfo
  busy: boolean
  setBusy: (busy: boolean) => void
  announce: (message: { text: string; error: boolean }) => void
  refresh: () => Promise<void>
  onWorkspaceChanged?: () => void
}) {
  const [exportOpen, setExportOpen] = useState(false)
  const [importOpen, setImportOpen] = useState(false)
  const [moveOpen, setMoveOpen] = useState(false)
  const [migrateOpen, setMigrateOpen] = useState(false)

  return (
    <div className="flex min-w-0 flex-col gap-4">
      <div className="min-w-0">
        <h3 className="text-sm font-semibold">Transfer</h3>
        <p className="mt-(--spacing-group-tight) text-xs text-muted-foreground">
          Archived copies. Export reads the active workspace “{info.label}”; Import
          writes a new workspace from an archive and never overwrites an existing one.
        </p>
        <div className="mt-2 flex flex-wrap gap-2">
          <Button type="button" variant="outline" size="sm" disabled={busy} onClick={() => setExportOpen(true)}>
            <Archive aria-hidden="true" /> Back up active workspace
          </Button>
          <Button type="button" variant="outline" size="sm" disabled={busy} onClick={() => setImportOpen(true)}>
            <FileUp aria-hidden="true" /> Import workspace archive
          </Button>
        </div>
      </div>

      <div className="min-w-0">
        <h3 className="text-sm font-semibold">Advanced</h3>
        <p className="mt-(--spacing-group-tight) text-xs text-muted-foreground">
          Move relocates a workspace directory; Migrate brings a legacy installation
          in without changing its encryption or identity.
        </p>
        <div className="mt-2 flex flex-wrap gap-2">
          <Button type="button" variant="outline" size="sm" disabled={busy} onClick={() => setMoveOpen(true)}>
            <FolderSymlink aria-hidden="true" /> Move workspace
          </Button>
          <Button type="button" variant="outline" size="sm" disabled={busy} onClick={() => setMigrateOpen(true)}>
            <FolderInput aria-hidden="true" /> Migrate legacy installation
          </Button>
        </div>
      </div>

      <ExportDialog
        service={service}
        info={info}
        open={exportOpen}
        busy={busy}
        setBusy={setBusy}
        announce={announce}
        onOpenChange={setExportOpen}
      />
      <ImportDialog
        service={service}
        open={importOpen}
        busy={busy}
        setBusy={setBusy}
        announce={announce}
        refresh={refresh}
        onWorkspaceChanged={onWorkspaceChanged}
        onOpenChange={setImportOpen}
      />
      <MoveDialog
        service={service}
        info={info}
        open={moveOpen}
        busy={busy}
        setBusy={setBusy}
        announce={announce}
        refresh={refresh}
        onOpenChange={setMoveOpen}
      />
      <MigrateDialog
        service={service}
        open={migrateOpen}
        busy={busy}
        setBusy={setBusy}
        announce={announce}
        refresh={refresh}
        onWorkspaceChanged={onWorkspaceChanged}
        onOpenChange={setMigrateOpen}
      />
    </div>
  )
}

/* ------------------------------------------------------------------ */
/* Export (acts on the active workspace; overwrite is explicit)         */
/* ------------------------------------------------------------------ */

function ExportDialog({
  service,
  info,
  open,
  busy,
  setBusy,
  announce,
  onOpenChange,
}: {
  service: StorageService
  info: WorkspaceInfo
  open: boolean
  busy: boolean
  setBusy: (busy: boolean) => void
  announce: (message: { text: string; error: boolean }) => void
  onOpenChange: (open: boolean) => void
}) {
  // The output default is derived from the active workspace path plus
  // today's date; it seeds on each opening (render-adjust, keyed on the
  // dialog transition, so typing is never clobbered mid-edit).
  const [dateStamp] = useState(() => new Date().toISOString().slice(0, 10))
  const defaultOutput = `${info.path}/exports/trvaru-workspace-${dateStamp}.zip`
  const [output, setOutput] = useState(defaultOutput)
  const [overwrite, setOverwrite] = useState(false)
  const [error, setError] = useState<string | null>(null)
  const [receipt, setReceipt] = useState<WorkspaceExport | null>(null)

  const [prevOpen, setPrevOpen] = useState(false)
  if (prevOpen !== open) {
    setPrevOpen(open)
    if (open) {
      setOutput(defaultOutput)
      setOverwrite(false)
      setError(null)
      setReceipt(null)
    }
  }
  const effectiveOutput = output

  async function submit() {
    const target = effectiveOutput.trim()
    if (target.length === 0) return
    setBusy(true)
    try {
      const result = await service.workspaceExport({
        workspace: info.path,
        output: target,
        mode: "encrypted",
        overwrite,
      })
      // Success replaces the form: the receipt is what actually changed,
      // and the export action is no longer armed.
      setReceipt(result)
      setError(null)
      announce({
        text: `Exported the active workspace “${info.label}” (${result.files} files) to ${result.path}.`,
        error: false,
      })
    } catch (error) {
      // Recoverable: stay open with the failed output path so the user
      // can fix it or enable overwrite and retry.
      setError(errorMessage(error))
    } finally {
      setBusy(false)
    }
  }

  return (
    <Dialog
      open={open}
      onOpenChange={(next) => {
        if (!busy) onOpenChange(next)
      }}
    >
      <DialogContent>
        <DialogHeader>
          <DialogTitle>Back up the active workspace?</DialogTitle>
          <DialogDescription>
            This exports “{info.label}” at{" "}
            <span className="font-mono text-xs break-all">{info.path}</span> as an
            encrypted archive. Owner keys are never included. Nothing in the workspace
            changes.
          </DialogDescription>
        </DialogHeader>
        {receipt ? (
          <div className="grid gap-2 text-sm">
            <p className="font-medium">Export complete.</p>
            <MetadataList>
              <MetadataRow label="Archive" value={<CopyValue value={receipt.path} label="export archive path" />} mono />
              <MetadataRow label="Workspace" value={receipt.workspaceId} mono />
              <MetadataRow label="Contents" value={`${receipt.files} files, ${formatBytes(receipt.bytes)} (archive ${formatBytes(receipt.archiveBytes)})`} />
            </MetadataList>
          </div>
        ) : (
          <div className="grid gap-3">
            <div className="grid gap-(--spacing-group)">
              <Label htmlFor="workspace-export-output">Archive output path</Label>
              <Input
                id="workspace-export-output"
                value={effectiveOutput}
                onChange={(event) => setOutput(event.target.value)}
                autoFocus
              />
            </div>
            <label className="flex cursor-pointer items-center gap-2 text-sm">
              <Checkbox
                checked={overwrite}
                onCheckedChange={(value) => setOverwrite(value === true)}
              />
              Replace the archive if it already exists
            </label>
          </div>
        )}
        {error ? (
          <Alert variant="destructive">
            <AlertTitle>Export failed</AlertTitle>
            <AlertDescription>{error}</AlertDescription>
          </Alert>
        ) : null}
        <DialogFooter>
          {receipt ? (
            <Button type="button" onClick={() => onOpenChange(false)}>
              Done
            </Button>
          ) : (
            <>
              <Button type="button" variant="outline" disabled={busy} onClick={() => onOpenChange(false)}>
                Cancel
              </Button>
              <Button type="button" disabled={busy || effectiveOutput.trim().length === 0} onClick={() => void submit()}>
                {busy ? "Exporting…" : "Back up workspace"}
              </Button>
            </>
          )}
        </DialogFooter>
      </DialogContent>
    </Dialog>
  )
}

/* ------------------------------------------------------------------ */
/* Import (archive in, vacant destination out; destination must be new) */
/* ------------------------------------------------------------------ */

function ImportDialog({
  service,
  open,
  busy,
  setBusy,
  announce,
  refresh,
  onWorkspaceChanged,
  onOpenChange,
}: {
  service: StorageService
  open: boolean
  busy: boolean
  setBusy: (busy: boolean) => void
  announce: (message: { text: string; error: boolean }) => void
  refresh: () => Promise<void>
  onWorkspaceChanged?: () => void
  onOpenChange: (open: boolean) => void
}) {
  const [archive, setArchive] = useState("")
  const [destination, setDestination] = useState("")
  const [openAfter, setOpenAfter] = useState(false)
  const [error, setError] = useState<string | null>(null)
  const [receipt, setReceipt] = useState<WorkspaceImportReceipt | null>(null)

  // Fresh paths on each opening (render-adjust; reseeding while closed
  // must not clobber in-progress edits).
  const [prevOpen, setPrevOpen] = useState(false)
  if (prevOpen !== open) {
    setPrevOpen(open)
    if (open) {
      setArchive("")
      setDestination("")
      setOpenAfter(false)
      setError(null)
      setReceipt(null)
    }
  }

  async function submit() {
    const archivePath = archive.trim()
    const destinationPath = destination.trim()
    if (archivePath.length === 0 || destinationPath.length === 0) return
    setBusy(true)
    try {
      const result = await service.workspaceImport({
        archive: archivePath,
        destination: destinationPath,
        openAfter,
      })
      // Success replaces the form: the new workspace location and whether
      // it became active are what actually changed.
      setReceipt(result)
      setError(null)
      await refresh()
      if (result.opened) onWorkspaceChanged?.()
      announce({
        text:
          result.status === "imported-and-opened"
            ? `Imported “${result.workspaceId}” to ${result.path} (${result.files} files); it is now the active workspace.`
            : result.status === "imported-not-opened"
              ? `Imported “${result.workspaceId}” to ${result.path} (${result.files} files), but it was not opened. The files are preserved; supply the matching owner key in Settings → Transfer → Locate owner key to activate it.`
              : `Imported “${result.workspaceId}” to ${result.path} (${result.files} files); the active workspace is unchanged.`,
        error: result.status === "imported-not-opened",
      })
    } catch (error) {
      // Recoverable: stay open with both paths intact (e.g. destination
      // already exists) so the user can fix and retry without retyping.
      setError(errorMessage(error))
    } finally {
      setBusy(false)
    }
  }

  return (
    <Dialog
      open={open}
      onOpenChange={(next) => {
        if (!busy) onOpenChange(next)
      }}
    >
      <DialogContent>
        <DialogHeader>
          <DialogTitle>Import a workspace archive</DialogTitle>
          <DialogDescription>
            This extracts an archive into a new workspace directory. The destination
            must not exist yet; nothing is overwritten. The active workspace is
            unchanged unless opening is requested below.
          </DialogDescription>
        </DialogHeader>
        {receipt ? (
          <div className="grid gap-2 text-sm">
            <p className="font-medium">
              {receipt.status === "imported-not-opened"
                ? "Imported, but not opened."
                : "Import complete."}
            </p>
            {receipt.status === "imported-not-opened" ? (
              <Alert>
                <AlertTitle>Activation is still pending</AlertTitle>
                <AlertDescription>
                  The archive extracted and verified, but{" "}
                  {receipt.activationFailure === "incorrect-owner-key"
                    ? "the supplied owner key did not match this workspace"
                    : receipt.activationFailure === "locked-owner-key"
                      ? "the owner key could not be used to open the workspace"
                      : "no matching owner key was available"}{" "}
                  ({receipt.activationFailure ?? "owner-key unavailable"}). The files at{" "}
                  <span className="font-mono break-all">{receipt.path}</span> are preserved.
                  Supply the separately stored owner key using Locate owner key in Settings →
                  Transfer, then open the imported workspace.
                </AlertDescription>
              </Alert>
            ) : null}
            <MetadataList>
              <MetadataRow label="New workspace" value={<CopyValue value={receipt.path} label="imported workspace location" />} mono />
              <MetadataRow label="Workspace" value={receipt.workspaceId} mono />
              <MetadataRow label="Contents" value={`${receipt.files} files, ${formatBytes(receipt.bytes)}`} />
              <MetadataRow label="Status" value={receipt.status} mono />
              <MetadataRow
                label="Owner key"
                value={receipt.ownerKeyPresent ? "present — ready to open" : "not in the archive — supply it when opening"}
              />
              <MetadataRow label="Active workspace" value={receipt.opened ? "now the imported workspace" : "unchanged"} />
              {receipt.keyNote ? <MetadataRow label="Supplied owner key" value={receipt.keyNote} /> : null}
            </MetadataList>
          </div>
        ) : (
          <div className="grid gap-3">
            <div className="grid gap-(--spacing-group)">
              <Label htmlFor="workspace-import-archive">Archive file</Label>
              <div className="flex gap-2">
                <Input
                  id="workspace-import-archive"
                  value={archive}
                  onChange={(event) => setArchive(event.target.value)}
                  placeholder="D:\Backups\trvaru-workspace-2026-12-14.zip"
                  autoFocus
                />
                <Button type="button" variant="outline" onClick={() => void pickArchive(service, setArchive, announce)}>
                  Browse
                </Button>
              </div>
            </div>
            <div className="grid gap-(--spacing-group)">
              <Label htmlFor="workspace-import-destination">Destination directory (must not exist)</Label>
              <div className="flex gap-2">
                <Input
                  id="workspace-import-destination"
                  value={destination}
                  onChange={(event) => setDestination(event.target.value)}
                  placeholder="D:\Portable\Trvaru"
                />
                <Button type="button" variant="outline" onClick={() => void pickDestination(service, setDestination, announce)}>
                  Browse
                </Button>
              </div>
            </div>
            {/* Source and destination side by side before confirmation, so
                a long path truncates visibly instead of hiding the target. */}
            <SourceDestinationPreview source={archive} destination={destination} />
            <label className="flex cursor-pointer items-center gap-2 text-sm">
              <Checkbox
                checked={openAfter}
                onCheckedChange={(value) => setOpenAfter(value === true)}
              />
              Open and activate the imported workspace after verification
            </label>
          </div>
        )}
        {error ? (
          <Alert variant="destructive">
            <AlertTitle>Import failed</AlertTitle>
            <AlertDescription>{error}</AlertDescription>
          </Alert>
        ) : null}
        <DialogFooter>
          {receipt ? (
            <Button type="button" onClick={() => onOpenChange(false)}>
              Done
            </Button>
          ) : (
            <>
              <Button type="button" variant="outline" disabled={busy} onClick={() => onOpenChange(false)}>
                Cancel
              </Button>
              <Button
                type="button"
                disabled={busy || archive.trim().length === 0 || destination.trim().length === 0}
                onClick={() => void submit()}
              >
                {busy ? "Importing…" : "Import workspace"}
              </Button>
            </>
          )}
        </DialogFooter>
      </DialogContent>
    </Dialog>
  )
}

async function pickArchive(
  service: StorageService,
  setter: (path: string) => void,
  announce: (message: { text: string; error: boolean }) => void,
): Promise<void> {
  try {
    const picked = await service.pickDirectory()
    if (picked) setter(picked)
  } catch (error) {
    announce({ text: errorMessage(error), error: true })
  }
}

async function pickDestination(
  service: StorageService,
  setter: (path: string) => void,
  announce: (message: { text: string; error: boolean }) => void,
): Promise<void> {
  try {
    const picked = await service.pickDirectory()
    if (picked) setter(picked)
  } catch (error) {
    announce({ text: errorMessage(error), error: true })
  }
}

/** Source and destination preview shared by the destructive-adjacent dialogs. */
function SourceDestinationPreview({ source, destination }: { source: string; destination: string }) {
  return (
    <div className="grid gap-1 rounded-surface border bg-card p-3 text-sm">
      <div className="flex min-w-0 items-baseline gap-2">
        <Badge variant="secondary" className="shrink-0">
          From
        </Badge>
        <span className="min-w-0 flex-1 truncate font-mono text-xs" title={source || "—"}>
          {source.trim().length > 0 ? source : "—"}
        </span>
      </div>
      <div className="flex min-w-0 items-baseline gap-2">
        <Badge variant="secondary" className="shrink-0">
          To
        </Badge>
        <span className="min-w-0 flex-1 truncate font-mono text-xs" title={destination || "—"}>
          {destination.trim().length > 0 ? destination : "—"}
        </span>
      </div>
    </div>
  )
}

/* ------------------------------------------------------------------ */
/* Move (defaults to the active workspace; removal needs two signals)  */
/* ------------------------------------------------------------------ */

function MoveDialog({
  service,
  info,
  open,
  busy,
  setBusy,
  announce,
  refresh,
  onOpenChange,
}: {
  service: StorageService
  info: WorkspaceInfo
  open: boolean
  busy: boolean
  setBusy: (busy: boolean) => void
  announce: (message: { text: string; error: boolean }) => void
  refresh: () => Promise<void>
  onOpenChange: (open: boolean) => void
}) {
  const [source, setSource] = useState(info.path)
  const [destination, setDestination] = useState("")
  const [removeSource, setRemoveSource] = useState(false)
  const [confirmed, setConfirmed] = useState(false)
  const [error, setError] = useState<string | null>(null)
  const [receipt, setReceipt] = useState<WorkspaceRelocationReceipt | null>(null)

  // The source reseeds from the active workspace on each opening
  // (render-adjust; reseeding while closed must not clobber in-progress
  // edits).
  const [prevOpen, setPrevOpen] = useState(false)
  if (prevOpen !== open) {
    setPrevOpen(open)
    if (open) {
      setSource(info.path)
      setDestination("")
      setRemoveSource(false)
      setConfirmed(false)
      setError(null)
      setReceipt(null)
    }
  }

  const effectiveSource = source.trim().length > 0 ? source.trim() : info.path

  async function submit() {
    const destinationPath = destination.trim()
    if (destinationPath.length === 0) return
    setBusy(true)
    try {
      const result = await service.workspaceMove({
        // The visible source input defaults to the active workspace, so the
        // engine always receives the path the user sees — never an implied
        // empty value. The engine still resolves an omitted source itself.
        source: effectiveSource,
        destination: destinationPath,
        removeSource,
        confirmed,
      })
      // Success replaces the form: the receipt states where the data
      // went, whether it verified, and what happened to the source.
      // The active workspace still points at the source after a move —
      // only an explicit Switch changes it — so no global relock runs;
      // the section just reloads the workspace list and details.
      setReceipt(result)
      setError(null)
      await refresh()
      announce({
        text: result.sourceRemoved
          ? `Moved the workspace from ${result.source} to ${result.destination} (${result.files} files, verified); the original was removed.`
          : `Copied the workspace from ${result.source} to ${result.destination} (${result.files} files, verified); the original is still at ${result.source}.`,
        error: false,
      })
    } catch (error) {
      // Recoverable: stay open with source and destination intact (e.g.
      // destination already exists, or removal asked without confirmation)
      // so the user can fix and retry without retyping.
      setError(errorMessage(error))
    } finally {
      setBusy(false)
    }
  }

  return (
    <Dialog
      open={open}
      onOpenChange={(next) => {
        if (!busy) onOpenChange(next)
      }}
    >
      <DialogContent>
        <DialogHeader>
          <DialogTitle>Move the active workspace?</DialogTitle>
          <DialogDescription>
            This copies “{info.label}” to a new directory and verifies the copy. The
            destination must not exist yet; nothing is overwritten. Removing the
            original requires both checkboxes below.
          </DialogDescription>
        </DialogHeader>
        {receipt ? (
          <div className="grid gap-2 text-sm">
            <p className="font-medium">Move complete.</p>
            <MetadataList>
              <MetadataRow label="From" value={<CopyValue value={receipt.source} label="move source" />} mono />
              <MetadataRow label="To" value={<CopyValue value={receipt.destination} label="move destination" />} mono />
              <MetadataRow label="Contents" value={`${receipt.files} files, ${formatBytes(receipt.bytes)}`} />
              <MetadataRow label="Verified" value={receipt.verified ? "yes — copy matches the source" : "no"} />
              <MetadataRow label="Original" value={receipt.sourceRemoved ? "removed after verification" : `kept at ${receipt.source}`} />
            </MetadataList>
          </div>
        ) : (
          <div className="grid gap-3">
            <div className="grid gap-(--spacing-group)">
              <Label htmlFor="workspace-move-source">Source (defaults to the active workspace)</Label>
              <div className="flex gap-2">
                <Input
                  id="workspace-move-source"
                  value={source}
                  onChange={(event) => setSource(event.target.value)}
                  placeholder={info.path}
                  autoFocus
                />
                <Button type="button" variant="outline" onClick={() => void pickDestination(service, setSource, announce)}>
                  Browse
                </Button>
              </div>
            </div>
            <div className="grid gap-(--spacing-group)">
              <Label htmlFor="workspace-move-destination">Destination directory (must not exist)</Label>
              <div className="flex gap-2">
                <Input
                  id="workspace-move-destination"
                  value={destination}
                  onChange={(event) => setDestination(event.target.value)}
                  placeholder="E:\Portable\Trvaru"
                />
                <Button type="button" variant="outline" onClick={() => void pickDestination(service, setDestination, announce)}>
                  Browse
                </Button>
              </div>
            </div>
            <SourceDestinationPreview source={effectiveSource} destination={destination} />
            <div className="grid gap-2">
              <label className="flex cursor-pointer items-center gap-2 text-sm">
                <Checkbox
                  checked={removeSource}
                  onCheckedChange={(value) => setRemoveSource(value === true)}
                />
                Remove the original after the copy verifies
              </label>
              <label className="flex cursor-pointer items-center gap-2 text-sm">
                <Checkbox
                  checked={confirmed}
                  onCheckedChange={(value) => setConfirmed(value === true)}
                />
                I understand the original cannot be recovered after removal
              </label>
            </div>
          </div>
        )}
        {error ? (
          <Alert variant="destructive">
            <AlertTitle>Move failed</AlertTitle>
            <AlertDescription>{error}</AlertDescription>
          </Alert>
        ) : null}
        <DialogFooter>
          {receipt ? (
            <Button type="button" onClick={() => onOpenChange(false)}>
              Done
            </Button>
          ) : (
            <>
              <Button type="button" variant="outline" disabled={busy} onClick={() => onOpenChange(false)}>
                Cancel
              </Button>
              <Button
                type="button"
                disabled={busy || destination.trim().length === 0}
                onClick={() => void submit()}
              >
                {busy ? "Moving…" : removeSource ? "Move and remove original" : "Move workspace"}
              </Button>
            </>
          )}
        </DialogFooter>
      </DialogContent>
    </Dialog>
  )
}

/* ------------------------------------------------------------------ */
/* Migrate (legacy installation in; source stays preserved)            */
/* ------------------------------------------------------------------ */

function MigrateDialog({
  service,
  open,
  busy,
  setBusy,
  announce,
  refresh,
  onWorkspaceChanged,
  onOpenChange,
}: {
  service: StorageService
  open: boolean
  busy: boolean
  setBusy: (busy: boolean) => void
  announce: (message: { text: string; error: boolean }) => void
  refresh: () => Promise<void>
  onWorkspaceChanged?: () => void
  onOpenChange: (open: boolean) => void
}) {
  const [from, setFrom] = useState("")
  const [path, setPath] = useState("")
  const [recoveryPath, setRecoveryPath] = useState("")
  const [openAfter, setOpenAfter] = useState(false)
  const [error, setError] = useState<string | null>(null)
  const [receipt, setReceipt] = useState<WorkspaceMigrationReceipt | null>(null)

  // Fresh paths on each opening (render-adjust; reseeding while closed
  // must not clobber in-progress edits).
  const [prevMigrateOpen, setPrevMigrateOpen] = useState(false)
  if (prevMigrateOpen !== open) {
    setPrevMigrateOpen(open)
    if (open) {
      setFrom("")
      setPath("")
      setRecoveryPath("")
      setOpenAfter(false)
      setError(null)
      setReceipt(null)
    }
  }

  async function submit() {
    const workspacePath = path.trim()
    if (workspacePath.length === 0) return
    setBusy(true)
    try {
      const result = await service.workspaceMigrate({
        legacyConfigDir: from.trim().length > 0 ? from.trim() : null,
        workspacePath,
        recoveryPath: recoveryPath.trim().length > 0 ? recoveryPath.trim() : null,
        openAfter,
      })
      // Success replaces the form: the receipt states what was copied,
      // that the source was preserved, and whether it became active.
      setReceipt(result)
      setError(null)
      await refresh()
      if (result.opened) onWorkspaceChanged?.()
      announce({
        text: result.alreadyMigrated
          ? `“${result.workspaceId}” was already migrated at ${result.path}; the legacy installation at ${result.backupPath} is preserved.`
          : `Migrated ${result.vaults} vault(s) into “${result.workspaceId}” at ${result.path}; the legacy installation is preserved.`,
        error: false,
      })
    } catch (error) {
      // Recoverable: stay open with all paths intact so the user can fix
      // and retry without retyping.
      setError(errorMessage(error))
    } finally {
      setBusy(false)
    }
  }

  return (
    <Dialog
      open={open}
      onOpenChange={(next) => {
        if (!busy) onOpenChange(next)
      }}
    >
      <DialogContent>
        <DialogHeader>
          <DialogTitle>Migrate a legacy installation</DialogTitle>
          <DialogDescription>
            This copies a legacy installation into a new workspace directory without
            changing its encryption or identity. The legacy source is preserved; this
            never deletes it.
          </DialogDescription>
        </DialogHeader>
        {receipt ? (
          <div className="grid gap-2 text-sm">
            <p className="font-medium">
              {receipt.alreadyMigrated ? "Already migrated." : "Migration complete."}
            </p>
            <MetadataList>
              <MetadataRow label="New workspace" value={<CopyValue value={receipt.path} label="migrated workspace location" />} mono />
              <MetadataRow label="Workspace" value={receipt.workspaceId} mono />
              <MetadataRow label="Profile" value={receipt.profileId} mono />
              <MetadataRow
                label="Copied"
                value={`${receipt.vaults} vault(s)${receipt.keyCopied ? ", owner key" : ""}${receipt.anchorCopied ? ", revision anchor" : ""}${receipt.recoveryCopied ? ", recovery kit" : ""}`}
              />
              <MetadataRow label="Legacy source" value="preserved — nothing was deleted" />
              <MetadataRow label="Active workspace" value={receipt.opened ? "now the migrated workspace" : "unchanged"} />
            </MetadataList>
          </div>
        ) : (
          <div className="grid gap-3">
            <div className="grid gap-(--spacing-group)">
              <Label htmlFor="workspace-migrate-from">Legacy installation (defaults to this machine's config directory)</Label>
              <div className="flex gap-2">
                <Input
                  id="workspace-migrate-from"
                  value={from}
                  onChange={(event) => setFrom(event.target.value)}
                  placeholder="Leave empty for the platform default"
                  autoFocus
                />
                <Button type="button" variant="outline" onClick={() => void pickDestination(service, setFrom, announce)}>
                  Browse
                </Button>
              </div>
            </div>
            <div className="grid gap-(--spacing-group)">
              <Label htmlFor="workspace-migrate-path">New workspace directory</Label>
              <div className="flex gap-2">
                <Input
                  id="workspace-migrate-path"
                  value={path}
                  onChange={(event) => setPath(event.target.value)}
                  placeholder="D:\Portable\Trvaru"
                />
                <Button type="button" variant="outline" onClick={() => void pickDestination(service, setPath, announce)}>
                  Browse
                </Button>
              </div>
            </div>
            <SourceDestinationPreview source={from || "(platform config directory)"} destination={path} />
            <div className="grid gap-(--spacing-group)">
              <Label htmlFor="workspace-migrate-recovery">Recovery kit (optional)</Label>
              <Input
                id="workspace-migrate-recovery"
                value={recoveryPath}
                onChange={(event) => setRecoveryPath(event.target.value)}
                placeholder="Leave empty to migrate without one"
              />
            </div>
            <label className="flex cursor-pointer items-center gap-2 text-sm">
              <Checkbox
                checked={openAfter}
                onCheckedChange={(value) => setOpenAfter(value === true)}
              />
              Open and activate the migrated workspace
            </label>
          </div>
        )}
        {error ? (
          <Alert variant="destructive">
            <AlertTitle>Migration failed</AlertTitle>
            <AlertDescription>{error}</AlertDescription>
          </Alert>
        ) : null}
        <DialogFooter>
          {receipt ? (
            <Button type="button" onClick={() => onOpenChange(false)}>
              Done
            </Button>
          ) : (
            <>
              <Button type="button" variant="outline" disabled={busy} onClick={() => onOpenChange(false)}>
                Cancel
              </Button>
              <Button
                type="button"
                disabled={busy || path.trim().length === 0}
                onClick={() => void submit()}
              >
                {busy ? "Migrating…" : "Migrate installation"}
              </Button>
            </>
          )}
        </DialogFooter>
      </DialogContent>
    </Dialog>
  )
}

/* ------------------------------------------------------------------ */
/* Open (source only; becomes active on success, dialog reports it)    */
/* ------------------------------------------------------------------ */

function OpenWorkspaceDialog({
  open,
  busy,
  path,
  keyPath,
  error,
  onPathChange,
  onKeyPathChange,
  onPassphraseChange,
  onBrowse,
  onOpenChange,
  onSubmit,
}: {
  open: boolean
  busy: boolean
  path: string
  keyPath: string
  error: string | null
  onPathChange: (path: string) => void
  onKeyPathChange: (path: string) => void
  onPassphraseChange: (passphrase: string) => void
  onBrowse: () => void
  onOpenChange: (open: boolean) => void
  onSubmit: () => void
}) {
  return (
    <Dialog
      open={open}
      onOpenChange={(next) => {
        if (!busy) onOpenChange(next)
      }}
    >
      <DialogContent>
        <DialogHeader>
          <DialogTitle>Open existing workspace</DialogTitle>
          <DialogDescription>
            Select a workspace directory or one restored from an archive.
            Trvaru discovers its files and owner key automatically. The opened
            workspace becomes the active workspace on this machine.
          </DialogDescription>
        </DialogHeader>
        <form
          className="grid gap-3"
          onSubmit={(event) => {
            event.preventDefault()
            onSubmit()
          }}
        >
          <div className="grid gap-(--spacing-group)">
            <Label htmlFor="workspace-path">Workspace directory</Label>
            <div className="flex gap-2">
              <Input
                id="workspace-path"
                value={path}
                onChange={(event) => onPathChange(event.target.value)}
                placeholder="D:\Personal\Trvaru"
                autoFocus
              />
              <Button type="button" variant="outline" onClick={onBrowse}>
                Browse
              </Button>
            </div>
          </div>
          <div className="grid gap-(--spacing-group)">
            <Label htmlFor="workspace-key">Owner key file (optional)</Label>
            <Input
              id="workspace-key"
              value={keyPath}
              onChange={(event) => onKeyPathChange(event.target.value)}
              placeholder="Leave empty to discover automatically"
            />
          </div>
          <div className="grid gap-(--spacing-group)">
            <Label htmlFor="workspace-passphrase">Owner key passphrase (optional)</Label>
            <Input
              id="workspace-passphrase"
              type="password"
              onChange={(event) => onPassphraseChange(event.target.value)}
              placeholder="Enter to authenticate immediately"
            />
          </div>
          {error ? (
            <Alert variant="destructive">
              <AlertTitle>Open failed</AlertTitle>
              <AlertDescription>{error}</AlertDescription>
            </Alert>
          ) : null}
          <DialogFooter>
            <Button
              type="button"
              variant="outline"
              disabled={busy}
              onClick={() => onOpenChange(false)}
            >
              Cancel
            </Button>
            <Button type="submit" disabled={busy || path.trim().length === 0}>
              {busy ? "Opening…" : "Open workspace"}
            </Button>
          </DialogFooter>
        </form>
      </DialogContent>
    </Dialog>
  )
}

