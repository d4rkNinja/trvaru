import { describe, expect, it, vi } from "vitest"

import { createTauriNoteService } from "./service"

function serviceWith(response: unknown) {
  return createTauriNoteService({
    isTauriFn: () => true,
    invokeFn: vi.fn(async () => response) as never,
  })
}

const VALID_ENTRY = {
  versionId: "history_note_1",
  sourceRevision: 2,
  createdAt: "2026-12-01T00:00:00Z",
  changeCategory: "content",
  changeSummary: "Edited note content",
  changedFields: ["content"],
  restoredFromVersion: null,
  sensitivity: "sensitive",
  archivedAt: null,
}

describe("note history response parsing", () => {
  it("accepts secret-free history metadata", async () => {
    const service = serviceWith({ items: [VALID_ENTRY] })
    const rows = await service.historyList({ reference: "note_1" })
    expect(rows).toHaveLength(1)
    expect(rows[0]?.versionId).toBe("history_note_1")
    expect(rows[0]?.changedFields).toEqual(["content"])
  })

  it("rejects history entries carrying a content key", async () => {
    const service = serviceWith({ items: [{ ...VALID_ENTRY, content: "plaintext leak" }] })
    await expect(service.historyList({ reference: "note_1" })).rejects.toMatchObject({
      code: "MALFORMED_RESPONSE",
    })
  })

  it("rejects history entries carrying a note or item payload key", async () => {
    const withNote = serviceWith({ items: [{ ...VALID_ENTRY, note: { title: "x" } }] })
    await expect(withNote.historyList({ reference: "note_1" })).rejects.toMatchObject({
      code: "MALFORMED_RESPONSE",
    })
    const withItem = serviceWith({ items: [{ ...VALID_ENTRY, item: { title: "x" } }] })
    await expect(withItem.historyList({ reference: "note_1" })).rejects.toMatchObject({
      code: "MALFORMED_RESPONSE",
    })
  })

  it("rejects list responses longer than the history bound", async () => {
    const service = serviceWith({ items: Array.from({ length: 501 }, () => VALID_ENTRY) })
    await expect(service.historyList({ reference: "note_1" })).rejects.toMatchObject({
      code: "MALFORMED_RESPONSE",
    })
  })
})

describe("note list response parsing", () => {
  it("rejects note metadata carrying a content key", async () => {
    const service = serviceWith({
      items: [
        {
          id: "note_1",
          title: "Leak",
          format: "plain",
          sensitivity: "standard",
          tags: [],
          tagIds: [],
          pinned: false,
          revision: 1,
          createdAt: "2026-12-01T00:00:00Z",
          updatedAt: "2026-12-01T00:00:00Z",
          content: "should never be here",
        },
      ],
      total: 1,
      offset: 0,
      limit: 100,
      vaultRevision: 7,
    })
    await expect(service.list()).rejects.toMatchObject({ code: "MALFORMED_RESPONSE" })
  })

  it("returns page totals and continuation cursors", async () => {
    const service = serviceWith({
      items: [],
      total: 104,
      offset: 0,
      limit: 100,
      vaultRevision: 7,
      nextCursor: "n1:7:note_100",
    })
    await expect(service.listPage()).resolves.toMatchObject({
      total: 104,
      offset: 0,
      limit: 100,
      vaultRevision: 7,
      nextCursor: "n1:7:note_100",
    })
  })

  it("follows every cursor for listAll inside one generation", async () => {
    const calls: string[] = []
    const row = (id: string) => ({
      id,
      title: id,
      format: "plain",
      sensitivity: "standard",
      tags: [],
      tagIds: [],
      pinned: false,
      revision: 1,
      createdAt: "2026-12-01T00:00:00Z",
      updatedAt: "2026-12-01T00:00:00Z",
    })
    const service = createTauriNoteService({
      isTauriFn: () => true,
      invokeFn: vi.fn(async (_operation, args?: { request?: { cursor?: string } }) => {
        const cursor = args?.request?.cursor
        calls.push(cursor ?? "first")
        return cursor
          ? { items: [row("note_2")], total: 2, offset: 1, limit: 100, vaultRevision: 7 }
          : {
              items: [row("note_1")],
              total: 2,
              offset: 0,
              limit: 100,
              vaultRevision: 7,
              nextCursor: "n1:7:note_1",
            }
      }) as never,
    })
    await expect(service.listAll()).resolves.toHaveLength(2)
    expect(calls).toEqual(["first", "n1:7:note_1"])
  })

  it("restarts listAll from page one across two concurrent generation updates", async () => {
    const calls: Array<string | undefined> = []
    let firstPageReplies = 0
    const firstPageRevisions = [7, 8, 9]
    const row = (id: string) => ({
      id,
      title: id,
      format: "plain",
      sensitivity: "standard",
      tags: [],
      tagIds: [],
      pinned: false,
      revision: 1,
      createdAt: "2026-12-01T00:00:00Z",
      updatedAt: "2026-12-01T00:00:00Z",
    })
    const service = createTauriNoteService({
      isTauriFn: () => true,
      invokeFn: vi.fn(async (_operation, args?: { request?: { cursor?: string } }) => {
        const cursor = args?.request?.cursor
        calls.push(cursor)
        if (cursor === "n1:9:note_1") {
          return { items: [row("note_2")], total: 2, offset: 1, limit: 100, vaultRevision: 9 }
        }
        if (cursor) {
          throw { category: "stale-cursor", code: "STALE_CURSOR", message: "restart from the first page" }
        }
        const revision = firstPageRevisions[firstPageReplies]
        firstPageReplies += 1
        return {
          items: [row("note_1")],
          total: 2,
          offset: 0,
          limit: 100,
          vaultRevision: revision,
          nextCursor: `n1:${revision}:note_1`,
        }
      }) as never,
    })
    await expect(service.listAll()).resolves.toHaveLength(2)
    expect(calls).toEqual([
      undefined,
      "n1:7:note_1",
      undefined,
      "n1:8:note_1",
      undefined,
      "n1:9:note_1",
    ])
  })

  it("rejects malformed page envelopes", async () => {
    const service = serviceWith({ items: [], total: 1, offset: 5, limit: 100, vaultRevision: 7 })
    await expect(service.listPage()).rejects.toMatchObject({ code: "MALFORMED_RESPONSE" })
  })
})
