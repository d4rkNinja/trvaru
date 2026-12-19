export type StatusTone = "ok" | "attention" | "danger" | "neutral" | "info"

export type LiveState = "live" | "paused" | "disconnected" | "historical"

/**
 * Monitoring state for a console header.
 *
 * `live` means automatic refreshing is on and the last read succeeded
 * recently; it never implies a pushed event stream. `disconnected` means
 * refreshing is on but the last read is stale or failed. `historical` means
 * the selected window ends in the past, so there is nothing live to follow.
 */
export function liveStateLabel(state: LiveState): {
  tone: StatusTone
  label: string
  detail: string
} {
  switch (state) {
    case "live":
      return { tone: "ok", label: "Auto-refresh", detail: "records re-read from the engine" }
    case "paused":
      return { tone: "neutral", label: "Paused", detail: "auto-refresh is off" }
    case "disconnected":
      return { tone: "attention", label: "Stale", detail: "the last read did not complete" }
    default:
      return { tone: "info", label: "Historical", detail: "the selected period has ended" }
  }
}
