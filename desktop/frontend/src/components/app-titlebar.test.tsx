import { render, screen, waitFor } from "@testing-library/react"
import userEvent from "@testing-library/user-event"
import { afterEach, describe, expect, it, vi } from "vitest"

const windowMocks = vi.hoisted(() => ({
  tauri: false,
  minimize: vi.fn(),
  toggleMaximize: vi.fn(),
  close: vi.fn(),
  isMaximized: vi.fn(async () => false),
  onResized: vi.fn(async () => () => {}),
}))

vi.mock("@tauri-apps/api/window", () => ({
  getCurrentWindow: () => windowMocks,
}))
vi.mock("@tauri-apps/api/core", async (importOriginal) => {
  const actual = await importOriginal<typeof import("@tauri-apps/api/core")>()
  return { ...actual, isTauri: () => windowMocks.tauri }
})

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
  windowMocks.tauri = false
  windowMocks.isMaximized.mockResolvedValue(false)
  vi.restoreAllMocks()
})

describe("AppTitleBar", () => {
  it("renders the mark-only identity and theme toggle without window controls outside Tauri", () => {
    renderTitleBar()
    // The sidebar owns the Trvaru wordmark; the titlebar carries the mark
    // alone (duplicate-wordmark fix), decorative only.
    expect(screen.queryByText("Trvaru")).not.toBeInTheDocument()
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

  it("renders flush window captions with shared state classes under Tauri", async () => {
    windowMocks.tauri = true
    windowMocks.minimize.mockClear()
    windowMocks.toggleMaximize.mockClear()
    const user = userEvent.setup()
    renderTitleBar()

    const minimize = screen.getByRole("button", { name: "Minimize window" })
    const maximize = await screen.findByRole("button", { name: "Maximize window" })
    const close = screen.getByRole("button", { name: "Close window" })

    for (const caption of [minimize, maximize, close]) {
      // Full bar height, one token width, no border/radius chrome: the
      // hover fill must reach the window edges (regression: px-2 inset +
      // items-center auto height left floating inset rectangles).
      expect(caption.className).toContain("h-full")
      expect(caption.className).toContain("w-(--shell-caption-width)")
      expect(caption.className).toContain("border-0")
      expect(caption.className).not.toContain("rounded-")
      // Inset focus ring on a positioned element: an outer ring clips at
      // the window edge and under the next caption (regression: missing
      // `relative` made z-10 a no-op).
      expect(caption.className).toContain("relative")
      expect(caption.className).toContain("focus-visible:ring-inset")
      expect(caption.className).toContain("[&_svg]:pointer-events-none")
      expect(caption.className).toContain("cursor-pointer")
      expect(caption.className).toContain("outline-none")
    }
    expect(minimize.className).toContain("hover:bg-hover")
    expect(minimize.className).toContain("active:bg-pressed")
    expect(maximize.className).toContain("hover:bg-hover")
    expect(close.className).toContain("hover:bg-destructive")
    expect(close.className).toContain("hover:text-destructive-foreground")
    expect(close.className).not.toContain("hover:bg-hover")

    await user.click(minimize)
    expect(windowMocks.minimize).toHaveBeenCalledTimes(1)
    await user.click(maximize)
    expect(windowMocks.toggleMaximize).toHaveBeenCalledTimes(1)
  })

  it("shows a distinct two-rectangle restore glyph when maximized", async () => {
    windowMocks.tauri = true
    windowMocks.isMaximized.mockResolvedValue(true)
    renderTitleBar()

    const restore = await screen.findByRole("button", { name: "Restore window" })
    // Two offset rectangles in one glyph svg, never a single rotated
    // square (rotation of a square outline is invisible, so restore
    // would read as maximize).
    const glyph = restore.querySelector("svg")
    expect(glyph).not.toBeNull()
    expect(glyph?.querySelectorAll("path, rect")).toHaveLength(2)
    expect(glyph?.getAttribute("class") ?? "").not.toContain("rotate-")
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
      "Relaunch Trvaru",
      "Check for Updates",
      "Quit Trvaru",
      "Settings",
      "Appearance",
      "Keyboard Shortcuts",
      "Getting Started",
      "Documentation",
      "CLI Reference",
      "Report an Issue",
      "GitHub Repository",
      "About Trvaru",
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
      expect(screen.getByRole("menuitem", { name: /relaunch trvaru/i })).toBeInTheDocument(),
    )
    await user.click(screen.getByRole("menuitem", { name: /relaunch trvaru/i }))

    expect(await screen.findByText("Relaunch Trvaru?")).toBeInTheDocument()
    expect(screen.getByText(/discards the draft/i)).toBeInTheDocument()
    expect(screen.getByRole("button", { name: "Stay here" })).toBeInTheDocument()
    window.removeEventListener(KAVERIX_WORKSPACE_DIRTY_EVENT, answerDirty)
  })
})
