import { LoaderCircleIcon } from "lucide-react"

import { cn } from "@/lib/utils"

/**
 * Spinner — shadcn loading indicator. Loading is carried by
 * role="status" and the adjacent label, never an ambient loop
 * (AS-017); the icon itself honors reduced motion via `motion-reduce`.
 */
function Spinner({
  className,
  label = "Loading",
  size,
  ...props
}: Omit<React.ComponentProps<"span">, "children"> & {
  label?: string
  size?: "small" | "large"
}) {
  return (
    <span
      data-slot="spinner"
      role="status"
      aria-label={label}
      className={cn("inline-flex items-center justify-center", className)}
      {...props}
    >
      <LoaderCircleIcon
        aria-hidden="true"
        className={cn(
          "animate-spin motion-reduce:animate-none",
          size === "large" ? "size-6" : size === "small" ? "size-3.5" : "size-4"
        )}
      />
    </span>
  )
}

export { Spinner }
