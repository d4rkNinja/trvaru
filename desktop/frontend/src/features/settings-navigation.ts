/**
 * Deep links into the single-page Settings screen.
 *
 * Settings is one long scroll now: a navigation request opens Settings and
 * scrolls the target section into view. The ids match the section anchors
 * on the page; `database` keeps its historic value so existing callers
 * (titlebar menu, version surfaces) keep working unchanged.
 */
export type SettingsSectionId =
  | "database"
  | "workspace"
  | "profiles"
  | "settings-vaults"
  | "settings-appearance"
  | "settings-updates"
  | "settings-about"

/** Backwards-compatible alias for the pre-scroll tab contract. */
export type SettingsNavigationTab = SettingsSectionId

const SECTION_IDS: readonly SettingsSectionId[] = [
  "database",
  "workspace",
  "profiles",
  "settings-vaults",
  "settings-appearance",
  "settings-updates",
  "settings-about",
]

export function isSettingsSectionId(value: unknown): value is SettingsSectionId {
  return typeof value === "string" && (SECTION_IDS as readonly string[]).includes(value)
}

export const SETTINGS_NAVIGATION_EVENT = "trvaru:navigate-settings"
const PENDING_SETTINGS_SECTION_KEY = "trvaru.pending-settings-section.v1"

export function requestSettingsNavigation(tab: SettingsSectionId) {
  window.sessionStorage.setItem(PENDING_SETTINGS_SECTION_KEY, tab)
  window.dispatchEvent(new CustomEvent(SETTINGS_NAVIGATION_EVENT, { detail: { tab } }))
}

export function consumePendingSettingsNavigation(): SettingsSectionId | null {
  const value = window.sessionStorage.getItem(PENDING_SETTINGS_SECTION_KEY)
  window.sessionStorage.removeItem(PENDING_SETTINGS_SECTION_KEY)
  return isSettingsSectionId(value) ? value : null
}
