import { afterAll, beforeAll, describe, expect, it, vi } from "vitest"

import type { NoteListPage } from "../features/notes/contracts"

type Invoke = (command: string, args?: { request?: Record<string, unknown> }) => Promise<unknown>

function tauriInvoke(): Invoke {
  return (
    window as unknown as {
      __TAURI_INTERNALS__: { invoke: Invoke }
    }
  ).__TAURI_INTERNALS__.invoke
}

async function page(command: string, request: Record<string, unknown>): Promise<NoteListPage> {
  return (await tauriInvoke()(command, { request })) as NoteListPage
}

describe("development mock archived note filters", () => {
  beforeAll(async () => {
    // The fixture has two archived notes and one live note with Alpha's
    // title, folder, tag, and pinned state. Query state is read at module
    // load, so install a fresh module instance for this URL.
    window.history.replaceState({}, "", "/?archived=filters")
    vi.resetModules()
    const { installMockIpc } = await import("./mock-ipc")
    installMockIpc()
  })

  afterAll(() => {
    window.history.replaceState({}, "", "/")
    delete (window as unknown as { __TAURI_INTERNALS__?: unknown }).__TAURI_INTERNALS__
  })

  it("narrows two archived notes by search, pinned, folder, and tag without admitting a live twin", async () => {
    const titles = (result: NoteListPage) => result.items.map((note) => note.title).sort()
    const ids = (result: NoteListPage) => result.items.map((note) => note.id)
    const archived = (request: Record<string, unknown>) => page("note_list_archived", request)
    const live = (request: Record<string, unknown>) => page("note_list", request)

    const all = await archived({ limit: 100 })
    expect(titles(all)).toEqual(["Alpha archived", "Bravo archived"])
    expect(ids(all)).not.toContain("note_preview_live_twin")

    // The live twin shares all of Alpha's values, so scope is the only
    // difference between these two requests.
    expect(titles(await archived({ query: "Alpha archived" }))).toEqual(["Alpha archived"])
    expect(ids(await archived({ query: "Alpha archived" }))).toEqual([
      "note_preview_archived_alpha",
    ])
    expect(titles(await live({ query: "Alpha archived" }))).toEqual(["Alpha archived"])
    expect(ids(await live({ query: "Alpha archived" }))).toEqual(["note_preview_live_twin"])

    expect(ids(await archived({ pinnedOnly: true }))).toEqual([
      "note_preview_archived_alpha",
    ])
    expect(ids(await archived({ folder: "folder_home" }))).toEqual([
      "note_preview_archived_alpha",
    ])
    expect(ids(await archived({ tags: ["home"] }))).toEqual([
      "note_preview_archived_alpha",
    ])
    expect(ids(await archived({ tags: ["tag_home"] }))).toEqual([
      "note_preview_archived_alpha",
    ])
    expect(ids(await archived({ tags: ["production"] }))).toEqual([
      "note_preview_archived_bravo",
    ])
    expect(titles(await archived({ query: "Alpha archived", tags: ["production"] }))).toEqual([])
  })

  it("binds cursors to the preview vault generation and rejects them after a mutation", async () => {
    const first = await page("note_list", { limit: 1 })
    expect(first.vaultRevision).toBeGreaterThanOrEqual(43)
    expect(first.nextCursor).toMatch(/^n1:\d+:/)

    const target = first.items[0]?.id
    expect(target).toBeTruthy()
    await tauriInvoke()("note_pin", { request: { reference: target } })

    await expect(page("note_list", { limit: 1, cursor: first.nextCursor })).rejects.toMatchObject({
      category: "stale-cursor",
      code: "STALE_CURSOR",
    })
    const rebuilt = await page("note_list", { limit: 100 })
    expect(rebuilt.vaultRevision).toBeGreaterThan(first.vaultRevision)
    expect(new Set(rebuilt.items.map((note) => note.id)).size).toBe(rebuilt.items.length)
    expect(rebuilt.items.length).toBeLessThanOrEqual(rebuilt.total)
  })
})
