import { useState, type ReactNode } from "react"

import { CopyValue } from "@/components/ui/copy-value"
import { Badge } from "@/components/ui/badge"
import { Collapsible, CollapsibleContent, CollapsibleTrigger } from "@/components/ui/collapsible"

/**
 * Shared detail-view layout: header, main + secondary columns, full-width
 * bottom panel. Used by the credential detail pane and the project
 * overview/environment detail so both read the same way.
 *
 * - Exactly one header per detail: the item name, one type/status line,
 *   and the primary action. Never a second title inside a card.
 * - Main column (~2/3): what the reader opened the view to read or edit.
 * - Secondary column (~1/3): useful metadata only. Full ids and paths
 *   live under Technical details unless the task needs them.
 * - Bottom panel spans both columns: activity or history when available,
 *   and nothing at all when there is none — an empty card is never
 *   rendered to complete the grid.
 * - Narrow widths stack in reading order (main, secondary, bottom) with
 *   no horizontal scrolling and no nested scroll areas.
 */

export function DetailHeader({
  name,
  status,
  badges,
  description,
  actions,
}: {
  /** Item name: app sans, wraps, never truncated. */
  name: ReactNode
  /** One type/status line under the name (template, environment, counts). */
  status?: ReactNode
  /** Small status/context badges beside the name; keep to a few. */
  badges?: ReactNode
  description?: ReactNode
  /** Primary action first, then secondary actions. Never clipped: wraps. */
  actions?: ReactNode
}) {
  return (
    <div className="flex min-w-0 flex-wrap items-start justify-between gap-3">
      <div className="grid min-w-0 flex-1 gap-1">
        <div className="flex min-w-0 flex-wrap items-center gap-2">
          <h2 className="min-w-0 flex-1 break-words text-panel-title font-semibold">
            {name}
          </h2>
          {badges ? (
            <div className="flex shrink-0 flex-wrap items-center gap-1">{badges}</div>
          ) : null}
        </div>
        {status ? (
          <p className="text-xs text-muted-foreground">{status}</p>
        ) : null}
        {description ? (
          <p className="max-w-prose text-sm leading-5 break-words">{description}</p>
        ) : null}
      </div>
      {actions ? (
        <div className="flex shrink-0 flex-wrap items-center gap-2">{actions}</div>
      ) : null}
    </div>
  )
}

/**
 * Two-column detail grid: main content first in DOM order, secondary
 * metadata second, full-width bottom panel last. Below the 40rem container
 * band the columns stack in that same reading order.
 */
export function DetailColumns({
  main,
  secondary,
  bottom,
}: {
  main: ReactNode
  secondary: ReactNode
  bottom?: ReactNode
}) {
  return (
    <div className="grid min-w-0 grid-cols-1 gap-6 @min-[40rem]:grid-cols-[minmax(0,2fr)_minmax(0,1fr)]">
      <div className="grid min-w-0 content-start gap-4">{main}</div>
      <div className="grid min-w-0 content-start gap-4">{secondary}</div>
      {bottom ? (
        <div className="min-w-0 @min-[40rem]:col-span-2">{bottom}</div>
      ) : null}
    </div>
  )
}

/**
 * Section inside a detail column: a small heading plus content. No card,
 * no bordered box — hierarchy comes from the heading and the dividers
 * between sibling rows.
 */
export function DetailBlock({
  title,
  actions,
  children,
}: {
  title: ReactNode
  actions?: ReactNode
  children: ReactNode
}) {
  return (
    <section className="grid min-w-0 content-start gap-2" aria-label={typeof title === "string" ? title : undefined}>
      <div className="flex flex-wrap items-center justify-between gap-2">
        <h3 className="text-sm font-medium">{title}</h3>
        {actions ? (
          <div className="flex shrink-0 flex-wrap items-center gap-1.5">{actions}</div>
        ) : null}
      </div>
      <div className="grid min-w-0 content-start gap-1">{children}</div>
    </section>
  )
}

/**
 * One aligned metadata row: muted label, readable value. Values wrap and
 * long technical values get a copy action; nothing hides behind hover.
 *
 * Copy uses the shared `CopyValue` control, which owns its copied state
 * and screen-reader announcement. The row value always stays visible —
 * copy never replaces or truncates it.
 */
export function DetailMetaRow({
  label,
  children,
  mono = false,
  copyValue,
  copyLabel,
}: {
  label: string
  children: ReactNode
  /** Monospace: paths, ids, commands. Sans everywhere else. */
  mono?: boolean
  /** When set, renders a copy action for the full value beside it. */
  copyValue?: string
  /** Accessible label for the copy action (defaults to the row label). */
  copyLabel?: string
}) {
  if (copyValue !== undefined) {
    return (
      <div className="grid min-w-0 gap-0.5 py-1">
        <dt className="text-xs text-muted-foreground">{label}</dt>
        <dd className="min-w-0">
          <CopyValue value={copyValue} label={copyLabel ?? label} />
        </dd>
      </div>
    )
  }
  return (
    <div className="flex min-w-0 items-baseline justify-between gap-3 py-1">
      <dt className="shrink-0 text-xs text-muted-foreground">{label}</dt>
      <dd
        className={
          mono
            ? "min-w-0 flex-1 text-right font-mono text-xs break-all tabular-nums"
            : "min-w-0 flex-1 text-right text-sm break-words"
        }
      >
        {children}
      </dd>
    </div>
  )
}

/**
 * Technical identifiers: ids, paths, revisions. Disclosed on request,
 * never in the primary view.
 */
export function DetailTechnical({
  children,
  defaultOpen = false,
}: {
  children: ReactNode
  defaultOpen?: boolean
}) {
  const [open, setOpen] = useState(defaultOpen)
  return (
    <Collapsible open={open} onOpenChange={setOpen}>
      <CollapsibleTrigger variant="inline">
        Technical details
      </CollapsibleTrigger>
      <CollapsibleContent>
        <dl className="grid min-w-0 gap-0 divide-y border-t pt-1">{children}</dl>
      </CollapsibleContent>
    </Collapsible>
  )
}

/** Status badge for a detail header: text plus variant, never color-only. */
export function DetailStatusBadge({
  children,
  variant = "secondary",
}: {
  children: ReactNode
  variant?: "secondary" | "outline" | "warning" | "destructive"
}) {
  return <Badge variant={variant}>{children}</Badge>
}
