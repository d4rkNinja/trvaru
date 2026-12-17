"use client"

import { Tabs as TabsPrimitive } from "@base-ui/react/tabs"
import { cva, type VariantProps } from "class-variance-authority"
import { cn } from "@/lib/utils"

import { SIDEBAR_RAIL_GEOMETRY } from "@/components/ui/button"

function Tabs({
  className,
  orientation = "horizontal",
  gap,
  ...props
}: TabsPrimitive.Root.Props & {
  /** Stack gap below the list: default 8px, `none` flush, `lg` 12px (page sections). */
  gap?: "none" | "lg"
}) {
  return (
    <TabsPrimitive.Root
      data-slot="tabs"
      data-orientation={orientation}
      className={cn(
        "group/tabs flex gap-2 data-horizontal:flex-col",
        gap === "none" && "gap-0",
        gap === "lg" && "gap-3",
        className
      )}
      {...props}
    />
  )
}

const tabsListVariants = cva(
  // the segmented track the active ink/paper segment sits in. The line
  // variant stays the IndexTabs rule treatment (transparent, gap-1).
  "group/tabs-list inline-flex h-9 max-w-full items-center justify-center rounded-surface p-(--spacing-group-tight) text-muted-foreground group-data-vertical/tabs:h-fit group-data-vertical/tabs:flex-col data-[variant=line]:rounded-none",
  {
    variants: {
      variant: {
        default: "bg-muted",
        line: "gap-1 bg-transparent",
      },
      inset: {
        none: "p-0",
        page: "px-4",
        bar: "gap-1 px-1 pb-1 group-data-[collapsible=icon]:px-0 group-data-[collapsible=icon]:pb-0",
      },
    },
    defaultVariants: {
      variant: "default",
    },
  }
)

function TabsList({
  className,
  variant = "default",
  inset,
  ...props
}: TabsPrimitive.List.Props & VariantProps<typeof tabsListVariants>) {
  return (
    <TabsPrimitive.List
      data-slot="tabs-list"
      data-variant={variant}
      className={cn(tabsListVariants({ variant, inset }), className)}
      {...props}
    />
  )
}

function TabsTrigger({
  className,
  segment = false,
  strip = false,
  rail = false,
  ...props
}: TabsPrimitive.Tab.Props & {
  /** Sidebar mode-switch segment: compact, sidebar-accent active fill. */
  segment?: boolean
  /** Edge tab in a tab strip: left-rounded, the wrapper owns the active fill. */
  strip?: boolean
  /** Collapsed-sidebar rail geometry (see `SIDEBAR_RAIL_GEOMETRY`). */
  rail?: boolean
}) {
  return (
    <TabsPrimitive.Tab
      data-slot="tabs-trigger"
      className={cn(
        // ink active step (data-active) over ruled separation.
        "relative inline-flex h-[calc(100%-1px)] flex-1 items-center justify-center gap-(--spacing-group) rounded-control border border-transparent px-3 py-1 text-control font-medium whitespace-nowrap text-muted-foreground transition-colors duration-(--motion-instant) ease-(--ease-enter) outline-none hover:bg-hover active:bg-pressed motion-reduce:transition-none group-data-vertical/tabs:w-full group-data-vertical/tabs:justify-start hover:text-foreground focus-visible:ring-2 focus-visible:ring-ring/50 disabled:pointer-events-none disabled:opacity-50 has-data-[icon=inline-end]:pr-2 has-data-[icon=inline-start]:pl-2 aria-disabled:pointer-events-none aria-disabled:opacity-50 dark:hover:text-foreground group-data-[variant=line]/tabs-list:data-active:shadow-none [&_svg]:pointer-events-none [&_svg]:shrink-0 [&_svg:not([class*='size-'])]:size-4",
        "group-data-[variant=line]/tabs-list:bg-transparent group-data-[variant=line]/tabs-list:data-active:bg-transparent dark:group-data-[variant=line]/tabs-list:data-active:border-transparent dark:group-data-[variant=line]/tabs-list:data-active:bg-transparent",
        // Line-variant triggers hug their labels at the start edge
        // (equal-width flex-1 spread reads as stretched segments, not
        // tabs); the segmented/default track keeps equal widths.
        "group-data-[variant=line]/tabs-list:flex-none",
        // Control-radius active step over the fog track; line-variant
        // tabs keep the rule+fill treatment below.
        "data-active:bg-selected data-active:text-selected-foreground group-data-[variant=line]/tabs-list:data-active:bg-selected group-data-[variant=line]/tabs-list:data-active:text-selected-foreground",
        "after:absolute after:bg-foreground after:opacity-0 after:transition-opacity group-data-horizontal/tabs:after:inset-x-0 group-data-horizontal/tabs:after:bottom-[-5px] group-data-horizontal/tabs:after:h-0.5 group-data-vertical/tabs:after:inset-y-0 group-data-vertical/tabs:after:-right-1 group-data-vertical/tabs:after:w-0.5 group-data-[variant=line]/tabs-list:data-active:after:opacity-100",
        segment &&
          "rounded-control px-2 py-0 text-control data-active:bg-sidebar-accent data-active:text-sidebar-accent-foreground dark:data-active:bg-sidebar-accent",
        strip &&
          "rounded-l-control py-(--spacing-group) pr-1 pl-(--spacing-section) data-active:bg-transparent dark:data-active:bg-transparent",
        rail && SIDEBAR_RAIL_GEOMETRY,
        className
      )}
      {...props}
    />
  )
}

function TabsContent({
  className,
  stack = false,
  muted = false,
  ...props
}: TabsPrimitive.Panel.Props & {
  /** Grid stack with 12px gaps (tabbed detail panes). */
  stack?: boolean
  /** Secondary panel copy: top inset + muted text. */
  muted?: boolean
}) {
  return (
    <TabsPrimitive.Panel
      data-slot="tabs-content"
      // Inactive panels carry the `hidden` attribute; this rule keeps that
      // authoritative even when a consumer sets a display utility (e.g.
      // `flex`) on the panel. min-h-0/min-w-0: a panel that owns scrolling
      // must be able to shrink inside a flex column, never push the shell.
      className={cn(
        "min-h-0 min-w-0 flex-1 text-sm outline-none [&[hidden]]:hidden",
        stack && "grid gap-3",
        muted && "pt-3 text-muted-foreground",
        className
      )}
      {...props}
    />
  )
}

export { Tabs, TabsList, TabsTrigger, TabsContent, tabsListVariants }
