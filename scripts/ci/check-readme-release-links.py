#!/usr/bin/env python3
"""Keep the README Beta download link on a real, current release tag.

GitHub's /releases/latest route deliberately ignores prereleases, so a Beta
link must name an explicit tag. When --tag is supplied by the release workflow
and that tag is a prerelease, the README must already name it; otherwise the
next Beta would ship with a stale download link.
"""

from __future__ import annotations

import argparse
import re
import sys
from pathlib import Path

BETA_LINK = re.compile(
    r"Latest beta:\s*<(?P<url>https://github\.com/"
    r"(?P<repository>[\w.-]+/[\w.-]+)/releases/tag/(?P<tag>[^>\s]+))>"
)
VERSION_TAG = re.compile(r"^v\d+\.\d+\.\d+(?:-[0-9A-Za-z.-]+)?$")


class LinkError(Exception):
    """The README release link is missing, ambiguous, or stale."""


def beta_tag(readme: str) -> str:
    """Return the explicit Beta tag, rejecting stable-only routing."""
    matches = list(BETA_LINK.finditer(readme))
    if len(matches) != 1:
        raise LinkError(
            "README must contain exactly one 'Latest beta:' link to an explicit release tag"
        )
    match = matches[0]
    url = match.group("url")
    tag = match.group("tag")
    if "/releases/latest" in url:
        raise LinkError(
            "README Latest beta must not use GitHub's stable-only /releases/latest route"
        )
    if not VERSION_TAG.match(tag):
        raise LinkError(f"README Latest beta tag {tag!r} is not a version tag")
    if "-" not in tag:
        raise LinkError(
            f"README Latest beta tag {tag!r} is a stable release; label it as stable or link a Beta"
        )
    return tag


def check(readme: str, expected_tag: str | None) -> str:
    tag = beta_tag(readme)
    # Stable releases do not replace the newest Beta link.
    if expected_tag and "-" in expected_tag and tag != expected_tag:
        raise LinkError(
            f"README Latest beta is {tag}, but this release is {expected_tag}; "
            "update README.md before publishing"
        )
    return tag


def main(argv: list[str] | None = None) -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--readme", type=Path, default=Path("README.md"))
    parser.add_argument(
        "--tag",
        help="release tag being published; a prerelease must already be linked",
    )
    args = parser.parse_args(argv)
    try:
        readme = args.readme.read_text(encoding="utf-8")
    except OSError as error:
        print(f"error: README cannot be read: {error}", file=sys.stderr)
        return 1
    try:
        tag = check(readme, args.tag)
    except LinkError as error:
        print(f"error: {error}", file=sys.stderr)
        return 1
    print(f"README Latest beta link points at {tag}")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
