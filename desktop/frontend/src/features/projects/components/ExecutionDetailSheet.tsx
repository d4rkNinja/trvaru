import { useCallback, useEffect, useRef, useState, type CSSProperties } from "react"
import { ArrowUpRight, RefreshCw, ScrollText } from "lucide-react"

import { DetailItem, DetailList } from "@/components/layout/section"
import { formatTimestamp } from "@/lib/format"
import { Alert, AlertDescription } from "@/components/ui/alert"
import { Badge } from "@/components/ui/badge"
import { Button } from "@/components/ui/button"
import { SegmentedProgress } from "@/components/matrix/matrix"
import { Skeleton } from "@/components/ui/skeleton"
import {
  Sheet,
  SheetBody,
  SheetContent,
  SheetDescription,
  SheetFooter,
  SheetHeader,
  SheetTitle,
} from "@/components/ui/sheet"
import type { ExecutionDetails, ProjectsService } from "../service"
import { executionStatusVariant, recordedOutcomeVariant } from "@/lib/execution-status"

/** Duration for trace spans; exact milliseconds stay visible below a second. */
function formatStageMs(ms: number): string {
  if (ms < 1_000) return ms + " ms"
  const seconds = ms / 1_000
  if (seconds < 60) return seconds.toFixed(1) + " s"
  return Math.floor(seconds / 60) + "m " + Math.round(seconds % 60) + "s"
}

/**
 * Execution detail with the real stored timeline. Every field comes from the
 * typed usage response; no placeholder events or synthetic durations exist.
 */
export function ExecutionDetailSheet({
  executionId,
  service,
  onOpenChange,
  onOpenProject,
}: {
  executionId: string | null
  service: ProjectsService
  onOpenChange: (open: boolean) => void
  /** Navigates to the project that owns this execution. */
  onOpenProject?: (projectName: string) => void
}) {
  const [details, setDetails] = useState<ExecutionDetails | null>(null)
  // Loading starts true for a mounted-open sheet (the mount load is
  // already running); mounted-closed sheets read false via the adjust.
  const [loading, setLoading] = useState(executionId !== null)
  const [tracing, setTracing] = useState(false)
  const [error, setError] = useState<string | null>(null)
  // Only the newest request may publish. A late response for a previously
  // opened execution would otherwise replace the data under the current header.
  const request = useRef(0)

  const load = useCallback(
    async (mode: "detail" | "trace" = "detail") => {
      if (!executionId) return
      const requestId = ++request.current
      setLoading(mode === "detail")
      setTracing(mode === "trace")
      setError(null)
      try {
        const result =
          mode === "trace"
            ? await service.getExecutionTrace(executionId)
            : await service.getExecution(executionId)
        if (requestId !== request.current) return
        setDetails(result)
      } catch (cause) {
        if (requestId === request.current) {
          setError(cause instanceof Error ? cause.message : "The execution could not be loaded.")
        }
      } finally {
        if (requestId === request.current) {
          setLoading(false)
          setTracing(false)
        }
      }
    },
    [executionId, service],
  )

  // Target changes reset the visible state during render (sentinel:
  // mounted-closed is a no-op reset; mounted-open picks up loading from
  // the initializer). The load effect owns request invalidation.
  const [prevExecutionId, setPrevExecutionId] = useState<string | null>(null)
  if (prevExecutionId !== executionId) {
    setPrevExecutionId(executionId)
    setDetails(null)
    setLoading(executionId !== null)
    setTracing(false)
  }

  useEffect(() => {
    if (!executionId) {
      // Closed: invalidate any in-flight load so a late response cannot
      // publish into the next opening (the visible reset already happened
      // during render).
      request.current += 1
      return
    }
    let cancelled = false
    const requestId = ++request.current
    void service
      .getExecution(executionId)
      .then((result) => {
        if (!cancelled && requestId === request.current) setDetails(result)
      })
      .catch((cause: unknown) => {
        if (!cancelled && requestId === request.current)
          setError(cause instanceof Error ? cause.message : "The execution could not be loaded.")
      })
      .finally(() => {
        if (!cancelled && requestId === request.current) {
          setLoading(false)
          setTracing(false)
        }
      })
    return () => {
      cancelled = true
    }
  }, [executionId, service])

  const timeline = details ? details.timeline.slice().sort((left, right) => left.sequence - right.sequence) : []
  const execution = details?.execution
  // Stage spans come from consecutive stored timestamps only. With fewer than
  // two timestamped events there is no span to derive, so nothing is drawn.
  const traceStages = (() => {
    const dated = timeline
      .map((event) => ({ event, at: Date.parse(event.timestamp) }))
      .filter((entry) => Number.isFinite(entry.at))
    if (dated.length < 2) return []
    const start = dated[0].at
    const span = Math.max(1, dated[dated.length - 1].at - start)
    return dated.map((entry, index) => {
      const from = index === 0 ? 0 : dated[index - 1].at - start
      const to = entry.at - start
      return {
        id: entry.event.id,
        label: entry.event.eventType,
        from,
        to,
        duration: Math.max(0, to - from),
        left: (from / span) * 100,
        width: Math.max(1, ((to - from) / span) * 100),
      }
    })
  })()
  // Diagnostics restate recorded fields; each category requires its field.
  const diagnostics = (() => {
    if (!execution) return []
    const rows: Array<{
      id: string
      tone: "destructive" | "warning" | "muted"
      title: string
      detail: string
      action?: string
    }> = []
    if (execution.status === "denied") {
      rows.push({
        id: "denied",
        tone: "destructive",
        title: "Policy denial",
        detail: "The engine recorded a denied execution. No managed process was launched for it.",
        action: "Review the project's environment bindings and policy, then retry only if the request was legitimate.",
      })
    }
    if (execution.failureClassification) {
      rows.push({
        id: "failure",
        tone: "destructive",
        title: "Engine failure classification",
        detail: execution.failureClassification,
        action: "Open the owning project and compare its environment configuration with the timeline below.",
      })
    }
    if (execution.exitCode !== undefined && execution.exitCode !== 0) {
      rows.push({
        id: "exit",
        tone: "warning",
        title: "Non-zero exit code",
        detail: "The child process exited with " + execution.exitCode + ".",
        action: "Trvaru does not store captured output; inspect the executable and arguments above.",
      })
    }
    if (execution.terminationReason) {
      rows.push({
        id: "termination",
        tone: "warning",
        title: "Termination reason",
        detail: execution.terminationReason,
      })
    }
    if (execution.cleanupOutcome) {
      rows.push({
        id: "cleanup",
        tone: "muted",
        title: "Cleanup outcome",
        detail: execution.cleanupOutcome,
      })
    }
    if (!execution.completedAt) {
      rows.push({
        id: "unfinished",
        tone: "muted",
        title: "No completion timestamp",
        detail: "The record has no terminal completion time. A stored status is not proof the process is alive.",
        action: "Refresh the record. There are no stop or restart controls for stored executions.",
      })
    }
    if (timeline.length === 0) {
      rows.push({
        id: "timeline",
        tone: "muted",
        title: "No timeline events stored",
        detail: "Stage timing cannot be reconstructed for this record.",
      })
    }
    return rows
  })()

  return (
    <Sheet open={executionId !== null} onOpenChange={onOpenChange}>
      <SheetContent side="right" className="w-full sm:max-w-2xl">
        <SheetHeader>
          <SheetTitle icon>
            <ScrollText className="size-4" /> Execution detail
          </SheetTitle>
          <SheetDescription title={executionId ?? undefined} mono clip>{executionId}</SheetDescription>
        </SheetHeader>
        <SheetBody gap="4">
          {loading ? (
            <div className="grid gap-2" aria-busy="true">
              <Skeleton className="h-10 w-full" />
              <Skeleton className="h-20 w-full" />
              <Skeleton className="h-10 w-2/3" />
            </div>
          ) : error ? (
            <Alert variant="destructive">
              <AlertDescription>{error}</AlertDescription>
            </Alert>
          ) : execution ? (
            <>
              <div className="flex flex-wrap items-center gap-(--spacing-group)">
                <Badge variant={executionStatusVariant(execution.status)}>{execution.status}</Badge>
                {execution.exitCode !== undefined ? <span className="text-xs text-muted-foreground">exit {execution.exitCode}</span> : null}
                {execution.durationMs !== undefined ? <span className="text-xs text-muted-foreground tabular-nums">{execution.durationMs} ms</span> : null}
                {execution.failureClassification ? <Badge variant="destructive">{execution.failureClassification}</Badge> : null}
                {execution.terminationReason ? <span className="text-xs text-muted-foreground">terminated: {execution.terminationReason}</span> : null}
                {execution.cleanupOutcome ? <span className="text-xs text-muted-foreground">cleanup: {execution.cleanupOutcome}</span> : null}
              </div>
              <section className="grid gap-2 rounded-surface border p-3">
                <div className="flex flex-wrap items-center justify-between gap-2">
                  <h4 className="text-xs font-medium">Variable delivery</h4>
                  <span className="font-technical text-xs text-muted-foreground">
                    {execution.deliveredVariableCount} of {execution.authorizedVariableCount} authorized
                  </span>
                </div>
                {execution.authorizedVariableCount > 0 ? (
                  <SegmentedProgress
                    filled={Math.round(
                      (execution.deliveredVariableCount / execution.authorizedVariableCount) * 16,
                    )}
                    total={16}
                    label={`${execution.deliveredVariableCount} of ${execution.authorizedVariableCount} authorized variables delivered`}
                  />
                ) : (
                  <p className="text-xs text-muted-foreground">
                    No variables were authorized for this execution.
                  </p>
                )}
              </section>
              <div className="rounded-surface border p-3">
                <DetailList columns={3}>
                  <DetailItem
                    label="Project"
                    value={(
                      <span className="flex min-w-0 items-center gap-1">
                        <span title={execution.projectName} className="truncate">{execution.projectName}</span>
                        {onOpenProject ? (
                          <Button
                            type="button"
                            variant="ghost"
                            size="icon-xs"
                            aria-label={`Open project ${execution.projectName}`}
                            onClick={() => onOpenProject(execution.projectName)}
                          >
                            <ArrowUpRight />
                          </Button>
                        ) : null}
                      </span>
                    )}
                  />
                  <DetailItem label="Environments" value={execution.environmentNames.join(", ") || "—"} />
                  <DetailItem mono label="Executable" value={execution.executable} />
                  <DetailItem mono label="Requested" value={formatTimestamp(execution.requestedAt)} />
                  <DetailItem mono label="Completed" value={formatTimestamp(execution.completedAt)} />
                  <DetailItem mono label="Runner pid" value={execution.runnerProcessId ?? "—"} />
                  <DetailItem mono label="Child pid" value={execution.processId ?? "—"} />
                  <DetailItem mono label="Authorized vars" value={execution.authorizedVariableCount} />
                  <DetailItem mono label="Delivered vars" value={execution.deliveredVariableCount} />
                </DetailList>
              </div>
              <section className="grid gap-1">
                <h4 className="text-xs font-medium">Execution context</h4>
                <div className="rounded-surface border p-3">
                  <DetailList columns={2}>
                    <DetailItem label="Status" value={execution.status} />
                    <DetailItem label="Started" value={execution.startedAt ? formatTimestamp(execution.startedAt) : "—"} />
                    <DetailItem label="Duration" value={execution.durationMs !== undefined ? `${execution.durationMs} ms` : "—"} />
                    <DetailItem label="Exit code" value={execution.exitCode ?? "—"} />
                    <DetailItem mono label="Correlation id" value={execution.correlationId ?? "—"} />
                    <DetailItem mono label="Request source" value={execution.requestSource ?? "—"} />
                    <DetailItem mono label="Profile" value={execution.profileId ?? "—"} />
                    <DetailItem label="Agent" value={execution.agentId ?? "Not recorded"} />
                    <DetailItem
                      label="Run configuration"
                      value={execution.runConfigurationId ? (
                        <span title={execution.runConfigurationId} className="font-mono text-xs">
                          {execution.runConfigurationName ?? execution.runConfigurationId}
                        </span>
                      ) : (
                        "Ad-hoc"
                      )}
                    />
                    <DetailItem label="Conflict strategy" value={execution.conflictStrategy ?? "—"} />
                    <DetailItem
                      label="Overridden variables"
                      value={
                        execution.overriddenVariableCount !== undefined
                          ? `${execution.overriddenVariableCount} overridden`
                          : "—"
                      }
                    />
                    <DetailItem
                      label="Failure classification"
                      value={execution.failureClassification ?? "—"}
                    />
                  </DetailList>
                </div>
                <p className="text-xs text-muted-foreground">
                  The working directory below is the authorized directory recorded for this run.
                  Profile is shown as the recorded correlation identity only when the engine stored
                  one; it is not a credential and grants nothing.
                </p>
              </section>
              <section className="grid gap-1">
                <h4 className="text-xs font-medium">Arguments (exact argv)</h4>
                <pre className="max-h-24 overflow-auto rounded-surface bg-muted p-2 font-mono text-xs break-all whitespace-pre-wrap">
                  {execution.arguments.length === 0 ? "(none)" : execution.arguments.join("\n")}
                </pre>
                <h4 className="text-xs font-medium">Working directory</h4>
                <p title={execution.workingDirectory || undefined} className="truncate font-mono text-xs text-muted-foreground">{execution.workingDirectory || "—"}</p>
              </section>
              <section className="grid gap-1">
                <h4 className="text-xs font-medium">Environment bindings</h4>
                <ul className="grid gap-1 text-xs">
                  {execution.environmentIds.map((id, index) => (
                    <li key={id} className="flex items-center gap-2 rounded-control border px-2 py-1">
                      <span title={id} className="truncate font-mono">{id}</span>
                      <span className="ml-auto shrink-0 text-xs text-muted-foreground tabular-nums">rev {execution.environmentRevisions[index] ?? "?"}</span>
                    </li>
                  ))}
                  {execution.environmentIds.length === 0 ? <li className="text-muted-foreground">No environment bindings recorded.</li> : null}
                </ul>
              </section>
              <section className="grid gap-1">
                <h4 className="text-xs font-medium">Secret injection</h4>
                <p className="text-xs text-muted-foreground">
                  Credential references delivered to this process (identities only — values are
                  never stored or shown).
                </p>
                <ul className="grid gap-1 text-xs">
                  {execution.credentialReferences.map((reference) => (
                    <li key={`${reference.credentialId}-${reference.fieldKey}`} className="flex min-w-0 items-center gap-2 rounded-control border px-2 py-1">
                      <span title={reference.credentialId} className="truncate font-mono">{reference.credentialId}</span>
                      <span className="font-mono text-muted-foreground">{reference.fieldKey}</span>
                      <span className="ml-auto shrink-0 text-xs text-muted-foreground tabular-nums">rev {reference.credentialRevision}</span>
                    </li>
                  ))}
                  {execution.credentialReferences.length === 0 ? <li className="text-muted-foreground">No credential references recorded.</li> : null}
                </ul>
              </section>
              <section className="grid gap-1">
                <h4 className="text-xs font-medium">Policy evaluation</h4>
                <p className="rounded-surface border p-3 text-xs text-muted-foreground">
                  Authorization ran inside the engine before this execution was permitted. A
                  per-decision policy trace is not stored on execution records — the recorded
                  status ({execution.status}) and failure classification are the evidence available.
                  Attempts rejected before a durable execution context exists are not persisted,
                  so their absence here is not proof that nothing was denied.
                </p>
              </section>
              <section className="grid gap-1">
                <h4 className="text-xs font-medium">Failure diagnostics</h4>
                {diagnostics.length === 0 ? (
                  <p className="rounded-control border p-2 text-xs text-muted-foreground">
                    No failure, denial, timeout, termination, or unfinished signal is recorded
                    for this execution.
                  </p>
                ) : (
                  <ul className="grid gap-1">
                    {diagnostics.map((row) => (
                      <li key={row.id} className="grid gap-1 rounded-surface border p-2 text-xs">
                        <div className="flex flex-wrap items-center gap-2">
                          <Badge variant={row.tone === "destructive" ? "destructive" : "outline"}>
                            {row.title}
                          </Badge>
                          <span className="min-w-0 text-muted-foreground">{row.detail}</span>
                        </div>
                        {row.action ? <p>{row.action}</p> : null}
                      </li>
                    ))}
                  </ul>
                )}
              </section>
              <section className="grid gap-1">
                <h4 className="text-xs font-medium">Trace waterfall</h4>
                {traceStages.length === 0 ? (
                  <p className="rounded-control border p-2 text-xs text-muted-foreground">
                    At least two timestamped events are needed to derive stage spans; this record
                    has {timeline.length}.
                  </p>
                ) : (
                  <ol className="grid gap-1">
                    {traceStages.map((stage) => (
                      <li
                        key={stage.id}
                        className="grid grid-cols-[minmax(0,9rem)_minmax(0,1fr)_auto] items-center gap-2 text-xs"
                      >
                        <span className="truncate" title={stage.label}>
                          {stage.label}
                        </span>
                        <span
                          className="relative h-3 overflow-hidden rounded-xs bg-muted"
                          aria-hidden="true"
                        >
                          <span
                            style={{
                              "--trace-left": stage.left + "%",
                              "--trace-width": stage.width + "%",
                            } as CSSProperties}
                            className="absolute top-0 left-(--trace-left) h-full w-(--trace-width) rounded-xs bg-primary/70"
                          />
                        </span>
                        <span className="font-mono text-muted-foreground tabular-nums">
                          {formatStageMs(stage.duration)}
                        </span>
                      </li>
                    ))}
                  </ol>
                )}
                <p className="text-xs text-muted-foreground">
                  Spans are differences between consecutive stored event timestamps. The first
                  event marks the origin, no stage is invented, and a single event has no span.
                </p>
              </section>
              <section className="grid gap-1">
                <h4 className="text-xs font-medium">Process output</h4>
                <p className="rounded-surface border p-3 text-xs text-muted-foreground">
                  Captured stdout and stderr are not retained in this record, so no output can be
                  shown here. The exit code, failure classification, and timeline are the
                  recorded evidence.
                </p>
              </section>
              <section className="grid gap-1">
                <div className="flex items-center justify-between">
                  <h4 className="text-xs font-medium">Timeline ({timeline.length})</h4>
                  <Button type="button" variant="ghost" size="xs" disabled={tracing} onClick={() => void load("trace")}>
                    <RefreshCw className={tracing ? "animate-spin motion-reduce:animate-none" : undefined} /> Reload trace
                  </Button>
                </div>
                {timeline.length === 0 ? (
                  <p className="rounded-control border p-2 text-xs text-muted-foreground">No timeline events stored for this execution.</p>
                ) : (
                  <ol className="grid gap-(--spacing-group)">
                    {timeline.map((event) => (
                      <li key={event.id} className="rounded-surface border p-2 text-xs">
                        <div className="flex flex-wrap items-center gap-(--spacing-group)">
                          <span className="flex size-5 items-center justify-center rounded-full bg-muted font-mono text-xs">
                            {event.sequence}
                          </span>
                          <span className="font-medium">{event.eventType}</span>
                          <Badge variant={recordedOutcomeVariant(event.status)}>{event.status}</Badge>
                          <span className="ml-auto text-xs text-muted-foreground">{formatTimestamp(event.timestamp)}</span>
                        </div>
                        <div className="mt-1 flex flex-wrap gap-x-3 gap-y-(--spacing-group-tight) font-mono text-xs text-muted-foreground">
                          <span>resource: {event.resourceType}</span>
                          {event.resourceId ? <span>id: {event.resourceId}</span> : null}
                          {event.projectId ? <span>project: {event.projectId}</span> : null}
                          {event.environmentId ? <span>env: {event.environmentId}</span> : null}
                          {event.credentialId ? <span>credential: {event.credentialId}</span> : null}
                          {event.agentId ? <span>agent: {event.agentId}</span> : null}
                        </div>
                        {event.metadata !== undefined ? (
                          <pre className="mt-1 max-h-24 overflow-auto rounded-control bg-muted p-(--spacing-group) font-mono text-xs break-all whitespace-pre-wrap">
                            {JSON.stringify(event.metadata, null, 2)}
                          </pre>
                        ) : null}
                      </li>
                    ))}
                  </ol>
                )}
              </section>
            </>
          ) : null}
        </SheetBody>
        <SheetFooter>
          <Button type="button" variant="outline" onClick={() => onOpenChange(false)}>
            Close
          </Button>
        </SheetFooter>
      </SheetContent>
    </Sheet>
  )
}
