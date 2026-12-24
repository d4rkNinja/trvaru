#!/usr/bin/env python3
"""Local mirror of the CI gates with per-stage timing and selection.

Runs the same commands ci.yml runs, in the same order, so a failure found
here reproduces in CI (and, more usefully, most failures are caught before
pushing). Each stage can be selected individually for fast iteration:

    python scripts/ci/validate-local.py --list
    python scripts/ci/validate-local.py --stage fmt --stage clippy
    python scripts/ci/validate-local.py --stage test --stage workflows

With no --stage arguments every stage runs. Exit code is nonzero if any
selected stage fails; a missing tool fails its stage loudly (tools are
never silently skipped, matching the CI fail-closed policy).
"""

from __future__ import annotations

import argparse
import shutil
import subprocess
import sys
import time
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
PY = sys.executable


def script(name: str) -> list[str]:
    return [PY, "-B", f"scripts/{name}"]


def ci_script_test_commands() -> list[list[str]]:
    return [
        [PY, "-B", str(path.relative_to(ROOT))]
        for path in sorted((ROOT / "scripts" / "ci").glob("test_*.py"))
    ]


STAGES: dict[str, list[list[str]]] = {
    "fmt": [["cargo", "fmt", "--all", "--", "--check"]],
    "check": [["cargo", "check", "--locked", "--all-targets"]],
    "clippy": [["cargo", "clippy", "--locked", "--all-targets", "--", "-D", "warnings"]],
    "test": [["cargo", "test", "--locked"]],
    "doc": [["cargo", "test", "--locked", "--doc"]],
    "frontend": [
        ["npm", "--prefix", "desktop/frontend", "ci"],
        ["npm", "--prefix", "desktop/frontend", "run", "typecheck"],
        ["npm", "--prefix", "desktop/frontend", "run", "lint"],
        ["npm", "--prefix", "desktop/frontend", "run", "test"],
        ["npm", "--prefix", "desktop/frontend", "run", "build"],
    ],
    "scripts": [
        script("check-module-boundaries.py"),
        script("check-docs.py"),
        script("check-ui-anti-slop.py"),
        script("check-versions.py"),
        script("check-branding.py"),
        script("check-desktop-ipc-parity.py"),
        *ci_script_test_commands(),
    ],
    "workflows": [script("check-workflows.py")],
    "audit": [["cargo", "audit", "--file", "Cargo.lock"]],
    "deny": [["cargo", "deny", "--locked", "check", "all"]],
}

# actionlint is optional locally (CI installs a pinned copy); when present
# it joins the workflows stage, when absent the stage says so explicitly.
ACTIONLINT = shutil.which("actionlint")


def workflow_files() -> list[str]:
    return sorted(str(p) for p in (ROOT / ".github" / "workflows").glob("*.yml"))


def run_stage(name: str, commands: list[list[str]]) -> tuple[bool, float]:
    print(f"\n== stage: {name} ==", flush=True)
    start = time.monotonic()
    ok = True
    for command in commands:
        print(f"$ {' '.join(command)}", flush=True)
        proc = subprocess.run(command, cwd=ROOT)
        if proc.returncode != 0:
            print(f"stage {name} FAILED at: {' '.join(command)} (exit {proc.returncode})")
            ok = False
            break
    if name == "workflows" and ok:
        if ACTIONLINT:
            proc = subprocess.run([ACTIONLINT, *workflow_files()], cwd=ROOT)
            ok = proc.returncode == 0
        else:
            print("(actionlint not installed locally; CI runs the pinned copy)")
    return ok, time.monotonic() - start


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument(
        "--stage",
        action="append",
        choices=sorted(STAGES),
        help="Stage to run (repeatable). Default: all stages.",
    )
    parser.add_argument("--list", action="store_true", help="List stages and exit.")
    args = parser.parse_args()

    if args.list:
        for name, commands in STAGES.items():
            print(f"{name}: {len(commands)} command(s)")
        return 0

    selected = args.stage or list(STAGES)
    results: list[tuple[str, bool, float]] = []
    for name in selected:
        ok, seconds = run_stage(name, STAGES[name])
        results.append((name, ok, seconds))

    print("\n== local validation summary ==")
    print(f"{'stage':<12} {'result':<8} {'seconds':>8}")
    for name, ok, seconds in results:
        print(f"{name:<12} {'PASS' if ok else 'FAIL':<8} {seconds:>8.1f}")
    total = sum(seconds for _, _, seconds in results)
    failed = [name for name, ok, _ in results if not ok]
    print(f"{'TOTAL':<12} {'':<8} {total:>8.1f}")
    if failed:
        print(f"failed stages: {', '.join(failed)}")
        return 1
    print("all selected stages passed")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
