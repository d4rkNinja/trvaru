import { Toggle as TogglePrimitive } from "@base-ui/react/toggle"
import { cva, type VariantProps } from "class-variance-authority"
import { cn } from "@/lib/utils"

const toggleVariants = cva(
  // the quiet field; pressed reads through the highlight token.
  "group/toggle inline-flex cursor-pointer items-center justify-center gap-1 rounded-control text-control font-medium whitespace-nowrap transition-colors duration-(--motion-instant) ease-(--ease-enter) outline-none hover:bg-hover hover:text-foreground active:bg-pressed focus-visible:ring-2 focus-visible:ring-ring/50 disabled:cursor-not-allowed disabled:opacity-50 aria-invalid:border-destructive aria-invalid:ring-2 aria-invalid:ring-destructive/20 aria-pressed:bg-highlight aria-pressed:text-foreground data-[state=on]:bg-highlight data-[state=on]:text-foreground dark:aria-invalid:border-destructive/50 dark:aria-invalid:ring-destructive/40 [&_svg]:pointer-events-none [&_svg]:shrink-0 [&_svg:not([class*='size-'])]:size-4",
  {
    variants: {
      variant: {
        default: "bg-transparent",
        outline: "border border-input bg-transparent hover:bg-hover",
      },
      size: {
        // Toggle buttons sit in the same rows as regular (36px) and
        // compact (32px) controls: default matches default/icon,
        // sm matches sm/icon-sm.
        default:
          "h-9 min-w-9 px-3 has-data-[icon=inline-end]:pr-(--spacing-section) has-data-[icon=inline-start]:pl-(--spacing-section) [&_svg:not([class*='size-'])]:size-4",
        sm: "h-8 min-w-8 rounded-control px-3 text-xs has-data-[icon=inline-end]:pr-2 has-data-[icon=inline-start]:pl-2 [&_svg:not([class*='size-'])]:size-3.5",
        lg: "h-10 min-w-10 px-(--spacing-stack) text-sm has-data-[icon=inline-end]:pr-2 has-data-[icon=inline-start]:pl-2 [&_svg:not([class*='size-'])]:size-4",
      },
    },
    defaultVariants: {
      variant: "default",
      size: "default",
    },
  }
)

function Toggle({
  className,
  variant = "default",
  size = "default",
  ...props
}: TogglePrimitive.Props & VariantProps<typeof toggleVariants>) {
  return (
    <TogglePrimitive
      data-slot="toggle"
      className={cn(toggleVariants({ variant, size, className }))}
      {...props}
    />
  )
}

export { Toggle, toggleVariants }
