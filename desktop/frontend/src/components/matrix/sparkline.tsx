import { cn } from "@/lib/utils"

/**
 * Minimal trend line for one metric.
 *
 * Renders only measured values supplied by the caller (never a synthetic
 * baseline) and inherits its color from the surrounding text, so a tile can
 * keep it quiet while an attention tile can tint it. The accessible label
 * carries the meaning; the line is decorative shape.
 */
export function Sparkline({
  values,
  label,
  className,
}: {
  values: number[]
  label: string
  className?: string
}) {
  if (values.length < 2) return null
  const width = 100
  const height = 28
  const max = Math.max(...values)
  const min = Math.min(...values)
  const span = max - min || 1
  const points = values
    .map((value, index) => {
      const x = (index / (values.length - 1)) * width
      const y = height - ((value - min) / span) * (height - 4) - 2
      return x.toFixed(2) + "," + y.toFixed(2)
    })
    .join(" ")
  return (
    <svg
      viewBox={"0 0 " + width + " " + height}
      preserveAspectRatio="none"
      role="img"
      aria-label={label}
      className={cn("h-4 w-14 shrink-0 overflow-visible", className)}
    >
      <polyline
        points={points}
        fill="none"
        stroke="currentColor"
        strokeWidth={1.5}
        strokeLinecap="round"
        strokeLinejoin="round"
        vectorEffect="non-scaling-stroke"
      />
    </svg>
  )
}
