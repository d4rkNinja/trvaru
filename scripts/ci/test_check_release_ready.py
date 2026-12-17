"""Offline tests for the release preflight."""

from __future__ import annotations

import importlib.util
import unittest
from pathlib import Path
from types import SimpleNamespace

MODULE_PATH = Path(__file__).with_name("check-release-ready.py")
SPEC = importlib.util.spec_from_file_location("check_release_ready", MODULE_PATH)
assert SPEC and SPEC.loader
preflight_module = importlib.util.module_from_spec(SPEC)
SPEC.loader.exec_module(preflight_module)

README_TAG = "v0.1.0-beta.6"


def fake_run(returncode: int = 0):
    def run(*_args, **_kwargs):
        return SimpleNamespace(returncode=returncode)
    return run


class ReleasePreflight(unittest.TestCase):
    def test_tag_derives_from_version(self) -> None:
        lines = preflight_module.preflight(
            version="0.1.0-beta.6",
            ancestry=False,
            run=fake_run(),
        )
        self.assertIn(f"release preflight for {README_TAG}", lines)
        self.assertEqual(lines[-1], f"{README_TAG} is ready to tag and publish")

    def test_tag_version_mismatch_is_rejected(self) -> None:
        with self.assertRaises(preflight_module.PreflightError):
            preflight_module.preflight(
                version="0.1.0-beta.6",
                tag="v0.1.0-beta.5",
                ancestry=False,
                run=fake_run(),
            )

    def test_inconsistent_versions_fail(self) -> None:
        with self.assertRaises(preflight_module.PreflightError):
            preflight_module.preflight(
                version="0.1.0-beta.6",
                ancestry=False,
                run=fake_run(returncode=1),
            )

    def test_stale_readme_fails(self) -> None:
        with self.assertRaises(preflight_module.PreflightError):
            preflight_module.preflight(
                version="0.1.0-beta.5",
                ancestry=False,
                run=fake_run(),
            )

    def test_off_main_commit_fails(self) -> None:
        def run(args, **_kwargs):
            if args[:2] == ["merge-base", "--is-ancestor"]:
                return SimpleNamespace(returncode=1, stdout="", stderr="")
            if args[:1] == ["rev-parse"]:
                return SimpleNamespace(returncode=0, stdout="abc123\n", stderr="")
            return SimpleNamespace(returncode=0, stdout="", stderr="")

        with self.assertRaises(preflight_module.PreflightError):
            preflight_module.preflight(
                version="0.1.0-beta.6",
                commit="abc123",
                run=run,
            )

    def test_missing_remote_ref_is_an_error(self) -> None:
        def run(args, **_kwargs):
            if args[:2] == ["merge-base", "--is-ancestor"]:
                return SimpleNamespace(returncode=128, stdout="", stderr="unknown revision")
            if args[:1] == ["rev-parse"]:
                return SimpleNamespace(returncode=0, stdout="abc123\n", stderr="")
            return SimpleNamespace(returncode=0, stdout="", stderr="")

        with self.assertRaises(preflight_module.PreflightError):
            preflight_module.preflight(
                version="0.1.0-beta.6",
                commit="abc123",
                run=run,
            )


if __name__ == "__main__":
    unittest.main()
