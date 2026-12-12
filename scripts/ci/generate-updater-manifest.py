#!/usr/bin/env python3
"""Assemble a Tauri updater manifest from verified platform artifact metadata."""

from __future__ import annotations

import argparse
import json
import sys
from datetime import datetime, timezone
from pathlib import Path
from urllib.parse import quote

PLATFORM_KEYS = {
    "windows-x86_64": ["windows-x86_64"],
    "windows-aarch64": ["windows-aarch64"],
    "macos-x86_64": ["darwin-x86_64"],
    "macos-aarch64": ["darwin-aarch64"],
    "macos-universal": ["darwin-x86_64", "darwin-aarch64"],
    "linux-x86_64": ["linux-x86_64"],
    "linux-aarch64": ["linux-aarch64"],
}

PREFERENCE = {
    "windows": (".exe", ".msi.zip", ".msi"),
    "macos": (".app.tar.gz",),
    "linux": (".AppImage.tar.gz", ".AppImage"),
}


def choose(artifacts: list[dict[str, str]], platform: str) -> dict[str, str] | None:
    family = platform.split("-", 1)[0]
    preferences = PREFERENCE.get(family, ())
    for suffix in preferences:
        for artifact in artifacts:
            if artifact["file"].endswith(suffix):
                return artifact
    return artifacts[0] if artifacts else None


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--directory", required=True, help="directory containing platform artifact folders")
    parser.add_argument("--version", required=True)
    parser.add_argument("--tag", required=True)
    parser.add_argument("--repository", default="d4rkNinja/trvaru")
    parser.add_argument("--notes-file", required=True)
    parser.add_argument("--output", required=True)
    parser.add_argument("--channel", choices=("stable", "beta"), default="stable")
    args = parser.parse_args()

    notes = Path(args.notes_file).read_text(encoding="utf-8").strip()
    if not notes:
        print("error: release notes are empty", file=sys.stderr)
        return 1

    is_prerelease = "-" in args.version
    if args.channel == "stable" and is_prerelease:
        print(f"error: refusing to publish prerelease {args.version} on the stable channel", file=sys.stderr)
        return 1
    if args.channel == "beta" and not is_prerelease:
        print(f"error: beta channel requires a prerelease version, got {args.version}", file=sys.stderr)
        return 1

    platforms: dict[str, dict[str, str]] = {}
    seen: set[str] = set()
    directories = sorted(
        path for path in Path(args.directory).iterdir() if (path / "platform.json").is_file()
    )
    # Universal macOS overrides per-architecture entries.
    directories.sort(key=lambda path: "universal" in path.name)
    for directory in directories:
        metadata = json.loads((directory / "platform.json").read_text(encoding="utf-8"))
        platform = metadata.get("platform", "")
        if platform in seen:
            print(f"error: duplicate artifact metadata for {platform}", file=sys.stderr)
            return 1
        seen.add(platform)
        if metadata.get("version") != args.version:
            print(f"error: {directory.name} has version {metadata.get('version')}, expected {args.version}", file=sys.stderr)
            return 1
        artifact = choose(metadata.get("updater_artifacts", []), platform)
        if artifact is None:
            print(f"error: {platform} has no updater artifact", file=sys.stderr)
            return 1
        artifact_path = directory / artifact["file"]
        signature_path = directory / artifact["signature_file"]
        if not artifact_path.is_file() or not signature_path.is_file():
            print(f"error: {platform} updater artifact or signature is missing", file=sys.stderr)
            return 1
        signature = signature_path.read_text(encoding="utf-8").strip()
        if len(signature) < 64:
            print(f"error: {platform} updater signature is empty", file=sys.stderr)
            return 1
        url = (
            f"https://github.com/{args.repository}/releases/download/"
            f"{quote(args.tag)}/{quote(artifact['file'])}"
        )
        keys = PLATFORM_KEYS.get(platform)
        if not keys:
            print(f"error: unknown artifact platform {platform}", file=sys.stderr)
            return 1
        for key in keys:
            platforms[key] = {"signature": signature, "url": url}

    if not platforms:
        print("error: no platforms were found for the updater manifest", file=sys.stderr)
        return 1

    manifest = {
        "version": args.version,
        "notes": notes,
        "pub_date": datetime.now(timezone.utc).strftime("%Y-%m-%dT%H:%M:%SZ"),
        "platforms": dict(sorted(platforms.items())),
    }
    output = Path(args.output)
    output.parent.mkdir(parents=True, exist_ok=True)
    output.write_text(json.dumps(manifest, indent=2) + "\n", encoding="utf-8")
    print(f"wrote {output} with {len(manifest['platforms'])} platform entries")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
