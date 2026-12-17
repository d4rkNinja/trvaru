#!/usr/bin/env python3
"""Fail before tagging when a release would fail its validate job.

`release.yml` refuses to publish when the version surfaces disagree, when the
README Beta link does not already name the tag, or when the tag commit is not
on `origin/main`. Discovering that only after pushing a tag wastes a full
signed-build cycle, so this preflight runs the same conditions locally.
"""

from __future__ import annotations

import argparse
import importlib.util
import re
import subprocess
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
README_GUARD = ROOT / "scripts" / "ci" / "check-readme-release-links.py"
VERSION_GUARD = ROOT / "scripts" / "check-versions.py"


class PreflightError(Exception):
    """A release prerequisite is not satisfied."""


def load_readme_guard():
    """Import the hyphenated README guard by path (single source of its rule)."""
    spec = importlib.util.spec_from_file_location("check_readme_release_links", README_GUARD)
    if spec is None or spec.loader is None:
        raise PreflightError(f"cannot load {README_GUARD}")
    module = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(module)
    return module


def cargo_version(root: Path = ROOT) -> str:
    """Return the package version from Cargo.toml."""
    text = (root / "Cargo.toml").read_text(encoding="utf-8")
    match = re.search(r'^version\s*=\s*"([^"]+)"', text, re.MULTILINE)
    if not match:
        raise PreflightError("Cargo.toml has no package version")
    return match.group(1)


def check_versions(tag: str, root: Path = ROOT, run=subprocess.run) -> None:
    """Run the repository version guard for every release surface."""
    result = run(
        [sys.executable, "-B", str(root / "scripts" / "check-versions.py"), "--tag", tag],
        cwd=root,
        check=False,
    )
    if result.returncode != 0:
        raise PreflightError("version surfaces are inconsistent (see above)")


def check_readme(tag: str, root: Path = ROOT) -> str:
    """Require the README Beta link to name this exact tag."""
    guard = load_readme_guard()
    readme = (root / "README.md").read_text(encoding="utf-8")
    try:
        return guard.check(readme, tag)
    except guard.LinkError as error:
        raise PreflightError(str(error)) from error


def run_git(args: list[str], root: Path = ROOT) -> subprocess.CompletedProcess[str]:
    return subprocess.run(
        ["git", *args], cwd=root, text=True, capture_output=True, check=False
    )


def target_commit(tag: str, explicit: str | None, root: Path = ROOT) -> str:
    """Resolve the commit that will be tagged: explicit, the tag, or HEAD."""
    candidate = explicit or tag
    resolved = run_git(["rev-parse", "--verify", f"{candidate}^{{commit}}"], root)
    if resolved.returncode == 0:
        return resolved.stdout.strip()
    if explicit:
        raise PreflightError(f"cannot resolve commit {candidate!r}")
    head = run_git(["rev-parse", "HEAD"], root)
    if head.returncode != 0:
        raise PreflightError("not inside a git work tree")
    return head.stdout.strip()


def check_ancestry(commit: str, remote_ref: str, root: Path = ROOT) -> None:
    """The tag commit must already be on the release branch history."""
    result = run_git(["merge-base", "--is-ancestor", commit, remote_ref], root)
    if result.returncode == 1:
        raise PreflightError(
            f"commit {commit[:12]} is not on {remote_ref}; merge it first (git fetch origin)"
        )
    if result.returncode != 0:
        raise PreflightError(
            f"cannot compare against {remote_ref!r}: {result.stderr.strip() or 'unknown git error'}"
        )


def preflight(
    version: str | None = None,
    tag: str | None = None,
    commit: str | None = None,
    remote_ref: str = "origin/main",
    ancestry: bool = True,
    root: Path = ROOT,
    run=subprocess.run,
) -> list[str]:
    """Run every check and return the human-readable report lines."""
    version = version or cargo_version(root)
    tag = tag or f"v{version}"
    if tag != f"v{version}":
        raise PreflightError(f"tag {tag} does not match application version {version}")
    check_versions(tag, root, run)
    linked = check_readme(tag, root)
    lines = [
        f"release preflight for {tag}",
        "  version surfaces: consistent",
        f"  README beta link: {linked}",
    ]
    if ancestry:
        sha = target_commit(tag, commit, root)
        check_ancestry(sha, remote_ref, root)
        lines.append(f"  commit on {remote_ref}: {sha[:12]}")
    else:
        lines.append("  commit ancestry: skipped (--no-ancestry)")
    lines.append(f"{tag} is ready to tag and publish")
    return lines


def main(argv: list[str] | None = None) -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--version", help="version to release; default: Cargo.toml")
    parser.add_argument("--tag", help="release tag; default: v<version>")
    parser.add_argument("--commit", help="commit being released; default: the tag if it exists, else HEAD")
    parser.add_argument("--remote-ref", default="origin/main", help="release branch ref (default: origin/main)")
    parser.add_argument("--no-ancestry", action="store_true", help="skip the release-branch ancestry check")
    args = parser.parse_args(argv)
    try:
        for line in preflight(
            version=args.version,
            tag=args.tag,
            commit=args.commit,
            remote_ref=args.remote_ref,
            ancestry=not args.no_ancestry,
        ):
            print(line)
    except PreflightError as error:
        print(f"error: {error}", file=sys.stderr)
        return 1
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
