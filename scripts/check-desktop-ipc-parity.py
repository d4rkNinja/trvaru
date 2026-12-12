#!/usr/bin/env python3
"""Verify every desktop command is registered in all four Tauri layers.

The layers are the Rust #[tauri::command] implementations reachable from the
generate_handler! registry, the build.rs ACL manifest, the capabilities file,
and the frontend invoke() call sites. INT-010 requires this parity.
"""

from __future__ import annotations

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


def build_commands() -> set[str]:
    text = read("build.rs")
    match = re.search(r"DESKTOP_COMMANDS[^=]*=\s*&\[(.*?)\];", text, re.DOTALL)
    if not match:
        error("build.rs has no DESKTOP_COMMANDS list")
        return set()
    return set(re.findall(r'"([a-z0-9_]+)"', match.group(1)))


def registry_commands() -> set[str]:
    text = read("src/infrastructure/ipc/tauri.rs")
    commands: set[str] = set()
    for block in re.findall(r"generate_handler!\[(.*?)\]", text, re.DOTALL):
        for item in block.split(","):
            item = item.strip()
            if item:
                commands.add(item.split("::")[-1].strip())
    if not commands:
        error("tauri.rs has no generate_handler! commands")
    return commands


def capability_commands() -> set[str]:
    try:
        data = json.loads(read("desktop/capabilities/default.json"))
    except json.JSONDecodeError as exc:
        error(f"desktop capabilities are not valid JSON: {exc}")
        return set()
    commands: set[str] = set()

    def walk(node: object) -> None:
        if isinstance(node, str):
            if node.startswith("allow-") and ":" not in node:
                commands.add(node.removeprefix("allow-").replace("-", "_"))
        elif isinstance(node, list):
            for item in node:
                walk(item)
        elif isinstance(node, dict):
            if isinstance(node.get("identifier"), str):
                walk(node["identifier"])
            for value in node.values():
                walk(value)

    walk(data.get("permissions", []))
    return commands


def frontend_invocations() -> set[str]:
    commands: set[str] = set()
    root = ROOT / "desktop/frontend/src"
    pattern = re.compile(r"invoke(?:<[^>]+>)?\(\s*[\"']([A-Za-z0-9_]+)[\"']")
    for path in root.rglob("*"):
        if path.suffix not in {".ts", ".tsx"} or not path.is_file():
            continue
        commands.update(pattern.findall(path.read_text(encoding="utf-8", errors="replace")))
    return commands


def compare(label: str, actual: set[str], expected: set[str]) -> None:
    missing = sorted(expected - actual)
    extra = sorted(actual - expected)
    if missing:
        error(f"{label} is missing: {', '.join(missing)}")
    if extra:
        error(f"{label} has unregistered entries: {', '.join(extra)}")


def main() -> int:
    build = build_commands()
    registry = registry_commands()
    capabilities = capability_commands()
    frontend = frontend_invocations()

    compare("tauri registry", registry, build)
    compare("capabilities", capabilities, build)
    unregistered = sorted(frontend - build)
    if unregistered:
        error(f"frontend invoke() calls are not registered: {', '.join(unregistered)}")

    duplicates = [name for name in build if list(build).count(name) > 1]
    if duplicates:
        error(f"duplicate build.rs commands: {', '.join(sorted(set(duplicates)))}")

    if errors:
        for message in errors:
            print(f"error: {message}", file=sys.stderr)
        return 1
    print(f"desktop IPC parity passed for {len(build)} commands across 4 layers")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
