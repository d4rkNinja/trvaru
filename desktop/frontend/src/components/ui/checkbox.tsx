"use client"

import { Checkbox as CheckboxPrimitive } from "@base-ui/react/checkbox"
import { cn } from "@/lib/utils"

function Checkbox({ className, children, ...props }: CheckboxPrimitive.Root.Props) {
  // cutout check (acid) or a coral bar when indeterminate. Base UI
  // state (checked/indeterminate/disabled) drives the indicator.
  return (
    <CheckboxPrimitive.Root
      data-slot="checkbox"
      className={cn(
        "peer relative inline-grid shrink-0 place-items-center outline-none group-has-disabled/field:opacity-50 group-has-[:focus-visible]/field-label:outline-hidden after:absolute after:-inset-x-3 after:-inset-y-2 aria-invalid:ring-2 aria-invalid:ring-destructive/20 dark:aria-invalid:ring-destructive/40",
        className
      )}
      {...props}
    >
      {children}
      <CheckboxPrimitive.Indicator
        data-slot="checkbox-indicator"
        className="grid place-content-center transition-none"
      >
        <i aria-hidden="true" />
      </CheckboxPrimitive.Indicator>
    </CheckboxPrimitive.Root>
  )
}

export { Checkbox }
