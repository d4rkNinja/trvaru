#!/usr/bin/env python3
"""Smoke-test a compiled Trvaru CLI binary without touching user data."""

from __future__ import annotations

import argparse
import json
import subprocess
import sys
from pathlib import Path


def run(binary: Path, *arguments: str, timeout: int = 60) -> subprocess.CompletedProcess[str]:
    return subprocess.run(
        [str(binary), *arguments],
        capture_output=True,
        text=True,
        timeout=timeout,
        check=False,
    )


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--binary", required=True)
    parser.add_argument("--version", required=True)
    args = parser.parse_args()

    binary = Path(args.binary)
    if binary.is_dir():
        binary = binary / ("trvaru.exe" if sys.platform == "win32" else "trvaru")
    if not binary.is_file():
        print(f"error: binary not found: {binary}", file=sys.stderr)
        return 1

    failures: list[str] = []

    version = run(binary, "--version")
    if version.returncode != 0 or args.version not in version.stdout:
        failures.append(f"--version failed: rc={version.returncode} out={version.stdout!r} err={version.stderr!r}")

    help_output = run(binary, "--help")
    if help_output.returncode != 0 or "Usage:" not in help_output.stdout:
        failures.append(f"--help failed: rc={help_output.returncode}")

    for subcommand in ("tui", "doctor"):
        result = run(binary, subcommand, "--help")
        if result.returncode != 0:
            failures.append(f"{subcommand} --help failed: rc={result.returncode}")

    invalid = run(binary, "--json", "not-a-real-command")
    if invalid.returncode != 2:
        failures.append(f"invalid command must exit 2, got {invalid.returncode}")
    else:
        payload = invalid.stdout.strip() or invalid.stderr.strip()
        try:
            start = payload.index("{")
            parsed = json.loads(payload[start:])
            error = parsed.get("error", {})
            if error.get("exitCode") != 2 or not error.get("code") or not error.get("message"):
                failures.append(f"invalid command error envelope is incomplete: {parsed}")
        except (ValueError, json.JSONDecodeError):
            failures.append(f"invalid command did not emit a JSON error envelope: {payload!r}")

    combined = version.stdout + version.stderr + help_output.stdout + help_output.stderr
    if "\x1b[" in combined:
        failures.append("help/version output contains ANSI escapes when piped")

    if failures:
        for failure in failures:
            print(f"error: {failure}", file=sys.stderr)
        return 1
    print(f"CLI smoke passed for {binary}")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
