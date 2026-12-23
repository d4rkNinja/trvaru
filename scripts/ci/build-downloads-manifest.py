#!/usr/bin/env python3
"""Build (and verify) the Trvaru downloads.json distribution manifest.

GitHub Releases is the single source of truth for Trvaru binaries. This
script turns the verified per-platform build output (platform.json files,
installer files, SHA256SUMS-<platform>.txt files) into one machine-readable
manifest that the release workflow uploads to the GitHub release and that
the website consumes. It can also verify a published manifest by checking
that every download URL resolves.

Modes:
  build   --artifacts-dir DIR --version V --channel stable|beta --tag vV
            [--repository d4rkNinja/trvaru] [--previous FILE]... --output FILE
  verify  --verify FILE [--repository d4rkNinja/trvaru]

Exit code is non-zero on any inconsistency. Fail closed.
"""

from __future__ import annotations

import argparse
import hashlib
import json
import sys
import urllib.error
import urllib.request
from datetime import datetime, timezone
from pathlib import Path
from urllib.parse import quote

DEBUG_SUFFIXES = {".pdb", ".ilk", ".exp", ".lib", ".map", ".debug"}

# Platform string (from platform.json) -> (os, arch)
PLATFORM_OS_ARCH = {
    "windows-x86_64": ("windows", "x86_64"),
    "windows-aarch64": ("windows", "aarch64"),
    "macos-x86_64": ("macos", "x86_64"),
    "macos-aarch64": ("macos", "aarch64"),
    "macos-universal": ("macos", "universal"),
    "linux-x86_64": ("linux", "x86_64"),
    "linux-aarch64": ("linux", "aarch64"),
}

# Ordered by how the website should present them.
KIND_ORDER = [
    "nsis-setup",
    "msi",
    "nsis-updater",
    "msi-updater",
    "appimage",
    "deb",
    "rpm",
    "dmg",
    "app-updater",
    "cli",
    "checksum",
    "sbom",
    "signature",
    "other",
]


def sha256(path: Path) -> str:
    digest = hashlib.sha256()
    with path.open("rb") as handle:
        for chunk in iter(lambda: handle.read(1024 * 1024), b""):
            digest.update(chunk)
    return digest.hexdigest()


def standardized_name(version: str, os_name: str, arch: str, original: str) -> str | None:
    """Map a build output filename to the standardized release asset name."""
    lower = original.lower()
    stem = f"trvaru-{version}-{os_name}-{arch}"
    if lower.endswith(".sha256sums"):
        return None  # aggregated later, never a per-file asset
    if lower.endswith(".msi.zip"):
        return f"{stem}.msi.zip"
    if lower.endswith(".nsis.zip"):
        return f"{stem}.nsis.zip"
    if lower.endswith(".app.tar.gz"):
        return f"{stem}.app.tar.gz"
    if lower.endswith(".appimage.tar.gz"):
        return f"{stem}.AppImage"
    if lower.endswith(".appimage"):
        return f"{stem}.AppImage"
    if lower.endswith(".dmg"):
        return f"{stem}.dmg"
    if lower.endswith(".deb"):
        return f"{stem}.deb"
    if lower.endswith(".rpm"):
        return f"{stem}.rpm"
    if lower.endswith(".msi"):
        return f"{stem}.msi"
    # Windows NSIS installer: Trvaru_<version>_x64-setup.exe and friends.
    if lower.endswith("-setup.exe") or lower.endswith("_setup.exe"):
        return f"{stem}-setup.exe"
    if lower.endswith(".exe"):
        return f"{stem}-setup.exe"
    if lower.endswith("-cli.tar.gz") or lower.endswith("-cli.zip"):
        return f"{stem}-cli{'.zip' if lower.endswith('.zip') else '.tar.gz'}"
    if lower.endswith(".tar.gz"):
        # The standalone CLI/TUI archive produced by build-tauri.sh.
        return f"{stem}-cli.tar.gz"
    return None


def classify_kind(asset_name: str) -> str:
    lower = asset_name.lower()
    if lower.endswith("-setup.exe"):
        return "nsis-setup"
    if lower.endswith(".msi.zip"):
        return "msi-updater"
    if lower.endswith(".nsis.zip"):
        return "nsis-updater"
    if lower.endswith(".msi"):
        return "msi"
    if lower.endswith(".app.tar.gz"):
        return "app-updater"
    if lower.endswith(".appimage"):
        return "appimage"
    if lower.endswith(".deb"):
        return "deb"
    if lower.endswith(".rpm"):
        return "rpm"
    if lower.endswith(".dmg"):
        return "dmg"
    if "-cli." in lower:
        return "cli"
    if lower.startswith("sha256sums"):
        return "checksum"
    if lower.endswith((".spdx.json", ".cdx.json")) or "sbom" in lower:
        return "sbom"
    if lower.endswith(".sig"):
        return "signature"
    return "other"


def is_installer(kind: str) -> bool:
    return kind in {"nsis-setup", "msi", "appimage", "deb", "rpm", "dmg"}


def download_url(repository: str, tag: str, asset_name: str) -> str:
    return (
        f"https://github.com/{repository}/releases/download/"
        f"{quote(tag)}/{quote(asset_name)}"
    )


def read_checksums(directory: Path) -> dict[str, str]:
    """Read all SHA256SUMS*.txt in a directory into {basename: hex digest}."""
    result: dict[str, str] = {}
    for sums_file in sorted(directory.glob("SHA256SUMS*.txt")):
        for line in sums_file.read_text(encoding="utf-8").splitlines():
            line = line.strip()
            if not line or "  " not in line:
                continue
            digest, name = line.split("  ", 1)
            result[Path(name.strip()).name] = digest.strip().lower()
    return result


def build(args: argparse.Namespace) -> int:
    artifacts_dir = Path(args.artifacts_dir).resolve()
    if not artifacts_dir.is_dir():
        print(f"error: artifacts directory not found: {artifacts_dir}", file=sys.stderr)
        return 1

    is_prerelease = "-" in args.version
    if args.channel == "stable" and is_prerelease:
        print(f"error: refusing to publish prerelease {args.version} on the stable channel", file=sys.stderr)
        return 1
    if args.channel == "beta" and not is_prerelease:
        print(f"error: beta channel requires a prerelease version, got {args.version}", file=sys.stderr)
        return 1
    if args.tag != f"v{args.version}":
        print(f"error: tag {args.tag} does not match version {args.version}", file=sys.stderr)
        return 1

    platform_dirs = sorted(
        path for path in artifacts_dir.rglob("platform.json") if path.is_file()
    )
    if not platform_dirs:
        print(f"error: no platform.json metadata under {artifacts_dir}", file=sys.stderr)
        return 1

    checksums = read_checksums(artifacts_dir)
    errors: list[str] = []
    assets: list[dict[str, object]] = []
    seen_names: set[str] = set()

    for metadata_path in platform_dirs:
        directory = metadata_path.parent
        metadata = json.loads(metadata_path.read_text(encoding="utf-8"))
        platform = str(metadata.get("platform", ""))
        if metadata.get("version") != args.version:
            errors.append(f"{directory.name}: version {metadata.get('version')} != {args.version}")
            continue
        if platform not in PLATFORM_OS_ARCH:
            errors.append(f"{directory.name}: unknown platform {platform}")
            continue
        os_name, arch = PLATFORM_OS_ARCH[platform]
        updater_names = {item["file"] for item in metadata.get("updater_artifacts", [])}

        for path in sorted(p for p in directory.iterdir() if p.is_file()):
            if path.name in {"platform.json"} or path.name.startswith("SHA256SUMS"):
                continue
            original = path.name
            if path.suffix.lower() in DEBUG_SUFFIXES or path.name.endswith(".sig"):
                continue  # signatures recorded via updater entries below
            new_name = standardized_name(args.version, os_name, arch, original)
            if new_name is None:
                errors.append(f"{platform}: cannot standardize asset name for {original}")
                continue
            if new_name in seen_names:
                errors.append(f"duplicate standardized asset name: {new_name}")
                continue
            seen_names.add(new_name)

            digest = sha256(path)
            recorded = checksums.get(original) or checksums.get(new_name)
            if recorded and recorded != digest:
                errors.append(f"{new_name}: SHA256SUMS mismatch (file {digest}, sums {recorded})")
                continue
            kind = classify_kind(new_name)
            asset: dict[str, object] = {
                "name": new_name,
                "os": os_name,
                "arch": arch,
                "kind": kind,
                "size_bytes": path.stat().st_size,
                "sha256": digest,
                "url": download_url(args.repository, args.tag, new_name),
                "installer": is_installer(kind),
                "updater": original in updater_names or new_name.endswith((".nsis.zip", ".msi.zip", ".app.tar.gz")),
            }
            signature = path.with_name(original + ".sig")
            if signature.is_file():
                asset["signature_file"] = new_name + ".sig"
                asset["signature_sha256"] = sha256(signature)
            assets.append(asset)

    # Per-platform checksum files become release assets too.
    for sums_file in sorted(artifacts_dir.rglob("SHA256SUMS-*.txt")):
        asset_name = sums_file.name
        if asset_name in seen_names:
            continue
        seen_names.add(asset_name)
        assets.append(
            {
                "name": asset_name,
                "os": "all",
                "arch": "all",
                "kind": "checksum",
                "size_bytes": sums_file.stat().st_size,
                "sha256": sha256(sums_file),
                "url": download_url(args.repository, args.tag, asset_name),
                "installer": False,
                "updater": False,
            }
        )

    if errors:
        for message in errors:
            print(f"error: {message}", file=sys.stderr)
        return 1
    if not assets:
        print("error: no release assets were collected", file=sys.stderr)
        return 1

    assets.sort(key=lambda a: (KIND_ORDER.index(str(a["kind"])), str(a["name"])))

    releases: list[dict[str, object]] = []
    seen_versions: set[str] = set()
    for previous_path in args.previous or []:
        path = Path(previous_path)
        if not path.is_file():
            print(f"error: previous downloads manifest not found: {path}", file=sys.stderr)
            return 1
        previous = json.loads(path.read_text(encoding="utf-8"))
        for prior_release in previous.get("releases", []):
            version = str(prior_release.get("version", ""))
            if not version or version == args.version or version in seen_versions:
                continue
            seen_versions.add(version)
            releases.append(prior_release)

    release = {
        "version": args.version,
        "tag": args.tag,
        "channel": args.channel,
        "prerelease": is_prerelease,
        "published_at": datetime.now(timezone.utc).strftime("%Y-%m-%dT%H:%M:%SZ"),
        "assets": assets,
    }
    releases.insert(0, release)

    stable = next((r for r in releases if r.get("channel") == "stable"), None)
    beta = next((r for r in releases if r.get("channel") == "beta"), None)
    manifest = {
        "schema": 1,
        "product": "Trvaru",
        "repository": args.repository,
        "generated_at": datetime.now(timezone.utc).strftime("%Y-%m-%dT%H:%M:%SZ"),
        "channels": {"stable": stable, "beta": beta},
        "releases": releases,
    }

    output = Path(args.output)
    output.parent.mkdir(parents=True, exist_ok=True)
    output.write_text(json.dumps(manifest, indent=2) + "\n", encoding="utf-8")
    print(f"wrote {output} with {len(assets)} assets for {args.version} ({args.channel})")
    return 0


def verify(args: argparse.Namespace) -> int:
    manifest_path = Path(args.verify)
    if not manifest_path.is_file():
        print(f"error: manifest not found: {manifest_path}", file=sys.stderr)
        return 1
    manifest = json.loads(manifest_path.read_text(encoding="utf-8"))
    prefix = f"https://github.com/{args.repository}/releases/download/"

    assets: list[dict[str, object]] = []
    for release in manifest.get("releases", []):
        assets.extend(release.get("assets", []))
    if not assets:
        print("error: manifest contains no assets", file=sys.stderr)
        return 1

    failures = 0
    for asset in assets:
        url = str(asset.get("url", ""))
        name = str(asset.get("name", "?"))
        if not url.startswith(prefix):
            print(f"FAIL {name}: URL does not target {args.repository} releases: {url}", file=sys.stderr)
            failures += 1
            continue
        request = urllib.request.Request(url, method="HEAD")
        request.add_header("User-Agent", "trvaru-release-verifier")
        try:
            with urllib.request.urlopen(request, timeout=30) as response:
                status = response.status
                length = response.headers.get("Content-Length")
        except urllib.error.HTTPError as exc:
            print(f"FAIL {name}: HTTP {exc.code} for {url}", file=sys.stderr)
            failures += 1
            continue
        except urllib.error.URLError as exc:
            print(f"FAIL {name}: unreachable ({exc.reason})", file=sys.stderr)
            failures += 1
            continue
        expected_size = asset.get("size_bytes")
        if status != 200:
            print(f"FAIL {name}: HTTP {status}", file=sys.stderr)
            failures += 1
        elif length is not None and expected_size is not None and int(length) != int(expected_size):
            print(f"FAIL {name}: size mismatch (expected {expected_size}, got {length})", file=sys.stderr)
            failures += 1
        else:
            print(f"OK   {name} ({expected_size} bytes)")

    if failures:
        print(f"error: {failures} of {len(assets)} published assets failed verification", file=sys.stderr)
        return 1
    print(f"all {len(assets)} published assets verified")
    return 0


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--artifacts-dir", help="directory tree containing platform.json files")
    parser.add_argument("--version")
    parser.add_argument("--tag")
    parser.add_argument("--channel", choices=("stable", "beta"))
    parser.add_argument(
        "--previous",
        action="append",
        default=[],
        help="previous downloads.json to carry release history forward (repeat newest-to-oldest)",
    )
    parser.add_argument("--repository", default="d4rkNinja/trvaru")
    parser.add_argument("--output", help="where to write downloads.json (build mode)")
    parser.add_argument("--verify", help="downloads.json to verify against GitHub Releases (verify mode)")
    args = parser.parse_args()

    if args.verify:
        return verify(args)
    missing = [name for name in ("artifacts_dir", "version", "tag", "channel", "output") if not getattr(args, name)]
    if missing:
        parser.error(f"build mode requires: {', '.join('--' + m.replace('_', '-') for m in missing)}")
    return build(args)


if __name__ == "__main__":
    raise SystemExit(main())
