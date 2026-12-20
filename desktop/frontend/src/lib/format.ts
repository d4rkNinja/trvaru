const timestampFormatter = new Intl.DateTimeFormat(undefined, {
  year: "numeric",
  month: "short",
  day: "numeric",
  hour: "2-digit",
  minute: "2-digit",
})

/** Short local clock for chart axis ticks (hour buckets). */
const clockTickFormatter = new Intl.DateTimeFormat(undefined, {
  hour: "2-digit",
  minute: "2-digit",
})

/** Short local date for chart axis ticks (day buckets). */
const dayTickFormatter = new Intl.DateTimeFormat(undefined, {
  month: "short",
  day: "numeric",
})

/**
 * Local date + clock — the readable form of a bucket start, used where a
 * single interval must be unambiguous (interval picker, tooltip heading,
 * narrowed-explorer copy).
 */
const bucketFormatter = new Intl.DateTimeFormat(undefined, {
  month: "short",
  day: "numeric",
  hour: "2-digit",
  minute: "2-digit",
})

const zoneFormatter = new Intl.DateTimeFormat(undefined, {
  timeZoneName: "short",
})

/**
 * Short name of the reader's display zone (for example "IST", "UTC", or
 * "GMT+5:30" when the platform has no abbreviation), so chart axes can be
 * labelled with the zone their ticks are actually rendered in.
 */
export function displayZoneName(): string {
  const part = zoneFormatter
    .formatToParts(new Date())
    .find((entry) => entry.type === "timeZoneName")
  return part?.value ?? "local time"
}

function parseInstant(value: string | null | undefined): Date | null {
  if (!value) return null
  const date = new Date(value)
  return Number.isNaN(date.getTime()) ? null : date
}

/**
 * Short axis tick for an analytics bucket start, rendered in the reader's
 * local zone — the same zone `formatTimestamp` uses for event/execution
 * rows. `bucketLabel` is the engine's UTC label, kept only as a fallback
 * for unparseable starts. Day buckets are detected from the service
 * label when available; callers that know the bucket kind pass it via
 * `kind` so midnight-crossing periods stay unambiguous.
 */
export function formatBucketTick(
  start: string | null | undefined,
  bucketLabel?: string | null,
  kind?: "hour" | "day",
): string {
  const date = parseInstant(start)
  if (!date) return bucketLabel?.trim() ? bucketLabel : "—"
  const isDay = kind === "day" || (kind === undefined && bucketLabel != null && !bucketLabel.includes(":"))
  return isDay ? dayTickFormatter.format(date) : clockTickFormatter.format(date)
}

/**
 * Full local label for one bucket interval (for example "Dec 1, 1:00 PM"),
 * matching the zone of the row timestamps rendered beside it. Falls back
 * to the engine's UTC label only when the start cannot be parsed.
 */
export function formatBucketLabel(
  start: string | null | undefined,
  bucketLabel?: string | null,
): string {
  const date = parseInstant(start)
  if (!date) return bucketLabel?.trim() ? bucketLabel : "—"
  return bucketFormatter.format(date)
}

/**
 * Renders an engine timestamp for display. The backend transports ISO-8601
 * strings; the UI shows the reader's local date and time instead of the raw
 * transport value. Unparseable values are shown unchanged so a malformed
 * timestamp is visible rather than silently replaced.
 */
export function formatTimestamp(
  value: string | null | undefined,
  fallback = "—",
): string {
  if (!value) return fallback
  const date = new Date(value)
  return Number.isNaN(date.getTime()) ? value : timestampFormatter.format(date)
}
