import { invoke, isTauri } from "@tauri-apps/api/core"
import { getCurrentWindow } from "@tauri-apps/api/window"

/**
 * Application-menu lifecycle actions.
 *
 * Reload Interface reloads only the webview (`window.reload()` in the
 * browser preview; the window's native reload in Tauri) and never touches
 * the Rust engine sessions beyond re-reading them. Relaunch and Quit go
 * through the guarded Rust commands: relaunch is refused while a managed
 * execution is active, and both arm the explicit-close gate before the
 * process exits. The unlocked session dies with the process — nothing is
 * carried into a relaunched process and no passphrase is persisted.
 *
 * Unsaved-change protection is the caller's job: the titlebar asks the
 * shell (via `KAVERIX_WORKSPACE_DIRTY_EVENT`) whether the workspace has an
 * open dirty editor and confirms before discarding.
 */

export const KAVERIX_WORKSPACE_DIRTY_EVENT = "kavrix:workspace-dirty"
export const KAVERIX_RELOAD_INTERFACE_EVENT = "kavrix:reload-interface"
export const KAVERIX_CHECK_UPDATES_EVENT = "kavrix:check-updates"
export const KAVERIX_OPEN_SHORTCUTS_EVENT = "kavrix:open-shortcuts"

export function requestWorkspaceDirtyCheck(): boolean {
  // The shell answers synchronously: it owns the dirty flag reported by the
  // credential/project/note editors and mirrors it onto this event's
  // `detail.dirty` before dispatch returns.
  const event = new CustomEvent<{ dirty: boolean }>(KAVERIX_WORKSPACE_DIRTY_EVENT, {
    detail: { dirty: false },
    cancelable: true,
  })
  window.dispatchEvent(event)
  return event.detail.dirty === true
}

export function requestInterfaceReload() {
  window.dispatchEvent(new CustomEvent(KAVERIX_RELOAD_INTERFACE_EVENT))
}

export function requestUpdatesCheck() {
  window.dispatchEvent(new CustomEvent(KAVERIX_CHECK_UPDATES_EVENT))
}

export function requestShortcutsDialog() {
  window.dispatchEvent(new CustomEvent(KAVERIX_OPEN_SHORTCUTS_EVENT))
}

function currentWindowOrNull() {
  if (!isTauri()) return null
  try {
    return getCurrentWindow()
  } catch {
    return null
  }
}

/**
 * Reloads only the frontend document; engine state is re-read on boot.
 *
 * Tauri's `Window`/`Webview` APIs expose no reload method in this API
 * version, so this uses the standard webview semantics: `location.reload()`
 * reloads the loaded document without restarting the process. The Rust
 * engine session is untouched (re-read on boot) and any unlocked state is
 * re-derived from the engine, never assumed.
 */
export async function reloadInterface(): Promise<void> {
  window.location.reload()
}

/** Restarts the desktop process into a fresh locked unlock screen. */
export async function relaunchApplication(): Promise<void> {
  if (isTauri()) {
    await invoke("desktop_request_relaunch")
    return
  }
  // Browser preview: there is no process to restart, so a full page reload
  // is the honest equivalent and never reports a fake restart.
  window.location.assign(window.location.href)
}

/** Exits the desktop process through the explicit-close gate. */
export async function quitApplication(): Promise<void> {
  if (isTauri()) {
    await invoke("desktop_request_quit").catch(() => undefined)
    const appWindow = currentWindowOrNull()
    if (appWindow) await appWindow.close().catch(() => undefined)
    return
  }
  // Browser preview: closing the tab/window is a browser decision.
  window.close()
}
