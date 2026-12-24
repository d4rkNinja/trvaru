#!/usr/bin/env python3
"""Regression tests for running unsigned builds only behind completed CI gates."""

from __future__ import annotations

import re
import unittest
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]


def job_block(workflow: str, job: str) -> str:
    text = (ROOT / workflow).read_text(encoding="utf-8")
    match = re.search(rf"(?ms)^  {re.escape(job)}:\n(.*?)(?=^  [A-Za-z0-9_-]+:|\Z)", text)
    if not match:
        raise AssertionError(f"{workflow}: job {job} not found")
    return match.group(1)


class CiBuildOrdering(unittest.TestCase):
    def test_ci_invokes_build_only_after_all_entry_gates(self) -> None:
        block = job_block(".github/workflows/ci.yml", "build")
        self.assertIn("uses: ./.github/workflows/build.yml", block)
        self.assertRegex(block, r"(?m)^\s+needs: \[test, security, fuzz\]$")

    def test_ci_uses_the_full_production_build_matrix(self) -> None:
        block = job_block(".github/workflows/ci.yml", "build")
        self.assertNotIn("build-matrix-json", block)

    def test_build_has_no_independent_pull_request_or_push_trigger(self) -> None:
        text = (ROOT / ".github/workflows/build.yml").read_text(encoding="utf-8")
        match = re.search(r"(?ms)^on:\n(.*?)(?=^permissions:)", text)
        self.assertIsNotNone(match)
        on_block = match.group(1)
        self.assertIn("workflow_call:", on_block)
        self.assertIn("workflow_dispatch:", on_block)
        self.assertNotRegex(on_block, r"(?m)^  pull_request:\s*$")
        self.assertNotRegex(on_block, r"(?m)^  push:\s*$")

    def test_production_build_matrix_still_covers_every_platform(self) -> None:
        text = (ROOT / ".github/workflows/build.yml").read_text(encoding="utf-8")
        for label in (
            "windows-x86_64",
            "macos-aarch64",
            "macos-x86_64",
            "linux-x86_64",
        ):
            with self.subTest(label=label):
                self.assertIn(f'"label":"{label}"', text)


if __name__ == "__main__":
    unittest.main()
