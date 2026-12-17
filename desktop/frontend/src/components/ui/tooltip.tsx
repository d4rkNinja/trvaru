"use client"

import { Tooltip as TooltipPrimitive } from "@base-ui/react/tooltip"
import { cn } from "@/lib/utils"

function TooltipProvider({
  // 300ms shell-wide: tooltips are confirmation affordances for dense icon
  // columns, not instant labels. Per-tooltip `delay` does not exist in Base
  // UI (it is a Provider property), so call sites must never pass one.
  delay = 300,
  ...props
}: TooltipPrimitive.Provider.Props) {
  return (
    <TooltipPrimitive.Provider
      data-slot="tooltip-provider"
      delay={delay}
      {...props}
    />
  )
}

function Tooltip({ ...props }: TooltipPrimitive.Root.Props) {
  return <TooltipPrimitive.Root data-slot="tooltip" {...props} />
}

function TooltipTrigger({
  icon = false,
  ...props
}: TooltipPrimitive.Trigger.Props & {
  /** Standalone info-icon trigger: muted glyph, hover fill, focus ring. */
  icon?: boolean
}) {
  return (
    <TooltipPrimitive.Trigger
      data-slot="tooltip-trigger"
      className={
        icon
          ? cn(
              "rounded-control text-muted-foreground transition-colors outline-none hover:bg-hover hover:text-foreground focus-visible:ring-2 focus-visible:ring-ring/50 motion-reduce:transition-none",
              props.className
            )
          : props.className
      }
      {...props}
    />
  )
}

function TooltipContent({
  className,
  side = "top",
  // Placement: 6px clear of the trigger edge.
  sideOffset = 6,
  align = "center",
  alignOffset = 0,
  pretty = false,
  children,
  ...props
}: TooltipPrimitive.Popup.Props &
  Pick<
    TooltipPrimitive.Positioner.Props,
    "align" | "alignOffset" | "side" | "sideOffset"
  > & {
    /** Balanced line wrapping for prose tooltips. */
    pretty?: boolean
  }) {
  return (
    <TooltipPrimitive.Portal>
      <TooltipPrimitive.Positioner
        align={align}
        alignOffset={alignOffset}
        side={side}
        sideOffset={sideOffset}
        className="isolate z-(--layer-popover)"
      >
        <TooltipPrimitive.Popup
          data-slot="tooltip-content"
          // Reversed micro-label (foreground field, background type) on a
          // bounded slip, driven by the appearance tokens.
          className={cn(
            "z-(--layer-popover) inline-flex w-fit max-w-xs origin-(--transform-origin) items-center gap-(--spacing-group) rounded-control bg-foreground px-3 py-(--spacing-group) text-xs text-background duration-(--motion-instant) ease-(--ease-enter) has-data-[slot=kbd]:pr-(--spacing-group) **:data-[slot=kbd]:relative **:data-[slot=kbd]:isolate **:data-[slot=kbd]:z-(--layer-popover) **:data-[slot=kbd]:rounded-control-inset data-[state=delayed-open]:animate-in data-[state=delayed-open]:fade-in-0 data-open:animate-in data-open:fade-in-0 data-closed:animate-out data-closed:fade-out-0 data-closed:duration-(--motion-exit) data-closed:ease-(--ease-exit) data-instant:duration-0",
            pretty && "text-pretty",
            className
          )}
          {...props}
        >
          {children}
          <TooltipPrimitive.Arrow className="z-(--layer-popover) size-2.5 translate-y-[calc(-50%-2px)] rotate-45 rounded-control-inset bg-foreground fill-foreground data-[side=bottom]:top-1 data-[side=inline-end]:top-1/2! data-[side=inline-end]:-left-1 data-[side=inline-end]:-translate-y-1/2 data-[side=inline-start]:top-1/2! data-[side=inline-start]:-right-1 data-[side=inline-start]:-translate-y-1/2 data-[side=left]:top-1/2! data-[side=left]:-right-1 data-[side=left]:-translate-y-1/2 data-[side=right]:top-1/2! data-[side=right]:-left-1 data-[side=right]:-translate-y-1/2 data-[side=top]:-bottom-2.5" />
        </TooltipPrimitive.Popup>
      </TooltipPrimitive.Positioner>
    </TooltipPrimitive.Portal>
  )
}

export { Tooltip, TooltipTrigger, TooltipContent, TooltipProvider }
