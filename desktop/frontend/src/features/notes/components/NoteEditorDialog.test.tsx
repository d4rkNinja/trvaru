import { render, screen, waitFor, within } from "@testing-library/react"
import userEvent from "@testing-library/user-event"
import { describe, expect, it, vi } from "vitest"

import type { NoteMetadata, NoteMutationReceipt, NoteService } from "../contracts"
import { NoteEditorDialog } from "./NoteEditorDialog"

vi.mock("@tauri-apps/api/core", () => ({
  invoke: vi.fn(async () => ({ items: [] })),
  isTauri: vi.fn(() => true),
}))

function note(extra: Partial<NoteMetadata> = {}): NoteMetadata {
  return {
    id: "note_1",
    title: "Runbook",
    format: "markdown",
    sensitivity: "standard",
    tags: [],
    tagIds: [],
    pinned: false,
    revision: 2,
    createdAt: "2026-12-01T00:00:00Z",
    updatedAt: "2026-12-01T00:00:00Z",
    ...extra,
  }
}

function makeService(overrides: Partial<NoteService> = {}): NoteService {
  const receipt = async (): Promise<NoteMutationReceipt> => ({
    noteId: "note_1",
    noteRevision: 3,
    vaultRevision: 4,
  })
  return {
    isBackendAvailable: () => true,
    list: vi.fn(async () => []),
    listAll: vi.fn(async () => []),
    listPage: vi.fn(async () => ({ items: [], total: 0, offset: 0, limit: 100, vaultRevision: 4, nextCursor: undefined })),
    listArchived: vi.fn(async () => []),
    listArchivedPage: vi.fn(async () => ({ items: [], total: 0, offset: 0, limit: 100, vaultRevision: 4, nextCursor: undefined })),
    listForCredential: vi.fn(async () => []),
    create: vi.fn(receipt),
    update: vi.fn(receipt),
    reveal: vi.fn(async () => ""),
    copy: vi.fn(async () => {}),
    pin: vi.fn(receipt),
    unpin: vi.fn(receipt),
    remove: vi.fn(receipt),
    duplicate: vi.fn(receipt),
    historyList: vi.fn(async () => []),
    historyReveal: vi.fn(async () => ""),
    historyRestore: vi.fn(receipt),
    restoreArchived: vi.fn(receipt),
    ...overrides,
  }
}

function deferred<T>() {
  let resolve!: (value: T) => void
  let reject!: (reason?: unknown) => void
  const promise = new Promise<T>((res, rej) => {
    resolve = res
    reject = rej
  })
  return { promise, resolve, reject }
}

describe("NoteEditorDialog save and close", () => {
  it("blocks overlapping saves and shows the engine error inside the dialog", async () => {
    const pending = deferred<NoteMutationReceipt>()
    const update = vi.fn(() => pending.promise)
    const service = makeService({ update })
    const onClose = vi.fn()

    render(
      <NoteEditorDialog
        open
        service={service}
        existing={note()}
        initialContent="original body"
        onClose={onClose}
        onSaved={vi.fn()}
      />,
    )

    await userEvent.type(screen.getByLabelText("Content"), " edit")
    // The pane reports the draft as dirty, so closing asks before discarding.
    await userEvent.keyboard("{Escape}")

    const confirm = await screen.findByRole("alertdialog")
    const save = within(confirm).getByRole("button", { name: "Save and close" })
    const discard = within(confirm).getByRole("button", { name: "Discard draft" })

    await userEvent.click(save)

    await waitFor(() =>
      expect(within(confirm).getByRole("button", { name: "Saving…" })).toBeDisabled(),
    )
    expect(save).toBeDisabled()
    expect(discard).toBeDisabled()
    expect(within(confirm).getByRole("button", { name: "Keep editing" })).toBeDisabled()
    expect(update).toHaveBeenCalledTimes(1)

    // A second click while the first write is in flight must not start another
    // save with the same expected revision.
    await userEvent.click(save)
    expect(update).toHaveBeenCalledTimes(1)

    pending.reject(new Error("revision conflict"))

    expect(await within(confirm).findByText("revision conflict")).toBeInTheDocument()
    // The confirmation stays open so the operator can retry or cancel.
    expect(screen.getByRole("alertdialog")).toBeInTheDocument()
    expect(onClose).not.toHaveBeenCalled()
    await waitFor(() => expect(within(confirm).getByRole("button", { name: "Save and close" })).toBeEnabled())
    expect(within(confirm).getByRole("button", { name: "Discard draft" })).toBeEnabled()
  })
})
