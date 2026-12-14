#!/usr/bin/env python3
"""Verify Trvaru build artifacts for version, branding, integrity, and updater data."""

from __future__ import annotations

import argparse
import hashlib
import json
import sys
from pathlib import Path

from updater_formats import validate_entry

DEBUG_SUFFIXES = {".pdb", ".ilk", ".exp", ".lib", ".map", ".debug"}
errors: list[str] = []


def error(message: str) -> None:
    errors.append(message)


def sha256(path: Path) -> str:
    digest = hashlib.sha256()
    with path.open("rb") as handle:
        for chunk in iter(lambda: handle.read(1024 * 1024), b""):
            digest.update(chunk)
    return digest.hexdigest()


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--directory", required=True)
    parser.add_argument("--version", required=True)
    parser.add_argument("--platform", required=True)
    parser.add_argument("--repository", default="d4rkNinja/trvaru")
    parser.add_argument("--updater", action="store_true")
    parser.add_argument("--latest-json")
    args = parser.parse_args()

    directory = Path(args.directory).resolve()
    if not directory.is_dir():
        print(f"error: artifact directory not found: {directory}", file=sys.stderr)
        return 1
    files = sorted(path for path in directory.rglob("*") if path.is_file())
    if not files:
        print("error: no artifacts found", file=sys.stderr)
        return 1

    for path in files:
        relative = path.relative_to(directory)
        if path.suffix.lower() in DEBUG_SUFFIXES:
            error(f"debug artifact present: {relative}")
        if any(part.endswith(".dSYM") for part in relative.parts):
            error(f"debug symbols present: {relative}")
        if "kavrix" in relative.as_posix().lower():
            error(f"obsolete legacy branding in artifact name: {relative}")

    names = [path.name.lower() for path in files]
    if args.platform.startswith("windows"):
        if not any(name.endswith((".exe", ".msi")) for name in names):
            error("no Windows installer (.exe or .msi) found")
    elif args.platform.startswith("macos"):
        if not any(name.endswith((".dmg", ".app.tar.gz")) for name in names):
            error("no macOS bundle (.dmg or .app.tar.gz) found")
    elif args.platform.startswith("linux"):
        if not any(name.endswith((".deb", ".rpm", ".appimage", ".appimage.tar.gz")) for name in names):
            error("no Linux package (.deb, .rpm, or .AppImage) found")
    else:
        error(f"unknown platform: {args.platform}")

    version_forms = {args.version.lower(), args.version.replace("-", "_").lower()}
    if not any("trvaru" in name for name in names):
        error("no artifact carries the Trvaru product name")
    if not any(any(form in name for form in version_forms) for name in names):
        error(f"no artifact carries version {args.version}")

    # Standardized release asset names:
    #   trvaru-<version>-<os>-<arch>[-setup|-cli].<ext> (+ optional .sig)
    import re

    asset_pattern = re.compile(
        r"^trvaru-" + re.escape(args.version) + r"-(windows|macos|linux)-(x86_64|aarch64|universal)"
        r"(?:-setup|-cli)?"
        r"(?:\.(?:exe|msi|dmg|deb|rpm)"
        r"|\.appimage(?:\.tar\.gz)?|\.app\.tar\.gz|\.tar\.gz|\.nsis\.zip|\.msi\.zip)"
        r"(\.sig)?$",
        re.IGNORECASE,
    )
    metadata_names = {"platform.json"}
    for path in files:
        if path.name in metadata_names or path.name.startswith("SHA256SUMS"):
            continue
        if path.suffix.lower() in DEBUG_SUFFIXES:
            continue
        if not asset_pattern.match(path.name):
            error(f"asset name is not standardized (trvaru-<version>-<os>-<arch>...): {path.name}")

    signatures = [path for path in files if path.suffix == ".sig"]
    if args.updater:
        if not signatures:
            error("updater artifacts are required but no .sig files were produced")
        for signature in signatures:
            base = signature.with_suffix("")
            if not base.is_file():
                error(f"signature has no matching artifact: {signature.name}")
            elif len(signature.read_text(encoding="utf-8").strip()) < 64:
                error(f"signature looks empty: {signature.name}")

    metadata = directory / "platform.json"
    if metadata.is_file():
        data = json.loads(metadata.read_text(encoding="utf-8"))
        if data.get("version") != args.version:
            error(f"platform.json version {data.get('version')} != {args.version}")
        if data.get("platform") != args.platform:
            error(f"platform.json platform {data.get('platform')} != {args.platform}")
        if args.updater and not data.get("updater_artifacts"):
            error("platform.json records no updater artifacts")

    checksum_lines = []
    for path in files:
        # platform.json is internal build metadata (excluded from publication),
        # so it must not appear in the published per-platform checksum files.
        if path.name.startswith("SHA256SUMS") or path.name == "platform.json":
            continue
        checksum_lines.append(f"{sha256(path)}  {path.relative_to(directory).as_posix()}")
    checksum_file = directory / f"SHA256SUMS-{args.platform}.txt"
    checksum_file.write_text("\n".join(checksum_lines) + "\n", encoding="utf-8")

    if args.latest_json:
        manifest_path = Path(args.latest_json)
        if not manifest_path.is_file():
            error(f"updater manifest not found: {manifest_path}")
        else:
            manifest = json.loads(manifest_path.read_text(encoding="utf-8"))
            if manifest.get("version") != args.version:
                error(f"latest.json version {manifest.get('version')} != {args.version}")
            platforms = manifest.get("platforms", {})
            if not platforms:
                error("latest.json has no platforms")
            prefix = f"https://github.com/{args.repository}/releases/download/v{args.version}/"
            for key, entry in platforms.items():
                url = str(entry.get("url", ""))
                signature = str(entry.get("signature", ""))
                if not url.startswith(prefix):
                    error(f"{key}: updater URL does not target the Trvaru release: {url}")
                filename = url.rsplit("/", 1)[-1]
                if filename and not (directory / filename).is_file():
                    error(f"{key}: updater artifact {filename} is not in the release directory")
                if len(signature) < 64:
                    error(f"{key}: updater signature is empty")
                for problem in validate_entry(key, url):
                    error(problem)

    if errors:
        for message in errors:
            print(f"error: {message}", file=sys.stderr)
        return 1
    print(f"verified {len(files)} artifacts for {args.platform} at {args.version}")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
