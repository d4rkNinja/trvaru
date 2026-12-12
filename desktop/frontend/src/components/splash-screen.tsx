import { BrandIcon, BrandWordmark } from "@/components/brand"
import { cn } from "@/lib/utils"
import styles from "./splash-screen.module.css"

/**
 * Startup splash — the Trvaru brand beat.
 *
 * The pixel-T assembles pixel by pixel (each pixel carries its
 * `--brand-index`), then the TRVARU wordmark reveals behind it. No
 * progress bar and no fake percentage: the splash is driven by real
 * initialization — `App` holds this phase until the engine answers and
 * only then schedules the exit fade via `splash-timing.ts`, so a slow
 * boot is never artificially delayed and a fast boot still gets the
 * minimum brand beat. Under prefers-reduced-motion every animation is
 * disabled and the static identity shows immediately (AS-017).
 */
export function SplashScreen({ exiting = false }: { exiting?: boolean }) {
  return (
    <div
      role="status"
      aria-live="polite"
      aria-label="Trvaru is starting"
      data-exiting={exiting ? "true" : "false"}
      className={cn(
        "relative flex min-h-full flex-col items-center justify-center gap-6 overflow-hidden bg-background px-6 text-center",
        styles.root,
        exiting && styles.exiting,
      )}
    >
      {/* Restrained dot-matrix field: deterministic specks at very low
          opacity, a few breathing slowly. Pure decoration (aria-hidden);
          the static identity below never depends on it. */}
      <div aria-hidden="true" className={cn("pointer-events-none absolute inset-0", styles.field)}>
        {DOT_SPECKS.map((speck, i) => (
          <span
            key={i}
            className={cn("absolute size-1 bg-foreground", i % 7 === 0 && styles.breathe)}
            style={
              {
                "--splash-left": speck.left,
                "--splash-top": speck.top,
                "--splash-opacity": speck.opacity,
                "--splash-delay": speck.delay,
              } as React.CSSProperties
            }
          />
        ))}
      </div>
      <div className="relative flex flex-col items-center gap-4">
        <BrandIcon
          animated
          variant="full"
          className={cn("size-20 text-foreground", styles.mark)}
        />
        <BrandWordmark animated label="Trvaru" className={cn("h-6 w-auto text-foreground", styles.wordmark)} />
        <p className={cn("text-sm text-muted-foreground", styles.caption)}>
          Preparing your secure vault
        </p>
      </div>
    </div>
  )
}

/** Deterministic specks so the field is stable across renders. */
const DOT_SPECKS: readonly { left: string; top: string; opacity: number; delay: string }[] = (() => {
  const specks: { left: string; top: string; opacity: number; delay: string }[] = []
  let seed = 17
  const next = () => {
    seed = (seed * 1103515245 + 12345) % 2147483648
    return seed / 2147483648
  }
  for (let i = 0; i < 42; i += 1) {
    specks.push({
      left: `${(next() * 96 + 2).toFixed(1)}%`,
      top: `${(next() * 92 + 4).toFixed(1)}%`,
      opacity: 0.04 + next() * 0.05,
      delay: `${(next() * 4).toFixed(2)}s`,
    })
  }
  return specks
})()
