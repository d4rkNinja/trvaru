import { useState } from "react"

import { Alert, AlertDescription } from "@/components/ui/alert"
import { Button } from "@/components/ui/button"
import {
  Dialog,
  DialogContent,
  DialogDescription,
  DialogFooter,
  DialogHeader,
  DialogTitle,
} from "@/components/ui/dialog"
import { Label } from "@/components/ui/label"
import type { CredentialSummary } from "@/features/credentials/contracts"
import type { OrganizationService } from "../contracts"
import {
  describeTagMutationOutcome,
  moveCredentialsToFolder,
  mutateTagsOnCredentials,
  type TagMutationOutcome,
} from "../operations"
import { FolderPicker } from "./FolderPicker"
import { TagPicker } from "./TagPicker"

export type CredentialOrganizeKind = "move" | "add-tags" | "remove-tags"

export interface CredentialOrganizeRequest {
  kind: CredentialOrganizeKind
  items: CredentialSummary[]
}

/**
 * The single move/tag organization dialog for credentials, hoisted to the
 * screen so the bulk-action bar and row context menus invoke the same
 * operation flow. Credential movement is one atomic engine operation; tag
 * assignment loops per credential because the engine exposes per-credential
 * association mutation. A partial tag result stays visible, refreshes the
 * credentials that did change, and retries only the ones that failed so an
 * already-mutated credential is never re-sent with a stale revision.
 */
export function CredentialOrganizeDialog({
  request,
  service,
  onClose,
  onCompleted,
}: {
  request: CredentialOrganizeRequest | null
  service: OrganizationService
  onClose(): void
  onCompleted(items: CredentialSummary[]): void
}) {
  const [folder, setFolder] = useState("")
  const [tags, setTags] = useState<string[]>([])
  const [busy, setBusy] = useState(false)
  const [error, setError] = useState<string | null>(null)
  const [tagOutcome, setTagOutcome] = useState<TagMutationOutcome | null>(null)
  const [completedTagIds, setCompletedTagIds] = useState<ReadonlySet<string>>(new Set())

  // Reset adjusts during render when the request changes (sentinel null:
  // a dialog mounted already-open still starts from a clean form).
  const [prevRequest, setPrevRequest] = useState<CredentialOrganizeRequest | null>(null)
  if (prevRequest !== request) {
    setPrevRequest(request)
    if (request) {
      setFolder("")
      setTags([])
      setError(null)
      setTagOutcome(null)
      setCompletedTagIds(new Set())
    }
  }

  async function runMove() {
    if (!request || busy) return
    setBusy(true)
    setError(null)
    try {
      await moveCredentialsToFolder(service, request.items, folder || undefined)
      const items = request.items
      onClose()
      onCompleted(items)
    } catch (cause) {
      setError(cause instanceof Error ? cause.message : "The operation failed.")
    } finally {
      setBusy(false)
    }
  }

  async function runTagMutation(assign: boolean) {
    if (!request || busy) return
    // Already-succeeded credentials are excluded: their local revision is
    // stale after the engine mutation, so re-sending them would only produce
    // revision conflicts and could never be a correct retry.
    const pending = request.items.filter((item) => !completedTagIds.has(item.id))
    if (pending.length === 0) {
      onClose()
      return
    }
    setBusy(true)
    setError(null)
    setTagOutcome(null)
    try {
      const outcome = await mutateTagsOnCredentials(service, pending, tags, assign)
      if (outcome.succeeded.length > 0) {
        setCompletedTagIds((current) => {
          const next = new Set(current)
          for (const item of outcome.succeeded) next.add(item.id)
          return next
        })
        // Refresh engine-backed views immediately, even for a partial batch.
        onCompleted(outcome.succeeded)
      }
      if (outcome.failed.length === 0) {
        onClose()
      } else {
        setTagOutcome(outcome)
        setError(describeTagMutationOutcome(outcome))
      }
    } catch (cause) {
      setError(cause instanceof Error ? cause.message : "The operation failed.")
    } finally {
      setBusy(false)
    }
  }

  const items = request?.items ?? []
  const kind = request?.kind ?? null
  const tagButtonLabel =
    tagOutcome && tagOutcome.failed.length > 0
      ? "Retry failed"
      : kind === "add-tags"
        ? "Add tags"
        : "Remove tags"

  return (
    <Dialog open={request !== null} onOpenChange={(next) => { if (!next) onClose() }}>
      <DialogContent>
        <DialogHeader>
          <DialogTitle>
            {kind === "move" ? "Move credentials" : kind === "add-tags" ? "Add tags" : "Remove tags"}
          </DialogTitle>
          <DialogDescription>
            {kind === "move"
              ? `Move ${items.length} credential${items.length === 1 ? "" : "s"} into the chosen folder as one atomic operation. Movement never changes credential identities.`
              : `${kind === "add-tags" ? "Assign" : "Remove"} the chosen tags ${kind === "add-tags" ? "on" : "from"} ${items.length} credential${items.length === 1 ? "" : "s"}. Tags are organizational only.`}
          </DialogDescription>
        </DialogHeader>
        {kind === "move" ? (
          <div className="grid gap-(--spacing-group)">
            <Label htmlFor="organize-move-folder">Destination folder</Label>
            <FolderPicker id="organize-move-folder" service={service} value={folder} allowCreate onChange={setFolder} />
          </div>
        ) : (
          <div className="grid gap-(--spacing-group)">
            <Label htmlFor="organize-tags">Tags</Label>
            <TagPicker id="organize-tags" service={service} selected={tags} onChange={setTags} />
          </div>
        )}
        {error ? (
          <Alert variant="destructive">
            <AlertDescription>{error}</AlertDescription>
          </Alert>
        ) : null}
        <DialogFooter>
          <Button type="button" variant="outline" onClick={onClose}>Cancel</Button>
          {kind === "move" ? (
            <Button type="button" disabled={busy} onClick={() => void runMove()}>Move</Button>
          ) : (
            <Button
              type="button"
              disabled={busy || tags.length === 0}
              onClick={() => void runTagMutation(kind === "add-tags")}
            >
              {tagButtonLabel}
            </Button>
          )}
        </DialogFooter>
      </DialogContent>
    </Dialog>
  )
}
