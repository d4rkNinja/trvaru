import { useEffect, useState } from "react"
import { invoke, isTauri } from "@tauri-apps/api/core"
import { getCurrentWindow } from "@tauri-apps/api/window"
import {
  CircleHelp,
  CodeXml,
  CornerUpLeft,
  ExternalLink,
  FileText,
  Info,
  Menu,
  Moon,
  Palette,
  Power,
  RefreshCw,
  Rocket,
  Search,
  Settings2,
  Sun,
  TriangleAlert,
} from "lucide-react"

import { BrandIcon } from "@/components/brand"
import {
  AlertDialog,
  AlertDialogAction,
  AlertDialogCancel,
  AlertDialogContent,
  AlertDialogDescription,
  AlertDialogFooter,
  AlertDialogHeader,
  AlertDialogTitle,
} from "@/components/ui/alert-dialog"
import { Button } from "@/components/ui/button"
import {
  DropdownMenu,
  DropdownMenuContent,
  DropdownMenuGroup,
  DropdownMenuItem,
  DropdownMenuLabel,
  DropdownMenuSeparator,
  DropdownMenuShortcut,
  DropdownMenuTrigger,
} from "@/components/ui/dropdown-menu"
import {
  Tooltip,
  TooltipContent,
  TooltipProvider,
  TooltipTrigger,
} from "@/components/ui/tooltip"
import { toast } from "@/components/ui/toast"
import { useColorTheme } from "@/features/appearance/hooks/use-color-theme"
import { NotificationsButton } from "@/features/notifications/NotificationsButton"
import { requestSettingsNavigation } from "@/features/settings-navigation"
import {
  quitApplication,
  relaunchApplication,
  reloadInterface,
  requestInterfaceReload,
  requestShortcutsDialog,
  requestUpdatesCheck,
  requestWorkspaceDirtyCheck,
} from "@/features/workspace/app-lifecycle"
import { modifierShortcut } from "@/features/workspace/keyboard-shortcuts"
import { cn } from "@/lib/utils"

/**
 * Native-style caption glyphs. Lucide's Square/Minus/X carry soft joins
 * and a 2px stroke at these sizes, which reads as soft/wired next to the
 * square shell. These are straight 1px strokes on a 10px grid — the same
 * geometry Windows uses for its own captions — and restore draws both
 * offset rectangles in one svg so the pair stays optically centered.
 */
function MinimizeGlyph() {
  return (
    <svg width="10" height="10" viewBox="0 0 10 10" aria-hidden="true" focusable="false">
      <path d="M1 5 H9" stroke="currentColor" strokeWidth="1" />
    </svg>
  )
}

function MaximizeGlyph() {
  return (
    <svg width="10" height="10" viewBox="0 0 10 10" aria-hidden="true" focusable="false">
      <rect x="1" y="1" width="8" height="8" fill="none" stroke="currentColor" strokeWidth="1" />
    </svg>
  )
}

function RestoreGlyph() {
  return (
    <svg width="11" height="11" viewBox="0 0 11 11" aria-hidden="true" focusable="false">
      <path d="M3.5 1 H10 V7.5" fill="none" stroke="currentColor" strokeWidth="1" />
      <rect x="1" y="3.5" width="7" height="7" fill="none" stroke="currentColor" strokeWidth="1" />
    </svg>
  )
}

function CloseGlyph() {
  return (
    <svg width="10" height="10" viewBox="0 0 10 10" aria-hidden="true" focusable="false">
      <path d="M1 1 L9 9 M9 1 L1 9" stroke="currentColor" strokeWidth="1" />
    </svg>
  )
}

/**
 * Window caption button (minimize / maximize / restore / close). Flush
 * native-caption geometry: full bar height, square corners, no border, and
 * edge-to-edge with the window so the hover fill reaches the top, right,
 * and bottom edges. The focus ring is inset because an outer ring would
 * clip at the window boundary; `relative` makes the ring paint above the
 * neighbouring captions instead of under them. Minimize/maximize share the
 * subtle neutral hover; close alone takes the solid destructive fill.
 */
function WindowCaptionButton({
  label,
  destructive = false,
  onClick,
  children,
}: {
  label: string
  destructive?: boolean
  onClick: () => void
  children: React.ReactNode
}) {
  return (
    <button
      type="button"
      aria-label={label}
      onClick={onClick}
      className={cn(
        "relative inline-flex h-full w-(--shell-caption-width) shrink-0 cursor-pointer items-center justify-center border-0 bg-transparent text-muted-foreground transition-colors duration-(--motion-instant) ease-(--ease-enter) outline-none select-none focus-visible:z-10 focus-visible:ring-2 focus-visible:ring-ring focus-visible:ring-inset focus-visible:outline-none motion-reduce:transition-none [&_svg]:pointer-events-none [&_svg]:shrink-0",
        destructive
          ? "hover:bg-destructive hover:text-destructive-foreground active:bg-destructive/85"
          : "hover:bg-hover hover:text-foreground active:bg-pressed active:text-foreground",
      )}
    >
      {children}
    </button>
  )
}

/** External destinations, matching the allowlisted opener URLs in the
 * Tauri capability file. Documentation and issue pages open in the system
 * browser; nothing here invents an in-app page. */
const EXTERNAL_LINKS = {
  gettingStarted: "https://trvaru.com/",
  documentation: "https://github.com/d4rkNinja/trvaru/tree/main-rust/docs",
  cliReference: "https://github.com/d4rkNinja/trvaru/tree/main-rust/docs",
  reportIssue: "https://github.com/d4rkNinja/trvaru/issues",
  repository: "https://github.com/d4rkNinja/trvaru",
} as const

type LifecycleAction = "reload" | "relaunch" | "quit"

function lifecycleErrorMessage(cause: unknown, fallback: string): string {
  if (cause && typeof cause === "object") {
    const record = cause as { message?: unknown; category?: unknown }
    if (typeof record.message === "string" && record.message.length > 0) return record.message
  }
  if (cause instanceof Error && cause.message.length > 0) return cause.message
  return fallback
}

/**
 * Global application bar, replacing the native caption on the undecorated
 * window.
 *
 * Three areas: brand + application menu (left), the centered command
 * palette trigger (always the horizontal center of the window, independent
 * of sidebar state), and notifications/theme/window controls (right). The
 * bar is a drag region; every interactive control opts out locally.
 */
export function AppTitleBar({
  className,
  commandOpen = false,
  onOpenCommand = () => {},
}: {
  className?: string
  /** Whether the shell's command palette is open (mirrors the trigger). */
  commandOpen?: boolean
  /** Opens the shell command palette centered in this bar. */
  onOpenCommand?: () => void
}) {
  // `isTauri()` is also true under the development IPC mock (preview.html),
  // which has no window plugin; resolve the window defensively so the
  // browser preview renders without window controls instead of crashing.
  const appWindow = (() => {
    if (!isTauri()) return null
    try {
      return getCurrentWindow()
    } catch {
      return null
    }
  })()
  const [maximized, setMaximized] = useState(false)
  const [pendingLifecycle, setPendingLifecycle] = useState<LifecycleAction | null>(null)
  const { theme, toggleTheme } = useColorTheme()
  const nextTheme = theme === "dark" ? "light" : "dark"
  const themeLabel = `Switch to ${nextTheme} theme`
  const commandShortcut = modifierShortcut("K")

  useEffect(() => {
    if (!appWindow) return
    let disposed = false
    const sync = () => {
      appWindow
        .isMaximized()
        .then((value) => {
          if (!disposed) setMaximized(value)
        })
        .catch(() => {})
    }
    sync()
    const unlisten = appWindow.onResized(sync)
    return () => {
      disposed = true
      unlisten.then((stop) => stop()).catch(() => {})
    }
  }, [appWindow])

  const act = (action: "minimize" | "toggle" | "close") => {
    if (!appWindow) return
    if (action === "minimize") void appWindow.minimize()
    else if (action === "toggle") void appWindow.toggleMaximize()
    else {
      // Explicit user close goes through the Rust lifecycle gate
      // (`desktop_request_close`) so implicit close requests can never
      // terminate the app silently. Only call the window close as a
      // fallback when IPC is unavailable (dev preview).
      void invoke("desktop_request_close").catch(() => {
        if (appWindow) void appWindow.close()
      })
    }
  }

  function requestLifecycle(action: LifecycleAction) {
    // Unsaved editor drafts live in the workspace; reloading or exiting
    // discards them. Ask the shell first and confirm explicitly instead of
    // destroying work silently.
    if (requestWorkspaceDirtyCheck()) {
      setPendingLifecycle(action)
      return
    }
    void runLifecycle(action)
  }

  async function runLifecycle(action: LifecycleAction) {
    try {
      if (action === "reload") {
        requestInterfaceReload()
        await reloadInterface()
      } else if (action === "relaunch") {
        await relaunchApplication()
      } else {
        await quitApplication()
      }
    } catch (cause) {
      toast.add({
        title:
          action === "reload"
            ? "The interface could not be reloaded"
            : action === "relaunch"
              ? "Trvaru could not be relaunched"
              : "Trvaru could not be quit",
        description: lifecycleErrorMessage(
          cause,
          "The engine reported no detail. The current session was left unchanged.",
        ),
      })
    }
  }

  const lifecycleCopy: Record<
    LifecycleAction,
    { title: string; description: string; confirm: string }
  > = {
    reload: {
      title: "Reload interface?",
      description:
        "The open editor has unsaved changes. Reloading the interface discards the draft; saved credentials and notes are unaffected.",
      confirm: "Discard and reload",
    },
    relaunch: {
      title: "Relaunch Trvaru?",
      description:
        "The open editor has unsaved changes. Relaunching discards the draft and locks the vault; saved data is unaffected.",
      confirm: "Discard and relaunch",
    },
    quit: {
      title: "Quit Trvaru?",
      description:
        "The open editor has unsaved changes. Quitting discards the draft; saved credentials and notes are unaffected.",
      confirm: "Discard and quit",
    },
  }

  return (
    <>
      <header
        data-tauri-drag-region
        onDoubleClick={() => act("toggle")}
        className={cn(
          "relative flex h-(--shell-titlebar-height) shrink-0 items-center gap-2 bg-background pr-0 pl-2 select-none",
          className,
        )}
      >
        {/* Left: brand identity and the grouped application menu. The
            sidebar header owns the Trvaru wordmark in the unlocked
            workspace; the titlebar mark covers locked/onboarding states
            where no sidebar exists, so the wordmark is never duplicated. */}
        <div className="flex min-w-0 flex-1 items-center gap-2">
          <div
            className="pointer-events-none flex items-center gap-2"
            data-slot="titlebar-mark"
            data-tauri-drag-region
          >
            <BrandIcon bare className="size-4 text-foreground" />
          </div>
          <DropdownMenu>
            <DropdownMenuTrigger
              render={
                <Button
                  type="button"
                  variant="ghost"
                  size="icon-sm"
                  aria-label="Application menu"
                  onDoubleClick={(event) => event.stopPropagation()}
                />
              }
            >
              <Menu aria-hidden="true" />
            </DropdownMenuTrigger>
            <DropdownMenuContent align="start" sideOffset={6} className="w-64">
              <DropdownMenuGroup>
                <DropdownMenuLabel>Application</DropdownMenuLabel>
                <DropdownMenuItem onClick={() => requestLifecycle("reload")}>
                  <RefreshCw aria-hidden="true" /> Reload Interface
                </DropdownMenuItem>
                <DropdownMenuItem onClick={() => requestLifecycle("relaunch")}>
                  <Rocket aria-hidden="true" /> Relaunch Trvaru
                </DropdownMenuItem>
                <DropdownMenuItem onClick={requestUpdatesCheck}>
                  <CornerUpLeft aria-hidden="true" /> Check for Updates
                </DropdownMenuItem>
                <DropdownMenuItem
                  variant="destructive"
                  onClick={() => requestLifecycle("quit")}
                >
                  <Power aria-hidden="true" /> Quit Trvaru
                </DropdownMenuItem>
              </DropdownMenuGroup>
              <DropdownMenuSeparator />
              <DropdownMenuGroup>
                <DropdownMenuLabel>Preferences</DropdownMenuLabel>
                <DropdownMenuItem onClick={() => requestSettingsNavigation("database")}>
                  <Settings2 aria-hidden="true" /> Settings
                </DropdownMenuItem>
                <DropdownMenuItem onClick={() => requestSettingsNavigation("settings-appearance")}>
                  <Palette aria-hidden="true" /> Appearance
                </DropdownMenuItem>
                <DropdownMenuItem onClick={requestShortcutsDialog}>
                  <FileText aria-hidden="true" /> Keyboard Shortcuts
                  <DropdownMenuShortcut>{commandShortcut}</DropdownMenuShortcut>
                </DropdownMenuItem>
              </DropdownMenuGroup>
              <DropdownMenuSeparator />
              <DropdownMenuGroup>
                <DropdownMenuLabel>Help &amp; Support</DropdownMenuLabel>
                <DropdownMenuItem
                  render={
                    <a
                      href={EXTERNAL_LINKS.gettingStarted}
                      target="_blank"
                      rel="noreferrer"
                    />
                  }
                >
                  <CircleHelp aria-hidden="true" /> Getting Started
                  <ExternalLink aria-hidden="true" className="ml-auto size-3.5" />
                </DropdownMenuItem>
                <DropdownMenuItem
                  render={
                    <a
                      href={EXTERNAL_LINKS.documentation}
                      target="_blank"
                      rel="noreferrer"
                    />
                  }
                >
                  <FileText aria-hidden="true" /> Documentation
                  <ExternalLink aria-hidden="true" className="ml-auto size-3.5" />
                </DropdownMenuItem>
                <DropdownMenuItem
                  render={
                    <a
                      href={EXTERNAL_LINKS.cliReference}
                      target="_blank"
                      rel="noreferrer"
                    />
                  }
                >
                  <FileText aria-hidden="true" /> CLI Reference
                  <ExternalLink aria-hidden="true" className="ml-auto size-3.5" />
                </DropdownMenuItem>
                <DropdownMenuItem
                  render={
                    <a
                      href={EXTERNAL_LINKS.reportIssue}
                      target="_blank"
                      rel="noreferrer"
                    />
                  }
                >
                  <TriangleAlert aria-hidden="true" /> Report an Issue
                  <ExternalLink aria-hidden="true" className="ml-auto size-3.5" />
                </DropdownMenuItem>
                <DropdownMenuItem
                  render={
                    <a
                      href={EXTERNAL_LINKS.repository}
                      target="_blank"
                      rel="noreferrer"
                    />
                  }
                >
                  <CodeXml aria-hidden="true" /> GitHub Repository
                  <ExternalLink aria-hidden="true" className="ml-auto size-3.5" />
                </DropdownMenuItem>
                <DropdownMenuItem onClick={() => requestSettingsNavigation("settings-about")}>
                  <Info aria-hidden="true" /> About Trvaru
                </DropdownMenuItem>
              </DropdownMenuGroup>
            </DropdownMenuContent>
          </DropdownMenu>
        </div>

        {/* Center: the one command palette trigger, pinned to the exact
            horizontal center of the window so it never moves with sidebar
            state, page navigation, or width changes. It is a control, not
            a drag surface. */}
        <div
          className="absolute top-1/2 left-1/2 -translate-x-1/2 -translate-y-1/2"
          data-slot="titlebar-command"
        >
          <Button
            type="button"
            variant="outline"
            size="search"
            className="w-56"
            onClick={onOpenCommand}
            onDoubleClick={(event) => event.stopPropagation()}
            aria-label="Open command palette"
            aria-expanded={commandOpen || undefined}
          >
            <Search aria-hidden="true" className="size-3.5" />
            <span className="flex-1 text-left text-xs">Command</span>
            <kbd className="font-technical text-micro text-muted-foreground">
              {commandShortcut}
            </kbd>
          </Button>
        </div>

        {/* Right: notifications, theme, and window controls. The cluster
            stretches to the full bar height and the captions own the
            window's right edge (the header carries no right inset), so
            hover fills reach the edges with no dead gap. */}
        <div className="flex flex-1 items-center justify-end gap-1">
          <NotificationsButton />
          <TooltipProvider delay={150}>
            <Tooltip>
              <TooltipTrigger
                render={
                  <Button
                    type="button"
                    variant="ghost"
                    size="icon-sm"
                    aria-label={themeLabel}
                    onClick={toggleTheme}
                    onDoubleClick={(event) => event.stopPropagation()}
                  />
                }
              >
                {theme === "dark" ? (
                  <Sun aria-hidden="true" />
                ) : (
                  <Moon aria-hidden="true" />
                )}
              </TooltipTrigger>
              <TooltipContent side="bottom">{themeLabel}</TooltipContent>
            </Tooltip>
          </TooltipProvider>
          {appWindow ? (
            <div
              className="flex h-full items-stretch"
              onDoubleClick={(event) => event.stopPropagation()}
            >
              <WindowCaptionButton
                label="Minimize window"
                onClick={() => act("minimize")}
              >
                <MinimizeGlyph />
              </WindowCaptionButton>
              <WindowCaptionButton
                label={maximized ? "Restore window" : "Maximize window"}
                onClick={() => act("toggle")}
              >
                {maximized ? <RestoreGlyph /> : <MaximizeGlyph />}
              </WindowCaptionButton>
              <WindowCaptionButton
                label="Close window"
                destructive
                onClick={() => act("close")}
              >
                <CloseGlyph />
              </WindowCaptionButton>
            </div>
          ) : null}
        </div>
      </header>

      <AlertDialog
        open={pendingLifecycle !== null}
        onOpenChange={(open) => {
          if (!open) setPendingLifecycle(null)
        }}
      >
        <AlertDialogContent>
          <AlertDialogHeader>
            <AlertDialogTitle>{pendingLifecycle ? lifecycleCopy[pendingLifecycle].title : ""}</AlertDialogTitle>
            <AlertDialogDescription>
              {pendingLifecycle ? lifecycleCopy[pendingLifecycle].description : ""}
            </AlertDialogDescription>
          </AlertDialogHeader>
          <AlertDialogFooter>
            <AlertDialogCancel>Stay here</AlertDialogCancel>
            <AlertDialogAction
              onClick={() => {
                const action = pendingLifecycle
                setPendingLifecycle(null)
                if (action) void runLifecycle(action)
              }}
            >
              {pendingLifecycle ? lifecycleCopy[pendingLifecycle].confirm : "Continue"}
            </AlertDialogAction>
          </AlertDialogFooter>
        </AlertDialogContent>
      </AlertDialog>
    </>
  )
}
