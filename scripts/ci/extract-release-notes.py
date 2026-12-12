#!/usr/bin/env python3
"""Extract the CHANGELOG section for one release into a notes file."""

from __future__ import annotations

import argparse
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--version", required=True)
    parser.add_argument("--output", required=True)
    args = parser.parse_args()

    changelog = ROOT / "CHANGELOG.md"
    lines = changelog.read_text(encoding="utf-8").splitlines()
    header = f"## [{args.version}]"
    start = next((index for index, line in enumerate(lines) if line.startswith(header)), None)
    if start is None:
        print(f"error: CHANGELOG.md has no section for {args.version}", file=sys.stderr)
        return 1
    end = next(
        (index for index, line in enumerate(lines[start + 1:], start + 1) if line.startswith("## [")),
        len(lines),
    )
    notes = "\n".join(lines[start + 1:end]).strip()
    if not notes:
        print(f"error: CHANGELOG.md section for {args.version} is empty", file=sys.stderr)
        return 1
    output = Path(args.output)
    output.parent.mkdir(parents=True, exist_ok=True)
    output.write_text(notes + "\n", encoding="utf-8")
    print(f"wrote {len(notes)} bytes of release notes to {output}")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
