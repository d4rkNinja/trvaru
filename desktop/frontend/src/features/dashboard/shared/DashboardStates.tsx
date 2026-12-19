import type { ReactNode } from "react"
import { TriangleAlert } from "lucide-react"

import { Alert, AlertDescription, AlertTitle } from "@/components/ui/alert"
import { Button } from "@/components/ui/button"
import { Skeleton } from "@/components/ui/skeleton"
import { cn } from "@/lib/utils"

/**
 * Shared dashboard state surfaces.
 *
 * Loading, error and section heading treatments are defined once so every
 * dashboard distinguishes "still loading", "failed", and "honestly empty"
 * the same way.
 */
export function DashboardLoadingSkeleton({
  label,
  rows = 3,
  className,
}: {
  label: string
  rows?: number
  className?: string
}) {
  return (
    <div
      className={cn("grid gap-2", className)}
      aria-busy="true"
      aria-label={label}
      role="status"
    >
      {Array.from({ length: rows }, (_, index) => (
        <Skeleton key={index} className={index === 0 ? "h-16 w-full" : "h-9 w-full"} />
      ))}
    </div>
  )
}

export function DashboardErrorState({
  title = "Dashboard unavailable",
  message,
  onRetry,
}: {
  title?: string
  message: string
  onRetry?: () => void
}) {
  return (
    <Alert variant="destructive">
      <TriangleAlert aria-hidden="true" />
      <AlertTitle>{title}</AlertTitle>
      <AlertDescription row className="flex flex-col items-start">
        <span>{message}</span>
        {onRetry ? (
          <Button type="button" size="sm" variant="outline" onClick={onRetry}>
            Retry
          </Button>
        ) : null}
      </AlertDescription>
    </Alert>
  )
}

export function SectionHeading({
  id,
  title,
  description,
  actions,
  className,
}: {
  id?: string
  title: string
  description?: string
  actions?: ReactNode
  className?: string
}) {
  return (
    <header
      className={cn(
        "flex flex-wrap items-end justify-between gap-(--spacing-group) border-b pb-(--spacing-group)",
        className,
      )}
    >
      <div className="grid min-w-0 gap-(--spacing-group-tight)">
        <h2 id={id} className="text-sm font-medium">
          {title}
        </h2>
        {description ? (
          <p className="max-w-prose text-xs text-muted-foreground">{description}</p>
        ) : null}
      </div>
      {actions ? <div className="flex flex-wrap items-center gap-2">{actions}</div> : null}
    </header>
  )
}
