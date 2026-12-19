import { cn } from "@/lib/utils"

export type ComparisonMode = "off" | "previous"

/**
 * Comparison switch for dashboards whose engine response carries a previous
 * equal-length period. The control is disabled (never hidden silently) when
 * no comparable window exists, with the reason in its title.
 */
export function ComparisonSelector({
  value,
  onChange,
  disabled,
  disabledReason = "No comparable previous period is available for this range.",
}: {
  value: ComparisonMode
  onChange: (next: ComparisonMode) => void
  disabled?: boolean
  disabledReason?: string
}) {
  const options: Array<{ id: ComparisonMode; label: string }> = [
    { id: "off", label: "This period" },
    { id: "previous", label: "vs previous" },
  ]
  return (
    <div className="grid gap-1">
      <span className="text-xs text-muted-foreground">Compare</span>
      <div
        role="group"
        aria-label="Comparison period"
        title={disabled ? disabledReason : undefined}
        className={cn(
          "inline-flex h-8 items-center rounded-control border bg-card p-px",
          disabled && "opacity-60",
        )}
      >
        {options.map((option) => {
          const active = value === option.id
          return (
            <button
              key={option.id}
              type="button"
              aria-pressed={active}
              disabled={disabled}
              onClick={() => onChange(option.id)}
              className={cn(
                "h-full rounded-control px-2 text-xs transition-colors motion-reduce:transition-none",
                active
                  ? "bg-muted font-medium text-foreground"
                  : "text-muted-foreground hover:bg-hover hover:text-foreground",
                "focus-visible:ring-2 focus-visible:ring-ring/50 focus-visible:outline-none disabled:pointer-events-none",
              )}
            >
              {option.label}
            </button>
          )
        })}
      </div>
    </div>
  )
}
