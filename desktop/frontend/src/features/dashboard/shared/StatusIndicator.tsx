import type { ReactNode } from "react"

import { liveStateLabel, type LiveState, type StatusTone } from "./status-indicator-data"

import { cn } from "@/lib/utils"

const TONE_CLASS: Record<StatusTone, string> = {
  ok: "bg-status-allowed",
  attention: "bg-status-warning",
  danger: "bg-status-denied",
  neutral: "bg-status-locked",
  info: "bg-status-expired",
}

const TONE_TEXT: Record<StatusTone, string> = {
  ok: "text-status-allowed",
  attention: "text-status-warning",
  danger: "text-status-denied",
  neutral: "text-muted-foreground",
  info: "text-status-expired",
}

/**
 * Compact state marker: a dot plus a word.
 *
 * The label is always rendered, so state never depends on color alone.
 */
export function StatusIndicator({
  tone,
  label,
  detail,
  className,
}: {
  tone: StatusTone
  label: string
  detail?: string
  className?: string
}) {
  return (
    <span className={cn("inline-flex min-w-0 items-center gap-1.5 text-xs", className)}>
      <span aria-hidden="true" className={cn("size-1.5 shrink-0 rounded-full", TONE_CLASS[tone])} />
      <span className={cn("truncate font-medium", TONE_TEXT[tone])}>{label}</span>
      {detail ? <span className="truncate text-muted-foreground">{detail}</span> : null}
    </span>
  )
}

export function LiveStatusIndicator({
  state,
  lastUpdatedAt,
  intervalLabel,
  actions,
  lastLabel = "Last read",
}: {
  state: LiveState
  lastUpdatedAt: string | null
  intervalLabel?: string
  actions?: ReactNode
  /** Names what the timestamp is: a read time or the newest recorded event. */
  lastLabel?: string
}) {
  const meta = liveStateLabel(state)
  return (
    <div className="flex min-w-0 flex-wrap items-center gap-x-3 gap-y-1">
      <StatusIndicator
        tone={meta.tone}
        label={meta.label}
        detail={intervalLabel ? meta.detail + " · " + intervalLabel : meta.detail}
      />
      <span className="text-xs text-muted-foreground tabular-nums">
        {lastUpdatedAt ? lastLabel + " " + lastUpdatedAt : lastLabel + ": none recorded"}
      </span>
      {actions ? <div className="ml-auto flex items-center gap-1">{actions}</div> : null}
    </div>
  )
}
