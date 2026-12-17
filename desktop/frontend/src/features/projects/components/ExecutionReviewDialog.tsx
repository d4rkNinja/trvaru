import type { ReactNode } from "react"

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
  value: ReactNode
  /** Stack the value under its label so long commands and paths stay readable. */
  block?: boolean
}) {
  if (block) {
    return (
      <div className="border-b py-(--spacing-group) last:border-0">
        <dt className="text-xs text-muted-foreground">{label}</dt>
        <dd className="mt-1 min-w-0">{value}</dd>
      </div>
    )
  }
  return (
    <div className="flex min-w-0 items-baseline justify-between gap-3 border-b py-(--spacing-group) last:border-0">
      <dt className="shrink-0 text-xs text-muted-foreground">{label}</dt>
      <dd className="min-w-0 text-right font-mono text-xs break-words">{value}</dd>
    </div>
  )
}

/**
 * One token per argument, in order. Each argument owns its box, so a value
 * that wraps across lines can never be mistaken for its neighbour; the chip
 * grows to the full available width and wraps inside itself.
 */
function ArgumentTokens({ arguments: args }: { arguments: string[] }) {
  if (args.length === 0) return <span className="text-xs text-muted-foreground">none</span>
  return (
    <ol aria-label="Arguments in execution order" className="flex min-w-0 flex-wrap gap-(--spacing-group)">
      {args.map((argument, index) => (
        <li key={`${index}-${argument}`} className="min-w-0 max-w-full">
          <code className="inline-block max-w-full rounded-control bg-muted px-(--spacing-group) py-(--spacing-group-tight) font-mono text-xs whitespace-pre-wrap wrap-anywhere">
            {argument.length > 0 ? argument : '""'}
          </code>
        </li>
      ))}
    </ol>
  )
}

/** Environment names only, in the order the engine applies them. */
function EnvironmentTokens({ environments }: { environments: string[] }) {
  if (environments.length === 0) return <span className="text-xs text-muted-foreground">none</span>
  return (
    <ol aria-label="Environments in execution order" className="flex min-w-0 flex-wrap items-center gap-(--spacing-group)">
      {environments.map((environment, index) => (
        <li key={`${index}-${environment}`} className="flex min-w-0 items-center gap-(--spacing-group)">
          {index > 0 ? (
            <span aria-hidden="true" className="text-xs text-muted-foreground">
              →
            </span>
          ) : null}
          <code className="min-w-0 rounded-control bg-muted px-(--spacing-group) py-(--spacing-group-tight) font-mono text-xs whitespace-pre-wrap wrap-anywhere">
            {environment}
          </code>
        </li>
      ))}
    </ol>
  )
}

/**
 * Contextual review before delivering environment values to a child process.
 * This is a human confirmation step, not an authorization decision: Rust
 * still evaluates authentication, policy, grants, and approval requirements.
 *
 * It renders exactly what the process will be: executable, argv, working
 * directory, and environment names, plus counts. Resolved variable values are
 * never passed in and must never be rendered here.
 */
export function ExecutionReviewDialog({
  open,
  onOpenChange,
  project,
  environments,
  executable,
  arguments: args,
  workingDirectory,
  variableCount,
  onConfirm,
}: {
  open: boolean
  onOpenChange: (open: boolean) => void
  project: string
  environments: string[]
  executable: string
  arguments: string[]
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
          className="-mx-4 min-h-0 flex-1 overflow-x-clip overflow-y-auto overscroll-contain px-4"
          data-testid="execution-review-body"
        >
          <dl className="divide-y border-y py-1">
            <Row
              label="Executable"
              block
              value={<code className={wrapValue}>{executable || "not resolved"}</code>}
            />
            <Row label="Arguments" block value={<ArgumentTokens arguments={args} />} />
            {workingDirectory ? (
              <Row
                label="Working directory"
                block
                value={<code className={wrapValue}>{workingDirectory}</code>}
              />
            ) : null}
            <Row label="Environments" block value={<EnvironmentTokens environments={environments} />} />
            <Row label="Project" value={project} />
            {variableCount !== undefined ? (
              <Row label="Variables authorized" value={String(variableCount)} />
            ) : null}
          </dl>
          <p className="mt-3 text-xs text-muted-foreground">
            The Rust engine evaluates authentication, policy, grants, and any required approval. This dialog does
            not authorize anything by itself. Variable names and resolved values are never shown here.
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
