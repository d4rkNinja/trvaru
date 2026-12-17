import { mergeProps } from "@base-ui/react/merge-props"
import { useRender } from "@base-ui/react/use-render"
import { cva, type VariantProps } from "class-variance-authority"
import { cn } from "@/lib/utils"

const badgeVariants = cva(
  // control radius, no aria-invalid red — badges are labels, not
  // validatable controls. The destructive variant is the only red state.
  "group/badge inline-flex h-5 w-fit min-w-0 shrink-0 items-center justify-center gap-1 overflow-hidden rounded-control border border-transparent px-2 py-(--spacing-group-tight) text-xs font-medium whitespace-nowrap transition-colors has-data-[icon=inline-end]:pr-(--spacing-group) has-data-[icon=inline-start]:pl-(--spacing-group) [&>svg]:pointer-events-none [&>svg:not([class*='size-'])]:size-3 [&>*:not(svg)]:truncate",
  {
    variants: {
      variant: {
        default: "bg-primary text-primary-foreground [a]:hover:bg-primary-hover",
        secondary:
          "bg-secondary text-secondary-foreground [a]:hover:bg-secondary/80",
        destructive:
          "border-destructive/40 bg-transparent text-destructive dark:border-destructive/50 dark:bg-transparent [a]:hover:bg-destructive-hover",
        outline:
          "border-border text-foreground [a]:hover:bg-hover [a]:hover:text-muted-foreground",
        warning:
          "border-border text-destructive [a]:hover:bg-hover [a]:hover:text-destructive",
        tag: "tag-badge-surface",
        ghost:
          "hover:bg-hover hover:text-muted-foreground dark:hover:bg-hover",
        link: "text-primary underline-offset-4 hover:underline",
      },
    },
    defaultVariants: {
      variant: "default",
    },
  }
)

function Badge({
  className,
  variant = "default",
  mono = false,
  capitalize = false,
  ringed = false,
  compact = false,
  render,
  ...props
}: useRender.ComponentProps<"span"> &
  VariantProps<typeof badgeVariants> & {
    /** Monospace family for literal tokens (line numbers, ids). */
    mono?: boolean
    /** Capitalized label (distribution labels from enum values). */
    capitalize?: boolean
    /** Selection ring for the currently chosen chip. */
    ringed?: boolean
    /** Tighter trailing padding for chips with an inline remove action. */
    compact?: boolean
  }) {
  return useRender({
    defaultTagName: "span",
    props: mergeProps<"span">(
      {
        className: cn(
          badgeVariants({ variant }),
          mono && "font-mono",
          capitalize && "capitalize",
          ringed && "ring-2 ring-ring/50",
          compact && "gap-1 pr-1",
          className
        ),
      },
      props
    ),
    render,
    state: {
      slot: "badge",
      variant,
    },
  })
}

export { Badge, badgeVariants }
