import * as React from "react"
import { Input as InputPrimitive } from "@base-ui/react/input"
import { cn } from "@/lib/utils"

function Input({
  className,
  type,
  technical = false,
  mono = false,
  compact = false,
  sm = false,
  iconStart = false,
  frameless = false,
  ...props
}: React.ComponentProps<"input"> & {
  /** Monospace 12px treatment for identifiers, paths, and commands. */
  technical?: boolean
  /** Monospace family at the base size (command text fields). */
  mono?: boolean
  /** 12px text (dense filter/table-toolbar fields). */
  compact?: boolean
  /** 14px text on small screens too (search fields with leading icons). */
  sm?: boolean
  /** Left padding clears an absolutely positioned leading icon. */
  iconStart?: boolean
  /** Borderless inline title field: chrome appears on focus. */
  frameless?: boolean
}) {
  return (
    <InputPrimitive
      type={type}
      data-slot="input"
      className={cn(
        // ruled-underline + end-mark treatment carried by the bottom
        // accent bar (focus) via the ring below; geometry stays h-9.
        "h-9 w-full min-w-0 rounded-control border border-input bg-input-surface px-(--spacing-section) py-(--spacing-group) text-base shadow-[inset_0_-2px_0_var(--border)] transition-colors duration-(--motion-instant) ease-(--ease-enter) outline-none file:inline-flex file:h-6 file:border-0 file:bg-transparent file:text-sm file:font-medium file:text-foreground placeholder:text-muted-foreground hover:bg-input-surface-hover focus-visible:ring-2 focus-visible:ring-ring/50 focus-visible:shadow-[inset_0_-2px_0_var(--focus)] disabled:pointer-events-none disabled:cursor-not-allowed disabled:opacity-50 aria-invalid:border-destructive aria-invalid:ring-2 aria-invalid:ring-destructive/20 aria-invalid:shadow-[inset_0_-2px_0_var(--red)] md:text-sm dark:aria-invalid:border-destructive/50 dark:aria-invalid:ring-destructive/40",
        technical && "font-mono text-xs md:text-xs",
        mono && "font-mono",
        compact && "text-xs md:text-xs",
        sm && "text-sm",
        iconStart && "pl-8",
        frameless &&
          "border-transparent bg-transparent px-(--spacing-group-tight) font-semibold shadow-none focus-visible:border-input focus-visible:bg-background",
        className
      )}
      {...props}
    />
  )
}

export { Input }
