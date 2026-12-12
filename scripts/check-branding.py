#!/usr/bin/env python3
"""Detect obsolete legacy branding, stale brand assets, and unused public assets.

Legacy on-disk and cryptographic identifiers are intentionally preserved for
vault compatibility and are allowlisted explicitly. Everything else must use
the Trvaru identity.
"""

from __future__ import annotations

import json
import re
import subprocess
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
errors: list[str] = []
warnings: list[str] = []

# Persisted formats, HKDF domains, and key armor are compatibility data.
COMPATIBILITY = [
    re.compile(r"kavrix-(?:acl-|authorization-state|database(?:-[a-z0-9-]+)?|encrypted-database|file-database-container|onb001-legacy-fixture-manifest|recovery(?:-kit)?|revision-anchor|vault(?:-[a-z0-9-]+)?)"),
    re.compile(r"kavrix/(?:database|authorization-state-aad|session-unlock-aad|vault-export-aad|revision-anchor|rotation-checkpoint|rotation-record-set)"),
    re.compile(r"kavrix/(?:…|\.\.\.)"),
    re.compile(r"KAVRIX DATABASE KEY"),
]


def error(message: str) -> None:
    errors.append(message)


def tracked_files() -> list[Path]:
    try:
        output = subprocess.run(
            ["git", "ls-files", "-z"],
            cwd=ROOT,
            check=True,
            capture_output=True,
        ).stdout
    except (OSError, subprocess.CalledProcessError):
        return sorted(path for path in ROOT.rglob("*") if path.is_file())
    return [ROOT / name for name in output.decode("utf-8").split("\0") if name]


def is_text(path: Path) -> bool:
    try:
        return b"\0" not in path.read_bytes()[:8192]
    except OSError:
        return False


def allowed_remainder(line: str) -> str:
    remainder = line
    for pattern in COMPATIBILITY:
        remainder = pattern.sub("", remainder)
    return remainder


def scan_branding(files: list[Path]) -> None:
    for path in files:
        relative = path.relative_to(ROOT).as_posix()
        # Detector scripts intentionally name the legacy identifier they
        # search for; they are tools, not product surfaces.
        if relative in {
            "scripts/check-branding.py",
            "scripts/check-versions.py",
            "scripts/ci/verify-artifacts.py",
        }:
            continue
        # Dated handoff records describing the pre-rename build directory.
        if relative.startswith(".factory/handoffs/kav-onb-001-"):
            continue
        if not path.is_file() or not is_text(path):
            continue
        for number, line in enumerate(path.read_text(encoding="utf-8", errors="replace").splitlines(), 1):
            if "kavrix" not in line.lower():
                continue
            if re.search("kavrix", allowed_remainder(line), re.IGNORECASE):
                error(f"{relative}:{number}: obsolete Kavrix branding: {line.strip()[:160]}")
        if "kavrix" in relative.lower():
            error(f"{relative}: obsolete Kavrix-named path")


def require(condition: bool, message: str) -> None:
    if not condition:
        error(message)


def check_required_identity() -> None:
    readme = (ROOT / "README.md").read_text(encoding="utf-8") if (ROOT / "README.md").is_file() else ""
    require(readme.startswith("# Trvaru"), "README.md must start with '# Trvaru'")

    cargo = (ROOT / "Cargo.toml").read_text(encoding="utf-8") if (ROOT / "Cargo.toml").is_file() else ""
    require(re.search(r'^name = "trvaru"', cargo, re.MULTILINE) is not None, "Cargo package must be trvaru")
    require(re.search(r'^name = "trvaru"$', cargo, re.MULTILINE) is not None, "Cargo library must be trvaru")

    try:
        tauri = json.loads((ROOT / "desktop/tauri.conf.json").read_text(encoding="utf-8"))
    except (OSError, json.JSONDecodeError) as exc:
        error(f"cannot read desktop/tauri.conf.json: {exc}")
        return
    require(tauri.get("productName") == "Trvaru", "Tauri productName must be Trvaru")
    require(tauri.get("identifier") == "app.trvaru.desktop", "Tauri identifier must be app.trvaru.desktop")

    try:
        capabilities = json.loads((ROOT / "desktop/capabilities/default.json").read_text(encoding="utf-8"))
    except (OSError, json.JSONDecodeError) as exc:
        error(f"cannot read desktop capabilities: {exc}")
        return
    require(str(capabilities.get("identifier", "")).startswith("trvaru"), "capability identifier must start with trvaru")


def check_unused_public_assets(files: list[Path]) -> None:
    public = ROOT / "desktop/frontend/public"
    if not public.is_dir():
        return
    texts = []
    for path in files:
        if path.is_file() and is_text(path) and path.parent != public:
            texts.append(path.read_text(encoding="utf-8", errors="replace"))
    haystack = "\n".join(texts)
    for asset in sorted(public.iterdir()):
        if asset.is_file() and asset.name not in haystack:
            warnings.append(f"unused public asset: {asset.relative_to(ROOT).as_posix()}")


def main() -> int:
    files = tracked_files()
    scan_branding(files)
    check_required_identity()
    check_unused_public_assets(files)
    for warning in warnings:
        print(f"warning: {warning}", file=sys.stderr)
    if errors:
        for message in errors:
            print(f"error: {message}", file=sys.stderr)
        return 1
    print(f"branding is consistent across {len(files)} tracked files")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
