import { render } from "@testing-library/react"
import { describe, expect, it } from "vitest"

import { BrandIcon, BrandWordmark } from "./brand"
import {
  BRAND_DOT_FIELD,
  BRAND_T_PIXELS_COMPACT,
  BRAND_T_PIXELS_FULL,
} from "./brand-geometry"

describe("brand geometry", () => {
  it("defines a solid T with a pixel fall on the 13x11 grid", () => {
    const keys = new Set(BRAND_T_PIXELS_FULL.map((p) => `${p.x},${p.y}`))
    expect(keys.size).toBe(BRAND_T_PIXELS_FULL.length)
    // Crossbar and stem are solid.
    for (const [x, y] of [
      [6, 0],
      [0, 2],
      [12, 2],
      [5, 5],
      [7, 8],
    ] as const) {
      expect(keys.has(`${x},${y}`)).toBe(true)
    }
    // The fall steps down-left from the stem foot.
    expect(keys.has("4,9")).toBe(true)
    expect(keys.has("3,10")).toBe(true)
    for (const p of BRAND_T_PIXELS_FULL) {
      expect(p.x).toBeGreaterThanOrEqual(0)
      expect(p.x).toBeLessThan(13)
      expect(p.y).toBeGreaterThanOrEqual(0)
      expect(p.y).toBeLessThan(11)
    }
  })

  it("compact variant dissolves earlier for small sizes", () => {
    const full = new Set(BRAND_T_PIXELS_FULL.map((p) => `${p.x},${p.y}`))
    const compact = new Set(BRAND_T_PIXELS_COMPACT.map((p) => `${p.x},${p.y}`))
    expect(compact.has("3,9")).toBe(true)
    expect(full.has("3,9")).toBe(false)
  })

  it("dot field frames the mark without mid-edge dots", () => {
    const keys = new Set(BRAND_DOT_FIELD.map((d) => `${d.x},${d.y}`))
    expect(keys.has("-1,2")).toBe(true)
    expect(keys.has("-1,7")).toBe(true)
    expect(keys.has("-1,8")).toBe(false)
    expect(keys.has("13,5")).toBe(true)
  })
})

describe("brand components", () => {
  it("renders theme-following SVG with no image or hardcoded color", () => {
    const { container } = render(<BrandIcon className="size-6" />)
    const svg = container.querySelector("svg")
    expect(svg).not.toBeNull()
    expect(svg?.getAttribute("aria-hidden")).toBe("true")
    expect(container.querySelector("img")).toBeNull()
    expect(svg?.getAttribute("viewBox")).toBe("-1 -2 15 15")
    expect(svg?.innerHTML).not.toMatch(/#[0-9a-fA-F]{3,8}/)
  })

  it("bare icon drops the dot field", () => {
    const { container } = render(<BrandIcon bare variant="compact" />)
    expect(container.querySelector("svg")?.getAttribute("viewBox")).toBe("0 0 13 11")
    expect(container.querySelectorAll("circle")).toHaveLength(0)
  })

  it("animated icon exposes one element per pixel with an index", () => {
    const { container } = render(<BrandIcon animated />)
    const pixels = container.querySelectorAll("[data-brand-pixel]")
    expect(pixels.length).toBe(BRAND_T_PIXELS_COMPACT.length)
    expect(pixels[0]?.getAttribute("style")).toContain("--brand-index")
  })

  it("wordmark uses the T glyph as its first letter and spans all letters", () => {
    const { container } = render(<BrandWordmark className="h-5 w-auto" />)
    const svg = container.querySelector("svg")
    expect(svg?.getAttribute("viewBox")).toBe("0 0 82 11")
    expect(svg?.querySelectorAll("path")).toHaveLength(6)
  })
})
