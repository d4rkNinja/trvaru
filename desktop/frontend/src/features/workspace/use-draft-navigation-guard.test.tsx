import { useEffect, useState } from "react"
import { render, screen, waitFor } from "@testing-library/react"
import userEvent from "@testing-library/user-event"
import { describe, expect, it, vi } from "vitest"

import { useDraftNavigationGuard } from "./use-draft-navigation-guard"

/**
 * Minimal shell: a dirty notes screen, a Dashboard destination, and the guard
 * dialog wired exactly like App.tsx wires it.
 */
function GuardHarness({ save }: { save?: () => Promise<boolean> }) {
  const guard = useDraftNavigationGuard()
  const { setSaveHandler } = guard
  const [screenName, setScreenName] = useState<"notes" | "dashboard">("notes")
  const [draft, setDraft] = useState("draft text")
  const [dirty, setDirty] = useState(true)

  useEffect(() => {
    setSaveHandler(save ? { save, saveError: () => "the engine rejected the draft" } : null)
  }, [setSaveHandler, save])

  return (
    <div>
      <button
        type="button"
        onClick={() =>
          guard.request(dirty, { label: "Dashboard", run: () => setScreenName("dashboard") })
        }
      >
        Dashboard
      </button>
      <button type="button" onClick={() => setDirty(false)}>
        Mark saved
      </button>
      {screenName === "notes" ? (
        <textarea
          aria-label="Note draft"
          value={draft}
          onChange={(event) => setDraft(event.target.value)}
        />
      ) : (
        <p>dashboard screen</p>
      )}
      {guard.pending ? (
        <div role="dialog" aria-label="Unsaved changes">
          <p>{guard.pending.label}</p>
          {guard.error ? <p role="alert">{guard.error}</p> : null}
          <button type="button" onClick={guard.cancel}>
            Keep editing
          </button>
          <button type="button" onClick={guard.discard}>
            Discard draft
          </button>
          {guard.saveHandler ? (
            <button type="button" onClick={() => void guard.saveAndContinue()}>
              Save and switch
            </button>
          ) : null}
        </div>
      ) : null}
    </div>
  )
}

describe("draft navigation guard", () => {
  it("parks a dirty navigation and keeps the in-memory draft on Keep editing", async () => {
    render(<GuardHarness save={vi.fn(async () => true)} />)
    const draft = screen.getByLabelText("Note draft")
    await userEvent.clear(draft)
    await userEvent.type(draft, "unsaved secret")

    await userEvent.click(screen.getByRole("button", { name: "Dashboard" }))
    expect(screen.getByRole("dialog", { name: "Unsaved changes" })).toBeInTheDocument()
    // Nothing was navigated away or persisted before an explicit choice.
    expect(screen.getByLabelText("Note draft")).toHaveValue("unsaved secret")

    await userEvent.click(screen.getByRole("button", { name: "Keep editing" }))
    expect(screen.queryByRole("dialog", { name: "Unsaved changes" })).not.toBeInTheDocument()
    expect(screen.getByLabelText("Note draft")).toHaveValue("unsaved secret")
  })

  it("drops the draft only after an explicit Discard draft", async () => {
    render(<GuardHarness save={vi.fn(async () => true)} />)
    await userEvent.click(screen.getByRole("button", { name: "Dashboard" }))
    await userEvent.click(screen.getByRole("button", { name: "Discard draft" }))
    expect(await screen.findByText("dashboard screen")).toBeInTheDocument()
    expect(screen.queryByLabelText("Note draft")).not.toBeInTheDocument()
  })

  it("offers Save and switch only when the active screen exposes a save capability", async () => {
    render(<GuardHarness />)
    await userEvent.click(screen.getByRole("button", { name: "Dashboard" }))
    expect(screen.getByRole("dialog", { name: "Unsaved changes" })).toBeInTheDocument()
    expect(screen.queryByRole("button", { name: "Save and switch" })).not.toBeInTheDocument()
    expect(screen.getByRole("button", { name: "Discard draft" })).toBeInTheDocument()
  })

  it("saves through the screen and navigates only after the save confirms", async () => {
    const save = vi.fn(async () => true)
    render(<GuardHarness save={save} />)
    await userEvent.click(screen.getByRole("button", { name: "Dashboard" }))
    await userEvent.click(screen.getByRole("button", { name: "Save and switch" }))
    await waitFor(() => expect(screen.getByText("dashboard screen")).toBeInTheDocument())
    expect(save).toHaveBeenCalledTimes(1)
  })

  it("stays in the editor with the error visible when the save fails", async () => {
    const save = vi.fn(async () => false)
    render(<GuardHarness save={save} />)
    await userEvent.click(screen.getByRole("button", { name: "Dashboard" }))
    await userEvent.click(screen.getByRole("button", { name: "Save and switch" }))

    expect(await screen.findByRole("alert")).toHaveTextContent("the engine rejected the draft")
    expect(save).toHaveBeenCalledTimes(1)
    expect(screen.queryByText("dashboard screen")).not.toBeInTheDocument()
    expect(screen.getByRole("dialog", { name: "Unsaved changes" })).toBeInTheDocument()
    expect(screen.getByLabelText("Note draft")).toBeInTheDocument()
  })

  it("navigates immediately when the editor is clean", async () => {
    render(<GuardHarness save={vi.fn(async () => true)} />)
    await userEvent.click(screen.getByRole("button", { name: "Mark saved" }))
    await userEvent.click(screen.getByRole("button", { name: "Dashboard" }))
    expect(await screen.findByText("dashboard screen")).toBeInTheDocument()
    expect(screen.queryByRole("dialog", { name: "Unsaved changes" })).not.toBeInTheDocument()
  })
})
