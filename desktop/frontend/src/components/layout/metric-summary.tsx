import { ArrowUpRight } from "lucide-react"

import { Sparkline } from "@/components/matrix/sparkline"
import { cn } from "@/lib/utils"

export interface Metric {
  id: string
  label: string
  value: string
  hint?: string
  /** Use compact technical type for timestamps and identifiers rather than display numerals. */
  compact?: boolean
  /** `attention` marks a real unresolved condition, never decoration. */
  tone?: "default" | "attention"
  /** Drill-down action for this metric; renders one quiet action control. */
  onSelect?: () => void
  /** Real measured values for a tiny trend; omitted when no series exists. */
  spark?: number[]
  sparkLabel?: string
}

/**
 * Compact overview metrics in dot-matrix display type.
 *
 * A definition list with hairline dividers instead of a wall of cards. Every
 * value is a recorded count supplied by the caller; values render in the
 * display face while labels stay in interface type for readability.
 */
export function MetricSummary({
  metrics,
  columns = 6,
  className,
}: {
  metrics: Metric[]
  /** Wide-layout column count; small screens always collapse to two columns. */
  columns?: 2 | 3 | 4 | 6
  className?: string
}) {
  const columnClass = {
    2: "@min-[28rem]:grid-cols-2",
    3: "@min-[36rem]:grid-cols-3",
    4: "@min-[28rem]:grid-cols-2 @min-[62rem]:grid-cols-4",
    6: "@min-[45rem]:grid-cols-3 @min-[75rem]:grid-cols-6",
  }[columns]
  return (
    <dl
      data-slot="metric-summary"
      className={cn(
        "grid min-w-0 grid-cols-2 overflow-hidden rounded-surface border bg-card",
        columnClass,
        className,
      )}
    >
      {metrics.map((metric, index) => {
        // Hairline dividers that follow the wrapped grid. `divide-x` is
        // wrong here: it borders every cell after the first, so wrapped
        // rows paint a stray vertical rule past the panel edge. Instead:
        // every cell after the first in a row gets a left rule, and every
        // cell below the first row gets a top rule; the rules are stated
        // per column count so they re-flow with the container.
        const odd = index % 2 === 1
        const classes = cn(
          "grid min-w-0 gap-(--spacing-group-tight) border-border px-(--spacing-section) py-(--spacing-group)",
          odd && "border-l",
          index > 0 && "border-t",
          columns === 2 && index % 2 === 0 && index > 0 && "@min-[28rem]:border-t-0",
          columns === 3 && index >= 2 && "@min-[36rem]:border-t",
          columns === 3 && index % 3 !== 0 && "@min-[36rem]:border-l",
          columns === 3 && index % 3 === 0 && index > 0 && "@min-[36rem]:border-l-0",
          columns === 3 && index % 3 === 0 && index > 0 && "@min-[36rem]:border-t",
          columns === 4 && index % 2 === 0 && index > 0 && "@min-[28rem]:border-l-0 @min-[28rem]:border-t",
          columns === 4 && index % 4 !== 0 && "@min-[62rem]:border-l",
          columns === 4 && index % 4 === 0 && index > 0 && "@min-[62rem]:border-l-0",
          columns === 4 && index >= 4 && "@min-[62rem]:border-t",
          columns === 6 && index >= 3 && "@min-[45rem]:border-t",
          columns === 6 && index % 3 === 0 && index > 0 && "@min-[45rem]:border-l-0",
          columns === 6 && index % 3 !== 0 && "@min-[45rem]:border-l",
          columns === 6 && index % 6 !== 0 && "@min-[75rem]:border-l",
          columns === 6 && index % 6 === 0 && index > 0 && "@min-[75rem]:border-l-0",
          columns === 6 && index >= 6 && "@min-[75rem]:border-t",
        )
        return (
          <div key={metric.id} className={classes}>
            <dt className="flex min-w-0 items-center gap-(--spacing-group-tight) text-xs text-muted-foreground">
              <span className="min-w-0 truncate">{metric.label}</span>
              {metric.onSelect ? (
                <button
                  type="button"
                  onClick={metric.onSelect}
                  aria-label={"Open " + metric.label}
                  className="ml-auto shrink-0 rounded-control p-0.5 text-muted-foreground transition-colors hover:bg-hover hover:text-foreground focus-visible:ring-2 focus-visible:ring-ring/50 focus-visible:outline-none motion-reduce:transition-none"
                >
                  <ArrowUpRight className="size-3" aria-hidden="true" />
                </button>
              ) : null}
            </dt>
            <dd
              className={cn(
                "min-w-0",
                metric.compact
                  ? "font-technical text-xs leading-5 font-medium break-words tabular-nums"
                  : "font-display text-metric font-medium tracking-wide tabular-nums",
                metric.tone === "attention" && "text-destructive",
              )}
            >
              <span className="flex min-w-0 items-baseline justify-between gap-(--spacing-group)">
                <span className="min-w-0">{metric.value}</span>
                {metric.spark && metric.spark.length > 1 ? (
                  <Sparkline
                    values={metric.spark}
                    label={metric.sparkLabel ?? metric.label + " trend"}
                  />
                ) : null}
              </span>
              {metric.hint ? (
                <span className="block min-w-0 truncate font-sans text-xs font-normal text-muted-foreground">
                  {metric.hint}
                </span>
              ) : null}
            </dd>
          </div>
        )
      })}
    </dl>
  )
}
