import type { ReactNode } from "react"

import { cn } from "@/lib/utils"

/**
 * Titled content region without a card wrapper.
 *
 * Hierarchy comes from the heading and spacing, not another boxed border.
 * Use `divided` between stacked sections and `surface` only when a genuine
 * bounded data region (a table, chart plot, or code block) needs an edge.
 */
export function Section({
  title,
  description,
  actions,
  children,
  divided = false,
  surface = false,
  className,
  id,
  headingLevel = 2,
}: {
  title?: ReactNode
  description?: ReactNode
  actions?: ReactNode
  children: ReactNode
  divided?: boolean
  surface?: boolean
  className?: string
  id?: string
  /**
   * Heading rank for the title. Pages own the h1 (PageHeader) and their
   * top-level regions are h2; a Section nested inside another titled
   * region must pass 3 so the outline never repeats the parent rank.
   */
  headingLevel?: 2 | 3
}) {
  const headingId = id ? `${id}-heading` : undefined
  const Heading = headingLevel === 3 ? "h3" : "h2"
  return (
    <section
      aria-labelledby={title ? headingId : undefined}
      className={cn(
        "flex min-w-0 flex-col gap-(--spacing-section)",
        divided && "border-t pt-(--spacing-stack)",
        className,
      )}
    >
      {title || actions ? (
        <div className="flex flex-wrap items-start justify-between gap-(--spacing-section)">
          <div className="min-w-0 space-y-(--spacing-group-tight)">
            {title ? (
              <Heading id={headingId} className="text-section-title font-semibold">
                {title}
              </Heading>
            ) : null}
            {description ? (
              <p className="max-w-prose text-caption text-muted-foreground">
                {description}
              </p>
            ) : null}
          </div>
          {actions ? (
            <div className="flex shrink-0 flex-wrap items-center gap-(--spacing-group)">{actions}</div>
          ) : null}
        </div>
      ) : null}
      <div
        className={cn(
          "min-w-0",
          surface && "overflow-hidden rounded-surface border bg-card",
        )}
      >
        {children}
      </div>
    </section>
  )
}

/** Single-row control strip. Keep primary actions here, not in a second bar. */
export function Toolbar({
  children,
  className,
}: {
  children: ReactNode
  className?: string
}) {
  return (
    // Narrow container: gutters step down before secondary controls stack,
    // so the strip never hides the current filter or primary action.
    <div
      className={cn(
        "flex shrink-0 flex-wrap items-center gap-(--spacing-group) border-b px-(--spacing-page-x) py-(--spacing-group) @max-[28rem]:px-(--spacing-page-x-compact)",
        className,
      )}
    >
      {children}
    </div>
  )
}

/** Label/value pairs for metadata. Values use mono only when technical. */
export function DetailList({
  children,
  className,
  columns = 1,
}: {
  children: ReactNode
  className?: string
  columns?: 1 | 2 | 3 | 4
}) {
  return (
    <dl
      className={cn(
        "grid gap-x-(--spacing-columns) gap-y-(--spacing-section) text-sm",
        columns === 2 && "@min-[28rem]:grid-cols-2",
        columns === 3 && "@min-[28rem]:grid-cols-2 @min-[52rem]:grid-cols-3",
        columns === 4 && "@min-[28rem]:grid-cols-2 @min-[52rem]:grid-cols-4",
        className,
      )}
    >
      {children}
    </dl>
  )
}

export function DetailItem({
  label,
  value,
  mono = false,
  className,
}: {
  label: ReactNode
  value: ReactNode
  mono?: boolean
  className?: string
}) {
  return (
    <div className={cn("min-w-0", className)}>
      <dt className="text-xs text-muted-foreground">{label}</dt>
      <dd
        className={cn(
          "mt-(--spacing-group-tight) min-w-0 break-words",
          mono && "font-mono text-xs tabular-nums",
        )}
      >
        {value}
      </dd>
    </div>
  )
}
