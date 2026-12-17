/// <reference types="node" />
import { readFileSync } from "node:fs"
import { describe, expect, it } from "vitest"

import { COLOR_PALETTE } from "@/components/pickers/color-palette"

// Vitest runs with the package root as cwd; read the authoritative palette
// from disk instead of duplicating it here.
const css = readFileSync("src/index.css", "utf8")

/**
 * Contrast regression for the appearance tokens.
 *
 * Reads the authoritative palette from index.css instead of duplicating it,
 * so a future color edit that breaks AA fails here. The default light/dark
 * themes are the shadcn preset (base-nova, zinc oklch); Trvaru status
 * tokens in the same blocks stay hex and are parsed identically. Non-text
 * tokens (borders, chart strokes) are intentionally excluded: they are
 * not used for body copy.
 */
function mergeDeclarations(block: string, merged: Record<string, string>): void {
  for (const line of block.replace(/\/\*[\s\S]*?\*\//g, "").split(";")) {
    const [rawKey, ...rest] = line.split(":")
    const key = rawKey.trim()
    const value = rest.join(":").trim()
    if (key.startsWith("--") && value) merged[key] = value
  }
}

function declarations(selector: string): Record<string, string> {
  const merged: Record<string, string> = {}
  const needle = `${selector} {`
  let from = 0
  while (true) {
    const index = css.indexOf(needle, from)
    if (index === -1) break
    const open = css.indexOf("{", index)
    const close = css.indexOf("}", open)
    mergeDeclarations(css.slice(open + 1, close), merged)
    from = close + 1
  }
  return merged
}

function accentDeclarations(accent: string, dark: boolean): Record<string, string> {
  return declarations(`${dark ? ".dark" : ":root"}[data-accent="${accent}"]`)
}

/**
 * Resolve a token value to a literal color, following var() aliases within
 * the same declaration block (status tokens alias denied/allowed so each
 * hue is defined once; the contrast math still needs the resolved color).
 */
function resolveColor(tokens: Record<string, string>, token: string): string {
  const seen = new Set<string>()
  let value = tokens[token]
  while (value) {
    const alias = /^var\((--[\w-]+)\)$/.exec(value.trim())
    if (!alias || seen.has(alias[1])) break
    seen.add(alias[1])
    value = tokens[alias[1]]
  }
  return value ?? ""
}

/** Parse #RRGGBB or oklch(L C H [/ A]) into 0-1 sRGB channels. */
function toRgbChannels(color: string): [number, number, number] {
  const value = color.trim()
  if (value.startsWith("#")) {
    const hex = value.slice(1)
    return [0, 2, 4].map((index) => parseInt(hex.slice(index, index + 2), 16) / 255) as [
      number,
      number,
      number,
    ]
  }
  const match = /^oklch\(\s*([\d.]+)\s+([\d.]+)\s+([\d.]+)(?:\s*\/\s*[\d.%]+)?\s*\)$/.exec(value)
  if (!match) throw new Error(`unsupported color format: ${value}`)
  const [, lightnessRaw, chromaRaw, hueRaw] = match
  const lightness = parseFloat(lightnessRaw)
  const chroma = parseFloat(chromaRaw)
  const hue = (parseFloat(hueRaw) * Math.PI) / 180
  const a = chroma * Math.cos(hue)
  const b = chroma * Math.sin(hue)
  // OKLab -> linear sRGB (Björn Ottosson matrices), then gamma-encode.
  const l = lightness + 0.3963377774 * a + 0.2158037573 * b
  const m = lightness - 0.1055613458 * a - 0.0638541728 * b
  const s = lightness - 0.0894841775 * a - 1.2914855480 * b
  const l3 = l * l * l
  const m3 = m * m * m
  const s3 = s * s * s
  const linear: [number, number, number] = [
    4.0767416621 * l3 - 3.3077115913 * m3 + 0.2309699292 * s3,
    -1.2684380046 * l3 + 2.6097574011 * m3 - 0.3413193965 * s3,
    -0.0041960863 * l3 - 0.7034186147 * m3 + 1.7076147010 * s3,
  ]
  return linear.map((channel) => {
    const clamped = Math.min(1, Math.max(0, channel))
    return clamped <= 0.0031308
      ? clamped * 12.92
      : 1.055 * Math.pow(clamped, 1 / 2.4) - 0.055
  }) as [number, number, number]
}

function luminance(color: string): number {
  const channels = toRgbChannels(color)
  const [red, green, blue] = channels.map((channel) =>
    channel <= 0.04045 ? channel / 12.92 : Math.pow((channel + 0.055) / 1.055, 2.4),
  )
  return 0.2126 * red + 0.7152 * green + 0.0722 * blue
}

function contrast(foreground: string, background: string): number {
  const [lighter, darker] = [luminance(foreground), luminance(background)].sort((a, b) => b - a)
  return (lighter + 0.05) / (darker + 0.05)
}

/** OKLab coordinates: [L, a, b]. */
type Lab = readonly [number, number, number]

/** The 0.06% guard keeps near-black/near-white hues from amplifying. */
function linearize(channel: number): number {
  const clamped = Math.min(1, Math.max(0, channel))
  return clamped <= 0.04045 ? clamped / 12.92 : Math.pow((clamped + 0.055) / 1.055, 2.4)
}

/**
 * sRGB (#RRGGBB or oklch) -> OKLab, reusing the token parser above so the
 * theme surfaces and the hex tag palette share one conversion path.
 * `color-mix(in oklab, …)` interpolates in OKLab, so tag-tint contrast
 * must be computed there rather than in gamma-encoded sRGB.
 */
function toLab(color: string): Lab {
  const [r, g, b] = toRgbChannels(color).map(linearize)
  const l = Math.cbrt(0.4122214708 * r + 0.5363325363 * g + 0.0514459929 * b)
  const m = Math.cbrt(0.2119034982 * r + 0.6806995451 * g + 0.1073969566 * b)
  const s = Math.cbrt(0.0883024619 * r + 0.2817188376 * g + 0.6299787005 * b)
  return [
    0.2104542553 * l + 0.793617785 * m - 0.0040720468 * s,
    1.9779984951 * l - 2.428592205 * m + 0.4505937099 * s,
    0.0259040371 * l + 0.7827717662 * m - 0.808675766 * s,
  ]
}

/** OKLab weighted mix, mirroring `color-mix(in oklab, a X%, b Y%)`. */
function mixLab(first: Lab, firstWeight: number, second: Lab, secondWeight: number): Lab {
  const total = firstWeight + secondWeight
  return [
    (first[0] * firstWeight + second[0] * secondWeight) / total,
    (first[1] * firstWeight + second[1] * secondWeight) / total,
    (first[2] * firstWeight + second[2] * secondWeight) / total,
  ]
}

function labLuminance(lab: Lab): number {
  const l = lab[0] + 0.3963377774 * lab[1] + 0.2158037573 * lab[2]
  const m = lab[0] - 0.1055613458 * lab[1] - 0.0638541728 * lab[2]
  const s = lab[0] - 0.0894841775 * lab[1] - 1.291485548 * lab[2]
  const l3 = l * l * l
  const m3 = m * m * m
  const s3 = s * s * s
  const r = 4.0767416621 * l3 - 3.3077115913 * m3 + 0.2309699292 * s3
  const g = -1.2046933946 * l3 + 2.4432330088 * m3 + 0.319254213 * s3
  const b = -0.0041960863 * l3 - 0.7034186147 * m3 + 1.7076147009 * s3
  return 0.2126 * r + 0.7152 * g + 0.0722 * b
}

function labContrast(first: Lab, second: Lab): number {
  const [lighter, darker] = [labLuminance(first), labLuminance(second)].sort((a, b) => b - a)
  return (lighter + 0.05) / (darker + 0.05)
}

const AA_TEXT = 4.5
const TEXT_TOKENS = [
  "--foreground",
  "--muted-foreground",
  "--status-allowed",
  "--status-denied",
  "--status-warning",
  "--status-error",
  "--status-expired",
  "--status-locked",
  "--status-active",
]

describe.each([
  ["Preset light", ":root"],
  ["Preset dark", ".dark"],
])("%s appearance tokens", (_theme, selector) => {
  const tokens = declarations(selector)

  it("defines the palette", () => {
    for (const token of ["--background", "--card", ...TEXT_TOKENS]) {
      expect(tokens[token], token).toBeTruthy()
    }
  })

  it.each(["background", "card"])("keeps text above AA on %s", (surface) => {
    for (const token of TEXT_TOKENS) {
      expect(
        contrast(resolveColor(tokens, token), tokens[`--${surface}`]),
        `${token} on --${surface}`,
      ).toBeGreaterThanOrEqual(AA_TEXT)
    }
  })
})

describe.each([
  ["Preset light", false],
  ["Preset dark", true],
])("%s accent actions", (_theme, dark) => {
  it.each(["mono", "signal-red", "phosphor-green", "amber", "electric-blue"])(
    "%s keeps primary action text above AA",
    (accent) => {
      const base = declarations(dark ? ".dark" : ":root")
      const overrides = accentDeclarations(accent, dark)
      const primary = overrides["--primary"] ?? base["--primary"]
      const foreground = overrides["--primary-foreground"] ?? base["--primary-foreground"]
      expect(contrast(foreground, primary), `${accent}: ${foreground} on ${primary}`).toBeGreaterThanOrEqual(
        AA_TEXT,
      )
    },
  )
})

/**
 * Tag-badge tints (the `tag-badge-surface` utility in index.css): the fill
 * is the tag color at 6% over the surface and the text is 65% theme
 * `--foreground` + 35% tag hue, both `color-mix(in oklab, …)`. Choosing
 * the text against the *solid* tag color instead put near-black text on
 * the dark tint (1.1:1, invisible); this locks every curated palette
 * color — the same set the picker offers — above AA on both the
 * background and card surfaces in both themes. Mix weights are parsed
 * from the utility itself so a future percentage edit re-derives the
 * expectation instead of silently drifting from the paint.
 */
describe("tag tint text", () => {
  const utility = /@utility tag-badge-surface \{([^}]*)\}/.exec(css)?.[1] ?? ""
  const textMix = /color: color-mix\(in oklab, var\(--foreground\) ([\d.]+)%, var\(--tag-badge-bg\) ([\d.]+)%\)/.exec(
    utility,
  )
  const fillMix = /background-color: color-mix\(in oklab, var\(--tag-badge-bg\) ([\d.]+)%, transparent\)/.exec(
    utility,
  )

  it("reads its mix weights from the tag-badge-surface utility", () => {
    expect(textMix, "color-mix text blend").not.toBeNull()
    expect(fillMix, "color-mix fill tint").not.toBeNull()
  })

  it.each([
    ["Preset light", ":root"],
    ["Preset dark", ".dark"],
  ])("%s keeps every palette tag above AA on background and card", (theme, selector) => {
    const tokens = declarations(selector)
    const foreground = toLab(resolveColor(tokens, "--foreground"))
    const textWeight = Number(textMix?.[1])
    const hueWeight = Number(textMix?.[2])
    const fillWeight = Number(fillMix?.[1])
    for (const surface of ["--background", "--card"] as const) {
      const surfaceLab = toLab(tokens[surface])
      for (const option of COLOR_PALETTE) {
        const tag = toLab(option.value)
        const text = mixLab(foreground, textWeight, tag, hueWeight)
        const fill = mixLab(tag, fillWeight, surfaceLab, 100 - fillWeight)
        expect(
          labContrast(text, fill),
          `${theme} ${option.label} (${option.value}) on ${surface}`,
        ).toBeGreaterThanOrEqual(AA_TEXT)
      }
    }
  })
})
