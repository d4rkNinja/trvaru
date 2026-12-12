#!/usr/bin/env python3
"""Validate one Trvaru version across every release surface.

Checks Cargo.toml, Cargo.lock, the Tauri config, the frontend package,
CHANGELOG.md, and an optional release tag. Exits non-zero on any mismatch.
"""

from __future__ import annotations

import argparse
import json
import re
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
errors: list[str] = []


def error(message: str) -> None:
    errors.append(message)


def read(relative: str) -> str:
    path = ROOT / relative
    if not path.is_file():
        error(f"missing required file: {relative}")
        return ""
    return path.read_text(encoding="utf-8")


def cargo_package() -> dict[str, str]:
    text = read("Cargo.toml")
    match = re.search(r"^\[package\]\s*$(.*?)(?=^\[)", text, re.MULTILINE | re.DOTALL)
    if not match:
        error("Cargo.toml has no [package] section")
        return {}
    section = match.group(1)
    values: dict[str, str] = {}
    for key in ("name", "version", "repository", "default-run"):
        found = re.search(rf'^{key}\s*=\s*"([^"]+)"', section, re.MULTILINE)
        if found:
            values[key] = found.group(1)
    return values


def cargo_lock_version() -> str | None:
    text = read("Cargo.lock")
    for block in re.split(r"^\[\[package\]\]\s*$", text, flags=re.MULTILINE)[1:]:
        name = re.search(r'^name = "([^"]+)"', block, re.MULTILINE)
        version = re.search(r'^version = "([^"]+)"', block, re.MULTILINE)
        if name and version and name.group(1) == "trvaru":
            return version.group(1)
    error("Cargo.lock has no trvaru package")
    return None


def json_file(relative: str) -> dict:
    try:
        return json.loads(read(relative))
    except json.JSONDecodeError as exc:
        error(f"{relative} is not valid JSON: {exc}")
        return {}


def changelog_versions() -> set[str]:
    text = read("CHANGELOG.md")
    return set(re.findall(r"^## \[([^\]]+)\]", text, re.MULTILINE))


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--tag", help="release tag such as v0.1.0-beta.1")
    args = parser.parse_args()

    cargo = cargo_package()
    tauri = json_file("desktop/tauri.conf.json")
    frontend = json_file("desktop/frontend/package.json")
    lock = cargo_lock_version()

    versions = {
        "Cargo.toml": cargo.get("version"),
        "Cargo.lock": lock,
        "desktop/tauri.conf.json": tauri.get("version"),
        "desktop/frontend/package.json": frontend.get("version"),
    }
    for surface, version in versions.items():
        if not version:
            error(f"{surface} has no version")

    unique = {version for version in versions.values() if version}
    if len(unique) > 1:
        error("version mismatch: " + ", ".join(f"{k}={v}" for k, v in versions.items()))
    version = next(iter(unique), None)

    if cargo.get("name") != "trvaru":
        error(f"Cargo package must be trvaru, found {cargo.get('name')!r}")
    if cargo.get("default-run") != "trvaru-desktop":
        error(f"Cargo default-run must be trvaru-desktop, found {cargo.get('default-run')!r}")
    if not str(cargo.get("repository", "")).endswith("github.com/d4rkNinja/trvaru"):
        error(f"Cargo repository must point at d4rkNinja/trvaru, found {cargo.get('repository')!r}")

    if tauri.get("productName") != "Trvaru":
        error(f"Tauri productName must be Trvaru, found {tauri.get('productName')!r}")
    if tauri.get("identifier") != "app.trvaru.desktop":
        error(f"Tauri identifier must be app.trvaru.desktop, found {tauri.get('identifier')!r}")
    endpoints = tauri.get("plugins", {}).get("updater", {}).get("endpoints", [])
    if not endpoints:
        error("Tauri updater has no endpoints")
    for endpoint in endpoints:
        if "kavrix" in endpoint.lower():
            error(f"updater endpoint still references the legacy repository: {endpoint}")
        if not endpoint.startswith("https://github.com/d4rkNinja/trvaru/"):
            error(f"updater endpoint must target d4rkNinja/trvaru: {endpoint}")

    if frontend.get("name") != "@trvaru/desktop-frontend":
        error(f"frontend package must be @trvaru/desktop-frontend, found {frontend.get('name')!r}")

    if version:
        documented = changelog_versions()
        if version not in documented:
            error(f"CHANGELOG.md has no section for {version}; found {sorted(documented)}")

    if args.tag:
        tag_version = args.tag[1:] if args.tag.startswith("v") else args.tag
        if version and tag_version != version:
            error(f"tag {args.tag} does not match application version {version}")

    if errors:
        for message in errors:
            print(f"error: {message}", file=sys.stderr)
        return 1
    print(f"version {version} is consistent across Cargo, Tauri, frontend, and CHANGELOG")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
