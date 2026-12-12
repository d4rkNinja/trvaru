import {
  Dialog,
  DialogContent,
  DialogDescription,
  DialogHeader,
  DialogTitle,
} from "@/components/ui/dialog"

/**
 * Platform modifier glyph for the running OS: ⌘K on macOS, Ctrl K elsewhere.
 * Read once from the user agent at render time; the titlebar trigger and the
 * application menu both use it so the affordance always matches the binding.
 */
export function modifierShortcut(key: string): string {
  const platform = typeof navigator !== "undefined" ? navigator.platform : ""
  const userAgent = typeof navigator !== "undefined" ? navigator.userAgent : ""
  const isMac = /mac/i.test(platform) || /macintosh|mac os x/i.test(userAgent)
  return isMac ? `⌘${key}` : `Ctrl ${key}`
}

const SHORTCUTS: { keys: string; action: string }[] = [
  { keys: modifierShortcut("K"), action: "Command palette" },
  { keys: modifierShortcut("B"), action: "Toggle sidebar" },
  { keys: "Alt ← / →", action: "Project history back / forward" },
  { keys: "Esc", action: "Close menus and dialogs" },
]

/** Lists only bindings the shell actually registers; nothing here is decorative. */
export function KeyboardShortcutsDialog({
  open,
  onOpenChange,
}: {
  open: boolean
  onOpenChange: (open: boolean) => void
}) {
  return (
    <Dialog open={open} onOpenChange={onOpenChange}>
      <DialogContent className="sm:max-w-sm">
        <DialogHeader>
          <DialogTitle>Keyboard shortcuts</DialogTitle>
          <DialogDescription>Bindings registered by the Trvaru shell.</DialogDescription>
        </DialogHeader>
        <dl className="grid gap-2.5">
          {SHORTCUTS.map((shortcut) => (
            <div key={shortcut.action} className="flex items-center justify-between gap-4">
              <dt className="text-sm text-muted-foreground">{shortcut.action}</dt>
              <dd>
                <kbd className="font-technical text-xs text-foreground">{shortcut.keys}</kbd>
              </dd>
            </div>
          ))}
        </dl>
      </DialogContent>
    </Dialog>
  )
}
