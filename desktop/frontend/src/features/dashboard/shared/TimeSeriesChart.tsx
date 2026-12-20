import { useMemo, type CSSProperties } from "react"
import {
  Area,
  AreaChart,
  Bar,
  BarChart,
  CartesianGrid,
  Line,
  LineChart,
  XAxis,
  YAxis,
} from "recharts"

import {
  ChartContainer,
  ChartTooltip,
  ChartTooltipContent,
} from "@/components/ui/chart"
import { AXIS_PROPS, GRID_PROPS, chartConfig } from "./chart-config"

import { chartSeriesKey, type TimeSeriesSeries } from "./time-series-chart-data"

/**
 * Reusable area, line, or bar time series.
 *
 * `xKey` should be a unique bucket timestamp; the visible tick text comes from
 * `label`, so hourly buckets with repeated clock labels never collide.
 */
export function TimeSeriesChart({
  points,
  series,
  kind = "area",
  height = 240,
  xKey = "label",
  valueFormatter,
  tickFormatter,
  ariaLabel,
  stacked = false,
  hiddenSeries,
  onPointSelect,
}: {
  points: Array<Record<string, string | number>>
  series: TimeSeriesSeries[]
  kind?: "area" | "line" | "bar"
  height?: number
  xKey?: string
  valueFormatter?: (value: number) => string
  tickFormatter?: (value: number) => string
  ariaLabel: string
  /** Stack bar/area series onto one axis instead of grouping them. */
  stacked?: boolean
  /** Series ids excluded from rendering (interactive legend filtering). */
  hiddenSeries?: ReadonlySet<string>
  /** Bar charts only: receives the clicked bucket so a chart can drive a filter. */
  onPointSelect?: (point: Record<string, string | number>) => void
}) {
  const config = useMemo(
    () =>
      chartConfig(
        series.map((entry) => ({
          id: chartSeriesKey(entry.id),
          label: entry.label,
          color: entry.color,
        })),
      ),
    [series],
  )
  const keyedPoints = useMemo(
    () =>
      points.map((point) => {
        const next: Record<string, string | number> = { ...point }
        for (const entry of series) {
          const key = chartSeriesKey(entry.id)
          if (key !== entry.id && entry.id in point) {
            next[key] = point[entry.id]
          }
        }
        return next
      }),
    [points, series],
  )
  const labels = new Map(keyedPoints.map((point) => [String(point[xKey]), String(point.label ?? point[xKey])]))
  // Points may carry a fuller `tooltipLabel` (date + clock) than the short
  // axis tick; the tooltip prefers it so a hovered bucket is unambiguous
  // even when ticks repeat across midnight.
  const tooltipLabels = new Map(
    keyedPoints.map((point) => [String(point[xKey]), String(point.tooltipLabel ?? point.label ?? point[xKey])]),
  )
  const tick = (value: unknown) => labels.get(String(value)) ?? String(value)
  // Tooltip heading uses the same human tick text as the axis, never the
  // raw ISO bucket key Recharts hands the label formatter.
  const tooltipLabel = (value: unknown) => tooltipLabels.get(String(value)) ?? tick(value)
  const tooltipFormatter = valueFormatter
    ? (value: unknown) => valueFormatter(Number(value))
    : undefined
  const visibleSeries = series.filter((entry) => !hiddenSeries?.has(entry.id))
  const stackId = stacked ? "dashboard-stack" : undefined
  // Recharts hands a bar click either the row payload or a wrapper around it;
  // accept both shapes so selection never silently stops working on upgrade.
  const handleBarClick = onPointSelect
    ? (entry: unknown) => {
        const record = entry as { payload?: Record<string, string | number> } & Record<string, unknown>
        const point = record.payload ?? record
        onPointSelect(point as Record<string, string | number>)
      }
    : undefined

  const seriesNodes = visibleSeries.map((entry) => {
    const key = chartSeriesKey(entry.id)
    return kind === "bar" ? (
      <Bar
        key={entry.id}
        dataKey={key}
        stackId={stackId}
        fill={`var(--color-${key})`}
        radius={stacked ? [0, 0, 0, 0] : [3, 3, 0, 0]}
        isAnimationActive={false}
        onClick={handleBarClick}
        className={handleBarClick ? "cursor-pointer" : undefined}
      />
    ) : kind === "line" ? (
      <Line
        key={entry.id}
        dataKey={key}
        type="monotone"
        stroke={`var(--color-${key})`}
        strokeWidth={2}
        dot={false}
        isAnimationActive={false}
      />
    ) : (
      <Area
        key={entry.id}
        dataKey={key}
        stackId={stackId}
        type="monotone"
        fill={`var(--color-${key})`}
        fillOpacity={0.15}
        stroke={`var(--color-${key})`}
        strokeWidth={2}
        isAnimationActive={false}
      />
    )
  })

  const body = (
    <>
      <CartesianGrid {...GRID_PROPS} />
      <XAxis dataKey={xKey} {...AXIS_PROPS} minTickGap={24} tickFormatter={tick} />
      <YAxis
        {...AXIS_PROPS}
        width={tickFormatter ? 56 : 40}
        allowDecimals={false}
        tickFormatter={tickFormatter ?? valueFormatter}
      />
      <ChartTooltip
        cursor={false}
        content={<ChartTooltipContent formatter={tooltipFormatter} labelFormatter={tooltipLabel} />}
      />
      {seriesNodes}
    </>
  )

  return (
    <ChartContainer
      config={config}
      className="aspect-auto h-(--chart-height) w-full"
      style={{ "--chart-height": `${height}px` } as CSSProperties}
      role="img"
      aria-label={ariaLabel}
    >
      {kind === "bar" ? (
        <BarChart data={keyedPoints} margin={{ left: 0, right: 8, top: 8, bottom: 0 }}>
          {body}
        </BarChart>
      ) : kind === "line" ? (
        <LineChart data={keyedPoints} margin={{ left: 0, right: 8, top: 8, bottom: 0 }}>
          {body}
        </LineChart>
      ) : (
        <AreaChart data={keyedPoints} margin={{ left: 0, right: 8, top: 8, bottom: 0 }}>
          {body}
        </AreaChart>
      )}
    </ChartContainer>
  )
}
