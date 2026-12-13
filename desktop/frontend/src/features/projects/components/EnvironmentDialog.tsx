import { useState } from "react"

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
  DialogFooter,
  DialogHeader,
  DialogScroll,
  DialogTitle,
} from "@/components/ui/dialog"
import { Field, FieldDescription, FieldGroup, FieldLabel } from "@/components/ui/field"
import { Input } from "@/components/ui/input"
import { Textarea } from "@/components/ui/textarea"
import type { EnvironmentSummary, ProjectsService } from "../service"

export type EnvironmentDialogRequest =
  | { kind: "create"; project?: string }
  | { kind: "rename"; environment: EnvironmentSummary; project?: string }
  | { kind: "clone"; environment: EnvironmentSummary; project?: string }
  | { kind: "remove"; environment: EnvironmentSummary; project?: string }

export function EnvironmentDialog({
  request,
  project,
  service,
  onClose,
  onChanged,
}: {
  request: EnvironmentDialogRequest | null
  project: string
  service: ProjectsService
  onClose: () => void
  onChanged: (selectEnvironment?: string) => void
}) {
  const [name, setName] = useState("")
  const [description, setDescription] = useState("")
  const [workingDirectory, setWorkingDirectory] = useState("")
  const [busy, setBusy] = useState(false)
  const [error, setError] = useState<string | null>(null)
  const [nameError, setNameError] = useState<string | null>(null)

  const environment = request && request.kind !== "create" ? request.environment : null
  // Sidebar-initiated requests carry their own project; the detail pane
  // passes the open project. Either way there is one dialog implementation.
  const targetProject = request?.project ?? project

  // Form resets adjust during render when the request changes (sentinel
  // null: a dialog mounted already-open still seeds its fields).
  const [prevRequest, setPrevRequest] = useState<EnvironmentDialogRequest | null>(null)
  if (prevRequest !== request) {
    setPrevRequest(request)
    if (request) {
      setName(
        request.kind === "create"
          ? ""
          : request.kind === "clone"
            ? `${request.environment.name} copy`
            : request.kind === "rename"
              ? request.environment.name
              : "",
      )
      setDescription(environment?.description ?? "")
      setWorkingDirectory(environment?.workingDirectory ?? "")
      setBusy(false)
      setError(null)
      setNameError(null)
    }
  }

  function validateName(): boolean {
    if (!name.trim()) {
      setNameError("An environment name is required.")
      return false
    }
    setNameError(null)
    return true
  }

  async function submit() {
    if (!request) return
    if (!validateName()) return
    const trimmed = name.trim()
    setBusy(true)
    setError(null)
    try {
      if (request.kind === "create") {
        await service.createEnvironment(targetProject, trimmed, description || undefined, workingDirectory.trim() || undefined)
        onChanged(trimmed)
      } else if (request.kind === "rename") {
        const segment = workingDirectory.trim()
        const originalSegment = request.environment.workingDirectory ?? ""
        await service.updateEnvironment(targetProject, request.environment.name, {
          name: trimmed !== request.environment.name ? trimmed : undefined,
          description,
          ...(segment !== originalSegment
            ? segment
              ? { workingDirectory: segment }
              : { clearWorkingDirectory: true }
            : {}),
        })
        onChanged(trimmed)
      } else if (request.kind === "clone") {
        await service.cloneEnvironment(targetProject, request.environment.name, trimmed)
        onChanged(trimmed)
      }
      onClose()
    } catch (cause) {
      setError(cause instanceof Error ? cause.message : "The environment operation failed.")
    } finally {
      setBusy(false)
    }
  }

  if (!request) return null

  if (request.kind === "remove") {
    return (
      <AlertDialog open onOpenChange={(open) => { if (!open && !busy) onClose() }}>
        <AlertDialogContent>
          <AlertDialogHeader>
            <AlertDialogTitle>Remove environment {request.environment.name}?</AlertDialogTitle>
            <AlertDialogDescription>
              The environment and its variables are deleted from the encrypted vault. The backend refuses this
              when recorded usage still references it. This cannot be undone.
            </AlertDialogDescription>
          </AlertDialogHeader>
          {error ? (
            <Alert variant="destructive">
              <AlertDescription>{error}</AlertDescription>
            </Alert>
          ) : null}
          <AlertDialogFooter>
            <AlertDialogCancel disabled={busy}>Cancel</AlertDialogCancel>
            <AlertDialogAction
              disabled={busy}
              onClick={(event) => {
                event.preventDefault()
                setBusy(true)
                setError(null)
                service
                  .removeEnvironment(targetProject, request.environment.name)
                  .then(() => {
                    onChanged()
                    onClose()
                  })
                  .catch((cause: unknown) => {
                    setError(cause instanceof Error ? cause.message : "The environment could not be removed.")
                  })
                  .finally(() => setBusy(false))
              }}
            >
              {busy ? "Removing…" : "Remove environment"}
            </AlertDialogAction>
          </AlertDialogFooter>
        </AlertDialogContent>
      </AlertDialog>
    )
  }

  const title =
    request.kind === "create"
      ? "New environment"
      : request.kind === "rename"
        ? `Rename ${request.environment.name}`
        : `Clone ${request.environment.name}`

  return (
    <Dialog open onOpenChange={(open) => { if (!open && !busy) onClose() }}>
      <DialogContent size="md" framed>
        <DialogHeader>
          <DialogTitle>{title}</DialogTitle>
          <DialogDescription>
            Environment names are unique per project (case-insensitive). Variables hold only encrypted direct
            values or credential references.
          </DialogDescription>
        </DialogHeader>
        <DialogScroll>
        <FieldGroup>
          <Field>
            <FieldLabel htmlFor="environment-name">Name</FieldLabel>
            <Input
              id="environment-name"
              value={name}
              onChange={(event) => {
                setName(event.target.value)
                if (nameError) setNameError(null)
              }}
              onBlur={validateName}
              aria-invalid={nameError !== null}
              aria-describedby={nameError ? "environment-name-error" : undefined}
              placeholder="production"
              autoComplete="off"
            />
            {nameError ? (
              <p id="environment-name-error" className="text-xs text-destructive">{nameError}</p>
            ) : null}
          </Field>
          {request.kind !== "clone" ? (
            <Field>
              <FieldLabel htmlFor="environment-description">Description (optional)</FieldLabel>
              <Textarea
                id="environment-description"
                rows={2}
                maxLength={1024}
                value={description}
                onChange={(event) => setDescription(event.target.value)}
              />
            </Field>
          ) : null}
          {request.kind !== "clone" ? (
            <Field>
              <FieldLabel htmlFor="environment-working-directory">Working directory segment (optional)</FieldLabel>
              <Input
                id="environment-working-directory"
                value={workingDirectory}
                onChange={(event) => setWorkingDirectory(event.target.value)}
                placeholder="apps/api"
                technical
                autoComplete="off"
                spellCheck={false}
                maxLength={1024}
              />
              <FieldDescription>
                Relative to the project directory on this machine. Runs use the first selected environment that sets one.
              </FieldDescription>
            </Field>
          ) : (
            <FieldDescription>
              Cloning copies variables, including references, never resolved secret values.
            </FieldDescription>
          )}
        </FieldGroup>
        {error ? (
          <Alert variant="destructive" className="mt-3">
            <AlertDescription>{error}</AlertDescription>
          </Alert>
        ) : null}
        </DialogScroll>
        <DialogFooter>
          <Button type="button" variant="outline" disabled={busy} onClick={onClose}>
            Cancel
          </Button>
          <Button type="button" disabled={busy} onClick={() => void submit()}>
            {busy ? "Saving…" : request.kind === "create" ? "Create environment" : request.kind === "clone" ? "Clone" : "Save"}
          </Button>
        </DialogFooter>
      </DialogContent>
    </Dialog>
  )
}
