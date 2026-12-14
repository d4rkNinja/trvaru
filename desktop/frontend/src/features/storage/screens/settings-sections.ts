import { Database, Download, Folder, HardDrive, Info, Palette, UserRound } from "lucide-react"
import type { SettingsSectionId } from "@/features/settings-navigation"

/**
 * Settings section registry and scroll-spy helper. Kept free of
 * components so SettingsScreen.tsx stays component-only for React
 * Fast Refresh.
 */

export type SettingsSection = {
  id: SettingsSectionId
  label: string
  icon: typeof Database
}

/**
 * One long-form settings page: every section lives on a single scroll, in a
 * fixed order, with an in-page navigator instead of horizontal tabs.
 * `database` keeps its historic id so existing anchors and callers survive.
 */
export const SETTINGS_SECTIONS: SettingsSection[] = [
  { id: "database", label: "Storage & Database", icon: Database },
  { id: "workspace", label: "Workspace & Storage", icon: HardDrive },
  { id: "profiles", label: "Profiles", icon: UserRound },
  { id: "settings-vaults", label: "Vault Management", icon: Folder },
  { id: "settings-appearance", label: "Appearance", icon: Palette },
  { id: "settings-updates", label: "Updates", icon: Download },
  { id: "settings-about", label: "About", icon: Info },
]

/**
 * Nearest section to the scroll region's reading line. Sections above the
 * line are candidates; the last one reached wins, so the navigator tracks
 * the section currently being read rather than the first one on screen.
 */
export function nearestSectionId(
  tops: ReadonlyArray<{ id: string; top: number }>,
  line: number,
): string | null {
  let current: string | null = null
  for (const entry of tops) {
    if (entry.top <= line) current = entry.id
  }
  return current
}
