import * as React from "react"

const MOBILE_BREAKPOINT = 768

function subscribe(onStoreChange: () => void): () => void {
  const mql = window.matchMedia(`(max-width: ${MOBILE_BREAKPOINT - 1}px)`)
  mql.addEventListener("change", onStoreChange)
  return () => mql.removeEventListener("change", onStoreChange)
}

function getSnapshot(): boolean {
  return window.innerWidth < MOBILE_BREAKPOINT
}

function getServerSnapshot(): boolean {
  return false
}

/**
 * Whether the viewport is below the mobile breakpoint. Backed by
 * `useSyncExternalStore`, so the first render already carries the real
 * value (no post-mount correction render) and resizes stay in step.
 */
export function useIsMobile(): boolean {
  return React.useSyncExternalStore(subscribe, getSnapshot, getServerSnapshot)
}
// Docked sidebar <-> mobile sheet hand off where the docked rail becomes
// unusable: the Tauri window minimum is 760px, but a 256px docked sidebar
// would leave a 504px workspace at that size. Below 768px the sheet owns
// navigation and the workspace takes the full window width. Keep the
// sidebar's min-[48rem] display gate in step with this value.
