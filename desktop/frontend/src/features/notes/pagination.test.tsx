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

function pagedService() {
  const listPage = vi.fn(async (request: { cursor?: string } = {}): Promise<NoteListPage> => {
    if (!request.cursor) {
      return { items: firstPage, total: 104, offset: 0, limit: 100, nextCursor: "note_100" }
    }
    return {
      items: [
        oldest,
        note("note_102", "Note 102"),
        note("note_103", "Note 103"),
        note("note_104", "Note 104"),
      ],
      total: 104,
      offset: 100,
      limit: 100,
      nextCursor: undefined,
    }
  })
  const service: NoteService = {
    isBackendAvailable: () => true,
    list: vi.fn(async () => firstPage),
    listAll: vi.fn(async () => [...firstPage, oldest]),
    listPage,
    listArchived: vi.fn(async () => []),
    listArchivedPage: vi.fn(async () => ({ items: [], total: 0, offset: 0, limit: 100 })),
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

describe("secure notes pagination", () => {
  it("shows the loaded count and appends the next page without duplicates", async () => {
    const { service, listPage } = pagedService()
    render(<SecureNotesScreen service={service} />)

    expect(await screen.findByText("Note 1")).toBeInTheDocument()
    expect(screen.getByText("Showing 100 of 104 notes")).toBeInTheDocument()
    expect(screen.queryByText("Aardvark runbook")).toBeNull()

    fireEvent.click(screen.getByRole("button", { name: "Load more" }))

    expect(await screen.findByText("Aardvark runbook")).toBeInTheDocument()
    expect(screen.getByText("Showing 104 of 104 notes")).toBeInTheDocument()
    expect(screen.queryByRole("button", { name: "Load more" })).toBeNull()
    expect(listPage).toHaveBeenNthCalledWith(2, expect.objectContaining({ cursor: "note_100" }))
    expect(new Set(screen.getAllByText(/^Note \d+$/).map((row) => row.textContent)).size).toBe(103)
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
        expect.objectContaining({ sort: "title", cursor: "note_100" }),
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
      if (request.cursor === "note_100") {
        return new Promise((resolve) => {
          resolveContinuation = resolve
        })
      }
      return Promise.resolve({
        items: firstPage,
        total: 2,
        offset: 0,
        limit: 100,
        nextCursor: request.cursor ? "fresh_cursor" : "note_100",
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
      nextCursor: "stale_cursor",
    })

    await waitFor(() => {
      expect(screen.queryByText("Stale note")).toBeNull()
      expect(screen.getByText("Showing 100 of 2 notes")).toBeInTheDocument()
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
        return { items, total: items.length, offset: 0, limit: 100 }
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
        return { items, total: items.length, offset: 0, limit: 100 }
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

  it("pages all 101 archived notes and sends full-set archived filters", async () => {
    const archivedFirstPage = Array.from({ length: 100 }, (_, index) =>
      note(`archived_${String(index + 1).padStart(3, "0")}`, `Archived ${index + 1}`),
    )
    const oldestArchived = note("archived_101", "Aardvark archived runbook")
    const listArchivedPage = vi.fn(
      async (request: ArchivedNoteListRequest = {}): Promise<NoteListPage> => {
        if (!request.cursor) {
          return {
            items: archivedFirstPage,
            total: 101,
            offset: 0,
            limit: 100,
            nextCursor: "archived_100",
          }
        }
        return {
          items: [oldestArchived],
          total: 101,
          offset: 100,
          limit: 100,
          nextCursor: undefined,
        }
      },
    )
    const { service, listPage } = pagedService()
    service.listArchivedPage = listArchivedPage

    render(<SecureNotesScreen service={service} />)
    await screen.findByText("Note 1")
    fireEvent.click(screen.getByRole("button", { name: "Archived" }))

    expect(await screen.findByText("Archived 1")).toBeInTheDocument()
    expect(screen.getByText("Showing 100 of 101 notes")).toBeInTheDocument()
    expect(screen.queryByText("Aardvark archived runbook")).toBeNull()
    expect(listPage).toHaveBeenCalledTimes(1)

    fireEvent.click(screen.getByRole("button", { name: "Load more" }))

    expect(await screen.findByText("Aardvark archived runbook")).toBeInTheDocument()
    expect(screen.getByText("Showing 101 of 101 notes")).toBeInTheDocument()
    expect(screen.queryByRole("button", { name: "Load more" })).toBeNull()
    expect(listArchivedPage).toHaveBeenNthCalledWith(
      2,
      expect.objectContaining({ cursor: "archived_100", sort: "updated" }),
    )
    expect(
      new Set(screen.getAllByText(/^Archived \d+$/).map((row) => row.textContent)).size,
    ).toBe(100)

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
