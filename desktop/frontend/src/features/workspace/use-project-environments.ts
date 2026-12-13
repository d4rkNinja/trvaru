import { useCallback, useEffect, useRef, useState } from "react"

import type { EnvironmentSummary, ProjectsService } from "@/features/projects/service"

/**
 * Lazy per-project environment cache for the projects sidebar explorer.
 *
 * The engine has no "list projects with environments" operation
 * (`project_list` returns summaries only), so loading every project's
 * environments up front would cost one vault read per project. Instead the
 * sidebar asks for one project's environments when it expands that project
 * (or when a search needs to match environment names), and results are
 * cached here until the inventory changes.
 *
 * `isDefault` is derived from `project.defaultEnvironmentId` rather than
 * trusted from `project_get` (which always reports false on that path).
 */
export type ProjectEnvironmentsEntry =
  | { status: "loading" }
  | { status: "ready"; environments: EnvironmentSummary[] }
  | { status: "error"; message: string }

type ProjectKey = { id: string; name: string; defaultEnvironmentId?: string }

type TaggedCache = {
  generation: number
  entries: Record<string, ProjectEnvironmentsEntry>
}

const EMPTY_ENTRIES: Record<string, ProjectEnvironmentsEntry> = {}

function withDerivedDefault(
  environments: EnvironmentSummary[],
  defaultEnvironmentId?: string,
): EnvironmentSummary[] {
  if (!defaultEnvironmentId) return environments
  return environments.map((environment) => ({
    ...environment,
    isDefault: environment.id === defaultEnvironmentId,
  }))
}

export function useProjectEnvironments(
  service: ProjectsService,
  enabled: boolean,
  projectKeys: readonly ProjectKey[],
  inventoryRevision: number,
) {
  // The cache is generation-tagged: invalidation bumps `generation` (ref
  // writes and cache clearing stay in effects, where they belong) and the
  // visible entries are derived during render — a tag mismatch means the
  // stored entries belong to a retired generation and read as empty.
  // `cacheGeneration` mirrors the ref's value in state (bumped alongside
  // it during invalidation) so the render-time tag check reads state, never
  // the ref.
  const [cache, setCache] = useState<TaggedCache>({ generation: 0, entries: EMPTY_ENTRIES })
  const [cacheGeneration, setCacheGeneration] = useState(0)
  const cacheRef = useRef<Record<string, ProjectEnvironmentsEntry>>({})
  // Request identity, not just presence: a stale resolution must not clear a
  // newer request's in-flight entry for the same project.
  const inFlight = useRef(new Map<string, number>())
  const requestSeq = useRef(0)
  // Bumped whenever the cache is invalidated; a load may only publish (or
  // settle in-flight state) while its captured generation is still current.
  const generation = useRef(0)
  const keyById = useRef(new Map<string, ProjectKey>())

  useEffect(() => {
    keyById.current = new Map(projectKeys.map((project) => [project.id, project]))
  }, [projectKeys])

  const publish = useCallback(
    (projectId: string, entry: ProjectEnvironmentsEntry) => {
      cacheRef.current = { ...cacheRef.current, [projectId]: entry }
      setCache({ generation: generation.current, entries: cacheRef.current })
    },
    [],
  )

  const load = useCallback(
    async (projectId: string) => {
      if (inFlight.current.has(projectId)) return
      if (cacheRef.current[projectId]?.status === "ready") return
      const project = keyById.current.get(projectId)
      if (!project) return
      const requestGeneration = generation.current
      const requestId = ++requestSeq.current
      inFlight.current.set(projectId, requestId)
      publish(projectId, { status: "loading" })
      try {
        const rows = await service.listEnvironments(project.name)
        if (generation.current !== requestGeneration) return
        const latest = keyById.current.get(projectId)
        publish(projectId, {
          status: "ready",
          environments: withDerivedDefault(rows, latest?.defaultEnvironmentId),
        })
      } catch (cause) {
        if (generation.current !== requestGeneration) return
        publish(projectId, {
          status: "error",
          message:
            cause instanceof Error ? cause.message : "Environments could not be loaded.",
        })
      } finally {
        if (inFlight.current.get(projectId) === requestId) {
          inFlight.current.delete(projectId)
        }
      }
    },
    [publish, service],
  )

  // Any inventory mutation (create/rename/duplicate/remove/default change,
  // environment CRUD via the detail screen) bumps the revision and drops
  // the cache; expanded projects refetch on demand. Invalidation only
  // touches refs here — the rendered cache derives from the tag check
  // below, so no state write is needed in the effect.
  useEffect(() => {
    generation.current += 1
    cacheRef.current = {}
    inFlight.current.clear()
    setCacheGeneration(generation.current)
  }, [inventoryRevision])

  useEffect(() => {
    if (!enabled) {
      generation.current += 1
      cacheRef.current = {}
      inFlight.current.clear()
      setCacheGeneration(generation.current)
    }
  }, [enabled])

  const ensureAll = useCallback(async () => {
    await Promise.all(projectKeys.map((project) => load(project.id)))
  }, [load, projectKeys])

  const visibleCache = cache.generation === cacheGeneration ? cache.entries : EMPTY_ENTRIES

  return { cache: visibleCache, load, ensureAll }
}
