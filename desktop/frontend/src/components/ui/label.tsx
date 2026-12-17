"use client"

import * as React from "react"
import { cn } from "@/lib/utils"

function Label({
  className,
  size,
  plain = false,
  relaxed = false,
  tight = false,
  ...props
}: React.ComponentProps<"label"> & {
  /** Text size: control (default), 14px (`sm`), or 12px (`xs`, filter labels). */
  size?: "sm" | "xs"
  /** Regular weight for checkbox/switch option labels. */
  plain?: boolean
  /** Relaxed 20px line height for wrapped acknowledgment labels. */
  relaxed?: boolean
  /** Tighter 6px icon gap (icon + label rows). */
  tight?: boolean
}) {
  return (
    <label
      data-slot="label"
      className={cn(
        "flex items-center gap-2 text-control leading-snug font-medium select-none group-data-[disabled=true]:pointer-events-none group-data-[disabled=true]:opacity-50 peer-disabled:cursor-not-allowed peer-disabled:opacity-50",
        size === "sm" && "text-sm",
        size === "xs" && "text-xs",
        plain && "font-normal",
        relaxed && "leading-5",
        tight && "gap-(--spacing-group)",
        className
      )}
      {...props}
    />
  )
}

export { Label }
