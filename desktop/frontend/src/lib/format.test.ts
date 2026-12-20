import { describe, expect, it } from "vitest"

import {
  displayZoneName,
  formatBucketLabel,
  formatBucketTick,
  formatTimestamp,
} from "./format"

describe("formatTimestamp", () => {
  it("renders an ISO timestamp as local date and time", () => {
    const formatted = formatTimestamp("2026-12-04T16:00:00Z")
    expect(formatted).toContain("2026")
    expect(formatted).not.toBe("2026-12-04T16:00:00Z")
  })

  it("keeps missing and unparseable values honest", () => {
    expect(formatTimestamp(undefined)).toBe("—")
    expect(formatTimestamp(null, "none")).toBe("none")
    expect(formatTimestamp("not-a-date")).toBe("not-a-date")
  })
})

describe("bucket tick and interval labels", () => {
  // The engine label is UTC text (e.g. "07:30" for a 07:30Z bucket).
  // Ticks and interval labels must instead render the bucket start in
  // the reader's local zone, the same zone formatTimestamp uses for
  // rows, so chart/interval text matches the history beside it. These
  // expectations derive from Intl in the same environment rather than
  // hard-coding a host zone; the zone-pinned runs (TZ=UTC and
  // TZ=Asia/Kolkata) prove the two concrete cases from the report.
  const bucketStart = "2026-01-01T07:30:00.000Z"

  it("renders an hour-bucket tick as the local clock of the bucket start", () => {
    const expectClock = new Intl.DateTimeFormat(undefined, {
      hour: "2-digit",
      minute: "2-digit",
    }).format(new Date(bucketStart))
    expect(formatBucketTick(bucketStart, "07:30", "hour")).toBe(expectClock)
    // The fallback heuristic (no kind) agrees for a clock-shaped label.
    expect(formatBucketTick(bucketStart, "07:30")).toBe(expectClock)
  })

  it("renders a day-bucket tick as the local month/day of the bucket start", () => {
    const expectDay = new Intl.DateTimeFormat(undefined, {
      month: "short",
      day: "numeric",
    }).format(new Date(bucketStart))
    expect(formatBucketTick(bucketStart, "01-01", "day")).toBe(expectDay)
    // The fallback heuristic (no kind) agrees for a date-shaped label.
    expect(formatBucketTick(bucketStart, "01-01")).toBe(expectDay)
  })

  it("names a single interval with local date and clock", () => {
    // A date-shaped piece makes the interval unambiguous even when the
    // same clock recurs across midnight.
    const label = formatBucketLabel(bucketStart, "07:30")
    const expectFull = new Intl.DateTimeFormat(undefined, {
      month: "short",
      day: "numeric",
      hour: "2-digit",
      minute: "2-digit",
    }).format(new Date(bucketStart))
    expect(label).toBe(expectFull)
    expect(label).toContain(new Date(bucketStart).getDate().toString())
  })

  it("keeps the engine label only when the start cannot be parsed", () => {
    expect(formatBucketTick("not-a-date", "07:30")).toBe("07:30")
    expect(formatBucketLabel("not-a-date", "07:30")).toBe("07:30")
    expect(formatBucketTick(null)).toBe("—")
    expect(formatBucketLabel(undefined)).toBe("—")
  })

  it("names the reader's display zone", () => {
    const part = new Intl.DateTimeFormat(undefined, { timeZoneName: "short" })
      .formatToParts(new Date())
      .find((entry) => entry.type === "timeZoneName")
    expect(displayZoneName()).toBe(part?.value ?? "local time")
    expect(displayZoneName().length).toBeGreaterThan(0)
  })
})
