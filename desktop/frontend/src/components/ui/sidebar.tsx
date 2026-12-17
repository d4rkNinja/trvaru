import * as React from "react"
import { mergeProps } from "@base-ui/react/merge-props"
import { useRender } from "@base-ui/react/use-render"
import { cva, type VariantProps } from "class-variance-authority"
import { cn } from "@/lib/utils"

import { useIsMobile } from "@/hooks/use-mobile"
import { Button } from "@/components/ui/button"
import { Input } from "@/components/ui/input"
import { Separator } from "@/components/ui/separator"
import {
  Sheet,
  SheetContent,
  SheetDescription,
  SheetHeader,
  SheetTitle,
} from "@/components/ui/sheet"
import { Skeleton } from "@/components/ui/skeleton"
import {
  Tooltip,
  TooltipContent,
  TooltipTrigger,
} from "@/components/ui/tooltip"
import { PanelLeftIcon } from "lucide-react"

const SIDEBAR_STORAGE_KEY = "trvaru.sidebar.v1"
const SIDEBAR_WIDTH = "16rem"
const SIDEBAR_WIDTH_MOBILE = "18rem"
const SIDEBAR_WIDTH_ICON = "3.375rem"

/**
 * Collapsed-rail button recipe — one geometry for every icon-only control
 * in the rail (destinations, mode segments, vault identity, footer):
 * a 36px square (`--shell-nav-icon-size`, the same 36 the expanded rows
 * use), `rounded-control`, icon optically centered — the 18px glyph sits
 * in a 36px box with 9px breathing room on every side, and flex centering
 * keeps it dead-center in both axes. Resting state is borderless and
 * shadowless; hover is the flat `bg-hover` step, pressed `bg-pressed`,
 * active the shared `bg-selected` fill. Nothing here resizes on state:
 * hover/selected/focus never shift layout, and the only chrome is the
 * keyboard-visible inset ring. Rail glyphs render at `size-[18px]` so
 * rail and expanded icons share one visual weight.
 *
 * Consumed via the `group-data-[collapsible=icon]:` prefix so expanded
 * controls keep their own recipes. Callers needing the rail geometry on
 * a control that also has an expanded form (vault button, mode tabs,
 * collapse trigger) inline the same literal classes with that prefix —
 * the design lint requires static class strings it can check.
 */
const SIDEBAR_RAIL_BUTTON =
  "flex size-(--shell-nav-icon-size) shrink-0 items-center justify-center gap-0 rounded-control p-0 text-sidebar-foreground ring-sidebar-ring outline-hidden transition-colors duration-(--motion-instant) ease-(--ease-enter) motion-reduce:transition-none hover:bg-hover hover:text-selected-foreground focus-visible:ring-2 focus-visible:ring-offset-0 focus-visible:ring-inset active:bg-pressed active:text-selected-foreground disabled:pointer-events-none disabled:opacity-50 aria-disabled:pointer-events-none aria-disabled:opacity-50 data-active:bg-selected data-active:text-selected-foreground [&_svg]:size-[18px] [&_svg]:shrink-0 [&_svg]:pointer-events-none"
const SIDEBAR_KEYBOARD_SHORTCUT = "b"

/**
 * The collapse preference is vault-independent presentation state, so it
 * persists in localStorage like the appearance config. It is read before
 * first paint (in the state initializer) so a returning user never sees the
 * sidebar flash expanded and then collapse. Cookies are not readable in the
 * Tauri webview origin, which is why this no longer uses document.cookie.
 */
function readSidebarPreference(): boolean | undefined {
  try {
    const raw = window.localStorage.getItem(SIDEBAR_STORAGE_KEY)
    if (raw === null) return undefined
    const parsed = JSON.parse(raw) as { open?: unknown }
    return typeof parsed.open === "boolean" ? parsed.open : undefined
  } catch {
    return undefined
  }
}

function writeSidebarPreference(open: boolean) {
  try {
    window.localStorage.setItem(SIDEBAR_STORAGE_KEY, JSON.stringify({ open }))
  } catch {
    // Storage can be unavailable (private mode, quota). The preference is
    // presentation-only; failing to persist must never break the shell.
  }
}

type SidebarContextProps = {
  state: "expanded" | "collapsed"
  open: boolean
  setOpen: (open: boolean) => void
  openMobile: boolean
  setOpenMobile: (open: boolean) => void
  isMobile: boolean
  toggleSidebar: () => void
}

const SidebarContext = React.createContext<SidebarContextProps | null>(null)

function useSidebar() {
  const context = React.useContext(SidebarContext)
  if (!context) {
    throw new Error("useSidebar must be used within a SidebarProvider.")
  }

  return context
}

function SidebarProvider({
  defaultOpen = true,
  open: openProp,
  onOpenChange: setOpenProp,
  className,
  style,
  children,
  ...props
}: React.ComponentProps<"div"> & {
  defaultOpen?: boolean
  open?: boolean
  onOpenChange?: (open: boolean) => void
}) {
  const isMobile = useIsMobile()
  const [openMobile, setOpenMobile] = React.useState(false)

  // The mobile sheet is transient navigation, not the persisted sidebar
  // preference. A breakpoint change in either direction starts it closed, so
  // a drawer opened before widening can never reappear over the workspace and
  // the active tab and focus stay with the content.
  React.useEffect(() => {
    setOpenMobile(false)
  }, [isMobile])

  // This is the internal state of the sidebar.
  // We use openProp and setOpenProp for control from outside the component.
  // Without a controlled prop, the persisted preference wins over the
  // caller's default so the shell opens in the user's last layout.
  const [_open, _setOpen] = React.useState(
    () => openProp ?? readSidebarPreference() ?? defaultOpen,
  )
  const open = openProp ?? _open
  const setOpen = React.useCallback(
    (value: boolean | ((value: boolean) => boolean)) => {
      const openState = typeof value === "function" ? value(open) : value
      if (setOpenProp) {
        setOpenProp(openState)
      } else {
        _setOpen(openState)
      }

      // Persist the preference in the same vault-independent store as the
      // appearance config; presentation state never touches the vault.
      writeSidebarPreference(openState)
    },
    [setOpenProp, open]
  )

  // Helper to toggle the sidebar.
  const toggleSidebar = React.useCallback(() => {
    return isMobile ? setOpenMobile((open) => !open) : setOpen((open) => !open)
  }, [isMobile, setOpen, setOpenMobile])

  // Adds a keyboard shortcut to toggle the sidebar.
  React.useEffect(() => {
    const handleKeyDown = (event: KeyboardEvent) => {
      if (
        event.key === SIDEBAR_KEYBOARD_SHORTCUT &&
        (event.metaKey || event.ctrlKey)
      ) {
        event.preventDefault()
        toggleSidebar()
      }
    }

    window.addEventListener("keydown", handleKeyDown)
    return () => window.removeEventListener("keydown", handleKeyDown)
  }, [toggleSidebar])

  // We add a state so that we can do data-state="expanded" or "collapsed".
  // This makes it easier to style the sidebar with Tailwind classes.
  const state = open ? "expanded" : "collapsed"

  const contextValue = React.useMemo<SidebarContextProps>(
    () => ({
      state,
      open,
      setOpen,
      isMobile,
      openMobile,
      setOpenMobile,
      toggleSidebar,
    }),
    [state, open, setOpen, isMobile, openMobile, setOpenMobile, toggleSidebar]
  )

  return (
    <SidebarContext.Provider value={contextValue}>
      <div
        data-slot="sidebar-wrapper"
        style={
          {
            "--sidebar-width": SIDEBAR_WIDTH,
            "--sidebar-width-icon": SIDEBAR_WIDTH_ICON,
            ...style,
          } as React.CSSProperties
        }
        className={cn(
          "group/sidebar-wrapper flex min-h-full w-full has-data-[variant=inset]:bg-sidebar",
          className
        )}
        {...props}
      >
        {children}
      </div>
    </SidebarContext.Provider>
  )
}

function Sidebar({
  side = "left",
  variant = "sidebar",
  collapsible = "offcanvas",
  className,
  children,
  dir,
  ...props
}: React.ComponentProps<"div"> & {
  side?: "left" | "right"
  variant?: "sidebar" | "inset" | "flush"
  collapsible?: "offcanvas" | "icon" | "none"
}) {
  const { isMobile, state, openMobile, setOpenMobile } = useSidebar()

  if (collapsible === "none") {
    return (
      <div
        data-slot="sidebar"
        className={cn(
          "flex h-full w-(--sidebar-width) flex-col bg-sidebar text-sidebar-foreground",
          className
        )}
        {...props}
      >
        {children}
      </div>
    )
  }

  if (isMobile) {
    return (
      <Sheet open={openMobile} onOpenChange={setOpenMobile} {...props}>
        <SheetContent
          dir={dir}
          data-sidebar="sidebar"
          data-slot="sidebar"
          data-mobile="true"
          className="w-(--sidebar-width) bg-sidebar p-0 text-sidebar-foreground [&>button]:hidden"
          style={
            {
              "--sidebar-width": SIDEBAR_WIDTH_MOBILE,
            } as React.CSSProperties
          }
          side={side}
        >
          <SheetHeader className="sr-only">
            <SheetTitle>Sidebar</SheetTitle>
            <SheetDescription>Displays the mobile sidebar.</SheetDescription>
          </SheetHeader>
          <div className="flex h-full w-full flex-col">{children}</div>
        </SheetContent>
      </Sheet>
    )
  }

  return (
    <div
      className="group peer hidden text-sidebar-foreground min-[48rem]:block"
      data-state={state}
      data-collapsible={state === "collapsed" ? collapsible : ""}
      data-variant={variant}
      data-side={side}
      data-slot="sidebar"
    >
      {/* This is what handles the sidebar gap on desktop. In the inset
          variant the reserved track is the panel width plus the shell's
          outer and inner gutters, so expanding or collapsing animates one
          track width and the workspace follows without a jump. The
          expanded label is hidden in the rail so expanded rows and rail
          buttons share one centered icon position. */}
      <div
        data-slot="sidebar-gap"
        className={cn(
          "relative w-(--sidebar-width) bg-transparent transition-[width] duration-(--motion-layout) ease-(--ease-standard)",
          "group-data-[collapsible=offcanvas]:w-0",
          "group-data-[side=right]:rotate-180",
          // Inset: the track reserves panel + outer gap + gutter,
          // exactly matching the container width below, so the panel never
          // overhangs into the workspace gutter. Flush: the track is flush
          // with the sidebar itself -- the sidebar inherits the continuous
          // outer background and carries no panel spacing of its own.
          variant === "inset"
            ? "w-[calc(var(--sidebar-width)+var(--shell-gap)+var(--shell-gutter))] group-data-[collapsible=icon]:w-[calc(var(--sidebar-width-icon)+var(--shell-gap)+var(--shell-gutter))]"
            : "group-data-[collapsible=icon]:w-(--sidebar-width-icon)"
        )}
      />
      <div
        data-slot="sidebar-container"
        data-side={side}
        className={cn(
          "absolute inset-y-0 z-10 hidden h-full w-(--sidebar-width) transition-[left,right,width] duration-(--motion-layout) ease-(--ease-standard) data-[side=left]:left-0 data-[side=left]:group-data-[collapsible=offcanvas]:left-[calc(var(--sidebar-width)*-1)] data-[side=right]:right-0 data-[side=right]:group-data-[collapsible=offcanvas]:right-[calc(var(--sidebar-width)*-1)] min-[48rem]:flex",
          // Inset variant: the panel sits inside the window with the
          // shell's 12/8px gaps. Container width is panel + gaps so
          // --sidebar-width means the panel itself (256px expanded, 64px
          // rail). Depth comes from the surface step and the hairline,
          // never a shadow. Flush keeps the plain track width and adds no
          // padding or edge: the sidebar is part of the outer field.
          variant === "inset"
            ? "w-[calc(var(--sidebar-width)+var(--shell-gap)+var(--shell-gutter))] p-(--shell-gap) pr-(--shell-gutter) group-data-[collapsible=icon]:w-[calc(var(--sidebar-width-icon)+var(--shell-gap)+var(--shell-gutter))]"
            : variant === "flush"
              ? "group-data-[collapsible=icon]:w-(--sidebar-width-icon)"
              : "group-data-[collapsible=icon]:w-(--sidebar-width-icon) group-data-[side=left]:border-r group-data-[side=right]:border-l",
          className
        )}
        {...props}
      >
        <div
          data-sidebar="sidebar"
          data-slot="sidebar-inner"
          className="flex size-full min-h-0 flex-col overflow-hidden bg-sidebar group-data-[variant=inset]:rounded-(--shell-sidebar-radius) group-data-[variant=inset]:ring-1 group-data-[variant=inset]:ring-sidebar-border group-data-[variant=flush]:bg-transparent"
        >
          {children}
        </div>
      </div>
    </div>
  )
}

function SidebarTrigger({
  className,
  onClick,
  ...props
}: React.ComponentProps<typeof Button>) {
  const { toggleSidebar } = useSidebar()

  return (
    <Button
      data-sidebar="trigger"
      data-slot="sidebar-trigger"
      variant="ghost"
      size="icon-sm"
      className={cn(className)}
      onClick={(event) => {
        onClick?.(event)
        toggleSidebar()
      }}
      {...props}
    >
      <PanelLeftIcon className="size-[18px]" />
      <span className="sr-only">Toggle Sidebar</span>
    </Button>
  )
}

function SidebarRail({ className, onClick, onPointerDown, ...props }: React.ComponentProps<"button">) {
  const { toggleSidebar } = useSidebar()

  return (
    <button
      data-sidebar="rail"
      data-slot="sidebar-rail"
      aria-label="Resize sidebar"
      tabIndex={-1}
      onClick={(event) => {
        onClick?.(event)
        // A pointer-down handler means the shell is handling the drag; a
        // plain click still toggles when no resize handler is attached.
        if (!onPointerDown) toggleSidebar()
      }}
      onPointerDown={onPointerDown}
      title="Drag to resize sidebar"
      className={cn(
        "absolute inset-y-0 z-20 hidden w-4 transition-colors duration-(--motion-fast) ease-(--ease-standard) group-data-[side=left]:-right-4 group-data-[side=right]:left-0 after:absolute after:inset-y-0 after:start-1/2 after:w-0.5 hover:after:bg-sidebar-border sm:flex ltr:-translate-x-1/2 rtl:-translate-x-1/2",
        "in-data-[side=left]:cursor-w-resize in-data-[side=right]:cursor-e-resize",
        "[[data-side=left][data-state=collapsed]_&]:cursor-e-resize [[data-side=right][data-state=collapsed]_&]:cursor-w-resize",
        "group-data-[collapsible=offcanvas]:translate-x-0 group-data-[collapsible=offcanvas]:after:left-full hover:group-data-[collapsible=offcanvas]:bg-sidebar",
        "[[data-side=left][data-collapsible=offcanvas]_&]:-right-2",
        "[[data-side=right][data-collapsible=offcanvas]_&]:-left-2",
        className
      )}
      {...props}
    />
  )
}

function SidebarInset({
  className,
  flat = false,
  ...props
}: React.ComponentProps<"main"> & {
  /** Transparent field (the shell owns the one floating surface). */
  flat?: boolean
}) {
  return (
    <main
      data-slot="sidebar-inset"
      className={cn(
        "relative flex w-full flex-1 flex-col bg-background min-[48rem]:peer-data-[variant=inset]:m-2 min-[48rem]:peer-data-[variant=inset]:ml-0 min-[48rem]:peer-data-[variant=inset]:rounded-overlay min-[48rem]:peer-data-[variant=inset]:peer-data-[state=collapsed]:ml-2",
        flat && "bg-transparent",
        className
      )}
      {...props}
    />
  )
}

function SidebarInput({
  className,
  ...props
}: React.ComponentProps<typeof Input>) {
  return (
    <Input
      data-slot="sidebar-input"
      data-sidebar="input"
      className={cn("h-9 w-full bg-background shadow-none", className)}
      {...props}
    />
  )
}

function SidebarHeader({
  className,
  compact = false,
  ...props
}: React.ComponentProps<"div"> & {
  /** Tight header stack: 4px gaps, no bottom padding (identity + controls). */
  compact?: boolean
}) {
  return (
    <div
      data-slot="sidebar-header"
      data-sidebar="header"
      className={cn("flex flex-col gap-2 p-2", compact && "gap-1 pb-0", className)}
      {...props}
    />
  )
}

function SidebarFooter({
  className,
  compact = false,
  ...props
}: React.ComponentProps<"div"> & {
  /** Tight footer stack: 4px gaps (management + lock rows). */
  compact?: boolean
}) {
  return (
    <div
      data-slot="sidebar-footer"
      data-sidebar="footer"
      className={cn("flex flex-col gap-2 p-2", compact && "gap-1", className)}
      {...props}
    />
  )
}

function SidebarSeparator({
  className,
  ...props
}: React.ComponentProps<typeof Separator>) {
  return (
    <Separator
      data-slot="sidebar-separator"
      data-sidebar="separator"
      className={cn("mx-3 w-auto bg-sidebar-border", className)}
      {...props}
    />
  )
}

function SidebarContent({
  className,
  inset = false,
  ...props
}: React.ComponentProps<"div"> & {
  /** Shell inset: 4px stack gaps + inline padding (mode-owned regions). */
  inset?: boolean
}) {
  return (
    <div
      data-slot="sidebar-content"
      data-sidebar="content"
      className={cn(
        "no-scrollbar flex min-h-0 min-w-0 flex-1 flex-col gap-0 overflow-x-clip overflow-y-auto group-data-[collapsible=icon]:overflow-hidden",
        inset && "gap-1 px-1",
        className
      )}
      {...props}
    />
  )
}

function SidebarGroup({
  className,
  flush = false,
  raised = false,
  tight = false,
  ...props
}: React.ComponentProps<"div"> & {
  /** No bottom padding (group followed immediately by the scroll region). */
  flush?: boolean
  /** Extra 4px top inset (second rail group). */
  raised?: boolean
  /** Tighter padding with no top inset (scroll-region group). */
  tight?: boolean
}) {
  return (
    <div
      data-slot="sidebar-group"
      data-sidebar="group"
      className={cn(
        "relative flex w-full min-w-0 flex-col p-(--spacing-group)",
        flush && "pb-0",
        raised && "pt-1",
        tight && "p-1 pt-0",
        className
      )}
      {...props}
    />
  )
}

/**
 * The one sidebar section-header recipe, shared by every mode: sentence-case
 * 12px medium label at the muted level, with the trailing action cluster the
 * caller renders as children (create/more buttons at `icon-sm`). There is no
 * separate action component — the header row owns the geometry so the label
 * and its actions can never drift apart. Folders set the reference: muted
 * sentence case, never the oversized uppercase treatment.
 */
function SidebarGroupLabel({
  className,
  children,
  action,
  roomy = false,
  ...props
}: useRender.ComponentProps<"div"> &
  React.ComponentProps<"div"> & {
    action?: React.ReactNode
    /** Wider inline padding, no vertical padding (workspace section label). */
    roomy?: boolean
  }) {
  return (
    <div
      data-slot="sidebar-group-label"
      data-sidebar="group-label"
      className={cn(
        "flex items-center justify-between gap-1 px-1 py-1",
        roomy && "px-2 py-0",
        className,
      )}
      {...props}
    >
      <span className="text-xs font-medium text-muted-foreground">{children}</span>
      {action ? <div className="flex shrink-0">{action}</div> : null}
    </div>
  )
}

const SIDEBAR_TREE_INDENT = 16

/**
 * Shared tree row for sidebar hierarchies (folders, projects, environments).
 *
 * One row owns hover/selected/focus so nested disclosure and label buttons
 * never double-paint, and the row height, indent step, disclosure size, and
 * count placement are defined here once. A row is a `div` because a tree row
 * legitimately holds sibling buttons (disclosure, select, hover action);
 * selection and roving keyboard focus live on the label button the caller
 * renders via `labelProps`. `depth` indents by `SIDEBAR_TREE_INDENT` per level.
 */
function SidebarTreeRow({
  depth = 0,
  selected = false,
  associated = false,
  className,
  style,
  children,
  ...props
}: React.ComponentProps<"div"> & {
  depth?: number
  selected?: boolean
  associated?: boolean
}) {
  return (
    <div
      data-slot="sidebar-tree-row"
      data-sidebar="tree-row"
      className={cn(
        "flex h-(--shell-nav-height) items-center gap-1 rounded-control pl-(--tree-indent) pr-1 text-sm transition-colors outline-hidden has-focus-visible:ring-2 has-focus-visible:ring-sidebar-ring motion-reduce:transition-none",
        selected ? "bg-selected text-selected-foreground" : "hover:bg-hover",
        associated && "ring-1 ring-ring/60 ring-inset",
        className,
      )}
      style={
        {
          "--tree-indent": `${depth * SIDEBAR_TREE_INDENT + 4}px`,
          ...style,
        } as React.CSSProperties
      }
      {...props}
    >
      {children}
    </div>
  )
}

/**
 * Disclosure button for a tree row: fixed `size-5` hit area, `size-3` chevron
 * swapped (not rotated) between expanded/collapsed, and a same-size
 * placeholder for leaf rows so labels align across depths. The row owns the
 * hover/focus fills — this button never paints its own.
 */
function SidebarTreeDisclosure({
  expanded,
  hasChildren = true,
  className,
  children,
  ...props
}: React.ComponentProps<"button"> & {
  expanded?: boolean
  hasChildren?: boolean
}) {
  if (!hasChildren) {
    return (
      <span aria-hidden="true" className="flex size-5 shrink-0 items-center justify-center">
        <span className="size-3" />
      </span>
    )
  }
  return (
    <Button
      type="button"
      variant="ghost"
      size="icon-sm"
      aria-expanded={expanded}
      className={cn("size-5 shrink-0 hover:bg-transparent focus-visible:ring-0", className)}
      {...props}
    >
      {children}
    </Button>
  )
}

/**
 * Count shown at a tree row's trailing edge. Always right-aligned on the
 * shared inset (`ml-auto pr-1`), muted tabular numerals — never directly
 * after the name. Renders empty when there is nothing to count so the
 * trailing edge stays put.
 */
function SidebarTreeCount({
  value,
  title,
  className,
}: {
  value?: React.ReactNode
  title?: string
  className?: string
}) {
  return (
    <span
      aria-hidden="true"
      title={title}
      className={cn(
        "ml-auto shrink-0 pr-1 text-xs text-muted-foreground tabular-nums",
        className,
      )}
    >
      {value ?? null}
    </span>
  )
}

function SidebarGroupContent({
  className,
  ...props
}: React.ComponentProps<"div">) {
  return (
    <div
      data-slot="sidebar-group-content"
      data-sidebar="group-content"
      className={cn("w-full text-sm", className)}
      {...props}
    />
  )
}

function SidebarMenu({ className, ...props }: React.ComponentProps<"ul">) {
  return (
    <ul
      data-slot="sidebar-menu"
      data-sidebar="menu"
      className={cn("flex w-full min-w-0 flex-col gap-1 group-data-[collapsible=icon]:items-center", className)}
      {...props}
    />
  )
}

function SidebarMenuItem({ className, ...props }: React.ComponentProps<"li">) {
  return (
    <li
      data-slot="sidebar-menu-item"
      data-sidebar="menu-item"
      className={cn("group/menu-item relative", className)}
      {...props}
    />
  )
}

const sidebarMenuButtonVariants = cva(
  "peer/menu-button group/menu-button relative flex w-full min-w-0 items-center gap-2 overflow-hidden rounded-control px-3 py-0 text-left text-control ring-sidebar-ring outline-hidden transition-[background-color,color] duration-(--motion-instant) motion-reduce:transition-none group-has-data-[sidebar=menu-action]/menu-item:pr-8 group-data-[collapsible=icon]:size-(--shell-nav-icon-size) group-data-[collapsible=icon]:mx-auto group-data-[collapsible=icon]:justify-center group-data-[collapsible=icon]:p-0 group-data-[collapsible=icon]:[&>span:last-child]:hidden hover:bg-hover hover:text-selected-foreground focus-visible:ring-2 focus-visible:ring-offset-0 focus-visible:ring-inset active:bg-pressed active:text-selected-foreground disabled:pointer-events-none disabled:opacity-50 aria-disabled:pointer-events-none aria-disabled:opacity-50 data-open:hover:bg-hover data-open:hover:text-selected-foreground data-active:bg-selected data-active:text-selected-foreground [&_svg]:size-[18px] [&_svg]:shrink-0 [&_svg]:pointer-events-none [&>span:last-child]:min-w-0 [&>span:last-child]:truncate [&>span:last-child]:flex-1 [&>span:last-child]:text-left",
  {
    variants: {
      variant: {
        default: "hover:bg-hover hover:text-selected-foreground",
        outline:
          "bg-background ring-1 ring-sidebar-border hover:bg-hover hover:text-selected-foreground hover:ring-selected",
      },
      size: {
        default: "h-(--shell-nav-height) text-control",
        sm: "h-7 text-xs group-data-[collapsible=icon]:size-(--shell-nav-icon-size)",
        lg: "h-9 text-control group-data-[collapsible=icon]:p-0",
      },
    },
    defaultVariants: {
      variant: "default",
      size: "default",
    },
  }
)

/**
 * The single selected-route signature: a slim accent indicator at the
 * row's leading edge, shown only on the active navigation row. The row
 * already says `aria-current="page"`; the indicator is decorative
 * (aria-hidden) and never carries state on its own. treatment:
 * the mark is a stepped pixel segment (square corners, no pill) — the
 * print-shop registration tick rather than a generic bar.
 */
function SidebarActiveMark() {
  return (
    <span
      aria-hidden="true"
      className="absolute top-1/2 left-1 h-4 w-0.5 -translate-y-1/2 bg-primary group-data-[collapsible=icon]:hidden"
    />
  )
}

function SidebarMenuButton({
  render,
  isActive = false,
  activeMark = true,
  variant = "default",
  size = "default",
  tooltip,
  className,
  ...props
}: useRender.ComponentProps<"button"> &
  React.ComponentProps<"button"> & {
    isActive?: boolean
    /** Set false for tree rows whose leading disclosure already occupies the active-mark edge. */
    activeMark?: boolean
    tooltip?: string | React.ComponentProps<typeof TooltipContent>
  } & VariantProps<typeof sidebarMenuButtonVariants>) {
  const { isMobile, state } = useSidebar()
  // The active mark is injected as the first child so every call site gets
  // the signature without repeating it; it is decorative (aria-hidden) and
  // carries no state the row does not already announce.
  const markedChildren = isActive && activeMark ? (
    <>
      <SidebarActiveMark />
      {props.children}
    </>
  ) : (
    props.children
  )
  const comp = useRender({
    defaultTagName: "button",
    props: mergeProps<"button">(
      {
        className: cn(sidebarMenuButtonVariants({ variant, size }), className),
        children: markedChildren,
      },
      props,
      { children: markedChildren }
    ),
    render: !tooltip ? render : <TooltipTrigger render={render} />,
    state: {
      slot: "sidebar-menu-button",
      sidebar: "menu-button",
      size,
      active: isActive,
    },
  })

  if (!tooltip) {
    return comp
  }

  if (typeof tooltip === "string") {
    tooltip = {
      children: tooltip,
    }
  }

  return (
    <Tooltip>
      {comp}
      <TooltipContent
        side="right"
        align="center"
        sideOffset={12}
        hidden={state !== "collapsed" || isMobile}
        {...tooltip}
      />
    </Tooltip>
  )
}

/**
 * Collapsed-rail icon button: the fixed 36px square used by every rail
 * destination in both modes (see `SIDEBAR_RAIL_BUTTON`). Callers pass
 * `isActive` for the shared selected fill and `tooltip` for the
 * right-side label that appears only in the rail; in the expanded
 * sidebar this renders nothing new — it is a rail-only control, so
 * callers branch on `useSidebarCollapsed()` and render expanded rows
 * with `SidebarMenuButton` instead.
 */
function SidebarRailButton({
  isActive = false,
  tooltip,
  className,
  children,
  ...props
}: useRender.ComponentProps<"button"> &
  React.ComponentProps<"button"> & {
    isActive?: boolean
    tooltip?: string | React.ComponentProps<typeof TooltipContent>
  }) {
  const { isMobile, state } = useSidebar()
  const comp = useRender({
    defaultTagName: "button",
    props: mergeProps<"button">(
      {
        className: cn(SIDEBAR_RAIL_BUTTON, className),
        children,
      },
      props,
      { children }
    ),
    render: !tooltip ? undefined : <TooltipTrigger />,
    state: {
      slot: "sidebar-rail-button",
      sidebar: "rail-button",
      active: isActive,
    },
  })

  if (!tooltip) {
    return comp
  }

  if (typeof tooltip === "string") {
    tooltip = { children: tooltip }
  }

  return (
    <Tooltip>
      {comp}
      <TooltipContent
        side="right"
        align="center"
        sideOffset={12}
        hidden={state !== "collapsed" || isMobile}
        {...tooltip}
      />
    </Tooltip>
  )
}

function SidebarMenuAction({
  className,
  render,
  showOnHover = false,
  ...props
}: useRender.ComponentProps<"button"> &
  React.ComponentProps<"button"> & {
    showOnHover?: boolean
  }) {
  return useRender({
    defaultTagName: "button",
    props: mergeProps<"button">(
      {
        className: cn(
          "absolute top-1.5 right-1 flex aspect-square w-5 items-center justify-center rounded-control p-0 text-sidebar-foreground ring-sidebar-ring outline-hidden transition-colors motion-reduce:transition-none group-data-[collapsible=icon]:hidden peer-hover/menu-button:text-selected-foreground peer-data-[size=default]/menu-button:top-1.5 peer-data-[size=lg]/menu-button:top-2 peer-data-[size=sm]/menu-button:top-1 after:absolute after:-inset-2 hover:bg-hover hover:text-selected-foreground focus-visible:ring-2 disabled:pointer-events-none disabled:opacity-50 aria-disabled:pointer-events-none aria-disabled:opacity-50 md:after:hidden [&>svg]:size-4 [&>svg]:shrink-0",
          showOnHover &&
            "group-focus-within/menu-item:opacity-100 group-hover/menu-item:opacity-100 peer-data-active/menu-button:text-selected-foreground aria-expanded:opacity-100 md:opacity-0",
          className
        ),
      },
      props
    ),
    render,
    state: {
      slot: "sidebar-menu-action",
      sidebar: "menu-action",
    },
  })
}

function SidebarMenuBadge({
  className,
  ...props
}: React.ComponentProps<"div">) {
  return (
    <div
      data-slot="sidebar-menu-badge"
      data-sidebar="menu-badge"
      className={cn(
        "pointer-events-none absolute right-1 flex h-5 min-w-5 items-center justify-center rounded-control px-1 text-xs font-medium text-sidebar-foreground tabular-nums select-none group-data-[collapsible=icon]:hidden peer-hover/menu-button:text-selected-foreground peer-data-[size=default]/menu-button:top-1.5 peer-data-[size=lg]/menu-button:top-2 peer-data-[size=sm]/menu-button:top-1 peer-data-active/menu-button:text-selected-foreground",
        className
      )}
      {...props}
    />
  )
}

function SidebarMenuSkeleton({
  className,
  showIcon = false,
  ...props
}: React.ComponentProps<"div"> & {
  showIcon?: boolean
}) {
  // Random width between 50 to 90%.
  const [width] = React.useState(() => {
    return `${Math.floor(Math.random() * 40) + 50}%`
  })

  return (
    <div
      data-slot="sidebar-menu-skeleton"
      data-sidebar="menu-skeleton"
      className={cn("flex h-(--shell-nav-height) items-center gap-2 rounded-control px-2", className)}
      {...props}
    >
      {showIcon && (
        <Skeleton
          className="size-4 rounded-control"
          data-sidebar="menu-skeleton-icon"
        />
      )}
      <Skeleton
        className="h-4 max-w-(--skeleton-width) flex-1"
        data-sidebar="menu-skeleton-text"
        style={
          {
            "--skeleton-width": width,
          } as React.CSSProperties
        }
      />
    </div>
  )
}

function SidebarMenuSub({ className, ...props }: React.ComponentProps<"ul">) {
  return (
    <ul
      data-slot="sidebar-menu-sub"
      data-sidebar="menu-sub"
      className={cn(
        "ml-4 flex min-w-0 flex-col gap-(--spacing-group-tight) border-l border-sidebar-border py-(--spacing-group-tight) pl-(--spacing-section) group-data-[collapsible=icon]:hidden",
        className
      )}
      {...props}
    />
  )
}

function SidebarMenuSubItem({
  className,
  ...props
}: React.ComponentProps<"li">) {
  return (
    <li
      data-slot="sidebar-menu-sub-item"
      data-sidebar="menu-sub-item"
      className={cn("group/menu-sub-item relative", className)}
      {...props}
    />
  )
}

function SidebarMenuSubButton({
  render,
  size = "md",
  isActive = false,
  className,
  ...props
}: useRender.ComponentProps<"a"> &
  React.ComponentProps<"a"> & {
    size?: "sm" | "md"
    isActive?: boolean
  }) {
  return useRender({
    defaultTagName: "a",
    props: mergeProps<"a">(
      {
        className: cn(
          "flex h-8 min-w-0 items-center gap-2 overflow-hidden rounded-control px-2 text-sidebar-foreground ring-sidebar-ring outline-hidden transition-colors motion-reduce:transition-none group-data-[collapsible=icon]:hidden hover:bg-hover hover:text-selected-foreground focus-visible:ring-2 active:bg-pressed active:text-selected-foreground disabled:pointer-events-none disabled:opacity-50 aria-disabled:pointer-events-none aria-disabled:opacity-50 data-[size=md]:text-control data-[size=sm]:text-xs data-active:bg-selected data-active:text-selected-foreground [&>span:last-child]:truncate [&>svg]:size-4 [&>svg]:shrink-0 [&>svg]:text-selected-foreground",
          className
        ),
      },
      props
    ),
    render,
    state: {
      slot: "sidebar-menu-sub-button",
      sidebar: "menu-sub-button",
      size,
      active: isActive,
    },
  })
}

export {
  Sidebar,
  SidebarContent,
  SidebarFooter,
  SidebarGroup,
  SidebarGroupContent,
  SidebarGroupLabel,
  SidebarTreeCount,
  SidebarTreeDisclosure,
  SidebarTreeRow,
  SidebarHeader,
  SidebarInput,
  SidebarInset,
  SidebarMenu,
  SidebarMenuAction,
  SidebarMenuBadge,
  SidebarMenuButton,
  SidebarRailButton,
  SidebarMenuItem,
  SidebarMenuSkeleton,
  SidebarMenuSub,
  SidebarMenuSubButton,
  SidebarMenuSubItem,
  SidebarProvider,
  SidebarRail,
  SidebarSeparator,
  SidebarTrigger,
  useSidebar,
}

/**
 * Collapsed-rail hook: true only on the desktop icon rail. Flyout triggers
 * and rail-only branches key off this single predicate instead of retyping
 * `group-data-[collapsible=icon]` selectors at every call site.
 */
export { SIDEBAR_RAIL_BUTTON }
export function useSidebarCollapsed() {
  const { state, isMobile } = useSidebar()
  return state === "collapsed" && !isMobile
}
