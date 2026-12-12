import { Button as ButtonPrimitive } from "@base-ui/react/button"
import { cva, type VariantProps } from "class-variance-authority"
import { cn } from "cn"

import { Spinner } from "@/components/ui/spinner"

const buttonVariants = cva(
  // No aria-invalid red here: buttons are not validatable controls, so an
  // invalid marker must never paint a red ring on an action. Validation
  // red lives only on input-bearing primitives and the destructive variant.
  "group/button inline-flex shrink-0 cursor-pointer items-center justify-center rounded-control border border-transparent bg-clip-padding text-sm font-medium whitespace-nowrap transition-[color,background-color,border-color,box-shadow,transform] duration-(--motion-instant) ease-(--ease-enter) outline-none select-none focus-visible:ring-2 focus-visible:ring-ring/50 active:not-aria-[haspopup]:scale-[0.97] motion-reduce:active:scale-100 disabled:cursor-not-allowed disabled:opacity-50 [&_svg]:pointer-events-none [&_svg]:shrink-0 [&_svg:not([class*='size-'])]:size-4 data-[loading=true]:pointer-events-none",
  {
    variants: {
      variant: {
        default:
          "bg-primary text-primary-foreground hover:bg-primary-hover active:bg-primary-pressed aria-expanded:bg-primary-pressed",
        outline:
          "border-border bg-input-surface hover:bg-input-surface-hover hover:text-foreground active:bg-pressed aria-expanded:bg-highlight aria-expanded:text-foreground dark:border-input",
        secondary:
          "bg-secondary text-secondary-foreground hover:bg-hover active:bg-pressed aria-expanded:bg-highlight aria-expanded:text-secondary-foreground",
        ghost:
          "hover:bg-hover hover:text-foreground active:bg-pressed aria-expanded:bg-highlight aria-expanded:text-foreground",
        destructive:
          "bg-destructive/10 text-destructive hover:bg-destructive-hover active:bg-destructive-pressed focus-visible:border-destructive/40 focus-visible:ring-destructive/20 dark:bg-destructive/20 dark:focus-visible:ring-destructive/40 aria-expanded:bg-destructive-pressed",
        link: "text-primary underline-offset-4 hover:underline",
      },
      size: {
        default:
          "h-(--density-control) gap-2 px-3 has-data-[icon=inline-end]:pr-2.5 has-data-[icon=inline-start]:pl-2.5",
        xs: "h-7 gap-1 rounded-control px-2.5 text-xs in-data-[slot=button-group]:rounded-control has-data-[icon=inline-end]:pr-2 has-data-[icon=inline-start]:pl-2 [&_svg:not([class*='size-'])]:size-3.5",
        sm: "h-8 gap-1.5 rounded-control px-3 in-data-[slot=button-group]:rounded-control has-data-[icon=inline-end]:pr-2.5 has-data-[icon=inline-start]:pl-2.5 [&_svg:not([class*='size-'])]:size-3.5",
        lg: "h-10 gap-2 px-4 has-data-[icon=inline-end]:pr-3 has-data-[icon=inline-start]:pl-3",
        icon: "size-(--density-control)",
        "icon-xs":
          "size-7 rounded-control in-data-[slot=button-group]:rounded-control [&_svg:not([class*='size-'])]:size-3.5",
        "icon-sm":
          "size-8 rounded-control in-data-[slot=button-group]:rounded-control",
        "icon-lg": "size-10",
      },
    },
    compoundVariants: [
      // Link carries no button chrome: compound classes append after the
      // size variant, and cn() (tailwind-merge semantics) keeps the last
      // h-*/px-*/py-* in each group.
      { variant: "link", class: "h-auto px-0 py-0" },
    ],
    defaultVariants: {
      variant: "default",
      size: "default",
    },
  }
)

function Button({
  className,
  variant = "default",
  size = "default",
  loading = false,
  children,
  ...props
}: ButtonPrimitive.Props &
  VariantProps<typeof buttonVariants> & { loading?: boolean }) {
  return (
    <ButtonPrimitive
      data-slot="button"
      data-loading={loading || undefined}
      aria-busy={loading || undefined}
      disabled={loading || props.disabled}
      className={cn(buttonVariants({ variant, size, className }))}
      {...props}
    >
      {loading ? <Spinner aria-hidden="true" /> : null}
      {children}
    </ButtonPrimitive>
  )
}

export { Button, buttonVariants }
