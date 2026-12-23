import { act, render, screen, waitFor, within } from "@testing-library/react"
import userEvent from "@testing-library/user-event"
import { beforeAll, beforeEach, describe, expect, it, vi } from "vitest"

import { invoke } from "@tauri-apps/api/core"
import type { NoteMetadata, NoteService } from "./contracts"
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

beforeEach(() => {
  vi.mocked(invoke).mockImplementation(async () => ({ items: [] }))
})

function note(id: string, title: string, extra: Partial<NoteMetadata> = {}): NoteMetadata {
  return {
    id,
    title,
    format: "plain",
    sensitivity: "sensitive",
    tags: [],
    tagIds: [],
    pinned: false,
    revision: 2,
    createdAt: "2024-01-01T00:00:00.000Z",
    updatedAt: "2024-01-01T00:00:00.000Z",
    ...extra,
  }
}

function makeNoteService(notes: NoteMetadata[], overrides: Partial<NoteService> = {}): NoteService {
  return {
    isBackendAvailable: () => true,
    list: vi.fn(async () => notes),
    listAll: vi.fn(async () => notes),
    listPage: vi.fn(async () => ({ items: notes, total: notes.length, offset: 0, limit: 100, vaultRevision: 4, nextCursor: undefined })),
    listArchived: vi.fn(async () => [] as NoteMetadata[]),
    listArchivedPage: vi.fn(async () => ({ items: [], total: 0, offset: 0, limit: 100, vaultRevision: 4, nextCursor: undefined })),
    listForCredential: vi.fn(async () => notes),
    create: vi.fn(async () => ({ noteId: "note_new", noteRevision: 0, vaultRevision: 4 })),
    update: vi.fn(async () => ({ noteId: notes[0]?.id ?? "note_1", noteRevision: 3, vaultRevision: 4 })),
    reveal: vi.fn(async () => "secret content"),
    copy: vi.fn(async () => {}),
    pin: vi.fn(async () => ({ noteId: "note_1", noteRevision: 3, vaultRevision: 4 })),
    unpin: vi.fn(async () => ({ noteId: "note_1", noteRevision: 3, vaultRevision: 4 })),
    remove: vi.fn(async () => ({ noteId: "note_1", noteRevision: 3, vaultRevision: 4 })),
    duplicate: vi.fn(async () => ({ noteId: "note_copy", noteRevision: 0, vaultRevision: 5 })),
    historyList: vi.fn(async () => []),
    historyReveal: vi.fn(async () => "earlier content"),
    historyRestore: vi.fn(async () => ({ noteId: "note_1", noteRevision: 4, vaultRevision: 6 })),
    restoreArchived: vi.fn(async () => ({ noteId: "note_1", noteRevision: 4, vaultRevision: 6 })),
    ...overrides,
  }
}

async function renderAndOpen(service: NoteService, title: string) {
  render(<SecureNotesScreen service={service} />)
  await waitFor(() => expect(screen.getByText(title)).toBeInTheDocument())
  await userEvent.click(screen.getByText(title))
}

describe("sensitive edit authorization (security regression)", () => {
  it("does not load plaintext when Edit is clicked on a sensitive note", async () => {
    const service = makeNoteService([note("note_1", "Recovery procedure")])
    await renderAndOpen(service, "Recovery procedure")
    await userEvent.click(screen.getByRole("button", { name: "Edit" }))
    expect(service.reveal).not.toHaveBeenCalled()
    expect(screen.getByText("Edit sensitive note?")).toBeInTheDocument()
  })

  it("loads plaintext only after explicit confirmation", async () => {
    const service = makeNoteService([note("note_1", "Recovery procedure")])
    await renderAndOpen(service, "Recovery procedure")
    await userEvent.click(screen.getByRole("button", { name: "Edit" }))
    await userEvent.click(screen.getByRole("button", { name: "Edit note" }))
    await waitFor(() => expect(service.reveal).toHaveBeenCalledWith({ reference: "note_1", confirmed: true }))
    await waitFor(() => expect(screen.getByLabelText("Content")).toHaveValue("secret content"))
  })

  it("does not gate edits of standard notes", async () => {
    const service = makeNoteService([note("note_1", "Ops runbook", { sensitivity: "standard" })])
    await renderAndOpen(service, "Ops runbook")
    await userEvent.click(screen.getByRole("button", { name: "Edit" }))
    await waitFor(() => expect(service.reveal).toHaveBeenCalled())
    expect(screen.queryByText("Edit sensitive note?")).not.toBeInTheDocument()
  })
})

describe("sensitivity downgrade authorization (security regression)", () => {
  async function openSensitiveEditor(service: NoteService) {
    await renderAndOpen(service, "Recovery procedure")
    await userEvent.click(screen.getByRole("button", { name: "Edit" }))
    await userEvent.click(screen.getByRole("button", { name: "Edit note" }))
    await waitFor(() => expect(screen.getByLabelText("Content")).toHaveValue("secret content"))
  }

  it("refuses to silently save a downgrade and demands explicit approval", async () => {
    const service = makeNoteService([note("note_1", "Recovery procedure")])
    await openSensitiveEditor(service)
    await userEvent.click(screen.getByText("Sensitive content"))
    await userEvent.click(screen.getByRole("button", { name: "Save note" }))
    expect(service.update).not.toHaveBeenCalled()
    expect(screen.getByText("Remove sensitive protection?")).toBeInTheDocument()
  })

  it("sends confirmSensitivityDowngrade only after the operator confirms", async () => {
    const service = makeNoteService([note("note_1", "Recovery procedure")])
    await openSensitiveEditor(service)
    await userEvent.click(screen.getByText("Sensitive content"))
    await userEvent.click(screen.getByRole("button", { name: "Save note" }))
    await userEvent.click(screen.getByRole("button", { name: "Confirm downgrade" }))
    await waitFor(() =>
      expect(service.update).toHaveBeenCalledWith(expect.objectContaining({ confirmSensitivityDowngrade: true }))
    )
  })

  it("keep-sensitive cancels the downgrade without saving", async () => {
    const service = makeNoteService([note("note_1", "Recovery procedure")])
    await openSensitiveEditor(service)
    await userEvent.click(screen.getByText("Sensitive content"))
    await userEvent.click(screen.getByRole("button", { name: "Save note" }))
    await userEvent.click(screen.getByRole("button", { name: "Keep sensitive" }))
    expect(service.update).not.toHaveBeenCalled()
    expect(screen.queryByText("Remove sensitive protection?")).not.toBeInTheDocument()
  })
})

describe("editor plaintext lifecycle (security regression)", () => {
  /*
   * The workspace editor is a pane, not a modal: there is no Cancel button.
   * The pane's Close control routes through the same dirty guard. A
   * discarded draft must never repopulate a later editor session.
   */
  it("does not repopulate a new editor with a previously cancelled draft", async () => {
    const service = makeNoteService([note("note_1", "Recovery procedure")])
    render(<SecureNotesScreen service={service} />)
    await waitFor(() => expect(screen.getByText("Recovery procedure")).toBeInTheDocument())
    await userEvent.click(screen.getAllByRole("button", { name: "New note" })[0])
    const textarea = await screen.findByLabelText("Content")
    await userEvent.type(textarea, "draft secret text")
    await userEvent.click(screen.getByRole("button", { name: "Close" }))
    expect(screen.getByText("Unsaved note draft")).toBeInTheDocument()
    await userEvent.click(screen.getByRole("button", { name: "Discard draft" }))
    await userEvent.click(screen.getAllByRole("button", { name: "New note" })[0])
    const reopened = await screen.findByLabelText("Content")
    expect(reopened).toHaveValue("")
  })

  it("keeps the draft open when the discard guard is cancelled", async () => {
    const service = makeNoteService([note("note_1", "Recovery procedure")])
    render(<SecureNotesScreen service={service} />)
    await waitFor(() => expect(screen.getByText("Recovery procedure")).toBeInTheDocument())
    await userEvent.click(screen.getAllByRole("button", { name: "New note" })[0])
    const textarea = await screen.findByLabelText("Content")
    await userEvent.type(textarea, "draft secret text")
    await userEvent.click(screen.getByRole("button", { name: "Close" }))
    expect(screen.getByText("Unsaved note draft")).toBeInTheDocument()
    await userEvent.click(screen.getByRole("button", { name: "Keep editing" }))
    expect(screen.getByLabelText("Content")).toHaveValue("draft secret text")
  })

  it("drops the draft when the guard resolves via Discard draft", async () => {
    const service = makeNoteService([note("note_1", "Recovery procedure")])
    render(<SecureNotesScreen service={service} />)
    await waitFor(() => expect(screen.getByText("Recovery procedure")).toBeInTheDocument())
    await userEvent.click(screen.getAllByRole("button", { name: "New note" })[0])
    const textarea = await screen.findByLabelText("Content")
    await userEvent.type(textarea, "another secret draft")
    await userEvent.click(screen.getByRole("button", { name: "Close" }))
    await userEvent.click(screen.getByRole("button", { name: "Discard draft" }))
    await waitFor(() => expect(screen.queryByLabelText("Content")).not.toBeInTheDocument())
    expect(service.create).not.toHaveBeenCalled()
  })
})

describe("secure notes empty state", () => {
  it("offers the create action when no notes exist", async () => {
    render(<SecureNotesScreen service={makeNoteService([])} />)
    expect(await screen.findByText("No secure notes")).toBeInTheDocument()
    const empty = screen.getByText("No secure notes").closest("[data-slot='empty']")
    expect(empty).not.toBeNull()
    await userEvent.click(within(empty as HTMLElement).getByRole("button", { name: "New note" }))
    // The workspace opens the editor pane inline (no modal title); the
    // empty content editor with its title field is the create surface.
    expect(await screen.findByLabelText("Content")).toBeInTheDocument()
    expect(screen.getByLabelText("Title")).toBeInTheDocument()
  })

  it("distinguishes a filtered-empty list from a truly empty vault", async () => {
    /*
     * Title search is a server-side filter (the engine owns it); this mock
     * honors the query argument the way the engine does so the filtered
     * state is reachable. The assertion under test is the UI state split:
     * filtered-empty must offer Clear filters and never claim the vault is
     * empty.
     */
    const all = [note("note_1", "Recovery procedure")]
    const filterRows = (request: { query?: string } = {}) =>
      request.query ? all.filter((row) => row.title.toLowerCase().includes(request.query!.toLowerCase())) : all
    const service = makeNoteService(all, {
      list: vi.fn(async (request: { query?: string } = {}) => filterRows(request)),
      listPage: vi.fn(async (request: { query?: string } = {}) => {
        const rows = filterRows(request)
        return { items: rows, total: rows.length, offset: 0, limit: 100, vaultRevision: 4, nextCursor: undefined }
      }),
    })
    render(<SecureNotesScreen service={service} />)
    await waitFor(() => expect(screen.getByText("Recovery procedure")).toBeInTheDocument())
    const search = screen.getByPlaceholderText("Search note titles")
    await userEvent.type(search, "no-such-title")
    expect((await screen.findByText("No notes match these filters", undefined, { timeout: 3000 })).textContent).toContain("No notes match")
    expect(screen.queryByText("No secure notes")).not.toBeInTheDocument()
    await userEvent.click(screen.getByRole("button", { name: "Clear filters" }))
    await waitFor(() => expect(screen.getByText("Recovery procedure")).toBeInTheDocument())
  })
})

describe("draft handoff to the workspace guard", () => {
  type SaveHandler = { save(): Promise<boolean>; saveError(): string | null }

  async function openStandardEditor(
    service: NoteService,
    onSaveHandlerChange: (handler: SaveHandler | null) => void,
  ): Promise<SaveHandler> {
    render(<SecureNotesScreen service={service} onSaveHandlerChange={onSaveHandlerChange} />)
    await waitFor(() => expect(screen.getByText("Ops runbook")).toBeInTheDocument())
    await userEvent.click(screen.getByText("Ops runbook"))
    await userEvent.click(screen.getByRole("button", { name: "Edit" }))
    await waitFor(() => expect(screen.getByLabelText("Content")).toHaveValue("secret content"))
    return await waitFor(() => {
      const handler = latestHandler
      expect(handler).not.toBeNull()
      return handler as SaveHandler
    })
  }

  let latestHandler: SaveHandler | null = null
  beforeEach(() => {
    latestHandler = null
  })
  const register = (handler: SaveHandler | null) => {
    latestHandler = handler
  }

  it("hands the shell a real save that persists the draft and confirms", async () => {
    const service = makeNoteService([note("note_1", "Ops runbook", { sensitivity: "standard" })])
    const handler = await openStandardEditor(service, register)
    await userEvent.type(screen.getByLabelText("Content"), " updated")
    await expect(handler.save()).resolves.toBe(true)
    expect(service.update).toHaveBeenCalledWith(
      expect.objectContaining({ reference: "note_1", content: "secret content updated" }),
    )
    expect(handler.saveError()).toBeNull()
  })

  it("reports a failed save and keeps the draft in the editor", async () => {
    const service = makeNoteService([note("note_1", "Ops runbook", { sensitivity: "standard" })], {
      update: vi.fn(async () => {
        throw new Error("revision conflict")
      }),
    })
    const handler = await openStandardEditor(service, register)
    await userEvent.type(screen.getByLabelText("Content"), " updated")
    await expect(handler.save()).resolves.toBe(false)
    expect(handler.saveError()).toBe("revision conflict")
    expect(screen.getByLabelText("Content")).toHaveValue("secret content updated")
  })

  it("withdraws the save capability when the editor closes", async () => {
    const service = makeNoteService([note("note_1", "Ops runbook", { sensitivity: "standard" })])
    await openStandardEditor(service, register)
    await userEvent.click(screen.getByRole("button", { name: "Close" }))
    await waitFor(() => expect(latestHandler).toBeNull())
  })
})

describe("revealed note re-masking (security regression)", () => {
  const UNBREAKABLE = `token-${"A".repeat(300)}`
  const scenarios = [
    {
      format: "plain" as const,
      content: `first line\n${UNBREAKABLE}\nlast line`,
    },
    {
      format: "markdown" as const,
      content: `# Runbook\n\n${UNBREAKABLE}\n\n\`\`\`\ncode line one\ncode line two\n\`\`\`\n\nclosing paragraph`,
    },
  ]

  // jsdom has no layout; the container-width hook reads this rect. 600px is
  // the stacked layout, 800px the master-detail split.
  function mockWorkspaceWidth(width: number) {
    vi.spyOn(Element.prototype, "getBoundingClientRect").mockImplementation(function () {
      return {
        width,
        height: 600,
        top: 0,
        left: 0,
        right: width,
        bottom: 600,
        x: 0,
        y: 0,
        toJSON: () => ({}),
      } as DOMRect
    })
  }

  for (const width of [600, 800]) {
    it(`re-masks both formats by mouse and keyboard at a ${width}px workspace`, async () => {
      mockWorkspaceWidth(width)
      const user = userEvent.setup()
      for (const scenario of scenarios) {
        const service = makeNoteService([note("note_1", "Recovery procedure", { format: scenario.format })], {
          reveal: vi.fn(async () => scenario.content),
        })
        const { unmount } = render(<SecureNotesScreen service={service} />)
        await waitFor(() => expect(screen.getByText("Recovery procedure")).toBeInTheDocument())
        await user.click(screen.getByText("Recovery procedure"))

        // Keyboard path: reveal, then Tab/Enter on the header's Hide control.
        await user.click(screen.getByRole("button", { name: "Reveal content" }))
        await user.click(screen.getByRole("button", { name: "Reveal note" }))
        const marker = await screen.findByText(new RegExp(UNBREAKABLE))
        const hide = screen.getByRole("button", { name: "Hide content" })
        // The control lives in the fixed reader header, not the note body.
        expect(hide.closest("[data-slot='scroll-area-viewport']")).toBeNull()
        expect(marker.closest("[data-slot='scroll-area-viewport']")).not.toBeNull()
        if (scenario.format === "markdown") {
          expect(screen.getByText(/code line one/)).toBeInTheDocument()
        }
        hide.focus()
        expect(hide).toHaveFocus()
        await user.keyboard("{Enter}")
        await waitFor(() => expect(screen.queryByRole("button", { name: "Hide content" })).toBeNull())
        expect(screen.getByText("Content hidden")).toBeInTheDocument()
        await waitFor(() => expect(screen.getByRole("button", { name: "Reveal content" })).toHaveFocus())

        // Mouse path: a second reveal is required, then Hide re-masks again.
        await user.click(screen.getByRole("button", { name: "Reveal content" }))
        await user.click(screen.getByRole("button", { name: "Reveal note" }))
        await user.click(await screen.findByRole("button", { name: "Hide content" }))
        await waitFor(() => expect(screen.getByText("Content hidden")).toBeInTheDocument())
        expect(service.reveal).toHaveBeenCalledTimes(2)
        unmount()
      }
    })
  }

  it("auto-hides after the interval and a manual hide cancels the pending timer", async () => {
    const user = userEvent.setup()
    const service = makeNoteService([note("note_1", "Recovery procedure")])
    render(<SecureNotesScreen service={service} />)
    await waitFor(() => expect(screen.getByText("Recovery procedure")).toBeInTheDocument())
    await user.click(screen.getByText("Recovery procedure"))
    const setTimeoutSpy = vi.spyOn(window, "setTimeout")
    const clearTimeoutSpy = vi.spyOn(window, "clearTimeout")
    await user.click(screen.getByRole("button", { name: "Reveal content" }))
    await user.click(screen.getByRole("button", { name: "Reveal note" }))
    await waitFor(() => expect(screen.getByText("secret content")).toBeInTheDocument())

    const firstTimer = setTimeoutSpy.mock.calls.findIndex(([, delay]) => delay === 60_000)
    expect(firstTimer).toBeGreaterThanOrEqual(0)
    const firstTimerId = setTimeoutSpy.mock.results[firstTimer].value

    // Manual hide must cancel the pending auto-hide, not leave it to fire
    // against a later reveal.
    await user.click(screen.getByRole("button", { name: "Hide content" }))
    expect(clearTimeoutSpy).toHaveBeenCalledWith(firstTimerId)
    expect(screen.queryByText("secret content")).not.toBeInTheDocument()

    await user.click(screen.getByRole("button", { name: "Reveal content" }))
    await user.click(screen.getByRole("button", { name: "Reveal note" }))
    await waitFor(() => expect(screen.getByText("secret content")).toBeInTheDocument())
    const secondTimer = setTimeoutSpy.mock.calls.findIndex(([, delay], index) => delay === 60_000 && index > firstTimer)
    expect(secondTimer).toBeGreaterThanOrEqual(0)
    act(() => {
      ;(setTimeoutSpy.mock.calls[secondTimer][0] as () => void)()
    })
    expect(screen.queryByText("secret content")).not.toBeInTheDocument()
    expect(screen.getByText("Content hidden")).toBeInTheDocument()
    expect(screen.getByRole("button", { name: "Reveal content" })).toBeInTheDocument()
  })
})

