#!/usr/bin/env python3
"""Regression: one platform folder must not shadow the duplicate guard."""

from __future__ import annotations

import json
import shutil
import subprocess
import sys
import unittest
import uuid
from pathlib import Path

SCRIPT = Path(__file__).with_name("generate-updater-manifest.py")
REPOSITORY_ROOT = Path(__file__).resolve().parents[2]


class ManifestGeneration(unittest.TestCase):
    def test_multiple_platforms_generate_bundle_qualified_entries(self) -> None:
        base = REPOSITORY_ROOT / "target" / "trvaru-test-tmp" / f"updater-manifest-{uuid.uuid4().hex}"
        base.mkdir(parents=True)
        try:
            signature = "a" * 80
            for platform, filename in (
                ("windows-x86_64", "trvaru-0.1.0-beta.3-windows-x86_64.nsis.zip"),
                ("linux-x86_64", "trvaru-0.1.0-beta.3-linux-x86_64.AppImage"),
            ):
                directory = base / platform
                directory.mkdir()
                (directory / filename).write_text("artifact", encoding="utf-8")
                (directory / f"{filename}.sig").write_text(signature, encoding="utf-8")
                (directory / "platform.json").write_text(
                    json.dumps(
                        {
                            "platform": platform,
                            "version": "0.1.0-beta.3",
                            "updater_artifacts": [
                                {"file": filename, "signature_file": f"{filename}.sig"}
                            ],
                        }
                    ),
                    encoding="utf-8",
                )
            notes = base / "notes.md"
            notes.write_text("Synthetic release notes.", encoding="utf-8")
            output = base / "out" / "latest.json"
            result = subprocess.run(
                [
                    sys.executable,
                    "-B",
                    str(SCRIPT),
                    "--directory",
                    str(base),
                    "--version",
                    "0.1.0-beta.3",
                    "--tag",
                    "v0.1.0-beta.3",
                    "--notes-file",
                    str(notes),
                    "--output",
                    str(output),
                    "--channel",
                    "beta",
                ],
                capture_output=True,
                text=True,
                check=False,
            )
            self.assertEqual(result.returncode, 0, result.stderr)
            manifest = json.loads(output.read_text(encoding="utf-8"))
            self.assertEqual(
                sorted(manifest["platforms"]),
                ["linux-x86_64-appimage", "windows-x86_64-nsis"],
            )
        finally:
            shutil.rmtree(base, ignore_errors=True)


if __name__ == "__main__":
    unittest.main()
