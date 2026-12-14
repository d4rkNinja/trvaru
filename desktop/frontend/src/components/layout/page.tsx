import type { ReactNode } from "react"

import { cn } from "@/lib/utils"

/**
 * Shared page-level layout primitives.
 *
 * Every workspace screen uses the same gutter, heading scale, and section
 * rhythm so navigation never changes the page geometry. These are layout
 * primitives only: they carry no data or authorization behavior.
 */
export function Page({
  children,
  className,
  scroll = true,
}: {
  children: ReactNode
  className?: string
  /** Set false when the page owns an internal scroll region. */
  scroll?: boolean
}) {
  return (
    <div
      className={cn(
        "flex min-h-0 min-w-0 flex-1 flex-col",
        scroll ? "overflow-x-clip overflow-y-auto" : "overflow-hidden",
        className,
      )}
    >
      {children}
    </div>
  )
}

export function PageHeader({
  title,
  description,
  actions,
  meta,
  children,
  className,
}: {
  title?: ReactNode
  description?: ReactNode
  actions?: ReactNode
  meta?: ReactNode
  children?: ReactNode
  className?: string
}) {
  // Title-less headers render raw children (project detail, record strips):
  // the caller owns the inner layout while the primitive owns the inset.
  if (!title && !description && !actions && !meta) {
    return (
      // Title-less headers render raw children: same py-2 vertical rhythm
      // as the titled row so every page aligns to one inset.
      <header
        className={cn(
          "flex shrink-0 flex-wrap items-start gap-3 border-b px-(--spacing-page-x) py-2 @max-[28rem]:px-2",
          className,
        )}
      >
        {children}
      </header>
    )
  }
  // Compact title row: heading plus purpose on one baseline, then the
  // meta/action row below it. Stacking (not side-by-side) keeps the
  // refresh control and vault context from ever painting over the h1 at
  // narrow widths. Gutters stay on the 4px scale and step down below the
  // 28rem container band before secondary controls wrap.
  return (
    <header
      className={cn(
        "flex shrink-0 flex-col gap-2 border-b px-(--spacing-page-x) py-2 @max-[28rem]:px-2",
        className,
      )}
    >
      {title || description || actions || meta ? (
        // Two-row title block: heading row first, meta/action row below.
        // The second row wraps internally and never paints over the h1.
        <div className="flex min-w-0 flex-col gap-1.5">
          <div className="flex min-w-0 flex-wrap items-baseline gap-x-3 gap-y-1">
            {title ? (
              <h1 className="shrink-0 text-page-title font-semibold tracking-tight text-balance">
                {title}
              </h1>
            ) : null}
            {description ? (
              <p className="min-w-0 flex-1 truncate text-sm leading-5 text-muted-foreground">
                {description}
              </p>
            ) : null}
          </div>
          {actions || meta ? (
            <div className="flex flex-wrap items-center gap-2">
              {meta}
              {actions}
            </div>
          ) : null}
        </div>
      ) : null}
      {children ? (
        <div className="flex flex-wrap items-end gap-2">{children}</div>
      ) : null}
    </header>
  )
}

export function PageBody({
  children,
  className,
  flush = false,
}: {
  children: ReactNode
  className?: string
  /**
   * Flush bodies sit inside an already-padded scroll region (list/detail
   * panes): they keep the section rhythm but must not re-apply the page
   * inset, which would double the shell-to-content distance.
   */
  flush?: boolean
}) {
  return (
    // Narrow widths reduce gutters before stacking secondary controls: the
    // page inset steps down below the 28rem container band, so the current
    // context (title, search, primary action) stays visible instead of
    // pushing identity off-screen.
    <div
      className={cn(
        "flex min-h-0 flex-1 flex-col gap-4 py-3",
        flush ? null : "px-(--spacing-page-x) @max-[28rem]:px-2",
        className,
      )}
    >
      {children}
    </div>
  )
}

/**
 * Page-inset wrapper for a sibling region that shares the page's horizontal
 * inset (e.g. a sticky section rail beside a flush body). The layout
 * primitives stay the single owner of the inset value; screens never retype
 * `px-(--spacing-page-x)` next to them.
 */
export function PageInset({
  children,
  className,
}: {
  children: ReactNode
  className?: string
}) {
  return <div className={cn("px-(--spacing-page-x)", className)}>{children}</div>
}
