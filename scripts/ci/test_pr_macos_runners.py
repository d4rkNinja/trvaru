#!/usr/bin/env python3
"""Pull requests stay off arm64 macOS runners; other events keep them."""

from __future__ import annotations

import json
import re
import unittest
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
CHOICE = r"github\.event_name == 'pull_request' && '(\[[^']*\])' \|\| '(\[[^']*\])'"


def choices(workflow: str) -> tuple[list, list]:
    text = (ROOT / ".github/workflows" / workflow).read_text(encoding="utf-8")
    pull_request, other = re.search(CHOICE, text).groups()
    return json.loads(pull_request), json.loads(other)


class PullRequestMacosRunners(unittest.TestCase):
    def test_rust_tests_use_intel_on_pull_requests_only(self) -> None:
        pull_request, other = choices("ci.yml")
        self.assertEqual(pull_request, ["ubuntu-24.04", "macos-15-intel", "windows-2025"])
        self.assertEqual(other, ["ubuntu-24.04", "macos-15", "windows-2025"])

    def test_pull_request_builds_only_drop_arm64(self) -> None:
        pull_request, full = choices("build.yml")
        self.assertEqual(pull_request, [leg for leg in full if leg["label"] != "macos-aarch64"])
        self.assertEqual(len(full) - len(pull_request), 1)


if __name__ == "__main__":
    unittest.main()
