#!/usr/bin/env python3
"""Validate a signed updater manifest and gate channel feed publication.

The desktop updater remains the signature authority. This tool checks the
manifest shape, channel routing, monotonicity, and public reachability of every
signed artifact before a rolling feed is allowed to move.
"""

from __future__ import annotations

import argparse
import base64
import binascii
import json
import sys
import urllib.error
import urllib.request
from pathlib import Path
from urllib.parse import urlparse

from updater_formats import validate_entry

DEFAULT_REPOSITORY = "d4rkNinja/trvaru"
CHANNELS = ("beta", "stable")
USER_AGENT = "trvaru-updater-feed/1"


class FeedError(Exception):
    """A manifest or feed transition violates the publication contract."""


def channel_for(version: str) -> str:
    """Return the channel a version belongs to: prereleases are Beta."""
    return "beta" if "-" in version else "stable"


def parse_version(version: str) -> tuple[tuple[int, int, int], tuple[tuple[int, object], ...]]:
    """Order SemVer 2.0 versions without adding a dependency."""
    core, _, prerelease = version.partition("-")
    parts = core.split(".")
    if len(parts) != 3 or not all(part.isdigit() for part in parts):
        raise FeedError(f"invalid version {version!r}")
    numbers = tuple(int(part) for part in parts)
    if not prerelease:
        # A final release sorts after every prerelease of the same core.
        identifiers: tuple[tuple[int, object], ...] = ((2, ""),)
    else:
        if any(not part for part in prerelease.split(".")):
            raise FeedError(f"invalid prerelease identifiers in {version!r}")
        identifiers = tuple(
            (0, int(part)) if part.isdigit() else (1, part)
            for part in prerelease.split(".")
        )
    return numbers, identifiers


def load_manifest(path: Path, repository: str = DEFAULT_REPOSITORY) -> dict:
    """Read and structurally validate one Tauri updater manifest."""
    try:
        data = json.loads(path.read_text(encoding="utf-8"))
    except (OSError, json.JSONDecodeError) as error:
        raise FeedError(f"manifest {path} cannot be read: {error}") from error
    if not isinstance(data, dict):
        raise FeedError("manifest must be a JSON object")
    version = data.get("version")
    if not isinstance(version, str) or not version:
        raise FeedError("manifest version is missing")
    platforms = data.get("platforms")
    if not isinstance(platforms, dict) or not platforms:
        raise FeedError("manifest has no platform entries")
    for key, platform in platforms.items():
        if not isinstance(platform, dict):
            raise FeedError(f"platform {key} is malformed")
        url = platform.get("url")
        signature = platform.get("signature")
        if not isinstance(url, str) or not isinstance(signature, str):
            raise FeedError(f"platform {key} lacks a signed artifact URL")
        parsed = urlparse(url)
        if parsed.scheme != "https" or parsed.netloc != "github.com":
            raise FeedError(f"platform {key} URL is not a GitHub HTTPS URL")
        if not parsed.path.startswith(f"/{repository}/releases/download/"):
            raise FeedError(f"platform {key} URL does not belong to {repository}")
        if parsed.username or parsed.password or parsed.query or parsed.fragment:
            raise FeedError(f"platform {key} URL carries disallowed components")
        try:
            decoded = base64.b64decode(signature, validate=True)
        except (binascii.Error, ValueError) as error:
            raise FeedError(f"platform {key} signature is not valid base64") from error
        if len(decoded) < 64:
            raise FeedError(f"platform {key} signature is implausibly short")
    return data


def validate_bundle_selection(manifest: dict) -> None:
    """Reject generic keys and any installer-format substitution."""
    problems: list[str] = []
    for key, platform in manifest["platforms"].items():
        problems.extend(validate_entry(key, platform["url"]))
    if problems:
        raise FeedError("; ".join(problems))


def artifact_urls(manifest: dict) -> list[str]:
    """Every signed artifact URL, sorted for deterministic checks."""
    return sorted(
        platform["url"] for platform in manifest["platforms"].values()
    )


def head_ok(url: str, timeout: float = 20.0) -> bool:
    """Whether a public artifact URL resolves to a successful response."""
    request = urllib.request.Request(
        url, method="HEAD", headers={"User-Agent": USER_AGENT}
    )
    try:
        with urllib.request.urlopen(request, timeout=timeout) as response:
            return 200 <= response.status < 300
    except urllib.error.HTTPError as error:
        if error.code not in (403, 405):
            return False
    except Exception:
        return False
    # Some object stores reject HEAD; a one-byte ranged GET is equivalent
    # evidence that the asset is publicly readable.
    fallback = urllib.request.Request(
        url, headers={"User-Agent": USER_AGENT, "Range": "bytes=0-0"}
    )
    try:
        with urllib.request.urlopen(fallback, timeout=timeout) as response:
            return 200 <= response.status < 300
    except Exception:
        return False


def plan_feed(
    manifest: dict,
    existing: dict | None = None,
    *,
    check_url=head_ok,
    verify_reachability: bool = True,
) -> dict:
    """Decide whether the channel feed may advance to this manifest."""
    version = manifest["version"]
    channel = channel_for(version)
    if existing is not None:
        existing_version = existing["version"]
        if channel_for(existing_version) != channel:
            raise FeedError(
                f"existing feed version {existing_version} belongs to "
                f"{channel_for(existing_version)}, not {channel}"
            )
        if parse_version(version) < parse_version(existing_version):
            raise FeedError(
                f"refusing to move the {channel} feed backwards from "
                f"{existing_version} to {version}"
            )
        if parse_version(version) == parse_version(existing_version):
            if manifest.get("platforms") != existing.get("platforms"):
                raise FeedError(
                    f"refusing to replace {channel} feed content for the same version {version}"
                )
            return {
                "channel": channel,
                "version": version,
                "upload": False,
                "reason": "feed already carries this version",
                "urlsChecked": 0,
            }
    urls = artifact_urls(manifest)
    if verify_reachability:
        unreachable = [url for url in urls if not check_url(url)]
        if unreachable:
            raise FeedError(
                "signed artifacts are not publicly reachable yet: "
                + ", ".join(unreachable)
            )
    return {
        "channel": channel,
        "version": version,
        "upload": True,
        "reason": "newer signed manifest",
        "urlsChecked": len(urls),
    }


def main(argv: list[str] | None = None) -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--manifest", required=True, type=Path)
    parser.add_argument("--existing", type=Path)
    parser.add_argument("--repository", default=DEFAULT_REPOSITORY)
    parser.add_argument("--channel", choices=CHANNELS)
    parser.add_argument(
        "--print-channel",
        action="store_true",
        help="print the derived channel and exit after structural validation",
    )
    parser.add_argument(
        "--skip-reachability",
        action="store_true",
        help="offline test only: do not check public artifact URLs",
    )
    parser.add_argument("--output", type=Path)
    args = parser.parse_args(argv)
    try:
        manifest = load_manifest(args.manifest, args.repository)
        # The new manifest must be format-explicit; an existing feed may be
        # legacy generic and is compared only for version monotonicity.
        validate_bundle_selection(manifest)
        channel = channel_for(manifest["version"])
        if args.channel and args.channel != channel:
            raise FeedError(
                f"requested channel {args.channel} does not match version "
                f"{manifest['version']} ({channel})"
            )
        if args.print_channel:
            print(channel)
            return 0
        existing = (
            load_manifest(args.existing, args.repository) if args.existing else None
        )
        plan = plan_feed(
            manifest,
            existing,
            verify_reachability=not args.skip_reachability,
        )
        if args.output:
            args.output.write_text(json.dumps(plan, indent=2) + "\n", encoding="utf-8")
        print(
            f"{plan['channel']} feed {plan['version']}: "
            f"{'advance' if plan['upload'] else 'unchanged'} "
            f"({plan['reason']}, {plan['urlsChecked']} URL(s) checked)",
            file=sys.stderr,
        )
        return 0
    except FeedError as error:
        print(f"error: {error}", file=sys.stderr)
        return 1


if __name__ == "__main__":
    raise SystemExit(main())
