import type { StorageService } from "../contracts"
import type { SettingsSectionId } from "@/features/settings-navigation"
import { SettingsScreen } from "./SettingsScreen"

type Props = {
  service: StorageService
  onProfileChanged: () => void
  onVaultChanged: (vaultId?: string) => void
  settingsSectionRequest?: {
    section: SettingsSectionId
    nonce: number
  } | null
}

/**
 * Backwards-compatible entry: Settings owns both vault storage and
 * appearance. Kept under the old name so existing imports keep working.
 */
export function StorageScreen(props: Props) {
  return <SettingsScreen {...props} />
}
