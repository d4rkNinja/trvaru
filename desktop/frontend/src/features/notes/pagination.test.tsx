import { fireEvent, render, screen, waitFor } from "@testing-library/react"
import userEvent from "@testing-library/user-event"
import { beforeAll, describe, expect, it, vi } from "vitest"

import { invoke } from "@tauri-apps/api/core"
import type {
  ArchivedNoteListRequest,
  NoteListPage,
  NoteMetadata,
  NoteService,
} from "./contracts"
import { readConsistentPageSet } from "./pagination"
import { SecureNotesScreen } from "./screens/SecureNotesScreen"

vi.mock("@tauri-apps/api/core", () => ({
  invoke: vi.fn(async () => ({ items: [] })),
  isTauri: vi.fn(() => true),
}))

beforeAll(() => {
  if (!("getAnimations" in Element.prototype)) {
    Object.defineProperty(Element.prototype, "getAnimations", {
      configurable: true,
      writable: true,
      value: () => [],
    })
  }
})

function note(id: string, title: string): NoteMetadata {
  return {
    id,
    title,
    format: "plain",
    sensitivity: "standard",
    tags: [],
    tagIds: [],
    pinned: false,
    revision: 0,
    createdAt: "2026-01-01T00:00:00.000Z",
    updatedAt: "2026-01-01T00:00:00.000Z",
  }
}

const firstPage = Array.from({ length: 100 }, (_, index) =>
  note(`note_${String(index + 1).padStart(3, "0")}`, `Note ${index + 1}`),
)
const oldest = note("note_101", "Aardvark runbook")
const TEST_REVISION = 7
const cursorFor = (id: string, revision = TEST_REVISION) => `n1:${revision}:${id}`

function pagedService() {
  const listPage = vi.fn(async (request: { cursor?: string } = {}): Promise<NoteListPage> => {
    if (!request.cursor) {
      return { items: firstPage, total: 113, offset: 0, limit: 100, vaultRevision: TEST_REVISION, nextCursor: cursorFor("note_100") }
    }
    return {
      items: [
        oldest,
        ...Array.from({ length: 12 }, (_, index) =>
          note(`note_${String(index + 102).padStart(3, "0")}`, `Note ${index + 102}`),
        ),
      ],
      total: 113,
      offset: 100,
      limit: 100,
      vaultRevision: TEST_REVISION, nextCursor: undefined,
    }
  })
  const service: NoteService = {
    isBackendAvailable: () => true,
    list: vi.fn(async () => firstPage),
    listAll: vi.fn(async () => [...firstPage, oldest]),
    listPage,
    listArchived: vi.fn(async () => []),
    listArchivedPage: vi.fn(async () => ({ items: [], total: 0, offset: 0, limit: 100, vaultRevision: TEST_REVISION })),
    listForCredential: vi.fn(async () => []),
    create: vi.fn(async () => ({ noteId: "note_new", noteRevision: 0, vaultRevision: 1 })),
    update: vi.fn(async () => ({ noteId: "note_1", noteRevision: 1, vaultRevision: 1 })),
    reveal: vi.fn(async () => ""),
    copy: vi.fn(async () => {}),
    pin: vi.fn(async () => ({ noteId: "note_1", noteRevision: 1, vaultRevision: 1 })),
    unpin: vi.fn(async () => ({ noteId: "note_1", noteRevision: 1, vaultRevision: 1 })),
    remove: vi.fn(async () => ({ noteId: "note_1", noteRevision: 1, vaultRevision: 1 })),
    duplicate: vi.fn(async () => ({ noteId: "note_copy", noteRevision: 0, vaultRevision: 1 })),
    historyList: vi.fn(async () => []),
    historyReveal: vi.fn(async () => ""),
    historyRestore: vi.fn(async () => ({ noteId: "note_1", noteRevision: 2, vaultRevision: 1 })),
    restoreArchived: vi.fn(async () => ({ noteId: "note_1", noteRevision: 2, vaultRevision: 1 })),
  }
  return { service, listPage }
}

function generationBackedService(rowCount = 113) {
  let vaultRevision = TEST_REVISION
  let staleAttempts = 0
  const archived = new Set<string>()
  const rows = Array.from({ length: rowCount }, (_, index) => {
    const id = `generation_${String(index + 1).padStart(3, "0")}`
    return {
      ...note(id, id),
      createdAt: "2026-01-01T00:00:00.000Z",
      updatedAt: "2026-01-01T00:00:00.000Z",
    }
  })
  const clone = (row: NoteMetadata): NoteMetadata => ({
    ...row,
    tags: [...row.tags],
    tagIds: [...row.tagIds],
  })
  const compareRows = (a: NoteMetadata, b: NoteMetadata, sort: "updated" | "title" | "created") => {
    const text = (left: string, right: string) => (left < right ? -1 : left > right ? 1 : 0)
    if (sort === "title") {
      return text(a.title, b.title) || text(b.updatedAt, a.updatedAt) || text(a.id, b.id)
    }
    if (sort === "created") {
      return text(b.createdAt, a.createdAt) || text(a.title, b.title) || text(a.id, b.id)
    }
    return (
      Number(b.pinned) - Number(a.pinned) ||
      text(b.updatedAt, a.updatedAt) ||
      text(a.title, b.title) ||
      text(a.id, b.id)
    )
  }
  const orderedRows = (archivedOnly: boolean, sort: "updated" | "title" | "created" = "updated") =>
    rows
      .filter((row) => archived.has(row.id) === archivedOnly)
      .sort((a, b) => compareRows(a, b, sort))
  const staleError = () => ({
    category: "stale-cursor",
    code: "STALE_CURSOR",
    message: "note list cursor belongs to a different vault generation; restart from the first page",
  })
  const readPage = (
    request: ArchivedNoteListRequest,
    archivedOnly: boolean,
  ): NoteListPage => {
    const limit = request.limit ?? 100
    const ordered = orderedRows(archivedOnly, request.sort ?? "updated")
    let offset = 0
    if (request.cursor) {
      const parts = request.cursor.split(":")
      const cursorRevision = Number(parts[1])
      const noteId = parts.slice(2).join(":")
      if (parts[0] !== "n1" || !Number.isSafeInteger(cursorRevision) || noteId.length === 0) {
        throw { category: "validation", code: "VALIDATION", message: "note list cursor is malformed" }
      }
      if (cursorRevision !== vaultRevision) {
        staleAttempts += 1
        throw staleError()
      }
      const position = ordered.findIndex((row) => row.id === noteId)
      if (position < 0) {
        throw {
          category: "validation",
          code: "VALIDATION",
          message: "note list cursor does not belong to this filtered result set",
        }
      }
      offset = position + 1
    }
    const items = ordered.slice(offset, offset + limit).map(clone)
    const last = items[items.length - 1]
    return {
      items,
      total: ordered.length,
      offset,
      limit,
      vaultRevision,
      nextCursor:
        offset + items.length < ordered.length && last
          ? cursorFor(last.id, vaultRevision)
          : undefined,
    }
  }
  const mutatePin = (id: string, pinned: boolean) => {
    const row = rows.find((candidate) => candidate.id === id)
    if (!row) throw new Error(`unknown synthetic note ${id}`)
    row.pinned = pinned
    row.revision += 1
    row.updatedAt = `2026-01-02T00:00:${String(vaultRevision).padStart(2, "0")}.000Z`
    vaultRevision += 1
    return { noteId: id, noteRevision: row.revision, vaultRevision }
  }
  const mutateArchived = (id: string, isArchived: boolean) => {
    const row = rows.find((candidate) => candidate.id === id)
    if (!row) throw new Error(`unknown synthetic note ${id}`)
    if (isArchived) archived.add(id)
    else archived.delete(id)
    row.revision += 1
    vaultRevision += 1
    return { noteId: id, noteRevision: row.revision, vaultRevision }
  }

  const { service } = pagedService()
  service.listPage = vi.fn(async (request = {}) => readPage(request, false))
  service.listArchivedPage = vi.fn(async (request = {}) => readPage(request, true))
  service.pin = vi.fn(async ({ reference }) => mutatePin(reference, true))
  service.unpin = vi.fn(async ({ reference }) => mutatePin(reference, false))
  service.remove = vi.fn(async ({ reference }) => mutateArchived(reference, true))
  service.restoreArchived = vi.fn(async ({ reference }) => mutateArchived(reference, false))
  return {
    service,
    archive: (id: string) => mutateArchived(id, true),
    pin: (id: string, pinned = true) => mutatePin(id, pinned),
    restore: (id: string) => mutateArchived(id, false),
    snapshotIds: (archivedOnly: boolean, sort: "updated" | "title" | "created" = "updated") =>
      orderedRows(archivedOnly, sort).map((row) => row.id),
    staleAttempts: () => staleAttempts,
  }
}

function visibleListIds(): string[] {
  return Array.from(document.querySelectorAll("button.w-full.justify-start [title]"))
    .map((element) => element.getAttribute("title"))
    .filter((title): title is string => typeof title === "string")
}

describe("secure notes pagination", () => {
  it("enumerates beyond 100 transport pages when a smaller valid page size requires it", async () => {
    const total = 5_050
    const limit = 50
    const offsets = new Map<string, number>()
    const fetchPage = vi.fn(async (cursor: string | undefined): Promise<NoteListPage> => {
      const offset = cursor === undefined ? 0 : offsets.get(cursor)
      if (offset === undefined) throw new Error("unknown test cursor")
      const items = Array.from({ length: Math.min(limit, total - offset) }, (_, index) =>
        note(`dense_${offset + index + 1}`, `Dense ${offset + index + 1}`),
      )
      const nextOffset = offset + items.length
      const nextCursor = nextOffset < total ? cursorFor(`dense_${nextOffset}`) : undefined
      if (nextCursor) offsets.set(nextCursor, nextOffset)
      return { items, total, offset, limit, vaultRevision: TEST_REVISION, nextCursor }
    })

    const result = await readConsistentPageSet(fetchPage, 10_000)

    expect(result.loadedRows).toBe(total)
    expect(result.items).toHaveLength(total)
    expect(new Set(result.items.map((row) => row.id)).size).toBe(total)
    expect(fetchPage).toHaveBeenCalledTimes(Math.ceil(total / limit))
  })

  it("rejects a still-continuing chain at the derived engine page bound", async () => {
    let calls = 0
    const fetchPage = vi.fn(async (_cursor: string | undefined): Promise<NoteListPage> => {
      const offset = calls
      calls += 1
      const id = `runaway_${offset + 1}`
      return {
        items: [note(id, `Runaway ${offset + 1}`)],
        total: 10_000,
        offset,
        limit: 100,
        vaultRevision: TEST_REVISION,
        nextCursor: cursorFor(id),
      }
    })

    await expect(readConsistentPageSet(fetchPage, 10_000)).rejects.toMatchObject({
      reason: "no-progress",
    })
    expect(fetchPage).toHaveBeenCalledTimes(100)
  })

  async function expectPinRecovery(targetId: string, selectTarget: boolean) {
    const harness = generationBackedService()
    render(<SecureNotesScreen service={harness.service} />)
    expect(await screen.findByText("generation_001")).toBeInTheDocument()
    expect(screen.getByText("Showing 100 of 113 notes")).toBeInTheDocument()

    if (selectTarget) {
      fireEvent.click(screen.getByText(targetId))
      expect(document.querySelector('[aria-current="true"]')?.textContent).toContain(targetId)
    }

    // A second client commits the ordering mutation after this client has a
    // page-one cursor but before it consumes page two.
    harness.pin(targetId, true)
    fireEvent.click(screen.getByRole("button", { name: "Load more" }))

    await waitFor(() => expect(visibleListIds()).toEqual(harness.snapshotIds(false)))
    expect(harness.staleAttempts()).toBe(1)
    expect(visibleListIds()).toHaveLength(113)
    expect(new Set(visibleListIds()).size).toBe(113)
    expect(screen.getByText("Showing 113 of 113 notes")).toBeInTheDocument()
    expect(screen.getByRole("alert")).toHaveTextContent("rebuilt consistently")
    expect(visibleListIds()[0]).toBe(targetId)
    if (selectTarget) {
      expect(document.querySelector('[aria-current="true"]')?.textContent).toContain(targetId)
    }
  }

  it("rebuilds all 113 rows coherently when a second client pins the page-one boundary", async () => {
    await expectPinRecovery("generation_100", true)
  })

  it("rebuilds all 113 rows coherently when a second client pins a page-two note", async () => {
    await expectPinRecovery("generation_101", false)
  })

  it("rebuilds the live set without the boundary row when a second client archives it", async () => {
    const harness = generationBackedService()
    render(<SecureNotesScreen service={harness.service} />)
    expect(await screen.findByText("generation_001")).toBeInTheDocument()

    harness.archive("generation_100")
    fireEvent.click(screen.getByRole("button", { name: "Load more" }))

    await waitFor(() => expect(visibleListIds()).toEqual(harness.snapshotIds(false)))
    expect(harness.staleAttempts()).toBe(1)
    expect(visibleListIds()).toHaveLength(112)
    expect(visibleListIds()).not.toContain("generation_100")
    expect(new Set(visibleListIds()).size).toBe(112)
    expect(screen.getByText("Showing 112 of 112 notes")).toBeInTheDocument()
    expect(screen.getByRole("alert")).toHaveTextContent("rebuilt consistently")
  })

  it("keeps archived filters coherent and selects a valid fallback after a boundary restore", async () => {
    const harness = generationBackedService()
    for (let index = 1; index <= 113; index += 1) {
      harness.archive(`generation_${String(index).padStart(3, "0")}`)
    }
    render(<SecureNotesScreen service={harness.service} />)

    fireEvent.click(screen.getByRole("button", { name: "Archived" }))
    expect(await screen.findByText("generation_001")).toBeInTheDocument()
    expect(screen.getByText("Showing 100 of 113 notes")).toBeInTheDocument()
    fireEvent.click(screen.getByText("generation_100"))
    expect(document.querySelector('[aria-current="true"]')?.textContent).toContain("generation_100")

    harness.restore("generation_100")
    fireEvent.click(screen.getByRole("button", { name: "Load more" }))

    await waitFor(() => expect(visibleListIds()).toEqual(harness.snapshotIds(true)))
    expect(harness.staleAttempts()).toBe(1)
    expect(visibleListIds()).toHaveLength(112)
    expect(visibleListIds()).not.toContain("generation_100")
    expect(new Set(visibleListIds()).size).toBe(112)
    expect(screen.getByText("Showing 112 of 112 notes")).toBeInTheDocument()
    expect(screen.getByRole("alert")).toHaveTextContent("rebuilt consistently")
    const fallback = document.querySelector('[aria-current="true"]')
    expect(fallback).not.toBeNull()
    expect(fallback?.textContent).not.toContain("generation_100")
    expect(fallback?.textContent).toContain("generation_001")
  })

  it("shows the loaded count and appends the next page without duplicates", async () => {
    const { service, listPage } = pagedService()
    render(<SecureNotesScreen service={service} />)

    expect(await screen.findByText("Note 1")).toBeInTheDocument()
    expect(screen.getByText("Showing 100 of 113 notes")).toBeInTheDocument()
    expect(screen.queryByText("Aardvark runbook")).toBeNull()

    fireEvent.click(screen.getByRole("button", { name: "Load more" }))

    expect(await screen.findByText("Aardvark runbook")).toBeInTheDocument()
    expect(screen.getByText("Showing 113 of 113 notes")).toBeInTheDocument()
    expect(screen.queryByRole("button", { name: "Load more" })).toBeNull()
    expect(listPage).toHaveBeenNthCalledWith(2, expect.objectContaining({ cursor: cursorFor("note_100") }))
    expect(new Set(screen.getAllByText(/^Note \d+$/).map((row) => row.textContent)).size).toBe(112)
  })

  it("requests the sort from the engine on every page instead of sorting one page", async () => {
    const { service, listPage } = pagedService()
    render(<SecureNotesScreen service={service} />)
    await screen.findByText("Note 1")

    await userEvent.click(screen.getByRole("combobox", { name: "Sort notes" }))
    await userEvent.click(await screen.findByRole("option", { name: "Title" }))

    await waitFor(() => {
      expect(listPage).toHaveBeenLastCalledWith(expect.objectContaining({ sort: "title" }))
      expect(listPage.mock.lastCall?.[0]?.cursor).toBeUndefined()
    })

    fireEvent.click(screen.getByRole("button", { name: "Load more" }))
    await waitFor(() =>
      expect(listPage).toHaveBeenLastCalledWith(
        expect.objectContaining({ sort: "title", cursor: cursorFor("note_100") }),
      ),
    )
  })

  it("resets to the first page when the search filter changes", async () => {
    const { service, listPage } = pagedService()
    render(<SecureNotesScreen service={service} />)
    await screen.findByText("Note 1")
    fireEvent.click(screen.getByRole("button", { name: "Load more" }))
    await screen.findByText("Aardvark runbook")

    fireEvent.change(screen.getByLabelText("Search note titles"), {
      target: { value: "Aardvark" },
    })

    await waitFor(
      () =>
        expect(listPage).toHaveBeenLastCalledWith(
          expect.objectContaining({ query: "Aardvark", cursor: undefined }),
        ),
      { timeout: 2_000 },
    )
  })

  it("does not append a stale continuation after the filters change", async () => {
    let resolveContinuation: ((page: NoteListPage) => void) | undefined
    const listPage = vi.fn((request: { cursor?: string } = {}): Promise<NoteListPage> => {
      if (request.cursor === cursorFor("note_100")) {
        return new Promise((resolve) => {
          resolveContinuation = resolve
        })
      }
      return Promise.resolve({
        items: firstPage,
        total: 101,
        offset: 0,
        limit: 100,
        vaultRevision: TEST_REVISION,
        nextCursor: request.cursor ? cursorFor("fresh_cursor") : cursorFor("note_100"),
      })
    })
    const { service } = pagedService()
    service.listPage = listPage

    render(<SecureNotesScreen service={service} />)
    await screen.findByText("Note 1")
    fireEvent.click(screen.getByRole("button", { name: "Load more" }))
    await waitFor(() => expect(resolveContinuation).toBeDefined())

    // A filter change supersedes the continuation. The old page must not
    // append into the new result, and the new cursor must stay usable.
    fireEvent.change(screen.getByLabelText("Search note titles"), {
      target: { value: "fresh" },
    })
    await waitFor(() =>
      expect(listPage).toHaveBeenLastCalledWith(
        expect.objectContaining({ query: "fresh", cursor: undefined }),
      ),
    )
    resolveContinuation?.({
      items: [note("stale_note", "Stale note")],
      total: 101,
      offset: 100,
      limit: 100,
      vaultRevision: TEST_REVISION, nextCursor: cursorFor("stale_cursor"),
    })

    await waitFor(() => {
      expect(screen.queryByText("Stale note")).toBeNull()
      expect(screen.getByText("Showing 100 of 101 notes")).toBeInTheDocument()
      expect(screen.getByRole("button", { name: "Load more" })).toBeEnabled()
    })
  })

  it("applies search, pinned, folder, and tag filters to archived notes only", async () => {
    const folder = {
      id: "folder_archive",
      parentId: null,
      name: "Archive folder",
      path: "Archive folder",
      sortOrder: 0,
      credentialCount: 0,
      childCount: 0,
      revision: 0,
      createdAt: "2026-01-01T00:00:00.000Z",
      updatedAt: "2026-01-01T00:00:00.000Z",
    }
    const tag = {
      id: "tag_archive",
      name: "archive-tag",
      normalizedName: "archive-tag",
      usageCount: 0,
      noteUsageCount: 1,
      revision: 0,
      createdAt: "2026-01-01T00:00:00.000Z",
      updatedAt: "2026-01-01T00:00:00.000Z",
    }
    vi.mocked(invoke).mockImplementation(async (command: string) => {
      if (command === "folder_tree") return { items: [{ folder, children: [] }] }
      if (command === "tag_list") return { items: [tag] }
      return { items: [] }
    })

    const alpha = {
      ...note("archived_alpha", "Alpha archived"),
      folderId: folder.id,
      tags: [tag.name],
      tagIds: [tag.id],
      pinned: true,
    }
    const bravo = {
      ...note("archived_bravo", "Bravo archived"),
      folderId: "folder_other",
      tags: ["other-tag"],
      tagIds: ["tag_other"],
      pinned: false,
    }
    const live = note("live_alpha", "Alpha archived")
    const archivedRows = [alpha, bravo]
    const listArchivedPage = vi.fn(
      async (request: ArchivedNoteListRequest = {}): Promise<NoteListPage> => {
        const query = request.query?.toLowerCase() ?? ""
        const items = archivedRows.filter(
          (row) =>
            (!query || row.title.toLowerCase().includes(query)) &&
            (!request.pinnedOnly || row.pinned) &&
            (!request.folder || row.folderId === request.folder) &&
            (!request.tags?.length ||
              request.tags.every((tagName) => row.tags.includes(tagName))),
        )
        return { items, total: items.length, offset: 0, limit: 100, vaultRevision: TEST_REVISION }
      },
    )
    const listPage = vi.fn(
      async (request: ArchivedNoteListRequest = {}): Promise<NoteListPage> => {
        const query = request.query?.toLowerCase() ?? ""
        const items = [live].filter(
          (row) =>
            (!query || row.title.toLowerCase().includes(query)) &&
            (!request.pinnedOnly || row.pinned) &&
            (!request.folder || row.folderId === request.folder) &&
            (!request.tags?.length ||
              request.tags.every((tagName) => row.tags.includes(tagName))),
        )
        return { items, total: items.length, offset: 0, limit: 100, vaultRevision: TEST_REVISION }
      },
    )
    const { service } = pagedService()
    service.listPage = listPage
    service.listArchivedPage = listArchivedPage

    render(<SecureNotesScreen service={service} />)
    fireEvent.click(screen.getByRole("button", { name: "Archived" }))
    expect(await screen.findByText("Alpha archived")).toBeInTheDocument()
    expect(screen.getByText("Bravo archived")).toBeInTheDocument()
    expect(screen.getAllByText("Alpha archived")).toHaveLength(1)
    expect(screen.queryByText("Alpha archived", { selector: "[data-live]" })).toBeNull()

    fireEvent.change(screen.getByLabelText("Search note titles"), {
      target: { value: "Alpha archived" },
    })
    await waitFor(() => {
      expect(screen.getByText("Alpha archived")).toBeInTheDocument()
      expect(screen.queryByText("Bravo archived")).toBeNull()
      expect(listArchivedPage).toHaveBeenLastCalledWith(
        expect.objectContaining({ query: "Alpha archived", cursor: undefined }),
      )
    })

    fireEvent.change(screen.getByLabelText("Search note titles"), { target: { value: "" } })
    await waitFor(() => expect(screen.getByText("Bravo archived")).toBeInTheDocument())
    fireEvent.click(screen.getByRole("button", { name: "Pinned" }))
    await waitFor(() => {
      expect(screen.getByText("Alpha archived")).toBeInTheDocument()
      expect(screen.queryByText("Bravo archived")).toBeNull()
      expect(listArchivedPage).toHaveBeenLastCalledWith(
        expect.objectContaining({ pinnedOnly: true, cursor: undefined }),
      )
    })
    fireEvent.click(screen.getByRole("button", { name: "Pinned" }))

    await userEvent.click(screen.getByRole("button", { name: "Folder" }))
    await userEvent.click(await screen.findByRole("option", { name: "Archive folder" }))
    await waitFor(() => {
      expect(screen.getByText("Alpha archived")).toBeInTheDocument()
      expect(screen.queryByText("Bravo archived")).toBeNull()
      expect(listArchivedPage).toHaveBeenLastCalledWith(
        expect.objectContaining({ folder: folder.id, cursor: undefined }),
      )
    })
    await userEvent.click(screen.getByRole("button", { name: "Folder" }))
    await userEvent.click(await screen.findByRole("option", { name: "Vault root" }))

    await userEvent.click(screen.getByRole("combobox", { name: "Search or create tags" }))
    await userEvent.click(await screen.findByRole("option", { name: /archive-tag/ }))
    await waitFor(() => {
      expect(screen.getByText("Alpha archived")).toBeInTheDocument()
      expect(screen.queryByText("Bravo archived")).toBeNull()
      expect(listArchivedPage).toHaveBeenLastCalledWith(
        expect.objectContaining({ tags: [tag.name], cursor: undefined }),
      )
    })

    // The same visible filter state follows the view switch. The live note has
    // no matching tag, so it does not appear; archived rows never leak either.
    await userEvent.keyboard("{Escape}")
    await waitFor(() => expect(screen.queryByRole("listbox")).toBeNull())
    fireEvent.click(screen.getByRole("button", { name: "Archived" }))
    await waitFor(() => {
      expect(listPage).toHaveBeenLastCalledWith(
        expect.objectContaining({ tags: [tag.name], cursor: undefined }),
      )
      expect(screen.queryByText("Alpha archived")).toBeNull()
      expect(screen.getByText("No notes match these filters")).toBeInTheDocument()
    })

    // The archived view retains the same tag filter and still excludes the
    // live twin. Clearing filters restores both archived rows only.
    fireEvent.click(screen.getByRole("button", { name: "Archived" }))
    await waitFor(() => {
      expect(listArchivedPage).toHaveBeenLastCalledWith(
        expect.objectContaining({ tags: [tag.name], cursor: undefined }),
      )
      expect(screen.getAllByText("Alpha archived")).toHaveLength(1)
      expect(screen.queryByText("Bravo archived")).toBeNull()
    })
    fireEvent.click(screen.getByRole("button", { name: `Remove tag ${tag.name}` }))
    await waitFor(() => {
      expect(screen.getByText("Bravo archived")).toBeInTheDocument()
      expect(screen.getAllByText("Alpha archived")).toHaveLength(1)
    })
  })

  it("pages all 113 archived notes and sends full-set archived filters", async () => {
    const archivedFirstPage = Array.from({ length: 100 }, (_, index) =>
      note(`archived_${String(index + 1).padStart(3, "0")}`, `Archived ${index + 1}`),
    )
    const archivedSecondPage = [
      note("archived_101", "Aardvark archived runbook"),
      ...Array.from({ length: 12 }, (_, index) =>
        note(`archived_${String(index + 102).padStart(3, "0")}`, `Archived ${index + 102}`),
      ),
    ]
    const listArchivedPage = vi.fn(
      async (request: ArchivedNoteListRequest = {}): Promise<NoteListPage> => {
        if (!request.cursor) {
          return {
            items: archivedFirstPage,
            total: 113,
            offset: 0,
            limit: 100,
            vaultRevision: TEST_REVISION,
            nextCursor: cursorFor("archived_100"),
          }
        }
        return {
          items: archivedSecondPage,
          total: 113,
          offset: 100,
          limit: 100,
          vaultRevision: TEST_REVISION, nextCursor: undefined,
        }
      },
    )
    const { service, listPage } = pagedService()
    service.listArchivedPage = listArchivedPage

    render(<SecureNotesScreen service={service} />)
    await screen.findByText("Note 1")
    fireEvent.click(screen.getByRole("button", { name: "Archived" }))

    expect(await screen.findByText("Archived 1")).toBeInTheDocument()
    expect(screen.getByText("Showing 100 of 113 notes")).toBeInTheDocument()
    expect(screen.queryByText("Aardvark archived runbook")).toBeNull()
    expect(listPage).toHaveBeenCalledTimes(1)

    fireEvent.click(screen.getByRole("button", { name: "Load more" }))

    expect(await screen.findByText("Aardvark archived runbook")).toBeInTheDocument()
    expect(screen.getByText("Showing 113 of 113 notes")).toBeInTheDocument()
    expect(screen.queryByRole("button", { name: "Load more" })).toBeNull()
    expect(listArchivedPage).toHaveBeenNthCalledWith(
      2,
      expect.objectContaining({ cursor: cursorFor("archived_100"), sort: "updated" }),
    )
    expect(
      new Set(screen.getAllByText(/^Archived \d+$/).map((row) => row.textContent)).size,
    ).toBe(112)

    fireEvent.click(screen.getByRole("button", { name: "Pinned" }))

    await waitFor(
      () =>
        expect(listArchivedPage).toHaveBeenLastCalledWith(
          expect.objectContaining({ pinnedOnly: true, cursor: undefined }),
        ),
      { timeout: 2_000 },
    )

    fireEvent.change(screen.getByLabelText("Search note titles"), {
      target: { value: "Aardvark" },
    })

    await waitFor(
      () =>
        expect(listArchivedPage).toHaveBeenLastCalledWith(
          expect.objectContaining({
            query: "Aardvark",
            pinnedOnly: true,
            cursor: undefined,
            sort: "updated",
          }),
        ),
      { timeout: 2_000 },
    )
  })
})
