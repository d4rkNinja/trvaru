import { createContext, useContext } from "react"

import type { UpdatePreferences, UpdaterStatus } from "./update-preferences"

/**
 * Updates context and consumer hook. Kept free of components so
 * updates.tsx stays component-only for React Fast Refresh.
 */

export type ProgressEvent = {
  phase?: string
  state?: string
  downloadedBytes?: number
  totalBytes?: number | null
  error?: string
}

export type UpdatesContextValue = {
  status: UpdaterStatus | null
  preferences: UpdatePreferences
  progress: ProgressEvent | null
  error: string | null
  check: (manual?: boolean) => Promise<void>
  download: () => Promise<void>
  install: () => Promise<void>
  restart: () => Promise<void>
  openUpdateDialog: () => void
  updatePreferences: (patch: Partial<UpdatePreferences>) => void
  preferencesError: string | null
}

export const UpdatesContext = createContext<UpdatesContextValue | null>(null)

export function useUpdates(): UpdatesContextValue {
  const value = useContext(UpdatesContext)
  if (!value) throw new Error("useUpdates must be used inside UpdatesProvider")
  return value
}

