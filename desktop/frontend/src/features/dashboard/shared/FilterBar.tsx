import type { ReactNode } from "react"
import { X } from "lucide-react"

import { Badge } from "@/components/ui/badge"
import { Button } from "@/components/ui/button"

export interface FilterChipDef {
  id: string
  label: string
  onRemove: () => void
}

export function FilterChip({ label, onRemove }: { label: string; onRemove: () => void }) {
  return (
    <Badge variant="secondary" compact className="max-w-64">
      <span className="truncate">{label}</span>
      <button
        type="button"
        aria-label={"Remove filter " + label}
        className="rounded-control p-(--spacing-group-tight) outline-hidden hover:bg-hover focus-visible:ring-2 focus-visible:ring-ring/50"
        onClick={onRemove}
      >
        <X className="size-3" aria-hidden="true" />
      </button>
    </Badge>
  )
}

/**
 * Active-filter summary shared by every dashboard.
 *
 * Chips are removable individually, the summary states what the current set
 * matched, and clearing is one action. Rendering nothing when no filter is
 * active keeps the page quiet by default.
 */
export function FilterBar({
  chips,
  summary,
  onClearAll,
  children,
}: {
  chips: FilterChipDef[]
  summary?: string
  onClearAll?: () => void
  children?: ReactNode
}) {
  if (chips.length === 0) return null
  return (
    <div role="group" className="flex flex-wrap items-center gap-(--spacing-group)" aria-label="Active filters">
      <span className="text-xs text-muted-foreground">Filters:</span>
      {chips.map((chip) => (
        <FilterChip key={chip.id} label={chip.label} onRemove={chip.onRemove} />
      ))}
      {summary ? (
        <span className="ml-auto text-xs text-muted-foreground tabular-nums">{summary}</span>
      ) : null}
      {onClearAll ? (
        <Button type="button" variant="ghost" size="xs" onClick={onClearAll}>
          <X className="size-3.5" aria-hidden="true" /> Clear all
        </Button>
      ) : null}
      {children}
    </div>
  )
}
