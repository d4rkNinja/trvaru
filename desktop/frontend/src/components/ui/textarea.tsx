import * as React from "react"
import { cn } from "@/lib/utils"

function Textarea({
  className,
  technical = false,
  mono = false,
  bare = false,
  relaxed = false,
  editor = false,
  masked = false,
  ...props
}: React.ComponentProps<"textarea"> & {
  /** Monospace 12px treatment for structured text (arguments, env content). */
  technical?: boolean
  /** Monospace family at the base size (secret multiline fields). */
  mono?: boolean
  /** Border/shadow/ring-free embedded text area (dialog-embedded editors). */
  bare?: boolean
  /** Relaxed 20px line height for dense mono blocks. */
  relaxed?: boolean
  /** Full-pane note editor surface (chrome-free, technical type, inset ring). */
  editor?: boolean
  /** Masked-value rendering: glyphs and selection are transparent. */
  masked?: boolean
}) {
  return (
    <textarea
      data-slot="textarea"
      className={cn(
        "flex field-sizing-content min-h-16 w-full rounded-control border border-input border-l-2 border-l-foreground bg-input-surface px-3 py-(--spacing-section) text-base transition-colors duration-(--motion-instant) ease-(--ease-enter) outline-none placeholder:text-muted-foreground hover:bg-input-surface-hover focus-visible:ring-2 focus-visible:ring-ring/50 focus-visible:border-l-ring disabled:cursor-not-allowed disabled:opacity-50 aria-invalid:border-destructive aria-invalid:ring-2 aria-invalid:ring-destructive/20 md:text-sm dark:aria-invalid:border-destructive/50 dark:aria-invalid:ring-destructive/40",
        technical && "font-mono text-xs md:text-xs",
        mono && "font-mono",
        bare && "border-0 shadow-none focus-visible:ring-0",
        relaxed && "leading-5",
        editor &&
          "rounded-none border-0 px-4 py-3 font-technical text-sm leading-6 shadow-none focus-visible:ring-2 focus-visible:ring-ring/40 focus-visible:ring-inset",
        masked && "text-transparent selection:bg-transparent selection:text-transparent",
        className
      )}
      {...props}
    />
  )
}

export { Textarea }
