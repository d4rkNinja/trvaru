import { useCallback, useRef, useState } from "react"

/**
 * Imperative save capability a workspace screen hands to the shell guard.
 * The shell never inspects editor internals; it only asks the active screen
 * to save and, on failure, for the message that screen already renders.
 */
export type DraftSaveHandler = {
  /** Persists the current draft. Resolves true only after the engine confirms. */
  save(): Promise<boolean>
  /** Message from the most recent failed save, or null when it succeeded. */
  saveError(): string | null
}

/** A navigation parked until the active editor draft is resolved. */
export type PendingNavigation = {
  /** Destination named in the guard dialog. */
  label: string
  /** Applies the navigation. Raw: it never re-enters the guard. */
  run(): void
}

const SAVE_FAILED_FALLBACK =
  "The draft could not be saved. Resolve the editor error or discard the draft."

/**
 * One guard for every navigation that can unmount a dirty editor.
 *
 * Screens keep drafts in memory and register an imperative save handler while
 * they can save. Navigation is then parked until the operator explicitly
 * keeps editing, discards the draft, or saves. Nothing is persisted without
 * that choice, and a navigation never runs before the engine confirms a save.
 */
export function useDraftNavigationGuard() {
  const [pending, setPending] = useState<PendingNavigation | null>(null)
  const [saveHandler, setSaveHandler] = useState<DraftSaveHandler | null>(null)
  const [busy, setBusy] = useState(false)
  const [error, setError] = useState<string | null>(null)
  const busyRef = useRef(false)

  /** Returns true when the navigation ran immediately. */
  const request = useCallback((dirty: boolean, navigation: PendingNavigation): boolean => {
    if (!dirty) {
      navigation.run()
      return true
    }
    setError(null)
    setPending(navigation)
    return false
  }, [])

  const cancel = useCallback(() => {
    if (busyRef.current) return
    setPending(null)
    setError(null)
  }, [])

  const discard = useCallback(() => {
    if (!pending || busyRef.current) return
    setPending(null)
    setError(null)
    pending.run()
  }, [pending])

  const saveAndContinue = useCallback(async () => {
    if (!pending || busyRef.current) return
    const handler = saveHandler
    if (!handler) return
    busyRef.current = true
    setBusy(true)
    setError(null)
    try {
      const saved = await handler.save()
      if (!saved) {
        setError(handler.saveError() ?? SAVE_FAILED_FALLBACK)
        return
      }
      setPending(null)
      pending.run()
    } catch (cause) {
      setError(cause instanceof Error ? cause.message : SAVE_FAILED_FALLBACK)
    } finally {
      busyRef.current = false
      setBusy(false)
    }
  }, [pending, saveHandler])

  return {
    pending,
    busy,
    error,
    saveHandler,
    setSaveHandler,
    request,
    cancel,
    discard,
    saveAndContinue,
  }
}
