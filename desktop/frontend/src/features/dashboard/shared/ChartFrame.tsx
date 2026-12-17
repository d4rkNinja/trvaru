import { useId, type ReactNode } from "react"

import { cn } from "@/lib/utils"

/**
 * Section frame for one analytical question.
 *
 * Headings and descriptions carry the hierarchy. The frame is deliberately
 * borderless: each widget is separated from its neighbours by the grid
 * gap and one hairline on its top edge, never by its own bordered box,
 * so dashboard sections read as one continuous workspace instead of a
 * grid of cards. The first frame in a grid sits directly under the page
 * header rule, so it drops its own top border (`first:`) instead of
 * doubling it; the padding keeps content off the divider and the grid
 * gap keeps neighbouring sections apart.
 */
export function ChartFrame({
  title,
  description,
  actions,
  children,
  footer,
  className,
}: {
  title: string
  description?: string
  actions?: ReactNode
  children: ReactNode
  footer?: ReactNode
  className?: string
}) {
  const id = useId()
  return (
    <section
      aria-labelledby={id}
      className={cn("@container flex min-w-0 flex-col gap-(--spacing-section) border-t border-border pt-3 first:border-t-0 first:pt-0", className)}
    >
      <header className="flex flex-wrap items-start justify-between gap-2">
        <div className="min-w-0 space-y-(--spacing-group-tight)">
          <h3 id={id} className="text-sm font-medium">
            {title}
          </h3>
          {description ? <p className="max-w-prose text-xs text-muted-foreground">{description}</p> : null}
        </div>
        {actions ? <div className="flex items-center gap-2">{actions}</div> : null}
      </header>
      <div className="min-w-0">{children}</div>
      {footer ? <div className="text-xs text-muted-foreground">{footer}</div> : null}
    </section>
  )
}
