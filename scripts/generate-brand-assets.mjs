#!/usr/bin/env node
/**
 * Generate Trvaru platform icon assets from the pixel-T geometry.
 *
 * Usage: node scripts/generate-brand-assets.mjs
 *
 * Pure Node (zlib + hand-written PNG/ICO/ICNS containers) so the assets are
 * reproducible without native image tooling. The pixel sets below mirror
 * `desktop/frontend/src/components/brand-geometry.ts` — keep them in sync;
 * that file is the live-UI source of truth, this script is the raster one.
 *
 * Artwork: brand-navy rounded tile, near-white pixel-T (compact variant +
 * dot field) centered with clear space. Transparent outside the tile so
 * macOS/Windows masking never clips the mark.
 */
import { deflateSync } from "node:zlib"
import { mkdirSync, writeFileSync } from "node:fs"
import { dirname, join } from "node:path"
import { fileURLToPath } from "node:url"

/* --- Geometry (mirrors brand-geometry.ts) ------------------------------ */

// Compact T pixels (13x11 grid).
const T_PIXELS = []
for (let y = 0; y <= 2; y += 1) {
  for (let x = 1; x <= 11; x += 1) {
    if (y === 0 && (x < 2 || x > 10)) continue
    T_PIXELS.push([x, y])
  }
}
T_PIXELS.push([0, 2], [12, 2], [1, 3], [11, 3])
for (let y = 3; y <= 7; y += 1) for (let x = 5; x <= 7; x += 1) T_PIXELS.push([x, y])
T_PIXELS.push([4, 8], [5, 8], [4, 9], [3, 9], [3, 10])
const T_SET = new Set(T_PIXELS.map(([x, y]) => `${x},${y}`))

// Dot field: [x, y, round]. Field extents x -1..13, y -2..12.
const DOTS = []
const dot = (x, y, round = false) => DOTS.push([x, y, round])
for (let x = 0; x <= 12; x += 1) {
  if (x <= 1 || x >= 11) { dot(x, -2); dot(x, -1) } else dot(x, -1)
}
for (let x = 2; x <= 10; x += 1) dot(x, -2)
for (let x = 0; x <= 12; x += 1) {
  if (x <= 1 || x >= 11) { dot(x, 11); dot(x, 12) } else dot(x, 12)
}
for (let x = 4; x <= 8; x += 1) dot(x, 11)
for (let y = 2; y <= 7; y += 1) { dot(-1, y); dot(13, y) }
dot(-1, 9); dot(-1, 10); dot(0, 11); dot(0, 12)
dot(2, 4, true); dot(3, 5, true); dot(10, 4, true); dot(10, 6, true)
dot(9, 7, true); dot(3, 8, true); dot(2, 9, true)
const DOT_SET = new Map(DOTS.map(([x, y, r]) => [`${x},${y}`, r]))

const FIELD = { x: -1, y: -2, width: 15, height: 15 }
const NAVY = [15, 23, 42]       // #0f172a brand tile
const PAPER = [248, 250, 252]   // #f8fafc mark on tile

/* --- Rasterizer -------------------------------------------------------- */

function renderIcon(size) {
  const rgba = new Uint8Array(size * size * 4)
  const radius = size * 0.22
  const scale = (size * 0.72) / FIELD.width // px per field unit
  const originX = (size - FIELD.width * scale) / 2
  const originY = (size - FIELD.height * scale) / 2
  const put = (i, j, [r, g, b]) => {
    const o = (j * size + i) * 4
    rgba[o] = r; rgba[o + 1] = g; rgba[o + 2] = b; rgba[o + 3] = 255
  }
  for (let j = 0; j < size; j += 1) {
    for (let i = 0; i < size; i += 1) {
      // Rounded-tile mask (transparent outside the corners).
      const cx = Math.min(i + 0.5, size - i - 0.5)
      const cy = Math.min(j + 0.5, size - j - 0.5)
      const corner = cx < radius && cy < radius
      const cd = Math.hypot(radius - cx, radius - cy)
      if (corner && cd > radius) continue
      put(i, j, NAVY)
      // Mark sampling in field coordinates.
      const gx = (i + 0.5 - originX) / scale + FIELD.x
      const gy = (j + 0.5 - originY) / scale + FIELD.y
      const cellX = Math.floor(gx)
      const cellY = Math.floor(gy)
      const key = `${cellX},${cellY}`
      if (T_SET.has(key)) { put(i, j, PAPER); continue }
      const round = DOT_SET.get(key)
      if (round !== undefined) {
        if (!round) { put(i, j, PAPER); continue }
        const dx = gx - cellX - 0.5
        const dy = gy - cellY - 0.5
        if (dx * dx + dy * dy <= 0.25) put(i, j, PAPER)
      }
    }
  }
  return rgba
}

/* --- PNG --------------------------------------------------------------- */

const CRC_TABLE = (() => {
  const table = new Int32Array(256)
  for (let n = 0; n < 256; n += 1) {
    let c = n
    for (let k = 0; k < 8; k += 1) c = c & 1 ? 0xedb88320 ^ (c >>> 1) : c >>> 1
    table[n] = c
  }
  return table
})()

function crc32(buf) {
  let c = 0xffffffff
  for (let i = 0; i < buf.length; i += 1) c = CRC_TABLE[(c ^ buf[i]) & 0xff] ^ (c >>> 8)
  return (c ^ 0xffffffff) >>> 0
}

function chunk(type, data) {
  const out = Buffer.alloc(12 + data.length)
  out.writeUInt32BE(data.length, 0)
  out.write(type, 4, "ascii")
  out.set(data, 8)
  out.writeUInt32BE(crc32(out.subarray(4, 8 + data.length)), 8 + data.length)
  return out
}

function encodePng(size, rgba) {
  const signature = Buffer.from([0x89, 0x50, 0x4e, 0x47, 0x0d, 0x0a, 0x1a, 0x0a])
  const ihdr = Buffer.alloc(13)
  ihdr.writeUInt32BE(size, 0)
  ihdr.writeUInt32BE(size, 4)
  ihdr[8] = 8 // bit depth
  ihdr[9] = 6 // color type RGBA
  const stride = size * 4 + 1
  const raw = Buffer.alloc(stride * size)
  for (let j = 0; j < size; j += 1) {
    raw[j * stride] = 0 // filter: none
    raw.set(rgba.subarray(j * size * 4, (j + 1) * size * 4), j * stride + 1)
  }
  return Buffer.concat([signature, chunk("IHDR", ihdr), chunk("IDAT", deflateSync(raw, { level: 9 })), chunk("IEND", Buffer.alloc(0))])
}

/* --- ICO / ICNS -------------------------------------------------------- */

function encodeIco(sizes, pngBySize) {
  const header = Buffer.alloc(6 + sizes.length * 16)
  header.writeUInt16LE(0, 0)
  header.writeUInt16LE(1, 2)
  header.writeUInt16LE(sizes.length, 4)
  let offset = header.length
  sizes.forEach((size, i) => {
    const png = pngBySize.get(size)
    const at = 6 + i * 16
    header[at] = size >= 256 ? 0 : size
    header[at + 1] = size >= 256 ? 0 : size
    header[at + 2] = 0
    header[at + 3] = 0
    header.writeUInt16LE(1, at + 4)
    header.writeUInt16LE(32, at + 6)
    header.writeUInt32LE(png.length, at + 8)
    header.writeUInt32LE(offset, at + 12)
    offset += png.length
  })
  return Buffer.concat([header, ...sizes.map((s) => pngBySize.get(s))])
}

function encodeIcns(entries) {
  const bodies = entries.map(([type, png]) => {
    const out = Buffer.alloc(8 + png.length)
    out.write(type, 0, "ascii")
    out.writeUInt32BE(out.length, 4)
    out.set(png, 8)
    return out
  })
  const total = bodies.reduce((n, b) => n + b.length, 0) + 8
  const head = Buffer.alloc(8)
  head.write("icns", 0, "ascii")
  head.writeUInt32BE(total, 4)
  return Buffer.concat([head, ...bodies])
}

/* --- Favicon SVG (same geometry, live-scalable) ------------------------ */

function faviconSvg() {
  const size = 64
  const scale = (size * 0.72) / FIELD.width
  const ox = (size - FIELD.width * scale) / 2 - FIELD.x * scale
  const oy = (size - FIELD.height * scale) / 2 - FIELD.y * scale
  const pixelPath = T_PIXELS.map(([x, y]) => `M${x} ${y}h1v1h-1Z`).join("")
  const squareDots = DOTS.filter(([, , r]) => !r).map(([x, y]) => `M${x} ${y}h1v1h-1Z`).join("")
  const roundDots = DOTS.filter(([, , r]) => r)
    .map(([x, y]) => `<circle cx="${x + 0.5}" cy="${y + 0.5}" r="0.5"/>`)
    .join("")
  return `<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 ${size} ${size}"><rect width="${size}" height="${size}" rx="14" fill="#0f172a"/><g transform="translate(${ox.toFixed(2)} ${oy.toFixed(2)}) scale(${scale.toFixed(3)})" fill="#f8fafc"><path d="${squareDots}"/>${roundDots}<path d="${pixelPath}"/></g></svg>\n`
}

/* --- Main -------------------------------------------------------------- */

const root = join(dirname(fileURLToPath(import.meta.url)), "..")
const out = (rel) => join(root, rel)
const PNG_SIZES = [16, 24, 32, 48, 64, 128, 256, 512, 1024]
const pngBySize = new Map(PNG_SIZES.map((s) => [s, encodePng(s, renderIcon(s))]))

const writes = [
  ["desktop/icons/icon.png", pngBySize.get(512)],
  ["desktop/icons/32x32.png", pngBySize.get(32)],
  ["desktop/icons/icon.ico", encodeIco([16, 24, 32, 48, 64, 128, 256], pngBySize)],
  ["desktop/icons/icon.icns", encodeIcns([
    ["icp4", pngBySize.get(16)],
    ["icp5", pngBySize.get(32)],
    ["ic11", pngBySize.get(32)],
    ["ic12", pngBySize.get(64)],
    ["ic07", pngBySize.get(128)],
    ["ic08", pngBySize.get(256)],
    ["ic09", pngBySize.get(512)],
    ["ic10", pngBySize.get(1024)],
    ["ic13", pngBySize.get(256)],
    ["ic14", pngBySize.get(512)],
  ])],
  ["desktop/frontend/public/favicon.png", pngBySize.get(32)],
  ["desktop/frontend/public/favicon.svg", Buffer.from(faviconSvg(), "utf8")],
]

for (const [rel, data] of writes) {
  mkdirSync(dirname(out(rel)), { recursive: true })
  writeFileSync(out(rel), data)
  console.log(`${rel}  ${data.length} bytes`)
}
