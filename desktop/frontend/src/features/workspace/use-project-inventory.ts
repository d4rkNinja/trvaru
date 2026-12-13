import { useCallback, useEffect, useRef, useState } from "react"

import type { ProjectSummary, ProjectsService } from "@/features/projects/service"

/**
 * One authoritative project inventory shared by the sidebar navigation and
 * the projects workspace, so both render the same metadata and a mode entry
 * costs a single list request.
 */
export function useProjectInventory(service: ProjectsService, enabled: boolean) {
  const [projects, setProjects] = useState<ProjectSummary[]>([])
  const [loading, setLoading] = useState(enabled)
  const [error, setError] = useState<string | null>(null)
  const request = useRef(0)

  // Async-only fetch for the enable effect; `reload` below keeps the
  // synchronous loading reset for event handlers, and an enable/service
  // change re-arms it during render.
  const fetchProjects = useCallback(async () => {
    const requestId = ++request.current
    try {
      const rows = await service.listProjects()
      if (requestId !== request.current) return
      setProjects(rows)
      setError(null)
    } catch (cause) {
      if (requestId === request.current) {
        setError(cause instanceof Error ? cause.message : "Projects could not be loaded.")
      }
    } finally {
      if (requestId === request.current) setLoading(false)
    }
  }, [service])

  const reload = useCallback(async () => {
    setLoading(true)
    await fetchProjects()
  }, [fetchProjects])

  const [prevKey, setPrevKey] = useState({ service, enabled })
  if (prevKey.service !== service || prevKey.enabled !== enabled) {
    setPrevKey({ service, enabled })
    if (enabled) setLoading(true)
  }

  useEffect(() => {
    if (!enabled) return
    let cancelled = false
    const requestId = ++request.current
    void service
      .listProjects()
      .then((rows) => {
        if (!cancelled && requestId === request.current) {
          setProjects(rows)
          setError(null)
          setLoading(false)
        }
      })
      .catch((cause: unknown) => {
        if (!cancelled && requestId === request.current) {
          setError(cause instanceof Error ? cause.message : "Projects could not be loaded.")
          setLoading(false)
        }
      })
    return () => {
      cancelled = true
    }
  }, [enabled, service])

  return { projects, loading, error, reload }
}
