import { cn } from "@/lib/utils"

import type { ActivityHeatmap as HeatmapData, AnalyticsRange, HeatmapCell } from "../contracts"
import { EmptyAnalytics } from "./EmptyAnalytics"

/**
 * Hour-of-day activity grid derived from the returned hourly series.
 *
 * The engine heatmap is daily; when the selected range is bucketed by hour
 * this grid shows the same recorded buckets as day rows by hour columns.
 * Days and hours with no record stay at the zero level rather than being
 * dropped, and the caption states the exact total and peak.
 */
export function HourlyActivityHeatmap({
  buckets,
}: {
  buckets: Array<{
    start: string
    events: number
    references: number
  }>
}) {
  if (buckets.length === 0) {
    return <EmptyAnalytics title="No hourly activity" description="No records in this period." />
  }
  const days = new Map<string, number[]>()
  for (const bucket of buckets) {
    const date = new Date(bucket.start)
    if (Number.isNaN(date.getTime())) continue
    const key = date.toISOString().slice(0, 10)
    const hour = date.getUTCHours()
    const counts = days.get(key) ?? Array.from({ length: 24 }, () => 0)
    counts[hour] += bucket.events + bucket.references
    days.set(key, counts)
  }
  const dayKeys = [...days.keys()].sort().slice(-31)
  const countsPerDay = dayKeys.map((key) => days.get(key) ?? [])
  const max = Math.max(1, ...countsPerDay.flat())
  const total = countsPerDay.reduce(
    (sum, counts) => sum + counts.reduce((daySum, count) => daySum + count, 0),
    0,
  )
  const level = (count: number) => {
    if (count === 0) return 0
    const ratio = count / max
    return ratio > 0.66 ? 3 : ratio > 0.33 ? 2 : 1
  }
  return (
    <figure className="grid min-w-0 gap-2">
      <div className="grid min-w-0 gap-1">
        {dayKeys.map((key, index) => (
          <div key={key} className="flex min-w-0 items-center gap-2">
            <span className="w-14 shrink-0 font-technical text-micro text-muted-foreground">
              {key.slice(5)}
            </span>
            <div
              className="flex min-w-0 flex-1 gap-px"
              role="img"
              aria-label={
                key +
                ": " +
                countsPerDay[index].reduce((sum, count) => sum + count, 0) +
                " recorded across 24 hours"
              }
            >
              {countsPerDay[index].map((count, hour) => (
                <span
                  key={hour}
                  aria-hidden="true"
                  title={key + " " + String(hour).padStart(2, "0") + ":00 UTC · " + count + " recorded"}
                  className={cn(
                    "h-4 min-w-0 flex-1 rounded-xs",
                    level(count) === 0 && "bg-muted",
                    level(count) === 1 && "bg-primary/30",
                    level(count) === 2 && "bg-primary/60",
                    level(count) === 3 && "bg-primary",
                  )}
                />
              ))}
            </div>
          </div>
        ))}
      </div>
      <figcaption className="flex flex-wrap items-center justify-between gap-2 text-xs text-muted-foreground">
        <span>
          One row per UTC day, one column per hour (00–23). {total} recorded, busiest hour {max}.
        </span>
        <span className="flex items-center gap-1">
          Fewer
          <span aria-hidden="true" className="size-2 rounded-xs bg-muted" />
          <span aria-hidden="true" className="size-2 rounded-xs bg-primary/30" />
          <span aria-hidden="true" className="size-2 rounded-xs bg-primary/60" />
          <span aria-hidden="true" className="size-2 rounded-xs bg-primary" />
          More
        </span>
      </figcaption>
    </figure>
  )
}

const WEEKDAYS = ["Mon", "Tue", "Wed", "Thu", "Fri", "Sat", "Sun"]
const DAY_MS = 24 * 60 * 60 * 1000
const LEVELS = 4

function utcDayStart(timestamp: string): number | null {
  const ms = Date.parse(timestamp)
  return Number.isNaN(ms) ? null : ms - (ms % DAY_MS)
}

function dateKey(dayMs: number): string {
  return new Date(dayMs).toISOString().slice(0, 10)
}

/**
 * Returns every UTC day in the analytics window. The Rust service already
 * returns zero-count days, but sparse fixtures and older responses are densified
 * here from the authoritative response range; missing days are therefore real
 * zero-activity days inside the selected window, never synthetic activity.
 */
function denseCells(heatmap: HeatmapData, range: AnalyticsRange): HeatmapCell[] {
  const start = utcDayStart(range.since)
  const end = utcDayStart(range.until)
  if (start === null || end === null || end < start) return heatmap.cells

  const counts = new Map<string, number>()
  for (const cell of heatmap.cells) counts.set(cell.date, (counts.get(cell.date) ?? 0) + cell.count)

  const days: HeatmapCell[] = []
  for (let day = start; day <= end && days.length < 400; day += DAY_MS) {
    const date = dateKey(day)
    days.push({ date, count: counts.get(date) ?? 0 })
  }
  return days
}

/** Calendar heatmap of recorded activity; zero-activity days remain visible. */
export function ActivityHeatmap({ heatmap, range }: { heatmap: HeatmapData; range: AnalyticsRange }) {
  if (heatmap.cells.length === 0) {
    return <EmptyAnalytics title="No activity calendar" description="No records in this period." />
  }

  const cells = denseCells(heatmap, range)
  const first = utcDayStart(`${cells[0]?.date}T00:00:00.000Z`) ?? 0
  const offset = (new Date(first).getUTCDay() + 6) % 7
  const slots: Array<HeatmapCell | null> = [
    ...Array.from({ length: offset }, () => null),
    ...cells,
  ]
  while (slots.length % 7 !== 0) slots.push(null)

  const total = cells.reduce((sum, cell) => sum + cell.count, 0)
  const max = Math.max(heatmap.max, ...cells.map((cell) => cell.count), 0)
  const firstDate = cells[0]?.date ?? ""
  const lastDate = cells[cells.length - 1]?.date ?? ""
  const summary = `${firstDate} to ${lastDate}: ${total} recorded, busiest day ${max}`

  return (
    <figure className="grid gap-2">
      <div
        className="overflow-x-auto pb-1 focus-visible:ring-2 focus-visible:ring-ring/50 focus-visible:outline-none"
        role="region"
        aria-label={`Activity calendar. ${summary}`}
        tabIndex={0}
      >
        <div className="grid grid-cols-7 gap-1">
          {WEEKDAYS.map((day) => (
            <span key={day} className="pb-(--spacing-group-tight) text-center font-technical text-micro text-muted-foreground">
              {day}
            </span>
          ))}
          {slots.map((cell, index) =>
            cell ? (
              <div
                key={cell.date}
                role="img"
                aria-label={`${cell.date}: ${cell.count} recorded`}
                title={`${cell.date}: ${cell.count} recorded`}
                className="grid min-h-9 content-between justify-items-center gap-1 border border-border bg-muted p-1"
              >
                <span className="font-technical text-micro leading-none text-muted-foreground">
                  {Number(cell.date.slice(8, 10))}
                </span>
                <span className="flex gap-px" aria-hidden="true">
                  {Array.from({ length: LEVELS }, (_, level) => {
                    const lit = cell.count > 0 && max > 0 && level < Math.max(1, Math.ceil((cell.count / max) * LEVELS))
                    return <span key={level} className={lit ? "size-1 bg-foreground" : "size-1 bg-muted-foreground/30"} />
                  })}
                </span>
              </div>
            ) : (
              <span key={`empty-${index}`} className="min-h-9" aria-hidden="true" />
            ),
          )}
        </div>
      </div>
      <figcaption className="flex flex-wrap items-center justify-between gap-2 text-xs text-muted-foreground">
        <span>{summary}</span>
        <span>0–4 segments per day, scaled to the busiest day</span>
      </figcaption>
    </figure>
  )
}
