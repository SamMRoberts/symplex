"""Offline release checks. No GitHub credentials or network access required."""

import hashlib
import json
import os
import shutil
import subprocess
import unittest
from pathlib import Path
from tempfile import TemporaryDirectory
from unittest.mock import patch

import release
from test_candidate import RepositoryTests, SelectionTests


class EventTests(unittest.TestCase):
    @patch("release.run_artifacts")
    def test_retry_before_build(self, artifacts):
        artifacts.return_value = [{"name": "release-run.json", "expired": False}]
        with patch.dict(os.environ, GITHUB_RUN_ATTEMPT="2"):
            self.assertTrue(release.resuming("v1.2.3"))
            artifacts.return_value[0]["expired"] = True
            with self.assertRaises(ValueError):
                release.resuming("v1.2.3")
            self.assertFalse(release.resuming(""))

    @patch("release.candidate.prepare_tree", return_value=("data", "tree"))
    @patch("release.cargo_version", return_value="0.2.1")
    def test_dropdown_outputs(self, cargo, tree):
        with TemporaryDirectory() as temp:
            output = Path(temp) / "output"
            with patch.dict(os.environ, GITHUB_OUTPUT=str(output), GITHUB_RUN_ATTEMPT="1",
                            GITHUB_EVENT_NAME="workflow_dispatch", GITHUB_REF="refs/heads/main",
                            BUMP="Minor"):
                release.prepare()
            values = dict(line.split("=", 1) for line in output.read_text().splitlines())
            self.assertEqual(values["version"], "0.3.0")
            self.assertEqual(values["tag"], "v0.3.0")
            self.assertEqual(values["patch"], "data")
            self.assertEqual(values["tree"], "tree")
            self.assertEqual(values["resume"], "false")

    @patch("release.candidate.prepare_tree", return_value=("", "tree"))
    @patch("subprocess.check_output")
    def test_matrix_names_match_upload_paths(self, cargo, tree):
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
            [("macos-arm64", "macos-latest-xlarge")],
        )
        self.assertEqual(len(builds), 4)
        for build in builds:
            self.assertTrue(build["runner"])
            self.assertEqual(build.get("archive"), release.archive_name("1.2.3", build["target"]))

    def test_manual_build_never_releases_even_on_a_tag(self):
        for ref in ("refs/heads/main", "refs/tags/v1.2.3"):
            self.assertEqual(release.candidate.select("workflow_dispatch", ref, "1.2.3", ""), ("1.2.3", ""))

    def test_matching_push(self):
        self.assertEqual(release.candidate.select("push", "refs/tags/v1.2.3", "1.2.3", ""), ("1.2.3", "v1.2.3"))

    def test_reject_wrong_version_and_branch(self):
        for ref in ("refs/tags/v1.2.4", "refs/heads/v1.2.3"):
            with self.subTest(ref=ref), self.assertRaisesRegex(ValueError, "v1.2.3"):
                release.candidate.select("push", ref, "1.2.3", "")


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
            "assets": [{"name": p.name, "state": "uploaded",
                        "digest": "sha256:" + hashlib.sha256(p.read_bytes()).hexdigest()} for p in self.files],
        }
        self.tag = {"object": {"type": "commit", "sha": "abc"}}

    @patch("release.gh")
    def test_record_pins_original_ids_on_both_retry_paths(self, gh):
        gh.return_value = {"created_at": "2026-01-01T00:00:00Z"}
        artifacts = [{"name": p.name, "id": i, "expired": False,
                      "digest": release.digest(p)} for i, p in enumerate(self.files, 1)]
        record = self.directory.parent / (self.directory.name + ".json")
        self.addCleanup(record.unlink, missing_ok=True)
        with patch.dict(os.environ, GITHUB_RUN_ID="123", GITHUB_SHA="abc",
                        GITHUB_EVENT_NAME="push", TREE="tree", TAG="v1.2.3"):
            release.record(self.directory, record, artifacts)
            saved = {"name": "release-run.json", "expired": False,
                     "digest": release.digest(record)}
            self.assertEqual(release.record(self.directory, record, artifacts + [saved]), "abc")
            artifacts[0]["id"] = 999
            with self.assertRaisesRegex(ValueError, "record"):
                release.record(self.directory, record, artifacts + [saved])

    @patch("release.create_draft")
    @patch("release.candidate.publish_refs")
    @patch("release.candidate.commit", return_value="candidate")
    @patch("release.gh")
    def test_failed_job_retry_recovers_the_saved_candidate(self, gh, commit, push, draft):
        artifacts = [
            {"name": p.name, "id": i, "expired": False, "digest": release.digest(p)}
            for i, p in enumerate(self.files, 1)
        ]
        workspace = TemporaryDirectory()
        self.addCleanup(workspace.cleanup)
        self.addCleanup(os.chdir, Path.cwd())
        os.chdir(workspace.name)
        shutil.copytree(self.directory, "dist")
        with patch.dict(
            os.environ, GITHUB_EVENT_NAME="workflow_dispatch", GITHUB_RUN_ID="123",
            GITHUB_REF="refs/heads/main", GITHUB_SHA="base", TREE="tree",
            TAG="v1.2.3", VERSION="1.2.3", PATCH="patch", RESUME="false",
            GITHUB_OUTPUT="output",
        ):
            run = {"created_at": "2026-01-01T00:00:00Z"}
            gh.side_effect = [[{"artifacts": artifacts}], run, [[]]]
            release.finalize(False)
            push.assert_not_called()
            draft.assert_not_called()
            saved = {"name": release.RECORD, "digest": release.digest(Path(release.RECORD)),
                     "expired": False}
            response = [{"artifacts": artifacts + [saved]}]
            # A failed-job rerun keeps the original prepare job's resume=false.
            gh.side_effect = [response, run, response, run]
            release.finalize(False)
            self.assertEqual(Path("output").read_text(), "resume=false\nresume=true\n")
            os.environ["RESUME"] = "true"
            release.finalize(True)
            push.assert_called_once_with("base", "candidate", "v1.2.3", True)
            draft.assert_called_once_with("v1.2.3", "candidate", Path("dist"), "123")

    def owned(self):
        return dict(self.draft, body="Review notes\n<!-- symplex-run:123 -->")

    @patch("release.gh")
    def test_resume_and_noop(self, gh):
        for missing in (1, 0):
            with self.subTest(missing=missing):
                gh.reset_mock()
                draft = self.owned()
                partial = dict(draft, assets=draft["assets"][:4-missing])
                gh.side_effect = [self.tag, [[partial]]] + [None] * missing + [
                    [[draft]], self.tag]
                release.create_draft("v1.2.3", "abc", self.directory, "123")
                uploads = [c.args for c in gh.call_args_list if c.args[0] == "release"]
                expected = [("release", "upload", "v1.2.3", str(self.files[-1]))]
                self.assertEqual(uploads, expected[:missing])

    @patch("release.gh")
    def test_unsafe_draft_stops_before_upload(self, gh):
        draft = self.owned()
        asset = draft["assets"][0]
        for change in ({"body": "<!-- symplex-run:999 -->"}, {"draft": False},
                       {"assets": [dict(asset, state="starter")]},
                       {"assets": [dict(asset, digest="bad")]},
                       {"assets": [dict(asset, name="foreign.zip")]},
                       {"assets": [asset, asset]}):
            gh.reset_mock()
            gh.side_effect = [self.tag, [[dict(draft, **change)]]]
            with self.assertRaises(ValueError):
                release.create_draft("v1.2.3", "abc", self.directory, "123")
            self.assertEqual(gh.call_count, 2)

    def test_artifact_identity(self):
        artifacts = [{"name": p.name, "id": i, "expired": False,
                      "digest": "sha256:" + hashlib.sha256(p.read_bytes()).hexdigest()}
                     for i, p in enumerate(self.files, 1)]
        paths = release.archives("v1.2.3", self.directory)
        saved = release.identities(paths, artifacts)
        self.assertEqual(len(saved), 4)
        for change in ({"expired": True}, {"digest": "bad"}, {"name": "other"}):
            with self.assertRaises(ValueError):
                release.identities(paths, [dict(artifacts[0], **change)] + artifacts[1:])
        self.files[0].write_bytes(b"changed")
        with self.assertRaises(ValueError):
            release.identities(paths, artifacts)

    def test_empty_and_extra_archive(self):
        extra = self.directory / "extra"
        extra.touch()
        with self.assertRaises(ValueError):
            release.archives("v1.2.3", self.directory)
        extra.unlink()
        self.files[0].write_bytes(b"")
        with self.assertRaises(ValueError):
            release.archives("v1.2.3", self.directory)

    def create(self):
        release.create_draft("v1.2.3", "abc", self.directory, "123")

    @patch("release.gh")
    def test_annotated_tag_and_complete_draft(self, gh):
        annotated = {"object": {"type": "tag", "sha": "def"}}
        gh.side_effect = [annotated, self.tag, [[], []], None, [[self.owned()]], self.tag]
        self.create()
        self.assertEqual(gh.call_count, 6)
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
        gh.side_effect = [self.tag, [[]], None, [[self.owned()]]]
        with self.assertRaisesRegex(RuntimeError, "review"):
            self.create()


if __name__ == "__main__":
    unittest.main()
