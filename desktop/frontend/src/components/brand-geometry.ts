/**
 * Trvaru brand geometry — the single source of truth for every Trvaru mark.
 *
 * Reconstructed programmatically from the supplied reference artwork
 * (`Trvaru.png`, 1774×887 transparent lockup) by sampling its alpha channel:
 * the reference is pure white (255,255,255) with varying alpha on a
 * transparent ground. The mark occupies ~x215-575 / y230-600 and the
 * wordmark ~x840-1660 / y280-580. All coordinates below are the normalized
 * result on a shared pixel grid, so the icon and the wordmark's leading T
 * are the same glyph at different scales.
 *
 * Grid law (unit = 1 field):
 * - Glyph grid: 13 columns × 11 rows. Cap height 11, stem width 3
 *   (columns 5-7), crossbar rows 0-2, with 45° chamfered corners.
 * - The T dissolves down-left from the stem foot (rows 9-10) — the
 *   signature "pixel fall" from the reference wordmark.
 * - Dot matrix: 13×13 field around the mark. Plain dots are 1-unit squares;
 *   interior dots are 1-unit circles. The frame is broken at the middle of
 *   the left and right edges, and the bottom-left corner drops lower dots
 *   as the T pixels fall diagonally.
 * - Wordmark: R V A R U follow on the same 13×11 cap grid with 2-unit
 *   tracking, geometric chamfered outlines, and a square counter dot in A.
 *
 * Two decay variants exist:
 * - `full` — solid T with the pixel-fall trail (wordmark + splash).
 * - `compact` — the stem dissolves one step earlier; used at app-icon and
 *   favicon sizes so the trail reads at 16px.
 */

/** One filled pixel cell on the 13×11 glyph grid. */
export interface BrandPixel {
  readonly x: number
  readonly y: number
}

const px = (x: number, y: number): BrandPixel => ({ x, y })

/**
 * Solid T + pixel fall, 13×11. Crossbar rows 0-2 with 2-unit chamfers on
 * the outer top corners and 45° steps; stem columns 5-7 rows 3-8; the fall
 * steps down-left: (4,9), (4,10-11 on the 13-row field below) — here kept
 * inside the 11-row grid as (4,9) and (3,10) plus (4,10) to match the
 * reference dissolve.
 */
export const BRAND_T_PIXELS_FULL: readonly BrandPixel[] = (() => {
  const cells: BrandPixel[] = []
  // The row loops already include the crossbar's chamfered corners.
  const bar: ReadonlyArray<readonly [number, number]> = [
    [0, 2],
    [12, 2],
  ]
  for (const [x, y] of bar) cells.push(px(x, y))
  for (let y = 0; y <= 2; y += 1) {
    for (let x = 1; x <= 11; x += 1) {
      if (y === 0 && (x < 2 || x > 10)) continue
      if (y === 1 && (x < 1 || x > 11)) continue
      if (y === 2 && (x < 0 || x > 12)) continue
      cells.push(px(x, y))
    }
  }
  // Shoulder steps under the crossbar.
  cells.push(px(1, 3), px(11, 3))
  for (let y = 3; y <= 8; y += 1) {
    for (let x = 5; x <= 7; x += 1) cells.push(px(x, y))
  }
  // Pixel fall down-left from the stem foot.
  cells.push(px(4, 9), px(4, 10), px(3, 10))
  return cells
})()

/** Compact T for small sizes: fall starts one row earlier and wider. */
export const BRAND_T_PIXELS_COMPACT: readonly BrandPixel[] = (() => {
  const cells: BrandPixel[] = []
  for (let y = 0; y <= 2; y += 1) {
    for (let x = 1; x <= 11; x += 1) {
      if (y === 0 && (x < 2 || x > 10)) continue
      cells.push(px(x, y))
    }
  }
  cells.push(px(0, 2), px(12, 2), px(1, 3), px(11, 3))
  for (let y = 3; y <= 7; y += 1) {
    for (let x = 5; x <= 7; x += 1) cells.push(px(x, y))
  }
  cells.push(px(4, 8), px(5, 8), px(4, 9), px(3, 9), px(3, 10))
  return cells
})()

/** Glyph grid extents (in pixel units). */
export const BRAND_GLYPH_WIDTH = 13
export const BRAND_GLYPH_HEIGHT = 11

/**
 * Dot-matrix field around the mark, in the same unit, origin at the T's
 * top-left. The 13×11 glyph sits inside a 13×13 dot field:
 * - top arc rows y=-2..-1 and bottom arc rows y=11..12 mirror each other,
 * - side dots at x=-1 and x=13, `y=2..7` on the left, `y=2..7` on the right
 *   (broken frame: no dot at mid-height, matching the reference),
 * - the bottom-left fall: dots at (-1,9), (-1,10) and (0,11),(0,12) step
 *   away as the T pixels dissolve.
 * Dots are drawn as 1-unit squares; dots that fall on the glyph's interior
 * bounding rows are circles in the reference and are exported separately.
 */
export interface BrandDot {
  readonly x: number
  readonly y: number
  readonly round: boolean
}

export const BRAND_DOT_FIELD: readonly BrandDot[] = (() => {
  const dots: BrandDot[] = []
  const dot = (x: number, y: number, round = false) => {
    dots.push({ x, y, round })
  }
  // Top arc (two rows, square-cornered cluster).
  for (let x = 0; x <= 12; x += 1) {
    if (x === 0 || x === 12) {
      dot(x, -2); dot(x, -1)
    } else if (x === 1 || x === 11) {
      dot(x, -2); dot(x, -1)
    } else {
      dot(x, -1)
    }
  }
  dot(2, -2); dot(10, -2); dot(3, -2); dot(9, -2); dot(4, -2); dot(8, -2); dot(5, -2); dot(6, -2); dot(7, -2)
  // Bottom arc mirrors the top.
  for (let x = 0; x <= 12; x += 1) {
    if (x <= 1 || x >= 11) {
      dot(x, 11); dot(x, 12)
    } else {
      dot(x, 12)
    }
  }
  dot(4, 11); dot(5, 11); dot(6, 11); dot(7, 11); dot(8, 11)
  // Side fields (broken frame — the reference has no mid-edge dots).
  for (let y = 2; y <= 7; y += 1) {
    dot(-1, y)
    dot(13, y)
  }
  // Bottom-left pixel fall of the frame itself.
  dot(-1, 9); dot(-1, 10)
  dot(0, 11); dot(0, 12)
  // Interior accent dots (circles in the reference) beside the stem.
  dot(2, 4, true); dot(3, 5, true); dot(10, 4, true); dot(10, 6, true)
  dot(9, 7, true); dot(3, 8, true); dot(2, 9, true)
  return dots
})()

/** Dot-field extents including the 1-unit frame margin. */
export const BRAND_MARK_FIELD = { x: -1, y: -2, width: 15, height: 15 } as const

/**
 * Wordmark letterforms on the shared 13×11 cap grid. Each letter is a list
 * of filled rects `[x, y, w, h]` in glyph units; the T is contributed by
 * `BRAND_T_PIXELS_FULL` so the wordmark's first letter is the icon glyph.
 * Letters advance 12 units of width with 2-unit tracking (advance 14).
 */
export type BrandRect = readonly [number, number, number, number]

export const BRAND_LETTER_ADVANCE = 14

/** R: stem, bowl, leg. */
export const BRAND_LETTER_R: readonly BrandRect[] = [
  [0, 0, 3, 11],
  [3, 0, 5, 3],
  [8, 1, 2, 1],
  [8, 2, 1, 1],
  [3, 3, 4, 2],
  [6, 5, 2, 2],
  [7, 7, 2, 2],
  [8, 9, 2, 2],
]

/** V: two diagonals meeting at the bottom point. */
export const BRAND_LETTER_V: readonly BrandRect[] = [
  [0, 0, 3, 3],
  [0, 3, 2, 3],
  [1, 6, 2, 3],
  [2, 9, 2, 2],
  [4, 10, 3, 1],
  [7, 9, 2, 2],
  [8, 6, 2, 3],
  [9, 3, 2, 3],
  [9, 0, 3, 3],
]

/** A: apex block, legs, crossbar, square counter dot. */
export const BRAND_LETTER_A: readonly BrandRect[] = [
  [4, 0, 4, 2],
  [3, 2, 6, 2],
  [1, 4, 3, 7],
  [8, 4, 3, 7],
  [4, 7, 4, 2],
  [5, 5, 2, 2],
]

/** U: legs and bottom bar with chamfered outer corners. */
export const BRAND_LETTER_U: readonly BrandRect[] = [
  [0, 0, 3, 9],
  [8, 0, 3, 9],
  [1, 9, 9, 1],
  [2, 10, 7, 1],
]

export const BRAND_WORDMARK_LETTERS: readonly {
  readonly name: "R" | "V" | "A" | "U"
  readonly rects: readonly BrandRect[]
}[] = [
  { name: "R", rects: BRAND_LETTER_R },
  { name: "V", rects: BRAND_LETTER_V },
  { name: "A", rects: BRAND_LETTER_A },
  { name: "R", rects: BRAND_LETTER_R },
  { name: "U", rects: BRAND_LETTER_U },
]

/** Full wordmark width in glyph units: T (13) + 5 letters × advance 14 − 1. */
export const BRAND_WORDMARK_WIDTH = BRAND_GLYPH_WIDTH + BRAND_WORDMARK_LETTERS.length * BRAND_LETTER_ADVANCE - 1
