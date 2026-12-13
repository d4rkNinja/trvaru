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

const wrapValue = "min-w-0 font-mono text-xs whitespace-pre-wrap wrap-anywhere"

function Row({
  label,
  value,
  block = false,
}: {
  label: string
  value: string
  /** Stack the value under its label so long commands and paths stay readable. */
  block?: boolean
}) {
  if (block) {
    return (
      <div className="border-b py-1.5 last:border-0">
        <dt className="text-xs text-muted-foreground">{label}</dt>
        <dd className={`mt-1 ${wrapValue}`}>{value}</dd>
      </div>
    )
  }
  return (
    <div className="flex min-w-0 items-baseline justify-between gap-3 border-b py-1.5 last:border-0">
      <dt className="shrink-0 text-xs text-muted-foreground">{label}</dt>
      <dd className={`text-right ${wrapValue}`}>{value}</dd>
    </div>
  )
}

/**
 * Contextual review before delivering environment values to a child process.
 * This is a human confirmation step, not an authorization decision: Rust
 * still evaluates authentication, policy, grants, and approval requirements.
 */
export function ExecutionReviewDialog({
  open,
  onOpenChange,
  project,
  environments,
  command,
  workingDirectory,
  variableCount,
  onConfirm,
}: {
  open: boolean
  onOpenChange: (open: boolean) => void
  project: string
  environments: string[]
  command: string
  /** Engine-resolved canonical directory from preflight, when available. */
  workingDirectory?: string
  /** Engine-authorized variable count from preflight, when available. */
  variableCount?: number
  onConfirm: () => void
}) {
  return (
    <AlertDialog open={open} onOpenChange={onOpenChange}>
      <AlertDialogContent
        className="flex max-h-[calc(100dvh-2rem)] flex-col overflow-x-clip overflow-y-hidden data-[size=default]:sm:max-w-lg"
        data-testid="execution-review-content"
      >
        <AlertDialogHeader className="shrink-0">
          <AlertDialogTitle>Confirm environment execution</AlertDialogTitle>
          <AlertDialogDescription>
            This operation will deliver authorized environment variables to the selected process.
          </AlertDialogDescription>
        </AlertDialogHeader>
        <div
          className="-mx-4 min-h-0 flex-1 overflow-x-clip overflow-y-auto px-4"
          data-testid="execution-review-body"
        >
          <dl className="divide-y border-y py-1">
            <Row label="Project" value={project} />
            <Row label="Environments" value={environments.join(", ") || "none"} />
            <Row label="Command" value={command} block />
            {workingDirectory ? <Row label="Working directory" value={workingDirectory} block /> : null}
            {variableCount !== undefined ? (
              <Row label="Variables authorized" value={String(variableCount)} />
            ) : null}
          </dl>
          <p className="mt-3 text-xs text-muted-foreground">
            The Rust engine evaluates authentication, policy, grants, and any required approval. This dialog does
            not authorize anything by itself, and no secret value is shown here.
          </p>
        </div>
        <AlertDialogFooter className="shrink-0">
          <AlertDialogCancel>Cancel</AlertDialogCancel>
          <AlertDialogAction onClick={onConfirm}>Confirm &amp; Run</AlertDialogAction>
        </AlertDialogFooter>
      </AlertDialogContent>
    </AlertDialog>
  )
}
