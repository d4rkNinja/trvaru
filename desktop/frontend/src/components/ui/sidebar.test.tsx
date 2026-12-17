import { act, render, screen, waitFor } from "@testing-library/react"
import userEvent from "@testing-library/user-event"
import { afterEach, beforeEach, describe, expect, it } from "vitest"

import { Sidebar, SidebarProvider, useSidebar } from "./sidebar"

let listeners: Set<() => void>
const originalMatchMedia = window.matchMedia
const originalInnerWidth = window.innerWidth

function installMatchMedia() {
  listeners = new Set()
  window.matchMedia = ((query: string) => ({
    matches: false,
    media: query,
    onchange: null,
    addListener: () => {},
    removeListener: () => {},
    addEventListener: (_event: string, listener: () => void) => listeners.add(listener),
    removeEventListener: (_event: string, listener: () => void) => listeners.delete(listener),
    dispatchEvent: () => false,
  })) as unknown as typeof window.matchMedia
}

function resizeTo(width: number) {
  window.innerWidth = width
  act(() => {
    for (const listener of listeners) listener()
  })
}

function Toggle() {
  const { toggleSidebar } = useSidebar()
  return (
    <button type="button" onClick={toggleSidebar}>
      toggle
    </button>
  )
}

function renderShell() {
  return render(
    <SidebarProvider>
      <Sidebar>
        <div>navigation</div>
      </Sidebar>
      <Toggle />
      <button type="button">workspace action</button>
    </SidebarProvider>,
  )
}

beforeEach(() => {
  installMatchMedia()
  window.innerWidth = 1200
})

afterEach(() => {
  window.matchMedia = originalMatchMedia
  window.innerWidth = originalInnerWidth
})

describe("Sidebar drawer state", () => {
  it("starts the compact drawer closed after a wide-narrow-wide round trip", async () => {
    const user = userEvent.setup()
    renderShell()
    // Wide: the docked sidebar renders its navigation.
    expect(screen.getByText("navigation")).toBeInTheDocument()

    // Narrow: the drawer is closed until explicitly opened.
    resizeTo(760)
    expect(screen.queryByText("navigation")).toBeNull()
    await user.click(screen.getByRole("button", { name: "toggle" }))
    expect(await screen.findByText("navigation")).toBeInTheDocument()

    // Wide again, then narrow: the transient drawer must not reopen.
    resizeTo(1200)
    resizeTo(760)
    expect(screen.queryByText("navigation")).toBeNull()

    // Explicit open/close still works while the viewport stays compact.
    await user.click(screen.getByRole("button", { name: "toggle" }))
    expect(await screen.findByText("navigation")).toBeInTheDocument()
    await user.keyboard("{Escape}")
    await waitFor(() => expect(screen.queryByText("navigation")).toBeNull())
  })

  it("keeps focus on workspace content when the layout collapses", async () => {
    const user = userEvent.setup()
    renderShell()
    const action = screen.getByRole("button", { name: "workspace action" })
    await user.click(action)
    expect(document.activeElement).toBe(action)
    resizeTo(760)
    expect(document.activeElement).toBe(action)
  })
})
