import type { CSSProperties } from "react"

import { cn } from "@/lib/utils"
import {
  BRAND_DOT_FIELD,
  BRAND_GLYPH_HEIGHT,
  BRAND_GLYPH_WIDTH,
  BRAND_LETTER_ADVANCE,
  BRAND_MARK_FIELD,
  BRAND_T_PIXELS_COMPACT,
  BRAND_T_PIXELS_FULL,
  BRAND_WORDMARK_LETTERS,
  BRAND_WORDMARK_WIDTH,
  type BrandPixel,
} from "./brand-geometry"

/**
 * Central Trvaru brand components.
 *
 * Every mark is SVG geometry on the shared pixel grid
 * (`brand-geometry.ts`) painted with `currentColor`, so the identity
 * follows the active theme foreground automatically — dark on light
 * themes, light on dark themes, and the inherited foreground token on
 * custom themes — with a transparent ground and no gradients or effects.
 */

interface BrandMarkProps {
  className?: string
  style?: CSSProperties
  /** Accessible name; when set the SVG is exposed as an image, not hidden. */
  label?: string
  /** T variant: `compact` dissolves earlier and reads at 16px. */
  variant?: "full" | "compact"
  /**
   * When true, pixels carry `data-brand-pixel` and an index custom
   * property for staggered assembly animations (splash). Default false:
   * pixels are decoration merged into one path.
   */
  animated?: boolean
}

function pixelPath(pixels: readonly BrandPixel[], ox: number, oy: number, size = 1): string {
  return pixels.map((p) => `M${ox + p.x} ${oy + p.y}h${size}v${size}h${-size}Z`).join("")
}

function dotPath(ox: number, oy: number): string {
  return BRAND_DOT_FIELD.filter((d) => !d.round)
    .map((d) => `M${ox + d.x} ${oy + d.y}h1v1h-1Z`)
    .join("")
}

function dotCircles(ox: number, oy: number) {
  return BRAND_DOT_FIELD.filter((d) => d.round).map((d, i) => (
    <circle key={`dot-${i}`} cx={ox + d.x + 0.5} cy={oy + d.y + 0.5} r={0.5} fill="currentColor" />
  ))
}

/**
 * Pixel-T icon: the T with its dissolving pixel fall — no text, no frame
 * decoration beyond the mark's own dot field (omitted with `bare`).
 * Square by default (`viewBox` is the field extents).
 */
export function BrandIcon({
  className,
  style,
  label,
  variant = "compact",
  animated = false,
  bare = false,
}: BrandMarkProps & { bare?: boolean }) {
  const pixels = variant === "full" ? BRAND_T_PIXELS_FULL : BRAND_T_PIXELS_COMPACT
  const field = bare
    ? { x: 0, y: 0, width: BRAND_GLYPH_WIDTH, height: BRAND_GLYPH_HEIGHT }
    : BRAND_MARK_FIELD
  return (
    <svg
      aria-hidden={label ? undefined : true}
      role={label ? "img" : undefined}
      aria-label={label}
      focusable="false"
      viewBox={`${field.x} ${field.y} ${field.width} ${field.height}`}
      className={cn("shrink-0", className)}
      style={style}
    >
      {!bare ? (
        <>
          <path d={dotPath(0, 0)} fill="currentColor" />
          {dotCircles(0, 0)}
        </>
      ) : null}
      {animated ? (
        pixels.map((p, i) => (
          <rect
            key={`${p.x}-${p.y}`}
            data-brand-pixel=""
            style={{ "--brand-index": i } as CSSProperties}
            x={p.x}
            y={p.y}
            width={1}
            height={1}
            fill="currentColor"
          />
        ))
      ) : (
        <path d={pixelPath(pixels, 0, 0)} fill="currentColor" />
      )}
    </svg>
  )
}

/**
 * TRVARU wordmark. The first letter is the pixel-T glyph itself (with its
 * pixel fall); R V A R U continue on the same chamfered pixel grid. No
 * separate icon is placed beside it.
 */
export function BrandWordmark({
  className,
  style,
  label,
  animated = false,
}: Omit<BrandMarkProps, "variant">) {
  const tPixels = BRAND_T_PIXELS_FULL
  return (
    <svg
      aria-hidden={label ? undefined : true}
      role={label ? "img" : undefined}
      aria-label={label}
      focusable="false"
      viewBox={`0 0 ${BRAND_WORDMARK_WIDTH} ${BRAND_GLYPH_HEIGHT}`}
      className={cn("shrink-0", className)}
      style={style}
      preserveAspectRatio="xMidYMid meet"
    >
      {animated ? (
        tPixels.map((p, i) => (
          <rect
            key={`${p.x}-${p.y}`}
            data-brand-pixel=""
            style={{ "--brand-index": i } as CSSProperties}
            x={p.x}
            y={p.y}
            width={1}
            height={1}
            fill="currentColor"
          />
        ))
      ) : (
        <path d={pixelPath(tPixels, 0, 0)} fill="currentColor" />
      )}
      {BRAND_WORDMARK_LETTERS.map((letter, index) => {
        const ox = BRAND_GLYPH_WIDTH + index * BRAND_LETTER_ADVANCE + 1
        const d = letter.rects
          .map(([x, y, w, h]) => `M${ox + x} ${y}h${w}v${h}h${-w}Z`)
          .join("")
        return <path key={`${letter.name}-${index}`} d={d} fill="currentColor" />
      })}
    </svg>
  )
}

/**
 * Lockup: pixel-T icon beside the TRVARU wordmark. Use only where the
 * horizontal space exists; compact surfaces use `BrandIcon` alone.
 */
export function BrandLockup({ className, style }: { className?: string; style?: CSSProperties }) {
  return (
    <span aria-hidden="true" className={cn("inline-flex items-center gap-2", className)} style={style}>
      <BrandIcon className="h-[1.1em] w-auto" />
      <BrandWordmark className="h-[1.1em] w-auto" />
    </span>
  )
}
