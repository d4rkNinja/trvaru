import { useCallback, useMemo, useState } from "react"

import { formatPickedDateTime } from "@/components/ui/date-time-picker"

import type { DashboardRequest } from "../contracts"

/**
 * Dashboard date-range model: presets, request mapping, and the range hook.
 * Kept free of components so DashboardFilters.tsx can stay component-only
 * for React Fast Refresh.
 */

export type RangePreset = "today" | "24h" | "7d" | "30d" | "90d" | "custom"

export const RANGE_PRESETS: Array<{ id: RangePreset; label: string }> = [
  { id: "today", label: "Today" },
  { id: "24h", label: "Last 24 hours" },
  { id: "7d", label: "Last 7 days" },
  { id: "30d", label: "Last 30 days" },
  { id: "90d", label: "Last 90 days" },
  { id: "custom", label: "Custom range" },
]

const HOUR_MS = 3_600_000
const DAY_MS = 86_400_000
const MAX_CUSTOM_RANGE_MS = 90 * DAY_MS

export function parseLocalDate(value: string): Date | undefined {
  if (!value) return undefined
  const [year, month, day] = value.split("-").map(Number)
  if (!year || !month || !day) return undefined
  return new Date(year, month - 1, day)
}

export function dateInputValue(date: Date): string {
  const year = date.getFullYear()
  const month = String(date.getMonth() + 1).padStart(2, "0")
  const day = String(date.getDate()).padStart(2, "0")
  return `${year}-${month}-${day}`
}

export function rangeLabel(draft: { since: string; until: string }): string {
  const format = (value: string) =>
    formatPickedDateTime(value, false) || value
  if (draft.since && draft.until) return `${format(draft.since)} → ${format(draft.until)}`
  if (draft.since) return `${format(draft.since)} → end date`
  return "Choose dates"
}

export type CustomRangeIssue = "incomplete" | "inverted" | "oversized"

/**
 * Reports why a custom range cannot be queried, or null when it is valid.
 *
 * Shared with the filter control so the field never accepts a range that
 * rangeRequest would silently refuse.
 */
export function customRangeIssue(
  custom: { since: string; until: string } | null,
): CustomRangeIssue | null {
  if (!custom?.since || !custom.until) return "incomplete"
  const since = new Date(`${custom.since}T00:00:00`).getTime()
  const until = new Date(`${custom.until}T23:59:59.999`).getTime()
  if (!Number.isFinite(since) || !Number.isFinite(until)) return "incomplete"
  if (since >= until) return "inverted"
  return until - since > MAX_CUSTOM_RANGE_MS ? "oversized" : null
}

/**
 * Maps a preset to the bounded analytics request.
 *
 * Returns undefined for an incomplete, inverted, or oversized custom range so
 * the dashboard never queries an invalid window.
 */
export function rangeRequest(
  preset: RangePreset,
  custom: { since: string; until: string } | null,
  now: number,
): DashboardRequest | undefined {
  if (preset === "custom") {
    if (!custom || customRangeIssue(custom) !== null) return undefined
    const since = new Date(`${custom.since}T00:00:00`).getTime()
    const until = new Date(`${custom.until}T23:59:59.999`).getTime()
    const span = until - since
    return {
      since: new Date(since).toISOString(),
      until: new Date(until).toISOString(),
      bucket: span > 2 * DAY_MS ? "day" : "hour",
    }
  }
  let since: number
  if (preset === "today") {
    const midnight = new Date(now)
    midnight.setHours(0, 0, 0, 0)
    since = midnight.getTime()
  } else if (preset === "24h") {
    since = now - DAY_MS
  } else if (preset === "30d") {
    since = now - 30 * DAY_MS
  } else if (preset === "90d") {
    since = now - 90 * DAY_MS
  } else {
    since = now - 7 * DAY_MS
  }
  // Just after local midnight "Today" would otherwise be a zero-length window.
  if (now - since < HOUR_MS) since = now - HOUR_MS
  return {
    since: new Date(since).toISOString(),
    until: new Date(now).toISOString(),
    bucket: now - since > 2 * DAY_MS ? "day" : "hour",
  }
}

export function useDashboardRange(initial: RangePreset = "7d") {
  const [preset, setPresetState] = useState<RangePreset>(initial)
  const [custom, setCustom] = useState<{ since: string; until: string } | null>(null)
  const [now, setNow] = useState(() => Date.now())
  const request = useMemo(() => rangeRequest(preset, custom, now), [preset, custom, now])

  const setPreset = useCallback((next: RangePreset) => {
    setPresetState(next)
    setNow(Date.now())
  }, [])
  const refresh = useCallback(() => setNow(Date.now()), [])

  return { preset, setPreset, custom, setCustom, request, refresh }
}
