"""Offline tests for the updater feed publication gate."""

from __future__ import annotations

import base64
import importlib.util
import json
import shutil
import unittest
import uuid
from pathlib import Path

MODULE_PATH = Path(__file__).with_name("publish-updater-feed.py")
SPEC = importlib.util.spec_from_file_location("publish_updater_feed", MODULE_PATH)
assert SPEC and SPEC.loader
feed = importlib.util.module_from_spec(SPEC)
SPEC.loader.exec_module(feed)

REPOSITORY = "d4rkNinja/trvaru"
WORK_ROOT = Path(__file__).resolve().parents[2] / "target" / "trvaru-test-tmp"


def signed_manifest(
    version: str = "0.1.0-beta.2",
    key: str = "linux-x86_64-appimage",
    filename: str | None = None,
) -> dict:
    tag = f"v{version}"
    artifact = filename or f"trvaru-{version}-linux-x86_64.AppImage"
    return {
        "version": version,
        "platforms": {
            key: {
                "signature": base64.b64encode(b"s" * 64).decode("ascii"),
                "url": (
                    f"https://github.com/{REPOSITORY}/releases/download/{tag}/{artifact}"
                ),
            }
        },
    }


class ManifestValidation(unittest.TestCase):
    def setUp(self) -> None:
        WORK_ROOT.mkdir(parents=True, exist_ok=True)
        self.directory = WORK_ROOT / f"updater-feed-test-{uuid.uuid4().hex}"
        self.directory.mkdir()

    def tearDown(self) -> None:
        shutil.rmtree(self.directory, ignore_errors=True)

    def write(self, value: dict) -> Path:
        path = self.directory / "latest.json"
        path.write_text(json.dumps(value), encoding="utf-8")
        return path

    def test_channel_is_derived_from_prerelease_suffix(self) -> None:
        self.assertEqual(feed.channel_for("0.1.0-beta.2"), "beta")
        self.assertEqual(feed.channel_for("0.1.0-rc.1"), "beta")
        self.assertEqual(feed.channel_for("0.1.0"), "stable")

    def test_version_ordering_handles_prerelease_identifiers(self) -> None:
        ordered = [
            "1.0.0-beta.1",
            "1.0.0-beta.2",
            "1.0.0-beta.10",
            "1.0.0-rc.1",
            "1.0.0",
        ]
        for earlier, later in zip(ordered, ordered[1:]):
            self.assertLess(feed.parse_version(earlier), feed.parse_version(later))

    def test_valid_manifest_loads(self) -> None:
        loaded = feed.load_manifest(self.write(signed_manifest()))
        self.assertEqual(loaded["version"], "0.1.0-beta.2")

    def test_rejects_non_github_url_and_short_signature(self) -> None:
        bad_url = signed_manifest()
        bad_url["platforms"]["linux-x86_64-appimage"]["url"] = "https://example.com/trvaru.AppImage"
        with self.assertRaises(feed.FeedError):
            feed.load_manifest(self.write(bad_url))
        bad_signature = signed_manifest()
        bad_signature["platforms"]["linux-x86_64-appimage"]["signature"] = base64.b64encode(b"x").decode()
        with self.assertRaises(feed.FeedError):
            feed.load_manifest(self.write(bad_signature))

    def test_feed_never_moves_backwards(self) -> None:
        with self.assertRaises(feed.FeedError):
            feed.plan_feed(
                signed_manifest("0.1.0-beta.2"),
                signed_manifest("0.1.0-beta.3"),
                verify_reachability=False,
            )

    def test_same_version_with_different_content_is_refused(self) -> None:
        existing = signed_manifest()
        changed = signed_manifest()
        changed["platforms"]["linux-x86_64-appimage"]["signature"] = base64.b64encode(b"y" * 64).decode()
        with self.assertRaises(feed.FeedError):
            feed.plan_feed(changed, existing, verify_reachability=False)
        plan = feed.plan_feed(existing, existing, verify_reachability=False)
        self.assertFalse(plan["upload"])

    def test_bundle_qualified_matching_entries_pass(self) -> None:
        manifest = signed_manifest()
        manifest["platforms"]["linux-x86_64-deb"] = {
            "signature": base64.b64encode(b"s" * 64).decode("ascii"),
            "url": manifest["platforms"]["linux-x86_64-appimage"]["url"].replace(
                ".AppImage", ".deb"
            ),
        }
        feed.validate_bundle_selection(manifest)

    def test_installer_format_substitution_is_rejected(self) -> None:
        manifest = signed_manifest(key="linux-x86_64-deb", filename="trvaru.deb")
        manifest["platforms"]["linux-x86_64-deb"]["url"] = manifest["platforms"][
            "linux-x86_64-deb"
        ]["url"].replace(".deb", ".AppImage")
        with self.assertRaises(feed.FeedError):
            feed.validate_bundle_selection(manifest)

    def test_generic_platform_key_is_rejected_for_new_manifests(self) -> None:
        with self.assertRaises(feed.FeedError):
            feed.validate_bundle_selection(signed_manifest(key="linux-x86_64"))

    def test_unreachable_artifacts_block_publication(self) -> None:
        with self.assertRaises(feed.FeedError):
            feed.plan_feed(signed_manifest(), check_url=lambda _url: False)
        plan = feed.plan_feed(signed_manifest(), check_url=lambda _url: True)
        self.assertTrue(plan["upload"])
        self.assertEqual(plan["urlsChecked"], 1)


if __name__ == "__main__":
    unittest.main()
