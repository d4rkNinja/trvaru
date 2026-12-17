import * as React from "react"
import { Popover as PopoverPrimitive } from "@base-ui/react/popover"
import { cn } from "@/lib/utils"

function Popover({ ...props }: PopoverPrimitive.Root.Props) {
  return <PopoverPrimitive.Root data-slot="popover" {...props} />
}

function PopoverTrigger({ ...props }: PopoverPrimitive.Trigger.Props) {
  return <PopoverPrimitive.Trigger data-slot="popover-trigger" {...props} />
}

function PopoverContent({
  className,
  align = "center",
  alignOffset = 0,
  side = "bottom",
  // Placement: 6px side gap keeps the panel off its trigger/text; 8px
  // collision padding keeps every overlay inside the window at the
  // minimum size.
  sideOffset = 6,
  collisionPadding = 8,
  padding,
  ...props
}: PopoverPrimitive.Popup.Props &
  Pick<
    PopoverPrimitive.Positioner.Props,
    "align" | "alignOffset" | "side" | "sideOffset" | "collisionPadding"
  > & {
    /**
     * Content inset: default 16px; `sm`/`md`/`lg` are the 4/8/12px steps
     * for menu-like popovers; `none` is flush (the content owns padding,
     * e.g. a Command palette).
     */
    padding?: "sm" | "md" | "lg" | "none"
  }) {
  return (
    <PopoverPrimitive.Portal>
      <PopoverPrimitive.Positioner
        align={align}
        alignOffset={alignOffset}
        side={side}
        sideOffset={sideOffset}
        collisionPadding={collisionPadding}
        className="isolate z-(--layer-popover)"
      >
        <PopoverPrimitive.Popup
          data-slot="popover-content"
          className={cn(
            "z-(--layer-popover) flex max-h-(--available-height) w-72 max-w-[calc(100vw-2rem)] origin-(--transform-origin) flex-col gap-(--spacing-section) overflow-x-clip overflow-y-auto rounded-overlay bg-popover p-(--spacing-panel-lg) text-sm text-popover-foreground shadow-(--shadow-popover) ring-1 ring-foreground/10 outline-hidden duration-(--motion-instant) data-open:animate-in data-open:fade-in-0 data-closed:animate-out data-closed:fade-out-0 data-closed:duration-(--motion-exit) data-closed:ease-(--ease-exit)",
            padding === "sm" && "p-1",
            padding === "md" && "p-2",
            padding === "lg" && "p-(--spacing-panel)",
            padding === "none" && "gap-0 p-0",
            className
          )}
          {...props}
        />
      </PopoverPrimitive.Positioner>
    </PopoverPrimitive.Portal>
  )
}

function PopoverHeader({ className, ...props }: React.ComponentProps<"div">) {
  return (
    <div
      data-slot="popover-header"
      className={cn("flex flex-col gap-(--spacing-group-tight) text-sm", className)}
      {...props}
    />
  )
}

function PopoverTitle({ className, ...props }: PopoverPrimitive.Title.Props) {
  return (
    <PopoverPrimitive.Title
      data-slot="popover-title"
      className={cn("font-medium", className)}
      {...props}
    />
  )
}

function PopoverDescription({
  className,
  ...props
}: PopoverPrimitive.Description.Props) {
  return (
    <PopoverPrimitive.Description
      data-slot="popover-description"
      className={cn("text-muted-foreground", className)}
      {...props}
    />
  )
}

export {
  Popover,
  PopoverContent,
  PopoverDescription,
  PopoverHeader,
  PopoverTitle,
  PopoverTrigger,
}
