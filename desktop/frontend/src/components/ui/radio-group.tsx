import { Radio as RadioPrimitive } from "@base-ui/react/radio"
import { RadioGroup as RadioGroupPrimitive } from "@base-ui/react/radio-group"
import { cn } from "@/lib/utils"

function RadioGroup({
  className,
  gap,
  ...props
}: RadioGroupPrimitive.Props & {
  /** Option stack gap: default 8px, `3`/`4` are the 12/16px steps. */
  gap?: "3" | "4"
}) {
  return (
    <RadioGroupPrimitive
      data-slot="radio-group"
      className={cn(
        "grid w-full gap-2",
        gap === "3" && "gap-3",
        gap === "4" && "gap-4",
        className
      )}
      {...props}
    />
  )
}

function RadioGroupItem({ className, ...props }: RadioPrimitive.Root.Props) {
  // central pigment mark when checked.
  return (
    <RadioPrimitive.Root
      data-slot="radio-group-item"
      className={cn(
        "group/radio-group-item peer relative inline-grid shrink-0 place-items-center outline-none group-has-[:focus-visible]/field-label:outline-hidden after:absolute after:-inset-x-3 after:-inset-y-2 aria-invalid:ring-2 aria-invalid:ring-destructive/20 dark:aria-invalid:ring-destructive/40",
        className
      )}
      {...props}
    >
      <RadioPrimitive.Indicator
        data-slot="radio-group-indicator"
        className="grid place-items-center"
      >
        <span aria-hidden="true" />
      </RadioPrimitive.Indicator>
    </RadioPrimitive.Root>
  )
}

export { RadioGroup, RadioGroupItem }
