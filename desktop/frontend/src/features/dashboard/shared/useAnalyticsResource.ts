import { useCallback, useEffect, useRef, useState, type DependencyList } from "react"

export interface AnalyticsResource<T> {
  data: T | null
  loading: boolean
  error: string | null
  reload: () => void
}

/**
 * Loads one analytics query with cancellation.
 *
 * When the request parameters change, the previous result and error are
 * discarded so the rendered state always describes the current request. A
 * null loader means the request is not valid yet (for example an oversized
 * custom range): the hook then clears the previous period's result instead of
 * querying. A manual reload keeps the last good data until the new result
 * arrives, because it repeats the same request rather than changing it.
 */
export function useAnalyticsResource<T>(
  load: (() => Promise<T>) | null,
  deps: DependencyList,
): AnalyticsResource<T> {
  const [data, setData] = useState<T | null>(null)
  const [loading, setLoading] = useState(load !== null)
  const [error, setError] = useState<string | null>(null)
  const [nonce, setNonce] = useState(0)
  const loadRef = useRef(load)
  loadRef.current = load
  const previousDeps = useRef<DependencyList | null>(null)

  useEffect(() => {
    const previous = previousDeps.current
    const parametersChanged =
      previous === null ||
      previous.length !== deps.length ||
      deps.some((value, index) => !Object.is(value, previous[index]))
    previousDeps.current = deps

    const current = loadRef.current
    if (parametersChanged) {
      setData(null)
      setError(null)
    }
    if (!current) {
      setLoading(false)
      return
    }
    let cancelled = false
    setLoading(true)
    setError(null)
    current()
      .then((value) => {
        if (cancelled) return
        setData(value)
        setLoading(false)
      })
      .catch((cause: unknown) => {
        if (cancelled) return
        setError(cause instanceof Error ? cause.message : "The dashboard could not load.")
        setLoading(false)
      })
    return () => {
      cancelled = true
    }
    // The dependency list is owned by the caller; nonce forces a reload.
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [...deps, nonce])

  const reload = useCallback(() => setNonce((value) => value + 1), [])
  return { data, loading, error, reload }
}
