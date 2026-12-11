import { act, render, screen } from "@testing-library/react"
import { describe, expect, it, vi } from "vitest"

import type { NoteHistoryEntry, NoteMetadata, NoteService } from "../contracts"
import { NoteHistorySheet } from "./NoteHistorySheet"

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

function note(id: string, title: string): NoteMetadata {
  return {
    id,
    title,
    format: "markdown",
    sensitivity: "standard",
    tags: [],
    tagIds: [],
    pinned: false,
    revision: 1,
    createdAt: "2026-01-01T00:00:00.000Z",
    updatedAt: "2026-01-01T00:00:00.000Z",
  }
}

function entry(versionId: string, changeSummary: string): NoteHistoryEntry {
  return {
    versionId,
    sourceRevision: 1,
    createdAt: "2026-01-01T00:00:00.000Z",
    changeCategory: "update",
    changeSummary,
    changedFields: [],
    sensitivity: "standard",
  }
}

function makeService(pending: Record<string, Deferred<NoteHistoryEntry[]>>): NoteService {
  return {
    isBackendAvailable: () => true,
    historyList: vi.fn((input: { reference: string }) => pending[input.reference].promise),
  } as unknown as NoteService
}

function renderSheet(noteValue: NoteMetadata, service: NoteService) {
  const props = {
    service,
    includeArchived: false,
    revealedVersion: null,
    onClose: vi.fn(),
    onRestored: vi.fn(),
    onRevealRequest: vi.fn(),
    onHideVersion: vi.fn(),
  }
  const view = render(<NoteHistorySheet note={noteValue} {...props} />)
  return { ...view, props }
}

describe("NoteHistorySheet stale responses", () => {
  it("keeps the latest note's history and loading state when an earlier request settles late", async () => {
    const alpha = deferred<NoteHistoryEntry[]>()
    const beta = deferred<NoteHistoryEntry[]>()
    const service = makeService({ note_alpha: alpha, note_beta: beta })
    const view = renderSheet(note("note_alpha", "Alpha"), service)

    view.rerender(<NoteHistorySheet note={note("note_beta", "Beta")} {...view.props} />)

    await act(async () => {
      alpha.resolve([entry("ver_a", "Alpha edit")])
      await alpha.promise
    })

    // Beta is still pending: Alpha's versions must not list under Beta's title.
    expect(screen.queryByText("Alpha edit")).not.toBeInTheDocument()
    expect(document.querySelector('[aria-busy="true"]')).not.toBeNull()

    await act(async () => {
      beta.resolve([entry("ver_b", "Beta edit")])
      await beta.promise
    })

    expect(screen.getByText("Beta edit")).toBeInTheDocument()
    expect(screen.queryByText("Alpha edit")).not.toBeInTheDocument()
  })

  it("never surfaces an earlier note's late failure under the current title", async () => {
    const alpha = deferred<NoteHistoryEntry[]>()
    const beta = deferred<NoteHistoryEntry[]>()
    const service = makeService({ note_alpha: alpha, note_beta: beta })
    const view = renderSheet(note("note_alpha", "Alpha"), service)

    view.rerender(<NoteHistorySheet note={note("note_beta", "Beta")} {...view.props} />)

    await act(async () => {
      alpha.reject(new Error("alpha history failed"))
      await alpha.promise.catch(() => undefined)
    })

    expect(screen.queryByText("alpha history failed")).not.toBeInTheDocument()

    await act(async () => {
      beta.resolve([entry("ver_b", "Beta edit")])
      await beta.promise
    })

    expect(screen.getByText("Beta edit")).toBeInTheDocument()
    expect(screen.queryByText("alpha history failed")).not.toBeInTheDocument()
  })
})
