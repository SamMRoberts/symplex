"""Offline release checks. No GitHub credentials or network access required."""

import json
import os
import shutil
import subprocess
import unittest
from pathlib import Path
from tempfile import TemporaryDirectory
from unittest.mock import patch

import release


class EventTests(unittest.TestCase):
    @patch("subprocess.check_output")
    def test_matrix_names_match_upload_paths(self, cargo):
        cargo.return_value = b'{"packages":[{"name":"symplex-cli","version":"1.2.3"}]}'
        with TemporaryDirectory() as temp:
            output = Path(temp) / "output"
            with patch.dict(
                os.environ,
                GITHUB_EVENT_NAME="workflow_dispatch",
                GITHUB_REF="refs/tags/v1.2.3",
                GITHUB_OUTPUT=str(output),
            ):
                release.prepare()
            values = dict(line.split("=", 1) for line in output.read_text().splitlines())
        self.assertEqual(values["tag"], "")
        self.assertEqual(values["version"], "1.2.3")
        builds = json.loads(values["builds"])
        self.assertEqual(
            [(b["target"], b["runner"]) for b in builds if b["target"].startswith("macos-")],
            [("macos-arm64", "macos-latest")],
        )
        self.assertEqual(len(builds), 4)
        for build in builds:
            self.assertTrue(build["runner"])
            self.assertEqual(build.get("archive"), release.archive_name("1.2.3", build["target"]))

    def test_manual_build_never_releases_even_on_a_tag(self):
        for ref in ("refs/heads/main", "refs/tags/v1.2.3"):
            self.assertIsNone(release.release_tag("workflow_dispatch", ref, "1.2.3"))

    def test_matching_push(self):
        self.assertEqual(release.release_tag("push", "refs/tags/v1.2.3", "1.2.3"), "v1.2.3")

    def test_reject_wrong_version_and_branch(self):
        for ref in ("refs/tags/v1.2.4", "refs/heads/v1.2.3"):
            with self.subTest(ref=ref), self.assertRaisesRegex(ValueError, "v1.2.3"):
                release.release_tag("push", ref, "1.2.3")


class PackageTests(unittest.TestCase):
    def setUp(self):
        temp = TemporaryDirectory()
        self.addCleanup(temp.cleanup)
        self.root = Path(temp.name)
        (self.root / "target/release").mkdir(parents=True)
        (self.root / "LICENSE").write_bytes(b"license")

    def test_archive_layout_and_executable_bit(self):
        for target, binary, suffix in [
            ("linux-arm64", "symplex", "tar.gz"),
            ("windows-x86_64", "symplex.exe", "zip"),
        ]:
            with self.subTest(target=target):
                executable = self.root / "target/release" / binary
                executable.write_bytes(b"program")
                executable.chmod(0o755)
                release.package(self.root, "1.2.3", target)
                archive = self.root / "dist" / f"symplex-1.2.3-{target}.{suffix}"
                self.assertTrue(archive.is_file())
                output = self.root / target
                shutil.unpack_archive(archive, output)
                self.assertEqual(sorted(p.name for p in output.iterdir()), ["LICENSE", binary])
                self.assertEqual((output / binary).read_bytes(), b"program")
                self.assertEqual((output / "LICENSE").read_bytes(), b"license")
                if suffix == "tar.gz":
                    self.assertTrue((output / binary).stat().st_mode & 0o100)

    @patch("subprocess.check_output")
    def test_reject_version_mismatch(self, run):
        run.return_value = b"symplex 1.2.4\n"
        with self.assertRaisesRegex(ValueError, "version"):
            release.smoke_test(self.root, "1.2.3")

    @patch("subprocess.check_output")
    def test_reject_empty_or_partial_scan(self, run):
        for report in [b'{"complete": true, "analyzed": 0}', b'{"complete": false, "analyzed": 1}']:
            run.side_effect = [b"symplex 1.2.3\n", b'{"coverage":' + report + b"}"]
            with self.assertRaisesRegex(ValueError, "coverage"):
                release.smoke_test(self.root, "1.2.3")


class DraftTests(unittest.TestCase):
    def setUp(self):
        temp = TemporaryDirectory()
        self.addCleanup(temp.cleanup)
        self.directory = Path(temp.name)
        names = [
            "linux-x86_64.tar.gz",
            "linux-arm64.tar.gz",
            "macos-arm64.tar.gz",
            "windows-x86_64.zip",
        ]
        self.files = [self.directory / f"symplex-1.2.3-{name}" for name in names]
        for path in self.files:
            path.write_bytes(b"archive")
        self.draft = {
            "tag_name": "v1.2.3",
            "draft": True,
            "assets": [{"name": p.name, "state": "uploaded"} for p in self.files],
        }
        self.tag = {"object": {"type": "commit", "sha": "abc"}}

    def create(self):
        release.create_draft("v1.2.3", "abc", self.directory)

    @patch("release.gh")
    def test_annotated_tag_and_complete_draft(self, gh):
        annotated = {"object": {"type": "tag", "sha": "def"}}
        gh.side_effect = [annotated, self.tag, [[], []], None, [[self.draft]]]
        self.create()
        self.assertEqual(gh.call_count, 5)
        args = gh.call_args_list[3].args
        self.assertEqual(args[:3], ("release", "create", "v1.2.3"))
        self.assertIn("--draft", args)
        self.assertIn("--verify-tag", args)
        self.assertTrue(set(map(str, self.files)).issubset(args))

    @patch("release.gh")
    def test_missing_package_stops_before_github(self, gh):
        self.files[0].unlink()
        with self.assertRaisesRegex(ValueError, "4 nonempty release archives"):
            self.create()
        gh.assert_not_called()

    @patch("release.gh")
    def test_moved_tag(self, gh):
        gh.return_value = {"object": {"type": "commit", "sha": "changed"}}
        with self.assertRaisesRegex(ValueError, "commit"):
            self.create()
        self.assertEqual(gh.call_count, 1)

    @patch("release.gh")
    def test_preserve_existing_release_or_draft(self, gh):
        for draft in (True, False):
            gh.reset_mock()
            gh.side_effect = [self.tag, [[], [dict(self.draft, draft=draft)]]]
            with self.assertRaisesRegex(ValueError, "already"):
                self.create()
            self.assertEqual(gh.call_count, 2)

    @patch("release.gh")
    def test_lookup_failure_stops_before_creation(self, gh):
        gh.side_effect = [self.tag, subprocess.CalledProcessError(1, "gh api")]
        with self.assertRaises(subprocess.CalledProcessError):
            self.create()
        self.assertEqual(gh.call_count, 2)

    @patch("release.gh")
    def test_interrupted_upload_requires_review(self, gh):
        gh.side_effect = [self.tag, [[]], subprocess.CalledProcessError(1, "gh release")]
        with self.assertRaisesRegex(RuntimeError, "review"):
            self.create()
        self.assertEqual(gh.call_count, 3)

    @patch("release.gh")
    def test_incomplete_upload_fails_verification(self, gh):
        self.draft["assets"][0]["state"] = "starter"
        gh.side_effect = [self.tag, [[]], None, [[self.draft]]]
        with self.assertRaisesRegex(RuntimeError, "review"):
            self.create()


if __name__ == "__main__":
    unittest.main()
