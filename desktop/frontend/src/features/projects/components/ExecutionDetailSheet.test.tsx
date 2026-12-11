import { act, render, screen } from "@testing-library/react"
import { describe, expect, it, vi } from "vitest"

import type { ExecutionDetails, ProjectsService } from "../service"
import { ExecutionDetailSheet } from "./ExecutionDetailSheet"

type Deferred<T> = {
  promise: Promise<T>
  resolve: (value: T) => void
  reject: (cause?: unknown) => void
}

function deferred<T>(): Deferred<T> {
  let resolve!: (value: T) => void
  let reject!: (cause?: unknown) => void
  const promise = new Promise<T>((res, rej) => {
    resolve = res
    reject = rej
  })
  return { promise, resolve, reject }
}

function details(id: string, projectName: string): ExecutionDetails {
  return {
    execution: {
      id,
      projectId: `project_${id}`,
      projectName,
      environmentNames: ["dev"],
      executable: "echo",
      status: "completed",
      requestedAt: "2026-01-01T00:00:00.000Z",
      arguments: [],
      workingDirectory: "/work/demo",
      environmentIds: [],
      environmentRevisions: [],
      credentialReferences: [],
      authorizedVariableCount: 0,
      deliveredVariableCount: 0,
      runnerProcessId: 42,
    },
    timeline: [],
  }
}

function makeService(pending: Record<string, Deferred<ExecutionDetails>>): ProjectsService {
  return {
    getExecution: vi.fn((id: string) => pending[id].promise),
    getExecutionTrace: vi.fn((id: string) => pending[id].promise),
  } as unknown as ProjectsService
}

describe("ExecutionDetailSheet stale responses", () => {
  it("keeps the latest execution's data and loading state when an earlier request settles late", async () => {
    const alpha = deferred<ExecutionDetails>()
    const beta = deferred<ExecutionDetails>()
    const service = makeService({ exec_alpha: alpha, exec_beta: beta })
    const onOpenChange = vi.fn()

    const { rerender } = render(
      <ExecutionDetailSheet executionId="exec_alpha" service={service} onOpenChange={onOpenChange} />,
    )
    rerender(
      <ExecutionDetailSheet executionId="exec_beta" service={service} onOpenChange={onOpenChange} />,
    )

    await act(async () => {
      alpha.resolve(details("exec_alpha", "Project Alpha"))
      await alpha.promise
    })

    // Beta is still pending: Alpha must not publish data or clear the skeleton.
    expect(screen.queryByText("Project Alpha")).not.toBeInTheDocument()
    expect(document.querySelector('[aria-busy="true"]')).not.toBeNull()

    await act(async () => {
      beta.resolve(details("exec_beta", "Project Beta"))
      await beta.promise
    })

    expect(screen.getByText("Project Beta")).toBeInTheDocument()
    expect(screen.queryByText("Project Alpha")).not.toBeInTheDocument()
    expect(document.querySelector('[aria-busy="true"]')).toBeNull()
  })

  it("never surfaces an earlier execution's late failure under the current header", async () => {
    const alpha = deferred<ExecutionDetails>()
    const beta = deferred<ExecutionDetails>()
    const service = makeService({ exec_alpha: alpha, exec_beta: beta })
    const onOpenChange = vi.fn()

    const { rerender } = render(
      <ExecutionDetailSheet executionId="exec_alpha" service={service} onOpenChange={onOpenChange} />,
    )
    rerender(
      <ExecutionDetailSheet executionId="exec_beta" service={service} onOpenChange={onOpenChange} />,
    )

    await act(async () => {
      alpha.reject(new Error("alpha execution failed"))
      await alpha.promise.catch(() => undefined)
    })

    expect(screen.queryByText("alpha execution failed")).not.toBeInTheDocument()

    await act(async () => {
      beta.resolve(details("exec_beta", "Project Beta"))
      await beta.promise
    })

    expect(screen.getByText("Project Beta")).toBeInTheDocument()
    expect(screen.queryByText("alpha execution failed")).not.toBeInTheDocument()
  })
})
