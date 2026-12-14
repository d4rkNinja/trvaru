#!/usr/bin/env python3
"""Assemble a Tauri updater manifest from verified platform artifact metadata."""

from __future__ import annotations

import argparse
import json
import sys
from datetime import datetime, timezone
from pathlib import Path
from urllib.parse import quote

from updater_formats import bundle_type

PLATFORM_KEYS = {
    "windows-x86_64": ["windows-x86_64"],
    "windows-aarch64": ["windows-aarch64"],
    "macos-x86_64": ["darwin-x86_64"],
    "macos-aarch64": ["darwin-aarch64"],
    "macos-universal": ["darwin-x86_64", "darwin-aarch64"],
    "linux-x86_64": ["linux-x86_64"],
    "linux-aarch64": ["linux-aarch64"],
}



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
        keys = PLATFORM_KEYS.get(platform)
        if not keys:
            print(f"error: unknown artifact platform {platform}", file=sys.stderr)
            return 1
        artifacts = metadata.get("updater_artifacts", [])
        if not artifacts:
            print(f"error: {platform} has no updater artifact", file=sys.stderr)
            return 1
        seen_kinds: dict[str, str] = {}
        for artifact in artifacts:
            kind = bundle_type(artifact["file"])
            if kind is None:
                print(
                    f"error: {platform} updater artifact {artifact['file']} has no recognized bundle type",
                    file=sys.stderr,
                )
                return 1
            if kind in seen_kinds:
                print(
                    f"error: {platform} has multiple updater artifacts for {kind}: "
                    f"{seen_kinds[kind]} and {artifact['file']}",
                    file=sys.stderr,
                )
                return 1
            seen_kinds[kind] = artifact["file"]
            artifact_path = directory / artifact["file"]
            signature_path = directory / artifact["signature_file"]
            if not artifact_path.is_file() or not signature_path.is_file():
                print(
                    f"error: {platform} {kind} updater artifact or signature is missing",
                    file=sys.stderr,
                )
                return 1
            signature = signature_path.read_text(encoding="utf-8").strip()
            if len(signature) < 64:
                print(f"error: {platform} {kind} updater signature is empty", file=sys.stderr)
                return 1
            url = (
                f"https://github.com/{args.repository}/releases/download/"
                f"{quote(args.tag)}/{quote(artifact['file'])}"
            )
            for key in keys:
                platforms[f"{key}-{kind}"] = {"signature": signature, "url": url}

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
