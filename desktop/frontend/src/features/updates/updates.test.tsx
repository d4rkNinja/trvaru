import { render, screen, waitFor } from "@testing-library/react"
import userEvent from "@testing-library/user-event"
import { beforeEach, describe, expect, it, vi } from "vitest"
import { invoke } from "@tauri-apps/api/core"

import { AboutTrvaruScreen, UpdatesProvider, UpdatesSettingsSection, UpdatesSummaryPanel } from "./updates"
import { loadUpdatePreferences, type UpdateMetadata, type UpdaterStatus } from "./update-preferences"
import { useUpdates } from "./updates-context"
import { KAVERIX_CHECK_UPDATES_EVENT } from "@/features/workspace/app-lifecycle"

vi.mock("@tauri-apps/api/core", () => ({
  invoke: vi.fn(),
  isTauri: vi.fn(() => true),
}))

vi.mock("@tauri-apps/api/event", () => ({
  listen: vi.fn(async () => () => {}),
}))

const invokeMock = invoke as unknown as ReturnType<typeof vi.fn>

function updateMetadata(overrides: Partial<UpdateMetadata> = {}): UpdateMetadata {
  return {
    version: "0.2.0",
    currentVersion: "0.1.0-beta.1",
    date: "2026-12-11T00:00:00Z",
    notes: "Security and reliability improvements.",
    target: "windows-x86_64",
    downloadUrl: "https://github.com/d4rkNinja/trvaru/releases/download/v0.2.0/Trvaru_0.2.0_x64-setup.exe",
    downloadSize: 10_000_000,
    ...overrides,
  }
}

function updaterStatus(overrides: Partial<UpdaterStatus> = {}): UpdaterStatus {
  return {
    currentVersion: "0.1.0-beta.1",
    applicationName: "Trvaru",
    identifier: "app.trvaru.desktop",
    releaseChannel: "beta",
    buildProfile: "release",
    targetOs: "windows",
    targetArch: "x86_64",
    installerKind: "nsis",
    selfUpdatable: true,
    updatePackageKind: null,
    packageCompatible: true,
    manualDownloadUrl: null,
    configured: true,
    phase: "idle",
    checkState: "not-checked",
    lastAttemptAt: null,
    lastCheckedAt: null,
    lastError: null,
    update: null,
    downloaded: false,
    downloadedBytes: 0,
    totalBytes: null,
    activeExecutions: 0,
    installerRestartBehavior: "manual",
    restartRequired: false,
    ...overrides,
  }
}

function mockUpdaterIpc(status: UpdaterStatus) {
  invokeMock.mockImplementation(async (command: string) => {
    if (command === "updater_status") return status
    if (command === "updater_restart") return undefined
    throw new Error(`unexpected IPC command in updater test: ${command}`)
  })
}

function OpenUpdateControl() {
  const { openUpdateDialog } = useUpdates()
  return <button type="button" onClick={openUpdateDialog}>Open update</button>
}

function ManualCheckControl() {
  const { check } = useUpdates()
  return <button type="button" onClick={() => void check(true)}>Check now</button>
}

async function renderOpenedUpdateDialog(status: UpdaterStatus) {
  window.localStorage.setItem("trvaru.updates.v1", JSON.stringify({ automaticallyCheck: false }))
  mockUpdaterIpc(status)
  const user = userEvent.setup()
  render(
    <UpdatesProvider>
      <OpenUpdateControl />
    </UpdatesProvider>,
  )
  await waitFor(() => expect(invokeMock).toHaveBeenCalledWith("updater_status"))
  await user.click(screen.getByRole("button", { name: "Open update" }))
  return user
}

/**
 * The real Settings composition: the compact summary panel on top, the
 * detail section below. Tests that exercise the check action or the
 * status text render both, exactly as SettingsScreen mounts them.
 */
function renderSettingsUpdates() {
  const user = userEvent.setup()
  render(
    <UpdatesProvider>
      <UpdatesSummaryPanel />
      <UpdatesSettingsSection />
    </UpdatesProvider>,
  )
  return user
}

beforeEach(() => {
  invokeMock.mockReset()
  window.localStorage.clear()
})

describe("UpdatesProvider installer restart behavior", () => {
  it("explains automatic Windows installer restart instead of offering a dead restart action", async () => {
    await renderOpenedUpdateDialog(updaterStatus({
      targetOs: "windows",
      installerRestartBehavior: "automatic",
      phase: "downloaded",
      downloaded: true,
      downloadedBytes: 10_000_000,
      totalBytes: 10_000_000,
      update: updateMetadata(),
    }))

    expect(await screen.findByText(/close when installation starts and reopen automatically/i)).toBeInTheDocument()
    expect(screen.getByRole("button", { name: /install update/i })).toBeInTheDocument()
    expect(screen.queryByRole("button", { name: /restart trvaru/i })).not.toBeInTheDocument()
  })

  it("keeps an explicit restart action on platforms whose install operation returns", async () => {
    const user = await renderOpenedUpdateDialog(updaterStatus({
      targetOs: "linux",
      installerRestartBehavior: "manual",
      phase: "restart-required",
      restartRequired: true,
      update: updateMetadata({ target: "linux-x86_64" }),
    }))

    const restart = await screen.findByRole("button", { name: /restart trvaru/i })
    await user.click(restart)
    expect(invokeMock).toHaveBeenCalledWith("updater_restart")
  })
})

describe("UpdatesProvider update presentation", () => {
  it("opens release metadata after a manual check without exposing transport details", async () => {
    window.localStorage.setItem("trvaru.updates.v1", JSON.stringify({ automaticallyCheck: false }))
    const available = updaterStatus({
      phase: "available",
      update: updateMetadata(),
    })
    invokeMock.mockImplementation(async (command: string) => {
      if (command === "updater_status") return updaterStatus()
      if (command === "updater_check") return available
      throw new Error(`unexpected IPC command in manual-check test: ${command}`)
    })

    const user = userEvent.setup()
    render(<UpdatesProvider><ManualCheckControl /></UpdatesProvider>)
    await user.click(await screen.findByRole("button", { name: "Check now" }))

    expect(await screen.findByText("Update available")).toBeInTheDocument()
    expect(screen.getByText("0.1.0-beta.1")).toBeInTheDocument()
    expect(screen.getByText("0.2.0")).toBeInTheDocument()
    expect(screen.getByText(/9\.5 MB/)).toBeInTheDocument()
    expect(screen.getByText(/Security and reliability improvements/)).toBeInTheDocument()
    expect(screen.getByRole("link", { name: /full changelog/i })).toHaveAttribute("href", "https://github.com/d4rkNinja/trvaru/releases")
  })

  it("renders update-available notes as safe Markdown in a scrollable region", async () => {
    await renderOpenedUpdateDialog(updaterStatus({
      phase: "available",
      update: updateMetadata({
        notes: "### Fixes\n\n- **Generator** no longer hangs\n- Use `trvaru generate`\n\n<img src=x onerror=alert(1)>",
      }),
    }))

    expect(await screen.findByRole("heading", { level: 3, name: "Fixes" })).toBeInTheDocument()
    expect(screen.getByText("Generator").tagName).toBe("STRONG")
    expect(screen.getByText("trvaru generate").tagName).toBe("CODE")
    expect(screen.getByText(/onerror=alert\(1\)/)).toBeInTheDocument()
    expect(document.querySelector("img")).toBeNull()
    const notes = screen.getByRole("region", { name: "Release notes" })
    expect(notes).toHaveClass("max-h-48")
    expect(notes).toHaveClass("overflow-y-auto")
    expect(screen.getByRole("link", { name: /full changelog/i })).toHaveAttribute(
      "href",
      "https://github.com/d4rkNinja/trvaru/releases",
    )
    expect(screen.getByRole("button", { name: /remind me later/i })).toBeInTheDocument()
    expect(screen.getByRole("button", { name: /download and install/i })).toBeInTheDocument()
  })

  it("disables installation while desktop-managed executions are active", async () => {
    await renderOpenedUpdateDialog(updaterStatus({
      phase: "available",
      update: updateMetadata(),
      activeExecutions: 2,
    }))

    expect(await screen.findByText(/2 managed executions are active/i)).toBeInTheDocument()
    expect(screen.getByRole("button", { name: /download and install/i })).toBeDisabled()
  })

  it("shows pending What's New once, renders safe Markdown, and persists acknowledgement", async () => {
    window.localStorage.setItem("trvaru.updates.v1", JSON.stringify({
      automaticallyCheck: false,
      showReleaseNotes: true,
      pendingWhatsNew: {
        version: "0.2.0",
        notes: "## Highlights\n\n- **Signed** updater improvements\n- Run `trvaru generate --length 1024` safely\n\n<script>alert(1)</script>",
        date: "2026-12-11T00:00:00Z",
      },
    }))
    mockUpdaterIpc(updaterStatus({ currentVersion: "0.2.0" }))

    const user = userEvent.setup()
    render(<UpdatesProvider><div /></UpdatesProvider>)

    expect(await screen.findByText(/What’s new in Trvaru 0\.2\.0/)).toBeInTheDocument()
    expect(screen.getByRole("heading", { level: 2, name: "Highlights" })).toBeInTheDocument()
    expect(screen.getByText("Signed").tagName).toBe("STRONG")
    expect(screen.getByText("trvaru generate --length 1024").tagName).toBe("CODE")
    expect(screen.getByText(/alert\(1\)/)).toBeInTheDocument()
    expect(document.querySelector("script")).toBeNull()
    const notes = screen.getByRole("region", { name: "Release notes" })
    expect(notes).toHaveClass("max-h-72")
    expect(notes).toHaveClass("overflow-y-auto")
    expect(screen.getByRole("link", { name: /complete changelog/i })).toHaveAttribute(
      "href",
      "https://github.com/d4rkNinja/trvaru/releases",
    )
    expect(screen.getByRole("button", { name: "Continue" })).toBeInTheDocument()
    await user.click(screen.getByRole("button", { name: "Continue" }))

    await waitFor(() => {
      const stored = JSON.parse(window.localStorage.getItem("trvaru.updates.v1") ?? "{}") as {
        acknowledgedWhatsNewVersion?: string
        pendingWhatsNew?: unknown
      }
      expect(stored.acknowledgedWhatsNewVersion).toBe("0.2.0")
      expect(stored.pendingWhatsNew).toBeNull()
    })
  })

  it("renders About while the initial updater status request is still pending", async () => {
    window.localStorage.setItem("trvaru.updates.v1", JSON.stringify({ automaticallyCheck: false }))
    let resolveStatus: (status: UpdaterStatus) => void = () => {}
    const pendingStatus = new Promise<UpdaterStatus>((resolve) => { resolveStatus = resolve })
    invokeMock.mockImplementation((command: string) => {
      if (command === "updater_status") return pendingStatus
      throw new Error(`unexpected IPC command in pending About test: ${command}`)
    })

    render(<UpdatesProvider><AboutTrvaruScreen /></UpdatesProvider>)
    expect(screen.getByText("Trvaru")).toBeInTheDocument()
    expect(screen.getByText(/Cargo\.lock and desktop\/frontend\/package-lock\.json/)).toBeInTheDocument()
    expect(screen.getByRole("button", { name: /check for updates/i })).toBeDisabled()

    resolveStatus(updaterStatus())
    await waitFor(() => expect(screen.getByRole("button", { name: /check for updates/i })).toBeEnabled())
  })

  it("recovers missing or malformed persisted preference fields to secure defaults", () => {
    window.localStorage.setItem("trvaru.updates.v1", JSON.stringify({
      automaticallyCheck: "yes",
      automaticallyDownload: true,
      showReleaseNotes: 1,
      pendingWhatsNew: { version: 42 },
    }))

    expect(loadUpdatePreferences()).toEqual({
      automaticallyCheck: true,
      automaticallyDownload: true,
      showReleaseNotes: true,
      dismissedVersion: null,
      acknowledgedWhatsNewVersion: null,
      pendingWhatsNew: null,
    })
  })

  it("keeps a preference toggle usable and reports a storage failure instead of claiming it was saved", async () => {
    window.localStorage.setItem("trvaru.updates.v1", JSON.stringify({ automaticallyCheck: false }))
    mockUpdaterIpc(updaterStatus())
    const user = userEvent.setup()
    render(<UpdatesProvider><UpdatesSettingsSection /></UpdatesProvider>)
    await waitFor(() => expect(invokeMock).toHaveBeenCalledWith("updater_status"))

    const toggle = screen.getByRole("switch", { name: "Automatically download updates" })
    expect(toggle).not.toBeChecked()

    const setItem = vi.spyOn(Storage.prototype, "setItem").mockImplementation(() => {
      throw new Error("QuotaExceededError")
    })
    try {
      await user.click(toggle)
      await waitFor(() => expect(toggle).toBeChecked())
      expect(
        await screen.findByText(/could not be saved on this device/i),
      ).toBeInTheDocument()
      expect(screen.queryByText(/preference (was|has been) saved/i)).not.toBeInTheDocument()
    } finally {
      setItem.mockRestore()
    }
  })

  it("checks automatically after startup without blocking initial rendering", async () => {
    vi.useFakeTimers()
    try {
      invokeMock.mockImplementation(async (command: string) => {
        if (command === "updater_status") return updaterStatus()
        if (command === "updater_check") return updaterStatus({ lastCheckedAt: "2026-12-11T01:00:00Z" })
        throw new Error(`unexpected IPC command in startup-check test: ${command}`)
      })

      render(<UpdatesProvider><div>Workspace ready</div></UpdatesProvider>)
      expect(screen.getByText("Workspace ready")).toBeInTheDocument()
      expect(invokeMock).not.toHaveBeenCalledWith("updater_check")

      await vi.advanceTimersByTimeAsync(2_500)
      expect(invokeMock).toHaveBeenCalledWith("updater_check")
    } finally {
      vi.useRealTimers()
    }
  })

  it("reports a failed check instead of claiming the installation is up to date", async () => {
    window.localStorage.setItem("trvaru.updates.v1", JSON.stringify({ automaticallyCheck: false }))
    mockUpdaterIpc(updaterStatus({
      checkState: "check-failed",
      lastAttemptAt: "2026-12-11T02:00:00Z",
      lastCheckedAt: null,
      lastError: "no update manifest was published for this channel at the configured feed",
    }))
    render(<UpdatesProvider><UpdatesSummaryPanel /><UpdatesSettingsSection /></UpdatesProvider>)
    await waitFor(() => expect(invokeMock).toHaveBeenCalledWith("updater_status"))
    expect(await screen.findByText("Check failed")).toBeInTheDocument()
    expect(screen.queryByText("Up to date")).not.toBeInTheDocument()
  })

  it("routes the application-menu and Settings checks through the same updater command", async () => {
    window.localStorage.setItem("trvaru.updates.v1", JSON.stringify({ automaticallyCheck: false }))
    invokeMock.mockImplementation(async (command: string) => {
      if (command === "updater_status") return updaterStatus()
      if (command === "updater_check") return updaterStatus({ lastCheckedAt: "2026-12-11T03:00:00Z" })
      throw new Error(`unexpected IPC command in check-routing test: ${command}`)
    })
    const user = renderSettingsUpdates()
    await waitFor(() => expect(invokeMock).toHaveBeenCalledWith("updater_status"))

    await user.click(screen.getByRole("button", { name: /check for updates/i }))
    await waitFor(() => expect(invokeMock).toHaveBeenCalledWith("updater_check"))

    invokeMock.mockClear()
    window.dispatchEvent(new CustomEvent(KAVERIX_CHECK_UPDATES_EVENT))
    await waitFor(() => expect(invokeMock).toHaveBeenCalledWith("updater_check"))
  })

  it("shows one accurate initial state and the real Beta channel", async () => {
    window.localStorage.setItem("trvaru.updates.v1", JSON.stringify({ automaticallyCheck: false }))
    mockUpdaterIpc(updaterStatus({ releaseChannel: "beta" }))
    renderSettingsUpdates()
    await waitFor(() => expect(invokeMock).toHaveBeenCalledWith("updater_status"))
    expect(await screen.findByText("Not checked")).toBeInTheDocument()
    expect(screen.getByText("Beta")).toBeInTheDocument()
    expect(screen.queryByText("Up to date")).not.toBeInTheDocument()
    expect(screen.queryByText(/check failed/i)).not.toBeInTheDocument()
  })

  it("keeps version, channel, and the check action above the result, last check, and preferences", async () => {
    window.localStorage.setItem("trvaru.updates.v1", JSON.stringify({ automaticallyCheck: false }))
    mockUpdaterIpc(updaterStatus({
      releaseChannel: "beta",
      checkState: "up-to-date",
      lastCheckedAt: "2026-12-11T04:00:00Z",
    }))
    renderSettingsUpdates()
    await waitFor(() => expect(invokeMock).toHaveBeenCalledWith("updater_status"))

    const version = await screen.findByText("0.1.0-beta.1")
    const channel = screen.getByText("Beta")
    const check = screen.getByRole("button", { name: /check for updates/i })
    const result = screen.getByRole("status")
    const lastCheck = screen.getByText(/Last successful check:/)
    const preference = screen.getByRole("switch", { name: "Automatically check for updates" })

    // Document order is the layout contract: identity and action first,
    // then the result, then supporting detail and preferences.
    const follows = (first: Element, second: Element) =>
      Boolean(first.compareDocumentPosition(second) & Node.DOCUMENT_POSITION_FOLLOWING)
    expect(follows(version, check)).toBe(true)
    expect(follows(channel, check)).toBe(true)
    expect(follows(check, result)).toBe(true)
    expect(follows(result, lastCheck)).toBe(true)
    expect(follows(lastCheck, preference)).toBe(true)
  })

  it("classifies a missing manifest (404) as Check failed and keeps Retry enabled", async () => {
    window.localStorage.setItem("trvaru.updates.v1", JSON.stringify({ automaticallyCheck: false }))
    const failure = "no update manifest was published for this channel at the configured feed"
    let current = updaterStatus({ releaseChannel: "beta" })
    invokeMock.mockImplementation(async (command: string) => {
      if (command === "updater_status") return current
      if (command === "updater_check") {
        current = updaterStatus({
          releaseChannel: "beta",
          checkState: "check-failed",
          lastAttemptAt: "2026-12-11T02:00:00Z",
          lastError: failure,
        })
        throw { message: failure }
      }
      throw new Error(`unexpected IPC command: ${command}`)
    })
    const user = renderSettingsUpdates()
    await waitFor(() => expect(invokeMock).toHaveBeenCalledWith("updater_status"))
    await user.click(screen.getByRole("button", { name: /check for updates/i }))
    expect(await screen.findByText("Check failed")).toBeInTheDocument()
    expect(screen.getByText(failure)).toBeInTheDocument()
    expect(screen.getByRole("button", { name: /retry/i })).toBeEnabled()
    expect(screen.queryByText("Up to date")).not.toBeInTheDocument()
    // The failed attempt must not masquerade as a successful check.
    expect(screen.getByText(/Last successful check: Never/i)).toBeInTheDocument()
  })

  it("classifies a timeout as Check failed", async () => {
    window.localStorage.setItem("trvaru.updates.v1", JSON.stringify({ automaticallyCheck: false }))
    const failure = "the update check timed out; retry when the connection is available"
    let current = updaterStatus({ releaseChannel: "beta" })
    invokeMock.mockImplementation(async (command: string) => {
      if (command === "updater_status") return current
      if (command === "updater_check") {
        current = updaterStatus({
          releaseChannel: "beta",
          checkState: "check-failed",
          lastAttemptAt: "2026-12-11T02:30:00Z",
          lastError: failure,
        })
        throw { message: failure }
      }
      throw new Error(`unexpected IPC command: ${command}`)
    })
    const user = renderSettingsUpdates()
    await waitFor(() => expect(invokeMock).toHaveBeenCalledWith("updater_status"))
    await user.click(screen.getByRole("button", { name: /check for updates/i }))
    expect(await screen.findByText("Check failed")).toBeInTheDocument()
    expect(screen.getByText(failure)).toBeInTheDocument()
  })

  it("retries after a failure and replaces the state with Up to date", async () => {
    window.localStorage.setItem("trvaru.updates.v1", JSON.stringify({ automaticallyCheck: false }))
    invokeMock.mockImplementation(async (command: string) => {
      if (command === "updater_status") {
        return updaterStatus({
          releaseChannel: "beta",
          checkState: "check-failed",
          lastError: "the update check timed out; retry when the connection is available",
        })
      }
      if (command === "updater_check") {
        return updaterStatus({
          releaseChannel: "beta",
          checkState: "up-to-date",
          lastAttemptAt: "2026-12-11T03:00:00Z",
          lastCheckedAt: "2026-12-11T03:00:00Z",
        })
      }
      throw new Error(`unexpected IPC command: ${command}`)
    })
    const user = renderSettingsUpdates()
    await user.click(await screen.findByRole("button", { name: /retry/i }))
    expect(await screen.findByText("Up to date")).toBeInTheDocument()
    expect(screen.queryByText("Check failed")).not.toBeInTheDocument()
    expect(screen.queryByRole("button", { name: /retry/i })).not.toBeInTheDocument()
  })

  it("shows only Up to date when a check succeeds with no update", async () => {
    window.localStorage.setItem("trvaru.updates.v1", JSON.stringify({ automaticallyCheck: false }))
    mockUpdaterIpc(updaterStatus({
      releaseChannel: "beta",
      checkState: "up-to-date",
      lastAttemptAt: "2026-12-11T04:00:00Z",
      lastCheckedAt: "2026-12-11T04:00:00Z",
    }))
    render(<UpdatesProvider><UpdatesSummaryPanel /></UpdatesProvider>)
    expect(await screen.findByText("Up to date")).toBeInTheDocument()
    expect(screen.queryByText(/check failed/i)).not.toBeInTheDocument()
  })

  it("shows Update available when a check finds a version", async () => {
    window.localStorage.setItem("trvaru.updates.v1", JSON.stringify({ automaticallyCheck: false }))
    mockUpdaterIpc(updaterStatus({
      releaseChannel: "beta",
      checkState: "update-available",
      update: updateMetadata(),
    }))
    render(<UpdatesProvider><UpdatesSummaryPanel /></UpdatesProvider>)
    expect(await screen.findByText("Update available: 0.2.0")).toBeInTheDocument()
    expect(screen.queryByText("Up to date")).not.toBeInTheDocument()
  })

  it("does not start a duplicate check while one is pending", async () => {
    window.localStorage.setItem("trvaru.updates.v1", JSON.stringify({ automaticallyCheck: false }))
    const pending = new Promise<UpdaterStatus>(() => undefined)
    invokeMock.mockImplementation(async (command: string) => {
      if (command === "updater_status") return updaterStatus({ releaseChannel: "beta" })
      if (command === "updater_check") return pending
      throw new Error(`unexpected IPC command: ${command}`)
    })
    const user = renderSettingsUpdates()
    await waitFor(() => expect(invokeMock).toHaveBeenCalledWith("updater_status"))
    const button = screen.getByRole("button", { name: /check for updates/i })
    await user.click(button)
    await user.click(button)
    expect(
      invokeMock.mock.calls.filter(([command]) => command === "updater_check"),
    ).toHaveLength(1)
  })
  it("never offers AppImage bytes to a Debian install and links a manual download", async () => {
    await renderOpenedUpdateDialog(updaterStatus({
      targetOs: "linux",
      installerKind: "deb",
      selfUpdatable: true,
      packageCompatible: false,
      updatePackageKind: "appimage",
      manualDownloadUrl: "https://github.com/d4rkNinja/trvaru/releases",
      update: updateMetadata({
        target: "linux-x86_64",
        downloadUrl: "https://github.com/d4rkNinja/trvaru/releases/download/v0.2.0/trvaru.AppImage",
      }),
    }))
    expect(await screen.findByText(/never substitutes one installer format/i)).toBeInTheDocument()
    expect(screen.getByRole("link", { name: /download installer/i })).toHaveAttribute(
      "href",
      "https://github.com/d4rkNinja/trvaru/releases",
    )
    expect(screen.getByRole("button", { name: /download and install/i })).toBeDisabled()
  })

  it("offers a matching Debian package to a Debian install", async () => {
    await renderOpenedUpdateDialog(updaterStatus({
      targetOs: "linux",
      installerKind: "deb",
      selfUpdatable: true,
      packageCompatible: true,
      updatePackageKind: "deb",
      update: updateMetadata({
        target: "linux-x86_64",
        downloadUrl: "https://github.com/d4rkNinja/trvaru/releases/download/v0.2.0/trvaru.deb",
      }),
    }))
    expect(screen.queryByText(/never substitutes one installer format/i)).not.toBeInTheDocument()
    expect(screen.getByRole("button", { name: /download and install/i })).toBeEnabled()
  })

  it("never offers MSI bytes to an NSIS install", async () => {
    await renderOpenedUpdateDialog(updaterStatus({
      targetOs: "windows",
      installerKind: "nsis",
      selfUpdatable: true,
      packageCompatible: false,
      updatePackageKind: "msi",
      manualDownloadUrl: "https://github.com/d4rkNinja/trvaru/releases",
      update: updateMetadata({
        target: "windows-x86_64",
        downloadUrl: "https://github.com/d4rkNinja/trvaru/releases/download/v0.2.0/trvaru.msi",
      }),
    }))
    expect(await screen.findByText(/never substitutes one installer format/i)).toBeInTheDocument()
    expect(screen.getByRole("link", { name: /download installer/i })).toHaveAttribute(
      "href",
      "https://github.com/d4rkNinja/trvaru/releases",
    )
    expect(screen.getByRole("button", { name: /download and install/i })).toBeDisabled()
  })
})

describe("UpdatesSummaryPanel compact states", () => {
  it("shows version, channel, and one status with the check action beside it", async () => {
    window.localStorage.setItem("trvaru.updates.v1", JSON.stringify({ automaticallyCheck: false }))
    mockUpdaterIpc(updaterStatus({
      releaseChannel: "beta",
      checkState: "up-to-date",
      lastCheckedAt: "2026-12-11T04:00:00Z",
    }))
    render(<UpdatesProvider><UpdatesSummaryPanel /></UpdatesProvider>)
    await waitFor(() => expect(invokeMock).toHaveBeenCalledWith("updater_status"))

    const version = await screen.findByText("0.1.0-beta.1")
    const channel = screen.getByText("Beta")
    const check = screen.getByRole("button", { name: /check for updates/i })
    const result = screen.getByRole("status")

    // Document order is the layout contract: identity and action first,
    // then the single status result.
    const follows = (first: Element, second: Element) =>
      Boolean(first.compareDocumentPosition(second) & Node.DOCUMENT_POSITION_FOLLOWING)
    expect(follows(version, check)).toBe(true)
    expect(follows(channel, check)).toBe(true)
    expect(follows(check, result)).toBe(true)

    expect(screen.getByText("Up to date")).toBeInTheDocument()
    expect(screen.queryByText(/check failed/i)).not.toBeInTheDocument()
    expect(screen.getByText(/Last successful check:/)).toBeInTheDocument()
  })

  it("shows the checking state while a check is in flight", async () => {
    window.localStorage.setItem("trvaru.updates.v1", JSON.stringify({ automaticallyCheck: false }))
    // The engine reports phase/checkState "checking" while a request is in
    // flight; the panel must surface that instead of any settled result.
    mockUpdaterIpc(updaterStatus({
      releaseChannel: "beta",
      phase: "checking",
      checkState: "checking",
    }))
    render(<UpdatesProvider><UpdatesSummaryPanel /></UpdatesProvider>)
    await waitFor(() => expect(invokeMock).toHaveBeenCalledWith("updater_status"))

    expect((await screen.findAllByText("Checking")).length).toBeGreaterThan(0)
    expect(screen.getByRole("button", { name: /checking/i })).toBeDisabled()
    expect(screen.queryByText("Up to date")).not.toBeInTheDocument()
    expect(screen.queryByText("Check failed")).not.toBeInTheDocument()
  })

  it("shows Check failed with Retry after a failure and never Up to date", async () => {
    window.localStorage.setItem("trvaru.updates.v1", JSON.stringify({ automaticallyCheck: false }))
    const failure = "no update manifest was published for this channel at the configured feed"
    let current = updaterStatus({ releaseChannel: "beta" })
    invokeMock.mockImplementation(async (command: string) => {
      if (command === "updater_status") return current
      if (command === "updater_check") {
        current = updaterStatus({
          releaseChannel: "beta",
          checkState: "check-failed",
          lastAttemptAt: "2026-12-11T02:00:00Z",
          lastError: failure,
        })
        throw { message: failure }
      }
      throw new Error(`unexpected IPC command in panel failure test: ${command}`)
    })
    const user = renderSettingsUpdates()
    await waitFor(() => expect(invokeMock).toHaveBeenCalledWith("updater_status"))

    await user.click(screen.getByRole("button", { name: /check for updates/i }))
    expect(await screen.findByText("Check failed")).toBeInTheDocument()
    // The full failure text lives once in the detail section below.
    expect(screen.getByText(failure)).toBeInTheDocument()
    expect(screen.queryByText("Up to date")).not.toBeInTheDocument()
    // The failed attempt is recorded separately and must not read as a
    // successful check.
    expect(screen.getByText(/Last successful check: Never/i)).toBeInTheDocument()
    expect(screen.getByText(/Last attempt:/)).toBeInTheDocument()

    // Retry fires the same updater command as the initial manual check.
    invokeMock.mockClear()
    await user.click(screen.getByRole("button", { name: /^retry$/i }))
    await waitFor(() => expect(invokeMock).toHaveBeenCalledWith("updater_check"))
  })

  it("replaces the failure with Up to date after a successful retry", async () => {
    window.localStorage.setItem("trvaru.updates.v1", JSON.stringify({ automaticallyCheck: false }))
    invokeMock.mockImplementation(async (command: string) => {
      if (command === "updater_status") {
        return updaterStatus({
          releaseChannel: "beta",
          checkState: "check-failed",
          lastError: "the update check timed out; retry when the connection is available",
        })
      }
      if (command === "updater_check") {
        return updaterStatus({
          releaseChannel: "beta",
          checkState: "up-to-date",
          lastAttemptAt: "2026-12-11T03:00:00Z",
          lastCheckedAt: "2026-12-11T03:00:00Z",
        })
      }
      throw new Error(`unexpected IPC command in panel retry test: ${command}`)
    })
    const user = renderSettingsUpdates()
    expect(await screen.findByText("Check failed")).toBeInTheDocument()

    await user.click(await screen.findByRole("button", { name: /^retry$/i }))
    expect(await screen.findByText("Up to date")).toBeInTheDocument()
    expect(screen.queryByText("Check failed")).not.toBeInTheDocument()
    expect(screen.queryByRole("button", { name: /^retry$/i })).not.toBeInTheDocument()
  })

  it("shows the available update without claiming to be up to date", async () => {
    window.localStorage.setItem("trvaru.updates.v1", JSON.stringify({ automaticallyCheck: false }))
    mockUpdaterIpc(updaterStatus({
      releaseChannel: "beta",
      checkState: "update-available",
      update: updateMetadata(),
    }))
    render(<UpdatesProvider><UpdatesSummaryPanel /></UpdatesProvider>)
    await waitFor(() => expect(invokeMock).toHaveBeenCalledWith("updater_status"))

    expect(await screen.findByText("Update available: 0.2.0")).toBeInTheDocument()
    expect(screen.getByRole("button", { name: /view update/i })).toBeInTheDocument()
    expect(screen.queryByText("Up to date")).not.toBeInTheDocument()
  })

  it("labels a manual upgrade Download installer, never Update now", async () => {
    window.localStorage.setItem("trvaru.updates.v1", JSON.stringify({ automaticallyCheck: false }))
    mockUpdaterIpc(updaterStatus({
      releaseChannel: "beta",
      configured: false,
      manualDownloadUrl: "https://github.com/d4rkNinja/trvaru/releases",
    }))
    render(<UpdatesProvider><UpdatesSummaryPanel /></UpdatesProvider>)
    await waitFor(() => expect(invokeMock).toHaveBeenCalledWith("updater_status"))

    expect(await screen.findByRole("link", { name: /download installer/i })).toHaveAttribute(
      "href",
      "https://github.com/d4rkNinja/trvaru/releases",
    )
    expect(screen.getByText("Not checked")).toBeInTheDocument()
    expect(screen.queryByText("Up to date")).not.toBeInTheDocument()
    expect(screen.queryByText(/update now/i)).not.toBeInTheDocument()
  })
})
