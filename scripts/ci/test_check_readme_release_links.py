"""Offline tests for the README release-link guard."""

from __future__ import annotations

import importlib.util
import unittest
from pathlib import Path

MODULE_PATH = Path(__file__).with_name("check-readme-release-links.py")
SPEC = importlib.util.spec_from_file_location("check_readme_release_links", MODULE_PATH)
assert SPEC and SPEC.loader
links = importlib.util.module_from_spec(SPEC)
SPEC.loader.exec_module(links)

README = """## Download

- Latest beta: <https://github.com/d4rkNinja/trvaru/releases/tag/v0.1.0-beta.2>
"""


class ReleaseLinkGuard(unittest.TestCase):
    def test_current_beta_passes(self) -> None:
        self.assertEqual(links.check(README, "v0.1.0-beta.2"), "v0.1.0-beta.2")

    def test_stale_beta_fails_the_release(self) -> None:
        stale = README.replace("beta.2", "beta.1")
        with self.assertRaises(links.LinkError):
            links.check(stale, "v0.1.0-beta.2")

    def test_stable_only_route_is_rejected(self) -> None:
        with self.assertRaises(links.LinkError):
            links.check(
                "- Latest beta: <https://github.com/d4rkNinja/trvaru/releases/latest>",
                None,
            )

    def test_beta_label_must_not_point_at_a_stable_release(self) -> None:
        stable = README.replace("v0.1.0-beta.2", "v1.0.0")
        with self.assertRaises(links.LinkError):
            links.check(stable, None)

    def test_stable_release_does_not_require_replacing_the_beta_link(self) -> None:
        self.assertEqual(links.check(README, "v1.0.0"), "v0.1.0-beta.2")

    def test_missing_link_is_rejected(self) -> None:
        with self.assertRaises(links.LinkError):
            links.check("- All releases: <https://github.com/d4rkNinja/trvaru/releases>", None)


if __name__ == "__main__":
    unittest.main()
