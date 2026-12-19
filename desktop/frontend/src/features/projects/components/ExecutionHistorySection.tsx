import { useEffect, useState } from "react"
import { ArrowRight } from "lucide-react"

import { Alert, AlertDescription } from "@/components/ui/alert"
import { Badge } from "@/components/ui/badge"
import { Button } from "@/components/ui/button"
import { Skeleton } from "@/components/ui/skeleton"
import {
  Table,
  TableBody,
  TableCell,
  TableHead,
  TableHeader,
  TableRow,
} from "@/components/ui/table"
import { executionStatusVariant } from "@/lib/execution-status"
import { formatTimestamp } from "@/lib/format"
import type { ProjectsService, UsageExecution } from "../service"

/** The project tab is a preview; Runtime Activity owns the full history. */
export const EXECUTION_HISTORY_PREVIEW_LIMIT = 50

/**
 * Recorded executions for the open project, straight from the engine's
 * usage log. The section is explicitly capped: older records stay in
 * Runtime Activity under the same project filter. Statuses are evidence,
 * not inference: a record that never reached a terminal state reads as its
 * recorded status.
 */
export function ExecutionHistorySection({
  service,
  projectId,
  onOpenUsage,
}: {
  service: ProjectsService
  projectId: string
  onOpenUsage: () => void
}) {
  const [executions, setExecutions] = useState<UsageExecution[] | null>(null)
  const [error, setError] = useState<string | null>(null)

  // Project changes clear the previous project's rows during render so
  // stale executions never show under the new project header (the fetch
  // effect below owns the async load).
  const [prevKey, setPrevKey] = useState({ service, projectId })
  if (prevKey.service !== service || prevKey.projectId !== projectId) {
    setPrevKey({ service, projectId })
    setExecutions(null)
    setError(null)
  }

  useEffect(() => {
    let cancelled = false
    void service
      .listExecutions({ projectId, limit: EXECUTION_HISTORY_PREVIEW_LIMIT })
      .then((rows) => {
        if (!cancelled) {
          setExecutions(rows)
          setError(null)
        }
      })
      .catch((cause: unknown) => {
        if (!cancelled)
          setError(cause instanceof Error ? cause.message : "Execution history could not be loaded.")
      })
    return () => {
      cancelled = true
    }
  }, [service, projectId])

  return (
    <div className="@container grid gap-3 p-4">
      <div className="flex flex-wrap items-center justify-between gap-2">
        <Badge variant="outline">Latest {EXECUTION_HISTORY_PREVIEW_LIMIT} runs</Badge>
        <Button type="button" variant="outline" size="sm" onClick={onOpenUsage}>
          Open full history in Runtime Activity <ArrowRight />
        </Button>
      </div>
      <p className="max-w-prose text-sm text-muted-foreground">
        The {EXECUTION_HISTORY_PREVIEW_LIMIT} most recent recorded managed executions for this project. Runtime Activity keeps the full history with this project filter applied; widen its date range to include older runs. Records that never finished are shown as recorded — absence of a finish time is not proof a process is still running.
      </p>
      {error ? (
        <Alert variant="destructive">
          <AlertDescription>{error}</AlertDescription>
        </Alert>
      ) : null}
      {executions === null && !error ? (
        <div className="grid gap-2" aria-busy="true">
          <Skeleton className="h-8 w-full" />
          <Skeleton className="h-8 w-full" />
          <Skeleton className="h-8 w-2/3" />
        </div>
      ) : executions && executions.length === 0 ? (
        <p className="text-sm text-muted-foreground">
          No executions recorded for this project yet.
        </p>
      ) : (
        <Table wide>
          <TableHeader>
            <TableRow>
              <TableHead>Status</TableHead>
              <TableHead>Executable</TableHead>
              <TableHead className="hidden @min-[40rem]:table-cell">Environments</TableHead>
              <TableHead>Started</TableHead>
              <TableHead className="hidden text-right @min-[36rem]:table-cell">Duration</TableHead>
              <TableHead className="text-right">Exit</TableHead>
            </TableRow>
          </TableHeader>
          <TableBody>
            {(executions ?? []).map((execution) => (
              <TableRow key={execution.id}>
                <TableCell>
                  <Badge variant={executionStatusVariant(execution.status)}>{execution.status}</Badge>
                </TableCell>
                <TableCell family="mono" className="max-w-48">
                  <span className="block truncate" title={execution.executable}>{execution.executable}</span>
                </TableCell>
                <TableCell className="hidden max-w-40 @min-[40rem]:table-cell">
                  <span className="block truncate" title={execution.environmentNames.join(", ")}>
                    {execution.environmentNames.join(", ")}
                  </span>
                </TableCell>
                <TableCell className="whitespace-nowrap">
                  {formatTimestamp(execution.requestedAt)}
                </TableCell>
                <TableCell numeric className="hidden text-right whitespace-nowrap @min-[36rem]:table-cell">
                  {execution.durationMs !== undefined ? `${execution.durationMs} ms` : "—"}
                </TableCell>
                <TableCell numeric className="text-right">{execution.exitCode ?? "—"}</TableCell>
              </TableRow>
            ))}
          </TableBody>
        </Table>
      )}
    </div>
  )
}
