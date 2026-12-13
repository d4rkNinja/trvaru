/**
 * Time-series chart data helpers, kept free of components so
 * TimeSeriesChart.tsx stays component-only for React Fast Refresh.
 */

export interface TimeSeriesSeries {
  id: string
  label: string
  color?: string
}

/** Series ids become CSS custom-property names (`--color-<key>`); sanitize. */
export function chartSeriesKey(id: string): string {
  const key = id.replace(/[^a-zA-Z0-9_-]/g, "-")
  return key.length > 0 ? key : "series"
}
