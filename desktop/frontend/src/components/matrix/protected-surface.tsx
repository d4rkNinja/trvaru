
import type { ReactNode } from "react"

import { cn } from "@/lib/utils"

import styles from "./protected-surface.module.css"

/**
 * Protected reading surface for authentication content over the animated dot
 * field.
 *
 * The near-opaque, theme-aware backdrop keeps moving dots out from behind
 * text, inputs, and buttons, while a gradient mask feathers every edge so the
 * surface dissolves into the surrounding field instead of reading as a card.
 * There is deliberately no border, shadow, or rounding: separation comes from
 * the fill and the feather alone. Content keeps 28px of internal padding and
 * stays above the backdrop in the same stacking context.
 */
export function ProtectedSurface({
  children,
  className,
}: {
  children: ReactNode
  className?: string
}) {
  return (
    <div className={cn(styles.surface, className)}>
      <div className={styles.backdrop} aria-hidden="true" />
      <div className={styles.content}>{children}</div>
    </div>
  )
}
