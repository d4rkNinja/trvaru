import { act, renderHook } from "@testing-library/react"
import { describe, expect, it, vi } from "vitest"

import type { EnvironmentSummary, ProjectsService } from "@/features/projects/service"

import { useProjectEnvironments } from "./use-project-environments"

function deferred<T>() {
  let resolve!: (value: T) => void
  let reject!: (reason?: unknown) => void
  const promise = new Promise<T>((res, rej) => {
    resolve = res
    reject = rej
  })
  return { promise, resolve, reject }
}

function environment(id: string, name: string): EnvironmentSummary {
  return {
    id,
    projectId: "p1",
    vaultId: "v1",
    name,
    variableCount: 0,
    sensitiveCount: 0,
    revision: 1,
    createdAt: "2026-01-01T00:00:00Z",
    updatedAt: "2026-01-01T00:00:00Z",
    isDefault: false,
  }
}

function fakeService() {
  const pending: Array<ReturnType<typeof deferred<EnvironmentSummary[]>>> = []
  const listEnvironments = vi.fn(() => {
    const request = deferred<EnvironmentSummary[]>()
    pending.push(request)
    return request.promise
  })
  return {
    service: { listEnvironments } as unknown as ProjectsService,
    listEnvironments,
    pending,
  }
}

describe("useProjectEnvironments", () => {
  it("drops a stale load that resolves after a newer revision request", async () => {
    const { service, listEnvironments, pending } = fakeService()
    const projectKeys = [{ id: "p1", name: "Alpha" }]
    const { result, rerender } = renderHook(
      ({ inventoryRevision }) =>
        useProjectEnvironments(service, true, projectKeys, inventoryRevision),
      { initialProps: { inventoryRevision: 1 } },
    )

    let firstLoad!: Promise<void>
    act(() => {
      firstLoad = result.current.load("p1")
    })
    expect(pending).toHaveLength(1)

    // A rename/duplicate/remove bumps the revision while the first load runs.
    rerender({ inventoryRevision: 2 })

    let secondLoad!: Promise<void>
    act(() => {
      secondLoad = result.current.load("p1")
    })
    expect(pending).toHaveLength(2)

    // The old revision resolves late: its rows must never be published.
    await act(async () => {
      pending[0].resolve([environment("old", "Old environment")])
      await firstLoad
    })
    expect(result.current.cache.p1).toEqual({ status: "loading" })

    // ...and it must not clear the newer request's in-flight entry, which
    // would let a duplicate load start a third request.
    await act(async () => {
      await result.current.load("p1")
    })
    expect(listEnvironments).toHaveBeenCalledTimes(2)

    await act(async () => {
      pending[1].resolve([environment("new", "New environment")])
      await secondLoad
    })
    expect(result.current.cache.p1).toEqual({
      status: "ready",
      environments: [environment("new", "New environment")],
    })
  })
})
