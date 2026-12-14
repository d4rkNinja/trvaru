import { invoke as tauriInvoke, isTauri } from "@tauri-apps/api/core"

/**
 * Update types, persisted preferences, and the updater IPC service.
 * Kept free of components so updates.tsx stays component-only for
 * React Fast Refresh.
 */

export type UpdateMetadata = {
  version: string
  currentVersion: string
  date: string | null
  notes: string | null
  target: string
  downloadUrl: string
  downloadSize: number | null
}

export type UpdaterStatus = {
  currentVersion: string
  applicationName: string
  identifier: string
  releaseChannel: string
  buildProfile: string
  targetOs: string
  targetArch: string
  installerKind: string
  selfUpdatable: boolean
  updatePackageKind?: string | null
  packageCompatible?: boolean
  manualDownloadUrl?: string | null
  configured: boolean
  updateFeed?: string | null
  phase: "idle" | "checking" | "available" | "downloading" | "downloaded" | "installing" | "restart-required" | "error"
  checkState: "not-checked" | "checking" | "up-to-date" | "update-available" | "check-failed"
  lastAttemptAt: string | null
  lastCheckedAt: string | null
  lastError: string | null
  update: UpdateMetadata | null
  downloaded: boolean
  downloadedBytes: number
  totalBytes: number | null
  activeExecutions: number
  installerRestartBehavior: "automatic" | "manual"
  restartRequired: boolean
}

export type UpdatePreferences = {
  automaticallyCheck: boolean
  automaticallyDownload: boolean
  showReleaseNotes: boolean
  dismissedVersion: string | null
  acknowledgedWhatsNewVersion: string | null
  pendingWhatsNew: { version: string; notes: string | null; date: string | null } | null
}

const PREFERENCES_KEY = "trvaru.updates.v1"
const DEFAULT_PREFERENCES: UpdatePreferences = {
  automaticallyCheck: true,
  automaticallyDownload: false,
  showReleaseNotes: true,
  dismissedVersion: null,
  acknowledgedWhatsNewVersion: null,
  pendingWhatsNew: null,
}

export function loadUpdatePreferences(): UpdatePreferences {
  try {
    const raw = window.localStorage.getItem(PREFERENCES_KEY)
    if (!raw) return DEFAULT_PREFERENCES
    const parsed = JSON.parse(raw) as Partial<UpdatePreferences>
    return {
      automaticallyCheck: typeof parsed.automaticallyCheck === "boolean" ? parsed.automaticallyCheck : true,
      automaticallyDownload: typeof parsed.automaticallyDownload === "boolean" ? parsed.automaticallyDownload : false,
      showReleaseNotes: typeof parsed.showReleaseNotes === "boolean" ? parsed.showReleaseNotes : true,
      dismissedVersion: typeof parsed.dismissedVersion === "string" ? parsed.dismissedVersion : null,
      acknowledgedWhatsNewVersion: typeof parsed.acknowledgedWhatsNewVersion === "string" ? parsed.acknowledgedWhatsNewVersion : null,
      pendingWhatsNew:
        parsed.pendingWhatsNew && typeof parsed.pendingWhatsNew.version === "string"
          ? {
              version: parsed.pendingWhatsNew.version,
              notes: typeof parsed.pendingWhatsNew.notes === "string" ? parsed.pendingWhatsNew.notes : null,
              date: typeof parsed.pendingWhatsNew.date === "string" ? parsed.pendingWhatsNew.date : null,
            }
          : null,
    }
  } catch {
    return DEFAULT_PREFERENCES
  }
}

export function saveUpdatePreferences(preferences: UpdatePreferences) {
  window.localStorage.setItem(PREFERENCES_KEY, JSON.stringify(preferences))
}

async function invoke<T>(command: string): Promise<T> {
  if (!isTauri()) throw new Error("The Trvaru backend is not connected to this window.")
  return (await tauriInvoke(command)) as T
}

export const updaterService = {
  status: () => invoke<UpdaterStatus>("updater_status"),
  check: () => invoke<UpdaterStatus>("updater_check"),
  download: () => invoke<UpdaterStatus>("updater_download"),
  install: () => invoke<UpdaterStatus>("updater_install"),
  restart: () => invoke<void>("updater_restart"),
}

