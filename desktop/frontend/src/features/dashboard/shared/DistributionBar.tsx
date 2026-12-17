import { useMemo, type CSSProperties } from "react"

import type { CategoryCount } from "../contracts"
import { EmptyAnalytics } from "./EmptyAnalytics"
import { SEMANTIC_COLORS } from "./chart-config"
import styles from "./distribution-bar.module.css"

/**
 * Segmented share bar for one part-to-whole question.
 *
 * One composition strip where each category owns a proportional segment,
 * then a legend with the exact count and share per row. Proportions carry
 * the shape and the legend carries the precision: the strip never mixes
 * incommensurable units, and shares always divide the stated total. Use it
 * where the engine returns shares of one total (execution outcomes, access
 * sources, expiry and rotation buckets, field types). Ranked comparisons
 * with different bases belong in DistributionChart; more than a handful of
 * categories belong in DistributionRowsChart.
 *
 * Width changes animate on a short token transition (a real record change,
 * e.g. a range switch). Reduced motion snaps instead via the global data
 * rules and the motion-reduce guard on the strip.
 */
const MAX_SEGMENTS = 6

export interface DistributionBarSegment {
  id: string
  label: string
  count: number
  color?: string
}

export function DistributionBar({
  rows,
  colors = {},
  total,
  unit,
  unitSingular,
  ariaLabel,
  emptyTitle = "Nothing recorded",
  emptyDescription = "No records in this period.",
  maxSegments = MAX_SEGMENTS,
}: {
  rows: CategoryCount[] | DistributionBarSegment[]
  /** Stable identity to color map; unmapped rows use the muted ink. */
  colors?: Record<string, string>
  /** Shared denominator for the shares. Defaults to the row sum so shares always divide the stated total. */
  total?: number
  unit: string
  unitSingular?: string
  ariaLabel: string
  emptyTitle?: string
  emptyDescription?: string
  maxSegments?: number
}) {
  const segments = useMemo(() => {
    const ranked = [...rows].sort((left, right) => right.count - left.count)
    const visible = ranked.slice(0, maxSegments)
    const remainder = ranked.slice(maxSegments)
    const merged =
      remainder.length === 0
        ? visible
        : [
            ...visible,
            {
              id: "__other",
              label: `Other (${remainder.length})`,
              count: remainder.reduce((sum, row) => sum + row.count, 0),
            },
          ]
    return merged.filter((row) => row.count > 0)
  }, [rows, maxSegments])

  const denominator = total ?? segments.reduce((sum, row) => sum + row.count, 0)
  if (segments.length === 0 || denominator <= 0) {
    return <EmptyAnalytics title={emptyTitle} description={emptyDescription} />
  }
  const summary = segments
    .map((row) => `${row.label}: ${row.count} (${shareLabel(row.count, denominator)})`)
    .join(", ")

  return (
    <div className="grid gap-2">
      <div className="flex items-baseline justify-between gap-2">
        <p className="text-xs text-muted-foreground">Total</p>
        <p className="font-mono text-sm tabular-nums">
          {denominator.toLocaleString()}{" "}
          <span className="text-xs text-muted-foreground">
            {denominator === 1 ? (unitSingular ?? unit) : unit}
          </span>
        </p>
      </div>
      <div
        role="img"
        aria-label={`${ariaLabel}: ${summary}`}
        className="flex h-6 w-full gap-(--spacing-group-tight) overflow-hidden rounded-control bg-muted motion-reduce:transition-none"
      >
        {segments.map((row) => (
          <div
            key={row.id}
            title={`${row.label}: ${row.count} (${shareLabel(row.count, denominator)})`}
            className={`flex h-full min-w-0 items-center overflow-hidden bg-(--segment-color) px-2 text-(--background) motion-reduce:transition-none ${styles["distribution-segment"]}`}
            style={
              {
                "--segment-width": `${(row.count / denominator) * 100}%`,
                "--segment-color": segmentColor(row, colors),
              } as CSSProperties
            }
          >
            {/* Enhancement only: the legend below always carries the
                label, count, and share at full contrast, so in-bar text
                never communicates alone (AS-009). */}
            <span className="truncate text-xs font-medium">
              {row.label}{" "}
              <span className="font-mono tabular-nums">{shareLabel(row.count, denominator)}</span>
            </span>
          </div>
        ))}
      </div>
      <ul className="grid gap-1">
        {segments.map((row) => (
          <li key={row.id} className="flex items-center gap-2 text-xs">
            <span
              aria-hidden="true"
              className="size-2 shrink-0 rounded-xs bg-(--segment-color)"
              style={{ "--segment-color": segmentColor(row, colors) } as CSSProperties}
            />
            <span className="min-w-0 flex-1 truncate">{row.label}</span>
            <span className="font-mono tabular-nums text-muted-foreground">{row.count}</span>
            <span className="w-12 text-right font-mono tabular-nums text-muted-foreground">
              {shareLabel(row.count, denominator)}
            </span>
          </li>
        ))}
      </ul>
      {segments.some((row) => row.id === "__other") ? (
        <p className="text-xs text-muted-foreground">
          The smallest categories are grouped as Other.
        </p>
      ) : null}
    </div>
  )
}

function segmentColor(
  row: CategoryCount | DistributionBarSegment,
  colors: Record<string, string>,
): string {
  return colors[row.id] ?? ("color" in row ? (row.color ?? SEMANTIC_COLORS.muted) : SEMANTIC_COLORS.muted)
}

function shareLabel(count: number, denominator: number): string {
  if (denominator <= 0) return "0%"
  const share = (count / denominator) * 100
  return `${share < 10 && share > 0 ? share.toFixed(1) : Math.round(share)}%`
}
