import { useEffect, useMemo, useRef, useState } from "react"
import { ChevronDown } from "lucide-react"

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
  Collapsible,
  CollapsibleContent,
  CollapsibleTrigger,
} from "@/components/ui/collapsible"
import { DateTimePicker, isIsoDateTimeString } from "@/components/ui/date-time-picker"
import {
  Dialog,
  DialogContent,
  DialogDescription,
  DialogScroll,
  DialogFooter,
  DialogHeader,
  DialogTitle,
} from "@/components/ui/dialog"
import { Input } from "@/components/ui/input"
import {
  Field,
  FieldDescription,
  FieldError,
  FieldGroup,
  FieldLabel,
} from "@/components/ui/field"
import type { CredentialDetails, FieldValueInput } from "../contracts"
import { FIELD_TYPE_LABELS } from "../contracts"
import { CredentialServiceError, type CredentialService } from "../service"
import { createTauriOrganizationService } from "@/features/organization"
import { FolderPicker } from "@/features/organization/components/FolderPicker"
import { TagPicker } from "@/features/organization/components/TagPicker"
import { CredentialFieldRepeater } from "./CredentialFieldRepeater"
import {
  createCredentialFieldDraft,
  type CredentialFieldDraft,
} from "./credential-field-drafts"

/**
 * Expirations are picked with the shared calendar picker, so the stored
 * value is always a well-formed UTC timestamp; the shape check below stays
 * as a safety net for values loaded from storage that the picker cannot
 * represent (Rust remains authoritative).
 */
const CANONICAL_TIMESTAMP_SHAPE = /^\d{4}-\d{2}-\d{2}T\d{2}:\d{2}:\d{2}(\.\d{3})?Z$/

/** Seeds the create form with one required secret field. */
function seededValueField(): CredentialFieldDraft {
  return createCredentialFieldDraft({
    label: "Value",
    fieldType: "secret",
    required: true,
    sensitive: true,
  })
}

/** Seeds edit drafts from stored fields, preserving stable identity. */
function draftsFromExisting(existing: CredentialDetails): CredentialFieldDraft[] {
  return existing.fields
    .slice()
    .sort((a, b) => a.sortOrder - b.sortOrder)
    .map((field) =>
      createCredentialFieldDraft({
        fieldId: field.id,
        key: field.key,
        origin: field.origin,
        label: field.label,
        originalLabel: field.label,
        ...(field.description ? { description: field.description } : {}),
        fieldType: field.fieldType,
        required: field.required,
        repeatable: field.repeatable,
        sensitive: field.sensitive,
        validation: field.validation,
      }),
    )
}

/**
 * Credential editor. Both modes compose the credential from a dynamic field
 * repeater. Creating sends the fields inline; editing sequences the shared
 * engine operations (value/metadata update, relabels, adds, reorder, removes,
 * folder move) threading each receipt's revision forward, then the parent
 * re-reads authoritative details.
 */
export function CredentialEditor({
  open,
  existing,
  vaultId,
  initialFolderId,
  organizationService: organizationServiceProp,
  service,
  onClose,
  onSaved,
  onDirtyChange,
}: {
  open: boolean
  existing: CredentialDetails | null
  vaultId?: string
  /** Stable folder id to preselect when creating. Empty/undefined = vault root. */
  initialFolderId?: string
  organizationService?: import("@/features/organization/contracts").OrganizationService
  service: CredentialService
  onClose: () => void
  onSaved: () => void
  onDirtyChange?: (dirty: boolean) => void
}) {
  const editing = existing !== null
  const [name, setName] = useState("")
  const [description, setDescription] = useState("")
  const localOrganizationService = useMemo(() => createTauriOrganizationService(), [])
  const organizationService = organizationServiceProp ?? localOrganizationService
  const [tags, setTags] = useState<string[]>([])
  const [folder, setFolder] = useState("")
  const [expiresAt, setExpiresAt] = useState("")
  const [rotationDays, setRotationDays] = useState("")
  const [fields, setFields] = useState<CredentialFieldDraft[]>([])
  const [busy, setBusy] = useState(false)
  const [error, setError] = useState<string | null>(null)
  const [nameError, setNameError] = useState<string | null>(null)
  const nameInputRef = useRef<HTMLInputElement | null>(null)
  const [confirmDiscard, setConfirmDiscard] = useState(false)
  const dirty = useRef(false)
  /**
   * Latest authoritative details after a partially committed edit. A retry
   * must target these instead of the stale `existing` prop, or it would
   * address an outdated revision and re-create fields that already exist.
   */
  const authoritative = useRef<CredentialDetails | null>(null)
  /** Whether the running edit already committed at least one mutation. */
  const committed = useRef(false)

  const createFolderId = (initialFolderId ?? "").trim()

  useEffect(() => {
    if (!open) {
      return
    }
    setName(editing ? existing.name : "")
    setDescription(editing ? (existing.description ?? "") : "")
    setTags(editing ? existing.tags : [])
    setFolder(editing ? (existing.folderId ?? "") : createFolderId)
    setExpiresAt(editing ? (existing.expiresAt ?? "") : "")
    setRotationDays(
      editing && existing.rotationIntervalDays !== undefined
        ? String(existing.rotationIntervalDays)
        : "",
    )
    setFields(editing ? draftsFromExisting(existing) : [seededValueField()])
    setError(null)
    setNameError(null)
    dirty.current = false
    authoritative.current = editing ? existing : null
    committed.current = false
    // Folder context is a creation seed captured when the editor opens; it
    // is intentionally not reactive to later selection changes.
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [open, editing, existing])

  // The dirty flag is a ref updated by every draft input; report it after each
  // render so the workspace can guard a mode switch that would unmount this
  // editor and discard plaintext draft state.
  useEffect(() => {
    onDirtyChange?.(open && dirty.current)
  }) // eslint-disable-line react-hooks/exhaustive-deps

  function clearDraftValues() {
    setFields(editing ? [] : [seededValueField()])
  }

  function attemptClose() {
    // While a save is in flight the credential is being mutated step by
    // step; discarding here would hide a sequence that keeps committing
    // changes in the background.
    if (busy) {
      return
    }
    if (dirty.current) {
      setConfirmDiscard(true)
    } else {
      clearDraftValues()
      onClose()
    }
  }

  function markDirty() {
    dirty.current = true
  }

  /**
   * Shows a name problem beside the field and moves focus there, so a long
   * form never hides the reason a submit was refused below the fold.
   */
  function showNameError(message: string) {
    setNameError(message)
    requestAnimationFrame(() => {
      const input = nameInputRef.current
      if (!input) {
        return
      }
      input.scrollIntoView({ block: "center" })
      input.focus()
    })
  }

  /**
   * Convenience-only metadata validation mirroring the authoritative Rust
   * bounds; it never replaces service validation.
   */
  function metadataInputError(): string | null {
    const expiresText = expiresAt.trim()
    if (
      expiresText.length > 0 &&
      !CANONICAL_TIMESTAMP_SHAPE.test(expiresText) &&
      !isIsoDateTimeString(expiresText)
    ) {
      return "Pick an expiration date and time from the calendar."
    }
    const rotationText = rotationDays.trim()
    if (rotationText.length > 0) {
      const parsed = Number(rotationText)
      if (!Number.isInteger(parsed) || parsed < 1 || parsed > 36_500) {
        return "Rotation interval must be a whole number of days between 1 and 36500."
      }
    }
    return null
  }

  /**
   * A partially committed edit leaves storage ahead of the draft. Re-read
   * authoritative details so every field the engine already created is
   * recorded in the draft with its stored identity before the error is
   * surfaced; otherwise a retry would add the same fields again.
   */
  async function reconcilePartialEdit() {
    if (!existing) {
      return
    }
    try {
      const refreshed = await service.get({
        reference: { id: existing.id },
        vaultId: existing.vaultId,
      })
      authoritative.current = refreshed
      setName(refreshed.name)
      setDescription(refreshed.description ?? "")
      setTags(refreshed.tags)
      setFolder(refreshed.folderId ?? "")
      setExpiresAt(refreshed.expiresAt ?? "")
      setRotationDays(
        refreshed.rotationIntervalDays !== undefined
          ? String(refreshed.rotationIntervalDays)
          : "",
      )
      setFields(draftsFromExisting(refreshed))
      dirty.current = false
    } catch {
      // Keep the original failure visible: a failed reload must not mask it.
    }
  }

  async function submit() {
    setBusy(true)
    setError(null)
    setNameError(null)
    committed.current = false
    try {
      const metadataError = metadataInputError()
      if (metadataError !== null) {
        setError(metadataError)
        return
      }
      const saved = editing ? await submitEdit() : await submitCreate()
      if (!saved) {
        return
      }
      dirty.current = false
      setConfirmDiscard(false)
      clearDraftValues()
      onSaved()
      onClose()
    } catch (cause) {
      if (editing && committed.current) {
        await reconcilePartialEdit()
      }
      if (!(await attributeConflictToName(cause))) {
        setError(cause instanceof Error ? cause.message : "Save failed.")
      }
    } finally {
      setBusy(false)
    }
  }

  /**
   * The IPC layer collapses a name collision and a revision conflict into one
   * generic conflict category, so a conflict is re-attributed by asking the
   * engine whether the name is still taken. Best effort only: when the check
   * cannot run the original conflict stays visible, and the engine remains
   * the authority that rejected the write.
   */
  async function attributeConflictToName(cause: unknown): Promise<boolean> {
    if (!(cause instanceof CredentialServiceError) || cause.category !== "conflict") {
      return false
    }
    try {
      const matches = await service.duplicateCheck({
        name,
        vaultId: editing ? existing?.vaultId : vaultId,
      })
      const ownId = editing ? existing?.id : undefined
      if (!matches.some((match) => match.id !== ownId)) {
        return false
      }
    } catch {
      return false
    }
    showNameError("A credential with this exact name already exists in the vault.")
    return true
  }

  async function submitCreate(): Promise<boolean> {
    const customInputs = fields.map((field) => ({
      label: (field.label || FIELD_TYPE_LABELS[field.fieldType]).trim(),
      fieldType: field.fieldType,
      ...(field.description ? { description: field.description } : {}),
      required: field.required,
      repeatable: field.repeatable,
      ...(field.sensitive !== undefined ? { sensitive: field.sensitive } : {}),
      validation: field.validation,
      ...(field.value ? { value: field.value } : {}),
    }))
    const validation = await service.validateDraft({
      name,
      customFields: customInputs,
    })
    const nameIssues = validation.issues.filter((issue) => issue.field === "name")
    if (nameIssues.length > 0) {
      showNameError(nameIssues.map((issue) => issue.message).join(" "))
      const otherIssues = validation.issues.filter((issue) => issue.field !== "name")
      if (otherIssues.length > 0) {
        setError(otherIssues.map((issue) => issue.message).join(" "))
      }
      return false
    }
    if (!validation.valid) {
      setError(
        validation.issues.length > 0
          ? validation.issues.map((issue) => issue.message).join(" ")
          : "The draft is not valid.",
      )
      return false
    }
    const duplicates = await service.duplicateCheck({ name, vaultId })
    if (duplicates.length > 0) {
      showNameError("A credential with this exact name already exists in the vault.")
      return false
    }
    await service.create({
      vaultId,
      name,
      description: description || undefined,
      tags,
      ...(folder ? { folder } : {}),
      ...(expiresAt.trim().length > 0 ? { expiresAt: expiresAt.trim() } : {}),
      ...(rotationDays.trim().length > 0
        ? { rotationIntervalDays: Number(rotationDays.trim()) }
        : {}),
      customFields: customInputs,
    })
    return true
  }

  async function submitEdit(): Promise<boolean> {
    if (!existing) {
      return false
    }
    const target = authoritative.current ?? existing
    let revision = target.revision
    const reference = { id: target.id }

    // Value replacements/clears for surviving fields, keyed by stable key.
    const surviving = fields.filter((field) => field.fieldId !== undefined)
    const survivingKeys = new Set(
      surviving.map((field) => field.key).filter((key): key is string => Boolean(key)),
    )
    const removed = target.fields.filter(
      (field) => !survivingKeys.has(field.key),
    )
    const removedKeys = new Set(removed.map((field) => field.key))
    const fieldUpdates: { key: string; value: { kind: "replace"; value: FieldValueInput } | { kind: "clear" } }[] = []
    for (const field of surviving) {
      if (!field.key || removedKeys.has(field.key)) {
        continue
      }
      if (field.value !== undefined) {
        fieldUpdates.push({ key: field.key, value: { kind: "replace", value: field.value } })
      } else if (field.clearValue) {
        fieldUpdates.push({ key: field.key, value: { kind: "clear" } })
      }
    }

    if (name !== target.name) {
      const duplicates = await service.duplicateCheck({
        name,
        vaultId: target.vaultId,
      })
      if (duplicates.some((match) => match.id !== target.id)) {
        showNameError("A credential with this exact name already exists in the vault.")
        return false
      }
    }

    // Expiration/rotation are non-secret metadata, so the inputs are
    // preloaded: unchanged input means keep, emptying a previously set
    // value means clear, and a changed value means replace.
    const expiresText = expiresAt.trim()
    const existingExpires = target.expiresAt ?? ""
    const expiresUpdate =
      expiresText === existingExpires
        ? undefined
        : expiresText.length === 0
          ? ({ kind: "clear" } as const)
          : ({ kind: "replace", value: expiresText } as const)
    const rotationText = rotationDays.trim()
    const existingRotation = target.rotationIntervalDays
    const rotationUpdate =
      rotationText.length === 0
        ? existingRotation !== undefined
          ? ({ kind: "clear" } as const)
          : undefined
        : Number(rotationText) === existingRotation
          ? undefined
          : ({ kind: "replace", value: Number(rotationText) } as const)
    const tagsChanged =
      tags.length !== target.tags.length ||
      tags.some((tag, index) => tag !== target.tags[index])

    const receipt = await service.update({
      reference,
      vaultId: target.vaultId,
      expectedRevision: revision,
      ...(name !== target.name
        ? { name: { kind: "replace" as const, value: name } }
        : {}),
      ...(description !== (target.description ?? "")
        ? description.trim().length === 0 && target.description !== undefined
          ? { description: { kind: "clear" as const } }
          : { description: { kind: "replace" as const, value: description } }
        : {}),
      ...(tagsChanged ? { tags: { kind: "replace" as const, value: tags } } : {}),
      ...(expiresUpdate ? { expiresAt: expiresUpdate } : {}),
      ...(rotationUpdate ? { rotationIntervalDays: rotationUpdate } : {}),
      fieldUpdates,
    })
    revision = receipt.credentialRevision
    committed.current = true

    // Relabels (custom fields only; template labels are fixed).
    for (const field of surviving) {
      if (field.origin !== "custom" || !field.key) {
        continue
      }
      const nextLabel = field.label.trim()
      if (nextLabel.length === 0 || nextLabel === (field.originalLabel ?? "")) {
        continue
      }
      const relabeled = await service.fieldUpdateLabel({
        reference,
        vaultId: target.vaultId,
        expectedRevision: revision,
        fieldKey: field.key,
        newLabel: nextLabel,
      })
      revision = relabeled.credentialRevision
      committed.current = true
    }

    // Additions. The service generates stable keys; re-read details after
    // each add so reorder/remove steps address real keys.
    const addedKeys: string[] = []
    const knownKeys = new Set(target.fields.map((stored) => stored.key))
    for (const field of fields) {
      if (field.fieldId !== undefined) {
        continue
      }
      const added = await service.fieldAdd({
        reference,
        vaultId: target.vaultId,
        expectedRevision: revision,
        field: {
          label: (field.label || FIELD_TYPE_LABELS[field.fieldType]).trim(),
          fieldType: field.fieldType,
          ...(field.description ? { description: field.description } : {}),
          required: field.required,
          repeatable: field.repeatable,
          ...(field.sensitive !== undefined ? { sensitive: field.sensitive } : {}),
          validation: field.validation,
          ...(field.value ? { value: field.value } : {}),
        },
      })
      committed.current = true
      revision = added.credentialRevision
      const refreshed = await service.get({
        reference,
        vaultId: target.vaultId,
      })
      revision = refreshed.revision
      // Record the engine-assigned identity on the draft immediately: if a
      // later step fails, a retry must not add this field a second time.
      const created = refreshed.fields.find((stored) => !knownKeys.has(stored.key))
      for (const stored of refreshed.fields) {
        knownKeys.add(stored.key)
      }
      if (created) {
        setFields((previous) =>
          previous.map((draft) =>
            draft.draftId === field.draftId
              ? { ...draft, fieldId: created.id, key: created.key }
              : draft,
          ),
        )
      }
      const known = new Set(refreshed.fields.map((stored) => stored.key))
      for (const key of known) {
        if (!survivingKeys.has(key) && !removedKeys.has(key) && !addedKeys.includes(key)) {
          addedKeys.push(key)
        }
      }
    }

    // Reorder to the staged order over the currently active keys.
    const desiredOrder = fields
      .map((field) => field.key)
      .filter((key): key is string => key !== undefined)
    const current = await service.get({ reference, vaultId: target.vaultId })
    revision = current.revision
    const activeKeys = current.fields.map((field) => field.key)
    const orderedKeys = [
      ...desiredOrder.filter((key) => activeKeys.includes(key)),
      ...activeKeys.filter((key) => !desiredOrder.includes(key)),
    ]
    const orderChanged =
      orderedKeys.length !== activeKeys.length ||
      orderedKeys.some((key, index) => key !== activeKeys[index])
    if (orderChanged) {
      const reordered = await service.fieldReorder({
        reference,
        vaultId: target.vaultId,
        expectedRevision: revision,
        orderedKeys,
      })
      revision = reordered.credentialRevision
      committed.current = true
    }

    // Removals (custom fields only; archived by the engine).
    for (const field of removed) {
      if (field.origin !== "custom") {
        continue
      }
      const currentNow = await service.get({ reference, vaultId: target.vaultId })
      revision = currentNow.revision
      const removedReceipt = await service.fieldRemove({
        reference,
        vaultId: target.vaultId,
        expectedRevision: revision,
        fieldKey: field.key,
        confirmed: true,
      })
      revision = removedReceipt.credentialRevision
      committed.current = true
    }

    // Folder move last, via the organization operation (one atomic move).
    const currentFolder = target.folderId ?? ""
    if (folder !== currentFolder) {
      const currentNow = await service.get({ reference, vaultId: target.vaultId })
      await organizationService.credentialMove({
        vaultId: target.vaultId,
        references: [reference],
        ...(folder ? { targetFolder: folder } : {}),
        expectedRevisions: [currentNow.revision],
      })
      committed.current = true
    }
    return true
  }

  return (
    <>
      <Dialog open={open} onOpenChange={(next) => !next && attemptClose()}>
        <DialogContent size="2xl" framed showCloseButton={!busy}>
          <DialogHeader>
            <DialogTitle>{editing ? "Edit credential" : "New credential"}</DialogTitle>
            <DialogDescription>
              {editing
                ? `Editing ${existing.name} (revision ${existing.revision}).`
                : "Name the credential and add its fields."}
            </DialogDescription>
          </DialogHeader>
          <DialogScroll >
            <FieldGroup>
              <Field data-invalid={nameError !== null || undefined}>
                <FieldLabel htmlFor="cred-name">Name</FieldLabel>
                <Input
                  ref={nameInputRef}
                  id="cred-name"
                  value={name}
                  aria-invalid={nameError !== null || undefined}
                  aria-describedby={nameError !== null ? "cred-name-error" : undefined}
                  onChange={(event) => {
                    markDirty()
                    setName(event.target.value)
                    if (nameError !== null) {
                      setNameError(null)
                    }
                  }}
                />
                <FieldError id="cred-name-error">{nameError}</FieldError>
              </Field>
              <Field>
                <FieldLabel htmlFor="cred-description">Description (optional)</FieldLabel>
                <Input
                  id="cred-description"
                  value={description}
                  onChange={(event) => {
                    markDirty()
                    setDescription(event.target.value)
                  }}
                />
              </Field>
              <Field>
                <FieldLabel htmlFor="cred-folder">Folder</FieldLabel>
                <FolderPicker
                  id="cred-folder"
                  service={organizationService}
                  value={folder}
                  allowCreate
                  onChange={(next) => {
                    markDirty()
                    setFolder(next)
                  }}
                />
              </Field>
              <Field>
                <FieldLabel htmlFor="cred-tags">Tags (optional)</FieldLabel>
                <TagPicker
                  id="cred-tags"
                  service={organizationService}
                  selected={tags}
                  onChange={(next) => {
                    markDirty()
                    setTags(next)
                  }}
                />
                <FieldDescription>
                  Tags organize credentials across folders; they never create separate encryption boundaries.
                </FieldDescription>
              </Field>
              <CredentialFieldRepeater
                fields={fields}
                heading={editing ? "Fields" : "Credential fields"}
                onChange={(next) => {
                  markDirty()
                  setFields(next)
                }}
              />
              <Collapsible>
                <CollapsibleTrigger variant="row">
                  <span>Advanced settings</span>
                  <ChevronDown className="size-4" />
                </CollapsibleTrigger>
                <CollapsibleContent>
                  <div className="grid grid-cols-1 gap-(--density-form-gap) pt-2 sm:grid-cols-2">
                    <Field>
                      <FieldLabel htmlFor="cred-expires-at">Expires at (optional)</FieldLabel>
                      <DateTimePicker
                        id="cred-expires-at"
                        value={expiresAt}
                        clearable
                        placeholder="No expiration"
                        ariaLabel="Expires at"
                        onChange={(next) => {
                          markDirty()
                          setExpiresAt(next)
                        }}
                      />
                      <FieldDescription id="cred-expires-at-help">
                        Pick the date and local time it expires; empty means no
                        expiration.
                        {editing && existing.expiresAt
                          ? " Clearing a previously set value removes the expiration."
                          : ""}
                      </FieldDescription>
                    </Field>
                    <Field>
                      <FieldLabel htmlFor="cred-rotation-days">
                        Rotation interval in days (optional)
                      </FieldLabel>
                      <Input
                        id="cred-rotation-days"
                        type="number"
                        min={1}
                        max={36_500}
                        step={1}
                        value={rotationDays}
                        onChange={(event) => {
                          markDirty()
                          setRotationDays(event.target.value)
                        }}
                        placeholder="1–36500"
                        autoComplete="off"
                        aria-describedby="cred-rotation-days-help"
                      />
                      <FieldDescription id="cred-rotation-days-help">
                        How often this credential should be rotated, in whole days
                        (1–36500). This records a rotation reminder/policy only —
                        Trvaru does not rotate the secret automatically. Empty
                        means no rotation interval.
                      </FieldDescription>
                    </Field>
                  </div>
                </CollapsibleContent>
              </Collapsible>
              {error ? (
                <Alert variant="destructive">
                  <AlertDescription>{error}</AlertDescription>
                </Alert>
              ) : null}
            </FieldGroup>
          </DialogScroll>
          <DialogFooter>
            <Button
              type="button"
              variant="outline"
              onClick={attemptClose}
              disabled={busy}
            >
              Cancel
            </Button>
            <Button
              type="button"
              disabled={busy || name.trim().length === 0}
              onClick={() => void submit()}
            >
              {busy ? "Saving…" : editing ? "Save changes" : "Create credential"}
            </Button>
          </DialogFooter>
        </DialogContent>
      </Dialog>
      <AlertDialog open={confirmDiscard} onOpenChange={setConfirmDiscard}>
        <AlertDialogContent>
          <AlertDialogHeader>
            <AlertDialogTitle>Discard unsaved changes?</AlertDialogTitle>
            <AlertDialogDescription>
              Values you typed will be discarded and are not stored anywhere.
            </AlertDialogDescription>
          </AlertDialogHeader>
          <AlertDialogFooter>
            <AlertDialogCancel>Keep editing</AlertDialogCancel>
            <AlertDialogAction
              disabled={busy}
              onClick={() => {
                // A save that already committed mutations owns the
                // credential until it settles; discarding now would leave
                // that sequence running against a closed editor.
                if (busy) {
                  return
                }
                setConfirmDiscard(false)
                dirty.current = false
                clearDraftValues()
                onClose()
              }}
            >
              Discard
            </AlertDialogAction>
          </AlertDialogFooter>
        </AlertDialogContent>
      </AlertDialog>
    </>
  )
}
