import { MetricSummary, type Metric } from "@/components/layout/metric-summary"

import { cn } from "@/lib/utils"

/**
 * One measured value in a dashboard metric strip.
 *
 * A tile is either a plain recorded fact or, with `onSelect`, a drill-down
 * into the surface that explains it. `hint` states the baseline (period,
 * denominator, or inventory scope) so a number never appears bare.
 */
export type MetricTileDef = Metric

export interface MetricGroupDef {
  id: string
  label: string
  metrics: MetricTileDef[]
}

/**
 * Grouped metric strip.
 *
 * Groups exist to keep different kinds of number apart: current inventory
 * does not change with the selected activity period, while period activity
 * does. Each group renders the shared MetricSummary grid, so the strip adds
 * grouping and nothing else.
 */
export function MetricStrip({
  groups,
  columns = 6,
  className,
}: {
  groups: MetricGroupDef[]
  columns?: 2 | 3 | 4 | 6
  className?: string
}) {
  const visible = groups.filter((group) => group.metrics.length > 0)
  if (visible.length === 0) return null
  return (
    <div className={cn("grid min-w-0 gap-(--spacing-section)", className)}>
      {visible.map((group) => (
        <section
          key={group.id}
          aria-label={group.label}
          className="grid min-w-0 gap-(--spacing-group)"
        >
          <h2 className="text-xs font-medium text-muted-foreground">{group.label}</h2>
          <MetricSummary metrics={group.metrics} columns={columns} />
        </section>
      ))}
    </div>
  )
}
