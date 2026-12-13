#!/usr/bin/env bash
# Build one Tauri target and collect installers, signatures, CLI archive, and
# updater metadata into OUT. Configuration is supplied through the environment:
#   PLATFORM, TARGET (optional), BUNDLES (optional), SIGNED (true/false), OUT
set -euo pipefail

ROOT=$(cd -- "$(dirname -- "${BASH_SOURCE[0]}")/../.." && pwd -P)
cd "$ROOT"

PLATFORM=${PLATFORM:?PLATFORM is required}
TARGET=${TARGET:-}
BUNDLES=${BUNDLES:-}
SIGNED=${SIGNED:-false}
OUT=${OUT:-dist-installers}
TAURI_CLI_VERSION=${TAURI_CLI_VERSION:-2.13.0}
VERSION=$(grep -m1 '^version = ' Cargo.toml | sed -E 's/^version = "([^"]+)".*/\1/')

rm -rf "$OUT"
mkdir -p "$OUT"

cd desktop
ARGS=(build --ci)
if [[ -n "$TARGET" ]]; then ARGS+=(--target "$TARGET"); fi
if [[ -n "$BUNDLES" ]]; then ARGS+=(--bundles "$BUNDLES"); fi
if [[ "$SIGNED" != "true" ]]; then
  # Unsigned builds must never emit updater artifacts: Tauri requires the
  # signing key whenever createUpdaterArtifacts is enabled.
  ARGS+=(--config '{"bundle":{"createUpdaterArtifacts":false}}')
fi
ARGS+=(-- --manifest-path ../Cargo.toml --locked)

if command -v npx >/dev/null 2>&1; then NPX=npx
elif command -v npx.cmd >/dev/null 2>&1; then NPX=npx.cmd
else echo "error: npx is required" >&2; exit 1
fi
"$NPX" --yes "@tauri-apps/cli@$TAURI_CLI_VERSION" "${ARGS[@]}"

cd "$ROOT"

# Standalone CLI archive. The universal macOS job is desktop-only; per-arch
# macOS jobs produce the CLI binaries.
if [[ "$TARGET" != "universal-apple-darwin" ]]; then
  cargo build --locked --release --bin trvaru --no-default-features ${TARGET:+--target "$TARGET"}
  CLI="target/${TARGET:+$TARGET/}release/trvaru"
  if [[ -f "$CLI.exe" ]]; then CLI="$CLI.exe"; fi
  if [[ ! -f "$CLI" ]]; then echo "error: CLI binary not found at $CLI" >&2; exit 1; fi
  tar -czf "$OUT/trvaru-$VERSION-$PLATFORM-cli.tar.gz" -C "$(dirname "$CLI")" "$(basename "$CLI")"
fi

BUNDLE_DIRS=("target/release/bundle")
if [[ -n "$TARGET" ]]; then BUNDLE_DIRS+=("target/$TARGET/release/bundle"); fi
found=0
for dir in "${BUNDLE_DIRS[@]}"; do
  [[ -d "$dir" ]] || continue
  while IFS= read -r -d '' file; do
    cp -v "$file" "$OUT/"
    found=$((found + 1))
  # Exclude */tools/*: Tauri downloads builder tools (linuxdeploy AppImages,
  # NSIS helpers) into bundle/<kind>/tools/; they are not release artifacts
  # and sharing bundle extensions (.AppImage/.exe) makes them collide with
  # the real standardized names in the rename step below.
  done < <(find "$dir" -type f -not -path '*/tools/*' \( \
    -name '*.exe' -o -name '*.msi' -o -name '*.dmg' -o -name '*.app.tar.gz' -o \
    -name '*.AppImage' -o -name '*.AppImage.tar.gz' -o -name '*.deb' -o -name '*.rpm' -o \
    -name '*.nsis.zip' -o -name '*.msi.zip' -o -name '*.sig' \) -print0)
done
if [[ "$found" -eq 0 ]]; then
  echo "error: no Tauri bundles produced" >&2
  exit 1
fi

# Standardize asset names for GitHub Releases:
#   trvaru-<version>-<os>-<arch>[-setup|-cli].<ext>
# Raw Tauri names (Trvaru_0.1.0_x64-setup.exe etc.) are renamed here so the
# release, the updater manifest, downloads.json, and the public site all agree.
node - "$OUT" "$PLATFORM" "$VERSION" <<'NODE'
const fs = require('fs')
const path = require('path')
const [out, platform, version] = process.argv.slice(2)
const [os, arch] = platform.split(/-(.+)/).filter(Boolean)
const stem = `trvaru-${version}-${os}-${arch}`
function standardName(name) {
  const lower = name.toLowerCase()
  if (lower.endsWith('.msi.zip')) return `${stem}.msi.zip`
  if (lower.endsWith('.nsis.zip')) return `${stem}.nsis.zip`
  if (lower.endsWith('.app.tar.gz')) return `${stem}.app.tar.gz`
  if (lower.endsWith('.appimage')) return `${stem}.AppImage`
  if (lower.endsWith('.dmg')) return `${stem}.dmg`
  if (lower.endsWith('.deb')) return `${stem}.deb`
  if (lower.endsWith('.rpm')) return `${stem}.rpm`
  if (lower.endsWith('.msi')) return `${stem}.msi`
  if (lower.endsWith('-setup.exe') || lower.endsWith('_setup.exe')) return `${stem}-setup.exe`
  if (lower.endsWith('.exe')) return `${stem}-setup.exe`
  return null
}
for (const name of fs.readdirSync(out)) {
  if (name === 'platform.json' || name.endsWith('.sig') || name.startsWith('trvaru-')) continue
  const next = standardName(name)
  if (!next) throw new Error(`cannot standardize artifact name: ${name}`)
  if (fs.existsSync(path.join(out, next))) throw new Error(`standardized name collision: ${next}`)
  fs.renameSync(path.join(out, name), path.join(out, next))
  // Keep the updater signature paired with its renamed artifact.
  const sig = `${name}.sig`
  if (fs.existsSync(path.join(out, sig))) {
    fs.renameSync(path.join(out, sig), path.join(out, next + '.sig'))
  }
  console.log(`renamed ${name} -> ${next}`)
}
NODE

node - "$OUT" "$PLATFORM" "$TARGET" "$VERSION" <<'NODE'
const fs = require('fs')
const path = require('path')
const [out, platform, target, version] = process.argv.slice(2)
const files = fs.readdirSync(out)
const updater = []
for (const signature of files.filter((name) => name.endsWith('.sig'))) {
  const file = signature.slice(0, -4)
  if (!files.includes(file)) throw new Error(`signature without artifact: ${signature}`)
  updater.push({ file, signature_file: signature })
}
fs.writeFileSync(
  path.join(out, 'platform.json'),
  JSON.stringify({ platform, target, version, updater_artifacts: updater }, null, 2) + '\n',
)
NODE

ls -lh "$OUT"
