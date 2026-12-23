#!/usr/bin/env python3
"""Regression tests for downloads.json release-history carry-forward."""

from __future__ import annotations

import json
import shutil
import subprocess
import sys
import unittest
import uuid
from pathlib import Path

SCRIPT = Path(__file__).with_name("build-downloads-manifest.py")
REPOSITORY_ROOT = Path(__file__).resolve().parents[2]
VERSION = "0.1.0-beta.99"
TAG = f"v{VERSION}"


def release_entry(version: str, asset_suffix: str = "") -> dict[str, object]:
    return {
        "version": version,
        "tag": f"v{version}",
        "channel": "beta",
        "prerelease": True,
        "published_at": "2026-01-01T00:00:00Z",
        "assets": [
            {
                "name": f"trvaru-{version}-windows-x86_64-cli{asset_suffix}.zip",
                "os": "windows",
                "arch": "x86_64",
                "kind": "cli",
                "size_bytes": 1,
                "sha256": "0" * 64,
                "url": f"https://example.invalid/{version}",
                "installer": False,
                "updater": False,
            }
        ],
    }


def previous_manifest(path: Path, versions: list[str]) -> None:
    path.write_text(
        json.dumps({"schema": 1, "releases": [release_entry(version) for version in versions]}),
        encoding="utf-8",
    )


class DownloadsManifestHistory(unittest.TestCase):
    def setUp(self) -> None:
        self.base = REPOSITORY_ROOT / "target" / "trvaru-test-tmp" / f"downloads-manifest-{uuid.uuid4().hex}"
        self.base.mkdir(parents=True)
        self.artifacts = self.base / "artifacts" / "windows-x86_64"
        self.artifacts.mkdir(parents=True)
        (self.artifacts / "platform.json").write_text(
            json.dumps({"version": VERSION, "platform": "windows-x86_64", "updater_artifacts": []}),
            encoding="utf-8",
        )
        (self.artifacts / f"trvaru-{VERSION}-windows-x86_64-cli.zip").write_text("artifact", encoding="utf-8")
        self.output = self.base / "out" / "downloads.json"

    def tearDown(self) -> None:
        shutil.rmtree(self.base, ignore_errors=True)

    def run_builder(self, previous: list[Path]) -> subprocess.CompletedProcess[str]:
        command = [
            sys.executable,
            "-B",
            str(SCRIPT),
            "--artifacts-dir",
            str(self.base / "artifacts"),
            "--version",
            VERSION,
            "--tag",
            TAG,
            "--channel",
            "beta",
            "--output",
            str(self.output),
        ]
        for path in previous:
            command.extend(["--previous", str(path)])
        return subprocess.run(command, capture_output=True, text=True, check=False)

    def test_multiple_previous_manifests_repair_a_broken_chain(self) -> None:
        newest = self.base / "beta11.json"
        middle = self.base / "beta10.json"
        oldest = self.base / "beta9.json"
        previous_manifest(newest, ["0.1.0-beta.11"])
        previous_manifest(middle, ["0.1.0-beta.10"])
        previous_manifest(oldest, ["0.1.0-beta.9"])

        result = self.run_builder([newest, middle, oldest])

        self.assertEqual(result.returncode, 0, result.stderr)
        manifest = json.loads(self.output.read_text(encoding="utf-8"))
        self.assertEqual(
            [release["version"] for release in manifest["releases"]],
            ["0.1.0-beta.99", "0.1.0-beta.11", "0.1.0-beta.10", "0.1.0-beta.9"],
        )

    def test_duplicate_versions_are_carried_forward_once(self) -> None:
        newest = self.base / "beta11-with-beta10.json"
        older = self.base / "beta10.json"
        previous_manifest(newest, ["0.1.0-beta.11", "0.1.0-beta.10"])
        previous_manifest(older, ["0.1.0-beta.10"])

        result = self.run_builder([newest, older])

        self.assertEqual(result.returncode, 0, result.stderr)
        manifest = json.loads(self.output.read_text(encoding="utf-8"))
        self.assertEqual(
            [release["version"] for release in manifest["releases"]],
            ["0.1.0-beta.99", "0.1.0-beta.11", "0.1.0-beta.10"],
        )

    def test_missing_previous_manifest_fails_closed(self) -> None:
        result = self.run_builder([self.base / "missing-downloads.json"])

        self.assertNotEqual(result.returncode, 0)
        self.assertIn("previous downloads manifest not found", result.stderr)
        self.assertFalse(self.output.exists())


if __name__ == "__main__":
    unittest.main()
