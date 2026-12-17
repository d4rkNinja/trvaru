"use client"

import * as React from "react"
import { Dialog as DialogPrimitive } from "@base-ui/react/dialog"
import { cn } from "@/lib/utils"

import { Button } from "@/components/ui/button"
import { XIcon } from "lucide-react"

function Dialog({ ...props }: DialogPrimitive.Root.Props) {
  return <DialogPrimitive.Root data-slot="dialog" {...props} />
}

function DialogTrigger({ ...props }: DialogPrimitive.Trigger.Props) {
  return <DialogPrimitive.Trigger data-slot="dialog-trigger" {...props} />
}

function DialogPortal({ ...props }: DialogPrimitive.Portal.Props) {
  return <DialogPrimitive.Portal data-slot="dialog-portal" {...props} />
}

function DialogClose({ ...props }: DialogPrimitive.Close.Props) {
  return <DialogPrimitive.Close data-slot="dialog-close" {...props} />
}

function DialogOverlay({
  className,
  ...props
}: DialogPrimitive.Backdrop.Props) {
  return (
    <DialogPrimitive.Backdrop
      data-slot="dialog-overlay"
      className={cn(
        "fixed inset-0 isolate z-(--layer-modal) bg-overlay duration-(--motion-instant) data-open:animate-in data-open:fade-in-0 data-closed:animate-out data-closed:fade-out-0",
        className
      )}
      {...props}
    />
  )
}

function DialogContent({
  className,
  children,
  showCloseButton = true,
  size = "default",
  framed = false,
  ...props
}: DialogPrimitive.Popup.Props & {
  showCloseButton?: boolean
  /** Foundation widths; feature code never overrides max-width ad hoc. */
  size?: "sm" | "default" | "md" | "lg" | "xl" | "2xl" | "3xl" | "full"
  /** Bounded frame: header/footer stay pinned, the body scrolls. Compose
   * with <DialogScroll> around the body; replaces the legacy CSS classes. */
  framed?: boolean
}) {
  return (
    <DialogPortal>
      <DialogOverlay />
      <DialogPrimitive.Popup
        data-slot="dialog-content"
        data-size={size}
        data-framed={framed || undefined}
        className={cn(
          "fixed top-1/2 left-1/2 z-(--layer-modal) grid max-h-[calc(100dvh-2rem)] w-full max-w-[calc(100%-2rem)] -translate-x-1/2 -translate-y-1/2 gap-3 overflow-x-clip overflow-y-auto rounded-overlay bg-popover p-(--spacing-panel-lg) text-sm text-popover-foreground shadow-(--shadow-overlay) ring-1 ring-foreground/10 duration-(--motion-normal) ease-(--ease-enter) outline-none data-[size=sm]:sm:max-w-xs data-[size=default]:sm:max-w-sm data-[size=md]:sm:max-w-md data-[size=lg]:sm:max-w-lg data-[size=xl]:sm:max-w-xl data-[size=2xl]:sm:max-w-2xl data-[size=3xl]:sm:max-w-3xl data-[size=full]:sm:max-w-[calc(100vw-4rem)] data-open:animate-in data-open:fade-in-0 data-closed:animate-out data-closed:fade-out-0 data-closed:duration-(--motion-exit) data-closed:ease-(--ease-exit)",
          framed && "flex max-h-[85vh] flex-col overflow-hidden data-[size=full]:max-h-[calc(100dvh-2rem)] data-[size=3xl]:max-h-[calc(100dvh-2rem)]",
          className
        )}
        {...props}
      >
        {children}
        {showCloseButton && (
          <DialogPrimitive.Close
            data-slot="dialog-close"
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
          </DialogPrimitive.Close>
        )}
      </DialogPrimitive.Popup>
    </DialogPortal>
  )
}

function DialogHeader({ className, ...props }: React.ComponentProps<"div">) {
  return (
    <div
      data-slot="dialog-header"
      className={cn("flex shrink-0 flex-col gap-2 pe-10", className)}
      {...props}
    />
  )
}

/** Scrolling body for a framed dialog; reserves the scrollbar gutter so
 * content width never jumps when the body starts scrolling. `gap` turns
 * the body into the standard form stack (grid + the dialog rhythm gap:
 * `3` = 12px sections, `4` = 16px form groups, `form` = density token). */
function DialogScroll({
  className,
  gap,
  ...props
}: React.ComponentProps<"div"> & {
  gap?: "2" | "3" | "4" | "form"
}) {
  return (
    <div
      data-slot="dialog-scroll"
      className={cn(
        "dialog-scroll min-h-0 min-w-0 flex-1 overflow-x-clip overflow-y-auto [scrollbar-gutter:stable]",
        gap && "grid",
        gap === "2" && "gap-2",
        gap === "3" && "gap-3",
        gap === "4" && "gap-4",
        gap === "form" && "gap-(--density-form-gap)",
        className
      )}
      {...props}
    />
  )
}

function DialogFooter({
  className,
  showCloseButton = false,
  children,
  ...props
}: React.ComponentProps<"div"> & {
  showCloseButton?: boolean
}) {
  return (
    // Same wrap contract as the alert-dialog footer: actions wrap onto a
    // second row rather than clipping, and stretch when stacked.
    <div
      data-slot="dialog-footer"
      className={cn(
        "-mx-(--spacing-panel-lg) -mb-(--spacing-panel-lg) flex shrink-0 flex-wrap justify-end gap-2 rounded-b-overlay border-t bg-muted/50 p-(--spacing-panel-lg) [&>button]:min-w-fit [&>button]:flex-1 sm:[&>button]:flex-none",
        className
      )}
      {...props}
    >
      {children}
      {showCloseButton && (
        <DialogPrimitive.Close render={<Button variant="outline" />}>
          Close
        </DialogPrimitive.Close>
      )}
    </div>
  )
}

function DialogTitle({
  className,
  icon = false,
  ...props
}: DialogPrimitive.Title.Props & {
  /** Leading-icon title: flex row with the standard 8px icon gap. */
  icon?: boolean
}) {
  return (
    <DialogPrimitive.Title
      data-slot="dialog-title"
      className={cn(
        "font-heading text-section-title leading-snug font-semibold",
        icon && "flex items-center gap-2",
        className
      )}
      {...props}
    />
  )
}

function DialogDescription({
  className,
  ...props
}: DialogPrimitive.Description.Props) {
  return (
    <DialogPrimitive.Description
      data-slot="dialog-description"
      className={cn(
        "text-sm text-muted-foreground *:[a]:underline *:[a]:underline-offset-3 *:[a]:hover:text-foreground",
        className
      )}
      {...props}
    />
  )
}

export {
  Dialog,
  DialogClose,
  DialogContent,
  DialogDescription,
  DialogFooter,
  DialogHeader,
  DialogOverlay,
  DialogPortal,
  DialogScroll,
  DialogTitle,
  DialogTrigger,
}
