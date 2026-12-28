"""Prepare native Symplex builds and guard draft creation in GitHub Actions."""

import hashlib
import json
import os
import shutil
import subprocess
import sys
import tarfile
import zipfile
from pathlib import Path
from tempfile import TemporaryDirectory

import candidate

# Public package name, GitHub runner and required native Rust host.
TARGETS = {
    "linux-x86_64": ("ubuntu-24.04", "x86_64-unknown-linux-gnu"),
    "linux-arm64": ("ubuntu-24.04-arm", "aarch64-unknown-linux-gnu"),
    "macos-arm64": ("macos-latest-xlarge", "aarch64-apple-darwin"),
    "windows-x86_64": ("windows-2025", "x86_64-pc-windows-msvc"),
}


def archive_name(version, target):
    extension = "zip" if target.startswith("windows-") else "tar.gz"
    return f"symplex-{version}-{target}.{extension}"


RECORD = "release-run.json"
RUN = "repos/{owner}/{repo}/actions/runs/"


def cargo_version():
    command = ["cargo", "metadata", "--format-version", "1", "--no-deps", "--locked"]
    metadata = json.loads(subprocess.check_output(command, timeout=60))
    (version,) = [p["version"] for p in metadata["packages"] if p["name"] == "symplex-cli"]
    return version


def run_artifacts():
    pages = gh("api", RUN + os.environ["GITHUB_RUN_ID"] + "/artifacts", "--paginate", "--slurp")
    return [item for page in pages for item in page["artifacts"]]


def saved_record(artifacts):
    records = [a for a in artifacts if a["name"] == RECORD]
    if len(records) > 1 or any(a["expired"] for a in records):
        raise ValueError("Ambiguous or expired release record")
    return records[0] if records else None


def resuming(tag):
    if not tag or os.getenv("GITHUB_RUN_ATTEMPT", "1") == "1":
        return False
    if saved_record(run_artifacts()):
        return True
    if releases_for(tag):
        raise ValueError("Existing release without original record. Inspect the original run.")
    if os.environ["GITHUB_EVENT_NAME"] == "workflow_dispatch":
        if candidate.git("ls-remote", "--refs", "origin", "refs/tags/" + tag):
            raise ValueError("Tag already exists without original record")
    return False


def prepare():
    old = cargo_version()
    version, tag = candidate.select(os.environ["GITHUB_EVENT_NAME"], os.environ["GITHUB_REF"],
                                    old, os.getenv("BUMP", ""))
    patch, tree = candidate.prepare_tree(old, version)
    builds = [
        {"target": key, "runner": runner, "archive": archive_name(version, key)}
        for key, (runner, _) in TARGETS.items()
    ]
    with open(os.environ["GITHUB_OUTPUT"], "a", encoding="utf-8") as output:
        print(f"version={version}", file=output)
        print(f"tag={tag}", file=output)
        print(f"patch={patch}", file=output)
        print(f"tree={tree}", file=output)
        print(f"resume={str(resuming(tag)).lower()}", file=output)
        print(f"builds={json.dumps(builds)}", file=output)


def checkout():
    candidate.apply_tree(os.environ["GITHUB_SHA"], os.environ["PATCH"], os.environ["TREE"])
    if cargo_version() != os.environ["VERSION"]:
        raise ValueError("Unexpected candidate version")


def gh(*args):
    output = subprocess.check_output(["gh", *args], timeout=180)
    if args[0] == "api":
        return json.loads(output)
    print(output.decode().strip())


def releases_for(tag):
    # The by-tag endpoint only returns published releases. Include private drafts.
    pages = gh("api", "repos/{owner}/{repo}/releases", "--paginate", "--slurp")
    return [r for page in pages for r in page if r["tag_name"] == tag]


def archives(tag, directory):
    files = {archive_name(tag[1:], target) for target in TARGETS}
    if set(p.name for p in directory.iterdir()) != files or not all(
        (directory / name).is_file() and (directory / name).stat().st_size for name in files
    ):
        raise ValueError(f"Expected {len(files)} nonempty release archives")
    return {name: directory / name for name in sorted(files)}


def digest(path):
    return "sha256:" + hashlib.sha256(path.read_bytes()).hexdigest()


def identities(files, artifacts):
    result = {}
    for item in artifacts:
        name = item["name"]
        if name not in files or name in result or item["expired"]:
            raise ValueError(f"Unexpected, duplicate or expired artifact: {name}")
        if digest(files[name]) != item["digest"]:
            raise ValueError(f"Artifact checksum mismatch: {name}")
        result[name] = {"id": item["id"], "digest": item["digest"]}
    if result.keys() != files.keys():
        raise ValueError("Missing original artifacts")
    return result


def verify_tag(tag, commit):
    git = "repos/{owner}/{repo}/git"
    ref = gh("api", f"{git}/ref/tags/{tag}")["object"]
    if ref["type"] == "tag":
        ref = gh("api", f"{git}/tags/{ref['sha']}")["object"]
    if ref["type"] != "commit" or ref["sha"] != commit:
        raise ValueError(f"{tag} no longer points to the build commit")


def missing_files(matches, marker, files):
    if len(matches) != 1 or not matches[0]["draft"] or marker not in (
        matches[0].get("body") or ""
    ).splitlines():
        raise ValueError("Release already published, ambiguous or owned by another run")
    missing = files.copy()
    for asset in matches[0]["assets"]:
        path = missing.pop(asset["name"], None)
        if not path or asset["state"] != "uploaded" or asset.get("digest") != digest(path):
            raise ValueError(f"Review conflicting or unfinished asset: {asset['name']}")
    return list(map(str, missing.values()))


def create_draft(tag, commit, directory, run):
    files = archives(tag, directory)
    marker = f"<!-- symplex-run:{run} -->"
    verify_tag(tag, commit)
    matches = releases_for(tag)
    missing = missing_files(matches, marker, files) if matches else []
    review = f"Please review the possible partial draft for {tag} before retrying"
    try:
        if not matches:
            gh("release", "create", tag, "--draft", "--verify-tag", "--title", tag,
               "--notes", marker, *map(str, files.values()))
        elif missing:
            gh("release", "upload", tag, *missing)
        if missing_files(releases_for(tag), marker, files):
            raise ValueError("Incomplete upload")
        verify_tag(tag, commit)
    except (subprocess.SubprocessError, ValueError) as error:
        raise RuntimeError(review) from error


def record(directory, path, artifacts):
    """Recreate the exact record on retries and compare its immutable artifact digest."""
    env = os.environ
    run, tag = env["GITHUB_RUN_ID"], env["TAG"]
    revision = env["GITHUB_SHA"]
    if env["GITHUB_EVENT_NAME"] == "workflow_dispatch":
        created = gh("api", RUN + run)["created_at"]
        revision = candidate.commit(env["TREE"], tag, run, created)
    packages = [item for item in artifacts if item["name"] != RECORD]
    data = dict(run=run, tag=tag, base=env["GITHUB_SHA"], tree=env["TREE"],
                commit=revision, event=env["GITHUB_EVENT_NAME"],
                packages=identities(archives(tag, directory), packages))
    path.write_text(json.dumps(data, sort_keys=True), encoding="utf-8")
    saved = saved_record(artifacts)
    if saved and saved["digest"] != digest(path):
        raise ValueError("Original release record does not match this run or its artifacts")
    return revision


def finalize(publish):
    env = os.environ
    tag = env["TAG"]
    bump = env["GITHUB_EVENT_NAME"] == "workflow_dispatch"
    if bump and env["GITHUB_REF"] != candidate.MAIN:
        raise ValueError("Only main may create a release commit")
    if tag != "v" + env["VERSION"] or bump != bool(env["PATCH"]):
        raise ValueError("Inconsistent release inputs")
    artifacts = run_artifacts()
    saved = saved_record(artifacts)
    directory = Path("dist")
    revision = record(directory, Path(RECORD), artifacts)
    if not publish:
        if not saved and (env["RESUME"] == "true" or releases_for(tag)):
            raise ValueError("Cannot adopt a release without its original record")
        if not bump:
            verify_tag(tag, revision)
        with open(env["GITHUB_OUTPUT"], "a", encoding="utf-8") as output:
            print(f"resume={str(bool(saved)).lower()}", file=output)
        return
    if not saved:
        raise ValueError("Release record was not saved")
    if bump:
        candidate.publish_refs(env["GITHUB_SHA"], revision, tag, env["RESUME"] == "true")
    create_draft(tag, revision, directory, env["GITHUB_RUN_ID"])


def package(root, version, target):
    windows = target.startswith("windows-")
    binary = "symplex.exe" if windows else "symplex"
    files = [root / "target/release" / binary, root / "LICENSE"]
    archive = root / "dist" / archive_name(version, target)
    archive.parent.mkdir(exist_ok=True)
    if windows:
        with zipfile.ZipFile(archive, "w", zipfile.ZIP_DEFLATED) as output:
            for path in files:
                output.write(path, path.name)
    else:
        with tarfile.open(archive, "w:gz") as output:
            for path in files:
                output.add(path, arcname=path.name)
    return archive


def smoke_test(root, version):
    binary = root / ("symplex.exe" if os.name == "nt" else "symplex")
    actual = subprocess.check_output([binary, "--version"], timeout=15)
    if actual.strip() != f"symplex {version}".encode():
        raise ValueError("Packaged version does not match Cargo")
    (root / "fixture.rs").write_bytes(b"fn main() {}\n")
    report = subprocess.check_output(
        [binary, "scan", ".", "--local", "--mode", "advisory", "--format", "json"],
        cwd=root,
        timeout=30,
    )
    coverage = json.loads(report)["coverage"]
    if not coverage["complete"] or coverage["analyzed"] != 1:
        raise ValueError("Expected complete coverage of one Rust file")


def package_and_check(target, version):
    host = TARGETS[target][1]
    rust = subprocess.check_output(["rustc", "-vV"], text=True)
    if f"host: {host}" not in rust.splitlines():
        raise ValueError(f"Expected native Rust host {host}, got {rust}")
    print(f"Packaging {host}")
    archive = package(Path.cwd(), version, target)
    with TemporaryDirectory() as temp:
        shutil.unpack_archive(archive, temp)
        if (Path(temp) / "LICENSE").read_bytes() != Path("LICENSE").read_bytes():
            raise ValueError("Incorrect packaged license")
        smoke_test(Path(temp), version)


if __name__ == "__main__":
    args = sys.argv[1:]
    if args == ["prepare"]:
        prepare()
    elif len(args) == 2 and args[0] == "package":
        package_and_check(args[1], os.environ["VERSION"])
    elif args == ["checkout"]:
        checkout()
    elif args in (["record"], ["draft"]):
        finalize(args == ["draft"])
    else:
        sys.exit("Expected prepare, checkout, package TARGET, record or draft")
