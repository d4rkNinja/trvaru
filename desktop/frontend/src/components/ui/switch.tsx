"use client"

import { Switch as SwitchPrimitive } from "@base-ui/react/switch"
import { cn } from "@/lib/utils"

function Switch({
  className,
  size = "default",
  ...props
}: SwitchPrimitive.Root.Props & {
  size?: "sm" | "default"
}) {
  // semantics (checked state, keyboard, aria) stay; the thumb carries
  // the ON/OFF lettering the upstream lever slides between. The root
  // is a plain block (upstream display:block): the 200%-height thumb
  // column starts at the top edge and `translate` in controls.css
  // slides it by half its own height — centering it (items-center)
  // would show the ON/OFF seam instead of one label.
  return (
    <SwitchPrimitive.Root
      data-slot="switch"
      data-size={size}
      className={cn(
        "peer group/switch relative inline-block shrink-0 overflow-hidden outline-none group-has-[:focus-visible]/field-label:outline-hidden after:absolute after:-inset-x-3 after:-inset-y-2 aria-invalid:ring-2 aria-invalid:ring-destructive/20 data-[size=default]:w-[3.71rem] data-[size=default]:h-[2.25rem] data-[size=sm]:w-[2.96rem] data-[size=sm]:h-[2rem] data-disabled:cursor-not-allowed data-disabled:opacity-50",
        className
      )}
      {...props}
    >
      <SwitchPrimitive.Thumb
        data-slot="switch-thumb"
        aria-hidden="true"
        className="pointer-events-none flex h-[200%] flex-col"
      >
        <span className="grid flex-1 place-items-center">ON</span>
        <span className="grid flex-1 place-items-center">OFF</span>
      </SwitchPrimitive.Thumb>
    </SwitchPrimitive.Root>
  )
}

export { Switch }
