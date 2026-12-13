#!/usr/bin/env bash
# Headless CLI smoke test: prove the terminal binary works on a server image
# that has no WebKitGTK/GTK desktop libraries installed.
#
# Usage: headless-cli-smoke.sh <path-to-trvaru-binary>
set -euo pipefail

BIN=${1:?usage: headless-cli-smoke.sh <path-to-trvaru-binary>}
BIN=$(cd -- "$(dirname -- "$BIN")" && pwd -P)/$(basename -- "$BIN")
test -x "$BIN"

ROOT=$(mktemp -d "${TMPDIR:-/tmp}/trvaru-headless.XXXXXX")
cleanup() { rm -rf "$ROOT"; }
trap cleanup EXIT

export HOME="$ROOT/home"
unset XDG_CONFIG_HOME XDG_DATA_HOME
mkdir -p "$HOME"

MASTER='headless-smoke-master-passphrase'
RECOVERY='headless-smoke-recovery-passphrase'

echo "== binary and linkage =="
"$BIN" --version
if command -v ldd >/dev/null 2>&1; then
  if ldd "$BIN" | grep -Eiq 'webkit|libgtk|gtk-'; then
    echo "error: the CLI binary links desktop GUI libraries" >&2
    ldd "$BIN" | grep -Ei 'webkit|libgtk|gtk-' >&2
    exit 1
  fi
fi

echo "== init on a clean home (no ~/.config, no ~/.local) =="
printf '%s\n%s\n%s\n%s' "$MASTER" "$MASTER" "$RECOVERY" "$RECOVERY" \
  | "$BIN" init --json --non-interactive > "$ROOT/init.json"
test -f "$HOME/.config/trvaru/profiles.json"
test -f "$HOME/.local/share/trvaru/trvaru.vault"
test -f "$HOME/.local/share/trvaru/trvaru.key"

echo "== basic vault workflow =="
printf '%s\n%s' "$MASTER" 'smoke-secret-value' \
  | "$BIN" add smoke-credential --passphrase-stdin --value-stdin --json > "$ROOT/add.json"
"$BIN" ls --passphrase-stdin --json < <(printf '%s\n' "$MASTER") > "$ROOT/ls.json"
grep -q 'smoke-credential' "$ROOT/ls.json"
"$BIN" get smoke-credential --reveal --passphrase-stdin \
  < <(printf '%s\n' "$MASTER") > "$ROOT/get.txt"
grep -q 'smoke-secret-value' "$ROOT/get.txt"

echo "== second init reports the existing installation =="
if "$BIN" init --json --non-interactive < /dev/null > "$ROOT/second.json"; then
  echo "error: a second init unexpectedly succeeded" >&2
  exit 1
fi
grep -qi 'already initialized' "$ROOT/second.json"

echo "headless CLI smoke test passed"
