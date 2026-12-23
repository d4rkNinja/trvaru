#!/usr/bin/env python3
"""Regression tests for same-ref macOS arm64 job serialization."""

from __future__ import annotations

import re
import unittest
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
GROUP_EXPRESSION = (
    "${{ matrix.os == 'macos-15' && format('trvaru-macos-arm64-{0}', github.ref) "
    "|| format('trvaru-independent-{0}-{1}', github.run_id, matrix.os) }}"
)
WORKFLOW_JOBS = {
    ".github/workflows/test.yml": "rust-tests",
    ".github/workflows/build.yml": "build",
    ".github/workflows/release.yml": "build-signed",
}


def job_block(workflow: str, job: str) -> str:
    text = (ROOT / workflow).read_text(encoding="utf-8")
    match = re.search(rf"(?ms)^  {re.escape(job)}:\n(.*?)(?=^  [A-Za-z0-9_-]+:|\Z)", text)
    if not match:
        raise AssertionError(f"{workflow}: job {job} not found")
    return match.group(1)


class MacosArm64Concurrency(unittest.TestCase):
    def test_every_arm64_macos_matrix_job_uses_the_shared_same_ref_group(self) -> None:
        for workflow, job in WORKFLOW_JOBS.items():
            with self.subTest(workflow=workflow, job=job):
                block = job_block(workflow, job)
                self.assertIn("concurrency:", block)
                self.assertIn(GROUP_EXPRESSION, block)
                self.assertIn("cancel-in-progress: false", block)

    def test_only_the_macos_arm64_matrix_leg_joins_the_shared_group(self) -> None:
        self.assertIn("matrix.os == 'macos-15'", GROUP_EXPRESSION)
        self.assertIn("format('trvaru-macos-arm64-{0}', github.ref)", GROUP_EXPRESSION)
        self.assertIn("github.run_id", GROUP_EXPRESSION)
        self.assertIn("matrix.os", GROUP_EXPRESSION)

    def test_group_expression_is_identical_across_workflows(self) -> None:
        expressions = []
        for workflow, job in WORKFLOW_JOBS.items():
            block = job_block(workflow, job)
            match = re.search(r"(?m)^\s+group: (\$\{\{.*\}\})$", block)
            self.assertIsNotNone(match, workflow)
            expressions.append(match.group(1))
        self.assertEqual(len(set(expressions)), 1)


if __name__ == "__main__":
    unittest.main()
