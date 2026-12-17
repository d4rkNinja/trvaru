import { Collapsible as CollapsiblePrimitive } from "@base-ui/react/collapsible"
import { cn } from "@/lib/utils"

function Collapsible({
  className,
  framed = false,
  ruled = false,
  ...props
}: CollapsiblePrimitive.Root.Props & {
  /** Framed case: surface rounding + border around the disclosure. */
  framed?: boolean
  /** Section case: top rule + 12px top inset above the trigger. */
  ruled?: boolean
}) {
  return (
    <CollapsiblePrimitive.Root
      data-slot="collapsible"
      className={cn(
        "flex w-full flex-col",
        framed && "rounded-surface border",
        ruled && "border-t pt-3",
        className
      )}
      {...props}
    />
  )
}

// One trigger, five explicit geometries. `row` is the full-width padded
// row (the default); `ruled` is the row under a section rule (muted label,
// transparent hover); `framed` is the dashed advanced-options case;
// `inline` is a compact text disclosure whose padding is offset by a
// negative margin so label/chevron sit on the text edge while the focus
// ring keeps breathing room; `icon` is a fixed square chevron-only
// trigger. Padding lives here only — call sites never add px-0 overrides,
// which tailwind-merge would silently apply.
function CollapsibleTrigger({
  className,
  variant = "row",
  ...props
}: CollapsiblePrimitive.Trigger.Props & {
  variant?: "row" | "ruled" | "framed" | "inline" | "icon"
}) {
  const variantClass =
    variant === "row"
      ? "flex w-full items-center justify-between gap-3 rounded-control px-3 py-(--spacing-section) text-left text-sm font-medium hover:bg-hover"
      : variant === "ruled"
        ? "flex w-full items-center justify-between gap-3 rounded-control px-3 py-3 text-left text-sm font-medium text-muted-foreground hover:bg-transparent hover:text-foreground"
        : variant === "framed"
          ? "flex w-full items-center justify-between gap-3 rounded-control border border-dashed px-3 py-2 text-left text-control font-medium hover:bg-hover"
          : variant === "inline"
            ? "inline-flex items-center gap-(--spacing-group) rounded-control px-2 -mx-2 py-1 text-control font-medium text-muted-foreground hover:bg-hover hover:text-foreground"
            : "inline-flex size-8 shrink-0 items-center justify-center rounded-control hover:bg-hover"
  return (
    <CollapsiblePrimitive.Trigger
      data-slot="collapsible-trigger"
      data-variant={variant}
      className={cn(
        variantClass,
        "cursor-pointer transition-colors duration-(--motion-instant) ease-(--ease-enter) outline-none focus-visible:ring-2 focus-visible:ring-ring/50 disabled:pointer-events-none disabled:opacity-50 aria-disabled:pointer-events-none aria-disabled:opacity-50 data-[disabled]:pointer-events-none data-[disabled]:opacity-50 motion-reduce:transition-none [&_svg]:shrink-0",
        className
      )}
      {...props}
    />
  )
}

function CollapsibleContent({
  className,
  inset,
  stack,
  framed = false,
  animate = false,
  ...props
}: CollapsiblePrimitive.Panel.Props & {
  /** Top inset before the panel content: `sm` 8px, `md` 12px. */
  inset?: "sm" | "md"
  /** Grid stack rhythm inside the panel (`3` = 12px, `4` = 16px gaps). */
  stack?: "3" | "4"
  /** Edge-padding case: content padded to the trigger's 12px edge. */
  framed?: boolean
  /** Fade-in on open (the one animated disclosure case). */
  animate?: boolean
}) {
  return (
    <CollapsiblePrimitive.Panel
      data-slot="collapsible-content"
      // Measured-height reveal (the accordion exception): Base UI sets the
      // panel height, this transitions it. Same mechanism the vendored
      // trace primitive uses; replacing it would reintroduce the snap.
      className={cn(
        "h-(--collapsible-panel-height) min-w-0 overflow-hidden transition-[height] duration-(--motion-layout) ease-(--ease-enter) data-ending-style:h-0 data-starting-style:h-0 motion-reduce:transition-none",
        inset === "sm" && "pt-2",
        inset === "md" && "pt-3",
        stack && "grid",
        stack === "3" && "gap-3",
        stack === "4" && "gap-4",
        framed && "grid gap-2 px-3 pb-3",
        animate && "data-open:animate-in data-open:fade-in-0 motion-reduce:animate-none",
        className,
      )}
      {...props}
    />
  )
}

export { Collapsible, CollapsibleTrigger, CollapsibleContent }
