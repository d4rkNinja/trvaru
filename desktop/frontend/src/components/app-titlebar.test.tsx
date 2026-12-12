import { render, screen, waitFor } from "@testing-library/react"
import userEvent from "@testing-library/user-event"
import { afterEach, describe, expect, it, vi } from "vitest"

import { APPEARANCE_STORAGE_KEY } from "@/features/appearance/config"
import { THEME_QUERY } from "@/features/appearance/context"
import { AppearanceProvider } from "@/features/appearance/provider"
import {
  KAVERIX_CHECK_UPDATES_EVENT,
  KAVERIX_OPEN_SHORTCUTS_EVENT,
  KAVERIX_WORKSPACE_DIRTY_EVENT,
} from "@/features/workspace/app-lifecycle"
import { AppTitleBar } from "./app-titlebar"

function renderTitleBar(onOpenCommand = vi.fn()) {
  return render(
    <AppearanceProvider>
      <AppTitleBar onOpenCommand={onOpenCommand} />
    </AppearanceProvider>,
  )
}

function mockSystemTheme(theme: "light" | "dark") {
  vi.spyOn(window, "matchMedia").mockImplementation(
    (query: string) =>
      ({
        matches: query === THEME_QUERY ? theme === "dark" : false,
        media: query,
        onchange: null,
        addListener: () => {},
        removeListener: () => {},
        addEventListener: () => {},
        removeEventListener: () => {},
        dispatchEvent: () => false,
      }) as MediaQueryList,
  )
}

afterEach(() => {
  vi.restoreAllMocks()
})

describe("AppTitleBar", () => {
  it("renders the mark-only identity and theme toggle without window controls outside Tauri", () => {
    renderTitleBar()
    // The sidebar owns the Kavrix wordmark; the titlebar carries the mark
    // alone (duplicate-wordmark fix), decorative only.
    expect(screen.queryByText("Kavrix")).not.toBeInTheDocument()
    expect(document.querySelector('[data-slot="titlebar-mark"]')).not.toBeNull()
    expect(screen.getByRole("button", { name: "Show notifications" })).toBeInTheDocument()
    expect(screen.getByRole("button", { name: "Application menu" })).toBeInTheDocument()
    expect(screen.getByRole("button", { name: "Switch to dark theme" })).toBeInTheDocument()
    expect(screen.queryByRole("button", { name: /window/i })).not.toBeInTheDocument()
  })

  it("turns a resolved system light theme into explicit dark, then explicit light", async () => {
    const user = userEvent.setup()
    renderTitleBar()

    expect(document.documentElement.dataset.theme).toBe("light")
    await user.click(screen.getByRole("button", { name: "Switch to dark theme" }))

    expect(document.documentElement.dataset.theme).toBe("dark")
    expect(document.documentElement.classList.contains("dark")).toBe(true)
    expect(JSON.parse(localStorage.getItem(APPEARANCE_STORAGE_KEY) ?? "{}").theme).toBe("dark")

    await user.click(screen.getByRole("button", { name: "Switch to light theme" }))
    expect(document.documentElement.dataset.theme).toBe("light")
    expect(document.documentElement.classList.contains("dark")).toBe(false)
    expect(JSON.parse(localStorage.getItem(APPEARANCE_STORAGE_KEY) ?? "{}").theme).toBe("light")
  })

  it("turns a resolved system dark theme into explicit light", async () => {
    const user = userEvent.setup()
    mockSystemTheme("dark")
    renderTitleBar()

    expect(document.documentElement.dataset.theme).toBe("dark")
    await user.click(screen.getByRole("button", { name: "Switch to light theme" }))

    expect(document.documentElement.dataset.theme).toBe("light")
    expect(document.documentElement.classList.contains("dark")).toBe(false)
    expect(JSON.parse(localStorage.getItem(APPEARANCE_STORAGE_KEY) ?? "{}").theme).toBe("light")
  })

  it("centers one command trigger in the bar and opens the palette from it", async () => {
    const user = userEvent.setup()
    const onOpenCommand = vi.fn()
    renderTitleBar(onOpenCommand)

    const trigger = screen.getByRole("button", { name: "Open command palette" })
    const center = trigger.closest('[data-slot="titlebar-command"]')
    expect(center).not.toBeNull()
    expect(center?.parentElement).toBe(trigger.closest("header"))
    await user.click(trigger)
    expect(onOpenCommand).toHaveBeenCalledTimes(1)
  })

  it("groups the application menu and fires shell events for updates and shortcuts", async () => {
    const user = userEvent.setup()
    const onCheckUpdates = vi.fn()
    const onOpenShortcuts = vi.fn()
    renderTitleBar()
    window.addEventListener(KAVERIX_CHECK_UPDATES_EVENT, onCheckUpdates)
    window.addEventListener(KAVERIX_OPEN_SHORTCUTS_EVENT, onOpenShortcuts)

    const menuButton = screen.getByRole("button", { name: "Application menu" })
    menuButton.focus()
    await user.keyboard("{Enter}")
    await waitFor(() =>
      expect(screen.getByRole("menuitem", { name: /reload interface/i })).toBeInTheDocument(),
    )
    for (const label of [
      "Application",
      "Preferences",
      "Help & Support",
    ]) {
      expect(
        screen.getByText((_content, element) =>
          (element?.textContent ?? "").trim().toLowerCase() === label.toLowerCase()),
      ).toBeInTheDocument()
    }
    for (const label of [
      "Reload Interface",
      "Relaunch Kavrix",
      "Check for Updates",
      "Quit Kavrix",
      "Settings",
      "Appearance",
      "Keyboard Shortcuts",
      "Getting Started",
      "Documentation",
      "CLI Reference",
      "Report an Issue",
      "GitHub Repository",
      "About Kavrix",
    ]) {
      expect(screen.getByRole("menuitem", { name: new RegExp(label, "i") })).toBeInTheDocument()
    }

    await user.click(screen.getByRole("menuitem", { name: /check for updates/i }))
    expect(onCheckUpdates).toHaveBeenCalledTimes(1)

    const reopenButton = screen.getByRole("button", { name: "Application menu" })
    reopenButton.focus()
    await user.keyboard("{Enter}")
    await waitFor(() =>
      expect(screen.getByRole("menuitem", { name: /keyboard shortcuts/i })).toBeInTheDocument(),
    )
    await user.click(screen.getByRole("menuitem", { name: /keyboard shortcuts/i }))
    expect(onOpenShortcuts).toHaveBeenCalledTimes(1)
  })

  it("confirms before discarding a dirty workspace on relaunch", async () => {
    const user = userEvent.setup()
    renderTitleBar()
    const answerDirty = (event: Event) => {
      ;(event as CustomEvent<{ dirty: boolean }>).detail.dirty = true
    }
    window.addEventListener(KAVERIX_WORKSPACE_DIRTY_EVENT, answerDirty)

    const relaunchButton = screen.getByRole("button", { name: "Application menu" })
    relaunchButton.focus()
    await user.keyboard("{Enter}")
    await waitFor(() =>
      expect(screen.getByRole("menuitem", { name: /relaunch kavrix/i })).toBeInTheDocument(),
    )
    await user.click(screen.getByRole("menuitem", { name: /relaunch kavrix/i }))

    expect(await screen.findByText("Relaunch Kavrix?")).toBeInTheDocument()
    expect(screen.getByText(/discards the draft/i)).toBeInTheDocument()
    expect(screen.getByRole("button", { name: "Stay here" })).toBeInTheDocument()
    window.removeEventListener(KAVERIX_WORKSPACE_DIRTY_EVENT, answerDirty)
  })
})
