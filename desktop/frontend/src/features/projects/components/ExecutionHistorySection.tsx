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

/**
 * Recorded executions for the open project, straight from the engine's
 * usage log. Statuses are evidence, not inference: a record that never
 * reached a terminal state reads as its recorded status, and the full
 * investigation lives in Runtime Activity.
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
      .listExecutions({ projectId, limit: 50 })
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
        <p className="max-w-prose text-sm text-muted-foreground">
          Recorded managed executions for this project. Records that never finished are shown as recorded — absence of a finish time is not proof a process is still running.
        </p>
        <Button type="button" variant="outline" size="sm" onClick={onOpenUsage}>
          Open in Runtime Activity <ArrowRight />
        </Button>
      </div>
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
