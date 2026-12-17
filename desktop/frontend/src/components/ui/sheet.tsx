import * as React from "react"
import { Dialog as SheetPrimitive } from "@base-ui/react/dialog"
import { cn } from "@/lib/utils"

import { Button } from "@/components/ui/button"
import { XIcon } from "lucide-react"

/**
 * Sheet — Base UI dialog semantics (shadcn sheet over Base UI).
 */
function Sheet({ children, ...props }: SheetPrimitive.Root.Props) {
  return (
    <SheetPrimitive.Root data-slot="sheet" {...props}>
      {children}
    </SheetPrimitive.Root>
  )
}

function SheetTrigger({ ...props }: SheetPrimitive.Trigger.Props) {
  return <SheetPrimitive.Trigger data-slot="sheet-trigger" {...props} />
}

function SheetClose({ ...props }: SheetPrimitive.Close.Props) {
  return <SheetPrimitive.Close data-slot="sheet-close" {...props} />
}

function SheetPortal({ ...props }: SheetPrimitive.Portal.Props) {
  return <SheetPrimitive.Portal data-slot="sheet-portal" {...props} />
}

function SheetOverlay({ className, ...props }: SheetPrimitive.Backdrop.Props) {
  return (
    <SheetPrimitive.Backdrop
      data-slot="sheet-overlay"
      className={cn(
        "fixed inset-0 z-(--layer-modal) bg-overlay transition-opacity duration-(--motion-fast) data-ending-style:opacity-0 data-starting-style:opacity-0",
        className
      )}
      {...props}
    />
  )
}

function SheetContent({
  className,
  children,
  side = "right",
  showCloseButton = true,
  ...props
}: SheetPrimitive.Popup.Props & {
  side?: "top" | "right" | "bottom" | "left"
  showCloseButton?: boolean
}) {
  return (
    <SheetPortal>
      <SheetOverlay />
      <SheetPrimitive.Popup
        data-slot="sheet-content"
        data-side={side}
        className={cn(
          "fixed z-(--layer-modal) flex flex-col rounded-structural bg-popover bg-clip-padding text-sm text-popover-foreground shadow-(--shadow-overlay) ring-1 ring-foreground/10 outline-none transition-[translate,opacity] duration-(--motion-normal) ease-(--ease-enter) data-ending-style:opacity-0 data-starting-style:opacity-0 data-ending-style:duration-(--motion-exit) data-ending-style:ease-(--ease-exit) data-[side=bottom]:inset-x-0 data-[side=bottom]:bottom-0 data-[side=bottom]:h-auto data-[side=bottom]:border-t data-[side=bottom]:data-ending-style:translate-y-[2.5rem] data-[side=bottom]:data-starting-style:translate-y-[2.5rem] data-[side=left]:inset-y-0 data-[side=left]:left-0 data-[side=left]:h-full data-[side=left]:w-3/4 data-[side=left]:border-r data-[side=left]:data-ending-style:translate-x-[-2.5rem] data-[side=left]:data-starting-style:translate-x-[-2.5rem] data-[side=right]:inset-y-0 data-[side=right]:right-0 data-[side=right]:h-full data-[side=right]:w-3/4 data-[side=right]:border-l data-[side=right]:data-ending-style:translate-x-[2.5rem] data-[side=right]:data-starting-style:translate-x-[2.5rem] data-[side=top]:inset-x-0 data-[side=top]:top-0 data-[side=top]:h-auto data-[side=top]:border-b data-[side=top]:data-ending-style:translate-y-[-2.5rem] data-[side=top]:data-starting-style:translate-y-[-2.5rem] data-[side=left]:sm:max-w-sm data-[side=right]:sm:max-w-sm",
          className
        )}
        {...props}
      >
        {children}
        {showCloseButton && (
          <SheetPrimitive.Close
            data-slot="sheet-close"
            render={
              <Button
                variant="ghost"
                className="absolute top-2 right-2"
                size="icon-sm"
              />
            }
          >
            <XIcon
            />
            <span className="sr-only">Close</span>
          </SheetPrimitive.Close>
        )}
      </SheetPrimitive.Popup>
    </SheetPortal>
  )
}

function SheetHeader({
  className,
  ruled = false,
  ...props
}: React.ComponentProps<"div"> & {
  /** Bottom rule separating the header from the scrolling body. */
  ruled?: boolean
}) {
  return (
    <div
      data-slot="sheet-header"
      className={cn("flex flex-col gap-(--spacing-group-tight) p-4 pe-12", ruled && "border-b", className)}
      {...props}
    />
  )
}

function SheetBody({
  className,
  gap,
  ...props
}: React.ComponentProps<"div"> & {
  /** Grid stack rhythm for sheet bodies (same scale as `DialogScroll`). */
  gap?: "2" | "3" | "4"
}) {
  return (
    <div
      data-slot="sheet-body"
      className={cn(
        "min-h-0 min-w-0 flex-1 overflow-x-clip overflow-y-auto px-4 pb-4",
        gap && "grid",
        gap === "2" && "gap-2",
        gap === "3" && "gap-3",
        gap === "4" && "gap-4",
        className
      )}
      {...props}
    />
  )
}

function SheetFooter({
  className,
  ruled = false,
  ...props
}: React.ComponentProps<"div"> & {
  /** Top rule separating the footer actions from the body. */
  ruled?: boolean
}) {
  return (
    <div
      data-slot="sheet-footer"
      className={cn("mt-auto flex flex-col gap-2 p-4", ruled && "border-t", className)}
      {...props}
    />
  )
}

function SheetTitle({
  className,
  icon = false,
  ...props
}: SheetPrimitive.Title.Props & {
  /** Leading-icon title: flex row with the standard 8px icon gap. */
  icon?: boolean
}) {
  return (
    <SheetPrimitive.Title
      data-slot="sheet-title"
      className={cn(
        "font-heading text-section-title leading-snug font-semibold text-foreground",
        icon && "flex items-center gap-2",
        className
      )}
      {...props}
    />
  )
}

function SheetDescription({
  className,
  mono = false,
  clip = false,
  ...props
}: SheetPrimitive.Description.Props & {
  /** Monospace identifier treatment (execution ids). */
  mono?: boolean
  /** Single-line truncation for long identifiers in the header. */
  clip?: boolean
}) {
  return (
    <SheetPrimitive.Description
      data-slot="sheet-description"
      className={cn(
        "text-sm text-muted-foreground",
        mono && "font-mono",
        clip && "truncate",
        className
      )}
      {...props}
    />
  )
}

export {
  Sheet,
  SheetTrigger,
  SheetClose,
  SheetContent,
  SheetHeader,
  SheetBody,
  SheetFooter,
  SheetTitle,
  SheetDescription,
}
