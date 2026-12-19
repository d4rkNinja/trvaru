import { useCallback, useEffect, useRef, useState } from "react"

export const DEFAULT_REFRESH_MS = 15_000

/**
 * Automatic record re-reads for an activity console.
 *
 * This is polling, not a pushed event stream: the engine persists records and
 * the console re-reads them on an interval. The hook owns only the cadence and
 * the pause switch; each resource keeps its own request cancellation, so a
 * slow response can never overwrite newer filter results.
 */
export function useAutoRefresh({
  intervalMs = DEFAULT_REFRESH_MS,
  enabled = true,
  onTick,
  paused: controlledPaused,
  onPausedChange,
}: {
  intervalMs?: number
  enabled?: boolean
  /** Runs on every automatic or manual refresh, before the nonce changes. */
  onTick?: () => void
  /** Controlled pause state, when another timer must pause with it. */
  paused?: boolean
  onPausedChange?: (paused: boolean) => void
} = {}) {
  const [internalPaused, setInternalPaused] = useState(false)
  const paused = controlledPaused ?? internalPaused
  const setPaused = (next: boolean) => {
    if (onPausedChange) onPausedChange(next)
    else setInternalPaused(next)
  }
  const [nonce, setNonce] = useState(0)
  const [lastTickAt, setLastTickAt] = useState<number | null>(null)
  // The callback is read at tick time, so changing it never restarts the timer.
  const onTickRef = useRef(onTick)
  useEffect(() => {
    onTickRef.current = onTick
  }, [onTick])

  const refresh = useCallback(() => {
    onTickRef.current?.()
    setNonce((current) => current + 1)
    setLastTickAt(Date.now())
  }, [])

  useEffect(() => {
    if (!enabled || paused) return
    const id = window.setInterval(() => {
      // A hidden window records nothing new to read; skip until visible.
      if (document.visibilityState !== "visible") return
      refresh()
    }, Math.max(5_000, intervalMs))
    return () => window.clearInterval(id)
  }, [enabled, paused, intervalMs, refresh])

  // Hidden windows skip ticks; one catch-up refresh runs on return so the
  // console never shows a stale read longer than the interval it promises.
  useEffect(() => {
    if (!enabled || paused) return
    const onVisibilityChange = () => {
      if (document.visibilityState === "visible") refresh()
    }
    document.addEventListener("visibilitychange", onVisibilityChange)
    return () => document.removeEventListener("visibilitychange", onVisibilityChange)
  }, [enabled, paused, refresh])

  return { paused, setPaused, nonce, lastTickAt, refresh }
}
