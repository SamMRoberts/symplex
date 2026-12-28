"""Select a release and reproduce its Git tree without changing remote refs."""

import base64
import difflib
import os
import re
import subprocess
from pathlib import Path
from tempfile import TemporaryDirectory

MAIN = "refs/heads/main"
FILES = ("Cargo.toml", "Cargo.lock")
CRATES = ("analysis", "cli", "core", "parser")


def select(event, ref, version, choice):
    if event == "push":
        if ref != f"refs/tags/v{version}":
            raise ValueError(f"Expected a push of v{version} to match symplex-cli, got {ref}")
        return version, "v" + version
    if event != "workflow_dispatch":
        raise ValueError("Unexpected release event")
    if choice in ("", "Build only"):
        return version, ""
    if ref != MAIN or not re.fullmatch(r"[0-9]+\.[0-9]+\.[0-9]+", version):
        raise ValueError("Version bumps require main and a stable major.minor.patch version")
    index = ("Major", "Minor", "Patch").index(choice)
    parts = list(map(int, version.split(".")))
    parts[index] += 1
    parts[index + 1:] = [0] * (2 - index)
    result = ".".join(map(str, parts))
    return result, "v" + result


def git(*args, **kwargs):
    return subprocess.check_output(["git", *args], timeout=90, **kwargs).decode().strip()


def version_diff(path, old, new):
    before = git("show", "HEAD:" + path) + "\n"
    after = before
    sections = (["[workspace.package]"] if path == "Cargo.toml" else
                [f'[[package]]\nname = "symplex-{name}"' for name in CRATES])
    for section in sections:
        needle = f'{section}\nversion = "{old}"'
        if after.count(needle) != 1:
            raise ValueError(f"Expected exactly one {section} at {old} in {path}")
        after = after.replace(needle, f'{section}\nversion = "{new}"')
    return "".join(difflib.unified_diff(before.splitlines(True), after.splitlines(True),
                                        "a/" + path, "b/" + path))


def prepare_tree(old, new):
    if old == new:
        return "", git("rev-parse", "HEAD^{tree}")
    data = "".join(version_diff(path, old, new) for path in FILES).encode()
    with TemporaryDirectory() as temp:
        env = dict(os.environ, GIT_INDEX_FILE=str(Path(temp) / "index"))
        git("read-tree", "HEAD", env=env)
        git("apply", "--cached", input=data, env=env)
        return base64.b64encode(data).decode(), git("write-tree", env=env)


def apply_tree(base, data, tree):
    if git("rev-parse", "HEAD") != base or git("status", "--porcelain", "-uno"):
        raise ValueError("Expected a clean checkout of the starting commit")
    if data:
        git("apply", "--cached", input=base64.b64decode(data, validate=True))
        if set(git("diff", "--cached", "--name-only").splitlines()) != set(FILES):
            raise ValueError("Only Cargo.toml and Cargo.lock may change")
    if git("write-tree") != tree:
        raise ValueError("Candidate source tree mismatch")
    if data:
        git("checkout-index", "-f", "--", *FILES)


def commit(tree, tag, run, created):
    # Stable identity and run timestamp reproduce the same SHA after a lost push response.
    env = os.environ.copy()
    for role in ("AUTHOR", "COMMITTER"):
        env[f"GIT_{role}_NAME"] = "github-actions[bot]"
        env[f"GIT_{role}_EMAIL"] = "41898282+github-actions[bot]@users.noreply.github.com"
        env[f"GIT_{role}_DATE"] = created
    message = f"chore(release): prepare {tag}\n\nRelease-Run: {run}"
    return git("commit-tree", tree, "-p", "HEAD", "-m", message, env=env)


def publish_refs(base, revision, tag, resume):
    ref = "refs/tags/" + tag
    rows = git("ls-remote", "--refs", "origin", MAIN, ref).splitlines()
    refs = {name: sha for sha, name in (row.split() for row in rows)}
    if resume and refs.get(ref) == revision:
        git("fetch", "-q", "--no-tags", "origin", MAIN)
        git("merge-base", "--is-ancestor", revision, "FETCH_HEAD")
        return
    if refs.get(MAIN) != base or ref in refs:
        raise ValueError("main advanced or tag already exists. Inspect refs before restarting.")
    git("push", "-q", "--atomic", "origin", f"{revision}:{MAIN}", f"{revision}:{ref}")
