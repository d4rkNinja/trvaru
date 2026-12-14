import { useCallback, useEffect, useState } from "react"
import { Archive, FolderOpen, RefreshCw, ShieldCheck } from "lucide-react"

import { Section } from "@/components/layout/section"
import { Button } from "@/components/ui/button"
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
  WorkspaceInfo,
  WorkspaceListEntry,
  WorkspaceVerification,
} from "../contracts"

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
 * Workspace and storage settings: the authoritative portable workspace on
 * this machine, its owner-key status, integrity verification, backup export,
 * and switching between known workspaces. Every action invokes the shared
 * Rust engine through the desktop IPC boundary.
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
  const [openDialog, setOpenDialog] = useState(false)
  const [openPath, setOpenPath] = useState("")
  const [openKeyPath, setOpenKeyPath] = useState("")
  const [openPassphrase, setOpenPassphrase] = useState("")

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
          ? "Workspace verification passed."
          : "Workspace verification failed; review the checks below.",
        error: !report.ok,
      })
    } catch (error) {
      setMessage({ text: errorMessage(error), error: true })
    } finally {
      setBusy(false)
    }
  }

  async function exportWorkspace() {
    if (!info) return
    setBusy(true)
    try {
      const date = new Date().toISOString().slice(0, 10)
      const receipt = await service.workspaceExport({
        workspace: info.path,
        output: `${info.path}/exports/trvaru-workspace-${date}.zip`,
        mode: "encrypted",
      })
      setMessage({
        text: `Workspace exported to ${receipt.path} (${receipt.files} files).`,
        error: false,
      })
    } catch (error) {
      setMessage({ text: errorMessage(error), error: true })
    } finally {
      setBusy(false)
    }
  }

  async function switchTo(entry: WorkspaceListEntry) {
    setBusy(true)
    try {
      await service.workspaceSwitch(entry.workspaceId)
      await refresh()
      onWorkspaceChanged?.()
    } catch (error) {
      setMessage({ text: errorMessage(error), error: true })
    } finally {
      setBusy(false)
    }
  }

  async function pickDirectory() {
    try {
      const picked = await service.pickDirectory()
      if (picked) setOpenPath(picked)
    } catch (error) {
      setMessage({ text: errorMessage(error), error: true })
    }
  }

  async function openWorkspace() {
    const path = openPath.trim()
    if (path.length === 0) return
    setBusy(true)
    try {
      await service.workspaceOpen({
        path,
        keyPath: openKeyPath.trim() || null,
        passphrase: openPassphrase || null,
      })
      setOpenDialog(false)
      setOpenPassphrase("")
      await refresh()
      onWorkspaceChanged?.()
    } catch (error) {
      setMessage({ text: errorMessage(error), error: true })
    } finally {
      setBusy(false)
    }
  }

  const rows: Array<{ label: string; value: string }> = info
    ? [
        { label: "Workspace identifier", value: info.workspaceId },
        { label: "Location", value: info.path },
        { label: "Format version", value: String(info.formatVersion) },
        {
          label: "Owner key",
          value: `${info.ownerKeyStatus}${info.ownerKeyPath ? ` - ${info.ownerKeyPath}` : ""}`,
        },
        { label: "Database", value: info.databaseId ?? "unknown" },
        {
          label: "Database revision",
          value: info.databaseRevision === null || info.databaseRevision === undefined
            ? "unknown"
            : String(info.databaseRevision),
        },
        {
          label: "Vaults",
          value: info.vaultCount === null || info.vaultCount === undefined
            ? "unknown"
            : String(info.vaultCount),
        },
        {
          label: "Workspace size",
          value: `${formatBytes(info.totalBytes)} in ${info.fileCount} files`,
        },
        {
          label: "Storage state",
          value: info.corrupted
            ? "encrypted records need attention"
            : info.storagePresent
              ? "present"
              : "missing",
        },
      ]
    : []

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
          className={`mb-3 text-sm ${message.error ? "text-destructive" : "text-muted-foreground"}`}
        >
          {message.text}
        </p>
      ) : null}

      {info ? (
        <div className="flex min-w-0 flex-col gap-4">
          <dl className="grid gap-x-6 gap-y-3 text-sm @min-[28rem]:grid-cols-2">
            {rows.map((row) => (
              <div key={row.label} className="min-w-0">
                <dt className="text-muted-foreground">{row.label}</dt>
                <dd className="break-words font-medium">{row.value}</dd>
              </div>
            ))}
          </dl>

          <div className="flex flex-wrap gap-2">
            <Button
              type="button"
              variant="outline"
              size="sm"
              onClick={() => void verify()}
              disabled={busy}
            >
              <ShieldCheck aria-hidden="true" /> Verify workspace
            </Button>
            <Button
              type="button"
              variant="outline"
              size="sm"
              onClick={() => void exportWorkspace()}
              disabled={busy}
            >
              <Archive aria-hidden="true" /> Back up workspace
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
                      <p className="truncate text-xs text-muted-foreground">{entry.path}</p>
                    </div>
                    <Button
                      type="button"
                      variant="outline"
                      size="sm"
                      disabled={busy || entry.active || !entry.exists}
                      onClick={() => void switchTo(entry)}
                    >
                      Switch
                    </Button>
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

      <Dialog
        open={openDialog}
        onOpenChange={(next) => {
          if (!busy) setOpenDialog(next)
        }}
      >
        <DialogContent>
          <DialogHeader>
            <DialogTitle>Open existing workspace</DialogTitle>
            <DialogDescription>
              Select a workspace directory or one restored from an archive.
              Trvaru discovers its files and owner key automatically.
            </DialogDescription>
          </DialogHeader>
          <form
            className="grid gap-3"
            onSubmit={(event) => {
              event.preventDefault()
              void openWorkspace()
            }}
          >
            <div className="grid gap-1.5">
              <Label htmlFor="workspace-path">Workspace directory</Label>
              <div className="flex gap-2">
                <Input
                  id="workspace-path"
                  value={openPath}
                  onChange={(event) => setOpenPath(event.target.value)}
                  placeholder="D:\\Personal\\Trvaru"
                  autoFocus
                />
                <Button type="button" variant="outline" onClick={() => void pickDirectory()}>
                  Browse
                </Button>
              </div>
            </div>
            <div className="grid gap-1.5">
              <Label htmlFor="workspace-key">Owner key file (optional)</Label>
              <Input
                id="workspace-key"
                value={openKeyPath}
                onChange={(event) => setOpenKeyPath(event.target.value)}
                placeholder="Leave empty to discover automatically"
              />
            </div>
            <div className="grid gap-1.5">
              <Label htmlFor="workspace-passphrase">Owner key passphrase (optional)</Label>
              <Input
                id="workspace-passphrase"
                type="password"
                value={openPassphrase}
                onChange={(event) => setOpenPassphrase(event.target.value)}
                placeholder="Enter to authenticate immediately"
              />
            </div>
            <DialogFooter>
              <Button
                type="button"
                variant="outline"
                disabled={busy}
                onClick={() => setOpenDialog(false)}
              >
                Cancel
              </Button>
              <Button type="submit" disabled={busy || openPath.trim().length === 0}>
                Open workspace
              </Button>
            </DialogFooter>
          </form>
        </DialogContent>
      </Dialog>
    </Section>
  )
}
