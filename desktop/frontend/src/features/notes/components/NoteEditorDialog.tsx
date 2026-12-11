import { useRef, useState } from "react"

import { Alert, AlertDescription } from "@/components/ui/alert"
import {
  AlertDialog,
  AlertDialogAction,
  AlertDialogCancel,
  AlertDialogContent,
  AlertDialogDescription,
  AlertDialogFooter,
  AlertDialogHeader,
  AlertDialogTitle,
} from "@/components/ui/alert-dialog"
import { Button } from "@/components/ui/button"
import {
  Dialog,
  DialogContent,
  DialogDescription,
  DialogHeader,
  DialogTitle,
} from "@/components/ui/dialog"
import type { NoteMetadata, NoteService } from "../contracts"
import { NoteEditorPane, type NoteEditorPaneHandle } from "./NoteEditorPane"

/**
 * Modal wrapper around the shared editor pane (used for credential-attached
 * notes). All editing, save-state, and downgrade logic lives in
 * `NoteEditorPane`; this wrapper only owns the dialog lifecycle and the
 * dirty-discard confirmation.
 */
export function NoteEditorDialog({
  open,
  service,
  existing,
  initialContent,
  credential,
  onClose,
  onSaved,
}: {
  open: boolean
  service: NoteService
  existing?: NoteMetadata | null
  initialContent?: string
  credential?: { id: string } | { name: string }
  onClose(): void
  onSaved(): void
}) {
  const paneRef = useRef<NoteEditorPaneHandle | null>(null)
  const [dirty, setDirty] = useState(false)
  const [confirmDiscard, setConfirmDiscard] = useState(false)
  const [saving, setSaving] = useState(false)
  const [saveError, setSaveError] = useState<string | null>(null)
  // Guards against overlapping saves before React commits `saving`: a second
  // write with the same expected revision would make the first one conflict.
  const savingRef = useRef(false)

  function requestClose() {
    if (dirty) {
      setSaveError(null)
      setConfirmDiscard(true)
    } else {
      onClose()
    }
  }

  async function saveAndClose() {
    if (savingRef.current) return
    savingRef.current = true
    setSaving(true)
    setSaveError(null)
    try {
      if (await paneRef.current?.save()) {
        setConfirmDiscard(false)
        return
      }
      setSaveError(paneRef.current?.saveError() ?? "The note could not be saved.")
    } catch (cause) {
      setSaveError(cause instanceof Error ? cause.message : "The note could not be saved.")
    } finally {
      savingRef.current = false
      setSaving(false)
    }
  }

  return (
    <>
      <Dialog
        open={open}
        onOpenChange={(next) => {
          if (!next) requestClose()
        }}
      >
        <DialogContent
          size="full"
          framed
          className="w-[min(1100px,calc(100vw-2rem))]"
        >
          <DialogHeader>
            <DialogTitle>{existing ? "Edit note" : "New note"}</DialogTitle>
            <DialogDescription>
              {credential
                ? "Attached to this credential. Folder and tags come from the credential."
                : "Stored encrypted in the vault."}
            </DialogDescription>
          </DialogHeader>
          {open ? (
            <NoteEditorPane
              key={existing ? `${existing.id}:${existing.revision}` : "new"}
              ref={paneRef}
              service={service}
              existing={existing ?? null}
              initialContent={initialContent ?? ""}
              credential={credential}
              onDirtyChange={setDirty}
              onDiscard={requestClose}
              onSaved={() => {
                setDirty(false)
                onSaved()
                onClose()
              }}
            />
          ) : null}
        </DialogContent>
      </Dialog>
      <AlertDialog
        open={confirmDiscard}
        onOpenChange={(next) => {
          // Keep the confirmation (and any failure message) on screen while a
          // save is in flight so the operator always sees the outcome.
          if (!next && savingRef.current) return
          setConfirmDiscard(next)
          if (!next) setSaveError(null)
        }}
      >
        <AlertDialogContent>
          <AlertDialogHeader>
            <AlertDialogTitle>Discard unsaved changes?</AlertDialogTitle>
            <AlertDialogDescription>
              This note draft stays in memory only. Closing now discards it permanently.
            </AlertDialogDescription>
          </AlertDialogHeader>
          {saveError ? (
            <Alert variant="destructive">
              <AlertDescription>{saveError}</AlertDescription>
            </Alert>
          ) : null}
          <AlertDialogFooter>
            <AlertDialogCancel disabled={saving}>Keep editing</AlertDialogCancel>
            <div className="flex gap-2">
              <Button
                variant="outline"
                disabled={saving}
                aria-busy={saving}
                onClick={() => void saveAndClose()}
              >
                {saving ? "Saving…" : "Save and close"}
              </Button>
              <AlertDialogAction
                disabled={saving}
                onClick={() => {
                  setConfirmDiscard(false)
                  setDirty(false)
                  setSaveError(null)
                  onClose()
                }}
              >
                Discard draft
              </AlertDialogAction>
            </div>
          </AlertDialogFooter>
        </AlertDialogContent>
      </AlertDialog>
    </>
  )
}
