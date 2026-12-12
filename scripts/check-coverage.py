#!/usr/bin/env python3
"""Enforce overall and security-critical line coverage gates from LCOV."""

from __future__ import annotations

import argparse
import sys
from pathlib import Path

CRITICAL = {
    "security primitives": "src/security/",
    "database and crypto": "src/modules/database/",
    "desktop IPC": "src/infrastructure/ipc/",
}


def normalize(path: str) -> str:
    path = path.replace("\\", "/")
    index = path.find("/src/")
    return path[index + 1:] if index >= 0 else path


def parse_lcov(text: str) -> dict[str, dict[str, int]]:
    files: dict[str, dict[str, int]] = {}
    current: str | None = None
    for line in text.splitlines():
        if line.startswith("SF:"):
            current = normalize(line[3:].strip())
            files.setdefault(current, {"hit": 0, "total": 0})
        elif line.startswith("DA:") and current is not None:
            fields = line[3:].split(",")
            if len(fields) < 2:
                continue
            count = int(fields[1])
            files[current]["total"] += 1
            if count > 0:
                files[current]["hit"] += 1
    return files


def percentage(hit: int, total: int) -> float:
    return (100.0 * hit / total) if total else 100.0


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--lcov", default="lcov.info")
    parser.add_argument("--overall", type=float, default=60.0)
    parser.add_argument(
        "--critical",
        type=float,
        default=80.0,
        help=(
            "default minimum for every critical group; overridden per group by "
            "--critical-security / --critical-database / --critical-ipc"
        ),
    )
    parser.add_argument("--critical-security", type=float)
    parser.add_argument("--critical-database", type=float)
    parser.add_argument("--critical-ipc", type=float)
    args = parser.parse_args()

    path = Path(args.lcov)
    if not path.is_file():
        print(f"error: coverage report not found: {path}", file=sys.stderr)
        return 1
    files = parse_lcov(path.read_text(encoding="utf-8", errors="replace"))
    if not files:
        print("error: coverage report has no file records", file=sys.stderr)
        return 1

    failures: list[str] = []
    hit = sum(entry["hit"] for entry in files.values())
    total = sum(entry["total"] for entry in files.values())
    overall = percentage(hit, total)
    print(f"{'overall':<28} {overall:6.2f}% ({hit}/{total} lines) minimum {args.overall:.2f}%")
    if overall < args.overall:
        failures.append(f"overall coverage {overall:.2f}% is below {args.overall:.2f}%")

    per_group = {
        "security primitives": args.critical_security,
        "database and crypto": args.critical_database,
        "desktop IPC": args.critical_ipc,
    }
    for label, prefix in CRITICAL.items():
        minimum = per_group[label] if per_group[label] is not None else args.critical
        matching = [entry for name, entry in files.items() if name.startswith(prefix)]
        group_hit = sum(entry["hit"] for entry in matching)
        group_total = sum(entry["total"] for entry in matching)
        if not matching:
            failures.append(f"{label}: no coverage data for {prefix}")
            continue
        group = percentage(group_hit, group_total)
        print(f"{label:<28} {group:6.2f}% ({group_hit}/{group_total} lines) minimum {minimum:.2f}%")
        if group < minimum:
            failures.append(f"{label} coverage {group:.2f}% is below {minimum:.2f}%")

    if failures:
        for failure in failures:
            print(f"error: {failure}", file=sys.stderr)
        return 1
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
