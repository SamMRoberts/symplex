"""Exercise versioning against disposable worktrees and a local bare remote."""

import os
import subprocess
import unittest
from pathlib import Path
from tempfile import TemporaryDirectory

import candidate


class SelectionTests(unittest.TestCase):
    def test_release_choices(self):
        for choice, version in [('Patch', '0.2.2'), ('Minor', '0.3.0'), ('Major', '1.0.0'),
                                ('Build only', '0.2.1'), ('', '0.2.1')]:
            tag = 'v' + version if version != '0.2.1' else ''
            self.assertEqual(candidate.select('workflow_dispatch', 'refs/heads/main',
                                              '0.2.1', choice), (version, tag))
        self.assertEqual(candidate.select('workflow_dispatch', 'refs/heads/main',
                                          '1.10.99', 'Patch'), ('1.10.100', 'v1.10.100'))

    def test_ref_and_input_guards(self):
        for ref, version, choice in [('heads/dev', '1.2.3', 'Patch'),
                                     ('tags/v1.2.3', '1.2.3', 'Major'),
                                     ('heads/main', '1.2.3-alpha', 'Minor'),
                                     ('heads/main', '1.2.3', 'Other')]:
            with self.assertRaises(ValueError):
                candidate.select('workflow_dispatch', 'refs/' + ref, version, choice)


class RepositoryTests(unittest.TestCase):
    def setUp(self):
        temp = TemporaryDirectory()
        self.addCleanup(temp.cleanup)
        self.addCleanup(os.chdir, os.getcwd())
        os.chdir(temp.name)
        self.git('init', '-q', '-b', 'main')
        self.git('config', 'user.name', 'Tester')
        self.git('config', 'user.email', 'tester@example.invalid')
        Path('Cargo.toml').write_text('[workspace.package]\nversion = "0.2.1"\n')
        Path('Cargo.lock').write_text(''.join(
            f'[[package]]\nname = "symplex-{name}"\nversion = "0.2.1"\n\n'
            for name in ('analysis', 'cli', 'core', 'parser')) +
            '[[package]]\nname = "external"\nversion = "0.2.1"\n')
        self.git('add', '.')
        self.git('commit', '-qm', 'start')
        self.base = self.git('rev-parse', 'HEAD')

    def git(self, *args):
        return subprocess.check_output(['git', *args], text=True).strip()

    def test_patch_replays_only_workspace_versions(self):
        data, tree = candidate.prepare_tree('0.2.1', '0.2.2')
        self.assertEqual(self.git('status', '--porcelain'), '')
        candidate.apply_tree(self.base, data, tree)
        self.assertEqual(Path('Cargo.lock').read_text().count('"0.2.2"'), 4)
        self.assertEqual(Path('Cargo.lock').read_text().count('"0.2.1"'), 1)
        self.assertIn('"0.2.2"', Path('Cargo.toml').read_text())
        self.assertEqual(self.git('write-tree'), tree)

    def test_wrong_base_and_unexpected_files(self):
        data, tree = candidate.prepare_tree('0.2.1', '0.2.2')
        with self.assertRaises(ValueError):
            candidate.apply_tree('wrong', data, tree)
        Path('other').touch()
        self.git('add', 'other')
        with self.assertRaises(ValueError):
            candidate.apply_tree(self.base, data, tree)

    def test_stale_lock(self):
        Path('Cargo.lock').write_text('version = 4\n')
        self.git('commit', '-qam', 'stale')
        with self.assertRaises(ValueError):
            candidate.prepare_tree('0.2.1', '0.2.2')

    def remote(self):
        self.git('init', '-q', '--bare', 'origin.git')
        self.git('remote', 'add', 'origin', str(Path('origin.git').resolve()))
        self.git('push', '-q', 'origin', 'main')
        data, tree = candidate.prepare_tree('0.2.1', '0.2.2')
        candidate.apply_tree(self.base, data, tree)
        return candidate.commit(tree, 'v0.2.2', '123', '2026-01-01T00:00:00Z')

    def test_atomic_push_and_retry(self):
        commit = self.remote()
        candidate.publish_refs(self.base, commit, 'v0.2.2', False)
        candidate.publish_refs(self.base, commit, 'v0.2.2', True)
        for ref in ('main', 'v0.2.2'):
            self.assertEqual(self.git('--git-dir=origin.git', 'rev-parse', ref), commit)
        self.assertEqual(self.git('rev-parse', commit + '^'), self.base)
        self.assertEqual(self.git('rev-parse', commit + '^{tree}'), self.git('write-tree'))
        with self.assertRaises(ValueError):
            candidate.publish_refs(self.base, commit, 'v0.2.2', False)

    def test_main_advanced(self):
        commit = self.remote()
        self.git('push', '-q', 'origin', commit + ':main')
        with self.assertRaises(ValueError):
            candidate.publish_refs(self.base, commit, 'v0.2.2', False)
        self.assertEqual(self.git('ls-remote', '--tags', 'origin'), '')

    def test_existing_tag(self):
        commit = self.remote()
        self.git('push', '-q', 'origin', 'HEAD:refs/tags/v0.2.2')
        with self.assertRaises(ValueError):
            candidate.publish_refs(self.base, commit, 'v0.2.2', True)
        self.assertEqual(self.git('--git-dir=origin.git', 'rev-parse', 'main'), self.base)

    def test_atomic_rejection(self):
        commit = self.remote()
        self.git('--git-dir=origin.git', 'config', 'receive.advertiseAtomic', 'false')
        with self.assertRaises(subprocess.CalledProcessError):
            candidate.publish_refs(self.base, commit, 'v0.2.2', False)
        self.assertEqual(self.git('--git-dir=origin.git', 'rev-parse', 'main'), self.base)
        self.assertEqual(self.git('ls-remote', '--tags', 'origin'), '')
