/**
 * Platform modifier glyph for the running OS: ⌘K on macOS, Ctrl K elsewhere.
 * Read once from the user agent at render time; the titlebar trigger and the
 * application menu both use it so the affordance always matches the binding.
 * Kept in a component-free module so KeyboardShortcutsDialog.tsx stays
 * component-only for React Fast Refresh.
 */
export function modifierShortcut(key: string): string {
  const platform = typeof navigator !== "undefined" ? navigator.platform : ""
  const userAgent = typeof navigator !== "undefined" ? navigator.userAgent : ""
  const isMac = /mac/i.test(platform) || /macintosh|mac os x/i.test(userAgent)
  return isMac ? `⌘${key}` : `Ctrl ${key}`
}
