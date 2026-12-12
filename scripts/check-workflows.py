#!/usr/bin/env python3
"""Static supply-chain and permission checks for GitHub Actions workflows.

Actionlint validates syntax separately; this script enforces repository policy:
pinned actions, least privilege, timeouts, concurrency, no unsafe checkout of
pull-request code, and no direct expression injection into shell steps.
"""

from __future__ import annotations

import re
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
WORKFLOWS = sorted((ROOT / ".github/workflows").glob("*.y*ml"))
errors: list[str] = []

PINNED = re.compile(r"^[A-Za-z0-9_.-]+/[A-Za-z0-9_.-]+(?:/[A-Za-z0-9_.-]+)*@[0-9a-f]{40}$")
JOB = re.compile(r"^  ([A-Za-z0-9_-]+):\s*$")
UNTRUSTED = re.compile(
    r"\$\{\{\s*github\.(?:event\.(?:pull_request|issue|comment|commits|head_commit)|head_ref)"
)


def error(path: Path, number: int, message: str) -> None:
    errors.append(f"{path.relative_to(ROOT).as_posix()}:{number}: {message}")


def check(path: Path) -> None:
    lines = path.read_text(encoding="utf-8").splitlines()
    text = "\n".join(lines)

    if not re.search(r"^permissions:", text, re.MULTILINE):
        error(path, 1, "workflow must declare top-level permissions")
    if re.search(r"permissions:\s*write-all", text):
        error(path, 1, "write-all permissions are forbidden")
    if re.search(r"\bpull_request_target\b", text):
        error(path, 1, "pull_request_target is forbidden")
    if re.search(r"secrets:\s*inherit", text):
        error(path, 1, "pass secrets explicitly instead of inherit")
    if "pull_request:" in text and not re.search(r"^concurrency:", text, re.MULTILINE):
        error(path, 1, "pull-request workflows must declare concurrency")

    for number, line in enumerate(lines, 1):
        uses = re.search(r"^\s*(?:-\s*)?uses:\s*(\S+)", line)
        if uses:
            value = uses.group(1)
            if not value.startswith("./") and not value.startswith("docker://") and not PINNED.match(value):
                error(path, number, f"action must be pinned to a full commit SHA: {value}")
        if UNTRUSTED.search(line) and not line.strip().startswith(("if:", "#")):
            error(path, number, "untrusted GitHub event data must not be interpolated directly")

    # Every job needs a timeout, and checkout must not persist credentials.
    in_jobs = False
    job_starts: list[tuple[int, str]] = []
    for number, line in enumerate(lines, 1):
        if line == "jobs:":
            in_jobs = True
            continue
        if in_jobs and line and not line.startswith(" "):
            in_jobs = False
        if in_jobs:
            match = JOB.match(line)
            if match:
                job_starts.append((number, match.group(1)))
    for index, (number, name) in enumerate(job_starts):
        end = job_starts[index + 1][0] if index + 1 < len(job_starts) else len(lines) + 1
        segment = lines[number - 1:end - 1]
        # Reusable-workflow caller jobs forbid timeout-minutes (the callee's
        # own jobs carry the timeouts); every other job must declare one.
        if any("uses: ./" in line for line in segment):
            continue
        if not any("timeout-minutes:" in line for line in segment):
            error(path, number, f"job {name} has no timeout-minutes")

    for number, line in enumerate(lines, 1):
        if "uses: actions/checkout@" in line:
            window = lines[number - 1:number + 8]
            if not any("persist-credentials: false" in entry for entry in window):
                error(path, number, "actions/checkout must set persist-credentials: false")


def main() -> int:
    if not WORKFLOWS:
        print("error: no workflow files found", file=sys.stderr)
        return 1
    for path in WORKFLOWS:
        check(path)
    if errors:
        for message in errors:
            print(f"error: {message}", file=sys.stderr)
        return 1
    print(f"workflow policy passed for {len(WORKFLOWS)} workflows")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
